use hecloop::{
    engine::*,
    keys::*,
    layout::*,
    motion::{Motion, Part, row},
    profiles::*,
    scheduler::*,
};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, Performance::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
const NAME: &str = env!("CARGO_BIN_NAME");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");
mod resources;
use resources::*;
mod access;
mod dropdown;
use dropdown::*;
use hecloop::search::Badge;
mod files;
mod guard;
mod help;
mod http;
mod install;
mod updates;
const UPDATE: u32 = WM_APP + 4;
const RELEASED: u32 = WM_APP + 5;
const BACKGROUND: u32 = WM_APP + 17;
const RECONSIDER: u32 = WM_APP + 18;
const OPEN_STARTUP_PAGE: u32 = WM_APP + 19;
mod input;
mod language;
mod paint;
mod placement;
mod processes;
mod registry;
mod renderer;
mod theme;
mod tray;
mod ui;
mod worker;
use ui::*;
const STATE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const TOGGLE: u32 = WM_APP + 3;

// Never interpret a delayed stop as a fresh start. Only the UI thread
// owns the ticket. No pointers or profile data cross the message queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Start { profile: usize, hot: usize },
    Stop,
}
#[derive(Default)]
struct Activation {
    ticket: usize,
    queued: Option<Intent>,
}
impl Activation {
    fn cancel(&mut self) {
        self.queued = None;
    }
    fn cancel_start(&mut self) {
        if matches!(self.queued, Some(Intent::Start { .. })) {
            self.cancel();
        }
    }
    fn post(
        &mut self,
        intent: Intent,
        stopping: bool,
        send: impl FnOnce(usize) -> bool,
    ) -> Result<(), Intent> {
        if stopping || self.queued == Some(Intent::Stop) {
            return Ok(());
        }
        // Two distinct presses before dispatch cancel an unstarted session.
        if self.queued == Some(intent) {
            self.cancel();
            return Ok(());
        }
        self.ticket = self.ticket.wrapping_add(1);
        self.queued = Some(intent);
        if send(self.ticket) {
            Ok(())
        } else {
            self.cancel();
            Err(intent)
        }
    }
    fn take(&mut self, ticket: usize, current: Intent) -> Option<Intent> {
        if self.ticket != ticket {
            return None;
        }
        self.queued.take().filter(|&intent| intent == current)
    }
}

use std::cell::RefCell;
use windows_sys::Win32::{System::Com::*, UI::HiDpi::*};
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static DEFERRED_ACTIVATION: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static UPDATE_DEFERRED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide(NAME).as_ptr(),
            MB_ICONERROR,
        );
    }
}
pub fn run() {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        if install::installer() {
            return;
        }
        let init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        start();
        APP.with(|v| drop(v.take()));
        if init >= 0 {
            CoUninitialize();
        }
    }
}
fn start() {
    unsafe {
        let boot = install::Boot::mode();
        // A replacement launched in the background must fail silently. The
        // helper detects an unsuccessful start and restores the previous EXE.
        let alert_start = |message: &str| {
            if !boot.quiet() {
                alert(message);
            }
        };
        if matches!(boot, install::Boot::Normal) && install::busy() {
            return;
        }
        // Keep the discovery class for 3.0.1's "restore existing" request.
        let class = wide("TenKeyClickerWindow");
        let mutex = Handle::new(CreateMutexW(
            null(),
            0,
            wide("Local\\TenKeyClicker.Project.SingleInstance").as_ptr(),
        ));
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let tray = tray::Tray::new();
        if exists && registry::single_instance().unwrap_or(true) {
            let h = FindWindowW(class.as_ptr(), null());
            if !h.is_null() {
                PostMessageW(h, tray.restore, 0, 0);
            }
            return;
        }
        let Ok((mut store, mut cfg)) = registry::Store::open() else {
            alert_start(
                "Не удалось открыть настройки. Проверьте реестр.\nCannot load settings. Check registry access and format.",
            );
            return;
        };
        if cfg.single && mutex.is_none() {
            alert_start(if cfg.en {
                "Could not protect against multiple instances"
            } else {
                "Ошибка защиты от двойного запуска"
            });
            return;
        }
        let en = cfg.en;
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            style: CS_DBLCLKS,
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window),
            hInstance: inst,
            hIcon: LoadIconW(inst, 1 as _),
            hIconSm: LoadImageW(
                inst,
                1 as _,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            ),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 {
            alert_start(if en {
                "Window registration failed"
            } else {
                "Ошибка класса окна"
            });
            return;
        }
        let [left, top, w, h] = cfg.rect;
        let dpi = GetDpiForSystem().max(96);
        let mut bounds = renderer::native(rect(
            left.clamp(-100000, 100000),
            top.clamp(-100000, 100000),
            w,
            h,
        ));
        let mon = if let Some(m) = store.screen.as_ref().and_then(placement::Screen::locate) {
            m
        } else if left == i32::MIN {
            MonitorFromWindow(null_mut(), MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST)
        };
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let screen = placement::Screen::query(mon);
        if let (Some(old), Some(now)) = (&store.screen, &screen) {
            cfg.rect = old.relocate(cfg.rect, now);
        }
        let [left, top, _, _] = cfg.rect;
        let work = mi.rcWork;
        let mw = work.right - work.left;
        let mh = work.bottom - work.top;
        let mut dx = dpi;
        let mut dy = dpi;
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = dpi
        }
        let scale = |n: i32| (n * dx as i32 + 48) / 96;
        bounds = renderer::native(rect(0, 0, scale(w.max(644)), scale(h.max(455))));

        let width = (bounds.right - bounds.left).min(mw);
        let height = (bounds.bottom - bounds.top).min(mh);
        let x = if left == i32::MIN {
            work.left + (mw - width) / 2
        } else {
            left.clamp(work.left, work.right - width)
        };
        let y = if top == i32::MIN {
            work.top + (mh - height) / 2
        } else {
            top.clamp(work.top, work.bottom - height)
        };
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            wide(NAME).as_ptr(),
            // Never create a native caption, even for the first DWM frame.
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if hwnd.is_null() {
            alert_start(if en {
                "Window creation failed"
            } else {
                "Ошибка создания окна"
            });
            return;
        }
        let Some(worker) = worker::Worker::new(hwnd) else {
            alert_start(if en {
                "Engine initialization failed"
            } else {
                "Не удалось запустить автоматизацию"
            });
            DestroyWindow(hwnd);
            return;
        };
        store.screen = screen;
        if cfg.rect[0] == i32::MIN {
            cfg.rect[0] = x;
            cfg.rect[1] = y;
        }
        let warning = store.warning;
        let mut startup_events = registry::StartupEvents::new();
        let startup_warning = !exists && mutex.is_some() && store.initialize_startup(hwnd).is_err();
        let startup = store.startup();
        let mut a = App {
            h: hwnd,
            cfg,
            store,
            worker,
            hot: Default::default(),
            layout: Default::default(),
            reflow: None,
            canvas: None,
            paint_retry: paint::PaintRetry::default(),
            focus: None,
            hover: None,
            down: None,
            keyboard: false,
            running: false,
            state: 0,
            startup,
            startup_page: Default::default(),
            processes: Vec::new(),
            scan: None,
            rescan: false,
            file_job: None,
            confirm_exit: false,
            pins: std::array::from_fn(|_| Default::default()),
            popup: None,
            closing: None,
            badge: Badge::Neutral,
            profile_dialog: None,
            interval: None,
            interval_invalid: false,
            row_drag: None,
            notice: String::new(),
            info: None,
            updates: updates::Updates::new(),
            dirty: false,
            save_attempt: 0,
            wheel: 0,
            track_leave: false,
            hidden: false,
            tracking: false,
            display_recorded: false,
            taskmsg: tray.explorer,
            restoremsg: tray.restore,
            tray,
            suspended: false,
            stop_pending: false,
            activation: Activation::default(),
            exiting: false,
            ending_session: false,
            command_started: None,
            unconfirmed: None,
            asleep: false,
            locked_session: false,
            disconnected: false,
            high: 0,
            tip: Default::default(),
            slide: None,
            motion: Motion::default(),
            motion_timer: None,
        };
        processes::OWNER.store(hwnd as usize, std::sync::atomic::Ordering::Relaxed);
        a.motion.enabled = animations();
        a.apply_theme();
        a.resize();
        a.rebind();
        if a.cfg.top {
            a.set_top(true);
        }
        a.sync_tray();
        if a.cfg.tray || boot.quiet() {
            a.hide();
        }
        a.update_boot(boot, !exists);
        if !boot.quiet() {
            if startup_warning {
                a.notify(a.startup.error(a.cfg.en));
            } else if warning {
                a.warning(
                    "Восстановлены доступные настройки. Повреждённые данные пропущены.",
                    "Recovered available settings. Invalid data was skipped.",
                );
            }
        }
        windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1);
        let show = !a.hidden;
        if show {
            if a.cfg.maximized && !boot.quiet() {
                a.prime_maximized(mw, mh);
            } else {
                a.prime();
            }
        }
        let maximized = a.cfg.maximized;
        a.tracking = true;
        APP.with(|v| v.replace(Some(a)));
        if show {
            ShowWindow(
                hwnd,
                if boot.quiet() {
                    SW_SHOWNOACTIVATE
                } else if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOW
                },
            );
            APP.with(|slot| {
                if let Ok(app) = slot.try_borrow()
                    && let Some(a) = app.as_ref()
                    && !a
                        .canvas
                        .as_ref()
                        .is_some_and(|c| c.present_main(hwnd, a.layout.scale))
                {
                    a.redraw();
                }
            });
            UpdateWindow(hwnd);
        }
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(hwnd, 0);
        boot.ready();
        let mut msg = zeroed();
        let access = access::service();
        while startup_events.next(&mut msg) {
            if msg.hwnd == hwnd && msg.message == OPEN_STARTUP_PAGE {
                open_startup_page();
                continue;
            }
            if msg.message != WM_KEYDOWN
                || msg.wParam != VK_SPACE as usize
                || APP.with(|v| {
                    v.borrow().as_ref().is_some_and(|a| {
                        a.profile_dialog.is_some()
                            || a.tray.editing()
                            || a.popup.is_some()
                            || matches!(a.focus, Some(Control::Interval(_)))
                    })
                })
            {
                TranslateMessage(&msg);
            }
            DispatchMessageW(&msg);
            tray::finish_close();
            if matches!(
                msg.message,
                WM_KEYDOWN | WM_LBUTTONUP | WM_SETFOCUS | WM_CHAR
            ) && let Some(provider) = &access
                && let Some(focus) = APP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|a| a.focus_description(msg.hwnd))
                })
            {
                access::announce(provider, msg.hwnd, focus);
            }
        }
        drop(mutex);
    }
}
// Shell may pump messages. Do not hold a borrow of App across ShellExecuteExW.
// The Shell result only describes URI dispatch, never permission to run.
fn open_startup_page() {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
    let requested = APP.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(app) = slot.as_mut() else {
            return false;
        };
        if !app.startup_page.take() {
            return false;
        }
        app.refresh_startup();
        app.startup.disabled_by_windows()
    });
    if !requested {
        return;
    }
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: windows_sys::w!("open"),
        lpFile: windows_sys::w!("ms-settings:startupapps"),
        nShow: SW_SHOWNORMAL,
        ..unsafe { zeroed() }
    };
    let dispatched = unsafe { ShellExecuteExW(&mut info) } != 0;
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.refresh_startup();
            if !dispatched && app.startup.disabled_by_windows() {
                app.notify(app.startup.error(app.cfg.en));
            }
        }
    });
}
unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_ERASEBKGND {
            return 1;
        }
        // Both forms of NCCALCSIZE start with the proposed window RECT.
        if m == WM_NCCALCSIZE && l != 0 {
            if IsZoomed(h) != 0 {
                let area = &mut *(l as *mut RECT);
                let mut mi: MONITORINFO = zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(MonitorFromRect(area, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                    *area = mi.rcWork;
                }
            }
            return 0;
        }
        if m == WM_NCACTIVATE {
            return DefWindowProcW(h, m, w, -1);
        }
        if m == WM_NCPAINT {
            return 0;
        }
        if m == WM_GETMINMAXINFO && l != 0 {
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let r = &mut *(l as *mut MINMAXINFO);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            let mut min = POINT {
                x: 960 * dpi / 96,
                y: 700 * dpi / 96,
            };
            if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                r.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                r.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                r.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                r.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
                min.x = min.x.min(mi.rcWork.right - mi.rcWork.left);
                min.y = min.y.min(mi.rcWork.bottom - mi.rcWork.top);
            }
            r.ptMinTrackSize = min;
            return 0;
        }
        // Run native menu tracking outside the App borrow. Dispatch its command
        // through the same path as caption buttons and system accelerators.
        if (m == WM_SYSKEYDOWN && w == VK_SPACE as usize && l & (1 << 29) != 0)
            || (m == WM_NCRBUTTONUP && w == HTCAPTION as usize)
        {
            let mut p = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            if m == WM_SYSKEYDOWN {
                p = POINT { x: 0, y: 0 };
                ClientToScreen(h, &mut p);
            }
            let menu = GetSystemMenu(h, 0);
            if !menu.is_null() {
                let zoom = IsZoomed(h) != 0;
                for (cmd, enabled) in [
                    (SC_RESTORE, zoom),
                    (SC_MAXIMIZE, !zoom),
                    (SC_SIZE, !zoom),
                    (SC_MOVE, !zoom),
                ] {
                    EnableMenuItem(menu, cmd, if enabled { MF_ENABLED } else { MF_GRAYED });
                }
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    p.x,
                    p.y,
                    0,
                    h,
                    null(),
                );
                if cmd > 0 {
                    PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
                }
                return 0;
            }
        }
        if m == WM_SYSCHAR && w == VK_SPACE as usize {
            return 0;
        }
        if m == WM_NCLBUTTONDBLCLK && w == HTCAPTION as usize {
            let cmd = if IsZoomed(h) != 0 {
                SC_RESTORE
            } else {
                SC_MAXIMIZE
            };
            PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
            return 0;
        }
        if m == WM_DESTROY {
            windows_sys::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification(h);
            PostQuitMessage(0);
            return 0;
        }
        let mut rows_changed = false;
        let result = APP.with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                if m == TOGGLE {
                    DEFERRED_ACTIVATION.set(Some(w));
                    return Some(0);
                }
                // A native file dialog may run its own message loop. Keep the
                // channel wakeup until the outer command returns.
                if matches!(m, UPDATE | RELEASED | BACKGROUND | RECONSIDER | STATE) {
                    UPDATE_DEFERRED.set(true);
                    return Some(0);
                }
                if m == WM_PAINT {
                    ValidateRect(h, null());
                    return Some(0);
                }
                if matches!(
                    m,
                    WM_CLOSE | WM_INPUT | WM_HOTKEY | WM_TIMER | WM_SYSCOMMAND
                ) && m != WM_INPUT
                {
                    return Some(0);
                }
                return None;
            };
            let app = slot.as_mut()?;
            if app.h != h {
                return None;
            }
            let was_editing = app.updates.ready.is_some() && app.editing();
            let prior_count = app.layout.count;
            let result = app.handle(m, w, l);
            rows_changed = m == WM_LBUTTONUP && prior_count != app.layout.count;
            if was_editing
                && !app.editing()
                && app.updates.ready.is_some()
                && m != WM_CLOSE
                && m != WM_ENDSESSION
            {
                app.consider_install();
            }
            if let Some(ticket) = DEFERRED_ACTIVATION.take() {
                app.dispatch_activation(ticket);
            }
            if UPDATE_DEFERRED.replace(false) {
                PostMessageW(h, STATE, 0, 0);
                if PostMessageW(h, UPDATE, 0, 0) == 0 {
                    app.update_event();
                }
                app.prepare_event();
                PostMessageW(h, BACKGROUND, 0, 0);
                PostMessageW(h, RECONSIDER, 0, 0);
            }
            result
        });
        // Present a committed row change before the next queued click.
        // Leave the App borrow first so a synchronous paint can run.
        if (rows_changed || matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK)) && result.is_some() {
            UpdateWindow(h);
        }
        match result {
            Some(v) => v,
            None => DefWindowProcW(h, m, w, l),
        }
    }
}
impl App {
    fn intent(&self) -> Intent {
        if self.running {
            Intent::Stop
        } else {
            Intent::Start {
                profile: self.cfg.current,
                hot: self.cfg.active().hot,
            }
        }
    }
    fn dispatch_activation(&mut self, ticket: usize) {
        let current = self.intent();
        match self.activation.take(ticket, current) {
            Some(Intent::Stop) => self.stop_from_input(),
            Some(Intent::Start { .. }) if !self.reserved() => self.toggle(),
            _ => {}
        }
    }
    fn stop_from_input(&mut self) {
        // No synchronous dispatch or waiting for an ACK. A popup taking
        // focus after the physical press must not swallow an accepted Stop.
        if self.running && !self.stop_pending && self.request_engine(worker::Command::Stop, true) {
            self.end_help();
            self.after_toggle();
        }
    }
    // Navigation inside a popup must not also trigger a global action.
    fn reserved(&self) -> bool {
        if self.tray.open() && !self.running {
            return true;
        }
        (self.interval.is_some()
            && matches!(
                HOT[self.cfg.active().hot].1,
                VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_DELETE | VK_HOME | VK_END | VK_SPACE
            ))
            || (self.tray.open() || self.info.is_some())
                && matches!(
                    HOT[self.cfg.active().hot].1,
                    VK_ESCAPE
                        | VK_TAB
                        | VK_UP
                        | VK_DOWN
                        | VK_LEFT
                        | VK_RIGHT
                        | VK_SPACE
                        | VK_RETURN
                        | VK_HOME
                        | VK_END
                )
    }
    fn handle(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        unsafe {
            let h = self.h;
            if matches!(m, WM_CLOSE | WM_QUERYENDSESSION | WM_ENDSESSION) {
                // A preparation can be canceled. A helper may already own an
                // installation, so leave the handoff protocol in charge there.
                self.activation.cancel_start();
                self.cancel_preparation();
            }
            if (self.updates.locked() || self.exiting || self.ending_session)
                && matches!(
                    m,
                    WM_INPUT
                        | WM_HOTKEY
                        | TOGGLE
                        | WM_KEYDOWN
                        | WM_CHAR
                        | WM_LBUTTONDOWN
                        | WM_LBUTTONDBLCLK
                        | WM_LBUTTONUP
                        | TRAY
                        | WM_CLOSE
                )
            {
                self.activation.cancel_start();
                if m == WM_INPUT {
                    self.hot.raw(l, true);
                    return None;
                }
                return Some(0);
            }
            if m == self.restoremsg && m != 0 {
                self.restore();
                return Some(0);
            }
            if m == self.taskmsg && m != 0 {
                self.tray.dismiss();
                self.tray.shown = false;
                if !self.tray.update(h, self.state, self.cfg.en) && self.hidden {
                    self.restore();
                }
                return Some(0);
            }
            match m {
                RECONSIDER => self.consider_install(),
                BACKGROUND => self.complete_io(),
                processes::RESOLVED => {
                    self.worker.changed();
                    self.observe_menu();
                }
                WM_DWMCOMPOSITIONCHANGED
                | WM_THEMECHANGED
                | WM_DISPLAYCHANGE
                | WM_SETTINGCHANGE
                | WM_STYLECHANGED
                    if m != WM_STYLECHANGED
                        || w as i32 == GWL_STYLE && l != 0 && {
                            let style = &*(l as *const STYLESTRUCT);
                            (style.styleOld ^ style.styleNew) & (WS_THICKFRAME | WS_CAPTION) != 0
                        } =>
                {
                    if m == WM_SETTINGCHANGE {
                        self.refresh_startup();
                    }
                    if m == WM_DISPLAYCHANGE
                        || m == WM_SETTINGCHANGE && w == SPI_SETWORKAREA as usize
                    {
                        self.fit_work_area();
                    }
                    self.motion.enabled = animations();
                    self.apply_theme();
                    self.resize();
                    self.redraw();
                    return None;
                }
                WM_NCHITTEST => return Some(self.hit_frame(l) as isize),
                WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w == HTMAXBUTTON as usize => {
                    let r = self.layout.at(Control::Maximize);
                    self.press(r.x + 1, r.y + 1, false)
                }
                UPDATE => self.update_event(),
                WM_TIMECHANGE => self.scheduled_check(),
                RELEASED => self.prepare_event(),
                WM_DROPFILES => self.drop_profile(w),
                WM_PAINT => {
                    // Merge outstanding damage with an independent paint after
                    // a persistent failure. BeginPaint then consumes the union.
                    if let Some(r) = self.paint_retry.pending() {
                        InvalidateRect(h, &r, 0);
                    }
                    let regions = renderer::update_regions(h);
                    let mut ps = zeroed();
                    let dc = BeginPaint(h, &mut ps);
                    let complete = !dc.is_null() && self.paint(dc, ps.rcPaint, regions.as_slice());
                    EndPaint(h, &ps);
                    if self.paint_retry.finish(ps.rcPaint, complete) {
                        InvalidateRect(h, &ps.rcPaint, 0);
                    }
                }
                WM_MOUSEACTIVATE if self.tray.open() => {
                    self.tray.dismiss();
                    return Some(MA_ACTIVATEANDEAT as isize);
                }
                WM_SIZE => {
                    if w != SIZE_MINIMIZED as usize && !self.hidden {
                        self.resize();
                        self.redraw();
                        if (IsZoomed(h) != 0) != self.cfg.maximized {
                            self.remember()
                        }
                    }
                }
                WM_DPICHANGED if l != 0 => {
                    let r = *(l as *const RECT);
                    SetWindowPos(
                        h,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
                    );
                    self.resize();
                    self.remember();
                    self.sync_tray();
                    self.redraw()
                }
                WM_EXITSIZEMOVE => self.remember(),
                WM_MOVE if IsZoomed(h) != 0 => self.remember(),
                WM_SYSCOMMAND if w & 0xfff0 == SC_MINIMIZE as usize => {
                    self.hide();
                    if !self.hidden {
                        return None;
                    }
                }
                WM_TIMER => match w {
                    32 => self.tick_help_card(),
                    30 if self.command_started.is_some() => self.engine_event(),
                    29 => {
                        KillTimer(h, 29);
                        self.engine_event()
                    }
                    files::SCAN | files::TRANSFER => self.complete_io(),
                    files::UPDATE_JOB => self.update_event(),
                    updates::TIMER => self.scheduled_check(),
                    updates::PREPARE_TIMER => self.prepare_event(),
                    10 | 11 => self.tick_header(w),
                    MOTION => self.tick_motion(),
                    2 => {
                        self.flush();
                    }
                    3 => {
                        KillTimer(h, 3);
                        self.confirm_exit = false;
                        self.notice.clear();
                        self.foot()
                    }
                    8 => {
                        if self.hot.poll() && !self.reserved() {
                            self.toggle()
                        }
                    }
                    _ => {}
                },
                WM_RBUTTONDOWN | WM_MBUTTONDOWN if self.info.is_some() => {
                    let (x, y) = self.point(l);
                    self.dismiss_support_outside(x, y);
                }
                WM_RBUTTONUP => {
                    let (x, y) = self.point(l);
                    self.row_menu(x, y)
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let (x, y) = self.point(l);
                    self.press(x, y, m == WM_LBUTTONDBLCLK)
                }
                WM_LBUTTONUP => {
                    let (x, y) = self.point(l);
                    self.release(x, y)
                }
                WM_CAPTURECHANGED => {
                    self.row_drag = None;
                    if let Some((_, e)) = &mut self.interval {
                        e.dragging = false;
                    }
                    if let Some(c) = self.down.take() {
                        self.damage_control(c)
                    }
                    if let Some(panel) = &mut self.info {
                        panel.down = None;
                        self.sync_card_motion();
                        self.help_damage();
                    }
                    if let Some(p) = &mut self.popup {
                        p.drag = None;
                        p.editor.dragging = false;
                    }
                }
                WM_SETCURSOR if l as u16 == HTCLIENT as u16 && self.popup.is_some() => {
                    let p = self.popup.as_ref()?;
                    let mut pt = zeroed();
                    if GetCursorPos(&mut pt) != 0
                        && ScreenToClient(h, &mut pt) != 0
                        && p.list != List::Manage
                        && p.field().scaled(self.layout.scale).has(pt.x, pt.y)
                        && !p.erase().scaled(self.layout.scale).has(pt.x, pt.y)
                    {
                        SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                        return Some(1);
                    }
                    return None;
                }
                WM_SETCURSOR if l as u16 == HTCLIENT as u16 && self.info.is_some() => {
                    let mut cursor: POINT = zeroed();
                    if GetCursorPos(&mut cursor) != 0 && ScreenToClient(h, &mut cursor) != 0 {
                        let scale = self.layout.scale;
                        let link = self.help_link_at(
                            (cursor.x as f32 / scale) as i32,
                            (cursor.y as f32 / scale) as i32,
                        );
                        SetCursor(LoadCursorW(
                            null_mut(),
                            if link { IDC_HAND } else { IDC_ARROW },
                        ));
                        return Some(1);
                    }
                    return None;
                }
                WM_MOUSEMOVE => {
                    let (x, y) = self.point(l);
                    if !self.track_leave {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: h,
                            dwHoverTime: 32,
                        };
                        self.track_leave = TrackMouseEvent(&mut track) != 0;
                    }
                    self.motion(x, y)
                }
                WM_NCMOUSEMOVE if w == HTMAXBUTTON as usize => {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    let r = self.layout.at(Control::Maximize);
                    self.motion(r.x + 1, r.y + 1);
                    return None;
                }
                0x02a2 if self.hover == Some(Control::Maximize) => self.leave(),
                WM_NCMOUSEMOVE => {
                    if self.hover.is_some() {
                        self.leave();
                    }
                    return None;
                }
                0x02a3 if self.hover != Some(Control::Maximize) => self.leave(), // WM_MOUSELEAVE
                WM_MOUSEWHEEL => {
                    self.wheel += (w >> 16) as i16 as i32;
                    let n = self.wheel / 120;
                    self.wheel %= 120;
                    if n != 0 && self.info.is_none() {
                        self.scroll(n * 3)
                    }
                }
                WM_SETFOCUS => self.refresh_startup(),
                WM_ACTIVATEAPP if w != 0 => self.refresh_startup(),
                WM_ACTIVATEAPP if w == 0 => {
                    self.dismiss_support();
                    self.cancel_tip();
                    self.leave();
                    return None;
                }
                WM_CANCELMODE => {
                    self.cancel_tip();
                    self.leave();
                    if let Some(c) = self.down.take() {
                        self.damage_control(c)
                    }
                    if self.popup.is_some() {
                        self.close_popup()
                    }
                    return None;
                }
                WM_KILLFOCUS => {
                    self.reset_motion();
                    self.track_leave = false;
                    self.commit_interval();
                    if self.popup.is_some() {
                        self.close_popup();
                    }
                    self.down = None;
                    self.hover = None;
                    self.keyboard = false;
                    self.redraw()
                }
                WM_KEYDOWN => {
                    let k = w as u16;
                    if k == VK_CONTROL {
                        return Some(0);
                    }
                    if self.info.is_some() {
                        if l & (1 << 30) == 0 {
                            self.help_key(k);
                        }
                        return Some(0);
                    }
                    if self.popup.is_some() {
                        if l & (1 << 30) == 0 || !matches!(k, VK_ESCAPE | VK_RETURN | VK_TAB) {
                            self.key(k, l & (1 << 24) != 0)
                        }
                    } else if k == b'A' as u16 && GetKeyState(VK_CONTROL as i32) < 0 {
                        if let Some(n) = &mut self.profile_dialog {
                            n.select_all();
                            self.redraw()
                        } else if let Some(Control::Interval(i)) = self.focus
                            && self.available(Control::Interval(i))
                        {
                            let e = self.interval_editor(i);
                            e.anchor = 0;
                            e.caret = e.text.len();
                            self.redraw()
                        }
                    } else if k == b'V' as u16 && GetKeyState(VK_CONTROL as i32) < 0 {
                        self.paste();
                    } else if l & (1 << 30) == 0 || !matches!(k, VK_SPACE | VK_RETURN) {
                        self.key(k, l & (1 << 24) != 0);
                    }
                }
                WM_CHAR => {
                    let ch = w as u16;
                    if (0xd800..=0xdbff).contains(&ch) {
                        self.high = ch
                    } else {
                        let n = if self.high != 0 && (0xdc00..=0xdfff).contains(&ch) {
                            0x10000 + ((self.high as u32 - 0xd800) << 10) + (ch as u32 - 0xdc00)
                        } else {
                            ch as u32
                        };
                        self.high = 0;
                        if let Some(c) = char::from_u32(n) {
                            self.character(c)
                        }
                    }
                }
                WM_HOTKEY if w == 33 => {
                    if self.hot.registered(l) && !self.reserved() {
                        self.toggle()
                    }
                }
                WM_INPUT => {
                    let editing = self.tray.open()
                        || self.info.is_some()
                        || self.interval.is_some()
                        || self.popup.is_some()
                        || self.profile_dialog.is_some()
                        || self.file_job.is_some();
                    if self.hot.raw(l, editing)
                        // Consume key-up state, but never defer a pending-stop
                        // edge past the ACK as a fresh request to start.
                        && !self.stop_pending
                        && !self.reserved()
                        && self.popup.is_none()
                        && self.profile_dialog.is_none()
                    {
                        let intent = self.intent();
                        // Every queue error has the same recovery policy. Capture
                        // no OS error string and never retry by posting a toggle.
                        match self.activation.post(intent, self.stop_pending, |ticket| {
                            PostMessageW(h, TOGGLE, ticket, 0) != 0
                        }) {
                            Err(Intent::Stop) => self.stop_from_input(),
                            Err(Intent::Start { .. }) => self.warning(
                                "Не удалось передать команду запуска.",
                                "Could not queue the start command.",
                            ),
                            Ok(()) => {}
                        }
                    }
                    return None;
                }
                TOGGLE => self.dispatch_activation(w),
                tray::OBSERVE => {
                    self.observe_menu();
                }

                STATE => self.engine_event(),
                WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
                    match (m, w as u32) {
                        (WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT) => {
                            self.disconnected = true
                        }
                        (WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT) => {
                            self.disconnected = false
                        }
                        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => self.locked_session = true,
                        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => self.locked_session = false,
                        (WM_POWERBROADCAST, PBT_APMSUSPEND) => self.asleep = true,
                        (
                            WM_POWERBROADCAST,
                            PBT_APMRESUMEAUTOMATIC
                            | PBT_APMRESUMESUSPEND
                            | PBT_APMRESUMECRITICAL
                            | PBT_APMRESUMESTANDBY,
                        ) => {
                            // A critical resume can arrive without a suspend message.
                            if !self.suspended && w as u32 == PBT_APMRESUMECRITICAL {
                                self.pause_updates();
                                self.resume_updates();
                            }
                            self.asleep = false;
                        }
                        _ => return None,
                    }
                    let suspend = self.locked_session || self.asleep || self.disconnected;
                    if suspend != self.suspended {
                        self.activation.cancel_start();
                        self.suspended = suspend;
                        if suspend {
                            self.hot.clear(h);
                            self.reset_motion();
                            self.pause_updates();
                            if self.running {
                                // A Stop already requested before suspend must
                                // not be turned into a resumable pause.
                                let stopping = self.activation.queued == Some(Intent::Stop);
                                self.request_engine(worker::Command::Stop, stopping);
                                self.refresh_help();
                                self.sync_tray();
                            }
                        } else {
                            self.rebind();
                            if self.running {
                                self.request_engine(
                                    worker::Command::Start(
                                        self.cfg.active().clone(),
                                        self.pins[self.cfg.current].clone(),
                                    ),
                                    false,
                                );
                            }
                            self.resume_updates();
                            self.tray.resume(h, self.state, self.cfg.en);
                            self.worker.changed();
                        }
                        self.redraw();
                    }
                    return Some(1);
                }
                TRAY => match l as u32 & 0xffff {
                    WM_LBUTTONDBLCLK | 0x401 => self.restore(), // NIN_KEYSELECT
                    WM_CONTEXTMENU | WM_RBUTTONUP => {
                        if self.tray.open() {
                            return Some(0);
                        }
                        if self.profile_dialog.is_some() {
                            self.restore();
                            return Some(0);
                        }
                        self.end_help();
                        self.close_popup();
                        self.closing = None;
                        self.commit_interval();
                        self.reset_motion();
                        self.foot();
                        tray::menu(self);
                        self.worker.changed();
                    }
                    _ => {}
                },
                WM_QUERYENDSESSION => {
                    self.ending_session = true;
                    if self.running && !self.stop_pending {
                        self.request_engine(worker::Command::Stop, true);
                    }
                    self.commit_interval();
                    self.flush();
                    return Some(1);
                }
                WM_ENDSESSION if w == 0 => {
                    self.ending_session = false;
                    self.consider_install();
                }
                WM_ENDSESSION => {
                    self.ending_session = true;
                    if self.running && !self.stop_pending {
                        self.request_engine(worker::Command::Stop, true);
                    }
                    // There may be no further message pump. Bound the last
                    // chance to release owned input without any user prompts.
                    let start = std::time::Instant::now();
                    while self.stop_pending
                        && self.worker.status().is_none()
                        && start.elapsed().as_millis() < 160
                    {
                        std::thread::park_timeout(std::time::Duration::from_millis(4));
                    }
                    self.finish_close(true);
                }
                WM_CLOSE if self.file_job.is_some() => self.warning(
                    "Дождитесь завершения работы с файлом.",
                    "Wait for the profile file operation to finish.",
                ),
                WM_CLOSE if self.profile_dialog.is_some() => {
                    self.profile_dialog = None;
                    self.redraw();
                }
                WM_CLOSE => {
                    self.tray.dismiss();
                    self.exiting = true;
                    let confirmed = matches!(self.state, 3 | 5)
                        && self
                            .unconfirmed
                            .is_some_and(|t| (400..=4000).contains(&t.elapsed().as_millis()));
                    if confirmed
                        || !self.running && self.worker.status() == Some(0) && self.state != 3
                    {
                        self.finish_close(false);
                    } else if !self.stop_pending
                        && !self.request_engine(worker::Command::Stop, true)
                    {
                        self.close_failed();
                    }
                }
                _ => return None,
            }
            Some(0)
        }
    }
    fn close_failed(&mut self) {
        self.exiting = false;
        if self.hidden {
            self.restore();
        }
        self.end_help();
        self.close_popup();
        self.warning("Отпускание не подтверждено. Для выхода с риском залипания закройте окно повторно в течение 4 секунд.",
            "Release unconfirmed. To exit with possible stuck input, close again within 4 seconds.");
        self.unconfirmed = Some(std::time::Instant::now());
    }
    fn finish_close(&mut self, session: bool) {
        let h = self.h;
        self.stop_watch();
        self.tray.dismiss();
        unsafe {
            self.commit_interval();
            self.remember();
            let confirmed = self.confirm_exit;
            if !self.flush() && !session && !confirmed {
                if self.hidden {
                    self.restore()
                }
                self.end_help();
                self.close_popup();
                self.warning("Не удалось сохранить настройки. Повторите закрытие в течение 5 секунд для выхода без сохранения.",
                            "Save failed. Close again within 5 seconds to exit without saving.");
                self.confirm_exit = true;
                SetTimer(h, 3, 5000, None);
                self.exiting = false;
                return;
            }
            self.hot.clear(h);
            self.tray.remove(h);
            DestroyWindow(h);
        }
    }
    fn paste(&mut self) {
        unsafe {
            use windows_sys::Win32::System::{DataExchange::*, Memory::*};
            if !self.tray.open()
                && self.profile_dialog.is_none()
                && self.popup.is_none()
                && !matches!(self.focus, Some(Control::Interval(_)))
            {
                return;
            }
            if OpenClipboard(self.h) == 0 {
                return;
            }
            let b = GetClipboardData(13);
            if !b.is_null() {
                let p = GlobalLock(b) as *const u16;
                if !p.is_null() {
                    let units = std::slice::from_raw_parts(p, (GlobalSize(b) / 2).min(256));
                    let terminated = units.contains(&0);
                    let s = text(units);
                    GlobalUnlock(b);
                    if self.tray.open() {
                        self.tray.insert(&s);
                    } else if let Some(n) = self.profile_dialog.as_mut() {
                        n.insert(s.trim());
                        self.damage(self.modal());
                    } else if let Some(menu) = &mut self.popup {
                        if menu.list != List::Manage {
                            let old = menu.box_;
                            menu.insert(&s);
                            self.repaint_menu(old);
                        }
                    } else if let Some(Control::Interval(i)) = self.focus {
                        self.paste_interval(i, if terminated { &s } else { "…" });
                    }
                }
            }
            CloseClipboard();
        }
    }
}

#[cfg(test)]
mod activation_tests {
    use super::{
        Activation,
        Intent::{self, Start, Stop},
    };
    const START: Intent = Start { profile: 1, hot: 2 };

    #[test]
    fn post_failure_is_fail_closed_and_recovers() {
        let mut a = Activation::default();
        for _ in 0..2 {
            assert_eq!(a.post(START, false, |_| false), Err(START));
            assert_eq!(a.take(a.ticket, START), None);
        }
        a.post(START, false, |_| true).unwrap();
        assert_eq!(a.take(a.ticket, START), Some(START));
        assert_eq!(a.take(a.ticket, START), None);
    }

    #[test]
    fn failed_stop_posts_request_one_direct_stop_even_if_waiting_or_holding() {
        for (state, holds) in [(1, 0), (2, 0), (1, 3), (5, 1), (6, 0)] {
            let mut a = Activation::default();
            let mut stopping = false;
            let mut stops = 0;
            for _ in 0..3 {
                if a.post(Stop, stopping, |_| false) == Err(Stop) {
                    stops += 1;
                    stopping = true;
                }
                assert_eq!(a.take(a.ticket, START), None);
            }
            assert_eq!(stops, 1, "{state} {holds}");
            a.post(START, true, |_| panic!("posted while pending"))
                .unwrap();
            assert_eq!(a.queued, None);
        }
    }

    #[test]
    fn stop_owns_ticket_until_dispatch_or_other_stop() {
        let mut a = Activation::default();
        a.post(Stop, false, |_| true).unwrap();
        let late = a.ticket;
        a.post(Stop, false, |_| panic!("duplicate")).unwrap();
        a.cancel_start();
        assert_eq!(a.take(late, Stop), Some(Stop));
        assert_eq!(a.take(late, START), None);
        a.post(START, false, |_| true).unwrap();
        assert_eq!(a.take(late, START), None);
        assert_eq!(a.take(a.ticket, START), Some(START));
        a.post(Stop, false, |_| true).unwrap();
        assert_eq!(a.take(a.ticket, START), None);
    }

    #[test]
    fn context_changes_cancel_unstarted_tickets() {
        for changed in [
            Start { profile: 0, hot: 2 },
            Start { profile: 1, hot: 1 },
            Stop,
        ] {
            let mut a = Activation::default();
            a.post(START, false, |_| true).unwrap();
            assert_eq!(a.take(a.ticket, changed), None);
            a.post(START, false, |_| true).unwrap();
            a.cancel_start(); // same-index target replacement, suspend or close
            assert_eq!(a.take(a.ticket, START), None);
        }
    }

    #[test]
    fn rapid_edges_do_not_cross_ack_boundary() {
        for n in [1, 2, 3, 5, 10] {
            for interval in [1, 5, 10, 20, 50, 100] {
                let mut a = Activation::default();
                let mut posted = Vec::new();
                for i in 0..n {
                    let time = i * interval;
                    if time < 15 {
                        a.post(Stop, false, |id| {
                            posted.push(id);
                            true
                        })
                        .unwrap();
                    } else {
                        if a.queued.is_some() {
                            assert_eq!(a.take(posted[0], Stop), Some(Stop));
                        }
                        a.post(Stop, true, |_| panic!("pending")).unwrap();
                    }
                }
                assert_eq!(posted.len(), 1);
                if a.queued.is_some() {
                    assert_eq!(a.take(posted[0], Stop), Some(Stop));
                }
                assert_eq!(a.take(posted[0], START), None);
                a.post(START, false, |_| true).unwrap();
                let first = a.ticket;
                a.post(START, false, |_| panic!("cancel initial start"))
                    .unwrap();
                assert_eq!(a.take(first, START), None);
                a.post(START, false, |_| true).unwrap();
                assert_eq!(a.take(a.ticket, START), Some(START));
            }
        }
    }
}

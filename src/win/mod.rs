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
mod input;
mod language;
mod paint;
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
use std::cell::RefCell;
use windows_sys::Win32::{System::Com::*, UI::HiDpi::*};
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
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
        let Ok((store, mut cfg)) = registry::Store::open() else {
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
        let mon = if left == i32::MIN {
            MonitorFromWindow(null_mut(), MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST)
        };
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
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
                "Ошибка запуска таймера"
            });
            DestroyWindow(hwnd);
            return;
        };
        if cfg.rect[0] == i32::MIN {
            cfg.rect[0] = x;
            cfg.rect[1] = y;
        }
        let warning = store.warning;
        let startup_warning = store.migrate_startup().is_err();
        let mut a = App {
            h: hwnd,
            cfg,
            store,
            worker,
            hot: Default::default(),
            layout: Default::default(),
            reflow: None,
            canvas: None,
            focus: None,
            hover: None,
            down: None,
            keyboard: false,
            running: false,
            state: 0,
            startup: registry::startup(),
            processes: Vec::new(),
            scan: None,
            rescan: false,
            file_job: None,
            confirm_exit: false,
            pins: std::array::from_fn(|_| Default::default()),
            popup: None,
            badge: Badge::Neutral,
            profile_dialog: None,
            interval: None,
            interval_invalid: false,
            notice: String::new(),
            info: None,
            updates: updates::Updates::new(),
            dirty: false,
            save_attempt: 0,
            wheel: 0,
            track_leave: false,
            hidden: false,
            tracking: false,
            taskmsg: tray.explorer,
            restoremsg: tray.restore,
            tray,
            suspended: false,
            asleep: false,
            locked_session: false,
            high: 0,
            tip: None,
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
                a.warning(
                    "Проверьте автозагрузку Windows. Не удалось перенести запись.",
                    "Check Windows startup. The entry could not be migrated.",
                );
            } else if warning {
                a.warning(
                    "Восстановлены доступные настройки. Повреждённые данные пропущены.",
                    "Recovered available settings. Invalid data was skipped.",
                );
            }
        }
        let show = !a.hidden;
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
            UpdateWindow(hwnd);
        }
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(hwnd, 0);
        boot.ready();
        let mut msg = zeroed();
        let access = access::service();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message != WM_KEYDOWN
                || msg.wParam != VK_SPACE as usize
                || APP.with(|v| {
                    v.borrow()
                        .as_ref()
                        .is_some_and(|a| a.profile_dialog.is_some() || a.popup.is_some())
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
                y: APP.with(|slot| {
                    slot.try_borrow()
                        .ok()
                        .and_then(|app| {
                            app.as_ref()
                                .map(|a| Layout::min_height(a.cfg.active().rows.len()))
                        })
                        .unwrap_or(700)
                }) * dpi
                    / 96,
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
        let result = APP.with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                // A native file dialog may run its own message loop. Keep the
                // channel wakeup until the outer command returns.
                if m == UPDATE || m == BACKGROUND || m == RECONSIDER {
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
            let result = app.handle(m, w, l);
            if was_editing
                && !app.editing()
                && app.updates.ready.is_some()
                && m != WM_CLOSE
                && m != WM_ENDSESSION
            {
                app.consider_install();
            }
            if UPDATE_DEFERRED.replace(false) {
                PostMessageW(h, UPDATE, 0, 0);
                PostMessageW(h, BACKGROUND, 0, 0);
                PostMessageW(h, RECONSIDER, 0, 0);
            }
            result
        });
        // Present the pressed state even for a fast click.
        if matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) && result.is_some() {
            UpdateWindow(h);
        }
        match result {
            Some(v) => v,
            None => DefWindowProcW(h, m, w, l),
        }
    }
}
impl App {
    // Navigation inside a popup must not also trigger a global action.
    fn reserved(&self) -> bool {
        (self.tray.open() || self.info.is_some())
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
            if self.updates.locked()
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
                    self.observe_help();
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
                RELEASED => self.released(w == 0),
                WM_PAINT => {
                    let regions = renderer::update_regions(h);
                    let mut ps = zeroed();
                    let dc = BeginPaint(h, &mut ps);
                    if !dc.is_null() {
                        self.paint(dc, ps.rcPaint, regions.as_slice());
                    }
                    EndPaint(h, &ps);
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
                    self.sync_tray();
                    self.redraw()
                }
                WM_EXITSIZEMOVE => self.remember(),
                WM_SYSCOMMAND if w & 0xfff0 == SC_MINIMIZE as usize => {
                    self.hide();
                    if !self.hidden {
                        return None;
                    }
                }
                WM_TIMER => match w {
                    files::SCAN | files::TRANSFER => self.complete_io(),
                    files::UPDATE_JOB => self.update_event(),
                    updates::TIMER => self.scheduled_check(),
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
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let (x, y) = self.point(l);
                    self.press(x, y, m == WM_LBUTTONDBLCLK)
                }
                WM_LBUTTONUP => {
                    let (x, y) = self.point(l);
                    self.release(x, y)
                }
                WM_CAPTURECHANGED => {
                    if let Some(c) = self.down.take() {
                        self.damage_control(c)
                    }
                    if let Some(panel) = &mut self.info {
                        panel.down = None;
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
                    if n != 0 {
                        if self.info.is_some() {
                            self.help_scroll(-n * 66)
                        } else {
                            self.scroll(n * 3)
                        }
                    }
                }
                WM_ACTIVATEAPP if w == 0 => {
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
                            self.interval_invalid = false;
                            self.interval = Some((i, String::new()));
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
                    if self.hot.registered(l) {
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
                        && !self.reserved()
                        && self.popup.is_none()
                        && self.profile_dialog.is_none()
                    {
                        // Discard queued edges after a profile or shortcut change.
                        PostMessageW(h, TOGGLE, self.cfg.active().hot, self.cfg.current as isize);
                    }
                    return None;
                }
                TOGGLE => {
                    if w == self.cfg.active().hot
                        && l as usize == self.cfg.current
                        && (self.interval.is_none() || w == MIDDLE)
                        && !self.suspended
                    {
                        self.toggle()
                    }
                }
                tray::OBSERVE => {
                    self.observe_menu();
                    self.observe_help();
                }
                WM_SETFOCUS => {
                    self.observe_help();
                }
                STATE => {
                    if w == 3 {
                        self.running = false;
                        self.released(false);
                        self.reset_install();
                        self.state = 0;
                        self.sync_tray();
                        self.refresh_help();
                        self.warning(
                            "Сбой таймера. Перезапустите программу.",
                            "Timer failure. Restart the app.",
                        );
                        self.redraw()
                    } else if (self.running && w != 0 && !self.suspended)
                        || w == 5
                        || (self.state == 5 && w == 0)
                    {
                        self.state = if w == 0 && self.running { 2 } else { w };
                        self.refresh_help();
                        self.sync_tray();
                        let d = self.layout.right;
                        self.damage(rect(d.x, d.y, d.w, 50));
                    } else if !self.running && w == 0 {
                        self.refresh_help();
                    }
                }
                WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
                    match (m, w as u32) {
                        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => self.locked_session = true,
                        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => self.locked_session = false,
                        (WM_POWERBROADCAST, PBT_APMSUSPEND) => self.asleep = true,
                        (
                            WM_POWERBROADCAST,
                            PBT_APMRESUMEAUTOMATIC
                            | PBT_APMRESUMESUSPEND
                            | PBT_APMRESUMECRITICAL
                            | PBT_APMRESUMESTANDBY,
                        ) => self.asleep = false,
                        _ => return None,
                    }
                    let suspend = self.locked_session || self.asleep;
                    if suspend != self.suspended {
                        self.suspended = suspend;
                        if suspend {
                            self.hot.clear(h);
                            self.reset_motion();
                            self.pause_updates();
                            if self.running {
                                self.worker.send(worker::Command::Stop);
                                self.state = 2;
                                self.refresh_help();
                                self.sync_tray();
                            }
                        } else {
                            self.rebind();
                            if self.running {
                                self.worker.send(worker::Command::Start(
                                    self.cfg.active().clone(),
                                    self.pins[self.cfg.current].clone(),
                                ));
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
                        self.commit_interval();
                        self.reset_motion();
                        self.foot();
                        tray::menu(self);
                        self.worker.changed();
                    }
                    _ => {}
                },
                WM_QUERYENDSESSION => {
                    self.commit_interval();
                    self.flush();
                    return Some(1);
                }
                WM_CLOSE if self.file_job.is_some() => self.warning(
                    "Дождитесь завершения работы с файлом.",
                    "Wait for the profile file operation to finish.",
                ),
                WM_CLOSE if self.profile_dialog.is_some() => {
                    self.profile_dialog = None;
                    self.redraw();
                }
                WM_CLOSE | WM_ENDSESSION if m == WM_CLOSE || w != 0 => {
                    self.tray.dismiss();
                    self.worker.send(worker::Command::Stop);
                    self.running = false;
                    self.state = 0;
                    self.sync_tray();
                    self.commit_interval();
                    self.remember();
                    let confirmed = self.confirm_exit;
                    if !self.flush() && m == WM_CLOSE && !confirmed {
                        if self.hidden {
                            self.restore()
                        }
                        self.end_help();
                        self.close_popup();
                        self.warning("Не удалось сохранить настройки. Повторите закрытие в течение 5 секунд для выхода без сохранения.",
                            "Save failed. Close again within 5 seconds to exit without saving.");
                        self.confirm_exit = true;
                        SetTimer(h, 3, 5000, None);
                        return Some(0);
                    }
                    self.hot.clear(h);
                    self.tray.remove(h);
                    DestroyWindow(h);
                }
                _ => return None,
            }
            Some(0)
        }
    }
    fn paste(&mut self) {
        unsafe {
            use windows_sys::Win32::System::{DataExchange::*, Memory::*};
            if self.profile_dialog.is_none()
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
                    if let Some(n) = self.profile_dialog.as_mut() {
                        n.insert(s.trim());
                        self.damage(self.modal());
                    } else if let Some(menu) = &mut self.popup {
                        if menu.list != List::Manage {
                            let old = menu.box_;
                            menu.insert(&s);
                            self.repaint_menu(old);
                        }
                    } else if let Some(Control::Interval(i)) = self.focus {
                        self.paste_interval(i, if terminated { &s } else { "" });
                    }
                }
            }
            CloseClipboard();
        }
    }
}

use super::*;
use windows_sys::Win32::UI::Shell::*;
pub struct Tray {
    pub shown: bool,
    last: Option<(usize, bool, u32)>,
    icons: RefCell<[Option<(i32, Icon)>; 10]>,
    menu: Option<Menu>,
    pub explorer: u32,
    pub restore: u32,
}
pub(super) fn tray_status(state: usize, en: bool) -> &'static str {
    match state {
        3 => return ["Ошибка ввода", "Engine error"][en as usize],
        6 => return ["Запуск…", "Starting…"][en as usize],
        7 => return ["Остановка…", "Stopping…"][en as usize],
        4 => return ["Ввод заблокирован", "Input blocked"][en as usize],
        5 => return ["Сбой отпускания", "Release failed"][en as usize],
        _ => {}
    }
    [
        ["Остановлен", "Stopped"],
        ["Работает", "Running"],
        ["Ожидание окна", "Waiting for window"],
    ][state.min(2)][en as usize]
}
impl Tray {
    pub fn new() -> Self {
        unsafe {
            Self {
                shown: false,
                last: None,
                icons: Default::default(),
                menu: None,
                explorer: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                restore: RegisterWindowMessageW(
                    wide("TenKeyClicker.Project.RestoreExisting").as_ptr(),
                ),
            }
        }
    }
    // Roles 1..6 are drawn on the canvas. Shell roles have a separate
    // size, so exposing Help never invalidates an icon used by the shell.
    pub fn icon(&self, role: usize, size: i32, scale: f32) -> HICON {
        let pixels = (size as f32 * scale).round().max(1.) as i32;
        let mut cache = self.icons.borrow_mut();
        let slot = &mut cache[role];
        if let Some((px, icon)) = slot
            && *px == pixels
        {
            return icon.0;
        }
        let id = if role >= 7 { role - 5 } else { role };
        unsafe {
            let inst = GetModuleHandleW(null());
            let raw = LoadImageW(inst, id as _, IMAGE_ICON, pixels, pixels, LR_DEFAULTCOLOR);
            if raw.is_null() {
                return LoadIconW(inst, id as _);
            }
            *slot = Some((pixels, Icon(raw)));
            raw
        }
    }
    pub fn update(&mut self, h: HWND, state: usize, en: bool) -> bool {
        self.repaint();
        unsafe {
            let dpi = GetDpiForWindow(h).max(96);
            let key = (state, en, dpi);
            if self.shown && self.last == Some(key) {
                return true;
            }
            let mut n: NOTIFYICONDATAW = zeroed();
            n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = h;
            n.uID = 1;
            n.uCallbackMessage = TRAY;
            n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
            n.hIcon = self.icon(7 + state.min(2), 16, dpi as f32 / 96.);
            let status = tray_status(state, en);
            for (d, x) in n
                .szTip
                .iter_mut()
                .zip(format!("{NAME} — {status}").encode_utf16())
            {
                *d = x;
            }
            // A shell restart can race a state change or leave an existing entry.
            // Retry the alternate operation once, without timers or polling.
            let (first, retry) = if self.shown {
                (NIM_MODIFY, NIM_ADD)
            } else {
                (NIM_ADD, NIM_MODIFY)
            };
            let op = if Shell_NotifyIconW(first, &n) != 0 {
                first
            } else if Shell_NotifyIconW(retry, &n) != 0 {
                retry
            } else {
                return false;
            };
            if op == NIM_ADD {
                n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &n);
            }
            self.shown = true;
            self.last = Some(key);
            true
        }
    }
    pub fn resume(&mut self, h: HWND, state: usize, en: bool) {
        self.last = None;
        self.update(h, state, en);
    }
    pub fn remove(&mut self, h: HWND) {
        self.dismiss();
        if self.shown {
            unsafe {
                let mut n: NOTIFYICONDATAW = zeroed();
                n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
                n.hWnd = h;
                n.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &n);
                self.shown = false;
            }
        }
    }
}

use renderer::Canvas;
use theme::Theme;

const LAST_SETTING: usize = FIRST_SETTING + SETTING_COUNT - 1;
const THEME_ROW: usize = LAST_SETTING + 1;
const LANG_ROW: usize = THEME_ROW + 1;
const EXIT_ROW: usize = LANG_ROW + 1;
const PROFILE: usize = EXIT_ROW + 1;
const PROCESS: usize = PROFILE + 1;
const HOTKEY: usize = PROCESS + 1;
const COUNT: usize = HOTKEY + 1;
const ENGLISH: usize = COUNT;
const DARK: usize = COUNT + 1;
const LEAF: usize = FIRST_SETTING + LOW_LOAD_SETTING;
pub(super) const FIRST_SETTING: usize = 2;
const CLASS: &str = "HecLoopTrayPopup";
struct Menu {
    hwnd: HWND,
    anchor: POINT,
    watch: Option<Watch>,
    presence: processes::Presence,
    size: Rect,
    scale: f32,
    canvas: Option<Canvas>,
    hover: Option<usize>,
    down: Option<usize>,
    keyboard: bool,
    tip: Option<std::time::Instant>,
    motion: Motion,
    ticking: bool,
}
impl Menu {
    fn animate(&mut self, part: Part, on: bool, ms: u64) {
        if !self.motion.enabled {
            return;
        }
        self.motion.animate(part, on, ms, std::time::Instant::now());
        if !self.ticking {
            self.ticking = unsafe { SetTimer(self.hwnd, MOTION, 15, None) != 0 };
            if !self.ticking {
                self.motion.reset()
            }
        }
    }
    fn tick(&mut self) {
        let now = std::time::Instant::now();
        self.motion.tick(now, |part| unsafe {
            let i = match part {
                Part::TrayRow(i) => i,
                Part::Toggle(Control::Setting(i)) => i + FIRST_SETTING,
                _ => {
                    InvalidateRect(self.hwnd, null(), 0);
                    return;
                }
            };
            InvalidateRect(
                self.hwnd,
                &renderer::native(row(i).inset(-2).scaled(self.scale)),
                0,
            );
        });
        if self.motion.delay(now).is_none() {
            unsafe {
                KillTimer(self.hwnd, MOTION);
            }
            self.ticking = false;
        }
    }
}

use std::cell::Cell;
use windows_sys::Win32::UI::Accessibility::*;
pub(super) const OBSERVE: u32 = WM_APP + 6;
thread_local! {
    static OBSERVER:Cell<HWND>=const{Cell::new(null_mut())};
    static QUEUED:Cell<bool>=const{Cell::new(false)};
}
pub(super) struct Watch([HWINEVENTHOOK; 2]);
unsafe extern "system" fn observe(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    obj: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    unsafe {
        if h.is_null() || obj != 0 || child != 0 {
            return;
        }
        if event >= EVENT_OBJECT_CREATE
            && event != EVENT_OBJECT_DESTROY
            && GetAncestor(h, GA_ROOT) != h
        {
            return;
        }
        let dest = OBSERVER.get();
        if !dest.is_null() && !QUEUED.replace(true) && PostMessageW(dest, OBSERVE, 0, 0) == 0 {
            QUEUED.set(false);
        }
    }
}
impl Watch {
    pub(super) fn new(owner: HWND) -> Self {
        OBSERVER.set(owner);
        QUEUED.set(false);
        Self(
            [
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            ]
            .map(|(first, last)| unsafe {
                SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(observe),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            }),
        )
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        OBSERVER.set(null_mut());
        for hook in self.0 {
            if !hook.is_null() {
                unsafe {
                    UnhookWinEvent(hook);
                }
            }
        }
    }
}
impl App {
    pub fn observe_menu(&mut self) {
        QUEUED.set(false);
        let Some(m) = &mut self.tray.menu else {
            return;
        };
        let mode = &self.cfg.active().target;
        if matches!(mode, Binding::Diablo | Binding::Poe) {
            m.watch.get_or_insert_with(|| Watch::new(self.h));
        } else {
            m.watch = None;
            m.presence = processes::Presence::Missing;
            return;
        }
        let presence = processes::Presence::detect(mode, &self.pins[self.cfg.current]);
        if m.presence != presence {
            m.presence = presence;
            self.tray.repaint();
        }
    }
}
impl Tray {
    pub fn open(&self) -> bool {
        self.menu.is_some()
    }
    pub fn dismiss(&mut self) {
        if let Some(m) = self.menu.take() {
            unsafe {
                if GetCapture() == m.hwnd {
                    ReleaseCapture();
                }
                DestroyWindow(m.hwnd);
                let owner = processes::OWNER.load(std::sync::atomic::Ordering::Relaxed) as HWND;
                if !owner.is_null() {
                    PostMessageW(owner, RECONSIDER, 0, 0);
                }
            }
        }
    }
    pub(super) fn repaint_language(&self) {
        if let Some(m) = &self.menu {
            unsafe {
                InvalidateRect(
                    m.hwnd,
                    &renderer::native(segment_rect(LANG_ROW).inset(-3).scaled(m.scale)),
                    0,
                );
            }
        }
    }
    pub(super) fn repaint(&self) {
        if let Some(m) = &self.menu {
            unsafe {
                InvalidateRect(m.hwnd, null(), 0);
            }
        }
    }
}
fn placement(pt: POINT) -> Option<(Rect, f32)> {
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut info) == 0 {
            return None;
        }
        let w = info.rcWork;
        let work = rect(w.left, w.top, w.right - w.left, w.bottom - w.top);
        if work.w < 1 || work.h < 1 {
            return None;
        }
        let mut dpi = 0;
        let mut dy = 0;
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy) < 0 {
            dpi = GetDpiForSystem();
        }
        Some(place_menu(work, (pt.x, pt.y), dpi))
    }
}
fn shape(h: HWND, r: Rect, s: f32) {
    unsafe {
        let k = (24. * s).round() as i32;
        let region = CreateRoundRectRgn(0, 0, r.w + 1, r.h + 1, k, k);
        if !region.is_null() && SetWindowRgn(h, region, 0) == 0 {
            DeleteObject(region);
        }
    }
}
pub fn menu(a: &mut App) {
    a.tray.dismiss();
    unsafe {
        let mut pt = zeroed();
        if GetCursorPos(&mut pt) == 0 {
            return;
        }
        let Some((r, scale)) = placement(pt) else {
            a.restore();
            return;
        };
        let name = wide(CLASS);
        let inst = GetModuleHandleW(null());
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        if GetClassInfoExW(inst, name.as_ptr(), &mut wc) == 0 {
            wc.lpfnWndProc = Some(popup);
            wc.hIcon = LoadIconW(inst, 1 as _);
            wc.lpszClassName = name.as_ptr();
            wc.hInstance = inst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            if RegisterClassExW(&wc) == 0 {
                a.restore();
                return;
            }
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            name.as_ptr(),
            wide(NAME).as_ptr(),
            WS_POPUP,
            r.x,
            r.y,
            r.w,
            r.h,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if h.is_null() {
            a.restore();
            return;
        }
        shape(h, r, scale);
        a.tray.menu = Some(Menu {
            hwnd: h,
            anchor: pt,
            watch: None,
            presence: Default::default(),
            size: r,
            scale,
            canvas: None,
            hover: None,
            down: None,
            keyboard: false,
            tip: None,
            motion: Motion::default(),
            ticking: false,
        });
        if let Some(menu) = a.tray.menu.as_mut() {
            menu.motion.enabled = animations();
            menu.animate(Part::Menu, true, 120);
        }
        // Initialize the backing bitmap while the popup is still hidden.
        a.observe_menu();
        let dc = GetDC(h);
        if !dc.is_null() {
            if let Some(mut canvas) = Canvas::new(dc, r.w, r.h, scale) {
                canvas.frame(dc, rect(0, 0, r.w, r.h), |g| draw(a, g));
                if let Some(menu) = &mut a.tray.menu {
                    menu.canvas = Some(canvas);
                }
            }
            ReleaseDC(h, dc);
        }
        ShowWindow(h, SW_SHOW);
        if let Some(canvas) = a.tray.menu.as_ref().and_then(|m| m.canvas.as_ref()) {
            canvas.present_first(h);
        }
        SetForegroundWindow(h);
        SetFocus(h);
        SetCapture(h);
        InvalidateRect(h, null(), 0);
    }
}
fn row(i: usize) -> Rect {
    let (y, height) = match i {
        0 => (6, 40),
        PROFILE..=HOTKEY => (49 + 25 * (i - PROFILE) as i32, 25),
        1 => (130, 40),
        FIRST_SETTING..=LAST_SETTING => (
            180 + 29 * (i - FIRST_SETTING) as i32
                + 26 * match i - FIRST_SETTING {
                    0..=2 => 1,
                    3 => 2,
                    _ => 3,
                },
            29,
        ),
        THEME_ROW | DARK => (501, 36),
        LANG_ROW | ENGLISH => (538, 36),
        _ => (585, 36),
    };
    rect(10, y, MENU_WIDTH - 20, height)
}
fn control(i: usize) -> Option<Control> {
    match i {
        PROFILE => Some(Control::Profile),
        PROCESS => Some(Control::Process),
        HOTKEY => Some(Control::Hot),
        1 => Some(Control::Start),
        FIRST_SETTING..=LAST_SETTING => Some(Control::Setting(i - FIRST_SETTING)),
        THEME_ROW | DARK => Some(Control::Theme(i == DARK)),
        LANG_ROW | ENGLISH => Some(Control::Lang(i == ENGLISH)),
        _ => None,
    }
}
fn allowed(i: usize, a: &App) -> bool {
    control(i).is_none_or(|c| a.available(c))
}
fn perform(a: &mut App, i: usize) {
    if !allowed(i, a) {
        return;
    }
    match i {
        0 => a.restore(),
        PROFILE..=HOTKEY => {
            a.restore();
            if let Some(c) = control(i) {
                a.click(c)
            }
        }
        1 => {
            a.tray.dismiss();
            a.toggle();
        }
        EXIT_ROW => unsafe {
            a.tray.dismiss();
            PostMessageW(a.h, WM_CLOSE, 0, 0);
        },
        _ => {
            if let Some(c) = control(i) {
                let before: [bool; SETTING_COUNT] = std::array::from_fn(|j| a.option(j));
                let dark = a.cfg.dark;
                a.click(c);
                let after: [bool; SETTING_COUNT] = std::array::from_fn(|j| a.option(j));
                if let Some(menu) = a.tray.menu.as_mut() {
                    if dark != a.cfg.dark {
                        menu.animate(Part::Palette, a.cfg.dark, 150);
                    }
                    for (j, on) in after.into_iter().enumerate() {
                        if on != before[j] {
                            menu.animate(Part::Toggle(Control::Setting(j)), on, 150);
                        }
                    }
                }
                if i <= 4 {
                    a.observe_menu();
                }
                a.tray.repaint();
            }
        }
    }
}
fn tip_rect(hover: Option<usize>) -> Rect {
    if hover == Some(LEAF) {
        rect(10, row(LEAF).y + 36, MENU_WIDTH - 20, 106)
    } else {
        rect(MENU_WIDTH - 167, 580, 146, 30)
    }
}
fn segment_rect(i: usize) -> Rect {
    rect(MENU_WIDTH - 116, row(i).y + 2, 96, 32)
}
fn hit(m: &Menu, l: LPARAM) -> (bool, Option<usize>) {
    let x = l as i16 as i32;
    let y = (l >> 16) as i16 as i32;
    let inside = rect(0, 0, m.size.w, m.size.h).has(x, y);
    (
        inside,
        (0..COUNT)
            .find(|&i| row(i).scaled(m.scale).has(x, y))
            .and_then(|i| {
                if !matches!(i, THEME_ROW | LANG_ROW) {
                    return Some(i);
                }
                let lang = segment_rect(i).scaled(m.scale);
                lang.has(x, y).then_some(if x < lang.x + lang.w / 2 {
                    i
                } else if i == THEME_ROW {
                    DARK
                } else {
                    ENGLISH
                })
            }),
    )
}
fn step(a: &App, current: Option<usize>, back: bool) -> usize {
    let delta = if back { COUNT - 1 } else { 1 };
    let mut i = current
        .map(|i| match i {
            ENGLISH => LANG_ROW,
            DARK => THEME_ROW,
            _ => i,
        })
        .unwrap_or(if back { 0 } else { COUNT - 1 });
    for _ in 0..COUNT {
        i = (i + delta) % COUNT;
        if allowed(i, a) {
            return i;
        }
    }
    0
}
// A modal Windows dialog may pump WM_CLOSE during a settings change.
// Defer until the outer dispatch returns, without reposting into a modal loop.
thread_local! {static DEFERRED: std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};}
pub fn finish_close() {
    let h = DEFERRED.with(|v| v.replace(null_mut()));
    if !h.is_null() {
        APP.with(|app| {
            if let Some(a) = app.borrow_mut().as_mut()
                && a.tray.menu.as_ref().is_some_and(|m| m.hwnd == h)
            {
                a.tray.dismiss();
            }
        });
    }
}
unsafe extern "system" fn popup(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED | WM_DISPLAYCHANGE => {
                // Win32 can re-enter here during activation or teardown.
                PostMessageW(h, WM_CLOSE, 0, 0);
                return 0;
            }
            WM_ACTIVATEAPP if w == 0 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            WM_ACTIVATE if w as u16 == WA_INACTIVE as u16 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
        let handled = APP.with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                if msg == WM_PAINT {
                    ValidateRect(h, null());
                    return true;
                }
                if msg == WM_CLOSE {
                    DEFERRED.with(|v| v.set(h));
                    return true;
                }
                return false;
            };
            let Some(a) = slot.as_mut() else {
                return false;
            };
            let Some(m) = a.tray.menu.as_mut().filter(|m| m.hwnd == h) else {
                return false;
            };
            match msg {
                WM_CLOSE => a.tray.dismiss(),
                WM_DPICHANGED | WM_SETTINGCHANGE => {
                    if let Some((r, s)) = placement(m.anchor) {
                        m.size = r;
                        m.scale = s;
                        m.canvas = None;
                        SetWindowPos(h, HWND_TOPMOST, r.x, r.y, r.w, r.h, SWP_NOACTIVATE);
                        shape(h, r, s);
                        InvalidateRect(h, null(), 0);
                    } else {
                        a.tray.dismiss();
                    }
                }
                WM_PAINT => {
                    let mut ps = zeroed();
                    let dc = BeginPaint(h, &mut ps);
                    if !dc.is_null() {
                        let area = ps.rcPaint;
                        let damage = rect(
                            area.left,
                            area.top,
                            area.right - area.left,
                            area.bottom - area.top,
                        );
                        if let Some(mut canvas) = m
                            .canvas
                            .take()
                            .or_else(|| Canvas::new(dc, m.size.w, m.size.h, m.scale))
                        {
                            let recovered = canvas.recover(dc);
                            let direct = canvas.direct();
                            canvas.frame(dc, damage, |g| draw(a, g));
                            if recovered || direct != canvas.direct() {
                                InvalidateRect(h, null(), 0);
                            }
                            if let Some(m) = a.tray.menu.as_mut() {
                                m.canvas = Some(canvas)
                            }
                        } else {
                            PostMessageW(h, WM_CLOSE, 0, 0);
                        }
                    }
                    EndPaint(h, &ps);
                }
                WM_TIMER if w == MOTION => m.tick(),
                WM_TIMER if w == 10 => {
                    if let Some(due) = m.tip
                        && std::time::Instant::now() >= due
                    {
                        let ms = due.elapsed().as_millis();
                        if !animations() || ms >= 125 {
                            KillTimer(h, 10);
                            m.tip = Some(
                                std::time::Instant::now() - std::time::Duration::from_millis(150),
                            );
                        } else {
                            SetTimer(h, 10, 15, None);
                        }
                        InvalidateRect(
                            h,
                            &renderer::native(tip_rect(m.hover).inset(-2).scaled(m.scale)),
                            0,
                        );
                    }
                }
                WM_MOUSEMOVE => {
                    let (_, hover) = hit(m, l);
                    if m.hover != hover || m.keyboard {
                        KillTimer(h, 10);
                        if m.tip.take().is_some() {
                            InvalidateRect(
                                h,
                                &renderer::native(tip_rect(m.hover).inset(-2).scaled(m.scale)),
                                0,
                            );
                        }
                        if matches!(hover, Some(LEAF | THEME_ROW | DARK | LANG_ROW | ENGLISH))
                            && SetTimer(h, 10, 300, None) != 0
                        {
                            m.tip = Some(
                                std::time::Instant::now() + std::time::Duration::from_millis(300),
                            );
                        }
                        if hover != m.hover {
                            if let Some(i) = m.hover {
                                m.animate(Part::TrayRow(i), false, 90);
                            }
                            if let Some(i) = hover {
                                m.animate(Part::TrayRow(i), true, 90);
                            }
                        }
                        m.keyboard = false;
                        for i in [m.hover, hover].into_iter().flatten() {
                            InvalidateRect(
                                h,
                                &renderer::native(row(i).inset(-2).scaled(m.scale)),
                                0,
                            );
                        }
                        m.hover = hover;
                    }
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                    KillTimer(h, 10);
                    if m.tip.take().is_some() {
                        InvalidateRect(
                            h,
                            &renderer::native(tip_rect(m.hover).inset(-2).scaled(m.scale)),
                            0,
                        );
                    }
                    let (inside, item) = hit(m, l);
                    if !inside {
                        a.tray.dismiss();
                    } else if msg == WM_LBUTTONDOWN {
                        m.down = item;
                        m.hover = item;
                        m.keyboard = false;
                        a.tray.repaint();
                    }
                }
                WM_LBUTTONUP => {
                    let (_, item) = hit(m, l);
                    let clicked = m.down.take().filter(|i| Some(*i) == item);
                    a.tray.repaint();
                    if let Some(i) = clicked {
                        perform(a, i);
                    }
                }
                WM_KEYDOWN => {
                    KillTimer(h, 10);
                    if m.tip.take().is_some() {
                        InvalidateRect(
                            h,
                            &renderer::native(tip_rect(m.hover).inset(-2).scaled(m.scale)),
                            0,
                        );
                    }
                    let key = w as u16;
                    let current = m.hover;
                    match key {
                        VK_ESCAPE => a.tray.dismiss(),
                        VK_RETURN | VK_SPACE if l & (1 << 30) == 0 => {
                            if let Some(i) = current {
                                perform(a, i);
                            }
                        }
                        VK_LEFT | VK_RIGHT
                            if matches!(current, Some(THEME_ROW | DARK | LANG_ROW | ENGLISH)) =>
                        {
                            let i =
                                match (matches!(current, Some(THEME_ROW | DARK)), key == VK_LEFT) {
                                    (true, true) => THEME_ROW,
                                    (true, false) => DARK,
                                    (false, true) => LANG_ROW,
                                    _ => ENGLISH,
                                };
                            m.hover = Some(i);
                            m.keyboard = true;
                            perform(a, i);
                        }
                        VK_UP | VK_DOWN | VK_TAB | VK_HOME | VK_END => {
                            let next = match key {
                                VK_HOME => 0,
                                VK_END => EXIT_ROW,
                                _ => step(
                                    a,
                                    current,
                                    key == VK_UP
                                        || key == VK_TAB && GetKeyState(VK_SHIFT as i32) < 0,
                                ),
                            };
                            if let Some(m) = a.tray.menu.as_mut() {
                                m.hover = Some(if next == THEME_ROW && a.cfg.dark {
                                    DARK
                                } else if next == LANG_ROW && a.cfg.en {
                                    ENGLISH
                                } else {
                                    next
                                });
                                m.keyboard = true;
                                m.down = None;
                                a.tray.repaint();
                            }
                        }
                        _ => {}
                    }
                }
                _ => return false,
            }
            true
        });
        if handled {
            0
        } else {
            DefWindowProcW(h, msg, w, l)
        }
    }
}
pub(super) fn glyph(g: &Canvas, i: usize, x: i32, y: i32, c: u32, bg: u32) {
    let line = |ax, ay, bx, by| g.line((x + ax, y + ay), (x + bx, y + by), 2, c);
    let box_ = |ax, ay, w, h, r| g.border(rect(x + ax, y + ay, w, h), r, c, bg);
    match i {
        2 => {
            for j in [-8, 1] {
                for k in [-8, 1] {
                    box_(j, k, 7, 7, 2)
                }
            }
        }
        3 | 4 => {
            // Original stone and visor silhouettes on the same 20 DIP grid.
            for s in [-1, 1] {
                let path = |points: &[(i32, i32)], weight| {
                    for p in points.windows(2) {
                        g.line(
                            (x + s * p[0].0, y + p[0].1),
                            (x + s * p[1].0, y + p[1].1),
                            weight,
                            c,
                        )
                    }
                };
                if i == 3 {
                    path(&[(0, -8), (6, -1), (0, 8)], 2);
                    path(&[(8, -4), (9, -1), (6, 4)], 1);
                    if s == 1 {
                        line(0, -6, 0, 6);
                    }
                } else {
                    path(
                        &[(0, -4), (5, -2), (9, -8), (8, 0), (5, 2), (4, 7), (2, 8)],
                        2,
                    );
                    path(&[(4, 0), (0, 3)], 2);
                }
            }
        }
        LEAF => paint::leaf(g, x, y, c),
        6 => {
            line(-5, -7, 5, -7);
            line(-3, -7, -3, -1);
            line(3, -7, 3, -1);
            line(-3, -1, -6, 3);
            line(3, -1, 6, 3);
            line(-6, 3, 6, 3);
            line(0, 3, 0, 9);
        }
        7 => {
            line(-8, 0, -5, -6);
            line(-5, -6, 5, -6);
            line(5, -6, 8, 0);
            line(-8, 0, -3, 0);
            line(-3, 0, -2, 3);
            line(-2, 3, 2, 3);
            line(2, 3, 3, 0);
            line(3, 0, 8, 0);
            line(-8, 0, -8, 7);
            line(-8, 7, 8, 7);
            line(8, 7, 8, 0);
        }
        8 => {
            g.fill(rect(x - 8, y - 7, 16, 16), 8, c);
            g.fill(rect(x - 6, y - 5, 12, 12), 6, bg);
            g.fill(rect(x - 3, y - 8, 6, 8), 0, bg);
            line(0, -9, 0, 1);
        }
        9 => {
            line(-7, -5, 0, -8);
            line(0, -8, 7, -5);
            line(-7, -5, -7, 1);
            line(7, -5, 7, 1);
            line(-7, 1, -5, 5);
            line(7, 1, 5, 5);
            line(-5, 5, 0, 8);
            line(5, 5, 0, 8);
            line(-3, -1, -1, 2);
            line(-1, 2, 3, -2);
        }
        THEME_ROW => {
            g.border(rect(x - 10, y - 9, 20, 18), 9, c, bg);
            g.fill(rect(x + 2, y + 1, 10, 9), 4, bg);
            for (dx, dy) in [(-6, -1), (-2, -5), (3, -4), (-2, 3)] {
                g.fill(rect(x + dx - 1, y + dy - 1, 3, 3), 1, c);
            }
        }
        LANG_ROW => {
            line(-4, -9, -4, -6);
            line(-10, -6, 2, -6);
            line(-1, -6, -4, 0);
            line(-4, 0, -9, 4);
            line(-8, -4, -5, 0);
            line(-5, 0, -2, 2);
            line(0, 8, 5, -3);
            line(5, -3, 10, 8);
            line(2, 4, 8, 4);
        }
        _ => {
            line(-1, -7, -7, -7);
            line(-7, -7, -7, 7);
            line(-7, 7, -1, 7);
            line(-2, 0, 8, 0);
            line(4, -4, 8, 0);
            line(4, 4, 8, 0);
        }
    }
}
fn draw(a: &App, g: &Canvas) {
    let Some(m) = &a.tray.menu else {
        return;
    };
    let now = std::time::Instant::now();
    let palette = m.motion.value(Part::Palette, a.cfg.dark, now);
    let t = Theme::transition(palette);
    let open = m.motion.value(Part::Menu, true, now);
    let w = MENU_WIDTH;
    g.fill(rect(0, 0, w, MENU_HEIGHT), 0, t.outline);
    g.border(
        rect(0, 0, w, MENU_HEIGHT),
        12,
        paint::blend(t.accent, t.outline, open),
        t.card,
    );
    for (i, offset) in [0, 3, 4].into_iter().enumerate() {
        let r = row(FIRST_SETTING + offset);
        paint::band(g, rect(12, r.y - 26, w - 24, 24), i, a.cfg.en, &t)
    }
    for y in [175, 496, 579] {
        g.fill(rect(20, y, w - 40, 1), 0, t.edge);
    }
    let profile = a.cfg.active();
    let process = match &profile.target {
        Binding::Diablo | Binding::Poe => match m.presence {
            processes::Presence::Exited | processes::Presence::Missing => format!(
                "{} {}",
                a.l("Авто: ожидание", "Auto: waiting for"),
                if profile.target == Binding::Poe {
                    "Path of Exile"
                } else {
                    "Diablo"
                }
            ),
            processes::Presence::Foreground(name) => name.into(),
            processes::Presence::Minimized(name) | processes::Presence::Background(name) => {
                format!(
                    "{} · {}",
                    match name {
                        "Diablo II: Resurrected" => "D2R",
                        "Path of Exile 2" => "PoE 2",
                        "Path of Exile" => "PoE",
                        _ => name,
                    },
                    a.l("нужен фокус", "focus needed")
                )
            }
        },
        _ => a.target_name().to_owned(),
    };
    let line = |x, y, u, v| g.line((x, y), (u, v), 1, t.dim);
    for (n, idx) in [PROFILE, PROCESS, HOTKEY].into_iter().enumerate() {
        let r = row(idx);
        let hot = m.hover == Some(idx) && allowed(idx, a);
        let bg = if hot { t.hover } else { t.card };
        if hot {
            g.fill(r, 6, bg)
        }
        let cy = r.y + 12;
        if n == 0 {
            paint::profile_icon(g, a.badge, 26, cy, t.dim, bg)
        } else if n == 1 {
            g.border(rect(18, cy - 6, 16, 13), 2, t.dim, bg);
            line(19, cy - 2, 33, cy - 2);
        } else {
            g.border(rect(17, cy - 6, 18, 12), 2, t.dim, bg);
            for x in [20, 24, 28, 32] {
                line(x, cy - 3, x, cy - 1)
            }
            line(22, cy + 2, 30, cy + 2);
        }
        if allowed(idx, a) {
            line(w - 26, cy - 4, w - 22, cy);
            line(w - 22, cy, w - 26, cy + 4)
        }
    }
    let activation = paint::field_label(g, Catalog::Activation, profile.hot, a.cfg.en, w - 140, 13);
    for (n, (title, value)) in [
        (a.l("Профиль", "Profile"), &profile.name[..]),
        (a.l("Процесс", "Process"), &process),
        (a.l("Активация", "Activation"), activation.as_ref()),
    ]
    .into_iter()
    .enumerate()
    {
        let y = row(PROFILE + n).y + 1;
        g.txt(rect(44, y, 80, 23), title, 13, t.dim);
        let short;
        let value = if (n == 0 || n == 1 && matches!(profile.target, Binding::Manual(_)))
            && value.chars().count() > 23
        {
            short = format!(
                "{}…{}",
                value.chars().take(12).collect::<String>(),
                value
                    .chars()
                    .skip(value.chars().count() - 7)
                    .collect::<String>()
            );
            &short
        } else {
            value
        };
        g.txt(
            rect(120, y, w - 154, 23),
            value,
            13,
            if allowed(PROFILE + n, a) { t.fg } else { t.dim },
        );
    }
    for i in 0..=EXIT_ROW {
        let r = row(i);
        if !g.visible(r.inset(-2)) {
            continue;
        }
        let cy = r.y + r.h / 2;
        let locked = i == LEAF && profile.requires_low_load();
        let valid = allowed(i, a) || locked;
        let active = !matches!(i, THEME_ROW | LANG_ROW) && valid && m.hover == Some(i);
        let pressed = active && m.down == Some(i);
        let heat = if !matches!(i, THEME_ROW | LANG_ROW) && valid {
            m.motion.value(Part::TrayRow(i), active, now)
        } else {
            0.
        };
        let bg = if pressed || active && m.keyboard {
            t.soft
        } else {
            paint::blend(t.card, t.hover, heat)
        };
        let fg = if !valid {
            t.dim
        } else if i == EXIT_ROW {
            t.red
        } else {
            t.fg
        };
        if active && m.keyboard {
            g.fill(r.inset(-1), 9, t.accent);
        }
        if i == 1 {
            g.fill(r, 9, paint::action_color(a.running, active && !pressed));
            paint::play(g, w / 2 - 37, cy, a.running, 0xffffff);
            g.mid(rect(r.x + 10, r.y, r.w, r.h), a.start_text(), 16, 0xffffff);
            continue;
        }
        if active || heat > 0. {
            g.fill(r, 8, bg);
        }
        if i == 0 {
            g.icon(a.tray.icon(1, 26, m.scale), rect(20, cy - 13, 26, 26));
        } else {
            glyph(
                g,
                i,
                33,
                cy,
                if (FIRST_SETTING..=LAST_SETTING).contains(&i) {
                    if a.option(i - FIRST_SETTING) && valid {
                        paint::cyan(&t)
                    } else {
                        t.dim
                    }
                } else if active && i != EXIT_ROW {
                    t.accent
                } else if i == EXIT_ROW {
                    t.red
                } else {
                    t.dim
                },
                bg,
            );
        }
        let label = match i {
            0 => a.l("Открыть HecLoop", "Open HecLoop"),
            FIRST_SETTING..=LAST_SETTING => language::setting(i - FIRST_SETTING, a.cfg.en),
            THEME_ROW => a.l("Тема", "Theme"),
            LANG_ROW => a.l("Язык", "Language"),
            _ => a.l("Выход", "Exit"),
        };
        g.label(
            rect(53, r.y, if i == 0 { w - 190 } else { w - 110 }, r.h),
            label,
            if i == 0 { 15 } else { 14 },
            fg,
            i == 0,
            false,
        );
        match i {
            0 => {
                let status = t.status(a.state);
                let pill = rect(w - 136, cy - 12, 90, 24);
                g.fill(pill, 12, paint::blend(t.card, status, 0.13));
                g.mid(pill, a.status(), 12, status);
                g.line((w - 36, cy + 5), (w - 25, cy - 6), 2, t.dim);
                g.line((w - 35, cy - 6), (w - 25, cy - 6), 2, t.dim);
                g.line((w - 25, cy - 6), (w - 25, cy + 4), 2, t.dim);
            }
            FIRST_SETTING..=LAST_SETTING => {
                if locked {
                    paint::lock(g, w - 76, cy, paint::cyan(&t), bg)
                }
                let on = a.option(i - FIRST_SETTING);
                let pos =
                    m.motion
                        .value(Part::Toggle(Control::Setting(i - FIRST_SETTING)), on, now);
                let track = if valid {
                    paint::blend(if a.cfg.dark { 0x414a5b } else { 0xb7bfce }, 0x4374df, pos)
                } else {
                    t.outline
                };
                g.fill(rect(w - 54, cy - 9, 32, 18), 9, track);
                g.fill(
                    rect(w - 51 + (14. * pos).round() as i32, cy - 6, 12, 12),
                    6,
                    if valid { 0xffffff } else { t.dim },
                );
            }
            THEME_ROW | LANG_ROW => paint::segments(
                g,
                segment_rect(i),
                &t,
                if i == THEME_ROW {
                    Control::Theme(false)
                } else {
                    Control::Lang(false)
                },
                if i == THEME_ROW {
                    palette
                } else {
                    a.lang_position()
                },
                m.hover.and_then(control),
                m.keyboard,
            ),
            _ => {}
        }
    }
    if let Some(due) = m.tip
        && std::time::Instant::now() >= due
        && let Some(i @ (LEAF | THEME_ROW | DARK | LANG_ROW | ENGLISH)) = m.hover
    {
        let f = (due.elapsed().as_secs_f32() / 0.125).min(1.);
        g.border(
            tip_rect(m.hover),
            7,
            paint::blend(t.card, t.outline, f),
            paint::blend(t.card, t.hover, f),
        );
        if i == LEAF {
            let area = tip_rect(m.hover).inset(8);
            let mut line = rect(area.x, area.y, area.w, 20);
            let mut tip = if profile.requires_low_load() {
                language::forced(a.cfg.en)
            } else {
                language::tip(Control::Setting(LOW_LOAD_SETTING), a.cfg.en)
            };
            while !tip.is_empty() {
                let end = tip
                    .match_indices(' ')
                    .map(|(pos, _)| pos)
                    .chain([tip.len()])
                    .take_while(|&p| g.width(&tip[..p], 14) <= line.w)
                    .last()
                    .unwrap_or(tip.len());
                g.txt(line, &tip[..end], 14, paint::blend(t.card, t.fg, f));
                line.y += line.h;
                tip = tip[end..].trim_start();
            }
            return;
        }
        g.mid(
            tip_rect(m.hover),
            match i {
                LANG_ROW => "Русский",
                ENGLISH => "English",
                _ => language::tip(Control::Theme(i == DARK), a.cfg.en),
            },
            14,
            paint::blend(t.card, t.fg, f),
        );
    }
}

#[test]
fn menu_targets_are_disjoint() {
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let area = rect(0, 0, MENU_WIDTH, MENU_HEIGHT).scaled(scale);
        for i in 0..COUNT {
            let r = row(i).scaled(scale);
            assert!(area.has(r.x, r.y) && area.has(r.x + r.w - 1, r.y + r.h - 1));
            for j in 0..i {
                assert!(!r.overlaps(row(j).scaled(scale)));
            }
        }
    }
}

#[test]
fn state_icons_and_language() {
    let tray = Tray::new();
    for dpi in [96, 120, 144, 168, 192] {
        let scale = dpi as f32 / 96.;
        let frames = [7, 8, 9].map(|role| tray.icon(role, 16, scale));
        for (i, &handle) in frames.iter().enumerate() {
            assert!(!handle.is_null() && !frames[..i].contains(&handle));
            assert_eq!(handle, tray.icon(i + 7, 16, scale));
            assert_ne!(tray_status(i, true), tray_status(i, false));
        }
    }
    assert_eq!(tray_status(0, true), "Stopped");
    assert_eq!(tray_status(1, true), "Running");
    assert_eq!(tray_status(2, false), "Ожидание окна");
}

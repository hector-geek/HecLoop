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
fn tray_status(state: usize, en: bool) -> &'static str {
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
            let key = (state.min(2), en, dpi);
            if self.shown && self.last == Some(key) {
                return true;
            }
            let mut n: NOTIFYICONDATAW = zeroed();
            n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = h;
            n.uID = 1;
            n.uCallbackMessage = TRAY;
            n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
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
            let ok = Shell_NotifyIconW(first, &n) != 0 || Shell_NotifyIconW(retry, &n) != 0;
            if ok {
                self.shown = true;
                self.last = Some(key);
            }
            ok
        }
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

const COUNT: usize = 10;
const FIRST_SETTING: usize = 2;
const CLASS: &str = "HecLoopTrayPopup";
struct Menu {
    hwnd: HWND,
    anchor: POINT,
    size: Rect,
    scale: f32,
    canvas: Option<Canvas>,
    hover: Option<usize>,
    down: Option<usize>,
    keyboard: bool,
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
            }
        }
    }
    fn repaint(&self) {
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
            size: r,
            scale,
            canvas: None,
            hover: None,
            down: None,
            keyboard: false,
        });
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(h);
        SetCapture(h);
        InvalidateRect(h, null(), 0);
    }
}
fn row(i: usize) -> Rect {
    let (y, height) = match i {
        0 => (9, 42),
        1 => (116, 42),
        2..=6 => (179 + 36 * (i - 2) as i32, 36),
        7 | 8 => (375 + 36 * (i - 7) as i32, 36),
        _ => (464, 34),
    };
    rect(10, y, MENU_WIDTH - 20, height)
}
fn control(i: usize) -> Option<Control> {
    match i {
        1 => Some(Control::Start),
        2..=6 => Some(Control::Setting(i - FIRST_SETTING)),
        7 => Some(Control::Theme),
        8 => Some(Control::Lang),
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
        1 => {
            a.tray.dismiss();
            a.toggle();
        }
        9 => unsafe {
            a.tray.dismiss();
            PostMessageW(a.h, WM_CLOSE, 0, 0);
        },
        _ => {
            if let Some(c) = control(i) {
                a.click(c);
                a.tray.repaint();
            }
        }
    }
}
fn hit(m: &Menu, l: LPARAM) -> (bool, Option<usize>) {
    let x = l as i16 as i32;
    let y = (l >> 16) as i16 as i32;
    let inside = rect(0, 0, m.size.w, m.size.h).has(x, y);
    (
        inside,
        (0..COUNT).find(|&i| row(i).scaled(m.scale).has(x, y)),
    )
}
fn step(a: &App, current: Option<usize>, back: bool) -> usize {
    let delta = if back { COUNT - 1 } else { 1 };
    let mut i = current.unwrap_or(if back { 0 } else { COUNT - 1 });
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
                            canvas.frame(dc, damage, |g| draw(a, g));
                            if let Some(m) = a.tray.menu.as_mut() {
                                m.canvas = Some(canvas)
                            }
                        } else {
                            PostMessageW(h, WM_CLOSE, 0, 0);
                        }
                    }
                    EndPaint(h, &ps);
                }
                WM_MOUSEMOVE => {
                    let (_, hover) = hit(m, l);
                    if m.hover != hover || m.keyboard {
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
                    let key = w as u16;
                    let current = m.hover;
                    match key {
                        VK_ESCAPE => a.tray.dismiss(),
                        VK_RETURN | VK_SPACE if l & (1 << 30) == 0 => {
                            if let Some(i) = current {
                                perform(a, i);
                            }
                        }
                        VK_UP | VK_DOWN | VK_TAB | VK_HOME | VK_END => {
                            let next = match key {
                                VK_HOME => 0,
                                VK_END => COUNT - 1,
                                _ => step(
                                    a,
                                    current,
                                    key == VK_UP
                                        || key == VK_TAB && GetKeyState(VK_SHIFT as i32) < 0,
                                ),
                            };
                            if let Some(m) = a.tray.menu.as_mut() {
                                m.hover = Some(next);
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
fn glyph(g: &Canvas, i: usize, x: i32, y: i32, c: u32, bg: u32) {
    let line = |ax, ay, bx, by| g.line((x + ax, y + ay), (x + bx, y + by), 2, c);
    let box_ = |ax, ay, w, h, r| g.border(rect(x + ax, y + ay, w, h), r, c, bg);
    match i {
        0 => {
            g.fill(rect(x - 13, y - 13, 26, 26), 7, 0x416bdc);
            for j in -1..=1 {
                for k in -1..=1 {
                    if j == 1 && k == 0 {
                        continue;
                    }
                    g.fill(
                        rect(
                            x + k * 6 - 2,
                            y + j * 5 - 1,
                            if j == 1 && k == -1 { 10 } else { 4 },
                            3,
                        ),
                        1,
                        0xffffff,
                    );
                }
            }
        }
        2 => {
            for j in [-8, 1] {
                for k in [-8, 1] {
                    box_(j, k, 7, 7, 2)
                }
            }
        }
        3 => {
            line(-5, -7, 5, -7);
            line(-3, -7, -3, -1);
            line(3, -7, 3, -1);
            line(-3, -1, -6, 3);
            line(3, -1, 6, 3);
            line(-6, 3, 6, 3);
            line(0, 3, 0, 9);
        }
        4 => {
            line(-8, 2, -8, 7);
            line(-8, 7, 8, 7);
            line(8, 7, 8, 2);
            line(0, -8, 0, 3);
            line(-4, -1, 0, 3);
            line(4, -1, 0, 3);
        }
        5 => {
            box_(-8, -7, 16, 14, 3);
            line(-7, -3, 7, -3);
            g.fill(rect(x - 1, y - 1, 11, 10), 3, bg);
            line(1, 7, 8, 0);
            line(3, 0, 8, 0);
            line(8, 0, 8, 5);
        }
        6 => {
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
        7 => {
            g.fill(rect(x - 8, y - 8, 16, 16), 8, c);
            g.fill(rect(x - 3, y - 10, 13, 13), 7, bg);
        }
        8 => {
            box_(-8, -8, 16, 16, 8);
            box_(-4, -8, 8, 16, 5);
            line(-7, 0, 7, 0);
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
    let t = Theme::new(a.cfg.dark);
    let w = MENU_WIDTH;
    g.fill(rect(0, 0, w, MENU_HEIGHT), 0, t.outline);
    g.border(rect(0, 0, w, MENU_HEIGHT), 12, t.outline, t.card);
    for y in [168, 367, 455] {
        g.fill(rect(20, y, w - 40, 1), 0, t.edge);
    }
    let status = t.status(a.state);
    g.fill(rect(21, 63, 8, 8), 4, status);
    g.label(rect(37, 52, 164, 30), a.status(), 14, status, true, false);
    let hot = rect(w - 133, 54, 112, 26);
    g.border(hot, 7, t.outline, t.field);
    g.mid(hot, HOT[a.cfg.active().hot].0, 13, t.fg);
    let target = if a.everywhere {
        let saved = &a.cfg.active().target;
        let name = if saved.is_empty() {
            a.l("Авто · Diablo", "Auto · Diablo")
        } else {
            saved
        };
        format!("{}  ·  {}", a.target_name(), name)
    } else {
        a.target_name().to_string()
    };
    g.txt(rect(21, 81, w - 42, 27), &target, 14, t.dim);
    for i in 0..COUNT {
        let r = row(i);
        if !g.visible(r.inset(-2)) {
            continue;
        }
        let cy = r.y + r.h / 2;
        let valid = allowed(i, a);
        let active = valid && m.hover == Some(i);
        let pressed = active && m.down == Some(i);
        let bg = if pressed || active && m.keyboard {
            t.soft
        } else if active {
            t.hover
        } else {
            t.card
        };
        let fg = if !valid {
            t.dim
        } else if i == 9 {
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
        if active {
            g.fill(r, 8, bg);
        }
        glyph(
            g,
            i,
            33,
            cy,
            if active && i != 9 {
                t.accent
            } else if i == 9 {
                t.red
            } else {
                t.dim
            },
            bg,
        );
        let label = match i {
            0 => a.l("Открыть HecLoop", "Open HecLoop"),
            2..=6 => language::setting(i - FIRST_SETTING, a.cfg.en),
            7 => a.l("Тёмная тема", "Dark theme"),
            8 => a.l("Язык", "Language"),
            _ => a.l("Выход", "Exit"),
        };
        g.label(
            rect(56, r.y, w - 122, r.h),
            label,
            if i == 0 { 16 } else { 14 },
            fg,
            i == 0,
            false,
        );
        match i {
            0 => {
                g.line((w - 36, cy + 5), (w - 25, cy - 6), 2, t.dim);
                g.line((w - 35, cy - 6), (w - 25, cy - 6), 2, t.dim);
                g.line((w - 25, cy - 6), (w - 25, cy + 4), 2, t.dim);
            }
            2..=7 => {
                let on = if i == 7 {
                    a.cfg.dark
                } else {
                    a.option(i - FIRST_SETTING)
                };
                let track = if !valid {
                    t.outline
                } else if on {
                    0x4374df
                } else if a.cfg.dark {
                    0x414a5b
                } else {
                    0xb7bfce
                };
                g.fill(rect(w - 54, cy - 9, 32, 18), 9, track);
                g.fill(
                    rect(w - 51 + if on { 14 } else { 0 }, cy - 6, 12, 12),
                    6,
                    if valid { 0xffffff } else { t.dim },
                );
            }
            8 => g.mid(
                rect(w - 96, r.y, 80, r.h),
                a.l("English", "Русский"),
                13,
                if valid { t.accent } else { t.dim },
            ),
            _ => {}
        }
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

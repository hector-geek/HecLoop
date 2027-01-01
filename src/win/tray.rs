use super::*;
use hecloop::motion::{HINT_FADE_IN_MS, HINT_FADE_OUT_MS, HINT_HIDE_MS, HINT_SHOW_MS, HoverHint};
use windows_sys::Win32::UI::Shell::*;
pub struct Tray {
    pub shown: bool,
    last: Option<(usize, bool, u32)>,
    icons: RefCell<[Option<(i32, Icon)>; 17]>,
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
// The shell tip and the main window have room for more detail than the compact badge.
pub(super) fn compact_status(state: usize, en: bool) -> &'static str {
    match state {
        2 => ["Ожидание", "Waiting"][en as usize],
        3 if !en => "Сбой ввода",
        4 => ["Блокировка", "Blocked"][en as usize],
        5 if !en => "Не отпущено",
        _ => tray_status(state, en),
    }
}

fn menu_status(
    g: &Canvas,
    cy: i32,
    title: &str,
    state: usize,
    en: bool,
) -> Option<paint::StatusBadge> {
    // Title starts seven DIP after the logo. Leave ten DIP before the arrow.
    let width = g.text_width(title, 15, true);
    let left = 53 + if width > 0 { width } else { MENU_WIDTH - 190 } + 5;
    let area = rect(left, cy - 12, MENU_WIDTH - 46 - left, 24);
    paint::StatusBadge::fit(g, area, false, compact_status(state, en))
}

fn waiting_label(poe: bool, en: bool, short: bool) -> &'static str {
    (match (poe, short) {
        (true, false) => [
            "Авто: ожидание Path of Exile",
            "Auto: waiting for Path of Exile",
        ],
        (true, true) => ["Ожидание: PoE", "Waiting: PoE"],
        (false, false) => ["Авто: ожидание Diablo", "Auto: waiting for Diablo"],
        (false, true) => ["Ожидание: Diablo", "Waiting: Diablo"],
    })[en as usize]
}

// With fractional scaling the integer DIP advance can round down even
// when the last device pixel falls outside the value column.
fn value_width(g: &Canvas) -> i32 {
    MENU_WIDTH - 204 - i32::from(g.scale.fract() != 0.)
}

fn empty_target<'a>(g: &Canvas, en: bool, full: &'a str) -> &'a str {
    if g.width(full, 13) <= value_width(g) {
        full
    } else if en {
        "Select an app"
    } else {
        "Не выбрано"
    }
}

fn shell_state(state: usize) -> usize {
    match state {
        0 => 0,
        1 => 1,
        2 | 6 | 7 => 2,
        _ => 3,
    }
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
        let id = match role {
            7..=10 => [2, 3, 4, 7][role - 7],
            11..=14 => [1, 3, 4, 7][role - 11],
            15 | 16 => 1,
            _ => role,
        };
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
            let variant = shell_state(state);
            let scale = dpi as f32 / 96.;
            n.hIcon = self.icon(7 + variant, 16, scale);
            // Only replace the running window's large shell icon. The small
            // class icon and custom caption keep the original gradient.
            // WM_SETICON borrows the big icon. On a DPI change the new size
            // can replace the very cache slot the window is still using.
            let role = 11 + variant;
            let slot = &mut self.icons.get_mut()[role];
            let previous = slot.take_if(|(size, _)| *size != (32.0 * scale).round() as i32);
            let large = self.icon(role, 32, scale);
            SendMessageW(h, WM_SETICON, ICON_BIG as usize, large as LPARAM);
            drop(previous);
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

mod surface;
use renderer::Canvas;
use surface::Surface;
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
const PIN_ROW: usize = FIRST_SETTING + ALWAYS_ON_TOP_SETTING;
const PERSON: usize = FIRST_SETTING + LOW_LOAD_SETTING;
pub(super) const FIRST_SETTING: usize = 2;
const CLASS: &str = "HecLoopTrayPopup";

const COMPACT_TIMER: usize = 10;
const HOVER_DELAY: usize = 41;
const HOVER_JOB: usize = 42;
const HOVER_FADE: usize = 43;
const HOVER_LIVE: usize = 44;

fn repeated_command(key: u16, bits: LPARAM) -> bool {
    bits & (1 << 30) != 0 && matches!(key, VK_ESCAPE | VK_RETURN | VK_SPACE)
}

struct Hint {
    surface: Surface,
    bounds: Rect,
    hwnd: HWND,
    canvas: Canvas,
    data: processes::Detail,
    alpha: f32,
    closing: bool,
    when: Instant,
}
impl Drop for Hint {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn hint_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as isize,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = zeroed();
                BeginPaint(h, &mut ps);
                APP.with(|app| {
                    if let Ok(slot) = app.try_borrow()
                        && let Some(hint) = slot
                            .as_ref()
                            .and_then(|a| a.tray.menu.as_ref())
                            .and_then(|m| m.hint.as_ref())
                        && hint.hwnd == h
                    {
                        hint.surface.first(h, &hint.canvas);
                    }
                });
                EndPaint(h, &ps);
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

fn hint_bounds(work: Rect, menu: Rect, scale: f32, width: i32, height: i32) -> Rect {
    let mut b = position(work, menu, scale, PROCESS, rect(0, 0, width, height)).0;
    let r = row(PROCESS).scaled(scale);
    b.y = (menu.y + r.y + (r.h - b.h) / 2).clamp(work.y, work.y + (work.h - b.h).max(0));
    b
}

#[derive(Default, PartialEq)]
struct CompactTip {
    text: &'static str,
    wide: bool,
}
impl CompactTip {
    fn resolve(item: Option<usize>, cfg: &Config) -> Option<Self> {
        let text = match item? {
            PERSON if cfg.active().requires_low_load() => language::forced_tray(cfg.en),
            PERSON if cfg.active().low_load() => language::simulation_enabled(cfg.en),
            PERSON => language::tip(Control::Setting(LOW_LOAD_SETTING), cfg.en),
            LANG_ROW => "Русский",
            ENGLISH => "English",
            THEME_ROW | DARK => language::tip(Control::Theme(item == Some(DARK)), cfg.en),
            _ => return None,
        };
        Some(Self {
            text,
            wide: item == Some(PERSON),
        })
    }
}

impl Menu {
    fn clear_tip(&mut self) {
        unsafe {
            KillTimer(self.hwnd, COMPACT_TIMER);
        }
        if self.tip.shown().is_some() {
            self.frame_request.request(self.hwnd);
        }
        self.tip = HoverHint::default();
    }
    fn schedule_tip(&mut self, now: Instant) {
        unsafe {
            KillTimer(self.hwnd, COMPACT_TIMER);
            if let Some(ms) = self.tip.delay(now)
                && SetTimer(self.hwnd, COMPACT_TIMER, ms, None) == 0
            {
                self.clear_tip();
            }
        }
    }
    fn sync_tip(&mut self, cfg: &Config, timer: bool) {
        let now = Instant::now();
        let target =
            if self.side.is_none() && self.down.is_none() && !self.keyboard && !self.closing {
                CompactTip::resolve(self.hover, cfg)
            } else {
                None
            };
        let previous = self.tip.shown().map(|tip| tip.wide);
        // A hand-off from the PID surface keeps either the first-show
        // deadline or the current panel opacity, never a switch timer.
        let detail = self.hint.as_ref().map(|t| t.alpha);
        let first_show = self.due.or_else(|| self.job.is_some().then_some(now));
        let update =
            self.tip
                .target_on_surface(target, now, self.motion.enabled, detail, first_show);
        let tick = timer || self.tip.due(now);
        let advanced = tick && self.tip.tick(now, self.motion.enabled);
        if update.repaint || advanced {
            let current = self.tip.shown().map(|tip| tip.wide);
            if current.is_some() && self.hover != Some(PROCESS) && detail.is_some() {
                self.cancel_hint(false);
            }
            if timer {
                let partial = !self.frame_request.pending.get() && self.canvas.is_some();
                self.frame_request.request(self.hwnd);
                if partial && self.frame_request.pending.get() {
                    self.frame_request.band.set(tip_damage(previous, current));
                }
            } else {
                // Mouse and model changes already have a frame in flight.
                self.frame_request.band.set(None);
            }
        }
        if tick || update.reschedule {
            self.schedule_tip(now);
        }
    }
    fn cancel_tooltips(&mut self) {
        self.clear_tip();
        self.cancel_hint(false);
    }
    // The non-activating process detail has its own surface. Retain that
    // surface across short excursions, keeping the live PID guard active.
    fn leave_hint(&mut self) {
        self.job = None;
        if self.hint.is_some()
            && unsafe { SetTimer(self.hwnd, HOVER_DELAY, HINT_HIDE_MS, None) } != 0
        {
            self.due = Some(Instant::now() + std::time::Duration::from_millis(HINT_HIDE_MS.into()));
        } else {
            self.cancel_hint(false);
        }
    }
    fn cancel_hint(&mut self, fade: bool) {
        self.due = None;
        self.job = None;
        unsafe {
            KillTimer(self.hwnd, HOVER_DELAY);
            if let Some(t) = &mut self.hint {
                if fade
                    && self.motion.enabled
                    && t.alpha > 0.
                    && SetTimer(self.hwnd, HOVER_FADE, 15, None) != 0
                {
                    t.when = Instant::now();
                    t.closing = true;
                    return;
                }
                KillTimer(self.hwnd, HOVER_FADE);
                self.hint = None;
            }
            // A reversed fade continues to use the same live PID guard.
            KillTimer(self.hwnd, HOVER_LIVE);
        }
    }
    // True asks the owner to start the existing PID lookup on this event.
    fn arm_hint(&mut self) -> bool {
        if self.side.is_some() || self.down.is_some() {
            return false;
        }
        self.due = None;
        unsafe {
            KillTimer(self.hwnd, HOVER_DELAY);
        }
        if let Some(t) = &mut self.hint {
            if t.data.valid() {
                if t.closing {
                    t.when = Instant::now();
                    t.closing = false;
                }
                return false;
            }
            self.cancel_hint(false);
            return true;
        }
        if self.tip.shown().is_some() {
            return true;
        }
        let now = Instant::now();
        let at = self
            .tip
            .first_show()
            .unwrap_or_else(|| now + std::time::Duration::from_millis(HINT_SHOW_MS.into()));
        if at <= now {
            return true;
        }
        let delay = (at - now).as_nanos().div_ceil(1_000_000) as u32;
        if unsafe { SetTimer(self.hwnd, HOVER_DELAY, delay, None) } != 0 {
            self.due = Some(at);
        }
        false
    }
    fn tick_hint(&mut self) {
        if let Some(t) = &mut self.hint {
            let now = Instant::now();
            let dt = (now - t.when).as_secs_f32() * 1000.;
            t.when = now;
            let delta = if t.closing {
                -dt / HINT_FADE_OUT_MS as f32
            } else {
                dt / HINT_FADE_IN_MS as f32
            };
            t.alpha = (t.alpha + delta).clamp(0., 1.);
            unsafe {
                t.surface.show(t.hwnd, t.bounds, t.alpha);
                if (t.closing && t.alpha <= 0.) || (!t.closing && t.alpha >= 1.) {
                    KillTimer(self.hwnd, HOVER_FADE);
                    if t.closing {
                        self.cancel_hint(false)
                    }
                }
            }
        }
    }
    fn show_hint(&mut self, data: processes::Detail, en: bool, dark: bool) {
        use processes::Detail;
        let Some(g) = &self.canvas else { return };
        let label = |ru, en_text| if en { en_text } else { ru };
        let (title, exe) = match &data {
            Detail::Live {
                title,
                exe,
                multiple,
                ..
            } => {
                if !multiple
                    && g.width(exe, 13) <= MENU_WIDTH - 204
                    && g.width(title, 13) <= MENU_WIDTH - 204
                {
                    return;
                }
                (title.as_str(), exe.as_str())
            }
            Detail::Choose => (label("Выберите окно.", "Select a window."), ""),
            Detail::Closed => (
                label("Приложение не запущено.", "Application is not running."),
                "",
            ),
            Detail::Unavailable => (
                label("Приложение недоступно.", "Application unavailable."),
                "",
            ),
            Detail::Hidden => return,
        };
        let pid = data.pid().map(|n| format!("PID {n}"));
        let badge = pid
            .as_ref()
            .map_or(0, |p| (g.text_width(p, 12, true) + 22).max(88));
        let mut width = (g.text_width(title, 14, true) + badge + 38)
            .max(g.width(exe, 13) + 28)
            .clamp(292, 340);
        let (available, _, page) = dock_size(self.work, self.size, self.scale, PROCESS);
        if !page {
            width = width.min(available);
        }
        let text_width = width - 28 - badge - if badge == 0 { 0 } else { 10 };
        let mut lines = Vec::new();
        paint::wrap_detail(title, &mut lines, |v| {
            paint::fitting_prefix(g, v, 14, true, text_width - 2)
        });
        let count = lines.len();
        if !exe.is_empty() {
            paint::wrap_detail(exe, &mut lines, |v| {
                paint::fitting_prefix(g, v, 13, false, width - 30)
            });
        }
        let height =
            (22 + 20 * lines.len() as i32).min((self.work.h as f32 / self.scale).floor() as i32);
        let mut b = hint_bounds(self.work, self.size, self.scale, width, height);
        if b.overlaps(self.size) {
            let above = self.size.y - self.work.y;
            let below = self.work.y + self.work.h - self.size.y - self.size.h;
            let gap = (6. * self.scale).round() as i32;
            if above.max(below) < b.h + gap {
                return;
            }
            b.y = if above >= below {
                self.size.y - b.h - gap
            } else {
                self.size.y + self.size.h + gap
            };
        }
        if b.w > self.work.w || b.h > self.work.h || !data.valid() {
            return;
        }
        unsafe {
            let class = wide("HecLoopTrayDetail");
            let inst = GetModuleHandleW(null());
            let mut wc: WNDCLASSEXW = zeroed();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            if GetClassInfoExW(inst, class.as_ptr(), &mut wc) == 0 {
                wc.lpfnWndProc = Some(hint_proc);
                wc.hInstance = inst;
                wc.lpszClassName = class.as_ptr();
                if RegisterClassExW(&wc) == 0 {
                    return;
                }
            }
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_LAYERED,
                class.as_ptr(),
                wide(NAME).as_ptr(),
                WS_POPUP,
                b.x,
                b.y,
                b.w,
                b.h,
                self.hwnd,
                null_mut(),
                inst,
                null(),
            );
            if h.is_null() {
                return;
            }
            let dc = GetDC(h);
            if dc.is_null() {
                DestroyWindow(h);
                return;
            }
            let mut canvas = Canvas::new(dc, b.w, b.h, self.scale);
            if let Some(canvas) = &mut canvas {
                let t = Theme::new(dark).picker();
                canvas.render_regions(&[renderer::native(rect(0, 0, b.w, b.h))], |c| {
                    c.popup_surface(HINT_RADIUS, t.outline, t.card);
                    for (n, line) in lines.iter().enumerate() {
                        let bold = n < count;
                        c.label(
                            rect(
                                14,
                                11 + 20 * n as i32,
                                if bold { text_width } else { width - 28 },
                                20,
                            ),
                            line,
                            if bold { 14 } else { 13 },
                            if bold { t.fg } else { t.dim },
                            bold,
                            false,
                        );
                    }
                    if let Some(pid) = &pid {
                        let r = rect(width - 13 - badge, (height - 24) / 2, badge, 24);
                        c.fill(r, 6, t.soft);
                        c.mid(r, pid, 12, t.accent);
                    }
                });
            }
            ReleaseDC(h, dc);
            let Some(canvas) = canvas else {
                DestroyWindow(h);
                return;
            };
            let now = Instant::now();
            let alpha = self.tip.level(now);
            self.clear_tip();
            self.hint = Some(Hint {
                surface: Surface::default(),
                bounds: b,
                hwnd: h,
                canvas,
                data,
                alpha,
                closing: false,
                when: now,
            });
            let animate =
                alpha < 1. && self.motion.enabled && SetTimer(self.hwnd, HOVER_FADE, 15, None) != 0;
            let Some(t) = &mut self.hint else {
                return;
            };
            if !t.surface.present(
                h,
                &t.canvas,
                b,
                if animate { alpha } else { 1. },
                HINT_RADIUS,
                Theme::new(dark).picker(),
            ) || pid.is_some() && SetTimer(self.hwnd, HOVER_LIVE, 180, None) == 0
            {
                self.cancel_hint(false);
                return;
            }
            ShowWindow(h, SW_SHOWNOACTIVATE);
            if let Some(t) = &mut self.hint {
                if !t.surface.first(h, &t.canvas) {
                    InvalidateRect(h, null(), 0);
                }
                if !animate {
                    t.alpha = 1.;
                }
            }
        }
    }
}
impl App {
    fn query_hint(&mut self) {
        let Some(m) = self.tray.menu.as_mut() else {
            return;
        };
        if m.hover != Some(PROCESS) || m.side.is_some() || m.keyboard || m.down.is_some() {
            return;
        }
        let target = self.cfg.active().target.clone();
        let client = m.client;
        let selection = self.pins[self.cfg.current].clone();
        m.job = files::background(m.hwnd, HOVER_JOB, move || selection.detail(&target, client));
    }
}

// A per-pixel layered window has its own backing bitmap. Do not depend on
// USER generating a nonempty update region for every change to that bitmap.
const FRAME: u32 = WM_APP + 20;
#[derive(Default)]
struct Frame {
    pending: Cell<bool>,
    retried: Cell<bool>,
    upload_failed: Cell<bool>,
    band: Cell<Option<Rect>>,
}
impl Frame {
    fn queue(&self, post: impl FnOnce() -> bool) -> bool {
        if !self.pending.replace(true) && !post() {
            self.pending.set(false);
            return false;
        }
        true
    }
    fn presented(&self, h: HWND, ok: bool) {
        if !self.upload_failed.replace(!ok) && !ok {
            self.request(h);
        }
    }
    fn request(&self, h: HWND) {
        // A model change always supersedes a partial animation frame.
        self.band.set(None);
        unsafe {
            if !self.queue(|| PostMessageW(h, FRAME, 0, 0) != 0) {
                InvalidateRect(h, null(), 0);
            }
        }
    }
    fn take(&self, msg: u32) -> bool {
        if msg == FRAME {
            self.pending.replace(false)
        } else {
            !self.pending.get()
        }
    }
    fn retry(&self) -> bool {
        !self.retried.replace(true)
    }
}
// A screen DC supplies bitmap compatibility without retaining a DC of a
// picker that can be destroyed during presentation.
struct FrameDc(HDC);
impl FrameDc {
    fn get(frame: &Frame, h: HWND) -> Option<Self> {
        let dc = unsafe { GetDC(null_mut()) };
        if dc.is_null() {
            if frame.retry() {
                frame.request(h);
            }
            return None;
        }
        frame.retried.set(false);
        Some(Self(dc))
    }
}
impl Drop for FrameDc {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(null_mut(), self.0);
        }
    }
}
fn validate(h: HWND) {
    unsafe {
        let mut ps = zeroed();
        BeginPaint(h, &mut ps);
        EndPaint(h, &ps);
    }
}

// Only animation ticks confined to settings may reuse the rest of the bitmap.
#[derive(Default)]
struct SettingsDamage {
    rows: Option<(usize, usize)>,
    full: bool,
}
impl SettingsDamage {
    fn add(&mut self, part: Part) {
        let i = match part {
            Part::TrayRow(i @ FIRST_SETTING..=LAST_SETTING) => i,
            Part::Toggle(Control::Setting(n)) if n <= LAST_SETTING - FIRST_SETTING => {
                FIRST_SETTING + n
            }
            _ => {
                self.full = true;
                return;
            }
        };
        let (a, b) = self.rows.unwrap_or((i, i));
        self.rows = Some((a.min(i), b.max(i)));
    }
    fn band(&self) -> Option<Rect> {
        if self.full {
            return None;
        }
        let (first, last) = self.rows?;
        let top = row(first).y - 2;
        let end = row(last);
        Some(rect(0, top, MENU_WIDTH, end.y + end.h + 2 - top))
    }
}
struct Menu {
    frame_request: Frame,
    surface: Surface,
    closing: bool,
    client: Option<processes::Client>,
    due: Option<Instant>,
    job: Option<files::Job<processes::Detail>>,
    hint: Option<Hint>,
    side: Option<Side>,
    work: Rect,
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
    tip: HoverHint<CompactTip>,
    motion: Motion,
    ticking: bool,
}
impl Menu {
    fn frame(&self) -> (Rect, f32) {
        if self.side.as_ref().is_some_and(|s| s.page) {
            return (self.size, 0.);
        }
        let alpha = self.motion.value(Part::Menu, !self.closing, Instant::now());
        let mut b = self.size;
        let shift = ((1. - alpha) * 5. * self.scale).round() as i32;
        b.y = (b.y
            + if self.anchor.y > b.y + b.h / 2 {
                shift
            } else {
                -shift
            })
        .clamp(self.work.y, self.work.y + self.work.h - b.h);
        (b, alpha)
    }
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
        let mut dirty = SettingsDamage::default();
        self.motion.tick(now, |part| dirty.add(part));
        if dirty.full || dirty.rows.is_some() {
            let partial = !self.frame_request.pending.get()
                && self.canvas.is_some()
                && self.tip.shown().is_none();
            self.frame_request.request(self.hwnd);
            if partial && self.frame_request.pending.get() {
                self.frame_request.band.set(dirty.band());
            }
        }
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
    fn fade_out(&mut self) {
        if let Some(m) = &mut self.menu
            && m.motion.enabled
            && !m.closing
        {
            m.cancel_tooltips();
            m.side = None;
            m.closing = true;
            m.animate(Part::Menu, false, 100);
            if m.ticking {
                return;
            }
        }
        self.dismiss();
    }
    pub fn dismiss(&mut self) {
        if let Some(mut m) = self.menu.take() {
            m.cancel_tooltips();
            m.side = None;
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
        self.repaint();
    }
    pub(super) fn repaint(&self) {
        if let Some(m) = &self.menu {
            m.frame_request.request(m.hwnd);
        }
    }
}
fn placement(pt: POINT) -> Option<(Rect, f32, Rect)> {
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
        let (r, s) = place_menu(work, (pt.x, pt.y), dpi);
        Some((r, s, work))
    }
}
const MENU_RADIUS: i32 = 12;
const SIDE_RADIUS: i32 = 12;
const HINT_RADIUS: i32 = 10;

fn shape(h: HWND, r: Rect, scale: f32, radius: i32) -> bool {
    unsafe {
        let mut client = zeroed();
        if GetClientRect(h, &mut client) == 0 || client.right != r.w || client.bottom != r.h {
            return false;
        }
        let region = renderer::rounded_region(
            rect(0, 0, r.w, r.h),
            renderer::popup_diameter(radius, scale),
        );
        if region.is_null() {
            return false;
        }
        if SetWindowRgn(h, region, 0) == 0 {
            DeleteObject(region);
            return false;
        }
        true
    }
}
pub fn menu(a: &mut App) {
    a.refresh_startup();
    a.tray.dismiss();
    unsafe {
        let mut pt = zeroed();
        if GetCursorPos(&mut pt) == 0 {
            return;
        }
        let Some((r, scale, work)) = placement(pt) else {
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
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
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
        a.tray.menu = Some(Menu {
            frame_request: Frame::default(),
            surface: Surface::default(),
            closing: false,
            client: processes::Client::foreground(&a.cfg.active().target),
            due: None,
            job: None,
            hint: None,
            work,
            side: None,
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
            tip: HoverHint::default(),
            motion: Motion::default(),
            ticking: false,
        });
        if let Some(menu) = a.tray.menu.as_mut() {
            menu.motion.enabled = animations();
            menu.animate(Part::Menu, true, 140);
        }
        // Initialize the backing bitmap while the popup is still hidden.
        a.observe_menu();
        let dc = GetDC(h);
        if !dc.is_null() {
            if let Some(mut canvas) = Canvas::new(dc, r.w, r.h, scale) {
                canvas.render_regions(&[renderer::native(rect(0, 0, r.w, r.h))], |g| draw(a, g));
                if let Some(menu) = &mut a.tray.menu {
                    let (b, alpha) = menu.frame();
                    if menu.surface.present(
                        h,
                        &canvas,
                        b,
                        alpha,
                        MENU_RADIUS,
                        Theme::new(a.cfg.dark),
                    ) {
                        menu.canvas = Some(canvas);
                    }
                }
            }
            ReleaseDC(h, dc);
        }
        if a.tray.menu.as_ref().is_none_or(|m| m.canvas.is_none()) {
            a.tray.dismiss();
            a.restore();
            return;
        }
        ShowWindow(h, SW_SHOW);
        if let Some(m) = &a.tray.menu
            && let Some(c) = &m.canvas
            && !m.surface.first(h, c)
        {
            m.frame_request.request(h);
        }
        SetForegroundWindow(h);
        SetFocus(h);
        a.tray.repaint();
    }
}
fn row(i: usize) -> Rect {
    let (y, height) = match i {
        0 => (6, 40),
        PROFILE..=HOTKEY => (49 + 25 * (i - PROFILE) as i32, 25),
        1 => (130, 40),
        FIRST_SETTING..=LAST_SETTING => (
            180 + 29 * (i - FIRST_SETTING) as i32
                + TRAY_BAND
                    * if i - FIRST_SETTING < ALWAYS_ON_TOP_SETTING {
                        1
                    } else {
                        2
                    },
            29,
        ),
        THEME_ROW | DARK => (TRAY_SETTINGS_END + 11, 36),
        LANG_ROW | ENGLISH => (TRAY_SETTINGS_END + 48, 36),
        _ => (TRAY_SETTINGS_END + 95, 36),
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
        PROFILE..=HOTKEY => a.toggle_picker(i),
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
                if i <= 4 || matches!(i, LANG_ROW | ENGLISH) {
                    a.refresh_side();
                }
                if i <= 4 {
                    if let Some(m) = a.tray.menu.as_mut() {
                        m.client = None;
                    }
                    a.observe_menu();
                }
                a.tray.repaint();
                if let Some(s) = a.tray.side() {
                    s.repaint()
                }
            }
        }
    }
}
const TIP_PADDING: i32 = 8;
const TIP_LINE: i32 = 20;

fn short_tip_bounds() -> Rect {
    rect(
        MENU_WIDTH - 167,
        TRAY_SETTINGS_END + 90,
        146,
        2 * TIP_PADDING + TIP_LINE,
    )
}

// A change of anchor needs both locations repainted together. Otherwise
// restrict drawing to the existing strip and leave unrelated controls alone.
fn tip_damage(previous: Option<bool>, current: Option<bool>) -> Option<Rect> {
    if previous.is_some() && current.is_some() && previous != current {
        return None;
    }
    let (y, h) = if current.or(previous)? {
        let anchor = row(PERSON);
        (anchor.y + anchor.h + 7, 2 * TIP_PADDING + 3 * TIP_LINE)
    } else {
        let r = short_tip_bounds();
        (r.y, r.h)
    };
    Some(rect(0, y - 2, MENU_WIDTH, h + 4))
}

// Size and draw from the same wrapped lines, including the longer locked message.
fn simulation_tip(text: &str, fit: impl Fn(&str, i32) -> usize) -> (Rect, Vec<&str>) {
    let anchor = row(PERSON);
    let width = anchor.w - 2 * TIP_PADDING;
    let mut lines = Vec::with_capacity(3);
    paint::wrap_detail(text, &mut lines, |s| fit(s, width));
    // Avoid an orphaned unit ("ms.") when both sentences fit on their own.
    if lines.len() == 2
        && let Some(split) = text.find(". ")
    {
        let (first, second) = text.split_at(split + 1);
        let second = second.trim_start();
        if fit(first, width) == first.len() && fit(second, width) == second.len() {
            lines[0] = first;
            lines[1] = second;
        }
    }
    let height = 2 * TIP_PADDING + lines.len() as i32 * TIP_LINE;
    (
        rect(anchor.x, anchor.y + anchor.h + 7, anchor.w, height),
        lines,
    )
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
    let order = |i| match i {
        0 => 0,
        PROFILE..=HOTKEY => i - PROFILE + 1,
        _ => i + 3,
    };
    let mut i = current
        .map(|i| match i {
            ENGLISH => LANG_ROW,
            DARK => THEME_ROW,
            _ => i,
        })
        .map(order)
        .unwrap_or(if back { 0 } else { COUNT - 1 });
    for _ in 0..COUNT {
        i = (i + delta) % COUNT;
        let item = match i {
            0 => 0,
            1..=3 => PROFILE + i - 1,
            _ => i - 3,
        };
        if allowed(item, a) {
            return item;
        }
    }
    0
}
// A modal Windows dialog may pump WM_CLOSE during a settings change.
// Defer until the outer dispatch returns, without reposting into a modal loop.
thread_local! {
static RETIRE_ICONS: Cell<bool> = const { Cell::new(false) };
static DEFERRED: std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};}
thread_local! {
    static DEFERRED_MENU: Cell<(HWND,bool)> = const { Cell::new((null_mut(),false)) };
    static DEFERRED_SIDE: Cell<(HWND,bool)> = const { Cell::new((null_mut(),false)) };
}
pub fn finish_close() {
    // A side picker owns the current icon snapshot through its final fade.
    // Reclaim it after dispatch, never while painting or inside DestroyWindow.
    if RETIRE_ICONS.replace(false) {
        APP.with(|cell| {
            if let Some(a) = cell.borrow_mut().as_mut()
                && !a.tray.scanning()
                && a.popup.as_ref().is_none_or(|p| p.list != List::Processes)
                && a.closing.as_ref().is_none_or(|p| p.list != List::Processes)
            {
                a.processes.clear();
            }
        });
    }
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
    // A nested window procedure can run while App is borrowed. Only rearm
    // a live owner once control has returned to the outer dispatch.
    let (parent, parent_consumed) = DEFERRED_MENU.replace((null_mut(), false));
    let (child, child_consumed) = DEFERRED_SIDE.replace((null_mut(), false));
    if !parent.is_null() || !child.is_null() {
        APP.with(|cell| {
            let app = cell.borrow();
            if let Some(m) = app.as_ref().and_then(|a| a.tray.menu.as_ref()) {
                if m.hwnd == parent {
                    if parent_consumed {
                        m.frame_request.pending.set(false);
                    }
                    if !m.frame_request.pending.get() {
                        m.frame_request.request(parent);
                    }
                }
                if let Some(s) = &m.side
                    && s.hwnd == child
                {
                    if child_consumed {
                        s.frame_request.pending.set(false);
                    }
                    if !s.frame_request.pending.get() {
                        s.repaint();
                    }
                }
            }
        });
    }
}
unsafe extern "system" fn popup(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            WM_KILLFOCUS | WM_CANCELMODE | WM_DISPLAYCHANGE => {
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
                if matches!(msg, WM_PAINT | FRAME) {
                    if msg == WM_PAINT {
                        ValidateRect(h, null());
                    }
                    let previous = DEFERRED_MENU.get();
                    DEFERRED_MENU.set((h, msg == FRAME || previous == (h, true)));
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
                WM_TIMER if w == MOTION => {
                    m.tick();
                    if m.closing && m.frame().1 <= 0. {
                        a.tray.dismiss();
                    }
                }
                WM_CLOSE if m.closing => {}
                _ if m.closing && !matches!(msg, WM_PAINT | FRAME) => return false,
                WM_CLOSE => a.tray.fade_out(),
                WM_DPICHANGED | WM_SETTINGCHANGE => {
                    m.cancel_tooltips();
                    m.motion.enabled = animations();
                    if let Some((r, s, work)) = placement(m.anchor) {
                        m.work = work;
                        m.side = None;
                        m.size = r;
                        m.scale = s;
                        m.canvas = None;
                        m.surface = Surface::default();
                        m.frame_request.request(h);
                    } else {
                        a.tray.dismiss();
                    }
                }
                WM_PAINT | FRAME => {
                    if msg == WM_PAINT {
                        validate(h);
                    }
                    if !m.frame_request.take(msg) {
                        return true;
                    }
                    if m.tip.active() {
                        m.sync_tip(&a.cfg, false);
                    }
                    let Some(dc) = FrameDc::get(&m.frame_request, h) else {
                        return true;
                    };
                    let Some(mut canvas) = m
                        .canvas
                        .take()
                        .or_else(|| Canvas::new(dc.0, m.size.w, m.size.h, m.scale))
                    else {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                        return true;
                    };
                    let recovered = canvas.recover(dc.0);
                    let all = renderer::native(rect(0, 0, canvas.width, canvas.height));
                    let direct = canvas.direct();
                    if let Some(area) = m.frame_request.band.take()
                        && msg == FRAME
                        && !recovered
                    {
                        canvas.render_regions(&[renderer::native(area.scaled(m.scale))], |g| {
                            draw(a, g)
                        });
                        if direct != canvas.direct() {
                            canvas.render_regions(&[all], |g| draw(a, g));
                        }
                    } else {
                        canvas.render_regions(&[all], |g| draw(a, g));
                    }
                    if let Some(m) = a.tray.menu.as_mut() {
                        let (b, alpha) = m.frame();
                        let palette = m.motion.value(Part::Palette, a.cfg.dark, Instant::now());
                        let shown = m.surface.present(
                            h,
                            &canvas,
                            b,
                            alpha,
                            MENU_RADIUS,
                            Theme::transition(palette),
                        );
                        m.frame_request.presented(h, shown);
                        m.canvas = Some(canvas);
                    }
                }

                WM_TIMER if w == HOVER_DELAY => {
                    if m.due.is_some_and(|d| Instant::now() >= d) {
                        KillTimer(h, HOVER_DELAY);
                        m.due = None;
                        if m.hover == Some(PROCESS) {
                            a.query_hint();
                        } else {
                            m.cancel_hint(true);
                        }
                    }
                }
                WM_TIMER if w == HOVER_LIVE => {
                    if m.hint.as_ref().is_some_and(|t| !t.data.valid()) {
                        m.cancel_hint(false);
                        a.query_hint();
                    }
                }
                WM_TIMER if w == HOVER_FADE => m.tick_hint(),
                WM_TIMER | BACKGROUND if msg == BACKGROUND || w == HOVER_JOB => {
                    if let Some(job) = &m.job {
                        match job.try_recv() {
                            Ok(data) => {
                                m.job = None;
                                if m.hover == Some(PROCESS) && m.side.is_none() && !m.keyboard {
                                    m.show_hint(data, a.cfg.en, a.cfg.dark);
                                }
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                            Err(_) => m.job = None,
                        }
                    }
                }
                WM_TIMER if w == COMPACT_TIMER => {
                    if m.tip.active() {
                        m.sync_tip(&a.cfg, true);
                    }
                }
                WM_MOUSEMOVE | 0x02a3 => {
                    let hover = if msg == WM_MOUSEMOVE {
                        track(h);
                        hit(m, l).1
                    } else {
                        m.down = None;
                        None
                    };
                    if m.hover != hover || m.keyboard {
                        let leaving_detail = m.hover == Some(PROCESS) && hover != m.hover;
                        let query = hover == Some(PROCESS)
                            && !matches!(
                                a.cfg.active().target,
                                Binding::Everywhere | Binding::Unselected
                            )
                            && m.arm_hint();
                        if hover != m.hover {
                            // Segments draw their own hover directly. No TrayRow
                            // value is sampled for them, so an 80 ms tick sequence
                            // here only delays the tooltip with redundant frames.
                            for (item, on) in [(m.hover, false), (hover, true)] {
                                if let Some(i) = item
                                    && !matches!(i, THEME_ROW | DARK | LANG_ROW | ENGLISH)
                                {
                                    m.animate(Part::TrayRow(i), on, 80);
                                }
                            }
                        }
                        m.keyboard = false;
                        m.frame_request.request(h);
                        m.hover = hover;
                        m.sync_tip(&a.cfg, false);
                        if leaving_detail {
                            m.leave_hint();
                        }
                        if query {
                            a.query_hint();
                        }
                    }
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                    m.cancel_tooltips();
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
                WM_CHAR if m.side.is_some() => a.side_char(w as u16),
                WM_MOUSEWHEEL if m.side.is_some() => a.tray.wheel(w),
                // Reject repeats before a closing picker can route them to its owner.
                WM_KEYDOWN if repeated_command(w as u16, l) => {}
                WM_KEYDOWN if m.side.as_ref().is_some_and(|s| !s.closing) => {
                    a.side_key(w as u16, l)
                }
                WM_KEYDOWN => {
                    m.cancel_tooltips();
                    let key = w as u16;
                    let current = m.hover;
                    match key {
                        VK_ESCAPE => a.tray.fade_out(),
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
// The owner keeps keyboard focus. The owned, nonactivating surface never
// competes with the tray or restores the application's main window.
use std::time::Instant;
fn track(h: HWND) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: h,
        dwHoverTime: 0,
    };
    unsafe {
        TrackMouseEvent(&mut t);
    }
}
fn width(i: usize) -> i32 {
    match i {
        PROFILE => 300,
        PROCESS => 402,
        _ => 330,
    }
}
fn dock_size(work: Rect, menu: Rect, initial: f32, i: usize) -> (i32, f32, bool) {
    let mut scale = initial;
    let room =
        (menu.x - work.x).max(work.x + work.w - menu.x - menu.w) - (6. * scale).round() as i32;
    let page = room < (300. * scale).round() as i32;
    let logical = if page {
        // Single-page navigation retains the keyboard owner. Esc and X
        // return to the stationary tray even on a sub-640 DIP work area.
        scale = scale.min(work.w as f32 / width(i) as f32);
        width(i)
    } else if room >= (width(i) as f32 * scale).round() as i32 {
        width(i)
    } else {
        (room as f32 / scale).floor() as i32
    };
    (logical, scale, page)
}
fn position(work: Rect, parent: Rect, s: f32, i: usize, b: Rect) -> (Rect, bool) {
    let gap = (6. * s).round() as i32;
    let mut r = b.scaled(s);
    let before = parent.x - work.x;
    let after = work.x + work.w - parent.x - parent.w;
    let left = before >= after;
    r.x = if left {
        parent.x - gap - r.w
    } else {
        parent.x + parent.w + gap
    };
    r.x = r.x.clamp(work.x, work.x + (work.w - r.w).max(0));
    r.y = (parent.y + row(i).scaled(s).y).clamp(work.y, work.y + (work.h - r.h).max(0));
    (r, left)
}
impl Menu {
    fn left(&self, i: usize) -> bool {
        position(
            self.work,
            self.size,
            self.scale,
            i,
            rect(0, 0, width(i), 420),
        )
        .1
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Close,
    Erase,
    Clear,
    Pick(usize),
}
struct Side {
    frame_request: Frame,
    surface: Surface,
    page: bool,
    direction: i32,
    duration: f32,
    hwnd: HWND,
    origin: usize,
    p: Popup,
    scale: f32,
    canvas: Option<Canvas>,
    bounds: Rect,
    down: Option<Hit>,
    high: u16,
    wheel: i32,
    error: String,
    closing: bool,
    alpha: f32,
    when: Instant,
}
impl Drop for Side {
    fn drop(&mut self) {
        if self.origin == PROCESS {
            RETIRE_ICONS.set(true);
        }
        unsafe {
            KillTimer(self.hwnd, MOTION);
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            DestroyWindow(self.hwnd);
        }
    }
}
impl Side {
    fn repaint(&self) {
        self.frame_request.request(self.hwnd);
    }
    fn close_rect(&self) -> Rect {
        rect(self.p.box_.w - 42, 5, 36, 36)
    }
    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let p = &self.p;
        if self.close_rect().has(x, y) {
            Some(Hit::Close)
        } else if !p.editor.text.is_empty() && p.erase().has(x, y) {
            Some(Hit::Erase)
        } else if p.bound && p.footer().has(x, y) {
            Some(Hit::Clear)
        } else if !p.loading {
            p.index(x, y).map(Hit::Pick)
        } else {
            None
        }
    }
    fn frame(&self) -> Rect {
        let mut b = self.bounds;
        b.x += self.direction * ((1. - self.alpha) * 5. * self.scale).round() as i32;
        b
    }
    fn fade(&mut self, close: bool) -> bool {
        self.closing = close;
        self.when = Instant::now();
        unsafe {
            if animations() && SetTimer(self.hwnd, MOTION, 15, None) != 0 {
                return true;
            }
            self.alpha = if close { 0. } else { 1. };
            if !self.surface.show(self.hwnd, self.frame(), self.alpha) {
                self.repaint();
            }
            !close
        }
    }
    fn tick(&mut self) -> bool {
        let dt = self.when.elapsed().as_secs_f32();
        self.when = Instant::now();
        self.alpha =
            (self.alpha + dt / if self.closing { -0.09 } else { self.duration }).clamp(0., 1.);
        unsafe {
            if !self.surface.show(self.hwnd, self.frame(), self.alpha) {
                self.repaint();
            }
            if self.alpha >= 1. || self.alpha <= 0. {
                KillTimer(self.hwnd, MOTION);
            }
        }
        !self.closing || self.alpha > 0.
    }
    fn scroll(&mut self, y: i32, offset: i32) {
        let track = self.p.track();
        let span = (track.h - self.p.scroll().h).max(1);
        let pos = (y - track.y - offset).clamp(0, span) as usize;
        self.p.scroll_to(pos * self.p.limit() / span as usize);
    }
}
impl Tray {
    fn side(&self) -> Option<&Side> {
        self.menu.as_ref()?.side.as_ref()
    }
    fn edit(&mut self) -> Option<&mut Side> {
        self.menu.as_mut()?.side.as_mut().filter(|s| !s.closing)
    }
    pub(super) fn editing(&self) -> bool {
        self.side().is_some_and(|s| !s.closing)
    }
    pub(super) fn scanning(&self) -> bool {
        self.side()
            .is_some_and(|s| !s.closing && s.origin == PROCESS)
    }
    pub(super) fn drop_side(&mut self) {
        if let Some(m) = &mut self.menu
            && m.side.take().is_some()
        {
            self.repaint();
        }
    }
    fn collapse(&mut self) {
        if let Some(m) = &mut self.menu
            && let Some(s) = &mut m.side
        {
            m.hover = Some(s.origin);
            m.keyboard = true;
            s.down = None;
            unsafe {
                if GetCapture() == s.hwnd {
                    ReleaseCapture();
                }
            }
            s.p.drag = None;
            s.p.editor.dragging = false;
            if !s.fade(true) {
                m.side = None;
            }
            self.repaint();
        }
    }
    fn fit(&mut self) {
        let Some(m) = &mut self.menu else { return };
        let Some(s) = &mut m.side else { return };
        // Keep the field anchored when filtering. UpdateLayeredWindow commits
        // the old-to-new resize and its first pixels in one operation.
        let mut r = s.p.box_.scaled(s.scale);
        r.x = s.bounds.x;
        r.y = s.bounds.y;
        if r != s.bounds {
            s.bounds = r;
            s.canvas = None;
        }
        s.repaint();
        self.repaint();
    }
    pub(super) fn insert(&mut self, text: &str) {
        if let Some(s) = self.edit() {
            s.error.clear();
            s.down = None;
            s.p.insert(text);
            self.fit();
        }
    }
    fn wheel(&mut self, w: WPARAM) {
        if let Some(s) = self.edit() {
            s.wheel += (w >> 16) as i16 as i32;
            if s.wheel.abs() >= 120 {
                s.p.wheel(s.wheel / 120);
                s.wheel %= 120;
                s.p.hover = None;
                s.down = None;
                s.repaint();
                self.repaint();
            }
        }
    }
}
impl App {
    fn toggle_picker(&mut self, i: usize) {
        if let Some(m) = self.tray.menu.as_mut() {
            m.cancel_tooltips();
        }
        if let Some(s) = self.tray.menu.as_mut().and_then(|m| m.side.as_mut())
            && s.origin == i
        {
            if s.closing {
                s.fade(false);
                if i == PROCESS {
                    self.start_scan();
                }
                self.tray.repaint();
            } else {
                self.tray.collapse();
            }
            return;
        }
        if !self.commit_interval() {
            return;
        }
        let switching = self.tray.side().is_some();
        self.tray.drop_side();
        if i == PROCESS {
            self.processes.clear();
        }
        let Some(mut p) = control(i).and_then(|c| self.picker(c)) else {
            return;
        };
        let Some(m) = self.tray.menu.as_mut() else {
            return;
        };
        let (logical, scale, page) = dock_size(m.work, m.size, m.scale, i);
        p.loading = i == PROCESS;
        p.dock(logical, if i == HOTKEY { 436 } else { 424 });
        let (mut b, left) = position(m.work, m.size, scale, i, p.box_);
        if page {
            b.x = m.size.x.clamp(m.work.x, m.work.x + m.work.w - b.w);
        }
        unsafe {
            let name = wide("HecLoopTrayPicker");
            let inst = GetModuleHandleW(null());
            let mut wc: WNDCLASSEXW = zeroed();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            if GetClassInfoExW(inst, name.as_ptr(), &mut wc) == 0 {
                wc.lpfnWndProc = Some(side_proc);
                wc.lpszClassName = name.as_ptr();
                wc.hInstance = inst;
                wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
                if RegisterClassExW(&wc) == 0 {
                    return;
                }
            }
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                name.as_ptr(),
                wide(NAME).as_ptr(),
                WS_POPUP,
                b.x,
                b.y,
                b.w,
                b.h,
                m.hwnd,
                null_mut(),
                inst,
                null(),
            );
            if h.is_null() {
                return;
            }
            if page {
                m.surface.show(m.hwnd, m.size, 0.);
            }
            m.side = Some(Side {
                frame_request: Frame::default(),
                surface: Surface::default(),
                page,
                direction: if page {
                    0
                } else if left {
                    1
                } else {
                    -1
                },
                duration: if switching { 0.10 } else { 0.12 },
                hwnd: h,
                origin: i,
                p,
                scale,
                bounds: b,
                canvas: None,
                down: None,
                high: 0,
                wheel: 0,
                error: String::new(),
                closing: false,
                alpha: 0.,
                when: Instant::now(),
            });
            let dc = GetDC(h);
            if !dc.is_null() {
                self.render_side(dc);
                ReleaseDC(h, dc);
            }
            if self.tray.side().is_none_or(|s| s.canvas.is_none()) {
                self.tray.drop_side();
                return;
            }
            ShowWindow(h, SW_SHOWNOACTIVATE);
            if let Some(s) = self.tray.edit() {
                if let Some(c) = &s.canvas
                    && !s.surface.first(h, c)
                {
                    s.repaint();
                }
                s.fade(false);
                s.repaint();
            }
            self.tray.repaint();
            if i == PROCESS {
                self.start_scan();
            }
        }
    }
    fn render_side(&mut self, dc: HDC) {
        let Some(s) = self.tray.menu.as_mut().and_then(|m| m.side.as_mut()) else {
            return;
        };
        let b = s.bounds;
        let Some(mut c) = s
            .canvas
            .take()
            .or_else(|| Canvas::new(dc, b.w, b.h, s.scale))
        else {
            return;
        };
        c.recover(dc);
        let Some(s) = self.tray.side() else { return };
        let p = &s.p;
        let d = p.box_;
        let t = Theme::transition(f32::from(self.cfg.dark)).picker();
        c.render_regions(&[renderer::native(rect(0, 0, b.w, b.h))], |g| {
            g.popup_surface(SIDE_RADIUS, t.outline, t.card);
            let name = match s.origin {
                PROFILE => {
                    paint::profile_icon(g, self.badge, 23, 23, t.dim, t.card);
                    self.l("Профили", "Profiles")
                }
                PROCESS => {
                    g.border(rect(15, 16, 16, 13), 2, t.dim, t.card);
                    g.line((16, 20), (30, 20), 1, t.dim);
                    self.l("Приложение", "Application")
                }
                _ => {
                    g.border(rect(14, 16, 18, 12), 2, t.dim, t.card);
                    for x in [17, 21, 25, 28] {
                        g.line((x, 19), (x, 21), 1, t.dim)
                    }
                    g.line((19, 24), (27, 24), 1, t.dim);
                    self.l("Клавиша активации", "Activation key")
                }
            };
            if s.error.is_empty() {
                g.label(rect(42, 3, d.w - 86, 40), name, 14, t.fg, true, false);
            } else {
                g.txt(rect(42, 3, d.w - 86, 40), &s.error, 12, t.red);
            }
            let x = s.close_rect().x + 18;
            for v in [-5, 5] {
                g.line((x - 5, 23 + v), (x + 5, 23 - v), 2, t.dim);
            }
            self.draw_picker(g, p, &t, d);
        });
        if let Some(s) = self.tray.menu.as_mut().and_then(|m| m.side.as_mut()) {
            let shown = s
                .surface
                .present(s.hwnd, &c, s.frame(), s.alpha, SIDE_RADIUS, t);
            if shown || s.canvas.is_some() || unsafe { IsWindowVisible(s.hwnd) } != 0 {
                s.frame_request.presented(s.hwnd, shown);
                s.canvas = Some(c);
            } else {
                self.tray.drop_side();
            }
        }
    }
    fn refresh_side(&mut self) {
        let Some(s) = self.tray.edit() else {
            return;
        };
        let i = s.origin;
        let Some(p) = control(i).and_then(|c| self.picker(c)) else {
            return;
        };
        if let Some(s) = self.tray.edit() {
            s.down = None;
            if !s.p.loading {
                s.error.clear();
            }
            s.p.all = p.all;
            s.p.selected = p.selected;
            s.p.bound = p.bound;
            s.p.focus = FocusPart::Edit;
            s.p.rebuild();
            self.tray.fit();
        }
    }
    pub(super) fn finish_tray_scan(&mut self, items: Option<Vec<processes::Process>>) {
        let error = items.is_none();
        self.processes = items.unwrap_or_default();
        self.refresh_side();
        if let Some(s) = self.tray.edit() {
            s.p.loading = false;
            s.p.error = error;
            s.repaint();
        }
    }
    fn side_action(&mut self, hit: Hit) {
        let Some(s) = self.tray.edit() else {
            return;
        };
        let origin = s.origin;
        let list = s.p.list;
        let id = match hit {
            Hit::Close => {
                self.tray.collapse();
                return;
            }
            Hit::Erase => {
                s.error.clear();
                s.p.clear();
                self.tray.fit();
                return;
            }
            Hit::Clear if s.p.bound => 0,
            Hit::Pick(j) if !s.p.loading => {
                let Some(&index) = s.p.filtered.get(j) else {
                    return;
                };
                s.p.all[index].id
            }
            _ => return,
        };
        if !allowed(origin, self) {
            self.tray.drop_side();
            return;
        }
        if self.pick(list, id) {
            if matches!(list, List::Profiles | List::Processes)
                && let Some(m) = self.tray.menu.as_mut()
            {
                m.client = None;
            }
            self.tray.collapse();
        } else if let Some(s) = self.tray.edit() {
            let msg: String = if list == List::Hotkeys && self.cfg.active().check_hot(id).is_err() {
                (if self.cfg.en {
                    "Key assigned to an enabled action"
                } else {
                    "Клавиша назначена активной строке"
                })
                .into()
            } else if list == List::Hotkeys
                && self.notice == language::issue(Issue::Unavailable, self.cfg.en)
            {
                (if self.cfg.en {
                    "Activation key unavailable"
                } else {
                    "Клавиша недоступна"
                })
                .into()
            } else {
                self.notice.clone()
            };
            s.error = msg;
            s.repaint();
            if list == List::Processes {
                s.p.all.clear();
                s.p.rebuild();
                s.p.loading = true;
                self.processes.clear();
                self.tray.fit();
                self.start_scan();
            }
        }
    }
    fn side_char(&mut self, u: u16) {
        if let Some(s) = self.tray.edit() {
            if (0xd800..0xdc00).contains(&u) {
                s.high = u;
                return;
            }
            let high = std::mem::take(&mut s.high);
            if u < 32 || u == 127 {
                return;
            }
            let units = [high, u];
            if let Ok(text) = String::from_utf16(&units[usize::from(high == 0)..]) {
                self.tray.insert(&text);
            }
        }
    }
    fn side_key(&mut self, k: u16, l: LPARAM) {
        let Some(s) = self.tray.edit() else {
            return;
        };
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
        let p = &mut s.p;
        let ed = &mut p.editor;
        s.down = None;
        match k {
            VK_ESCAPE => {
                self.tray.collapse();
                return;
            }
            VK_RETURN if l & (1 << 30) == 0 => {
                let hit = if p.focus == FocusPart::Clear {
                    Some(Hit::Clear)
                } else {
                    p.active().map(Hit::Pick)
                };
                if let Some(hit) = hit {
                    self.side_action(hit);
                }
                return;
            }
            VK_TAB => p.tab(shift),
            VK_DOWN | VK_UP | VK_PRIOR | VK_NEXT => p.step(match k {
                VK_DOWN => 1,
                VK_UP => -1,
                VK_PRIOR => -p.page(),
                _ => p.page(),
            }),
            VK_HOME | VK_END if p.focus == FocusPart::Results => {
                p.step(if k == VK_HOME { -10000 } else { 10000 })
            }
            VK_HOME | VK_END => ed.move_to(if k == VK_HOME { 0 } else { ed.text.len() }, shift),
            VK_LEFT | VK_RIGHT => {
                ed.arrow(k == VK_RIGHT, ctrl, shift);
                p.focus = FocusPart::Edit;
            }
            VK_A if ctrl => {
                ed.anchor = 0;
                ed.caret = ed.text.len();
                p.focus = FocusPart::Edit;
            }
            VK_V if ctrl => {
                self.paste();
                return;
            }
            VK_X | VK_C if ctrl => {
                let range = ed.range();
                if !range.is_empty() && help::copy_text(s.hwnd, &ed.text[range]) && k == VK_X {
                    p.insert("");
                }
            }
            VK_BACK | VK_DELETE => {
                ed.delete(k == VK_DELETE, ctrl);
                p.focus = FocusPart::Edit;
                p.rebuild();
            }
            _ => return,
        }
        s.error.clear();
        p.hover = None;
        self.tray.fit();
    }
    fn side_mouse(&mut self, msg: u32, l: LPARAM) {
        let Some(s) = self.tray.edit() else { return };
        let x = (l as i16 as f32 / s.scale) as i32;
        let y = ((l >> 16) as i16 as f32 / s.scale) as i32;
        let hit = s.hit(x, y);
        let h = s.hwnd;
        match msg {
            WM_LBUTTONDOWN => {
                let p = &mut s.p;
                s.down = hit;
                if p.limit() > 0 && p.track().has(x, y) {
                    let thumb = p.scroll();
                    let offset = if thumb.has(x, y) {
                        y - thumb.y
                    } else {
                        thumb.h / 2
                    };
                    p.drag = Some(offset);
                    s.down = None;
                    s.scroll(y, offset);
                } else if hit.is_none() && p.field().has(x, y) {
                    p.focus = FocusPart::Edit;
                    p.editor
                        .hit(x, unsafe { GetKeyState(VK_SHIFT as i32) < 0 }, false);
                    p.editor.dragging = true;
                }
                unsafe {
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE => {
                track(h);
                if let Some(offset) = s.p.drag {
                    s.scroll(y, offset);
                } else if s.p.editor.dragging {
                    s.p.editor.hit(x, true, false);
                } else {
                    let next = s.p.index(x, y);
                    if next == s.p.hover {
                        return;
                    }
                    s.p.hover = next;
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => {
                let pressed = s.down.take();
                s.p.drag = None;
                s.p.editor.dragging = false;
                unsafe {
                    if GetCapture() == h {
                        ReleaseCapture();
                    }
                }
                if msg == WM_LBUTTONUP
                    && pressed == hit
                    && let Some(clicked) = hit
                {
                    self.side_action(clicked);
                    return;
                }
            }
            _ => s.p.hover = None,
        }
        s.repaint();
        self.tray.repaint();
    }
}
unsafe extern "system" fn side_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_ERASEBKGND => return 1,
            _ => {}
        }
        let handled = APP.with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                if matches!(msg, WM_PAINT | FRAME) {
                    if msg == WM_PAINT {
                        ValidateRect(h, null());
                    }
                    let previous = DEFERRED_SIDE.get();
                    DEFERRED_SIDE.set((h, msg == FRAME || previous == (h, true)));
                    return true;
                }
                return false;
            };
            let Some(a) = slot
                .as_mut()
                .filter(|a| a.tray.side().is_some_and(|s| s.hwnd == h))
            else {
                return false;
            };
            match msg {
                WM_PAINT | FRAME => {
                    if msg == WM_PAINT {
                        validate(h);
                    }
                    if let Some(s) = a.tray.side()
                        && s.frame_request.take(msg)
                        && let Some(dc) = FrameDc::get(&s.frame_request, h)
                    {
                        a.render_side(dc.0);
                    }
                }
                WM_TIMER if w == MOTION => {
                    if let Some(s) = a.tray.menu.as_mut().and_then(|m| m.side.as_mut())
                        && !s.tick()
                    {
                        a.tray.drop_side();
                    }
                }
                WM_CLOSE => a.tray.collapse(),
                WM_MOUSEWHEEL => a.tray.wheel(w),
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED
                | WM_CANCELMODE | 0x02a3 => a.side_mouse(msg, l),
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
        PERSON => paint::person(g, x, y, c),
        PIN_ROW => {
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

    let w = MENU_WIDTH;
    g.popup_surface(MENU_RADIUS, t.outline, t.card);
    for (i, offset) in [0, ALWAYS_ON_TOP_SETTING].into_iter().enumerate() {
        let r = row(FIRST_SETTING + offset);
        paint::band(g, rect(12, r.y - 26, w - 24, 24), i, a.cfg.en, &t)
    }
    for y in [175, TRAY_SETTINGS_END + 6, TRAY_SETTINGS_END + 89] {
        g.fill(rect(20, y, w - 40, 1), 0, t.edge);
    }
    let profile = a.cfg.active();
    let process: std::borrow::Cow<'_, str> = match &profile.target {
        Binding::Diablo | Binding::Poe => match m.presence {
            processes::Presence::Exited | processes::Presence::Missing => {
                let poe = profile.target == Binding::Poe;
                let full = waiting_label(poe, a.cfg.en, false);
                waiting_label(poe, a.cfg.en, g.width(full, 13) > value_width(g)).into()
            }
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
                .into()
            }
        },
        Binding::Unselected => empty_target(g, a.cfg.en, a.target_name()).into(),
        _ => a.target_name().into(),
    };
    let line = |x, y, u, v| g.line((x, y), (u, v), 1, t.dim);
    for (n, idx) in [PROFILE, PROCESS, HOTKEY].into_iter().enumerate() {
        let r = row(idx);
        let active = m
            .side
            .as_ref()
            .is_some_and(|s| s.origin == idx && !s.closing);
        let heat = m.motion.value(
            Part::TrayRow(idx),
            m.hover == Some(idx) && allowed(idx, a),
            now,
        );
        let bg = if active {
            t.soft
        } else {
            paint::blend(t.card, t.hover, heat)
        };
        if active || heat > 0. {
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
            let (tail, tip) = if m.left(idx) {
                (w - 22, w - 26)
            } else {
                (w - 26, w - 22)
            };
            line(tail, cy - 4, tip, cy);
            line(tip, cy, tail, cy + 4)
        }
    }
    let activation = paint::field_label(g, Catalog::Activation, profile.hot, a.cfg.en, w - 205, 13);
    for (n, (title, value)) in [
        (a.l("Профиль", "Profile"), &profile.name[..]),
        (a.l("Приложение", "Application"), &process),
        (
            a.l("Клавиша активации", "Activation key"),
            activation.as_ref(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = row(PROFILE + n).y + 1;
        if !g.visible(row(PROFILE + n)) {
            continue;
        }
        g.txt(rect(40, y, 125, 23), title, 13, t.dim);
        let value = if n == 2 && !a.cfg.en && g.width(value, 13) > value_width(g) {
            value.strip_suffix(" мыши").unwrap_or(value)
        } else {
            value
        };
        let value = paint::fit(g, value, 13, false, value_width(g));
        g.txt(
            rect(171, y, w - 204, 23),
            &value,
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
        let locked = i == PERSON && profile.requires_low_load();
        let valid = allowed(i, a) || locked;
        let active = !matches!(i, THEME_ROW | LANG_ROW) && valid && m.hover == Some(i);
        let pressed = active && m.down == Some(i);
        let heat = if !matches!(i, THEME_ROW | LANG_ROW) && valid {
            m.motion.value(Part::TrayRow(i), active, now)
        } else {
            0.
        };
        let selected = (FIRST_SETTING..=PERSON).contains(&i) && a.option(i - FIRST_SETTING);
        let bg = if pressed || active && m.keyboard {
            t.soft
        } else if selected {
            t.selected(i - FIRST_SETTING, heat)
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
            g.fill(r, 9, paint::action_color(&t, a.running, active && !pressed));
            paint::play(g, w / 2 - 37, cy, a.running, 0xffffff);
            g.mid(rect(r.x + 10, r.y, r.w, r.h), a.start_text(), 16, 0xffffff);
            continue;
        }
        if selected || active || heat > 0. {
            g.fill(r, 8, bg);
        }
        if i == 0 {
            g.icon(a.tray.icon(15, 26, m.scale), rect(20, cy - 13, 26, 26));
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
                if g.visible(r)
                    && let Some(badge) = menu_status(g, cy, label, a.state, a.cfg.en)
                {
                    badge.paint(g, t.card, t.status(a.state));
                }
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
                    paint::blend(t.ink(0x414a5b, 0x68778b), t.ink(0x4374df, 0x3b6cd3), pos)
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
    if let Some(s) = m
        .side
        .as_ref()
        .filter(|s| !s.closing && !s.page && matches!(s.origin, PROFILE | PROCESS))
        && let Some(item) =
            s.p.hover
                .and_then(|i| s.p.filtered.get(i))
                .map(|&n| &s.p.all[n])
    {
        let badge = if item.pid.is_empty() {
            0
        } else {
            g.text_width(&item.pid, 12, true) + 18
        };
        let available = s.p.box_.w - 96 - badge;
        if g.text_width(&item.name, 14, true) > available || g.width(&item.subtitle, 13) > available
        {
            let mut lines = Vec::new();
            for value in [&item.name, &item.subtitle] {
                if !value.is_empty() {
                    paint::wrap_detail(value, &mut lines, |v| {
                        paint::fitting_prefix(g, v, 13, false, 292)
                    });
                }
            }
            let h = (lines.len().min(21) * 18 + 16) as i32;
            g.border(rect(10, 183, 320, h), 7, t.outline, t.field);
            for (n, line) in lines.iter().take(21).enumerate() {
                g.txt(rect(23, 191 + n as i32 * 18, 294, 18), line, 13, t.fg);
            }
        }
    }
    // Bounds and text come from one snapshot, even while crossing a gap.
    if let Some(tip) = m.tip.shown() {
        let f = m.tip.level(now);
        let edge = paint::blend(t.card, t.outline, f);
        let bg = paint::blend(t.card, t.hover, f);
        let ink = paint::blend(bg, t.fg, f);
        if tip.wide {
            let (bounds, lines) =
                simulation_tip(tip.text, |s, w| paint::fitting_prefix(g, s, 14, false, w));
            g.border(bounds, 7, edge, bg);
            let area = bounds.inset(TIP_PADDING);
            let mut line = rect(area.x, area.y, area.w, TIP_LINE);
            for text in lines {
                g.txt(line, text, 14, ink);
                line.y += line.h;
            }
        } else {
            let bounds = short_tip_bounds();
            g.border(bounds, 7, edge, bg);
            g.mid(bounds, tip.text, 14, ink);
        }
    }
}

#[test]
fn compact_tip_keeps_the_text_and_anchor_together() {
    let start = Instant::now();
    let at = |ms| start + std::time::Duration::from_millis(ms);
    let mut cfg = Config {
        en: true,
        ..Config::default()
    };
    let mut tip = HoverHint::default();
    tip.target(CompactTip::resolve(Some(PERSON), &cfg), start, true);
    assert!(tip.tick(at(50), true));
    assert!(tip.tick(at(150), true));
    let wide = tip.shown().unwrap().text;
    for (ms, item) in [(260, DARK), (270, LANG_ROW), (280, PERSON)] {
        let update = tip.target(CompactTip::resolve(Some(item), &cfg), at(ms), true);
        assert!(update.repaint && !update.reschedule);
        let current = tip.shown().unwrap();
        assert_eq!(current.wide, item == PERSON);
        assert_eq!(
            current.text,
            match item {
                DARK => language::tip(Control::Theme(true), true),
                LANG_ROW => "Русский",
                _ => wide,
            }
        );
        assert_eq!(tip.level(at(ms)), 1.);
        assert_eq!(tip.delay(at(ms)), None);
    }
    cfg.en = false;
    cfg.edit().target = Binding::Poe;
    let update = tip.target(CompactTip::resolve(Some(PERSON), &cfg), at(290), true);
    assert!(update.repaint && !update.reschedule);
    assert_eq!(tip.shown().unwrap().text, language::forced_tray(false));
    assert!(!tip.tick(at(500), true));
    assert_eq!(tip.delay(at(500)), None);
}

#[test]
fn compact_tip_inherits_detail_visibility() {
    let now = Instant::now();
    let cfg = Config::default();
    let mut tip = HoverHint::default();
    let target = || CompactTip::resolve(Some(ENGLISH), &cfg);
    let change = tip.target_on_surface(target(), now, true, Some(1.), None);
    assert!(change.repaint && !change.reschedule);
    assert_eq!(tip.shown().unwrap().text, "English");
    assert_eq!(tip.level(now), 1.);
    assert_eq!(tip.delay(now), None);
    let mut tip = HoverHint::default();
    let at = now + std::time::Duration::from_millis(12);
    tip.target_on_surface(target(), now, true, None, Some(at));
    assert_eq!(tip.delay(now), Some(12));
    assert!(tip.tick(at, true));
    assert!(tip.shown().is_some());
}

#[test]
fn simulation_tip_matches_visible_lines() {
    let anchor = row(PERSON);
    assert!(tip_damage(Some(true), Some(false)).is_none());
    assert!(tip_damage(Some(false), Some(true)).is_none());
    let small = short_tip_bounds();
    let band = tip_damage(Some(false), None).unwrap();
    assert!(band.y <= small.y && band.y + band.h >= small.y + small.h);
    let (single, lines) = simulation_tip("Minimum interval: 400 ms.", |s, _| s.len());
    assert_eq!(single.h, 36);
    assert_eq!(lines.len(), 1);
    for en in [false, true] {
        for text in [
            language::tip(Control::Setting(LOW_LOAD_SETTING), en),
            language::simulation_enabled(en),
            language::forced_tray(en),
        ] {
            for advance in [6, 7, 8, 9] {
                let (bounds, lines) = simulation_tip(text, |s, w| {
                    s.char_indices()
                        .nth((w / advance) as usize)
                        .map_or(s.len(), |(i, _)| i)
                });
                assert_eq!(lines.join(" "), text);
                assert_eq!(bounds.h, 16 + 20 * lines.len() as i32);
                assert!(
                    lines
                        .iter()
                        .all(|l| l.chars().count() as i32 * advance <= bounds.w - 16)
                );
                for scale in [1., 1.25, 1.5, 1.75, 2.] {
                    let b = bounds.scaled(scale);
                    assert!(!b.overlaps(anchor.scaled(scale)));
                    assert!(b.y + b.h <= (TRAY_SETTINGS_END as f32 * scale).round() as i32);
                }
            }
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
        for (role, size) in [
            (1, 34),
            (15, 26),
            (16, 32),
            (11, 32),
            (12, 32),
            (13, 32),
            (14, 32),
        ] {
            let icon = tray.icon(role, size, scale);
            assert!(!icon.is_null() && icon == tray.icon(role, size, scale));
        }
        let frames = [7, 8, 9, 10].map(|role| tray.icon(role, 16, scale));
        for (i, &handle) in frames.iter().enumerate() {
            assert!(!handle.is_null() && !frames[..i].contains(&handle));
            assert_eq!(handle, tray.icon(i + 7, 16, scale));
            assert_ne!(tray_status(i, true), tray_status(i, false));
        }
    }
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6, 7].map(shell_state),
        [0, 1, 2, 3, 3, 3, 2, 2]
    );
    assert_eq!(tray_status(0, true), "Stopped");
    assert_eq!(tray_status(1, true), "Running");
    assert_eq!(tray_status(2, false), "Ожидание окна");
}

#[test]
fn picker_stays_on_tray_monitor() {
    for dpi in [96, 120, 144, 192] {
        for work in [
            rect(-1920, -100, 1920, 1040),
            rect(10, 80, 1280, 640),
            rect(-410, 0, 410, 700),
        ] {
            for x in [work.x, work.x + work.w - 1] {
                let (r, s) = place_menu(work, (x, work.y + work.h - 1), dpi);
                for i in PROFILE..=HOTKEY {
                    let scale = s.min(work.w as f32 / width(i) as f32);
                    let (b, left) = position(work, r, scale, i, rect(0, 0, width(i), 436));
                    assert!(b.x >= work.x && b.y >= work.y);
                    assert!(b.x + b.w <= work.x + work.w && b.y + b.h <= work.y + work.h);
                    if work.w > r.w + b.w + 40 {
                        assert_eq!(left, x != work.x);
                        let gap = if left {
                            r.x - b.x - b.w
                        } else {
                            b.x - r.x - r.w
                        };
                        assert_eq!(gap, (6. * scale).round() as i32);
                    }
                }
            }
        }
        let l = Layout::for_rows(1600, 1200, dpi, 9);
        let field = l.at(Control::Process);
        let r = l.process_card;
        assert!(((field.y - 31 - r.y) - (r.y + r.h - field.y - field.h)).abs() <= 1);
        let button = l.help_buttons()[0];
        assert_eq!(button.y + button.h / 2, l.help().y + 487);
    }
}

#[test]
fn held_commands_do_not_cross_picker_boundary() {
    for k in [VK_ESCAPE, VK_SPACE, VK_RETURN] {
        assert!(!repeated_command(k, 1));
        assert!(repeated_command(k, 1 << 30 | 1));
        assert!(repeated_command(k, 1 << 30 | 17));
        assert!(!repeated_command(k, 1));
    }
    for k in [
        VK_UP, VK_DOWN, VK_BACK, VK_LEFT, VK_RIGHT, VK_DELETE, VK_NEXT, VK_PRIOR,
    ] {
        assert!(!repeated_command(k, 1 << 30 | 2));
    }
}
#[test]
fn desktop_matrix_on_both_sides() {
    let mut cases = 0;
    for (w, h) in [
        (1280, 720),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
        (1920, 1200),
        (2560, 1440),
        (2560, 1600),
        (3840, 2160),
    ] {
        for dpi in [96, 120, 144, 168, 192] {
            for reserved in [0, 48] {
                let work = rect(-w, -h / 3, w, h - reserved);
                let inside = |p: Rect| {
                    p.x >= work.x
                        && p.y >= work.y
                        && p.x + p.w <= work.x + work.w
                        && p.y + p.h <= work.y + work.h
                };
                for rows in [1, 5, 6, 10, 11, 14, 15] {
                    let l = Layout::for_rows(w, work.h, dpi, rows);
                    assert_eq!(l.left.y + l.left.h, l.settings.y + l.settings.h);
                    for r in [l.left, l.settings, l.process_card, l.right, l.help()] {
                        let r = r.scaled(l.scale);
                        assert!(
                            r.x >= 0 && r.y >= 0 && r.x + r.w <= w + 1 && r.y + r.h <= work.h + 1
                        );
                    }
                }
                for x in [work.x, work.x + w - 1] {
                    for y in [work.y, work.y + work.h - 1] {
                        let (r, s) = place_menu(work, (x, y), dpi);
                        assert!(inside(r));
                        for i in PROFILE..=HOTKEY {
                            let (b, left) = position(work, r, s, i, rect(0, 0, width(i), 436));
                            assert_eq!(left, x != work.x);
                            assert!(inside(b) && !r.overlaps(b));
                            let hit = row(i).scaled(s);
                            assert!(row(i).has(
                                ((hit.x + hit.w / 2) as f32 / s).round() as i32,
                                ((hit.y + hit.h / 2) as f32 / s).round() as i32
                            ));
                        }
                        for width in [292, 340] {
                            for height in [42, 62, 142, 400] {
                                let b = hint_bounds(work, r, s, width, height);
                                assert!(inside(b) && !b.overlaps(r));
                            }
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 320);
}

#[cfg(test)]
#[test]
fn popup_region_matches_pixels_on_all_four_edges() {
    use std::io::Write;

    struct Region(HRGN);
    impl Drop for Region {
        fn drop(&mut self) {
            let deleted = unsafe { DeleteObject(self.0) };
            if !std::thread::panicking() {
                assert_ne!(deleted, 0);
            }
        }
    }
    impl Region {
        fn bounds(&self) -> Rect {
            assert!(!self.0.is_null());
            let mut b: RECT = unsafe { zeroed() };
            assert_ne!(unsafe { GetRgnBox(self.0, &mut b) }, 0);
            rect(b.left, b.top, b.right - b.left, b.bottom - b.top)
        }
    }

    let mut cases = 0;
    let mut asymmetric = Vec::new();
    for dpi in [96, 106, 120, 130, 144, 168, 192] {
        let scale = dpi as f32 / 96.;
        let px = |n: i32| (n * dpi + 48) / 96;
        for (radius, w, h) in [
            (MENU_RADIUS, 340, 604),
            (SIDE_RADIUS, 401, 305),
            (HINT_RADIUS, 293, 63),
        ] {
            let k = renderer::popup_diameter(radius, scale);
            assert_eq!(k, px(2 * radius));
            let r = rect(0, 0, w, h).scaled(scale);
            assert_eq!(r, rect(0, 0, px(w), px(h)));
            assert_eq!(scale.round() as i32, px(1));
            for inset in [0, px(1)] {
                cases += 1;
                let b = r.inset(inset);
                let d = k - 2 * inset;
                let context = format!("dpi={dpi} width={w} inset={inset} diameter={d}");
                let actual = Region(renderer::rounded_region(b, d));
                assert_eq!(actual.bounds(), b, "{context}");

                // Check the exclusive last pixel independently, including at odd diameters.
                let raw = Region(unsafe { CreateRoundRectRgn(0, 0, b.w, b.h, d, d) });
                assert_eq!(raw.bounds(), rect(0, 0, b.w - 1, b.h - 1), "{context}");
                let native = Region(unsafe { CreateRoundRectRgn(0, 0, b.w + 1, b.h + 1, d, d) });
                assert_eq!(native.bounds(), rect(0, 0, b.w, b.h), "{context}");
                let mask = surface::region_mask(native.0, b.w, b.h);
                assert_ne!(unsafe { OffsetRgn(native.0, b.x, b.y) }, 0);
                assert_ne!(unsafe { EqualRgn(actual.0, native.0) }, 0, "{context}");

                // GDI chooses which boundary pixels belong to an arc. Check each
                // corner against its own painted pixels, not the opposite corner.
                let rows = |y: i32| {
                    let start = (y * b.w) as usize;
                    &mask[start..start + b.w as usize]
                };
                let mut previous = [d / 2; 4];
                let mut first = None;
                for y in 0..=(b.h - 1) / 2 {
                    let mut cuts = [0; 4];
                    for (side, line) in [y, b.h - 1 - y].into_iter().enumerate() {
                        let row = rows(line);
                        let left = row.iter().position(|&p| p).expect("empty scanline");
                        let right = row.iter().rposition(|&p| p).unwrap();
                        assert!(row[left..=right].iter().all(|&p| p), "{context} y={line}");
                        cuts[side * 2] = left as i32;
                        cuts[side * 2 + 1] = b.w - 1 - right as i32;
                        if y <= k / 2 {
                            for x in 0..=k / 2 {
                                for col in [x, b.w - 1 - x] {
                                    let hit =
                                        unsafe { PtInRegion(actual.0, b.x + col, b.y + line) };
                                    assert_eq!(
                                        hit != 0,
                                        row[col as usize],
                                        "{context} ({col},{line})"
                                    );
                                }
                            }
                        }
                    }
                    // Four open corners, monotone arcs and complete straight edges.
                    assert!(y != 0 || cuts.iter().all(|&c| c > 0), "{context}");
                    assert!(
                        cuts.iter().zip(previous).all(|(&c, p)| c <= p),
                        "{context} y={y}"
                    );
                    if y >= d / 2 {
                        assert_eq!(cuts, [0; 4], "{context} y={y}");
                    }
                    if first.is_none() && cuts != [cuts[0]; 4] {
                        first = Some((y, cuts));
                    }
                    previous = cuts;
                }
                if let Some((y, cuts)) = first {
                    asymmetric.push(format!("{context} y={y} cuts={cuts:?}"));
                }
            }
        }
    }
    assert_eq!(cases, 42);
    // Record native rasterization differences even on successful CI runs.
    writeln!(
        std::io::stdout().lock(),
        "GDI: {cases} regions, {} asymmetric (TL TR BL BR)\n{}",
        asymmetric.len(),
        asymmetric.join("\n")
    )
    .unwrap();
}

#[test]
fn pairs_across_every_anchor() {
    let mut checked = 0u64;
    let mut pages = 0;
    for (w, h) in [
        (1024, 728),
        (1280, 984),
        (1080, 1872),
        (768, 1320),
        (410, 730),
        (1920, 1080),
        (1920, 1200),
        (2560, 1600),
    ] {
        for dpi in [96, 120, 144, 168, 192] {
            for work in [
                rect(0, 0, w, h),
                rect(-w, 48, w, h - 48),
                rect(-w + 48, -500, w - 48, h),
                rect(0, -h, w, h - 48),
            ] {
                for x in work.x..work.x + work.w {
                    for y in [work.y, work.y + work.h / 2, work.y + work.h - 1] {
                        let (menu, s) = place_menu(work, (x, y), dpi);
                        for i in PROFILE..=HOTKEY {
                            let (logical, z, page) = dock_size(work, menu, s, i);
                            let (r, left) = position(work, menu, z, i, rect(0, 0, logical, 436));
                            assert!(r.w <= work.w && r.y >= work.y && r.y + r.h <= work.y + work.h);
                            if page {
                                pages += 1;
                                assert!(work.w - menu.w < (306. * s).round() as i32 + 1);
                            } else {
                                assert!(logical >= 299 && logical <= width(i));
                                assert!(!r.overlaps(menu));
                                assert_eq!(
                                    if left {
                                        menu.x - r.x - r.w
                                    } else {
                                        r.x - menu.x - menu.w
                                    },
                                    (6. * s).round() as i32
                                );
                                assert!(r.x >= work.x && r.x + r.w <= work.x + work.w);
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    println!("PAIR checked={checked} single_page={pages}");
}

#[test]
fn layered_frames_coalesce_and_rearm_after_consumption_or_queue_failure() {
    let f = Frame::default();
    assert!(!f.take(FRAME));
    assert!(!f.queue(|| false));
    assert!(f.take(WM_PAINT));
    assert!(f.queue(|| true));
    for _ in 0..100 {
        assert!(f.queue(|| panic!("duplicate frame")));
    }
    assert!(!f.take(WM_PAINT));
    assert!(f.take(FRAME));
    assert!(!f.take(FRAME));
    assert!(f.queue(|| true));
    assert!(f.take(FRAME));
    assert!(f.retry());
    assert!(!f.retry());
}

#[test]
fn setting_ticks_never_clip_a_palette_or_menu_change() {
    let mut d = SettingsDamage::default();
    d.add(Part::TrayRow(LAST_SETTING));
    d.add(Part::Toggle(Control::Setting(0)));
    let band = d.band().unwrap();
    for i in FIRST_SETTING..=LAST_SETTING {
        let r = row(i);
        assert!(r.y >= band.y && r.y + r.h <= band.y + band.h);
    }
    d.add(Part::Palette);
    assert!(d.band().is_none());
    let mut d = SettingsDamage::default();
    d.add(Part::Menu);
    d.add(Part::TrayRow(FIRST_SETTING));
    assert!(d.band().is_none());
}

#[cfg(test)]
mod text_geometry {
    use super::*;

    fn with_fonts(check: impl Fn(&Canvas, bool)) {
        // Use the application's own font cache and metric backend, including
        // its pixel rounding. The test window is never displayed.
        unsafe {
            let co = windows_sys::Win32::System::Com::CoInitializeEx(null_mut(), 2);
            let dc = GetDC(null_mut());
            assert!(!dc.is_null());
            for scale in [1., 1.25, 1.5, 1.75, 2.] {
                let g = Canvas::new(dc, 128, 64, scale).unwrap();
                for en in [false, true] {
                    check(&g, en);
                }
            }
            ReleaseDC(null_mut(), dc);
            if co >= 0 {
                windows_sys::Win32::System::Com::CoUninitialize();
            }
        }
    }

    fn fits(g: &Canvas, text: &str, size: i32, bold: bool, width: i32) {
        let actual = g.text_width(text, size, bold);
        assert!(
            (1..=width).contains(&actual),
            "{text:?} at {}x: {actual} / {width} DIP",
            g.scale
        );
    }

    #[test]
    fn empty_application_uses_the_entire_value_column() {
        with_fonts(|g, en| {
            let original = if en {
                "Select an application"
            } else {
                "Выберите приложение"
            };
            let text = empty_target(g, en, original);
            fits(g, text, 13, false, value_width(g));
            if g.scale == 1. && g.width(original, 13) <= MENU_WIDTH - 204 {
                assert_eq!(text, original);
            }
            assert!(!text.ends_with('…'));
        });
    }

    #[test]
    fn status_badges_use_measured_fonts_and_fixed_anchors() {
        with_fonts(|g, en| {
            let dpi = (96. * g.scale) as u32;
            let controls = if en {
                "Controls"
            } else {
                "Управление"
            };
            let open = if en {
                "Open HecLoop"
            } else {
                "Открыть HecLoop"
            };
            for dark in [true, false] {
                let t = Theme::new(dark);
                for state in 0..8 {
                    for width in [960, 1280, MENU_WIDTH] {
                        let main = width != MENU_WIDTH;
                        let layout = Layout::new(
                            (width as f32 * g.scale) as i32,
                            (900. * g.scale) as i32,
                            dpi,
                        );
                        let card = layout.right;
                        let start = layout.at(Control::Start);
                        let (badge, left, right, size, pad, height) = if main {
                            (
                                paint::main_status(g, card, controls, state, en),
                                card.x + 42 + g.text_width(controls, 17, true) + 10,
                                card.x + card.w - 18,
                                14,
                                12,
                                28,
                            )
                        } else {
                            (
                                menu_status(g, 26, open, state, en),
                                53 + g.text_width(open, 15, true) + 5,
                                MENU_WIDTH - 46,
                                12,
                                10,
                                24,
                            )
                        };
                        let badge = badge.unwrap_or_else(|| {
                            panic!(
                                "missing {state} {dpi} {width} {en} available {}",
                                right - left
                            )
                        });
                        let b = badge.pill;
                        let measured = g.text_width(badge.text, size, true);
                        let lead = if main { 16 } else { 0 };
                        let l = (b.w - measured - lead) / 2;
                        let r = b.w - measured - lead - l;
                        let compact = badge.text != tray_status(state, en);
                        println!(
                            "BADGE,{},{state},{},{},{dpi},{width},{},{measured},{},{l},{r},{compact},{},{},{}",
                            if main { "main" } else { "tray" },
                            if en { "EN" } else { "RU" },
                            if dark { "Dark" } else { "Mist Light" },
                            right - left,
                            b.w,
                            badge.text,
                            if g.direct() { "DirectWrite" } else { "GDI" },
                            b.x
                        );
                        assert_ne!(t.status(state), t.card);
                        assert_eq!((b.x + b.w, b.h), (right, height));
                        assert!(b.x >= left && l >= pad && r >= pad && (l - r).abs() <= 1);
                        let px = b.scaled(g.scale);
                        let label = badge.label.scaled(g.scale);
                        assert!(label.w as f32 >= measured as f32 * g.scale);
                        assert!(
                            label.x + label.w
                                <= px.x + px.w - ((pad - 1) as f32 * g.scale).floor() as i32
                        );
                        if main {
                            let dot = badge.dot.unwrap();
                            assert_eq!(dot.w, 8);
                            assert_eq!(badge.label.x + 1 - dot.x - dot.w, 8);
                            assert!(!dot.scaled(g.scale).overlaps(label));
                            assert!(!b.overlaps(start));
                            assert_eq!(b.y, card.y + 9);
                            if g.text_width(tray_status(state, en), 14, true) + 42 <= right - left {
                                assert!(!compact);
                            }
                        } else {
                            assert!(badge.dot.is_none());
                            assert_eq!(badge.text, compact_status(state, en));
                            assert!(right < MENU_WIDTH - 36);
                        }
                    }
                }
            }
            let w = g.text_width("Awaiting window", 14, true) + 42;
            let card = rect(
                0,
                0,
                42 + g.text_width("Controls", 17, true) + 10 + w + 18,
                100,
            );
            let short = paint::main_status(g, card, "Controls", 2, true).unwrap();
            assert_eq!(short.text, "Awaiting window");
            let long = "W".repeat(100);
            assert!(
                paint::StatusBadge::fit(
                    g,
                    rect(0, 0, 80, 24),
                    false,
                    "Extremely long deliberate overflow for the compact pill"
                )
                .is_none()
            );
            assert!(menu_status(g, 26, &long, 2, true).is_none());
        });
    }

    #[test]
    fn status_repaint_clears_old_pixels_after_resize_and_language_changes() {
        unsafe {
            let co = windows_sys::Win32::System::Com::CoInitializeEx(null_mut(), 2);
            let dc = GetDC(null_mut());
            assert!(!dc.is_null());
            {
                let mut g = Canvas::new(dc, 800, 128, 1.).unwrap();
                let main_card = rect(0, 0, 360, 64);
                for scale in [1., 1.25, 1.5, 1.75, 2., 1.] {
                    assert!(g.resize(dc, 800, 128, scale));
                    for main in [true, false] {
                        let damage = if main {
                            paint::status_band(main_card)
                        } else {
                            row(0)
                        };
                        let all = renderer::native(rect(0, 0, 800, 128));
                        let pixels = |canvas: &Canvas| {
                            let mut values = Vec::new();
                            for y in 12..42 {
                                for x in 140..350 {
                                    values.push(GetPixel(
                                        canvas.dc,
                                        (x as f32 * scale) as i32,
                                        (y as f32 * scale) as i32,
                                    ));
                                }
                            }
                            values
                        };
                        for dark in [true, false] {
                            let t = Theme::new(dark);
                            let draw = |canvas: &Canvas, en: bool, state: usize| {
                                canvas.fill(main_card, 0, t.card);
                                let badge = if main {
                                    paint::main_status(
                                        canvas,
                                        main_card,
                                        if en {
                                            "Controls"
                                        } else {
                                            "Управление"
                                        },
                                        state,
                                        en,
                                    )
                                } else {
                                    menu_status(
                                        canvas,
                                        26,
                                        if en {
                                            "Open HecLoop"
                                        } else {
                                            "Открыть HecLoop"
                                        },
                                        state,
                                        en,
                                    )
                                }
                                .unwrap();
                                badge.paint(canvas, t.card, t.status(state));
                            };
                            g.render_regions(&[all], |c| draw(c, true, 1));
                            let reference = pixels(&g);
                            assert!(reference.windows(2).any(|p| p[0] != p[1]));
                            for (en, state) in
                                [(false, 5), (true, 2), (false, 0), (true, 2), (true, 1)]
                            {
                                g.render_regions(&[renderer::native(damage.scaled(scale))], |c| {
                                    draw(c, en, state)
                                });
                            }
                            let changed = pixels(&g);
                            assert_eq!(
                                reference
                                    .iter()
                                    .zip(&changed)
                                    .filter(|(x, y)| x != y)
                                    .count(),
                                0,
                                "{scale} {main} {dark}"
                            );
                        }
                    }
                }
            }
            ReleaseDC(null_mut(), dc);
            if co >= 0 {
                windows_sys::Win32::System::Com::CoUninitialize();
            }
        }
    }
    #[test]
    fn statuses_fit_and_preserve_full_shell_messages() {
        with_fonts(|g, en| {
            for dark in [true, false] {
                let theme = Theme::new(dark);
                for state in 0..8 {
                    let full = tray_status(state, en);
                    let short = compact_status(state, en);
                    assert_ne!(theme.status(state), theme.card);
                    assert!(format!("{NAME} — {full}").encode_utf16().count() < 128);
                    fits(g, short, 12, true, 86);
                    paint::assert_main_status_fits(g, state, en);
                }
            }
            assert_ne!(compact_status(3, en), compact_status(5, en));
        });
        assert_eq!(tray_status(2, true), "Waiting for window");
        assert_eq!(compact_status(2, true), "Waiting");
        assert_eq!(compact_status(2, false), "Ожидание");
        assert_eq!(tray_status(4, false), "Ввод заблокирован");
        assert_eq!(tray_status(5, false), "Сбой отпускания");
    }

    #[test]
    fn detects_badge_overflow_and_elides_dynamic_utf8() {
        with_fonts(|g, en| {
            let old = tray_status(2, true);
            assert!(g.text_width(&old.repeat(4), 12, true) > 90);
            if g.text_width(old, 12, true) > 90 {
                assert_ne!(compact_status(2, true), old);
            }
            let long = if en {
                "WWWWWWWWWWWWWWWWWWWWWW"
            } else {
                "Широкое имя программы ЖЖЖЖЖЖЖЖЖЖ"
            };
            let shortened = paint::fit(g, long, 13, false, MENU_WIDTH - 205);
            let prefix = shortened.strip_suffix('…').unwrap();
            assert!(!prefix.is_empty() && long.starts_with(prefix));
            fits(g, &shortened, 13, false, MENU_WIDTH - 205);
            assert_eq!(paint::fit(g, "ABC", 13, false, 135), "ABC");
        });
    }

    #[test]
    fn headings_buttons_settings_and_help_fit() {
        with_fonts(|g, en| {
            let layout = Layout::for_rows(960, 800, 96, 15);
            for i in 0..SETTING_COUNT {
                let text = language::setting(i, en);
                fits(g, text, 14, false, MENU_WIDTH - 110);
                fits(g, text, 15, false, layout.at(Control::Setting(i)).w - 78);
            }
            for i in 0..2 {
                fits(g, language::category(i, en), 13, true, MENU_WIDTH - 40);
            }
            fits(
                g,
                if en {
                    "Open HecLoop"
                } else {
                    "Открыть HecLoop"
                },
                15,
                true,
                MENU_WIDTH - 190,
            );
            for label in if en {
                ["Start", "Stop"]
            } else {
                ["Старт", "Стоп"]
            } {
                fits(g, label, 16, true, row(1).w - 80);
            }
            for topic in help::topics(en) {
                fits(
                    g,
                    topic,
                    if g.text_width(topic, 14, true) > 166 {
                        13
                    } else {
                        14
                    },
                    true,
                    174,
                );
                fits(g, topic, 22, true, 598);
            }
            for poe in [false, true] {
                fits(g, waiting_label(poe, en, true), 13, false, MENU_WIDTH - 205);
            }
        });
    }

    #[test]
    fn interval_and_compact_hints_use_measured_lines() {
        with_fonts(|g, en| {
            let layout = Layout::for_rows(960, 800, 96, 15);
            for n in [1, 100, 399, 400, 401, 500, 1000, 600000] {
                fits(
                    g,
                    &n.to_string(),
                    15,
                    false,
                    layout.at(Control::Interval(0)).w - 44,
                );
                for forced in [true, false] {
                    fits(
                        g,
                        &language::interval(n, true, forced, en),
                        15,
                        false,
                        layout.footer().w - 55,
                    );
                }
            }
            for text in [
                language::tip(Control::Setting(LOW_LOAD_SETTING), en),
                language::simulation_enabled(en),
                language::forced_tray(en),
            ] {
                let (b, lines) =
                    simulation_tip(text, |s, w| paint::fitting_prefix(g, s, 14, false, w));
                assert_eq!(lines.join(" "), text);
                assert_eq!(b.h, 16 + 20 * lines.len() as i32);
                assert!(matches!(b.h, 36 | 56 | 76));
                let band = tip_damage(None, Some(true)).unwrap();
                assert!(band.y <= b.y && band.y + band.h >= b.y + b.h);
                for line in lines {
                    fits(g, line, 14, false, b.w - 2 * TIP_PADDING);
                }
            }
        });
    }
}

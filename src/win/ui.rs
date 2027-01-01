use super::*;
use Control::*;
use std::borrow::Cow;
use windows_sys::Win32::Graphics::Dwm::*;
#[derive(Clone, Copy, PartialEq)]
pub enum List {
    Actions(usize),
    Hotkeys,
    Processes,
    Profiles,
    Manage,
}
impl List {
    pub fn catalog(self) -> Option<Catalog> {
        match self {
            Self::Actions(_) => Some(Catalog::Action),
            Self::Hotkeys => Some(Catalog::Activation),
            _ => None,
        }
    }
}
pub struct ProfileDialog {
    pub badge: Badge,
    pub p: super::Profile,
    pub action: usize,
    pub focus: usize,
    pub cursor: usize,
    pub anchor: usize,
    pub hover: Option<usize>,
    pub edited: bool,
    pub overflow: bool,
    pub positions: std::cell::RefCell<Vec<(usize, i32)>>,
}
impl ProfileDialog {
    pub(super) fn new(p: super::Profile, action: usize) -> Self {
        let cursor = p.name.len();
        Self {
            badge: Badge::for_profile(&p.target, &p.name),
            p,
            action,
            focus: (action == 5) as usize,
            cursor,
            anchor: 0,
            hover: None,
            edited: false,
            overflow: false,
            positions: Default::default(),
        }
    }
    pub fn deleting(&self) -> bool {
        self.action == 5
    }
    pub fn select_all(&mut self) {
        if self.focus == 0 {
            self.anchor = 0;
            self.cursor = self.p.name.len();
        }
    }
    fn move_to(&mut self, end: usize, shift: bool) {
        self.cursor = end;
        if !shift {
            self.anchor = end
        }
    }
    fn previous(&self) -> usize {
        self.p.name[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.p.name[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }
    pub fn insert(&mut self, value: &str) {
        if self.focus != 0 {
            return;
        }
        self.edited = true;
        let a = self.anchor.min(self.cursor);
        let b = self.anchor.max(self.cursor);
        if self.p.name[..a].encode_utf16().count()
            + value.encode_utf16().count()
            + self.p.name[b..].encode_utf16().count()
            > 40
        {
            self.overflow = true;
            return;
        }
        self.overflow = false;
        self.p.name.replace_range(a..b, value);
        if matches!(self.action, 0 | 2) {
            self.p.infer_target()
        }
        self.badge = Badge::for_profile(&self.p.target, &self.p.name);
        self.move_to(a + value.len(), false);
        self.positions.borrow_mut().clear();
    }
    pub fn error(&self, cfg: &Config) -> Option<Issue> {
        if self.deleting() {
            return None;
        }
        if self.overflow || self.p.name.chars().any(char::is_control) {
            return Some(Issue::Invalid);
        }
        let mut p = self.p.clone();
        p.name = p.name.trim().to_string();
        cfg.validate(&p, self.action == 2).err()
    }
    pub fn parts(&self, d: Rect) -> [Rect; 4] {
        [
            if self.deleting() {
                Rect::default()
            } else {
                rect(d.x + 24, d.y + 68, d.w - 48, 44)
            },
            rect(d.x + d.w - 296, d.y + d.h - 64, 128, 40),
            rect(d.x + d.w - 158, d.y + d.h - 64, 134, 40),
            rect(d.x + d.w - 52, d.y + 12, 36, 36),
        ]
    }
    fn field_hit(&mut self, x: i32, shift: bool) {
        let pos = self
            .positions
            .borrow()
            .iter()
            .min_by_key(|(_, px)| (px - x).abs())
            .map(|(i, _)| *i);
        if let Some(i) = pos {
            self.move_to(i, shift)
        }
    }
}
pub(super) const MOTION: usize = 13;
fn available_while_running(c: Control) -> bool {
    matches!(
        c,
        Start
            | Setting(ALWAYS_ON_TOP_SETTING)
            | Info
            | Minimize
            | Maximize
            | Close
            | Theme(_)
            | Lang(_)
    )
}

#[test]
fn only_window_pin_is_available_among_running_settings() {
    assert_eq!(
        language::setting(ALWAYS_ON_TOP_SETTING, true),
        "Always on top"
    );
    assert_eq!(
        language::setting(ALWAYS_ON_TOP_SETTING, false),
        "Поверх всех окон"
    );
    for i in 0..SETTING_COUNT {
        assert_eq!(
            available_while_running(Setting(i)),
            i == ALWAYS_ON_TOP_SETTING
        );
    }
    for c in [
        Start,
        Info,
        Minimize,
        Maximize,
        Close,
        Theme(true),
        Lang(false),
    ] {
        assert!(available_while_running(c));
    }
    for c in [Profile, Process, Hot, Interval(0), Hold(0), Key(0)] {
        assert!(!available_while_running(c));
    }
}

pub struct App {
    pub motion: Motion,
    pub motion_timer: Option<u32>,
    pub h: HWND,
    pub cfg: Config,
    pub store: registry::Store,
    pub worker: worker::Worker,
    pub hot: input::Hotkey,
    pub(super) activation: Activation,
    pub tray: tray::Tray,
    pub layout: Layout,
    pub reflow: Option<Reflow>,
    pub canvas: Option<renderer::Canvas>,
    pub paint_retry: paint::PaintRetry,
    pub focus: Option<Control>,
    pub hover: Option<Control>,
    pub down: Option<Control>,
    pub keyboard: bool,
    pub running: bool,
    pub state: usize,
    pub startup: registry::Startup,
    pub startup_page: StartupPage,
    pub processes: Vec<processes::Process>,
    pub rescan: bool,
    pub scan: Option<files::Job<Option<Vec<processes::Process>>>>,
    pub file_job: Option<files::Job<files::Transfer>>,
    pub confirm_exit: bool,
    pub pins: [processes::Selection; SLOTS],
    pub popup: Option<Popup>,
    pub closing: Option<Popup>,
    pub badge: Badge,
    pub profile_dialog: Option<ProfileDialog>,
    pub interval: Option<(usize, Editor)>,
    pub interval_invalid: bool,
    pub row_drag: Option<i32>,
    pub notice: String,
    pub info: Option<help::Panel>,
    pub updates: updates::Updates,
    pub dirty: bool,
    pub save_attempt: usize,
    pub wheel: i32,
    pub track_leave: bool,
    pub hidden: bool,
    pub tracking: bool,
    pub display_recorded: bool,
    pub taskmsg: u32,
    pub restoremsg: u32,
    pub suspended: bool,
    pub stop_pending: bool,
    pub command_started: Option<std::time::Instant>,
    pub exiting: bool,
    pub ending_session: bool,
    pub unconfirmed: Option<std::time::Instant>,
    pub asleep: bool,
    pub locked_session: bool,
    pub disconnected: bool,
    pub high: u16,
    pub tip: hecloop::motion::HoverHint<(Rect, &'static str)>,
    pub slide: Option<(std::time::Instant, f32)>,
}
impl App {
    pub fn l<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.cfg.en { en } else { ru }
    }
    pub fn start_text(&self) -> &'static str {
        if self.running {
            self.l("Стоп", "Stop")
        } else {
            self.l("Старт", "Start")
        }
    }
    pub fn target_name(&self) -> &str {
        match &self.cfg.active().target {
            Binding::Everywhere => language::setting(0, self.cfg.en),
            Binding::Poe => self.l("Авто · Path of Exile", "Auto · Path of Exile"),
            Binding::Diablo => self.l("Авто · Diablo", "Auto · Diablo"),
            Binding::Manual(exe) => exe,
            Binding::Unselected => self.l("Выберите приложение", "Select an application"),
        }
    }
    pub fn option(&self, i: usize) -> bool {
        if let Some(mode) = Binding::SWITCHES.get(i) {
            return &self.cfg.active().target == mode;
        }
        [
            self.cfg.active().low_load(),
            self.cfg.top,
            self.cfg.tray,
            self.startup.enabled(),
            self.cfg.single,
        ][i - LOW_LOAD_SETTING]
    }
    pub fn available(&self, c: Control) -> bool {
        if matches!(c, Start) && (self.state == 3 || self.stop_pending) {
            return false;
        }
        if self.file_job.is_some() && !matches!(c, Minimize | Maximize | Close) {
            return false;
        }
        if self.running {
            return available_while_running(c);
        }
        match c {
            Setting(LOW_LOAD_SETTING) => !self.cfg.active().requires_low_load(),
            Add => self.cfg.active().rows.len() < MAX_ACTION_ROWS,
            Subtract | Remove(_) => self.cfg.active().rows.len() > MIN_ACTION_ROWS,
            On(i) | Interval(i) | Hold(i) => Self::row_available(c, self.cfg.active().rows[i]),
            _ => true,
        }
    }
    pub(super) fn row_available(control: Control, row: Row) -> bool {
        match control {
            On(_) => row.assigned(),
            Interval(_) => !row.hold,
            Hold(_) => row.assigned() && (row.hold || !is_wheel(row.key)),
            _ => true,
        }
    }
    pub fn redraw(&self) {
        if !self.hidden {
            unsafe {
                InvalidateRect(self.h, null(), 0);
            }
        }
    }
    pub fn damage(&self, r: Rect) {
        if !self.hidden {
            unsafe {
                InvalidateRect(
                    self.h,
                    &renderer::native(r.inset(-3).scaled(self.layout.scale)),
                    0,
                );
            }
        }
    }
    pub fn foot(&self) {
        self.damage(self.layout.footer())
    }
    // Priority messages and keyboard focus never wait behind mouse dwell.
    fn priority_hint(&self) -> Option<Cow<'_, str>> {
        if self.hidden
            || self.info.is_some()
            || self.popup.is_some()
            || self.profile_dialog.is_some() && self.notice.is_empty()
        {
            return Some(Cow::Borrowed(""));
        }
        if !self.notice.is_empty() {
            return Some(Cow::Borrowed(&self.notice));
        }
        if self.interval_invalid {
            return Some(Cow::Borrowed(if self.cfg.active().low_load() {
                self.l(
                    "Введите целое число от 400 до 600 000 мс. Esc отменяет ввод.",
                    "Enter a whole number from 400 to 600,000 ms. Esc cancels the edit.",
                )
            } else {
                self.l(
                    "Введите целое число от 1 до 600 000 мс. Esc отменяет ввод.",
                    "Enter a whole number from 1 to 600,000 ms. Esc cancels the edit.",
                )
            }));
        }
        self.keyboard.then(|| self.control_hint(self.focus))
    }
    pub(super) fn footer_text(&self) -> Cow<'_, str> {
        self.priority_hint()
            .unwrap_or_else(|| Cow::Borrowed(self.motion.hint.shown().map_or("", |s| s.as_ref())))
    }
    pub(super) fn sync_footer_hint(&mut self) -> bool {
        if self.keyboard || self.priority_hint().is_some() {
            let active = self.motion.hint.active();
            if self.motion.hint.shown().is_some() {
                self.foot();
            }
            self.motion.clear_hint();
            return active;
        }
        let text = self.control_hint(self.hover);
        let update = self.motion.hint.target(
            (!text.is_empty()).then_some(text),
            std::time::Instant::now(),
            self.motion.enabled,
        );
        if update.repaint {
            self.foot();
        }
        update.reschedule
    }
    fn control_hint(&self, hint: Option<Control>) -> Cow<'static, str> {
        let profile = self.cfg.active();
        if hint.and_then(row).is_some_and(|i| i >= profile.rows.len()) {
            return Cow::Borrowed("");
        }
        Cow::Borrowed(match hint {
            Some(Setting(6)) if self.startup.issue(self.cfg.en).is_some() => {
                self.startup.issue(self.cfg.en).unwrap()
            }
            Some(Interval(i)) if profile.rows.get(i).is_some_and(|r| r.hold) => self.l(
                "При удержании повторов нет. Интервал сохранён.",
                "A held key does not repeat. Your interval is saved.",
            ),
            Some(Interval(i)) => {
                return Cow::Owned(language::interval(
                    profile.rows[i].ms,
                    profile.low_load(),
                    profile.requires_low_load(),
                    self.cfg.en,
                ));
            }
            Some(Key(_)) if self.running => self.l(
                "Остановите автоматизацию для изменения действия.",
                "Stop automation to change this action.",
            ),
            Some(Setting(LOW_LOAD_SETTING)) if profile.requires_low_load() => {
                language::forced(self.cfg.en)
            }
            Some(Add) if profile.rows.len() == MAX_ACTION_ROWS => self.l(
                "Можно добавить не более 15 строк.",
                "You can add up to 15 rows.",
            ),
            Some(Subtract | Remove(_)) if profile.rows.len() == 1 => self.l(
                "Должна остаться хотя бы одна строка.",
                "At least one row is required.",
            ),
            Some(On(i) | Hold(i)) if !profile.rows[i].assigned() => {
                self.l("Сначала выберите клавишу.", "Select a key first.")
            }
            Some(Hold(i)) if !self.available(Hold(i)) && !self.running => self.l(
                "Прокрутку нельзя удерживать.",
                "Wheel actions cannot be held.",
            ),
            Some(c) if self.running && !self.available(c) => self.l(
                "Сначала остановите автоматизацию.",
                "Stop automation before changing this setting.",
            ),
            Some(Theme(_)) if !self.keyboard => "",
            Some(Setting(LOW_LOAD_SETTING)) if profile.low_load() => {
                language::simulation_enabled(self.cfg.en)
            }
            Some(c) => language::tip(c, self.cfg.en),
            None => "",
        })
    }
    fn settle_rows(&mut self) {
        if let Some(flow) = self.reflow.take() {
            let local = flow.from.left == flow.to.left && flow.from.settings == flow.to.settings;
            self.layout = flow.to;
            if local {
                self.damage(self.layout.left);
            } else {
                self.redraw();
            }
        }
    }
    pub fn reset_motion(&mut self) {
        self.settle_rows();
        self.cancel_tip();
        if self.info.as_ref().is_some_and(|p| p.closing) {
            self.end_help();
            self.redraw();
        }
        self.motion.reset();
        self.closing = None;
        self.hover = None;
        if self.motion_timer.take().is_some() {
            unsafe {
                KillTimer(self.h, MOTION);
            }
        }
    }
    pub(super) fn transition(&mut self, part: Part, on: bool, duration: u64) {
        if self.motion.enabled && !self.hidden {
            self.motion
                .animate(part, on, duration, std::time::Instant::now());
            self.schedule_motion();
        }
    }
    pub(super) fn schedule_motion(&mut self) {
        let next = if self.hidden {
            None
        } else if self.reflow.is_some()
            || self.popup.as_ref().is_some_and(|p| p.resize_from.is_some())
        {
            Some(15)
        } else {
            self.motion.delay(std::time::Instant::now())
        };
        // Re-arming a periodic timer for each mouse event can starve frames.
        if next == self.motion_timer && matches!(next, None | Some(15)) {
            return;
        }
        if let Some(ms) = next {
            if unsafe { SetTimer(self.h, MOTION, ms, None) } != 0 {
                self.motion_timer = next;
                return;
            }
            if self.info.as_ref().is_some_and(|p| p.closing) {
                self.end_help();
                self.redraw();
            }
            self.motion.reset();
            self.settle_rows();

            self.redraw();
        }
        if self.motion_timer.take().is_some() {
            unsafe {
                KillTimer(self.h, MOTION);
            }
        }
    }
    pub fn tick_motion(&mut self) {
        if self.motion.hint.delay(std::time::Instant::now()).is_some() {
            self.sync_footer_hint();
        }
        let now = std::time::Instant::now();
        if let Some(menu) = &mut self.popup
            && let Some((at, h)) = menu.resize_from
        {
            if at.elapsed().as_millis() >= 115 {
                menu.resize_from = None
            }
            let d = menu.box_;
            let damage = menu.bounds_at(d.h.max(h));
            self.damage(damage.inset(-21))
        }
        let mut rows = 0u16;
        let mut help = false;
        let mut full = false;
        if let Some(flow) = &self.reflow {
            // When the other cards don't move, only the action card needs repainting.
            let local = flow.from.left == flow.to.left && flow.from.settings == flow.to.settings;
            let elapsed = now
                .saturating_duration_since(flow.start)
                .as_millis()
                .min(u32::MAX as u128) as u32;
            if elapsed >= flow.duration_ms() || !self.motion.enabled {
                self.settle_rows()
            } else {
                flow.sample(&mut self.layout, elapsed);
                if local {
                    self.damage(self.layout.left)
                } else {
                    full = true;
                }
            }
        }

        // Sample the layout before borrowing the fade list. Taking Motion resets enabled.
        let mut motion = std::mem::take(&mut self.motion);
        motion.tick(now, |part| {
            if let Some(c) = part.control() {
                if let Some(i) = row(c) {
                    rows |= 1 << i;
                } else {
                    self.damage_control(c)
                }
            } else {
                match part {
                    Part::Footer => self.foot(),
                    Part::Erase => {
                        if let Some(menu) = &self.popup {
                            self.damage(menu.erase())
                        }
                    }

                    Part::Help => full = true,
                    Part::HelpPage(_) => help = true,
                    Part::HelpCard(_) if self.info.is_some() => {
                        self.damage(self.layout.help_update_card())
                    }
                    Part::Run => {
                        self.damage_control(Start);
                        let b = self.layout.right;
                        self.damage(paint::status_band(b));
                    }
                    Part::Palette | Part::Dialog => full = true,
                    Part::Menu => {
                        if let Some(menu) = self.popup.as_ref().or(self.closing.as_ref()) {
                            // A closing picker can still be taller than the
                            // latest filter target. Include its last painted extent.
                            self.damage(menu.resize_damage(menu.box_).inset(-21));
                            if let Some(c) = self.focus {
                                self.damage(self.layout.at(c));
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
        self.motion = motion;
        if self.info.as_ref().is_some_and(|p| p.closing)
            && self.motion.value(Part::Help, false, now) <= 0.
        {
            self.end_help();
            full = true;
        }
        if self.motion.value(Part::Menu, false, now) <= 0. {
            self.closing = None;
        }
        if full {
            self.redraw()
        } else {
            if help {
                self.help_damage()
            }
            while rows != 0 {
                self.damage_control(On(rows.trailing_zeros() as usize));
                rows &= rows - 1;
            }
        }
        self.schedule_motion();
    }
    fn hover_to(&mut self, next: Option<Control>) {
        let old = self.hover;
        self.motion.point(old, next, std::time::Instant::now());
        self.hover = next;
        self.sync_footer_hint();
        self.schedule_motion();
    }
    fn clear_notice(&mut self) {
        if !self.notice.is_empty() && !self.confirm_exit {
            self.notice.clear();
            unsafe {
                KillTimer(self.h, 3);
            }
        }
    }
    pub fn leave(&mut self) {
        self.schedule_tip(None);
        if let Some(p) = &mut self.popup
            && p.hover.take().is_some()
        {
            let r = p.box_;
            self.repaint_menu(r)
        }
        self.track_leave = false;
        if let Some(dialog) = &mut self.profile_dialog
            && dialog.hover.take().is_some()
        {
            self.damage(self.modal())
        }
        if let Some(c) = self.hover {
            self.hover_to(None);
            if !self.motion.enabled {
                self.damage_control(c);
            }
        }
        if let Some(panel) = &mut self.info {
            panel.hover = None;
            self.sync_card_motion();
            self.help_damage();
        }
    }
    pub fn damage_control(&self, c: Control) {
        let r = self.layout.at(c);
        if row(c).is_some() {
            let left = self.layout.left;
            self.damage(rect(left.x + 8, r.y - 3, left.w - 16, r.h + 6))
        } else {
            self.damage(r)
        }
    }
    pub fn refresh_startup(&mut self) {
        let (status, failed) = self.store.refresh_registration(&self.startup, self.h);
        if status != self.startup {
            if self.startup.disabled_by_windows()
                && [true, false]
                    .into_iter()
                    .any(|en| self.notice == self.startup.error(en))
            {
                self.notice.clear();
            }
            self.startup = status;
            self.damage_control(Setting(6));
            self.tray.repaint();
            self.foot();
        }
        if failed {
            self.notify(self.startup.error(self.cfg.en));
        }
    }
    pub fn flush(&mut self) -> bool {
        unsafe {
            KillTimer(self.h, 2);
        }
        if self.dirty
            && let Err(error) = self.store.save(&self.cfg)
        {
            if let Some(delay) = error.retry(self.save_attempt)
                && unsafe { SetTimer(self.h, 2, delay, None) } != 0
            {
                self.save_attempt += 1;
            } else {
                self.notify(error.message(self.cfg.en));
            }
            return false;
        }
        self.save_attempt = 0;
        self.dirty = false;
        true
    }
    fn refresh_badge(&mut self) {
        let p = self.cfg.active();
        self.badge = Badge::for_profile(&p.target, &p.name);
    }
    pub fn changed(&mut self) {
        self.confirm_exit = false;
        self.dirty = true;
        self.save_attempt = 0;
        unsafe {
            if SetTimer(self.h, 2, 350, None) == 0 {
                self.flush();
            }
        }
    }
    pub fn notify(&mut self, msg: &str) {
        self.confirm_exit = false;
        self.notice = msg.into();
        self.foot();
        unsafe {
            SetTimer(self.h, 3, 4500, None);
        }
    }
    pub fn warning(&mut self, ru: &str, en: &str) {
        self.notify(if self.cfg.en { en } else { ru });
    }
    pub fn apply_theme(&self) {
        unsafe {
            let margins = windows_sys::Win32::UI::Controls::MARGINS {
                cxLeftWidth: 1,
                cxRightWidth: 1,
                cyTopHeight: 1,
                cyBottomHeight: 1,
            };
            DwmExtendFrameIntoClientArea(self.h, &margins);
            SetWindowPos(
                self.h,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let flag = self.cfg.dark as i32;
            if DwmSetWindowAttribute(self.h, 20, (&flag as *const i32).cast(), 4) < 0 {
                DwmSetWindowAttribute(self.h, 19, (&flag as *const i32).cast(), 4);
            }
            let round = 2i32;
            DwmSetWindowAttribute(self.h, 33, (&round as *const i32).cast(), 4);
        }
    }
    pub fn set_top(&self, on: bool) -> bool {
        unsafe {
            SetWindowPos(
                self.h,
                if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ) != 0
        }
    }
    pub fn hide(&mut self) {
        self.reset_motion();
        if self.tray.update(self.h, self.state, self.cfg.en) {
            self.close_popup();
            self.commit_interval();
            self.remember();
            self.flush();
            self.hidden = true;
            self.reset_motion();
            self.slide = None;
            unsafe {
                KillTimer(self.h, 11);
            }
            self.end_help();
            if let Some(dialog) = &mut self.profile_dialog {
                dialog.hover = None;
            }
            self.canvas = None;
            self.hover = None;
            self.down = None;
            self.track_leave = false;
            unsafe {
                ShowWindow(self.h, SW_HIDE);
            }
        }
    }
    pub fn restore(&mut self) {
        self.refresh_startup();
        self.hidden = false;
        self.tray.dismiss();
        self.fit_work_area();
        self.apply_theme();
        self.resize();
        self.prime();
        unsafe {
            ShowWindow(
                self.h,
                if self.cfg.maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_RESTORE
                },
            );
            // ShowWindow can change the client while the App borrow
            // prevents nested WM_SIZE and WM_PAINT from handling it.
            self.resize();
            if !self
                .canvas
                .as_ref()
                .is_some_and(|c| c.present_main(self.h, self.layout.scale))
            {
                self.prime();
            }
            SetForegroundWindow(self.h);
        }
        self.redraw();
    }
    // A monitor may disappear while the app is hidden. Keep the caption
    // reachable without recentering a normally positioned window.
    pub fn fit_work_area(&self) {
        unsafe {
            if IsZoomed(self.h) != 0 || IsIconic(self.h) != 0 {
                return;
            }
            let mut r = zeroed();
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetWindowRect(self.h, &mut r) == 0
                || GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
            {
                return;
            }
            let area = mi.rcWork;
            let w = (r.right - r.left).min(area.right - area.left);
            let h = (r.bottom - r.top).min(area.bottom - area.top);
            let x = r.left.clamp(area.left, area.right - w);
            let y = r.top.clamp(area.top, area.bottom - h);
            if (x, y, w, h) != (r.left, r.top, r.right - r.left, r.bottom - r.top) {
                SetWindowPos(
                    self.h,
                    null_mut(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }
    pub fn resize(&mut self) {
        self.reset_motion();
        unsafe {
            let mut r = zeroed();
            if GetClientRect(self.h, &mut r) == 0 || r.right < 1 || r.bottom < 1 {
                return;
            }
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.h).max(96);
            let first = self.layout.first;
            self.layout = Layout::for_rows(r.right, r.bottom, dpi, self.cfg.active().rows.len());
            self.layout.scroll_to(first);
            if let Some((i, _)) = &self.interval {
                self.layout.reveal(*i)
            }
            if let Some(p) = &mut self.popup {
                if let List::Actions(i) = p.list
                    && i < self.layout.count
                {
                    self.layout.reveal(i);
                }
                if !p.reanchor(&self.layout) {
                    self.close_popup()
                }
            }
            if let Some(dialog) = &mut self.profile_dialog {
                dialog.positions.get_mut().clear()
            }
            self.hover = None;
            self.refresh_help();
        }
    }
    pub fn remember(&mut self) {
        unsafe {
            if !self.tracking
                || self.hidden
                || IsIconic(self.h) != 0
                || IsWindowVisible(self.h) == 0
            {
                return;
            }
            let previous = (self.cfg.maximized, self.cfg.rect);
            self.cfg.maximized = IsZoomed(self.h) != 0;
            if !self.cfg.maximized {
                let mut r = zeroed();
                let mut client = zeroed();
                if GetWindowRect(self.h, &mut r) != 0
                    && GetClientRect(self.h, &mut client) != 0
                    && client.right > 0
                {
                    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.h).max(96) as i32;
                    self.cfg.rect = [
                        r.left,
                        r.top,
                        (client.right * 96 + dpi / 2) / dpi,
                        (client.bottom * 96 + dpi / 2) / dpi,
                    ];
                }
            }
            if let Some(screen) =
                placement::Screen::query(MonitorFromWindow(self.h, MONITOR_DEFAULTTONEAREST))
            {
                if self.cfg.maximized
                    && let Some(from) = &self.store.screen
                    && from != &screen
                {
                    self.cfg.rect = from.relocate(self.cfg.rect, &screen);
                }
                // Persist the first visible placement even if it didn't move.
                if self.store.screen.as_ref() != Some(&screen)
                    || previous.1 != self.cfg.rect
                    || !self.display_recorded
                {
                    self.store.note_display(screen, self.cfg.rect);
                    self.display_recorded = true;
                    self.changed();
                    return;
                }
            }
            if (self.cfg.maximized, self.cfg.rect) != previous {
                self.changed()
            }
        }
    }
    fn discard_interval(&mut self) {
        self.interval_invalid = false;
        if let Some((i, _)) = self.interval.take() {
            self.damage_control(Interval(i));
            self.foot();
        }
    }
    pub fn commit_interval(&mut self) -> bool {
        let Some((i, text)) = &self.interval else {
            return true;
        };
        let i = *i;
        let Some(ms) = text.interval_value(self.cfg.active().low_load()) else {
            self.interval_invalid = true;
            self.focus = Some(Interval(i));
            self.damage_control(Interval(i));
            self.foot();
            return false;
        };
        if self.cfg.active().rows[i].ms != ms {
            self.cfg.edit().rows[i].ms = ms;
            self.changed();
        }
        self.discard_interval();
        true
    }
    pub(super) fn interval_editor(&mut self, i: usize) -> &mut Editor {
        let p = self.cfg.active();
        &mut self
            .interval
            .get_or_insert_with(|| (i, Editor::interval(p.rows[i], p.low_load())))
            .1
    }
    fn draft_changed(&mut self, i: usize) {
        self.interval_invalid = self.interval.as_ref().is_some_and(|(_, e)| {
            !e.text.is_empty() && e.interval_value(self.cfg.active().low_load()).is_none()
        });
        self.clear_notice();
        self.damage_control(Interval(i));
        self.foot()
    }
    pub(super) fn paste_interval(&mut self, i: usize, text: &str) {
        if self.available(Interval(i)) {
            self.interval_editor(i).number(text);
            self.draft_changed(i)
        }
    }
    pub fn stop_watch(&mut self) {
        self.command_started = None;
        unsafe {
            KillTimer(self.h, 30);
        }
    }
    fn engine_failure(&mut self) {
        self.stop_watch();
        if self.state == 3 {
            return;
        }
        self.running = false;
        self.stop_pending = false;
        self.state = 3;
        self.cancel_preparation();
        self.reset_install();
        self.transition(Part::Run, false, 120);
        self.sync_tray();
        self.refresh_help();
        self.warning(
            "Ошибка автоматизации. Перезапустите HecLoop.",
            "Input engine failed. Restart HecLoop.",
        );
        self.redraw();
    }
    pub fn request_engine(&mut self, cmd: worker::Command, stop: bool) -> bool {
        let start = matches!(cmd, worker::Command::Start(..));
        if self.state == 3
            || self.stop_pending
            || start
                && (self.updates.locked() || self.exiting || self.ending_session || self.state == 5)
        {
            return false;
        }
        // A lost PostMessage cannot strand a transition. This timer is
        // disarmed on acknowledgment and never runs in steady state.
        self.activation.cancel();
        self.command_started = Some(std::time::Instant::now());
        if unsafe { SetTimer(self.h, 30, 50, None) } == 0 || !self.worker.try_send(cmd) {
            self.worker.try_send(worker::Command::Stop);
            self.engine_failure();
            return false;
        }
        self.running = true;
        self.stop_pending = stop;
        self.state = if start { 6 } else { 7 };
        self.sync_tray();
        self.redraw();
        true
    }
    pub fn engine_event(&mut self) {
        if self.state == 3 {
            return;
        }
        let code = match self.worker.status() {
            Some(code) => code,
            None if self
                .command_started
                .is_some_and(|at| at.elapsed().as_secs() >= 2) =>
            {
                self.worker.try_send(worker::Command::Stop);
                3
            }
            None => return,
        };
        self.stop_watch();
        if code == 3 {
            self.engine_failure();
            if self.exiting {
                self.close_failed();
            }
            return;
        }
        if code == 5 {
            self.stop_pending = false;
            self.running = true;
            self.reset_install();
        }
        let stopped = code == 0 && self.stop_pending;
        if stopped {
            self.running = false;
            self.stop_pending = false;
            self.transition(Part::Run, false, 120);
        }
        self.state = if code == 0 && self.running && self.suspended {
            2
        } else {
            code
        };
        self.refresh_help();
        self.sync_tray();
        self.redraw();
        if self.exiting {
            if stopped {
                self.finish_close(false);
            } else if code == 5 {
                self.close_failed();
            }
        } else if stopped {
            self.unconfirmed = None;
            self.consider_install();
        }
    }
    pub fn toggle(&mut self) {
        if self.exiting || self.ending_session || self.state == 3 || self.stop_pending {
            return;
        }
        if self.updates.locked() {
            return;
        }
        if self.suspended
            || self.file_job.is_some()
            || self.profile_dialog.is_some()
            || self.popup.is_some()
            || self.info.is_some() && !self.running
        {
            return;
        }
        self.end_help();
        if !self.running && !self.commit_interval() {
            return;
        }
        if self.running {
            if !self.request_engine(worker::Command::Stop, true) {
                return;
            }
        } else {
            if let Err(e) = self.cfg.active().check() {
                self.assignment_warning(e);
                return;
            }
            if !self.hot.available() {
                self.assignment_warning(Issue::Unavailable);
                return;
            }
            if !self.flush() {
                return;
            }
            if !self.request_engine(
                worker::Command::Start(
                    self.cfg.active().clone(),
                    self.pins[self.cfg.current].clone(),
                ),
                false,
            ) {
                return;
            }
        }
        self.after_toggle();
    }
    pub(super) fn after_toggle(&mut self) {
        self.reset_install();
        self.transition(Part::Run, self.running, 120);
        self.focus = Some(Start);
        self.notice.clear();
        self.redraw();
        self.sync_tray();
    }
    pub fn sync_tray(&mut self) {
        if self.running {
            self.tray.drop_side();
        }
        self.tray.update(self.h, self.state, self.cfg.en);
    }
    fn assignment_warning(&mut self, issue: Issue) {
        if let Issue::UnsupportedAction(i) = issue {
            self.notify(&format!(
                "{} {}. {}",
                self.l("Строка", "Row"),
                i + 1,
                language::issue(issue, self.cfg.en)
            ));
        } else {
            self.notify(language::issue(issue, self.cfg.en));
        }
    }
    pub fn rebind(&mut self) {
        self.activation.cancel_start();
        self.refresh_badge();
        if self.suspended {
            return;
        }
        self.hot.set(self.h, self.cfg.active().hot);
        if let Err(issue) = self.cfg.active().assignments() {
            self.assignment_warning(issue);
        } else if !self.hot.available() {
            self.assignment_warning(Issue::Unavailable);
        }
        self.tray.repaint();
    }
    fn commit_row(&mut self, i: usize, r: Row) -> bool {
        if let Err(issue) = self.cfg.active().check_row(i, r) {
            self.assignment_warning(issue);
            return false;
        }
        self.cfg.edit().rows[i] = r;
        self.changed();
        true
    }
    pub fn option_click(&mut self, i: usize) {
        if !self.available(Setting(i)) {
            return;
        }
        let before: [bool; SETTING_COUNT] = std::array::from_fn(|k| self.option(k));
        let v = !self.option(i);
        match i {
            0..=2 => {
                let mut target = self.cfg.active().target.clone();
                target.toggle(i);
                self.cfg.edit().choose_target(target, false)
            }
            LOW_LOAD_SETTING => self.cfg.edit().low_load_mode_enabled = v,
            ALWAYS_ON_TOP_SETTING => {
                if !self.set_top(v) {
                    return;
                }
                self.cfg.top = v
            }
            5 => self.cfg.tray = v,
            6 => {
                if self.startup.disabled_by_windows() {
                    // A stale OFF click must never turn an externally enabled
                    // registration back off. Shell dispatch is outside the UI borrow.
                    self.refresh_startup();
                    if self.startup.disabled_by_windows() {
                        self.tray.dismiss();
                        if self.startup_page.request(std::time::Instant::now())
                            && unsafe { PostMessageW(self.h, OPEN_STARTUP_PAGE, 0, 0) } == 0
                        {
                            self.startup_page.take();
                            self.notify(self.startup.error(self.cfg.en));
                        }
                    }
                    return;
                }
                let changed = self.store.set_startup(&self.startup, self.h);
                self.refresh_startup();
                if changed.is_err() {
                    self.notify(self.startup.error(self.cfg.en));
                    return;
                }
            }
            7 => self.cfg.single = v,
            _ => return,
        }
        if i < 3 {
            self.activation.cancel_start();
            self.refresh_badge();
            self.pins[self.cfg.current] = Default::default();
            self.reset_install();
        }
        for (k, was) in before.into_iter().enumerate() {
            let on = self.option(k);
            if was != on && !self.hidden {
                self.motion
                    .animate(Part::Toggle(Setting(k)), on, 145, std::time::Instant::now());
            }
        }
        self.schedule_motion();
        if i != 6 {
            self.changed();
            if i >= ALWAYS_ON_TOP_SETTING {
                self.flush();
            }
        }
        self.tray.repaint();
        self.redraw()
    }
    pub fn click(&mut self, c: Control) {
        self.cancel_tip();
        if !self.available(c) {
            return;
        }
        if !self.commit_interval() && !matches!(c, Close | Minimize) {
            return;
        }
        self.focus = Some(c);
        match c {
            Add => {
                self.transaction(|cfg| {
                    if cfg.edit().append() {
                        Ok(())
                    } else {
                        Err(Issue::Invalid)
                    }
                });
            }
            Subtract | Remove(_) => {
                // A moving trash button must still belong to the pressed row.
                // The stationary minus button always means the current last row.
                if let Remove(i) = c
                    && self
                        .reflow
                        .as_ref()
                        .is_some_and(|f| f.removed.is_some_and(|(removed, _)| i >= removed))
                {
                    return;
                }
                let i = match c {
                    Remove(i) => i,
                    _ => self.cfg.active().rows.len() - 1,
                };
                self.apply(Some(i), |cfg| {
                    cfg.edit().remove(i).then_some(()).ok_or(Issue::Invalid)
                });
            }
            On(i) => {
                let mut r = self.cfg.active().rows[i];
                r.on = !r.on;
                if !self.commit_row(i, r) {
                    return;
                }
                self.motion
                    .animate(Part::Toggle(c), r.on, 120, std::time::Instant::now());
                self.schedule_motion();
                self.damage_control(c);
                self.damage(self.layout.counter())
            }
            Hold(i) => {
                let mut r = self.cfg.active().rows[i];
                r.hold = !r.hold;
                if !self.commit_row(i, r) {
                    return;
                }
                self.motion
                    .animate(Part::Toggle(c), r.hold, 120, std::time::Instant::now());
                self.schedule_motion();
                self.damage_control(c)
            }
            Interval(i) => {
                self.interval_editor(i);
                self.damage_control(c)
            }
            Start => self.toggle(),
            Setting(i) => self.option_click(i),
            Minimize | Maximize | Close => unsafe {
                let cmd = match c {
                    Minimize => SC_MINIMIZE,
                    Close => SC_CLOSE,
                    _ if IsZoomed(self.h) != 0 => SC_RESTORE,
                    _ => SC_MAXIMIZE,
                };
                PostMessageW(self.h, WM_SYSCOMMAND, cmd as usize, 0);
            },
            Theme(_) | Lang(_) => {
                if let Theme(dark) = c {
                    if dark == self.cfg.dark {
                        return;
                    }
                    self.cfg.dark = dark;
                    self.transition(Part::Palette, dark, 150);
                    self.apply_theme();
                } else if let Lang(en) = c {
                    if self.cfg.en == en {
                        return;
                    }
                    let from = self.lang_position();
                    self.cfg.en = en;
                    self.slide = (animations() && unsafe { SetTimer(self.h, 11, 15, None) != 0 })
                        .then(|| (std::time::Instant::now(), from));
                    self.notice.clear();
                }
                if let Some(canvas) = self.canvas.as_mut() {
                    canvas.reset_metrics()
                }
                self.changed();
                self.sync_tray();
                self.redraw()
            }
            Info => {
                self.show_help();
                self.redraw()
            }
            _ => self.open(c),
        }
    }
    pub fn close_popup(&mut self) {
        if self.popup.is_some() && unsafe { GetCapture() == self.h } {
            unsafe {
                ReleaseCapture();
            }
        }
        self.high = 0;
        if self.popup.is_some() && self.motion.enabled && !self.hidden {
            self.closing = self.popup.take();
            self.transition(Part::Menu, false, 100);
        } else {
            self.popup = None;
        }
        self.redraw()
    }
    pub fn complete_io(&mut self) {
        use files::Transfer;
        use std::sync::mpsc::TryRecvError;
        if let Some(rx) = &self.scan {
            let result = rx.try_recv();
            if !matches!(result, Err(TryRecvError::Empty)) {
                self.scan = None;
                let stale = std::mem::take(&mut self.rescan);
                if self
                    .popup
                    .as_ref()
                    .is_some_and(|m| m.list == List::Processes)
                    || self.tray.scanning()
                {
                    if stale {
                        self.start_scan()
                    } else {
                        self.finish_scan(result.ok().flatten())
                    }
                }
            }
        }
        if let Some(rx) = &self.file_job {
            let result = rx.try_recv();
            if matches!(result, Err(TryRecvError::Empty)) {
                return;
            }
            self.file_job = None;
            let Ok(result) = result else {
                self.warning(
                    "Нет ответа от файловой операции. Проверьте файл.",
                    "File operation did not respond. Check the file.",
                );
                self.redraw();
                return;
            };
            match result {
                Transfer::Import(Ok(p)) => self.show_dialog(*p, 3),
                Transfer::Import(Err(e)) => self.notify(e.message(self.cfg.en)),
                Transfer::Export(false) => self.warning("Ошибка экспорта", "Export failed"),
                Transfer::Export(true) => {}
            }
            self.redraw()
        }
    }
    pub(super) fn start_scan(&mut self) {
        if let Some(p) = &mut self.popup {
            p.loading = true;
        }
        if self.scan.is_some() {
            self.rescan = true;
            return;
        }
        self.scan = files::background(self.h, files::SCAN, processes::list);
        if self.scan.is_none() {
            self.finish_scan(None)
        }
    }
    fn finish_scan(&mut self, items: Option<Vec<processes::Process>>) {
        if self.tray.scanning() {
            self.finish_tray_scan(items);
            return;
        }
        let Some(menu) = &mut self.popup else { return };
        let old = menu.box_;
        menu.loading = false;
        menu.error = items.is_none();
        let old_top = menu.top;
        let cursor = menu
            .filtered
            .get(menu.cursor)
            .and_then(|&i| self.processes.get(i))
            .map(processes::Process::identity);
        self.processes = items.unwrap_or_default();
        let entry = cursor
            .and_then(|id| self.processes.iter().position(|p| p.identity() == id))
            .map(|i| i + 1);
        let target = &self.cfg.active().target;
        menu.selected = if matches!(target, Binding::Manual(_)) {
            self.pins[self.cfg.current].selected(target.manual(), &self.processes)
        } else {
            usize::MAX
        };
        menu.all = self
            .processes
            .iter()
            .enumerate()
            .map(|(i, p)| Choice::process(i, p))
            .collect();
        menu.rebuild();
        if old_top != 0 || entry.is_some() {
            menu.restore_view(old_top, entry);
        }
        self.repaint_menu(old);
    }
    pub fn repaint_menu(&mut self, old: Rect) {
        let area = self
            .popup
            .as_ref()
            .map_or(old, |menu| menu.resize_damage(old));
        if let Some(menu) = &mut self.popup
            && menu.has_clear == menu.editor.text.is_empty()
        {
            menu.has_clear = !menu.has_clear;
            self.motion
                .animate(Part::Erase, menu.has_clear, 90, std::time::Instant::now());
            self.schedule_motion();
        }
        if let Some(menu) = self.popup.as_mut()
            && menu.box_.h != old.h
            && self.motion.enabled
        {
            let now = std::time::Instant::now();
            let target = menu.box_.h;
            menu.box_.h = old.h;
            let current = menu.visible_height(now);
            menu.box_.h = target;
            menu.resize_from = Some((now, current));
            self.schedule_motion()
        }
        if let Some(menu) = &self.popup
            && let Some(tip) = menu.last_tip.take()
        {
            self.damage(tip)
        }
        self.damage(area.inset(-21));
    }
    pub(super) fn picker(&self, c: Control) -> Option<Popup> {
        let a = self.layout.at(c);
        let p = self.cfg.active();
        let mut all = Vec::new();
        let (list, selected) = match c {
            Key(i) => {
                all = Choice::keys(Catalog::Action, self.cfg.en);
                (List::Actions(i), p.rows[i].key)
            }
            Hot => {
                all = Choice::keys(Catalog::Activation, self.cfg.en);
                (List::Hotkeys, p.hot)
            }
            Profile => {
                for (i, p) in self.cfg.profiles.iter().enumerate() {
                    if let Some(p) = p {
                        all.push(Choice::profile(i, p, self.cfg.en))
                    }
                }
                (List::Profiles, self.cfg.current)
            }
            Manage => {
                for (i, n) in [
                    self.l("Создать профиль", "New profile"),
                    self.l("Дублировать профиль", "Duplicate profile"),
                    self.l("Переименовать", "Rename"),
                    self.l("Импортировать из файла…", "Import from file…"),
                    self.l("Экспортировать в файл…", "Export to file…"),
                    self.l("Удалить профиль", "Delete profile"),
                ]
                .iter()
                .enumerate()
                {
                    all.push(Choice {
                        id: i,
                        name: (*n).into(),
                        ..Default::default()
                    })
                }
                (List::Manage, usize::MAX)
            }
            Process => {
                all = self
                    .processes
                    .iter()
                    .enumerate()
                    .map(|(i, p)| Choice::process(i, p))
                    .collect();
                (
                    List::Processes,
                    if matches!(p.target, Binding::Manual(_)) {
                        self.pins[self.cfg.current].selected(p.target.manual(), &self.processes)
                    } else {
                        usize::MAX
                    },
                )
            }
            _ => return None,
        };
        let mut popup = Popup::new(list, a, &self.layout, all, selected, !self.cfg.can_delete());
        popup.protect = p.name.eq_ignore_ascii_case("General");
        if list == List::Processes {
            popup.bound = matches!(p.target, Binding::Manual(_));
            popup.place(&self.layout);
        }
        Some(popup)
    }
    fn open(&mut self, c: Control) {
        self.settle_rows();
        let Some(popup) = self.picker(c) else { return };
        let list = popup.list;
        self.high = 0;
        self.reset_motion();
        self.motion
            .animate(Part::Menu, true, 140, std::time::Instant::now());
        self.schedule_motion();
        self.popup = Some(popup);
        if list == List::Processes {
            self.start_scan()
        }
        self.wheel = 0;
        self.redraw()
    }
    fn transaction(&mut self, f: impl FnOnce(&mut Config) -> Result<(), Issue>) -> bool {
        self.apply(None, f)
    }
    fn apply(
        &mut self,
        removed: Option<usize>,
        f: impl FnOnce(&mut Config) -> Result<(), Issue>,
    ) -> bool {
        let mut next = self.cfg.clone();
        if let Err(i) = f(&mut next) {
            self.notify(language::issue(i, self.cfg.en));
            return false;
        }
        if let Err(error) = self.store.save(&next) {
            self.notify(error.message(self.cfg.en));
            return false;
        }
        self.cfg.transfer_selections(&next, &mut self.pins);
        let prev = self.cfg.active();
        let ghost = removed.map(|i| (i, prev.rows[i]));
        let reflow = prev.rows.len() != next.active().rows.len();
        let switch = self.cfg.current != next.current || prev.name != next.active().name;
        self.activation.cancel_start();
        self.cfg = next;
        if reflow || switch {
            // Keep a full repaint for interrupted theme, header or menu
            // transitions. A plain row click only changes the action card.
            let local = !switch
                && !self.keyboard
                && self.motion.rows_only()
                && self.motion.hint.shown().is_none()
                && self.notice.is_empty()
                && self.closing.is_none()
                && self.popup.is_none()
                && self.profile_dialog.is_none()
                && self.info.is_none()
                && self.interval.is_none()
                && self.slide.is_none()
                && matches!(self.focus, Some(Add | Subtract | Remove(_)));
            let old = (
                self.layout.left,
                self.layout.right,
                self.layout.settings,
                self.layout.scale,
            );
            self.down = None;
            self.interval = None;
            self.interval_invalid = false;
            self.cancel_tip();
            if self.info.as_ref().is_some_and(|p| p.closing) {
                self.end_help();
                self.redraw();
            }
            self.motion.reset();
            self.hover = None;
            self.focus = if let Some(index) = removed {
                Some(Key(index.min(self.cfg.active().rows.len() - 1)))
            } else if switch {
                Some(Profile)
            } else {
                Some(Add)
            };
            self.notice.clear();
            if reflow {
                let before = std::mem::take(&mut self.layout);
                self.reflow = None;
                self.resize();
                if !switch {
                    self.layout.scroll_to(before.first);
                    self.layout.reveal(
                        removed
                            .unwrap_or(self.layout.count - 1)
                            .min(self.layout.count - 1),
                    );
                }
                if !self.hidden
                    && self.motion.enabled
                    && before.w == self.layout.w
                    && before.h == self.layout.h
                {
                    self.layout
                        .align_profile((before.at(Profile).x - 106).max(0));
                    let flow = Reflow {
                        from: before,
                        to: self.layout.clone(),
                        removed: ghost,
                        start: std::time::Instant::now(),
                    };
                    flow.sample(&mut self.layout, 0);
                    self.reflow = Some(flow);
                    if removed.is_none() && !switch {
                        self.motion.animate(
                            Part::Row(self.layout.count - 1),
                            false,
                            350,
                            std::time::Instant::now(),
                        );
                    }
                    self.schedule_motion();
                }
            }
            if local
                && old
                    == (
                        self.layout.left,
                        self.layout.right,
                        self.layout.settings,
                        self.layout.scale,
                    )
            {
                self.damage(self.layout.left);
            } else {
                self.redraw();
            }
        }
        self.reset_install();
        self.dirty = false;
        self.rebind();
        true
    }
    fn show_dialog(&mut self, p: super::Profile, n: usize) {
        self.reset_motion();
        self.profile_dialog = Some(ProfileDialog::new(p, n));
        self.transition(Part::Dialog, true, 160)
    }
    pub fn row_menu(&mut self, x: i32, y: i32) {
        if self.running
            || self.info.is_some()
            || self.file_job.is_some()
            || self.reflow.is_some()
            || self.profile_dialog.is_some()
            || self.popup.is_some()
            || !self.commit_interval()
        {
            return;
        }
        let Some(k) = self.layout.hit(x, y).and_then(hecloop::motion::row) else {
            return;
        };
        let all = [
            self.l("Дублировать", "Duplicate"),
            self.l("Переместить вверх", "Move up"),
            self.l("Переместить вниз", "Move down"),
            self.l("Удалить строку", "Delete row"),
        ]
        .into_iter()
        .enumerate()
        .map(|(id, name)| Choice {
            id,
            name: name.into(),
            ..Default::default()
        })
        .collect();
        let mut menu = Popup::new(
            List::Manage,
            rect(x, y, 1, 1),
            &self.layout,
            all,
            usize::MAX,
            false,
        );
        menu.row = Some((k, self.layout.count));
        menu.step(0);
        self.reset_motion();
        self.focus = Some(Key(k));
        self.popup = Some(menu);
        self.transition(Part::Menu, true, 130);
        self.redraw()
    }
    fn row_command(&mut self, k: usize, id: usize) {
        let dest = match id {
            0 | 2 => k + 1,
            1 => k.saturating_sub(1),
            _ => k,
        };
        if self.apply((id == 3).then_some(k), |cfg| {
            let p = cfg.edit();
            match id {
                0 if p.rows.len() < MAX_ACTION_ROWS => {
                    let mut copy = p.rows[k];
                    copy.on = false;
                    p.rows.insert(dest, copy);
                }
                1 | 2 if dest < p.rows.len() => p.rows.swap(k, dest),
                3 if p.remove(k) => (),
                _ => return Err(Issue::Unavailable),
            }
            Ok(())
        }) {
            if id != 3 {
                self.settle_rows();
                self.layout.reveal(dest);
                self.focus = Some(Key(dest));
                self.transition(Part::Row(dest), false, 160)
            }
            self.redraw()
        }
    }
    pub fn drop_profile(&mut self, handle: WPARAM) {
        let file = files::dropped(handle);
        if self.updates.locked()
            || self.running
            || self.suspended
            || self.tray.open()
            || self.info.is_some()
            || self.popup.is_some()
            || self.profile_dialog.is_some()
            || self.file_job.is_some()
            || !self.commit_interval()
        {
            return;
        }
        if let Some(file) = file {
            self.begin_import(file)
        } else {
            self.warning("Перетащите один файл .tkc", "Drop one .tkc file")
        }
    }
    fn begin_import(&mut self, path: std::path::PathBuf) {
        self.reset_install();
        self.file_job = files::background(self.h, files::TRANSFER, move || {
            files::Transfer::Import(files::import(path).map(Box::new))
        });
        if self.file_job.is_none() {
            self.warning("Не удалось открыть файл", "Could not open file");
        }
        self.redraw();
    }
    fn manage(&mut self, n: usize) {
        let p = self.cfg.active().clone();
        match n {
            0..=2 => {
                let mut p = if n == 0 { super::Profile::new("") } else { p };
                if n == 1 {
                    while p.name.encode_utf16().count() > 34 {
                        p.name.pop();
                    }
                    p.name += self.l(" копия", " copy");
                }
                self.show_dialog(p, n)
            }
            3 | 4 => {
                if let Some(path) = files::choose(self.h, n == 4) {
                    if n == 3 {
                        self.begin_import(path);
                        return;
                    }
                    self.file_job = files::background(self.h, files::TRANSFER, move || {
                        files::Transfer::Export(files::export(path, &p).is_ok())
                    });
                    if self.file_job.is_none() {
                        self.warning("Не удалось открыть файл", "Could not open file");
                    }
                }
            }
            5 if self.cfg.can_delete() => self.show_dialog(p, n),
            _ => {}
        }
    }
    fn unpin(&mut self) {
        if self.pick(List::Processes, 0) {
            self.close_popup()
        }
    }
    // Persist a complete choice before replacing live settings or a process pin.
    pub(super) fn pick(&mut self, list: List, id: usize) -> bool {
        if self.running || self.suspended || self.file_job.is_some() {
            return false;
        }
        let old = self.cfg.active().hot;
        let mut pin = None;
        let mut binding = None;
        let hot = match list {
            List::Hotkeys => {
                if let Err(issue) = self.cfg.active().check_hot(id) {
                    self.assignment_warning(issue);
                    return false;
                }
                Some(id)
            }
            List::Profiles => {
                let Some(Some(p)) = self.cfg.profiles.get(id) else {
                    return false;
                };
                Some(p.hot)
            }
            List::Processes => {
                if id == 0 {
                    pin = Some(Default::default());
                    binding = Some((Binding::Unselected, false));
                } else {
                    let Some(entry) = self.processes.get(id - 1) else {
                        return false;
                    };
                    pin = entry.pin();
                    if pin.is_none() {
                        self.warning(
                            "Приложение уже закрыто. Обновляем список…",
                            "Application closed. Refreshing the list…",
                        );
                        return false;
                    }
                    binding = Some((Binding::Manual(entry.exe.clone()), entry.poe));
                }
                None
            }
            _ => return false,
        };
        if let Some(next) = hot
            && next != old
            && Catalog::Activation.supports(next)
        {
            self.hot.set(self.h, next);
            if !self.hot.available() {
                self.hot.set(self.h, old);
                self.assignment_warning(Issue::Unavailable);
                return false;
            }
        }
        let ok = self.transaction(move |cfg| {
            match list {
                List::Hotkeys => cfg.edit().hot = id,
                List::Profiles => cfg.current = id,
                _ => {
                    if let Some((target, poe)) = binding {
                        cfg.edit().choose_target(target, poe);
                    }
                }
            }
            Ok(())
        });
        if !ok {
            self.hot.set(self.h, old);
            return false;
        }
        if let Some(pin) = pin {
            self.pins[self.cfg.current] = pin;
            self.refresh_badge();
        }
        self.observe_menu();
        self.sync_tray();
        self.redraw();
        true
    }
    pub fn select(&mut self, i: usize) {
        let Some(menu) = self.popup.take() else {
            return;
        };
        let Some(&index) = menu.filtered.get(i) else {
            self.popup = Some(menu);
            return;
        };
        let id = menu.all[index].id;
        if menu.list == List::Manage && menu.disabled(id) {
            self.popup = Some(menu);
            return;
        }
        self.hover = None;
        match menu.list {
            List::Actions(row) => {
                let mut r = self.cfg.active().rows[row];
                r.key = id;
                self.commit_row(row, r);
            }
            List::Manage => {
                if let Some((k, _)) = menu.row {
                    self.row_command(k, id)
                } else {
                    self.manage(id)
                }
            }
            list => {
                if !self.pick(list, id) && list == List::Processes {
                    let mut menu = menu;
                    menu.all.clear();
                    menu.rebuild();
                    self.popup = Some(menu);
                    self.processes.clear();
                    self.redraw();
                    self.start_scan();
                    return;
                }
            }
        }
        self.close_popup();
    }
}
impl App {
    pub fn modal(&self) -> Rect {
        rect(
            (self.layout.w - 508) / 2,
            (self.layout.h - 232) / 2,
            508,
            232,
        )
    }
    fn dialog_action(&mut self, button: usize) {
        if button == 1 || button == 3 {
            self.profile_dialog = None;
        } else if button == 2 {
            let Some(mut dialog) = self.profile_dialog.take() else {
                return;
            };
            if dialog.deleting() {
                if !self.transaction(|c| {
                    c.delete();
                    Ok(())
                }) {
                    self.profile_dialog = Some(dialog)
                }
            } else if dialog.error(&self.cfg).is_some() {
                dialog.edited = true;
                dialog.focus = 0;
                self.profile_dialog = Some(dialog);
            } else {
                dialog.p.name = dialog.p.name.trim().to_string();
                if matches!(dialog.action, 0 | 2) {
                    dialog.p.infer_target()
                }
                let source = self.cfg.current;
                if self.transaction(|c| c.put(dialog.p.clone(), dialog.action == 2)) {
                    if dialog.action == 1 {
                        self.pins[self.cfg.current] = self.pins[source].clone();
                    }
                } else {
                    dialog.move_to(dialog.p.name.len(), false);
                    dialog.positions.borrow_mut().clear();
                    self.profile_dialog = Some(dialog)
                }
            }
        }
        self.redraw()
    }
    fn dialog_key(&mut self, key: u16) {
        let Some(n) = &mut self.profile_dialog else {
            return;
        };
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
        let first = usize::from(n.deleting());
        match key {
            VK_ESCAPE => return self.dialog_action(1),
            VK_RETURN | VK_SPACE if n.focus != 0 || key == VK_RETURN => {
                let id = if n.focus == 0 { 2 } else { n.focus };
                return self.dialog_action(id);
            }
            VK_TAB => {
                let len = 3 - first;
                n.focus = first + (n.focus - first + if shift { len - 1 } else { 1 }) % len;
            }
            VK_LEFT | VK_RIGHT if n.focus != 0 => n.focus = 3 - n.focus,
            _ if n.focus != 0 => return,
            VK_HOME => n.move_to(0, shift),
            VK_END => n.move_to(n.p.name.len(), shift),
            VK_LEFT => n.move_to(
                if !shift && n.cursor != n.anchor {
                    n.cursor.min(n.anchor)
                } else {
                    n.previous()
                },
                shift,
            ),
            VK_RIGHT => n.move_to(
                if !shift && n.cursor != n.anchor {
                    n.cursor.max(n.anchor)
                } else {
                    n.next()
                },
                shift,
            ),
            VK_DELETE => {
                if n.cursor == n.anchor {
                    n.anchor = n.next()
                }
                n.insert("")
            }
            _ => return,
        }
        self.damage(self.modal())
    }
    pub fn point(&self, l: LPARAM) -> (i32, i32) {
        let s = self.layout.scale;
        (
            (l as i16 as f32 / s) as i32,
            ((l >> 16) as i16 as f32 / s) as i32,
        )
    }
    pub fn motion(&mut self, x: i32, y: i32) {
        if let Some((i, e)) = &mut self.interval
            && e.dragging
        {
            e.hit(x, true, false);
            let i = *i;
            self.damage_control(Interval(i));
            return;
        }
        if let Some(offset) = self.row_drag
            && let Some((track, thumb)) = self.layout.scrollbar()
        {
            let range = track.h - thumb.h;
            let first = (y - offset - track.y).clamp(0, range)
                * (self.layout.count - self.layout.capacity) as i32;
            self.layout
                .scroll_to(((first + range / 2) / range) as usize);
            self.damage(self.layout.left);
            return;
        }
        if self.info.is_some() {
            self.help_motion(x, y);
            return;
        }
        let d = self.modal();
        if let Some(n) = &mut self.profile_dialog {
            let hover = n.parts(d).iter().position(|r| r.has(x, y));
            let old = n.cursor;
            if n.focus == 0 && unsafe { GetCapture() } == self.h {
                n.field_hit(x, true);
            }
            if hover != n.hover || old != n.cursor {
                n.hover = hover;
                self.damage(d)
            }
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            let r = p.box_;
            let prev = (p.top, p.cursor, p.hover, p.editor.caret);
            if p.editor.dragging {
                p.editor.hit(x, true, false)
            } else if let Some(d) = p.drag {
                let h = p.track().h - p.scroll().h;
                if h > 0 {
                    p.scroll_to(
                        (((y - d - p.track().y).clamp(0, h) as usize) * p.limit() + h as usize / 2)
                            / h as usize,
                    )
                }
            } else {
                p.hover = p.index(x, y);
                if p.list == List::Manage
                    && let Some(i) = p.hover
                {
                    p.cursor = i
                }
            }
            if prev != (p.top, p.cursor, p.hover, p.editor.caret) {
                if p.hover.is_some() && matches!(p.list, List::Processes | List::Profiles) {
                    let side = p.detail_area(&self.layout);
                    self.damage(side)
                }
                self.repaint_menu(r)
            }
            return;
        }
        // Bridge the gutters inside a row for visual feedback only.
        // Press/release still require a hit on an actual control.
        let hover = self
            .layout
            .hit(x, y)
            .or_else(|| self.layout.counter().has(x, y).then_some(Counter))
            .or_else(|| {
                let old = self.hover?;
                let i = row(old)?;
                let first = self.layout.at(On(i));
                let last = self.layout.at(Remove(i));
                (x >= first.x && x < last.x + last.w && y >= first.y && y < first.y + first.h)
                    .then_some(old)
            });
        if hover != self.hover || self.keyboard {
            if self.keyboard
                && let Some(c) = self.focus
            {
                self.damage_control(c)
            }
            if !self.motion.enabled
                && let Some(c) = self.hover
            {
                self.damage_control(c)
            }
            if self.keyboard {
                self.keyboard = false;
                self.foot();
            }
            self.hover_to(hover);
            self.schedule_tip(hover);
            if !self.motion.enabled
                && let Some(c) = hover
            {
                self.damage_control(c)
            }
        }
    }
    pub fn press(&mut self, x: i32, y: i32, double: bool) {
        if self.info.is_none()
            && self.profile_dialog.is_none()
            && self.popup.is_none()
            && let Some((track, thumb)) = self.layout.scrollbar()
            && track.inset(-3).has(x, y)
        {
            if !self.commit_interval() {
                return;
            }
            self.settle_rows();
            self.row_drag = Some(if thumb.has(x, y) {
                y - thumb.y
            } else {
                thumb.h / 2
            });
            unsafe {
                SetCapture(self.h);
            }
            self.motion(x, y);
            return;
        }
        self.cancel_tip();
        if self.info.is_some() {
            self.help_press(x, y);
            return;
        }
        self.keyboard = false;
        self.clear_notice();
        self.foot();
        let d = self.modal();
        if let Some(n) = &mut self.profile_dialog {
            if let Some(i) = n.parts(d).iter().position(|r| r.has(x, y)) {
                if i == 0 {
                    n.focus = 0;
                    unsafe {
                        SetCapture(self.h);
                    }
                    n.field_hit(x, unsafe { GetKeyState(VK_SHIFT as i32) < 0 });
                    self.damage(d)
                } else {
                    self.dialog_action(i)
                }
            }
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            if !p.box_.has(x, y) {
                self.close_popup();
                return;
            }
            if p.list != List::Manage && p.field().has(x, y) {
                let old = p.box_;
                if !p.editor.text.is_empty() && p.erase().has(x, y) {
                    p.clear()
                } else {
                    p.focus = FocusPart::Edit;
                    p.editor
                        .hit(x, unsafe { GetKeyState(VK_SHIFT as i32) < 0 }, double);
                    if !double {
                        p.editor.dragging = true;
                        unsafe {
                            SetCapture(self.h);
                        }
                    }
                }
                self.repaint_menu(old);
            } else if p.bound && p.footer().has(x, y) {
                self.unpin()
            } else if p.limit() > 0 && p.track().has(x, y) {
                let r = p.scroll();
                if y >= r.y && y < r.y + r.h {
                    p.drag = Some(y - r.y);
                    unsafe {
                        SetCapture(self.h);
                    }
                } else {
                    self.scroll(if y < r.y { 6 } else { -6 })
                }
            } else if let Some(i) = p.index(x, y) {
                self.select(i)
            }
            return;
        }
        let at = self.layout.hit(x, y);
        if let Some((i, e)) = &mut self.interval
            && at == Some(Interval(*i))
        {
            e.hit(x, unsafe { GetKeyState(VK_SHIFT as i32) < 0 }, double);
            if !double {
                e.dragging = true;
                unsafe {
                    SetCapture(self.h);
                }
            }
            let index = *i;
            self.damage_control(Interval(index));
            return;
        }
        if !self.commit_interval() && !matches!(at, Some(Close | Minimize)) {
            self.down = None;
            return;
        }
        if double && matches!(at, Some(Remove(_))) {
            self.down = None;
            return;
        }

        self.motion(x, y);
        self.cancel_tip();
        let c = self.layout.hit(x, y).filter(|c| self.available(*c));
        if let Some(old) = self.focus {
            self.damage_control(old)
        }
        self.focus = c;
        self.down = c;
        if let Some(c) = c {
            self.transition(Part::Press(c), true, 50);
            self.damage_control(c);
            unsafe {
                SetCapture(self.h);
            }
        }
    }
    pub fn release(&mut self, x: i32, y: i32) {
        if let Some((_, e)) = &mut self.interval {
            e.dragging = false;
        }
        if self.row_drag.take().is_some() {
            unsafe {
                ReleaseCapture();
            }
            return;
        }
        if self.info.is_some() {
            self.help_release(x, y);
            return;
        }
        if let Some(m) = self.popup.as_mut() {
            m.drag = None;
            m.editor.dragging = false;
        }
        let down = self.down.take();
        unsafe {
            if GetCapture() == self.h {
                ReleaseCapture();
            }
        }
        if let Some(c) = down {
            self.transition(Part::Press(c), false, 90);
            self.damage_control(c);
            if self.layout.hit(x, y) == Some(c) {
                self.click(c)
            }
        }
    }
    pub fn scroll(&mut self, n: i32) {
        if let Some(p) = self.popup.as_mut()
            && p.list != List::Manage
        {
            p.wheel(n);
            let r = p.box_;
            self.repaint_menu(r)
        } else if self.popup.is_none()
            && self.profile_dialog.is_none()
            && self.layout.scrollbar().is_some()
            && self.commit_interval()
        {
            self.settle_rows();
            self.layout
                .scroll_to((self.layout.first as i32 - n).max(0) as usize);
            self.hover_to(None);
            self.damage(self.layout.left)
        }
    }
    pub fn character(&mut self, ch: char) {
        if ch.is_control() && ch != '\x08' {
            return;
        }
        if let Some(n) = self.profile_dialog.as_mut() {
            if n.focus != 0 {
                return;
            }
            if ch == '\x08' {
                if n.anchor == n.cursor {
                    n.anchor = n.previous()
                }
                n.insert("");
            } else {
                n.insert(ch.encode_utf8(&mut [0; 4]))
            }
            self.damage(self.modal());
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            if p.list != List::Manage && !ch.is_control() {
                let old = p.box_;
                p.insert(ch.encode_utf8(&mut [0; 4]));
                self.repaint_menu(old)
            }
            return;
        }
        if self.info.is_some() || self.running {
            return;
        }
        if let Some(Interval(i)) = self.focus
            && self.available(Interval(i))
            && !ch.is_control()
        {
            self.paste_interval(i, ch.encode_utf8(&mut [0; 4]));
        }
    }
    pub fn key(&mut self, key: u16, extended: bool) {
        self.cancel_tip();
        if self.info.is_some() {
            self.help_key(key);
            return;
        }
        if !self.keyboard {
            if let Some(old) = self.hover.take() {
                self.damage_control(old);
            }
            self.reset_motion();
            self.keyboard = true;
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            self.foot();
        }
        if self.profile_dialog.is_some() {
            return self.dialog_key(key);
        }
        if let Some(p) = self.popup.as_mut() {
            match key {
                VK_ESCAPE => {
                    let old = p.box_;
                    if p.escape() {
                        self.close_popup()
                    } else {
                        self.repaint_menu(old)
                    }
                    return;
                }
                VK_TAB if p.list == List::Manage => {
                    self.close_popup();
                    return;
                }
                VK_TAB => p.tab(unsafe { GetKeyState(VK_SHIFT as i32) < 0 }),
                VK_RETURN => {
                    if p.focus == FocusPart::Clear {
                        self.unpin()
                    } else if let Some(i) = p.active() {
                        self.select(i)
                    }
                    return;
                }
                VK_UP => p.step(-1),
                VK_DOWN => p.step(1),
                VK_PRIOR => p.step(-p.page()),
                VK_NEXT => p.step(p.page()),
                VK_HOME | VK_END if p.focus == FocusPart::Results => {
                    p.step(if key == VK_HOME { -1000 } else { 1000 })
                }
                _ if p.list != List::Manage => {
                    let old = p.box_;
                    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
                    let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
                    let edit = &mut p.editor;
                    match key {
                        VK_A if ctrl => {
                            edit.anchor = 0;
                            edit.caret = edit.text.len()
                        }
                        VK_V if ctrl => {
                            self.paste();
                            return;
                        }
                        VK_C | VK_X if ctrl => {
                            let r = edit.range();
                            if !r.is_empty()
                                && help::copy_text(self.h, &edit.text[r])
                                && key == VK_X
                            {
                                edit.replace("");
                                p.rebuild()
                            }
                        }
                        VK_BACK | VK_DELETE => {
                            edit.delete(key == VK_DELETE, ctrl);
                            p.rebuild()
                        }
                        VK_LEFT | VK_RIGHT => edit.arrow(key == VK_RIGHT, ctrl, shift),
                        VK_HOME | VK_END => {
                            edit.move_to(if key == VK_HOME { 0 } else { edit.text.len() }, shift)
                        }
                        _ => return,
                    }
                    p.focus = FocusPart::Edit;
                    self.repaint_menu(old);
                    return;
                }
                _ => return,
            }
            let r = p.box_;
            self.damage(r);
            return;
        }
        // The raw-input path owns this key. Do not also invoke a focused
        // button through WM_KEYDOWN (notably Space and Return).
        if self.hot.owns_key(key, extended)
            && (self.interval.is_none()
                || !matches!(
                    key,
                    VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_DELETE
                ))
        {
            return;
        }
        if key == VK_TAB {
            self.clear_notice();
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            if !self.commit_interval() {
                return;
            }
            let next = if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                -1
            } else {
                1
            };
            let all = &self.layout.items;
            let mut i = self
                .focus
                .and_then(|f| all.iter().position(|(c, _)| *c == f))
                .map(|p| p as i32)
                .unwrap_or(if next > 0 { -1 } else { 0 });
            for _ in 0..all.len() {
                i = (i + next).rem_euclid(all.len() as i32);
                let c = all[i as usize].0;
                if self.available(c) {
                    if let Some(index) = hecloop::motion::row(c)
                        && !self.layout.interactive(c)
                    {
                        self.settle_rows();
                        self.layout.reveal(index);
                        self.damage(self.layout.left);
                    }
                    self.focus = Some(c);
                    break;
                }
            }
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            self.foot();
            return;
        }
        if key == VK_ESCAPE {
            self.discard_interval();
            if let Some(c) = self.focus.take() {
                self.damage_control(c)
            }
            self.clear_notice();
            self.foot();
            return;
        }
        if let Some(c) = self.focus
            && self.available(c)
        {
            if let Some(i) = row(c)
                && !self.layout.interactive(c)
            {
                self.settle_rows();
                self.layout.reveal(i);
                self.damage(self.layout.left);
            }
            if matches!(c, Lang(_) | Theme(_)) && matches!(key, VK_LEFT | VK_RIGHT) {
                let next = if matches!(c, Theme(_)) {
                    Theme(key == VK_RIGHT)
                } else {
                    Lang(key == VK_RIGHT)
                };
                self.focus = Some(next);
                self.click(next);
            } else if let Interval(i) = c {
                match key {
                    VK_UP | VK_DOWN => {
                        if !self.commit_interval() {
                            return;
                        }
                        let simulation = self.cfg.active().low_load();
                        let r = &mut self.cfg.edit().rows[i];
                        let old = r.effective_ms(simulation);
                        let value = (old as i32 + if key == VK_UP { 1 } else { -1 })
                            .clamp(minimum_ms(simulation) as i32, MAX_MS as i32)
                            as u32;
                        if old == value {
                            return;
                        }
                        r.ms = value;
                        self.changed();
                        self.damage_control(c)
                    }
                    VK_RETURN => {
                        self.commit_interval();
                    }
                    VK_DELETE | VK_BACK | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_C | VK_X => {
                        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
                        let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
                        let hwnd = self.h;
                        let e = self.interval_editor(i);
                        match key {
                            VK_DELETE | VK_BACK => e.delete(key == VK_DELETE, ctrl),
                            VK_LEFT | VK_RIGHT => e.arrow(key == VK_RIGHT, ctrl, shift),
                            VK_HOME | VK_END => {
                                e.move_to(if key == VK_HOME { 0 } else { e.text.len() }, shift)
                            }
                            _ if ctrl => {
                                let r = e.range();
                                if !r.is_empty() && help::copy_text(hwnd, &e.text[r]) && key == VK_X
                                {
                                    e.number("")
                                }
                            }
                            _ => return,
                        }
                        self.draft_changed(i);
                    }
                    _ => {}
                }
            } else if activates(c, key) {
                self.click(c)
            }
        }
    }
}

fn activates(control: Control, key: u16) -> bool {
    matches!(key, VK_RETURN | VK_SPACE)
        || key == VK_DOWN && matches!(control, Key(_) | Profile | Manage | Hot | Process)
}

#[test]
fn help_uses_button_activation_only() {
    assert!(!activates(Info, VK_F1));
    assert!(activates(Info, VK_RETURN));
    assert!(activates(Info, VK_SPACE));
}

pub(super) fn animations() -> bool {
    let mut enabled = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        ) != 0
            && enabled != 0
    }
}
impl App {
    pub fn hit_frame(&self, l: LPARAM) -> u32 {
        let mut p = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        unsafe {
            if ScreenToClient(self.h, &mut p) == 0 {
                return HTCLIENT;
            }
            let s = self.layout.scale;
            let (x, y) = (
                (p.x as f32 / s).floor() as i32,
                (p.y as f32 / s).floor() as i32,
            );
            if IsZoomed(self.h) == 0 {
                use windows_sys::Win32::UI::HiDpi::*;
                let dpi = GetDpiForWindow(self.h);
                let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                let bx = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad;
                let by = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad;
                let mut client = zeroed();
                GetClientRect(self.h, &mut client);
                let (left, top, right, bottom) =
                    (p.x, p.y, client.right - p.x - 1, client.bottom - p.y - 1);
                if left.min(right) < bx || top.min(bottom) < by {
                    return match (left < bx * 2, right < bx * 2, top < by * 2, bottom < by * 2) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        _ => HTBOTTOM,
                    };
                }
            }
            if self.info.is_some() || self.profile_dialog.is_some() || self.popup.is_some() {
                return HTCLIENT;
            }
            match self.layout.hit(x, y) {
                Some(Maximize) => HTMAXBUTTON,
                None if y < 72 => HTCAPTION,
                _ => HTCLIENT,
            }
        }
    }
    pub fn lang_position(&self) -> f32 {
        let end = self.cfg.en as u8 as f32;
        let Some((time, from)) = self.slide else {
            return end;
        };
        let progress = (time.elapsed().as_secs_f32() / 0.15).min(1.);
        from + (end - from) * hecloop::motion::ease(progress)
    }
    pub fn cancel_tip(&mut self) {
        if self.tip.active() {
            unsafe {
                KillTimer(self.h, 10);
            }
            if let Some((r, _)) = self.tip.shown() {
                self.damage(*r);
            }
            self.tip = Default::default();
        }
    }
    fn schedule_tip(&mut self, hover: Option<Control>) {
        let target = hover.and_then(|c| self.header_tip(c));
        let now = std::time::Instant::now();
        let old = self.tip.shown().map(|v| v.0);
        let update = self.tip.target(target, now, self.motion.enabled);
        if update.repaint {
            self.damage_header_tip(old);
        }
        if update.reschedule {
            self.arm_header_tip(now);
        }
    }
    fn damage_header_tip(&self, old: Option<Rect>) {
        // Invalidate both anchors before Windows paints the new snapshot.
        let new = self.tip.shown().map(|v| v.0);
        if let Some(r) = old.filter(|r| Some(*r) != new) {
            self.damage(r);
        }
        if let Some(r) = new {
            self.damage(r);
        }
    }
    fn arm_header_tip(&mut self, now: std::time::Instant) {
        unsafe {
            KillTimer(self.h, 10);
            if let Some(ms) = self.tip.delay(now)
                && SetTimer(self.h, 10, ms, None) == 0
            {
                self.cancel_tip();
            }
        }
    }
    fn header_tip(&self, c: Control) -> Option<(Rect, &'static str)> {
        if self.down.is_some() || self.tray.open() || !self.available(c) {
            return None;
        }
        let label = match c {
            Profile => self.l("Выбрать профиль", "Select profile"),
            Manage => self.l("Управление профилями", "Manage profiles"),
            c @ Theme(_) => language::tip(c, self.cfg.en),
            Lang(false) => "Русский",
            Lang(true) => "English",
            Info => self.l("Справка", "Help"),
            Minimize => self.l("Свернуть в трей", "Minimize to tray"),
            Maximize if unsafe { IsZoomed(self.h) } != 0 => self.l("Восстановить", "Restore"),
            Maximize => self.l("Развернуть", "Maximize"),
            Close => self.l("Закрыть", "Close"),
            _ => return None,
        };
        let r = self.layout.at(c);
        let width = self
            .canvas
            .as_ref()
            .map_or_else(|| label.chars().count() as i32 * 10, |g| g.width(label, 14))
            + 28;
        let mut area = rect(r.x + (r.w - width) / 2, r.y + r.h + 8, width, 30);
        unsafe {
            let mut origin = POINT { x: 0, y: 0 };
            let mut cursor = origin;
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            let s = self.layout.scale;
            let mut low = 6;
            let mut high = self.layout.w - width - 6;
            if ClientToScreen(self.h, &mut origin) != 0
                && GetCursorPos(&mut cursor) != 0
                && GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST), &mut mi) != 0
            {
                let units = |v: i32| (v as f32 / s) as i32;
                low = low.max(units(mi.rcWork.left - origin.x) + 6);
                high = high.min(units(mi.rcWork.right - origin.x) - width - 6);
                if area.y + area.h > units(mi.rcWork.bottom - origin.y) - 4 {
                    area.y = r.y - area.h - 8
                }
                if area.y < units(mi.rcWork.top - origin.y) || area.y < 0 {
                    return None;
                }
            }
            if low > high {
                return None;
            }
            area.x = area.x.clamp(low, high);
            Some((area, label))
        }
    }
    pub fn tick_header(&mut self, id: usize) {
        unsafe {
            if id == 11 {
                if self
                    .slide
                    .is_none_or(|(t, _)| t.elapsed().as_millis() >= 150)
                {
                    KillTimer(self.h, id);
                    self.slide = None;
                }
                self.damage_control(Lang(false));
                self.damage_control(Lang(true));
                self.tray.repaint_language();
            } else if self.tip.active() {
                let now = std::time::Instant::now();
                let old = self.tip.shown().map(|v| v.0);
                if self.tip.tick(now, self.motion.enabled) {
                    self.damage_header_tip(old);
                }
                self.arm_header_tip(now);
            }
        }
    }
}

#[test]
fn profile_editor_tracks_unicode_selection_and_validation() {
    let cfg = Config::default();
    let mut edit = ProfileDialog::new(super::Profile::new(""), 0);
    assert_eq!(edit.error(&cfg), Some(Issue::Invalid));
    edit.insert("  ");
    assert_eq!(edit.error(&cfg), Some(Issue::Invalid));
    edit.select_all();
    edit.insert(" general ");
    assert_eq!(edit.error(&cfg), Some(Issue::Duplicate));
    edit.select_all();
    edit.insert("Ж🎯A");
    edit.move_to(edit.previous(), false);
    edit.move_to(edit.previous(), true);
    edit.insert("Z");
    assert_eq!(edit.p.name, "ЖZA");
    assert_eq!(edit.error(&cfg), None);
    edit.select_all();
    edit.insert(&"🎯".repeat(20));
    assert_eq!(edit.error(&cfg), None);
    edit.insert("x");
    assert!(edit.overflow);
    assert_eq!(edit.error(&cfg), Some(Issue::Invalid));
    edit.select_all();
    edit.insert("Valid");
    assert_eq!(edit.error(&cfg), None);
    assert_eq!(
        ProfileDialog::new(cfg.active().clone(), 2).error(&cfg),
        None
    );
    let delete = ProfileDialog::new(cfg.active().clone(), 5);
    assert_eq!(delete.focus, 1);
    assert!(delete.deleting());
}
#[test]
fn management_separators_and_disabled_delete_are_not_targets() {
    let layout = Layout::new(1080, 754, 96);
    let mut menu = Popup::new(
        List::Manage,
        rect(0, 0, 278, 40),
        &layout,
        (0..6)
            .map(|id| Choice {
                id,
                ..Default::default()
            })
            .collect(),
        usize::MAX,
        true,
    );
    menu.step(100);
    assert_eq!(menu.cursor, 4);
    for index in [3, 5] {
        assert!(menu.index(30, menu.action(index).y - 4).is_none())
    }
    let point = menu.action(5).y + 4;
    assert!(menu.index(30, point).is_none());
    menu.disable_delete = false;
    menu.step(1);
    assert_eq!(menu.cursor, 5);
    assert_eq!(menu.index(30, point), Some(5));
    let mut menu = Popup::new(
        List::Processes,
        rect(0, 0, 278, 40),
        &layout,
        (0..100)
            .map(|id| Choice {
                id,
                name: id.to_string(),
                index: hecloop::search::Index::process("app.exe", "", id as u32).into(),
                ..Default::default()
            })
            .collect(),
        usize::MAX,
        false,
    );
    menu.scroll_to(usize::MAX);
    assert_eq!(menu.active(), Some(100 - menu.rows.len()));
    menu.step(100);
    assert_eq!(menu.active(), Some(99));
    menu.scroll_to(0);
    assert_eq!(menu.active(), Some(menu.rows.len() - 1));
    menu.editor.text = "no result".into();
    menu.rebuild();
    menu.scroll_to(50);
    assert_eq!(menu.active(), None);
    menu.editor.text = "99".into();
    menu.rebuild();
    assert_eq!(menu.filtered[menu.active().unwrap()], 99);
}

#[test]
fn picker_filters_both_languages_and_preserves_persistent_ids() {
    for list in [List::Hotkeys, List::Actions(0)] {
        let catalog = list.catalog().unwrap();
        let mut menu = Popup::new(
            list,
            rect(0, 0, 280, 40),
            &Layout::new(1080, 754, 96),
            Choice::keys(catalog, false),
            usize::MAX,
            false,
        );
        let current = |m: &Popup| m.active().map(|i| m.all[m.filtered[i]].id);
        menu.rebuild();
        assert_eq!(
            menu.filtered.len(),
            if list == List::Hotkeys { 37 } else { 97 }
        );
        menu.step(120);
        assert_eq!(current(&menu), catalog.ids().last().copied());
        menu.step(-120);
        assert_eq!(current(&menu), catalog.ids().first().copied());
        for (key, expected) in [
            ("WhEeLuP", "Wheel up"),
            ("кОЛесо ВН", "Wheel down"),
            ("СрЕдН", "Middle mouse"),
            ("mBUTTON", "Middle mouse"),
            ("Page Up", "Page Up"),
        ] {
            menu.editor.text = key.into();
            menu.rebuild();
            assert_eq!(menu.filtered.len(), 1);
            assert_eq!(catalog.name(current(&menu).unwrap(), true), expected);
        }
        for key in ["XButton", "G4", "F13", "F24"] {
            menu.editor.text = key.into();
            menu.rebuild();
            assert_eq!(current(&menu), None);
        }
        menu.editor.text = "Scroll Lock".into();
        menu.rebuild();
        assert_eq!(current(&menu), (list == List::Hotkeys).then_some(66));
        menu.editor.text = "Pause".into();
        menu.rebuild();
        assert_eq!(current(&menu), (list == List::Hotkeys).then_some(68));
    }
}

#[derive(Default)]
pub struct StartupPage {
    pending: bool,
    last: Option<std::time::Instant>,
}
impl StartupPage {
    fn request(&mut self, now: std::time::Instant) -> bool {
        if self.pending
            || self.last.is_some_and(|t| {
                now.saturating_duration_since(t) < std::time::Duration::from_secs(2)
            })
        {
            return false;
        }
        self.last = Some(now);
        self.pending = true;
        true
    }
    pub fn take(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }
}

#[test]
fn startup_page_coalesces_clicks_and_consumes_each_request_once() {
    use std::time::{Duration, Instant};
    let mut page = StartupPage::default();
    let now = Instant::now();
    assert!(!page.take());
    assert!(page.request(now));
    assert!(!page.request(now + Duration::from_secs(3)));
    assert!(page.take());
    assert!(!page.take());
    for ms in [10, 300, 1999] {
        assert!(!page.request(now + Duration::from_millis(ms)))
    }
    assert!(page.request(now + Duration::from_secs(2)));
}

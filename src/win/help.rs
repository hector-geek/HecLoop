use super::*;
use renderer::Canvas;
use theme::Theme;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

use hecloop::motion::CardPart;
use std::time::{Duration, Instant};
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const PROFILE: usize = 0;
const SOURCE: usize = 1;
const NOTES: usize = 2;
const LICENSE: usize = 3;
const ISSUE: usize = 4;
const COPYRIGHT: &str = "© 2026";
const LINKS: [&str; 5] = [
    "https://github.com/hector-geek",
    REPO,
    concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/hecloop/LICENSE"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new"),
];

pub(super) fn link_name(i: usize, en: bool) -> &'static str {
    [
        [AUTHOR, AUTHOR],
        ["Исходный код", "Source code"],
        ["История версий", "Release notes"],
        ["Лицензия MIT", "MIT License"],
        ["Сообщить об ошибке", "Report an issue"],
    ][i][en as usize]
}
pub(super) fn support_name(en: bool) -> &'static str {
    ["Поддержать", "Support"][en as usize]
}
pub(super) fn auto_name(en: bool) -> &'static str {
    ["Автообновления", "Automatic updates"][en as usize]
}
fn schedule(u: &updates::Updates, en: bool) -> &'static str {
    let pair = if u.timer_failed {
        ["Сбой таймера", "Timer failed"]
    } else if u.auto {
        ["Каждые 30 минут", "Every 30 minutes"]
    } else {
        ["Выключено", "Off"]
    };
    pair[en as usize]
}

fn card_note(u: &updates::Updates, en: bool, running: bool) -> String {
    let mut note = u.note(en, running);
    if u.state == updates::State::Checking && !note.is_empty() {
        note = if en {
            "Checking for updates…"
        } else {
            "Проверка обновлений…"
        }
        .into();
    } else if note.contains("HecLoop.exe") {
        note = if en {
            "Use the name HecLoop.exe for automatic installation or update manually."
        } else {
            "Для автоустановки верните имя HecLoop.exe или обновите вручную."
        }
        .into();
    }
    note
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Footer {
    card: Rect,
    check: Rect,
    auto: Rect,
    links: [Rect; LINKS.len()],
    support: Rect,
    detail: Rect,
}
impl Footer {
    fn measure(g: &Canvas, l: &Layout, en: bool) -> Self {
        let d = l.help();
        let card = l.help_update_card();
        let check = l.help_buttons()[0];
        let left = card.x;
        let right = card.x + card.w;
        let axis = card.y + card.h / 2;
        // Reserve both schedule strings even when the shorter one is visible.
        let title = g.text_width(auto_name(en), 14, true).max(g.width(
            if en {
                "Every 30 minutes"
            } else {
                "Каждые 30 минут"
            },
            12,
        )) + 2;
        let auto_w = 8 + title + 14 + 35;
        let auto = rect(right - 18 - auto_w, axis - 25, auto_w, 50);
        let x = left + 18;
        let detail = rect(x, axis + 1, check.x - x - 12, 38);
        let y = d.y + d.h - 42;
        let mut links = [Rect::default(); LINKS.len()];
        let w = |i| g.text_width(link_name(i, en), 13, true) + 2;
        links[NOTES] = rect(x, axis - 1, w(NOTES) + 4, 24);
        links[PROFILE] = rect(left + g.width(COPYRIGHT, 13) + 6, y, w(PROFILE), 30);
        let sw = g.text_width(support_name(en), 13, true) + 2 * (10 + 16 + 7) + 2;
        let support = rect(right - sw, y, sw, 30);
        let widths = [
            (LICENSE, w(LICENSE)),
            (ISSUE, w(ISSUE)),
            (SOURCE, w(SOURCE) + 23),
        ];
        let spare = support.x
            - (links[PROFILE].x + links[PROFILE].w)
            - widths.iter().map(|v| v.1).sum::<i32>();
        let gap = ((spare - 12) / 3).clamp(8, 20);
        let mut edge = support.x;
        for (i, width) in widths {
            edge -= width + gap;
            links[i] = rect(edge, y, width, 30);
        }
        Self {
            card,
            check,
            auto,
            links,
            support,
            detail,
        }
    }
    fn menu(self) -> Rect {
        let r = self.support;
        rect(r.x + r.w - 242, r.y - 7 - 150, 242, 150)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Item {
    Topic(usize),
    Demo(bool),
    Slider,
    Update,
    Auto,
    Cancel,
    Install,
    Link(usize),
    Support,
    #[default]
    Close,
}
use Item::*;

// Keep a single visible run. A reversal starts at the opacity of the text
// currently on screen, not at a fully opaque intermediate label.
#[derive(Clone, Default, PartialEq)]
struct Line {
    text: String,
    link: bool,
    error: bool,
}
#[derive(Default)]
struct Caption {
    old: Line,
    next: Line,
    opacity: f32,
}
impl Caption {
    fn sample(&self, progress: f32) -> (&Line, f32) {
        if self.old == self.next {
            return (&self.next, self.opacity + (1. - self.opacity) * progress);
        }
        // Switch a single run at minimum contrast, never through transparent ink.
        const FLOOR: f32 = 0.76;
        if progress < 0.5 {
            (
                &self.old,
                self.opacity + (FLOOR - self.opacity) * (2. * progress),
            )
        } else {
            (&self.next, FLOOR + (1. - FLOOR) * (2. * progress - 1.))
        }
    }
    fn change(
        &mut self,
        value: Line,
        part: CardPart,
        motion: &mut Motion,
        now: Instant,
        animate: bool,
    ) {
        if self.next == value {
            return;
        }
        if animate && motion.enabled {
            let (visible, opacity) = self.sample(motion.value(Part::HelpCard(part), true, now));
            // The notes hit target becomes active immediately on return.
            // Do not leave a clickable status message in its place.
            self.old = if value.link {
                value.clone()
            } else {
                visible.clone()
            };
            self.opacity = opacity;
            motion.replace_caption(part, now);
        }
        self.next = value;
    }
}
const CARD_EFFECTS: [CardPart; 6] = [
    CardPart::CheckHover,
    CardPart::CheckMuted,
    CardPart::Busy,
    CardPart::AutoHover,
    CardPart::AutoPress,
    CardPart::Switch,
];
#[derive(Default)]
pub struct Panel {
    pub closing: bool,
    // Keep pointer targets tied to the last frame, even during a state change.
    footer: std::cell::Cell<Footer>,
    pub(super) support: bool,
    notes: bool,
    busy: bool,
    state: Option<updates::State>,
    feedback_until: Option<Instant>,
    label: Caption,
    status: Caption,
    effects: Option<[bool; CARD_EFFECTS.len()]>,
    pub(super) hover: Option<Item>,
    pub(super) down: Option<Item>,
    page: usize,
    pub(super) focus: Item,
    keyboard: bool,
    hold: bool,
    pub(super) ms: i32,
    confirm: bool,
    failed_link: Option<usize>,
}
// Win32 takes ownership of the movable allocation only on a successful copy.
pub(super) fn copy_text(h: HWND, s: &str) -> bool {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        let words = wide(s);
        let data = GlobalAlloc(GMEM_MOVEABLE, words.len() * 2);
        if data.is_null() {
            return false;
        }
        let dest = GlobalLock(data) as *mut u16;
        if dest.is_null() {
            GlobalFree(data);
            return false;
        }
        std::ptr::copy_nonoverlapping(words.as_ptr(), dest, words.len());
        GlobalUnlock(data);
        let mut ok = false;
        if OpenClipboard(h) != 0 {
            ok = EmptyClipboard() != 0 && !SetClipboardData(13, data).is_null();
            CloseClipboard();
        }
        if !ok {
            GlobalFree(data);
        }
        ok
    }
}
impl Panel {
    fn sync_update(
        &mut self,
        state: updates::State,
        label: String,
        mut note: String,
        motion: &mut Motion,
        now: Instant,
    ) {
        use hecloop::update::Error;
        use updates::State::*;
        let first = self.state.is_none();
        let changed = self.state != Some(state);
        let progress = matches!((self.state, state), (Some(Loading(_)), Loading(_)));
        // Current is persistent in the updater. Only expire the acknowledgement
        // in this view. Never time out a failure or the original-name warning.
        let temporary =
            matches!(state, Current | Failed(Error::Cancelled)) && !note.contains("HecLoop.exe");
        if changed {
            self.feedback_until = temporary.then(|| now + Duration::from_millis(2200));
        }
        if temporary && self.feedback_until.is_none_or(|deadline| now >= deadline) {
            self.feedback_until = None;
            note.clear();
        }
        self.notes = note.is_empty() && matches!(state, Idle | Current | Failed(Error::Cancelled));
        let error = matches!(state, Failed(_) | InputBlocked);
        self.status.change(
            Line {
                text: note,
                link: self.notes,
                error: error && !self.notes,
            },
            CardPart::Status,
            motion,
            now,
            !first && (changed || self.notes),
        );
        self.label.change(
            Line {
                text: label,
                ..Default::default()
            },
            CardPart::Label,
            motion,
            now,
            !first && !progress,
        );
        self.state = Some(state);
        self.busy = matches!(
            state,
            Checking | Loading(_) | Verifying | Preparing | Installing
        );
        if !self.confirm && !self.support {
            if !self.available(self.focus) {
                self.focus = Auto;
            }
            self.hover = self.hover.filter(|i| self.available(*i));
            self.down = self.down.filter(|i| self.available(*i));
        }
    }
    fn available(&self, item: Item) -> bool {
        match item {
            Link(NOTES) => self.notes,
            Update => !self.busy,
            _ => true,
        }
    }
    fn toggle_support(&mut self) {
        self.support = !self.support;
        self.focus = Support;
        self.down = None;
        self.hover = None;
    }
    fn items(&self) -> impl Iterator<Item = Item> + '_ {
        (0..6)
            .map(Topic)
            .chain(
                [Demo(false), Demo(true), Slider]
                    .into_iter()
                    .filter(|i| self.page == 2 && (*i != Slider || !self.hold)),
            )
            .chain([
                Link(NOTES),
                Update,
                Auto,
                Link(PROFILE),
                Link(SOURCE),
                Link(ISSUE),
                Link(LICENSE),
                Support,
                Close,
            ])
            .filter(|i| !self.confirm && (!self.support || *i == Support) && self.available(*i))
            .chain([Cancel, Install].into_iter().filter(|_| self.confirm))
    }
    fn bounds(&self, l: &Layout, item: Item) -> Rect {
        let d = l.help();
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        match item {
            Topic(i) => at(15, 88 + i as i32 * 51, 214, 46),
            Demo(hold) => at(643 + hold as i32 * 106, 213, 103, 32),
            Slider => at(289, 257, 362, 32),
            Update => self.footer.get().check,
            Close => l.help_buttons()[1],
            Auto => self.footer.get().auto,
            Link(i) => self.footer.get().links[i],
            Support => self.footer.get().support,
            Cancel => at(409, 315, 136, 38),
            Install => at(557, 315, 145, 38),
        }
    }
    fn slide(&mut self, l: &Layout, x: i32) {
        let r = self.bounds(l, Slider).inset(8);
        self.ms = 100 + 50 * ((x - r.x).clamp(0, r.w) * 38 + r.w / 2).div_euclid(r.w);
    }
    fn hit(&self, l: &Layout, x: i32, y: i32) -> Option<Item> {
        self.items().find(|i| self.bounds(l, *i).has(x, y))
    }
    fn active(&self, item: Item) -> bool {
        self.hover == Some(item) || (self.keyboard && self.focus == item)
    }
}
impl App {
    pub fn help_damage(&self) {
        let r = self.layout.help().inset(-6);
        self.damage(r);
    }
    pub fn end_help(&mut self) {
        unsafe {
            KillTimer(self.h, 32);
        }
        self.info = None;
        self.updates.cancel_confirmation();
    }
    pub fn show_help(&mut self) {
        if let Some(p) = self.info.as_mut() {
            if !p.closing {
                return;
            }
            p.closing = false;
        } else {
            self.reset_motion();
            self.info = Some(Panel {
                focus: Topic(0),
                ms: 500,
                keyboard: self.keyboard,
                ..Default::default()
            });
        }
        self.transition(Part::Help, true, 140);
        self.redraw();
        self.hover = None;
        self.down = None;
        self.refresh_help();
    }
    pub fn dismiss_support_outside(&mut self, x: i32, y: i32) {
        if let Some(p) = &self.info
            && p.support
            && !p.footer.get().menu().has(x, y)
        {
            self.dismiss_support();
        }
    }
    pub fn dismiss_support(&mut self) {
        if let Some(p) = &mut self.info
            && p.support
        {
            p.toggle_support();
            self.help_damage();
        }
    }
    pub(super) fn sync_card_motion(&mut self) {
        let Some(p) = &mut self.info else { return };
        let targets = [
            p.active(Update),
            p.busy || p.down == Some(Update),
            p.busy,
            p.active(Auto),
            p.down == Some(Auto),
            self.updates.auto,
        ];
        let now = Instant::now();
        if let Some(old) = p.effects.replace(targets) {
            for ((part, from), to) in CARD_EFFECTS.into_iter().zip(old).zip(targets) {
                if from != to {
                    self.motion.animate(Part::HelpCard(part), to, 150, now);
                }
            }
        }
        self.schedule_motion();
    }
    pub(super) fn tick_help_card(&mut self) {
        unsafe {
            KillTimer(self.h, 32);
        }
        let Some(p) = &mut self.info else { return };
        if self.hidden {
            return;
        }
        let now = Instant::now();
        let en = self.cfg.en;
        let note = card_note(&self.updates, en, self.running);
        p.sync_update(
            self.updates.state,
            self.updates.label(en),
            note,
            &mut self.motion,
            now,
        );
        let delay = p
            .feedback_until
            .map(|at| at.saturating_duration_since(now).as_millis().max(1) as u32)
            .or_else(|| (!self.running && self.updates.countdown().is_some()).then_some(1000));
        if let Some(ms) = delay {
            unsafe {
                SetTimer(self.h, 32, ms, None);
            }
        }
        self.sync_card_motion();
        self.damage(self.layout.help_update_card());
    }
    pub fn refresh_help(&mut self) {
        if self.info.is_some() {
            self.tick_help_card();
            self.help_damage();
        }
    }
    fn help_action(&mut self, item: Item) {
        let Some(p) = self.info.as_mut() else { return };
        if p.closing || !p.items().any(|x| x == item) {
            return;
        }
        p.failed_link = None;
        match item {
            Close => {
                p.closing = true;
                self.transition(Part::Help, false, 140);
                if !self.motion.enabled || self.motion_timer.is_none() || self.hidden {
                    self.end_help();
                }
                self.redraw();
                return;
            }
            Topic(i) => {
                if p.page != i {
                    p.page = i;
                    p.focus = item;
                    self.transition(Part::HelpPage(i), true, 135);
                }
            }
            Demo(hold) => p.hold = hold,
            Slider => {}
            Support => p.toggle_support(),
            Auto => self.change_auto(),
            Update => {
                self.check_or_install();
                if self.updates.state == updates::State::Confirm
                    && let Some(p) = &mut self.info
                {
                    p.confirm = true;
                    p.focus = Cancel;
                    p.hover = None;
                }
            }
            Cancel | Install => {
                p.confirm = false;
                p.focus = Update;
                p.hover = None;
                if item == Cancel {
                    self.updates.cancel_confirmation();
                    self.updates.defer();
                } else if self.updates.state == updates::State::Confirm {
                    self.check_or_install()
                }
            }
            Link(i) => {
                let ok = unsafe {
                    ShellExecuteW(
                        self.h,
                        wide("open").as_ptr(),
                        wide(LINKS[i]).as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    ) as isize
                        > 32
                };
                p.failed_link = (!ok).then_some(i);
            }
        }
        self.refresh_help();
    }
    pub fn help_key(&mut self, k: u16) {
        let Some(p) = self.info.as_mut() else {
            return;
        };
        let item = p.focus;
        p.keyboard = true;
        p.hover = None;
        if p.support {
            match k {
                VK_ESCAPE | VK_RETURN | VK_SPACE => {
                    p.toggle_support();
                    self.help_damage();
                    return;
                }
                VK_TAB => p.toggle_support(),
                _ => return,
            }
        }
        let escape = if p.confirm { Cancel } else { Close };
        match k {
            VK_ESCAPE => self.help_action(escape),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END if item == Slider => {
                p.ms = match k {
                    VK_HOME => 100,
                    VK_END => 2000,
                    VK_LEFT | VK_DOWN => p.ms - 50,
                    _ => p.ms + 50,
                }
                .clamp(100, 2000);
            }
            VK_UP | VK_DOWN | VK_HOME | VK_END if matches!(item, Topic(_)) => {
                let i = match k {
                    VK_HOME => 0,
                    VK_END => 5,
                    VK_UP => (p.page + 5) % 6,
                    _ => (p.page + 1) % 6,
                };
                self.help_action(Topic(i));
            }
            VK_TAB | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT => {
                let i = p.items().position(|x| x == item).unwrap_or(0);
                let n = p.items().count();
                let back = matches!(k, VK_UP | VK_LEFT)
                    || (k == VK_TAB && unsafe { GetKeyState(VK_SHIFT as i32) } < 0);
                let next = p
                    .items()
                    .nth((i + if back { n - 1 } else { 1 }) % n)
                    .unwrap_or(Close);
                p.focus = next;
            }
            VK_RETURN | VK_SPACE => self.help_action(item),
            _ => return,
        }
        self.sync_card_motion();
        self.help_damage();
    }
    pub fn help_link_at(&self, x: i32, y: i32) -> bool {
        self.info
            .as_ref()
            .is_some_and(|p| matches!(p.hit(&self.layout, x, y), Some(Link(_) | Support)))
    }
    pub fn help_motion(&mut self, x: i32, y: i32) {
        let Some(p) = &mut self.info else {
            return;
        };
        if p.down == Some(Slider) {
            p.slide(&self.layout, x);
            self.damage(self.layout.help().inset(0));
            return;
        }
        let hit = p.hit(&self.layout, x, y);
        if p.hover != hit || p.keyboard {
            let old = p.hover;
            let focus = p.keyboard.then_some(p.focus);
            p.keyboard = false;
            p.hover = hit;
            let failed = p.failed_link.take().is_some();
            self.sync_card_motion();
            let Some(p) = &self.info else { return };
            if [old, hit].contains(&Some(Link(PROFILE))) || failed {
                self.help_damage();
                return;
            }
            for item in [old, focus, hit].into_iter().flatten() {
                let r = p.bounds(&self.layout, item);
                self.damage(r.inset(-2));
            }
        }
    }
    pub fn help_press(&mut self, x: i32, y: i32) {
        if self.info.as_ref().is_some_and(|p| p.closing) {
            if self.layout.at(Control::Info).has(x, y) {
                self.show_help()
            }
            return;
        }
        // Consume the entire outside press, including clicks over the check
        // button. A later release has no armed target to dispatch.
        if let Some(p) = &mut self.info
            && p.support
            && !p.bounds(&self.layout, Support).has(x, y)
        {
            p.down = None;
            self.dismiss_support_outside(x, y);
            return;
        }
        self.help_motion(x, y);
        if let Some(p) = &mut self.info
            && let Some(item) = p.hover
        {
            if item == Slider {
                p.slide(&self.layout, x);
            }
            p.down = Some(item);
            p.focus = item;
            unsafe {
                SetCapture(self.h);
            }
            self.sync_card_motion();
            self.help_damage();
        }
    }
    pub fn help_release(&mut self, x: i32, y: i32) {
        let choice = self.info.as_mut().and_then(|p| {
            p.down
                .take()
                .filter(|i| Some(*i) == p.hit(&self.layout, x, y))
        });
        unsafe {
            if GetCapture() == self.h {
                ReleaseCapture();
            }
        }
        if let Some(item) = choice {
            self.help_action(item);
        }
        self.sync_card_motion();
        self.help_damage();
    }
}
// Small outline pictograms in logical pixels, scaled by the same canvas as the controls.
fn glyph(g: &Canvas, x: i32, y: i32, id: usize, t: &Theme) {
    let c = t.accent;
    let path = |nodes: &[(i32, i32)]| {
        for q in nodes.windows(2) {
            g.line((x + q[0].0, y + q[0].1), (x + q[1].0, y + q[1].1), 2, c);
        }
    };
    match id {
        0 => {
            path(&[(1, 3), (19, 3), (19, 17), (1, 17), (1, 3)]);
            path(&[(1, 7), (19, 7)]);
        }
        1 => {
            path(&[(0, 4), (20, 4), (20, 17), (0, 17), (0, 4)]);
            for i in [4, 8, 12, 16] {
                path(&[(i, 8), (i, 10)])
            }
            path(&[(6, 13), (14, 13)]);
        }
        2 => {
            for i in [6, 14] {
                path(&[(i, 3), (i, 17)])
            }
        }
        3 => path(&[(5, 2), (18, 10), (5, 18), (5, 2)]),
        4 => path(&[(1, 17), (1, 3), (8, 3), (11, 6), (19, 6), (19, 17), (1, 17)]),
        5 => {
            g.border(rect(x + 1, y + 1, 18, 18), 9, c, t.card);
            path(&[(2, 10), (18, 10)]);
            path(&[
                (10, 1),
                (7, 6),
                (7, 14),
                (10, 19),
                (13, 14),
                (13, 6),
                (10, 1),
            ]);
        }
        6 => path(&[
            (1, 11),
            (5, 4),
            (15, 4),
            (19, 11),
            (19, 17),
            (1, 17),
            (1, 11),
            (7, 11),
            (9, 13),
            (11, 13),
            (13, 11),
            (19, 11),
        ]),
        7 => {
            for i in [1, 8, 15] {
                g.fill(rect(x + i, y + 8, 4, 4), 2, c)
            }
        }
        _ => {
            path(&[
                (10, 5),
                (5, 3),
                (0, 3),
                (0, 17),
                (5, 17),
                (10, 19),
                (15, 17),
                (20, 17),
                (20, 3),
                (15, 3),
                (10, 5),
                (10, 19),
            ]);
        }
    }
}
fn hot_name(i: usize, en: bool) -> &'static str {
    if Catalog::Activation.supports(i) {
        Catalog::Activation.name(i, en)
    } else if en {
        "Choose a shortcut"
    } else {
        "Выберите клавишу"
    }
}
impl App {
    fn draw_update_card(&self, g: &Canvas, p: &Panel, t: &Theme, f: Footer) {
        if !g.visible(f.card) {
            return;
        }
        use CardPart::*;
        let now = Instant::now();
        let level = |part, target| self.motion.value(Part::HelpCard(part), target, now);
        let en = self.cfg.en;
        let axis = f.card.y + f.card.h / 2;
        g.border(f.card, 11, t.edge, t.field);

        // Both text pairs straddle the card axis. Canvas::label uses the
        // selected font's line metrics (DirectWrite or DT_VCENTER).
        let version = rect(f.detail.x, axis - 22, f.detail.w, 22);
        g.label(version, &format!("{NAME} {VERSION}"), 15, t.fg, true, false);
        let (message, opacity) = p.status.sample(level(Status, true));
        if message.link {
            let item = Link(NOTES);
            let r = f.links[NOTES];
            let pressed = p.down == Some(item);
            let focus = p.keyboard && p.focus == item;
            if focus {
                g.border(r.inset(-2), 5, t.accent, t.soft);
            } else if pressed {
                g.fill(r.inset(-2), 5, t.soft);
            }
            let ink = paint::blend(
                if pressed || focus { t.soft } else { t.field },
                if pressed { t.fg } else { t.accent },
                opacity,
            );
            g.label(r, link_name(NOTES, en), 13, ink, true, false);
            if p.hover == Some(item) {
                g.fill(rect(r.x, r.y + r.h / 2 + 9, r.w - 2, 1), 0, ink);
            }
        } else if !message.text.is_empty() {
            let ink = paint::blend(t.field, if message.error { t.red } else { t.dim }, opacity);
            let mut lines = Vec::new();
            paint::wrap_detail(&message.text, &mut lines, |s| {
                paint::fitting_prefix(g, s, 13, false, f.detail.w - 2)
            });
            for (i, text) in lines.iter().enumerate() {
                g.txt(
                    rect(f.detail.x, f.detail.y + 18 * i as i32, f.detail.w, 20),
                    text,
                    13,
                    ink,
                );
            }
        }

        let hot = level(CheckHover, p.active(Update));
        let muted = level(CheckMuted, p.busy || p.down == Some(Update));
        let busy = level(Busy, p.busy);
        let bg = paint::blend(paint::blend(0x3064cc, 0x2053b1, hot), t.soft, muted);
        let edge = paint::blend(bg, t.accent, hot);
        g.border(f.check, 8, edge, bg);
        let (label, opacity) = p.label.sample(level(Label, true));
        let fg = paint::blend(0xffffff, paint::blend(t.fg, t.dim, busy), muted);
        g.label(
            f.check,
            &label.text,
            14,
            paint::blend(bg, fg, opacity),
            true,
            true,
        );

        let a = f.auto;
        let hover = level(AutoHover, p.active(Auto));
        let press = level(AutoPress, p.down == Some(Auto));
        g.border(
            a,
            7,
            paint::blend(t.field, t.accent, hover),
            paint::blend(t.field, t.soft, press),
        );
        let right = a.x + a.w;
        let x = a.x + 8;
        let w = right - 35 - 14 - x;
        g.label(
            rect(x, axis - 19, w, 18),
            auto_name(en),
            14,
            t.fg,
            true,
            false,
        );
        g.txt(
            rect(x, axis + 1, w, 18),
            schedule(&self.updates, en),
            12,
            t.dim,
        );
        g.help_switch(f.card, right, level(Switch, self.updates.auto), t.dim);
    }
    pub fn draw_help(&self, g: &Canvas, p: &Panel, t: &Theme) {
        let t = &t.help();
        let d = self.layout.help();
        g.surface(d, renderer::Layer::Help, self.cfg.dark, t.outline, t.card);
        if !g.visible(d.inset(-6)) {
            return;
        }
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        let l = |r: &'static str, e: &'static str| self.l(r, e);
        let en = self.cfg.en;
        let footer = Footer::measure(g, &self.layout, en);
        p.footer.set(footer);
        let bounds = |i| p.bounds(&self.layout, i);
        let icon = |id, x, y, size| {
            g.icon(
                self.tray.icon(id, size, self.layout.scale),
                at(x, y, size, size),
            )
        };
        let button = |item, txt: &str, primary| {
            let r = bounds(item);
            let hot = p.active(item);
            let bg = if p.down == Some(item) {
                t.soft
            } else if primary {
                if hot { 0x2053b1 } else { 0x3064cc }
            } else if hot {
                t.hover
            } else {
                t.field
            };
            g.border(
                r,
                8,
                if hot {
                    t.accent
                } else if primary {
                    bg
                } else {
                    t.outline
                },
                bg,
            );
            g.label(
                r,
                txt,
                14,
                if primary && p.down != Some(item) {
                    0xffffff
                } else {
                    t.fg
                },
                true,
                true,
            );
        };
        icon(16, 22, 18, 32);
        g.label(at(64, 10, 100, 48), NAME, 21, t.fg, true, false);
        g.fill(at(173, 23, 1, 23), 0, t.outline);
        g.txt(at(188, 10, 450, 48), l("Справка", "Help"), 17, t.dim);
        g.fill(at(1, 68, 898, 1), 0, t.edge);
        g.fill(at(242, 69, 1, 367), 0, t.edge);
        let topics = topics(self.cfg.en);
        for (i, title) in topics.iter().enumerate() {
            let r = bounds(Topic(i));
            let active = p.page == i;
            let hot = p.active(Topic(i));
            if active || hot {
                g.border(
                    r,
                    8,
                    if hot { t.accent } else { t.soft },
                    if active { t.soft } else { t.hover },
                );
            }
            if i == 4 {
                paint::person(g, r.x + 19, r.y + 23, t.accent)
            } else {
                glyph(g, r.x + 9, r.y + 13, [8, 0, 1, 4, 5, 6][i], t);
            }
            let sz = if g.text_width(title, 14, true) > 166 {
                13
            } else {
                14
            };
            g.label(
                rect(r.x + 37, r.y, 174, r.h),
                title,
                sz,
                if active { t.accent } else { t.fg },
                true,
                false,
            );
        }
        let r = bounds(Close);
        if p.active(Close) {
            g.fill(r, 8, t.hover);
        }
        for s in [-1, 1] {
            g.line(
                (r.x + 15, r.y + 20 + 6 * s),
                (r.x + 27, r.y + 20 - 6 * s),
                2,
                t.dim,
            );
        }
        let fade = self
            .motion
            .value(Part::HelpPage(p.page), true, Instant::now());
        g.wash.set((t.card, (1. - fade) * 0.65));
        g.label(at(271, 88, 598, 41), topics[p.page], 22, t.fg, true, false);
        let text = |x, y, w, text: &str, sz, c| {
            let mut rest = text;
            let mut top = y;
            while !rest.is_empty() {
                let n = if g.width(rest, sz) <= w {
                    rest.len()
                } else {
                    rest.match_indices(' ')
                        .map(|(i, _)| i)
                        .take_while(|i| g.width(&rest[..*i], sz) <= w)
                        .last()
                        .unwrap_or(rest.len())
                };
                g.txt(at(x, top, w, sz + 6), &rest[..n], sz, c);
                top += sz + 6;
                rest = rest[n..].trim_start();
            }
        };
        let section = |i: i32, head: &str, body: &str| {
            let numbered = p.page == 0;
            let x = if numbered { 312 } else { 271 };
            let y = 139 + i * if numbered { 72 } else { 97 };
            if numbered {
                g.fill(at(271, y - 2, 28, 28), 14, t.soft);
                g.mid(at(271, y - 2, 28, 28), &(i + 1).to_string(), 14, t.accent);
            }
            g.label(at(x, y, 866 - x, 23), head, 15, t.fg, true, false);
            text(x, y + 24, 866 - x, body, 14, t.dim);
        };
        match p.page {
            0 => {
                section(
                    0,
                    l("Выберите приложение", "Choose an application"),
                    l(
                        "Откройте список приложений или включите автоопределение игры.",
                        "Select an application or turn on automatic game detection.",
                    ),
                );
                section(
                    1,
                    l("Включите действие", "Enable an action"),
                    l(
                        "Выберите клавишу или кнопку мыши и отметьте строку в столбце «Вкл.».",
                        "Choose a key or mouse button and check the box in the On column.",
                    ),
                );
                section(
                    2,
                    l("Задайте интервал", "Set an interval"),
                    l(
                        "Для повтора раз в полсекунды введите 500 мс. «Удержание» оставляет клавишу нажатой без повторов.",
                        "Enter 500 ms to repeat every half second. Hold keeps the key down without repeating.",
                    ),
                );
                section(
                    3,
                    l("Запустите и остановите", "Start and stop"),
                    &format!(
                        "{} {}.",
                        l(
                            "Нажмите «Старт» или используйте клавишу активации. Для остановки нажмите её ещё раз. Текущая клавиша —",
                            "Click Start or use the activation key. Press it again to stop. Current shortcut:"
                        ),
                        hot_name(self.cfg.active().hot, self.cfg.en).replace(' ', "\u{a0}")
                    ),
                );
            }
            1 => {
                section(
                    0,
                    l("Одно приложение", "One application"),
                    l(
                        "Откройте «Приложение» и найдите окно по названию, EXE или PID. Список обновляется при каждом открытии. Ввод приостанавливается, когда окно теряет фокус.",
                        "Open Application and search by title, EXE, or PID. Reopen the list to refresh it. Input pauses when the selected application loses focus.",
                    ),
                );
                section(
                    1,
                    l("Автоопределение игр", "Game detection"),
                    l(
                        "В разделе «Режим работы» выберите Diablo или Path of Exile. Ввод получает активный клиент. Режим Path of Exile также поддерживает вторую часть.",
                        "In Work mode, choose Diablo or Path of Exile. Only the active game client receives input. Path of Exile 2 is also supported.",
                    ),
                );
                section(
                    2,
                    l("Работать везде", "Work everywhere"),
                    l(
                        "При смене окна ввод не приостанавливается, а переходит в новое активное окно. Выбор приложения отключает все три режима.",
                        "When you switch windows, input continues in the new window. Selecting an application turns off all three modes.",
                    ),
                );
            }
            2 => {
                g.txt(at(271,135,600,22),l("Повтор — 1–600 000 мс. Удержание — до остановки или потери фокуса приложения.","Repeat every 1–600,000 ms. Hold ends on Stop or when the selected app loses focus."),14,t.dim);
                g.txt(
                    at(271, 159, 600, 21),
                    l(
                        "Прокрутку колеса нельзя удерживать.",
                        "Hold is unavailable for wheel actions.",
                    ),
                    14,
                    t.dim,
                );
                g.border(at(270, 199, 604, 175), 12, t.edge, t.field);
                g.label(
                    at(289, 213, 315, 32),
                    l("Q    За 2 секунды", "Q    Over 2 seconds"),
                    15,
                    t.fg,
                    true,
                    false,
                );
                button(Demo(false), l("Повтор", "Repeat"), !p.hold);
                button(Demo(true), l("Удержание", "Hold"), p.hold);
                g.fill(at(290, 310, 560, 2), 0, t.edge);
                if p.hold {
                    g.txt(
                        at(289, 257, 530, 32),
                        l(
                            "Клавиша Q остаётся нажатой. Интервал повтора не используется.",
                            "Q stays down. Hold ignores the repeat interval.",
                        ),
                        14,
                        t.dim,
                    );
                    g.fill(at(290, 306, 560, 10), 2, t.ink(0x528ffc, 0x3771df));
                } else {
                    let u = bounds(Slider).inset(8);
                    let x = (p.ms - 100) * u.w / 1900;
                    if p.active(Slider) {
                        g.border(bounds(Slider), 6, t.accent, t.field);
                    }
                    g.fill(rect(u.x, u.y + 6, u.w, 4), 2, t.outline);
                    g.fill(rect(u.x, u.y + 6, x, 4), 2, t.accent);
                    g.fill(rect(u.x + x - 7, u.y + 1, 14, 14), 7, t.accent);
                    let mut seconds = format!("{}", p.ms as f32 / 1000.);
                    if !self.cfg.en {
                        seconds = seconds.replace('.', ",");
                    }
                    g.mid(
                        at(659, 257, 200, 32),
                        &format!("{} {} = {} {}", p.ms, l("мс", "ms"), seconds, l("с", "s")),
                        15,
                        t.fg,
                    );
                    for ms in (0..2000).step_by(p.ms as usize) {
                        g.fill(at(290 + ms * 560 / 2000, 303, 6, 16), 3, t.green);
                    }
                }
                g.txt(
                    at(289, 332, 556, 27),
                    l(
                        "Это пример. HecLoop не отправляет нажатия.",
                        "This example sends no keystrokes.",
                    ),
                    13,
                    t.dim,
                );
                g.txt(
                    at(270, 385, 197, 32),
                    l("Индикаторы строк", "Row indicators"),
                    14,
                    t.dim,
                );
                for (i, label) in [
                    l("Выкл.", "Off"),
                    l("Повтор", "Repeat"),
                    l("Удержание", "Hold"),
                ]
                .iter()
                .enumerate()
                {
                    let x = 472 + 132 * i as i32;
                    g.fill(
                        at(x, 397, 8, 8),
                        if i == 2 { 1 } else { 4 },
                        [t.dim, t.ink(0x26b680, 0x218468), t.ink(0x528ffc, 0x3771df)][i],
                    );
                    g.txt(at(x + 17, 385, 112, 32), label, 14, t.fg);
                }
            }
            3 => {
                section(
                    0,
                    l("Выбор профиля", "Select a profile"),
                    l(
                        "Остановите автоматизацию и выберите профиль в заголовке. Действия, приложение и клавиша активации сохраняются отдельно для каждого профиля.",
                        "Stop automation and choose a profile in the title bar. Each profile has its own actions, application, and activation key.",
                    ),
                );
                section(
                    1,
                    l("Управление профилями", "Manage profiles"),
                    l(
                        "Нажмите «…», чтобы создать, дублировать, переименовать или удалить профиль. Там же можно импортировать и экспортировать файлы .tkc.",
                        "Use the … menu to create, duplicate, rename, or delete a profile. You can also import and export .tkc files there.",
                    ),
                );
                section(
                    2,
                    l("От 1 до 15 строк", "1–15 rows"),
                    l(
                        "«+» добавляет строку, «−» убирает последнюю. Корзина удаляет выбранную строку. Щёлкните правой кнопкой, чтобы переместить, дублировать или удалить строку.",
                        "Use + to add a row or − to remove the last row. The trash icon deletes one row. Right-click a row to move, duplicate, or delete it.",
                    ),
                );
            }
            4 => {
                section(
                    0,
                    l("Как меняется интервал", "How intervals change"),
                    l(
                        "Режим имитации человека случайным образом изменяет интервалы между повторяющимися действиями, делая их менее однообразными.",
                        "Human simulation randomizes the timing between repeated actions to make them less uniform.",
                    ),
                );
                section(
                    1,
                    l("Минимальный интервал", "Minimum interval"),
                    l(
                        "Минимальный интервал составляет 400 мс. При отключении режима восстанавливаются исходные интервалы.",
                        "The minimum interval is 400 ms. Disabling this mode restores your original intervals.",
                    ),
                );
                section(
                    2,
                    "Path of Exile",
                    l(
                        "Для Path of Exile режим включается автоматически. Он обязателен, поэтому переключатель заблокирован. При выборе другого приложения восстанавливается ваше предыдущее предпочтение.",
                        "Human simulation is automatically enabled for Path of Exile. It is required, so the switch is locked. Switching to another application restores your previous preference.",
                    ),
                );
            }
            _ => {
                section(
                    0,
                    l("Клавиша активации", "Activation key"),
                    l(
                        "По умолчанию кнопка колёсика запускает и останавливает нажатия. Щёлкните значок в трее правой кнопкой, чтобы открыть режимы и «Настройки».",
                        "By default, click the middle mouse button to start or stop. Right-click the tray icon for work modes and Settings.",
                    ),
                );
                section(
                    1,
                    l("Состояния", "Status"),
                    l(
                        "Серый — остановлен, зелёный — работает, жёлтый — ожидание приложения, красный — ошибка. В ожидании ввод приостановлен.",
                        "Gray means stopped, green means running, yellow means waiting, and red indicates an error. No input is sent while waiting.",
                    ),
                );
                section(
                    2,
                    l("Обновления", "Updates"),
                    l(
                        "Автопроверка — каждые 30 минут. Установка — при остановленном вводе. После закрытия игры или приложения подождите 30 с. «Установить сейчас» пропускает ожидание. Если ввод активен, подтвердите остановку.",
                        "Automatic checks run every 30 minutes when enabled. Input must stop before installation. After a game or selected app closes, allow 30 s. Install now skips the wait and asks before stopping active input.",
                    ),
                );
            }
        }
        g.wash.set((0, 0.));
        let f = footer;
        self.draw_update_card(g, p, t, f);

        let y = f.support.y;
        g.txt(
            rect(f.card.x, y, f.links[PROFILE].x - f.card.x, 30),
            COPYRIGHT,
            13,
            t.dim,
        );
        for (i, &r) in f.links.iter().enumerate() {
            let item = Link(i);
            if i == NOTES {
                continue;
            }
            if p.keyboard && p.focus == item {
                g.border(r.inset(-2), 5, t.accent, t.soft);
            } else if p.down == Some(item) {
                g.fill(r.inset(-2), 5, t.soft);
            }
            let mut label = r;
            if i == SOURCE {
                // The embedded marks have separate, DPI-aware slots in the icon cache.
                icon(
                    if self.cfg.dark { 6 } else { 5 },
                    r.x - d.x,
                    r.y + 7 - d.y,
                    16,
                );
                label.x += 23;
                label.w -= 23;
            }
            let ink = if p.down == Some(item) { t.fg } else { t.accent };
            g.label(label, link_name(i, en), 13, ink, true, false);
            if p.hover == Some(item) {
                g.fill(
                    rect(label.x, label.y + label.h / 2 + 9, label.w - 2, 1),
                    0,
                    ink,
                );
            }
        }
        let r = f.support;
        let hot = p.active(Support);
        g.border(
            r,
            7,
            if hot || p.support {
                t.accent
            } else {
                t.outline
            },
            if p.support || p.down == Some(Support) {
                t.soft
            } else if hot {
                t.hover
            } else {
                t.card
            },
        );
        let path = |x: i32, y: i32, points: &[(i32, i32)]| {
            for v in points.windows(2) {
                g.stroke(
                    (x + v[0].0, y + v[0].1),
                    (x + v[1].0, y + v[1].1),
                    1.4,
                    t.accent,
                    true,
                );
            }
        };
        path(
            r.x + 10,
            y + 7,
            &[
                (8, 14),
                (2, 8),
                (1, 6),
                (1, 4),
                (3, 2),
                (6, 2),
                (8, 4),
                (10, 2),
                (13, 2),
                (15, 4),
                (15, 6),
                (14, 8),
                (8, 14),
            ],
        );
        g.label(
            rect(r.x + 33, y, r.w - 66, 30),
            support_name(en),
            13,
            t.accent,
            true,
            false,
        );
        let sign = if p.support { -1 } else { 1 };
        path(
            r.x + r.w - 18,
            y + 15,
            &[(-4, -2 * sign), (0, 2 * sign), (4, -2 * sign)],
        );
        if p.support {
            let menu = f.menu();
            g.surface(
                menu,
                renderer::Layer::List,
                self.cfg.dark,
                t.outline,
                t.picker().card,
            );
            g.label(
                rect(menu.x + 18, menu.y + 9, menu.w - 36, 24),
                l("Поддержать проект", "Support the project"),
                12,
                t.dim,
                true,
                false,
            );
            g.fill(rect(menu.x + 8, menu.y + 40, menu.w - 16, 1), 0, t.outline);
        } else if !p.confirm && (p.failed_link.is_some() || p.hover == Some(Link(PROFILE))) {
            let (message, color) = if p.failed_link.is_some() {
                (l("Не удалось открыть ссылку", "Could not open link"), t.red)
            } else {
                (
                    l("Открыть профиль разработчика", "View developer profile"),
                    t.fg,
                )
            };
            let w = g.width(message, 13) + 24;
            let tip = rect(f.links[PROFILE].x, y - 39, w, 32);
            g.surface(
                tip,
                renderer::Layer::Tip,
                self.cfg.dark,
                t.outline,
                t.picker().card,
            );
            g.mid(tip, message, 13, color);
        }
        if p.confirm {
            g.surface(
                at(166, 185, 568, 191),
                renderer::Layer::Prompt,
                self.cfg.dark,
                t.accent,
                t.card,
            );
            g.label(
                at(192, 201, 490, 28),
                l("Установить обновление?", "Install update?"),
                18,
                t.fg,
                true,
                false,
            );
            text(
                192,
                239,
                505,
                l(
                    "HecLoop остановит автоматизацию, сохранит настройки и перезапустится. Запущенные игры останутся открытыми.",
                    "HecLoop will stop automation, save your settings, and restart. Your games will stay open.",
                ),
                15,
                t.fg,
            );
            button(Cancel, l("Отмена", "Cancel"), false);
            button(Install, l("Установить", "Install"), true);
        }
    }
}
pub(super) fn topics(en: bool) -> [&'static str; 6] {
    let l = |r, e| if en { e } else { r };
    [
        l("Быстрый старт", "Quick start"),
        l("Выбор приложения", "Application selection"),
        l("Клавиши и интервалы", "Keys and intervals"),
        l("Профили и строки", "Profiles and rows"),
        l("Имитация человека", "Human simulation"),
        l("Управление и трей", "Controls and tray"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_is_bounded_and_independent() {
        let l = Layout::new(960, 754, 96);
        let mut p = Panel {
            page: 2,
            ..Default::default()
        };
        p.slide(&l, -100);
        assert_eq!(p.ms, 100);
        p.slide(&l, 2000);
        assert_eq!(p.ms, 2000);
        p.hold = true;
        assert!(!p.items().any(|x| x == Slider));
    }
    fn canvas(scale: f32) -> Canvas {
        unsafe {
            let dc = GetDC(null_mut());
            assert!(!dc.is_null());
            let canvas = Canvas::new(dc, 128, 64, scale);
            ReleaseDC(null_mut(), dc);
            canvas.unwrap()
        }
    }

    #[test]
    fn update_states_and_support_exclude_hidden_controls() {
        use hecloop::update::Error::*;
        use updates::State::*;
        let mut u = updates::Updates::new();
        let v = "65535.65535.65535".parse().unwrap();
        let mut motion = Motion::default();
        for dpi in [96, 120, 144, 168, 192] {
            let l = Layout::new(1920, 1500, dpi);
            let g = canvas(l.scale);
            for en in [false, true] {
                let mut p = Panel::default();
                let f = Footer::measure(&g, &l, en);
                p.footer.set(f);
                let r = f.links[NOTES];
                let card = f.card.scaled(l.scale);
                let check = f.check.scaled(l.scale);
                let center = |r: Rect| (2 * r.y + r.h - 2 * card.y - card.h).abs() <= 2;
                assert_eq!(
                    (f.card.w, f.card.h, f.check.w, f.check.h),
                    (856, 82, 216, 38)
                );
                assert!(center(check) && center(f.auto.scaled(l.scale)));
                assert!((2 * check.x + check.w - 2 * card.x - card.w).abs() <= 2);
                assert_eq!(f.auto.x + f.auto.w, f.card.x + f.card.w - 18);
                assert!(f.check.x + f.check.w + 12 <= f.auto.x);
                assert!(f.detail.x + f.detail.w + 12 <= f.check.x);
                assert!(!f.card.overlaps(f.support));
                for step in 0..=8 {
                    let (track, thumb) = renderer::help_switch_pixels(
                        f.card,
                        f.auto.x + f.auto.w,
                        l.scale,
                        step as f32 / 8.,
                    );
                    assert!(center(track) && center(thumb));
                    assert_eq!(thumb.y - track.y, track.y + track.h - thumb.y - thumb.h);
                    assert!(thumb.x > track.x && thumb.x + thumb.w < track.x + track.w);
                }
                for state in [
                    Idle,
                    Checking,
                    Current,
                    Offer(v),
                    Loading(0),
                    Loading(73),
                    Loading(100),
                    Verifying,
                    Pending,
                    Confirm,
                    InputBlocked,
                    Preparing,
                    Installing,
                    Installed,
                    Failed(Offline),
                    Failed(Source),
                    Failed(Rate),
                    Failed(Invalid),
                    Failed(Untrusted),
                    Failed(Signature),
                    Failed(Storage),
                    Failed(Busy),
                    Failed(Rollback),
                    Failed(Cancelled),
                    Idle,
                ] {
                    u.state = state;
                    u.ready = (state == Pending).then_some(install::Ready {
                        version: v,
                        auto: true,
                        package: [0; 32],
                    });
                    u.auto = state != Idle;
                    let note = match state {
                        Idle => String::new(),
                        Current => if en {
                            "You have the latest version."
                        } else {
                            "Установлена последняя версия."
                        }
                        .into(),
                        _ => card_note(&u, en, false),
                    };
                    let label = u.label(en);
                    p.focus = Link(NOTES);
                    p.hover = Some(p.focus);
                    p.down = Some(p.focus);
                    p.sync_update(
                        state,
                        label.clone(),
                        note.clone(),
                        &mut motion,
                        Instant::now(),
                    );
                    assert_eq!(p.notes, state == Idle);
                    assert_eq!(p.hit(&l, r.x + 4, r.y + 10), p.notes.then_some(Link(NOTES)));
                    if !p.notes {
                        assert_eq!(p.focus, Auto);
                        assert_eq!((p.down, p.hover), (None, None));
                    }
                    assert_eq!(Footer::measure(&g, &l, en), f);
                    assert!(f.check.w >= g.text_width(&label, 14, true) + 24, "{label}");
                    assert_eq!(
                        p.hit(&l, f.check.x + 108, f.check.y + 19),
                        (!p.busy).then_some(Update)
                    );
                    assert_eq!(p.hit(&l, f.auto.x + 12, f.auto.y + 19), Some(Auto));
                    assert!(!f.detail.overlaps(f.auto) && !f.detail.overlaps(f.check));
                    for msg in [&note, &card_note(&u, en, true)] {
                        let mut lines = Vec::new();
                        paint::wrap_detail(msg, &mut lines, |s| {
                            paint::fitting_prefix(&g, s, 13, false, f.detail.w - 2)
                        });
                        assert!(lines.len() as i32 * 19 <= f.detail.h, "{dpi} {lines:?}");
                    }
                    p.toggle_support();
                    assert_eq!(p.items().collect::<Vec<_>>(), [Support]);
                    assert_eq!(p.hit(&l, f.check.x + 110, f.check.y + 18), None);
                    assert_eq!(p.hit(&l, f.auto.x + 8, f.auto.y + 8), None);
                    assert_eq!(f.menu().x + f.menu().w, f.support.x + f.support.w);
                    p.toggle_support();
                    assert_eq!(p.focus, Support);
                }
            }
        }
    }
    #[test]
    fn help_hit_targets_and_tab_order() {
        for dpi in [96, 120, 144, 168, 192] {
            for (w, h) in [(960, 700), (1920, 1080), (2800, 1900)] {
                let l = Layout::new(w, h, dpi);
                let g = canvas(l.scale);
                for en in [false, true] {
                    let footer = Footer::measure(&g, &l, en);
                    for (page, menu) in (0..6).flat_map(|p| [(p, true), (p, false)]) {
                        let p = Panel {
                            page,
                            confirm: menu,
                            footer: std::cell::Cell::new(footer),
                            notes: true,
                            failed_link: Some(SOURCE),
                            ..Default::default()
                        };
                        let items: Vec<_> = p.items().collect();
                        for (i, &item) in items.iter().enumerate() {
                            let r = p.bounds(&l, item);
                            let b = r.scaled(l.scale);
                            assert!(b.x >= 0 && b.y >= 0 && b.x + b.w <= w && b.y + b.h <= h);
                            assert_eq!(p.hit(&l, r.x + r.w / 2, r.y + r.h / 2), Some(item));
                            for &other in &items[i + 1..] {
                                assert!(!p.bounds(&l, other).scaled(l.scale).overlaps(b));
                            }
                        }
                        if !menu {
                            let r = p.bounds(&l, Link(0));
                            assert_eq!(items.iter().filter(|i| **i == Link(0)).count(), 1);
                            for x in [r.x + 1, r.x + r.w - 1] {
                                assert_eq!(p.hit(&l, x, r.y + 15), Some(Link(PROFILE)));
                            }
                            let src = footer.links[SOURCE];
                            for dx in [8, 24, src.w - 1] {
                                assert_eq!(p.hit(&l, src.x + dx, src.y + 15), Some(Link(SOURCE)));
                            }
                            assert!(items.ends_with(&[
                                Link(NOTES),
                                Update,
                                Auto,
                                Link(PROFILE),
                                Link(SOURCE),
                                Link(ISSUE),
                                Link(LICENSE),
                                Support,
                                Close
                            ]));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn check_caption_stays_legible_even_when_interrupted() {
        let mut panel = Panel::default();
        let mut motion = Motion::default();
        motion.enabled = true;
        let start = Instant::now();
        let mut previous = 1.;
        for ms in 0..=300 {
            let now = start + Duration::from_millis(ms);
            motion.tick(now, |_| {});
            let (state, label) = if !(1..=105).contains(&ms) {
                (updates::State::Idle, "Check")
            } else {
                (updates::State::Checking, "Checking…")
            };
            panel.sync_update(state, label.into(), String::new(), &mut motion, now);
            let (run, ink) =
                panel
                    .label
                    .sample(motion.value(Part::HelpCard(CardPart::Label), true, now));
            assert!(!run.text.is_empty() && (0.75..=1.).contains(&ink));
            assert!((ink - previous).abs() < 0.02);
            previous = ink;
            if ms == 76 || ms >= 255 {
                assert_eq!(run.text, label);
            }
        }
        assert!(motion.delay(start + Duration::from_millis(300)).is_none());
    }
    #[test]
    fn card_feedback_expires_without_changing_the_updater() {
        use updates::State::*;
        let mut p = Panel::default();
        let mut motion = Motion::default();
        motion.enabled = true;
        let start = Instant::now();
        let mut change = |state, text: &str, ms| {
            let now = start + Duration::from_millis(ms);
            motion.tick(now, |_| {});
            p.sync_update(state, "Check".into(), text.into(), &mut motion, now);
            let (line, opacity) =
                p.status
                    .sample(motion.value(Part::HelpCard(CardPart::Status), true, now));
            (p.notes, line.link, opacity, p.feedback_until.is_some())
        };
        assert_eq!(change(Idle, "", 0), (true, true, 1., false));
        assert_eq!(change(Checking, "Checking…", 10), (false, true, 1., false));
        let halfway = change(Checking, "Checking…", 60);
        assert!(halfway.2 > 0. && halfway.2 < 1.);
        let reversed = change(Current, "Current", 60);
        assert_eq!(halfway.2, reversed.2);
        assert_eq!(change(Current, "Current", 2200), (false, false, 1., true));
        let restored = change(Current, "Current", 2260);
        assert!(restored.0 && restored.1 && restored.2 > 0.);
        assert_eq!(change(Current, "Current", 2450), (true, true, 1., false));
        let err = Failed(hecloop::update::Error::Offline);
        change(err, "Offline", 2500);
        assert_eq!(change(err, "Offline", 7000), (false, false, 1., false));
        assert!(motion.delay(start + Duration::from_secs(7)).is_none());
    }
    #[test]
    fn destinations_are_unique_https_links() {
        assert_eq!(LINKS[PROFILE], "https://github.com/hector-geek");
        assert_eq!(LINKS[SOURCE], "https://github.com/hector-geek/HecLoop");
        for (i, suffix) in [
            (ISSUE, "/issues/new"),
            (NOTES, "/releases"),
            (LICENSE, "/blob/hecloop/LICENSE"),
        ] {
            assert_eq!(LINKS[i], format!("{REPO}{suffix}"));
        }
        for (i, url) in LINKS.iter().enumerate() {
            assert!(url.starts_with("https://github.com/hector-geek"));
            assert!(!LINKS[..i].contains(url));
        }
    }
    #[test]
    fn activation_names() {
        for en in [true, false] {
            for i in 0..=HOT.len() {
                let s = hot_name(i, en);
                assert!(s.chars().count() <= 29 && !s.contains("Button"));
            }
        }
    }
}

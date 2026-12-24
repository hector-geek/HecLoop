use super::*;
use renderer::Canvas;
use theme::Theme;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

use std::time::Instant;
const EXTRA: i32 = 82;
const RIGHT: [i32; 5] = [0, 56, 112, 202, 241];

fn target_hint(en: bool) -> [&'static str; 2] {
    if en {
        [
            "General starts without a target. Your choice",
            "overrides any game inferred from the name.",
        ]
    } else {
        [
            "В новом General нет цели. Ручной выбор",
            "важнее игры, определённой по имени.",
        ]
    }
}
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const LINKS: [&str; 5] = [
    "https://github.com/hector-geek",
    REPO,
    concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/hecloop/LICENSE"),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Item {
    Expand,
    Menu,
    Update,
    Recheck,
    Auto,
    Exit,
    Address,
    Link(usize),
    #[default]
    Close,
}
use Item::*;
#[derive(Default)]
pub struct Panel {
    pub(super) hover: Option<Item>,
    pub(super) down: Option<Item>,
    pub(super) expanded: bool,
    menu: bool,
    pub(super) recheck: bool,
    offset: usize,
    height: i32,
    presence: processes::Presence,
    watch: Option<tray::Watch>,
    pub(super) focus: Item,
    keyboard: bool,
    copied: Option<bool>,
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
    fn growth(&self, l: &Layout) -> i32 {
        let d = l.help();
        let clearance = (10.0 / l.scale).ceil().max(10.) as i32;
        (l.h - d.y - d.h - clearance).clamp(0, self.height)
    }
    fn lift(&self, l: &Layout) -> i32 {
        self.height - self.growth(l)
    }
    fn visible_rows(&self, l: &Layout) -> usize {
        if self.lift(l) > 2 { 3 } else { 4 }
    }
    fn items(&self) -> impl Iterator<Item = Item> {
        let main = [
            Expand,
            Menu,
            Recheck,
            Update,
            Auto,
            Link(0),
            Link(4),
            Address,
            Close,
            Exit,
        ];
        main.into_iter()
            .filter(|i| {
                !self.menu
                    && match i {
                        Recheck => self.recheck,
                        Address => self.failed_link.is_some(),
                        _ => true,
                    }
            })
            .chain((1..=if self.menu { 3 } else { 0 }).map(Link))
    }
    fn bounds(&self, l: &Layout, item: Item) -> Rect {
        let d = l.help();
        let growth = self.growth(l);
        let at = |x, y, w, h| rect(d.x + x, d.y + y + growth, w, h);
        let button = |mut r: Rect| {
            r.y += growth;
            r
        };
        match item {
            Expand => at(22, 383 - self.height, 856, 40),
            Exit => at(842, 10 - growth, 36, 36),
            Menu => at(22, 462, 112, 29),
            Update => button(l.help_buttons()[0]),
            Recheck => at(150, 448, 141, 34),
            Close => button(l.help_buttons()[1]),
            Auto => at(587, 438, 289, 50),
            Link(0) => at(80, 532, 131, 32),
            Link(4) => at(224, 532, 126, 32),
            Link(i) => at(22, 343 + 36 * (i as i32 - 1), 260, 36),
            Address => at(609, 531, 145, 36),
        }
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
        let mut r = self.layout.help().inset(-6);
        r.h += EXTRA;
        self.damage(r);
    }
    pub fn end_help(&mut self) {
        self.info = None;
        self.updates.cancel_confirmation();
    }
    pub(super) fn settle_details(&mut self) {
        if let Some(p) = &mut self.info {
            p.height = if p.expanded { EXTRA } else { 0 };
        }
    }
    pub(super) fn sample_details(&mut self, now: Instant) {
        if let Some(p) = &mut self.info {
            let next =
                (EXTRA as f32 * self.motion.value(Part::Details, p.expanded, now)).round() as i32;
            if next != p.height {
                p.height = next;
                let mut area = self.layout.help().inset(-6);
                // Reduced vertical space changes the number and spacing of rows.
                let top = if self.layout.h < self.layout.help().h + 2 * (EXTRA + 10) {
                    65
                } else {
                    365
                };
                area.y += top;
                area.h += EXTRA - top;
                self.damage(area);
            }
        }
    }
    pub fn show_help(&mut self) {
        self.reset_motion();
        if self.info.is_none() {
            self.info = Some(Panel {
                focus: Expand,
                recheck: self.updates.ready.is_some(),
                keyboard: self.keyboard,
                ..Default::default()
            });
            self.transition(Part::Help, true, 180);
        }
        self.hover = None;
        self.down = None;
    }
    pub fn observe_help(&mut self) {
        if let Some(p) = &mut self.info
            && p.watch.is_some()
        {
            let presence = processes::Presence::detect(
                &self.cfg.active().target,
                &self.pins[self.cfg.current],
            );
            if p.presence != presence {
                p.presence = presence;
                self.help_damage();
            }
        }
    }
    pub fn refresh_help(&self) {
        if self.info.is_some() {
            self.help_damage();
        }
    }
    fn help_action(&mut self, item: Item) {
        let Some(p) = self.info.as_mut() else {
            return;
        };
        p.copied = None;
        match item {
            Close | Exit => {
                self.end_help();
                self.redraw();
                return;
            }
            Expand => {
                p.expanded = !p.expanded;
                p.offset = 0;
                p.watch = if p.expanded
                    && matches!(
                        self.cfg.active().target,
                        Binding::Poe | Binding::Diablo | Binding::Manual(_)
                    ) {
                    Some(tray::Watch::new(self.h))
                } else {
                    None
                };
                if self.motion.enabled {
                    self.motion
                        .animate(Part::Details, p.expanded, 180, Instant::now());
                } else {
                    p.height = if p.expanded { EXTRA } else { 0 };
                }
                if p.expanded {
                    p.presence = processes::Presence::detect(
                        &self.cfg.active().target,
                        &self.pins[self.cfg.current],
                    );
                }
                p.hover = None;
                self.schedule_motion();
            }
            Menu => {
                p.menu = true;
                p.focus = Link(1);
                p.hover = None;
            }
            Address => {
                if let Some(i) = p.failed_link {
                    p.copied = Some(copy_text(self.h, LINKS[i]));
                    p.failed_link = None;
                    p.focus = Menu;
                }
            }
            Update => self.check_or_install(),
            Recheck => self.recheck(),
            Auto => self.change_auto(),
            Link(i) => {
                if p.menu {
                    p.menu = false;
                    p.focus = Menu;
                    p.hover = None;
                }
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
        self.help_damage();
    }
    pub fn help_key(&mut self, k: u16) {
        let Some(p) = &mut self.info else {
            return;
        };
        let item = p.focus;
        p.keyboard = true;
        p.hover = None;
        match k {
            VK_ESCAPE if self.updates.state == updates::State::Confirm => {
                self.updates.cancel_confirmation();
            }
            VK_ESCAPE if p.menu => {
                p.menu = false;
                p.focus = Menu;
            }
            VK_ESCAPE => self.help_action(Close),
            VK_PRIOR | VK_NEXT if !p.menu => {
                self.help_scroll(if k == VK_PRIOR { -198 } else { 198 })
            }
            VK_UP | VK_DOWN if !p.menu => self.help_scroll(if k == VK_UP { -66 } else { 66 }),
            VK_TAB | VK_DOWN | VK_UP => {
                let i = p.items().position(|v| v == item).unwrap_or(0);
                let n = p.items().count();
                let next =
                    if k == VK_UP || (k == VK_TAB && unsafe { GetKeyState(VK_SHIFT as i32) } < 0) {
                        (i + n - 1) % n
                    } else {
                        (i + 1) % n
                    };
                let focus = p.items().nth(next).unwrap_or(Close);
                p.focus = focus;
            }
            VK_RETURN | VK_SPACE => self.help_action(item),
            _ => return,
        }
        self.help_damage();
    }
    pub fn help_scroll(&mut self, amount: i32) {
        if let Some(p) = &mut self.info
            && p.expanded
            && !p.menu
        {
            let next = (p.offset as i32 + amount.signum())
                .clamp(0, 4 - p.visible_rows(&self.layout) as i32) as usize;
            if next != p.offset {
                p.offset = next;
                p.hover = None;
                p.down = None;
                self.help_damage();
            }
        }
    }
    pub fn help_link_at(&self, x: i32, y: i32) -> bool {
        self.info
            .as_ref()
            .is_some_and(|p| matches!(p.hit(&self.layout, x, y), Some(Link(_))))
    }
    pub fn help_motion(&mut self, x: i32, y: i32) {
        let Some(p) = &mut self.info else {
            return;
        };
        let hit = p.hit(&self.layout, x, y);
        if p.hover != hit || p.keyboard {
            let old = p.hover;
            let focus = p.keyboard.then_some(p.focus);
            p.keyboard = false;
            p.hover = hit;
            let Some(p) = &self.info else { return };
            for item in [old, focus, hit].into_iter().flatten() {
                let mut r = p.bounds(&self.layout, item);
                if matches!(item, Link(0) | Link(4)) {
                    r.x = self.layout.help().x + 24;
                    r.w = 580;
                    r.h = 48
                }
                self.damage(r.inset(-2));
            }
        }
    }
    pub fn help_press(&mut self, x: i32, y: i32) {
        self.help_motion(x, y);
        if let Some(p) = &mut self.info
            && p.menu
            && p.hover.is_none()
        {
            p.menu = false;
            p.focus = Menu;
            self.help_damage();
            return;
        }
        if let Some(p) = &mut self.info
            && let Some(item) = p.hover
        {
            p.down = Some(item);
            p.focus = item;
            unsafe {
                SetCapture(self.h);
            }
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
fn advice(
    profile: &Profile,
    en: bool,
    running: bool,
    waiting: bool,
    presence: processes::Presence,
) -> String {
    use processes::Presence::*;
    let l = |ru: &'static str, english: &'static str| if en { english } else { ru };
    if let Err(issue) = profile.assignments() {
        if let Issue::UnsupportedAction(i) = issue {
            let name = Catalog::Action.name(profile.rows[i].key, en);
            return if en {
                format!(
                    "Row {} ({name}) is unsupported. Replace the key or disable the row.",
                    i + 1
                )
            } else {
                format!(
                    "Строка {} ({name}) не поддерживается. Замените клавишу или отключите строку.",
                    i + 1
                )
            };
        }
        return language::issue(issue, en).into();
    }
    if !profile.rows.iter().any(|r| r.on) {
        return l(
            "Включите хотя бы одну строку и назначьте клавишу.",
            "Enable at least one row and choose a key.",
        )
        .into();
    }
    let target = &profile.target;
    if *target == Binding::Unselected {
        return language::issue(Issue::NoTarget, en).into();
    }
    if !running {
        if matches!(profile.hot, WHEEL_UP | WHEEL_DOWN) {
            return l("Прокрутите колесо в выбранном направлении вне HecLoop. Прокрутку также может получить активное окно.",
            "Scroll in the selected direction outside HecLoop. The active app may also receive the scroll.").into();
        }
        let hot = hot_name(profile.hot, en);
        return if en {
            format!("Stopped. Close Help and click Start or use your shortcut ({hot}).")
        } else {
            format!("Закройте справку. Для запуска нажмите «Старт» или «{hot}».")
        };
    }
    if *target != Binding::Everywhere {
        let name = match presence {
            Minimized(n) | Background(n) | Foreground(n) if !n.is_empty() => n,
            _ => match target {
                Binding::Diablo => "Diablo",
                Binding::Poe => "Path of Exile",
                Binding::Manual(n) if n.len() <= 42 && !n.is_empty() => n,
                _ => l("выбранное приложение", "the selected app"),
            },
        };
        match presence {
            Exited => return l("Приложение закрыто. Запустите его снова и проверьте выбор окна.", "The selected app closed. Restart it and check your window selection.").into(),
            Missing if matches!(target, Binding::Manual(_)) => return l("Проверьте, открыто ли нужное окно. Если запущено несколько копий, выберите окно снова.", "Check that the target window is open. If several copies are running, select the window again.").into(),
            Missing => return if en {format!("No matching window found. Start {name} or check the selected mode.")} else {format!("Подходящее окно не найдено. Запустите {name} или проверьте выбранный режим.")},
            Minimized(_) => return if en {format!("Restore {name} to resume input.")} else {format!("Разверните {name}, чтобы продолжить работу.")},
            Background(_) => return if en {format!("Help may have focus. Switch back to {name}.")} else {format!("Фокус может быть у справки. Переключитесь на {name}.")},
            Foreground(_) if waiting => return l("Проверьте выбор окна и права Windows у обеих программ.", "Check the window selection and both apps’ Windows permissions.").into(),
            Foreground(_) => {}
        }
    }
    l(
        "Кликер работает. Проверьте назначенные клавиши, интервалы и права Windows.",
        "Automation is running. Check the assigned keys, intervals and Windows permissions.",
    )
    .into()
}

impl App {
    pub fn draw_help(&self, g: &Canvas, p: &Panel, t: &Theme) {
        let mut d = self.layout.help();
        let growth = p.growth(&self.layout);
        d.h += growth;
        if !g.visible(d.inset(-6)) {
            return;
        }
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        let l = |r: &'static str, e: &'static str| self.l(r, e);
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
        g.fill(
            d.inset(-6),
            18,
            if self.cfg.dark { 0x0a0b10 } else { 0xc8ced8 },
        );
        let open = self.motion.value(Part::Help, true, Instant::now());
        g.border(
            d,
            14,
            paint::blend(t.accent, t.outline, open),
            paint::blend(t.soft, t.card, open),
        );
        glyph(g, d.x + 26, d.y + 19, 8, t);
        g.label(
            at(60, 9, 305, 39),
            l("Справка", "Help"),
            22,
            t.fg,
            true,
            false,
        );
        if p.active(Exit) {
            g.border(bounds(Exit), 7, t.accent, t.hover);
        }
        for dir in [-1, 1] {
            g.line(
                (d.x + 854, d.y + 28 - 6 * dir),
                (d.x + 866, d.y + 28 + 6 * dir),
                2,
                t.fg,
            );
        }
        g.fill(at(24, 55, 852, 1), 0, t.edge);
        let profile = self.cfg.active();
        let hot = hot_name(profile.hot, self.cfg.en);
        let (start, stop) = if !Catalog::Activation.supports(profile.hot) {
            (
                l(
                    "Старая клавиша не поддерживается.",
                    "Your previous shortcut is unsupported.",
                )
                .to_owned(),
                l(
                    "Выберите новую клавишу активации.",
                    "Choose another activation key.",
                ),
            )
        } else if !self.hot.available() {
            (
                l(
                    "Клавиша активации недоступна.",
                    "The activation key is unavailable.",
                )
                .to_owned(),
                l("Выберите другую клавишу.", "Choose another key."),
            )
        } else if matches!(profile.hot, WHEEL_UP | WHEEL_DOWN) {
            let first = if self.cfg.en {
                format!("{hot} outside HecLoop to start or stop.")
            } else {
                format!("{hot} вне HecLoop — запуск и остановка.")
            };
            (
                first,
                l(
                    "Непрерывная прокрутка — один жест.",
                    "Continuous scrolling counts as one gesture.",
                ),
            )
        } else {
            let first = if self.cfg.en {
                format!("Click Start or use the shortcut ({hot}).")
            } else {
                format!("«Старт» или «{hot}».")
            };
            (
                first,
                l(
                    "Нажмите ещё раз или выберите «Стоп».",
                    "Use the same shortcut again or click Stop.",
                ),
            )
        };
        let [mode, priority] = target_hint(self.cfg.en);
        let rows = [
            (
                l("Выбор приложения", "Choose an application"),
                l(
                    "Выберите окно или игру. Без фокуса — пауза.",
                    "Choose a window or game. Losing focus pauses",
                ),
                l(
                    "Для нажатий в любом активном окне вручную",
                    "input. To target any active window, turn on",
                ),
                l("включите «Работать везде».", "Work everywhere manually."),
                "",
            ),
            (
                l("Клавиши и интервалы", "Keys and intervals"),
                l(
                    "Включите строку. Ищите по категории или имени.",
                    "Pick a category or search by name. Enable a row.",
                ),
                l(
                    "500 мс = 0,5 с. Удержание — до остановки",
                    "500 ms = 0.5 s. Hold keeps a key down until",
                ),
                l(
                    "или потери фокуса цели, без повторов.",
                    "you stop or the target loses focus. No repeats.",
                ),
                "",
            ),
            (
                l("Строки профиля", "Profile rows"),
                l(
                    "Сохраняется 1–15 строк. До 5 — компактный вид.",
                    "Save 1–15 rows. Up to 5 use the compact layout.",
                ),
                l(
                    "Плюс добавляет, минус убирает последнюю.",
                    "Plus adds a row. Minus removes the last row.",
                ),
                l(
                    "Корзина удаляет строку. Номера обновятся.",
                    "Use the bin on a row to delete it and renumber.",
                ),
                "",
            ),
            (
                l("Запуск и остановка", "Start and stop"),
                start.as_str(),
                stop,
                "",
                "",
            ),
            (
                l("Профили", "Profiles"),
                l(
                    "9 строк выключены. Клавиши 1–5, Q, пробел,",
                    "9 rows start off. Keys 1–5, Q, Space and both",
                ),
                l(
                    "левая и правая кнопки мыши. Меню профиля «…».",
                    "mouse buttons. Use … to manage profiles.",
                ),
                "",
                "",
            ),
            (l("Режим работы", "Target mode"), mode, priority, "", ""),
            (
                language::setting(LOW_LOAD_SETTING, self.cfg.en),
                l(
                    "Лист в настройках и трее. Для PoE обязателен.",
                    "Leaf in settings and tray. Required for PoE targets.",
                ),
                l(
                    "Повторы ±15%, от 500 мс. Между клавишами ≥30 мс.",
                    "Repeats ±15%, min 500 ms. Keys are ≥30 ms apart.",
                ),
                l(
                    "Смените цель PoE, чтобы вернуть свой выбор.",
                    "Leave the PoE target to restore your preference.",
                ),
                l(
                    "При нагрузке возможны задержки и пропуски.",
                    "Heavy load may delay or skip repeats.",
                ),
            ),
            (
                l("Системный трей", "System tray"),
                l(
                    "Правый клик по значку HecLoop открывает меню.",
                    "Right-click the HecLoop icon for quick controls.",
                ),
                "",
                "",
                "",
            ),
            (l("Индикаторы строк", "Row indicators"), "", "", "", ""),
        ];
        let shift = p.lift(&self.layout);
        let count = p.visible_rows(&self.layout);
        let first = p.offset.min(4 - count);
        let step = (289 - shift) / count as i32;
        for (col, title) in [
            l("Как начать", "Getting started"),
            l("Режимы и настройки", "Modes and settings"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 26 + col as i32 * 447;
            g.label(at(x, 62, 390, 26), title, 17, t.fg, true, false);
            // The compact right column has one extra row. Both columns
            // share one scroll position when troubleshooting is expanded.
            for (row, right_y) in RIGHT.iter().enumerate().skip(first).take(count + col) {
                let i = 4 * col + row;
                let y = 94
                    + if col == 0 {
                        (row - first) as i32 * step
                    } else {
                        right_y - RIGHT[first]
                    };
                let (name, a, b, c, e) = rows[i];
                if i == 6 {
                    paint::leaf(g, d.x + x + 10, d.y + y + 11, t.accent)
                } else {
                    glyph(g, d.x + x, d.y + y + 2, i - usize::from(i > 6), t);
                }
                g.label(at(x + 32, y, 365, 22), name, 15, t.fg, true, false);
                if i == 8 {
                    for (j, (c, text)) in [
                        (
                            if self.cfg.dark { 0x596477 } else { 0xa6aebc },
                            l("Выкл.", "Off"),
                        ),
                        (0x26b680, l("Повтор", "Repeat")),
                        (0x528ffc, l("Удержание", "Hold")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let x = x + 32 + 106 * j as i32;
                        g.fill(at(x, y + 30, 10, 10), 5, c);
                        g.txt(at(x + 17, y + 22, 95, 24), text, 14, t.fg);
                    }
                } else {
                    for (line, text) in [a, b, c, e]
                        .into_iter()
                        .take_while(|s| !s.is_empty())
                        .enumerate()
                    {
                        let spacing = if col == 0 { 16 } else { 17 };
                        g.txt(
                            at(x + 32, y + 22 + line as i32 * spacing, 374, spacing),
                            text,
                            14,
                            t.dim,
                        );
                    }
                }
            }
        }
        g.fill(at(449, 68, 1, 303 - shift), 0, t.edge);
        if count < 4 {
            let h = 282 - shift;
            g.fill(at(886, 93, 3, h), 2, t.edge);
            g.fill(at(886, 93 + (h / 4) * first as i32, 3, h * 3 / 4), 2, t.dim);
        }
        let y = 383 - shift;
        let header = bounds(Expand);
        let accent = if self.cfg.dark { 0x203049 } else { 0xe9f1ff };
        let accent = paint::blend(t.card, accent, p.height as f32 / EXTRA as f32);
        let hover = p.active(Expand);
        let frame = at(22, y, 856, 40 + p.height);
        g.border(
            frame,
            10,
            if hover || p.height > 0 {
                t.accent
            } else {
                t.outline
            },
            if p.height > 0 { accent } else { t.card },
        );
        if hover {
            g.fill(header.inset(2), 8, t.soft);
        }
        g.border(
            at(36, y + 10, 20, 20),
            10,
            t.accent,
            if hover {
                t.soft
            } else if p.height > 0 {
                accent
            } else {
                t.card
            },
        );
        g.mid(at(36, y + 9, 20, 21), "?", 14, t.accent);
        g.label(
            at(66, y, 736, 40),
            l("Почему нет нажатий?", "Why isn’t input working?"),
            15,
            t.accent,
            true,
            false,
        );
        let angle = std::f32::consts::PI * p.height as f32 / EXTRA as f32;
        let (sine, cos) = angle.sin_cos();
        let rotated = |u: f32, v: f32| {
            (
                d.x + 852 + (u * cos - v * sine).round() as i32,
                d.y + y + 20 + (u * sine + v * cos).round() as i32,
            )
        };
        for dx in [-6., 6.] {
            g.line(rotated(dx, -3.), rotated(0., 3.), 2, t.accent);
        }
        if p.height >= 28 {
            g.label(
                at(36, y + 39, 828, 24),
                &match self.state {
                    4 => l(
                        "Ввод заблокирован. Windows не приняла несколько попыток ввода.",
                        "Input blocked. Windows rejected several input attempts.",
                    )
                    .into(),
                    5 => l(
                        "Не удалось отпустить клавишу или кнопку. Повторяем попытку.",
                        "Could not release a key or button. Retrying.",
                    )
                    .into(),
                    _ if Catalog::Activation.supports(profile.hot) && !self.hot.available() => {
                        language::issue(Issue::Unavailable, self.cfg.en).into()
                    }
                    _ => advice(
                        profile,
                        self.cfg.en,
                        self.running,
                        self.state == 2,
                        p.presence,
                    ),
                },
                15,
                t.fg,
                true,
                false,
            );
        }
        if p.height >= 73 {
            for (j, (title, body)) in [
                (
                    l("Остановлен", "Stopped"),
                    l("Нажатия выключены", "No input is sent"),
                ),
                (
                    l("Работает", "Running"),
                    l("Действия выполняются", "Actions are running"),
                ),
                (
                    l("Ожидание окна", "Waiting for window"),
                    l("Нужен фокус цели", "Target needs focus"),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 36 + 277 * j as i32;
                if !p.menu || j != 0 {
                    icon(j + 2, x, y + 73, 32);
                }
                g.label(at(x + 42, y + 67, 225, 22), title, 14, t.fg, true, false);
                g.txt(at(x + 42, y + 88, 225, 21), body, 14, t.dim);
            }
        }
        // The update and attribution bars stay outside the scrollable area.
        let d = rect(d.x, d.y + growth, d.w, d.h);
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        g.fill(at(14, 430, 872, 85), 10, t.field);
        g.label(
            at(27, 435, 260, 27),
            &format!("{NAME} v{VERSION}"),
            15,
            t.fg,
            true,
            false,
        );
        button(Menu, "GitHub", false);
        for i in [-1, 1] {
            g.line(
                (d.x + 119 + i * 4, d.y + 475),
                (d.x + 119, d.y + 479),
                2,
                t.dim,
            );
        }
        if p.recheck {
            button(Recheck, l("Проверить ещё", "Check again"), false);
        }
        button(Update, &self.updates.label(self.cfg.en), true);
        if p.active(Auto) {
            g.border(bounds(Auto), 7, t.accent, t.hover);
        }
        g.border(
            at(599, 444, 19, 19),
            4,
            if self.updates.auto { 0x3064cc } else { t.dim },
            if self.updates.auto { 0x3064cc } else { t.card },
        );
        if self.updates.auto {
            g.line((d.x + 603, d.y + 453), (d.x + 607, d.y + 457), 2, 0xffffff);
            g.line((d.x + 607, d.y + 457), (d.x + 614, d.y + 449), 2, 0xffffff);
        }
        g.label(
            at(628, 439, 248, 26),
            l("Автообновление", "Automatic updates"),
            14,
            t.fg,
            true,
            false,
        );
        g.txt(
            at(628, 464, 248, 22),
            if self.updates.timer_failed {
                l(
                    "Сбой таймера. Включите заново.",
                    "Timer failed. Re-enable updates.",
                )
            } else {
                l("Проверка каждые 30 минут", "Check every 30 minutes")
            },
            13,
            t.dim,
        );
        let note = self.updates.note(self.cfg.en, self.running);
        g.mid(
            at(20, 490, 860, 23),
            &note,
            13,
            if matches!(self.updates.state, updates::State::Failed(_)) {
                t.red
            } else {
                t.dim
            },
        );
        g.txt(at(27, 532, 53, 32), "© 2026", 14, t.dim);
        let active = p.active(Link(0));
        if active {
            g.border(bounds(Link(0)), 6, t.accent, t.hover);
            g.fill(at(86, 559, 82, 1), 0, t.accent);
        }
        g.label(at(86, 532, 95, 32), AUTHOR, 14, t.accent, true, false);
        icon(if self.cfg.dark { 6 } else { 5 }, 183, 539 + growth, 18);
        if p.active(Link(4)) {
            g.border(bounds(Link(4)), 6, t.accent, t.hover);
        }
        g.mid(
            bounds(Link(4)),
            l("Лицензия MIT", "MIT License"),
            14,
            t.accent,
        );
        if p.failed_link.is_some() {
            button(Address, l("Копировать URL", "Copy URL"), false);
        }
        button(Close, l("Закрыть", "Close"), false);
        let hint = if p.failed_link.is_some() {
            l(
                "Не удалось открыть ссылку. Скопируйте адрес.",
                "Could not open the link. Copy the address.",
            )
        } else if active {
            l(
                "Открыть профиль Hector Geek на GitHub",
                "View Hector Geek’s GitHub profile",
            )
        } else if let Some(ok) = p.copied {
            if ok {
                l("Скопировано", "Copied")
            } else {
                l("Не удалось скопировать", "Copy failed")
            }
        } else {
            ""
        };
        g.txt(at(27, 560, 566, 21), hint, 13, t.accent);
        if p.menu {
            g.border(at(16, 337, 272, 120), 9, t.outline, t.card);
            for (j, name) in [
                l("Репозиторий GitHub", "GitHub Repository"),
                l("История изменений", "Release Notes"),
                l("Сообщить об ошибке", "Report an Issue"),
            ]
            .into_iter()
            .enumerate()
            {
                let i = Link(j + 1);
                let r = bounds(i);
                if p.active(i) {
                    g.fill(r, 5, t.soft);
                }
                g.txt(r.inset(6), name, 14, t.fg);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn target_hint_fits_before_low_load_mode() {
        for en in [true, false] {
            let hint = target_hint(en);
            assert!(
                hint.iter()
                    .all(|line| !line.is_empty() && line.chars().count() <= 46)
            );
            assert!(RIGHT[1] + 22 + 17 * hint.len() as i32 <= RIGHT[2]);
        }
    }
    #[test]
    fn help_hit_targets_and_tab_order() {
        for dpi in [96, 120, 144, 168, 192] {
            for (w, h) in [(960, 700), (1920, 1080), (2800, 1900)] {
                let l = Layout::new(w, h, dpi);
                for offset in 0..=1 {
                    for menu in [false, true] {
                        let p = Panel {
                            menu,
                            offset,
                            expanded: true,
                            height: EXTRA,
                            failed_link: Some(1),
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
                            for x in [r.x + 40, r.x + 112] {
                                assert_eq!(p.hit(&l, x, r.y + 15), Some(Link(0)));
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn disclosure_keeps_header_and_footer_in_view() {
        for h in (700..=1200).step_by(4) {
            let layout = Layout::new(1080, h, 96);
            let frame = layout.help();
            for height in (0..=EXTRA).step_by(2) {
                let panel = Panel {
                    height,
                    expanded: true,
                    ..Default::default()
                };
                let header = panel.bounds(&layout, Expand);
                let bottom = header.y + header.h + height;
                assert_eq!(panel.bounds(&layout, Exit).y, frame.y + 10);
                assert!(bottom < panel.bounds(&layout, Update).y);
                let end = frame.y + frame.h + panel.growth(&layout);
                assert!(end <= layout.h - 10);
                assert!((end as f32 * layout.scale).round() as i32 <= h - 10);
                let spacing = (289 - panel.lift(&layout)) / panel.visible_rows(&layout) as i32;
                assert!(spacing >= 65);
                assert_eq!(
                    panel.hit(&layout, header.x + header.w - 2, header.y + 12),
                    Some(Expand)
                );
            }
        }
    }
    #[test]
    fn destinations_are_unique_https_links() {
        for (i, url) in LINKS.iter().enumerate() {
            assert!(url.starts_with("https://github.com/hector-geek"));
            assert!(!LINKS[..i].contains(url));
        }
    }
    #[test]
    fn assistance_tracks_shortcut_target_and_focus() {
        use processes::Presence::*;
        let mut p = Profile::new("Example");
        for r in &mut p.rows {
            r.on = false;
        }
        p.target = Binding::Unselected;
        assert!(advice(&p, true, false, false, Missing).contains("at least one"));
        p.rows[0].on = true;
        assert!(advice(&p, false, false, false, Missing).contains("Выберите окно"));
        p.target = Binding::Poe;
        p.hot = 0;
        assert!(advice(&p, true, false, false, Missing).contains("F1"));
        p.hot = HOT.iter().position(|k| k.1 == 4).unwrap();
        assert!(advice(&p, false, false, false, Missing).contains("Средняя кнопка мыши"));
        assert!(advice(&p, true, true, true, Missing).contains("Path of Exile"));
        assert!(advice(&p, true, true, true, Minimized("PoE")).contains("Restore PoE"));
        assert!(advice(&p, true, true, true, Background("PoE")).contains("back to PoE"));
        p.target = Binding::Manual("Editor.exe".into());
        assert!(advice(&p, false, true, true, Background("")).contains("Editor.exe"));
        assert!(advice(&p, true, true, true, Exited).contains("Restart"));
        p.target = Binding::Everywhere;
        assert!(advice(&p, true, true, false, Missing).contains("intervals"));
    }
    #[test]
    fn disclosure_has_no_invisible_actions() {
        let l = Layout::new(1080, 754, 96);
        for height in [0, EXTRA] {
            let p = Panel {
                height,
                expanded: height > 0,
                ..Default::default()
            };
            assert_eq!(
                p.items().collect::<Vec<_>>(),
                [Expand, Menu, Update, Auto, Link(0), Link(4), Close, Exit]
            );
            if height > 0 {
                let r = p.bounds(&l, Expand);
                for x in [465, 710] {
                    assert_eq!(p.hit(&l, r.x + x, r.y + 90), None);
                }
            }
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

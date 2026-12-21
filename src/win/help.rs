use super::*;
use renderer::Canvas;
use theme::Theme;
use windows_sys::Win32::{System::SystemInformation::*, UI::Shell::ShellExecuteW};

use std::time::Instant;
const EXTRA: i32 = 142;
pub(super) const ANIMATION: usize = 9;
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
    Auto,
    Exit,
    Address,
    Link(usize),
    Copy,
    Refresh,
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
    offset: usize,
    height: i32,
    animation: Option<(Instant, i32)>,
    presence: processes::Presence,
    watch: Option<tray::Watch>,
    pub(super) focus: Item,
    keyboard: bool,
    copied: Option<bool>,
    failed_link: Option<usize>,
    snapshot: diagnostics::Snapshot,
    windows: String,
}
fn system_version() -> String {
    unsafe {
        let mut info: OSVERSIONINFOW = zeroed();
        info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        let mut system: SYSTEM_INFO = zeroed();
        GetNativeSystemInfo(&mut system);
        let arch = match system.Anonymous.Anonymous.wProcessorArchitecture {
            PROCESSOR_ARCHITECTURE_ARM64 => "ARM64",
            PROCESSOR_ARCHITECTURE_AMD64 => "x64",
            _ => "Windows",
        };
        if GetVersionExW(&mut info) == 0 {
            return arch.into();
        }
        let major = if info.dwMajorVersion == 10 && info.dwBuildNumber >= 22000 {
            11
        } else {
            info.dwMajorVersion
        };
        format!("{major} · {} · {arch}", info.dwBuildNumber)
    }
}
impl Panel {
    fn growth(&self, l: &Layout) -> i32 {
        let d = l.help();
        (l.h - d.y - d.h - 10).clamp(0, self.height)
    }
    fn lift(&self, l: &Layout) -> i32 {
        self.height - self.growth(l)
    }
    fn visible_rows(&self, l: &Layout) -> usize {
        if self.lift(l) > 25 { 3 } else { 4 }
    }
    fn items(&self) -> impl Iterator<Item = Item> {
        let main = [
            Expand,
            Copy,
            Refresh,
            Menu,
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
                        Copy | Refresh => self.expanded && self.height == EXTRA,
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
            Close => button(l.help_buttons()[1]),
            Auto => at(587, 438, 289, 50),
            Copy => at(604, 375, 260, 36),
            Refresh => at(450, 375, 140, 36),
            Link(0) => at(146, 532, 131, 32),
            Link(4) => at(470, 532, 126, 32),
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
        unsafe {
            KillTimer(self.h, ANIMATION);
        }
        self.info = None;
    }
    pub fn animate_help(&mut self) {
        let Some(p) = self.info.as_mut() else {
            unsafe {
                KillTimer(self.h, ANIMATION);
            }
            return;
        };
        let Some((start, from)) = p.animation else {
            return;
        };
        let target = if p.expanded { EXTRA } else { 0 };
        let t = (start.elapsed().as_secs_f32() / 0.175).min(1.);
        p.height = from + ((target - from) as f32 * t * t * (3. - 2. * t)).round() as i32;
        if t >= 1. {
            unsafe {
                KillTimer(self.h, ANIMATION);
            }
            p.animation = None;
        }
        self.help_damage();
    }
    pub fn show_help(&mut self) {
        if self.info.is_none() {
            self.info = Some(Panel {
                snapshot: self.worker.stats.snapshot(),
                windows: system_version(),
                focus: Expand,
                keyboard: self.keyboard,
                ..Default::default()
            });
        }
        self.hover = None;
        self.down = None;
    }
    pub fn observe_help(&mut self) {
        if let Some(p) = &mut self.info
            && p.watch.is_some()
        {
            let presence = processes::Presence::detect(&self.cfg.active().target);
            if p.presence != presence {
                p.presence = presence;
                self.help_damage();
            }
        }
    }
    pub fn refresh_help(&mut self) {
        if let Some(p) = &mut self.info {
            p.snapshot = self.worker.stats.snapshot();
            p.copied = None;
            self.help_damage();
        }
    }
    fn diagnostic_rows(&self, p: &Panel, direct: bool) -> [(&'static str, String); 15] {
        let s = p.snapshot;
        let dpi = unsafe { GetDpiForWindow(self.h) }.max(96);
        let l = |ru: &'static str, en: &'static str| self.l(ru, en);
        let target = if self.cfg.active().target == Binding::Unselected {
            l("Нет выбора", "No selection")
        } else {
            match p.presence {
                processes::Presence::Missing => l("Не найдено", "Not found"),
                processes::Presence::Foreground(_) => l("В фокусе", "In foreground"),
                processes::Presence::Background(_) => l("В фоне", "In background"),
            }
        };
        [
            (l("Версия", "Version"), format!("{VERSION} · x64")),
            ("Windows", p.windows.clone()),
            (
                l("Масштаб", "Scale"),
                format!("{dpi} DPI · {:.0} %", self.layout.scale * 100.),
            ),
            (
                l("Графика", "Graphics"),
                if direct {
                    "Direct2D + DirectWrite"
                } else {
                    "GDI"
                }
                .into(),
            ),
            (
                l("Ввод", "Input"),
                format!("{} + SendInput", self.hot.method(self.cfg.en)),
            ),
            (l("Таймер", "Timer"), s.timer(self.cfg.en)),
            (
                l("Обновления", "Updates"),
                if self.updates.auto {
                    l("Автоматически", "Automatic")
                } else {
                    l("По запросу", "On demand")
                }
                .into(),
            ),
            (l("Движок", "Engine"), self.status().into()),
            (
                l("Целевое окно", "Target window"),
                if self.cfg.active().target == Binding::Everywhere {
                    l("Все приложения", "All applications")
                } else {
                    target
                }
                .into(),
            ),
            (
                l("Включено", "Enabled actions"),
                format!(
                    "{} / 10",
                    self.cfg.active().rows.iter().filter(|r| r.on).count()
                ),
            ),
            (l("Циклы", "Cycles"), s.wakes.to_string()),
            (l("Нажатия", "Presses"), s.sent.to_string()),
            (l("Ошибки", "Errors"), s.errors.to_string()),
            (l("Последняя ошибка", "Last error"), s.error(self.cfg.en)),
            (
                l("Выбор цели", "Target mode"),
                match self.cfg.active().target {
                    Binding::Unselected => l("Нет выбора", "No selection"),
                    Binding::Everywhere => language::setting(0, self.cfg.en),
                    Binding::Diablo => "Diablo",
                    Binding::Poe => "Path of Exile",
                    Binding::Manual(_) => l("Вручную", "Manual"),
                }
                .into(),
            ),
        ]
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
                unsafe {
                    let mut enabled = 0i32;
                    KillTimer(self.h, ANIMATION);
                    if SystemParametersInfoW(
                        SPI_GETCLIENTAREAANIMATION,
                        0,
                        (&mut enabled as *mut i32).cast(),
                        0,
                    ) != 0
                        && enabled != 0
                        && SetTimer(self.h, ANIMATION, 15, None) != 0
                    {
                        p.animation = Some((Instant::now(), p.height));
                    } else {
                        p.animation = None;
                        p.height = if p.expanded { EXTRA } else { 0 };
                    }
                }
                if p.expanded {
                    p.presence = processes::Presence::detect(&self.cfg.active().target);
                }
                p.snapshot = self.worker.stats.snapshot();
                p.hover = None;
            }
            Menu => {
                p.menu = true;
                p.focus = Link(1);
                p.hover = None;
            }
            Address => {
                if let Some(i) = p.failed_link {
                    p.copied = Some(diagnostics::copy(self.h, LINKS[i]));
                    p.failed_link = None;
                    p.focus = Menu;
                }
            }
            Update => self.check_or_install(),
            Auto => self.change_auto(),
            Refresh => {
                p.presence = processes::Presence::detect(&self.cfg.active().target);
                p.snapshot = self.worker.stats.snapshot();
            }
            Copy => {
                p.snapshot = self.worker.stats.snapshot();
                let data = {
                    let mut data = format!("{NAME} — {}\r\n", self.l("Диагностика", "Diagnostics"));
                    // Only the predefined system and counter fields can leave this panel.
                    for (label, value) in self.diagnostic_rows(
                        self.info.as_ref().unwrap(),
                        self.canvas.as_ref().is_some_and(Canvas::direct),
                    ) {
                        data += &format!("{label}\t{value}\r\n");
                    }
                    data
                };
                let ok = !data.contains(['\\', '@'])
                    && !data.replace(" / ", "").contains('/')
                    && diagnostics::copy(self.h, &data);
                if let Some(p) = &mut self.info {
                    p.copied = Some(ok);
                }
            }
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
            VK_F1 => {
                p.menu = false;
                p.focus = Expand;
            }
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
                if matches!(p.focus, Copy | Refresh) {
                    p.focus = Expand;
                }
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
            p.keyboard = false;
            p.hover = hit;
            self.help_damage();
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
    match HOT.get(i) {
        Some((_, 4)) => {
            if en {
                "Middle mouse button"
            } else {
                "Средняя кнопка мыши"
            }
        }
        Some((_, 5)) => {
            if en {
                "Side button 1 (G4)"
            } else {
                "Боковая кнопка мыши 1 (G4)"
            }
        }
        Some((_, 6)) => {
            if en {
                "Side button 2 (G5)"
            } else {
                "Боковая кнопка мыши 2 (G5)"
            }
        }
        Some(("Space", _)) if !en => "Пробел",
        Some(("PgUp", _)) => "Page Up",
        Some(("PgDn", _)) => "Page Down",
        Some(("PrintScreen", _)) => "Print Screen",
        Some((name, _)) => name,
        None => {
            if en {
                "Start / Stop"
            } else {
                "Старт / Стоп"
            }
        }
    }
}
impl App {
    fn advice(&self, p: &Panel) -> &'static str {
        if !self.cfg.active().rows.iter().any(|r| r.on) {
            self.l(
                "Нет включённых строк. Включите хотя бы одну.",
                "No actions enabled. Turn on at least one row.",
            )
        } else if self.cfg.active().target == Binding::Unselected {
            self.l(
                "Выберите окно или включите один из трёх режимов.",
                "Select a window or turn on one of the three modes.",
            )
        } else if self.cfg.active().target != Binding::Everywhere
            && p.presence == processes::Presence::Missing
        {
            match self.cfg.active().target {
                Binding::Poe => self.l(
                    "Окно Path of Exile не найдено. Запустите игру и вернитесь в её окно.",
                    "No Path of Exile window found. Start the game and switch to it.",
                ),
                Binding::Diablo => self.l(
                    "Окно Diablo не найдено. Запустите игру и вернитесь в её окно.",
                    "No Diablo window found. Start the game and switch to it.",
                ),
                _ => self.l(
                    "Окно выбранного процесса не найдено. Откройте его или проверьте выбор EXE.",
                    "No window for the selected process. Open it or check the selected executable.",
                ),
            }
        } else if !self.running {
            self.l(
                "Кликер остановлен. Нажмите «Старт» или клавишу активации.",
                "Stopped. Click Start or press your activation key.",
            )
        } else if self.cfg.active().target != Binding::Everywhere && self.state == 2 {
            self.l(
                "Ожидание окна. Закройте справку и вернитесь в выбранное приложение.",
                "Waiting for a window. Close Help and switch back to the selected application.",
            )
        } else {
            self.l(
                "Проверьте активное окно и права Windows у обеих программ.",
                "Check the foreground window and the Windows permissions of both apps.",
            )
        }
    }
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
        g.border(d, 14, t.outline, t.card);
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
        let all = self.cfg.active().target == Binding::Everywhere;
        let binding = format!(
            "{}{}",
            hot_name(self.cfg.active().hot, self.cfg.en),
            l(" — запуск.", " starts the clicker.")
        );
        let rows = [
            (
                l("Выбор приложения", "Choose an application"),
                match self.cfg.active().target {
                    Binding::Unselected => l(
                        "Цель не выбрана. Нажатия заблокированы.",
                        "No target selected. Input is blocked.",
                    ),
                    Binding::Everywhere => l(
                        "«Работать везде» — любое активное окно.",
                        "Work everywhere targets the active window.",
                    ),
                    Binding::Poe => l(
                        "Только активное окно Path of Exile 1 или 2.",
                        "Only Path of Exile 1 or 2 in the foreground.",
                    ),
                    Binding::Diablo => l(
                        "Только активное окно игры серии Diablo.",
                        "Only a Diablo game in the foreground.",
                    ),
                    Binding::Manual(_) => l(
                        "Вручную — только выбранный процесс.",
                        "Manual mode targets the selected process only.",
                    ),
                },
                if all || self.cfg.active().target == Binding::Unselected {
                    l(
                        "Выбор процесса выключит все три режима.",
                        "Selecting a process turns off all three switches.",
                    )
                } else {
                    l(
                        "Для нажатий верните фокус цели.",
                        "Switch back to the target to send input.",
                    )
                },
            ),
            (
                l("Клавиши и интервалы", "Keys and intervals"),
                l(
                    "Включите строку, выберите клавишу или кнопку",
                    "Enable a row and choose a key or mouse button.",
                ),
                l(
                    "мыши. Интервал 500 мс равен 0,5 с.",
                    "An interval of 500 ms is half a second.",
                ),
            ),
            (
                l("Удержание", "Hold"),
                if all {
                    l(
                        "До остановки или смены активного окна.",
                        "Holds a key until you stop or switch windows.",
                    )
                } else {
                    l(
                        "Удерживает клавишу до остановки или потери",
                        "Holds a key until you stop or the target loses",
                    )
                },
                if all {
                    l("Интервал не используется.", "The interval is ignored.")
                } else {
                    l(
                        "фокуса цели. Интервал не используется.",
                        "focus. The interval is ignored.",
                    )
                },
            ),
            (
                l("Запуск и остановка", "Start and stop"),
                binding.as_str(),
                l("Нажмите ещё раз для остановки.", "Press again to stop."),
            ),
            (
                l("Профили", "Profiles"),
                l(
                    "General и новые профили работают везде.",
                    "General and new profiles use Work everywhere.",
                ),
                l(
                    "У каждого профиля свой режим. Импорт в «…».",
                    "Each remembers its mode. Import using …",
                ),
            ),
            (
                l("Режимы", "Target modes"),
                l(
                    "Везде — любое окно. Авто — PoE или Diablo.",
                    "Everywhere for any app, auto for PoE or Diablo.",
                ),
                l(
                    "Вне выбранной игры нажатия на паузе.",
                    "Auto pauses input outside the chosen game.",
                ),
            ),
            (
                l("Системный трей", "System tray"),
                l(
                    "Правый клик — статус, профиль, цель и запуск.",
                    "Right-click for status, profile, target and hotkey.",
                ),
                if all {
                    l(
                        "«Стоп» прекращает нажатия.",
                        "Choose Stop to end automation.",
                    )
                } else {
                    l(
                        "При ожидании вернитесь в целевое окно.",
                        "If waiting, switch back to the target window.",
                    )
                },
            ),
            (l("Индикаторы строк", "Row indicators"), "", ""),
        ];
        let shift = p.lift(&self.layout);
        let count = p.visible_rows(&self.layout);
        let first = p.offset.min(4 - count);
        let step = (289 - shift) / count as i32;
        for (col, title) in [l("Управление", "Controls"), l("Возможности", "Features")]
            .into_iter()
            .enumerate()
        {
            let x = 26 + col as i32 * 447;
            g.label(at(x, 62, 390, 26), title, 17, t.fg, true, false);
            for row in first..first + count {
                let i = 4 * col + row;
                let y = 94 + (row - first) as i32 * step;
                let (name, a, b) = rows[i];
                glyph(g, d.x + x, d.y + y + 2, i, t);
                g.label(at(x + 32, y, 365, 22), name, 15, t.fg, true, false);
                if i == 7 {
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
                        g.fill(at(x, y + 34, 10, 10), 5, c);
                        g.txt(at(x + 17, y + 26, 95, 26), text, 14, t.fg);
                    }
                } else {
                    g.txt(at(x + 32, y + 23, 374, 20), a, 14, t.dim);
                    g.txt(at(x + 32, y + 43, 374, 20), b, 14, t.dim);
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
            l("Почему нет нажатий?", "Why aren’t keys working?"),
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
                self.advice(p),
                15,
                t.fg,
                true,
                false,
            );
        }
        if p.height >= 49 {
            g.txt(at(36,y+63,828,21),l("Проверьте процесс и права Windows. Пока открыта справка, фокус может быть здесь.","Check the selected process and Windows permissions. Help itself can have focus."),14,t.dim);
        }
        if p.height >= 91 {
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
                    icon(j + 2, x, y + 93, 32);
                }
                g.label(at(x + 42, y + 87, 225, 22), title, 14, t.fg, true, false);
                g.txt(at(x + 42, y + 108, 225, 21), body, 14, t.dim);
            }
        }
        if p.height == EXTRA {
            g.txt(
                at(36, y + 134, 404, 36),
                l(
                    "Счётчики и ошибки — в копии отчёта.",
                    "Copy the report for counters and errors.",
                ),
                14,
                t.dim,
            );
            button(Refresh, l("Обновить", "Refresh"), false);
            button(
                Copy,
                l("Скопировать диагностику", "Copy diagnostics"),
                false,
            );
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
            l("Установка при следующем запуске", "Install on next launch"),
            13,
            t.dim,
        );
        let note = self.updates.note(self.cfg.en);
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
        g.txt(
            at(27, 530, 119, 35),
            l("Разработчик:", "Developed by"),
            14,
            t.dim,
        );
        let active = p.active(Link(0));
        if active {
            g.border(bounds(Link(0)), 6, t.accent, t.hover);
            g.fill(at(152, 559, 84, 1), 0, t.accent);
        }
        g.label(at(152, 532, 95, 32), AUTHOR, 14, t.accent, true, false);
        icon(if self.cfg.dark { 6 } else { 5 }, 249, 539 + growth, 18);
        g.txt(
            at(299, 532, 171, 32),
            &format!("© 2026 {AUTHOR}"),
            14,
            t.dim,
        );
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
                assert!(frame.y + frame.h + panel.growth(&layout) <= h - 10);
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
    fn activation_names() {
        for en in [true, false] {
            for i in 0..=HOT.len() {
                let s = hot_name(i, en);
                assert!(s.chars().count() <= 29 && !s.contains("Button"));
            }
        }
    }
}

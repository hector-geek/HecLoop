use super::*;
use renderer::Canvas;
use theme::Theme;
use windows_sys::Win32::{System::SystemInformation::*, UI::Shell::ShellExecuteW};

const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const LINKS: [&str; 5] = [
    "https://github.com/hector-geek",
    REPO,
    concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new"),
    concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/hecloop/LICENSE"),
];
const TABS: [(&str, &str); 4] = [
    ("Начало работы", "Getting Started"),
    ("Возможности", "Features"),
    ("Диагностика", "Diagnostics"),
    ("О программе", "About"),
];
const GUIDE: [(&str, &str); 8] = [
    (
        "Выберите профиль или создайте его через меню «…».",
        "Choose a profile or create one from the … menu.",
    ),
    (
        "В разделе «Окно / процесс» выберите цель или оставьте «Авто» для Diablo.",
        "In Window / process, select a target or keep Auto for Diablo.",
    ),
    (
        "Включите нужные строки и назначьте клавиши или кнопки мыши.",
        "Enable the rows you need and assign keys or mouse buttons.",
    ),
    (
        "Укажите интервал между повторными нажатиями в миллисекундах.",
        "Set the time between repeated presses in milliseconds.",
    ),
    (
        "Включите «Удержание», если клавиша должна оставаться нажатой.",
        "Use Hold to keep a key down instead of repeating it.",
    ),
    (
        "Выберите клавишу активации. По умолчанию это средняя кнопка мыши.",
        "Choose an activation key. The default is the middle mouse button.",
    ),
    (
        "Нажмите «Старт» и выберите целевое окно или нажмите в нём клавишу активации.",
        "Click Start and focus the target, or press the activation key in the target window.",
    ),
    (
        "Чтобы остановить действия, снова нажмите клавишу активации или «Стоп».",
        "Press the activation key again or click Stop to end the session.",
    ),
];
const FEATURES: [(&str, &str, &str, &str, &str, &str); 6] = [
    (
        "Клавиатура и мышь",
        "Keyboard and mouse",
        "У десяти действий свои интервалы. Удержание",
        "Each of the ten actions has its own interval.",
        "отключает повтор. Колесо удерживать нельзя.",
        "Hold disables repeat. Wheel steps cannot be held.",
    ),
    (
        "Профили",
        "Profiles",
        "Через «…» создавайте и переименовывайте",
        "Use … to create and rename profiles or import",
        "профили, импортируйте и экспортируйте .tkc.",
        "and export a single profile as a .tkc file.",
    ),
    (
        "Цель и фокус",
        "Target and focus",
        "Авто ищет Diablo. Выбор окна сохраняет имя",
        "Auto detects Diablo. A manual choice saves the",
        "EXE. При потере фокуса клавиши отпускаются.",
        "EXE name. Losing focus releases held keys.",
    ),
    (
        "Работать везде",
        "Work everywhere",
        "До выхода снимает привязку к приложению.",
        "Allow input in other apps until exit. For targeted",
        "Для кликов по цели наведите на неё курсор.",
        "mouse clicks, keep the pointer over the target.",
    ),
    (
        "Окно и трей",
        "Window and tray",
        "Можно включить автозапуск и запуск в трее.",
        "Start with Windows or launch in the tray. The",
        "Клавиша активации работает и в трее.",
        "activation key also works while minimized.",
    ),
    (
        "Настройки",
        "Preferences",
        "Доступны две темы, языки EN и RU, режим",
        "Choose light or dark, English or Russian, always",
        "поверх окон и защита от повторного запуска.",
        "on top and protection against duplicate launches.",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Item {
    Tab(usize),
    Link(usize),
    Copy,
    Refresh,
    #[default]
    Close,
    Theme,
    Lang,
}
use Item::*;
#[derive(Default)]
pub struct Panel {
    pub(super) hover: Option<Item>,
    pub(super) down: Option<Item>,
    tab: usize,
    focus: Item,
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
    fn items(&self) -> impl Iterator<Item = Item> {
        let links = if self.tab == 3 { 5 } else { 0 };
        (0..4)
            .map(Tab)
            .chain((0..links).map(Link))
            .chain((self.tab == 2).then_some(Refresh))
            .chain((self.tab == 2 || self.failed_link.is_some()).then_some(Copy))
            .chain([Close, Theme, Lang])
    }
    fn bounds(&self, l: &Layout, item: Item) -> Rect {
        let d = l.help();
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        match item {
            Tab(i) => at(24 + i as i32 * 200, 80, 194, 36),
            Copy => l.help_buttons()[0],
            Close => l.help_buttons()[1],
            Refresh => at(334, 472, 126, 40),
            Link(0) => at(151, 218, 134, 32),
            Link(i) => at(456, 145 + (i as i32 - 1) * 70, 355, 52),
            Theme => at(716, 20, 46, 32),
            Lang => at(770, 20, 48, 32),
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
    pub fn show_help(&mut self) {
        if self.info.is_none() {
            self.info = Some(Panel {
                snapshot: self.worker.stats.snapshot(),
                windows: system_version(),
                focus: Tab(0),
                keyboard: self.keyboard,
                ..Default::default()
            });
        }
        self.hover = None;
        self.down = None;
    }
    pub fn refresh_help(&mut self) {
        if let Some(p) = &mut self.info {
            p.snapshot = self.worker.stats.snapshot();
            p.copied = None;
            self.damage(self.layout.help());
        }
    }
    fn diagnostic_rows(&self, p: &Panel, direct: bool) -> [(&'static str, String); 15] {
        let s = p.snapshot;
        let dpi = unsafe { GetDpiForWindow(self.h) }.max(96);
        let l = |ru: &'static str, en: &'static str| self.l(ru, en);
        let target = match self.state {
            1 => l("Доступно", "Available"),
            2 => l("Ожидание", "Waiting"),
            _ => l("Не проверяется", "Idle"),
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
                l("Вручную на GitHub", "Manual on GitHub").into(),
            ),
            (l("Движок", "Engine"), self.status().into()),
            (
                l("Целевое окно", "Target window"),
                if self.everywhere {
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
                if self.cfg.active().target.is_empty() {
                    l("Авто", "Auto")
                } else {
                    l("Вручную", "Manual")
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
            Close => {
                self.info = None;
                self.redraw();
                return;
            }
            Tab(n) => {
                p.tab = n;
                p.focus = item;
                p.failed_link = None;
                p.snapshot = self.worker.stats.snapshot();
            }
            Lang | Theme => {
                if item == Lang {
                    self.cfg.en = !self.cfg.en;
                    self.notice.clear();
                } else {
                    self.cfg.dark = !self.cfg.dark;
                    self.apply_theme();
                }
                self.changed();
                self.sync_tray();
                self.redraw();
                return;
            }
            Refresh => {
                p.snapshot = self.worker.stats.snapshot();
            }
            Copy => {
                let data = if let Some(i) = p.failed_link {
                    LINKS[i].to_string()
                } else {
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
                let ok = diagnostics::copy(self.h, &data);
                if let Some(p) = &mut self.info {
                    p.copied = Some(ok);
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
        self.damage(self.layout.help());
    }
    pub fn help_key(&mut self, k: u16) {
        let Some(p) = &mut self.info else {
            return;
        };
        let item = p.focus;
        p.keyboard = true;
        p.hover = None;
        match k {
            VK_ESCAPE => self.help_action(Close),
            VK_TAB => {
                let i = p.items().position(|v| v == item).unwrap_or(0);
                let n = p.items().count();
                let next = if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                };
                let focus = p.items().nth(next).unwrap_or(Close);
                p.focus = focus;
            }
            VK_LEFT | VK_RIGHT => {
                let n = (p.tab + if k == VK_RIGHT { 1 } else { 3 }) % 4;
                self.help_action(Tab(n));
            }
            VK_RETURN | VK_SPACE => self.help_action(item),
            VK_F1 => {
                p.focus = Tab(p.tab);
            }
            _ => return,
        }
        self.damage(self.layout.help());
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
            self.damage(self.layout.help());
        }
    }
    pub fn help_press(&mut self, x: i32, y: i32) {
        self.help_motion(x, y);
        if let Some(p) = &mut self.info
            && let Some(item) = p.hover
        {
            p.down = Some(item);
            p.focus = item;
            unsafe {
                SetCapture(self.h);
            }
            self.damage(self.layout.help());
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
        self.damage(self.layout.help());
    }
}
impl App {
    pub fn draw_help(&self, g: &Canvas, p: &Panel, t: &Theme) {
        let d = self.layout.help();
        if !g.visible(d.inset(-6)) {
            return;
        }
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        let l = |r: &'static str, e: &'static str| self.l(r, e);
        let icon = |id, x, y, size| {
            g.icon(
                self.tray.icon(id, size, self.layout.scale),
                at(x, y, size, size),
            )
        };
        g.fill(
            d.inset(-6),
            18,
            if self.cfg.dark { 0x0a0b10 } else { 0xc8ced8 },
        );
        g.border(d, 14, t.outline, t.card);
        icon(1, 24, 16, 40);
        g.label(at(76, 10, 105, 32), NAME, 22, t.fg, true, false);
        g.txt(at(185, 13, 154, 28), &format!("v{VERSION}"), 14, t.dim);
        g.txt(
            at(76, 41, 635, 24),
            l(
                "Лёгкая программа с открытым исходным кодом для автоматизации нажатий в Windows.",
                env!("CARGO_PKG_DESCRIPTION"),
            ),
            13,
            t.dim,
        );
        g.fill(at(24, 452, 794, 1), 0, t.edge);
        match p.tab {
            0 => {
                for (i, (ru, en)) in GUIDE.iter().enumerate() {
                    let y = 132 + i as i32 * 29;
                    g.fill(at(30, y + 2, 22, 22), 11, t.soft);
                    g.mid(at(30, y + 1, 22, 22), &(i + 1).to_string(), 12, t.accent);
                    g.txt(at(66, y, 744, 25), l(ru, en), 14, t.fg);
                }
                for (i, (ru, en, desc, hint)) in [
                    ("Остановлен", "Stopped", "Ввод выключен", "No input"),
                    (
                        "Работает",
                        "Running",
                        "Действия активны",
                        "Actions are active",
                    ),
                    (
                        "Ожидание окна",
                        "Waiting for window",
                        "Верните фокус цели",
                        "Focus the target",
                    ),
                ]
                .iter()
                .enumerate()
                {
                    let x = 24 + i as i32 * 268;
                    g.fill(at(x, 382, 256, 54), 9, t.field);
                    icon(2 + i, x + 12, 393, 32);
                    g.label(
                        at(x + 56, 387, 197, 21),
                        l(ru, en),
                        14,
                        t.status(i),
                        true,
                        false,
                    );
                    g.txt(at(x + 56, 408, 197, 21), l(desc, hint), 13, t.dim);
                }
            }
            1 => {
                for (i, (r, e, a, b, c, f)) in FEATURES.iter().enumerate() {
                    let x = 24 + i as i32 % 2 * 402;
                    let y = 132 + i as i32 / 2 * 87;
                    g.fill(at(x, y, 390, 79), 9, t.field);
                    g.label(at(x + 12, y + 5, 366, 23), l(r, e), 15, t.fg, true, false);
                    g.txt(at(x + 12, y + 29, 366, 21), l(a, b), 13, t.dim);
                    g.txt(at(x + 12, y + 49, 366, 21), l(c, f), 13, t.dim);
                }
                g.txt(
                    at(28, 403, 788, 32),
                    l(
                        "Windows может блокировать SendInput для окон с более высокими правами.",
                        "Windows may block SendInput when the target runs with higher privileges.",
                    ),
                    14,
                    t.amber,
                );
            }
            2 => {
                let rows = self.diagnostic_rows(p, g.direct());
                g.fill(at(421, 138, 1, 240), 0, t.edge);
                // The active profile is local display data only, never a clipboard field.
                for (i, (label, value)) in rows
                    .iter()
                    .map(|(k, v)| (*k, v.as_str()))
                    .chain(std::iter::once((
                        l("Профиль", "Profile"),
                        self.cfg.active().name.as_str(),
                    )))
                    .enumerate()
                {
                    let x = 26 + (i / 8) as i32 * 406;
                    let y = 132 + i as i32 % 8 * 31;
                    let color = match i {
                        7 => t.status(self.state),
                        12 | 13 if p.snapshot.errors > 0 => t.red,
                        _ => t.fg,
                    };
                    g.txt(at(x, y, 141, 29), label, 13, t.dim);
                    g.label(at(x + 145, y, 240, 29), value, 13, color, true, false);
                }
                g.fill(at(24, 386, 794, 54), 9, t.field);
                g.txt(at(36,389,770,24),l("Циклы — пробуждения планировщика. Нажатия — успешные повторы, прокрутки и удержания.","Cycles count scheduler wake-ups. Presses count successful repeats, wheel steps and new holds."),13,t.dim);
                g.txt(at(36,411,770,24),l("Ошибки — сбои ввода и таймера за сеанс. Имя профиля не копируется.","Errors count input and timer failures this session. The profile name is excluded from copies."),13,t.dim);
            }
            _ => {
                g.label(at(32, 146, 350, 32), NAME, 21, t.fg, true, false);
                g.txt(
                    at(32, 180, 350, 26),
                    &format!("{} {VERSION}", l("Версия", "Version")),
                    15,
                    t.dim,
                );
                g.txt(
                    at(32, 218, 116, 32),
                    l("Разработчик:", "Developed by"),
                    14,
                    t.fg,
                );
                g.txt(at(32, 258, 392, 28), &format!("© 2026 {AUTHOR}"), 14, t.fg);
                g.txt(
                    at(32, 288, 392, 28),
                    l(
                        "Распространяется по лицензии MIT",
                        "Licensed under the MIT License",
                    ),
                    14,
                    t.fg,
                );
                g.txt(
                    at(32, 342, 392, 24),
                    l(
                        "Лёгкая программа с открытым исходным кодом",
                        "Lightweight, open-source keyboard and mouse",
                    ),
                    14,
                    t.dim,
                );
                g.txt(
                    at(32, 366, 392, 24),
                    l(
                        "для автоматизации нажатий клавиатуры",
                        "automation for Windows.",
                    ),
                    14,
                    t.dim,
                );
                if !self.cfg.en {
                    g.txt(at(32, 390, 392, 24), "и мыши в Windows.", 14, t.dim);
                }
            }
        }
        for item in p.items() {
            let r = p.bounds(&self.layout, item);
            let active = p.active(item);
            let down = p.down == Some(item) && p.hover == Some(item);
            if p.keyboard && p.focus == item {
                g.border(r.inset(-3), 10, t.accent, t.card);
            }
            let label = match item {
                Tab(n) => l(TABS[n].0, TABS[n].1),
                Close => l("Закрыть", "Close"),
                Copy if p.failed_link.is_some() => l("Копировать адрес", "Copy URL"),
                Copy => l("Копировать диагностику", "Copy diagnostics"),
                Refresh => l("Обновить", "Refresh"),
                Lang => l("EN", "RU"),
                Theme => "",
                Link(0) => {
                    g.mid(at(152, 218, 101, 32), AUTHOR, 14, t.accent);
                    if active {
                        g.fill(at(158, 244, 89, 1), 0, t.accent);
                    }
                    icon(if self.cfg.dark { 6 } else { 5 }, 257, 224, 20);
                    continue;
                }
                Link(n) => [
                    l("Репозиторий GitHub", "GitHub Repository"),
                    l("История изменений", "Release Notes"),
                    l("Сообщить об ошибке", "Report an Issue"),
                    l("Лицензия MIT", "MIT License"),
                ][n - 1],
            };
            let selected = item == Tab(p.tab);
            let bg = if down || selected {
                t.soft
            } else if active {
                t.hover
            } else {
                t.field
            };
            if item == Copy {
                g.fill(
                    r,
                    8,
                    if down {
                        0x264daa
                    } else if active {
                        0x416bdc
                    } else {
                        0x305ecc
                    },
                );
                g.mid(r, label, 14, 0xffffff);
            } else {
                g.border(
                    r,
                    8,
                    if selected || active {
                        t.accent
                    } else {
                        t.outline
                    },
                    bg,
                );
                let color = if selected || matches!(item, Link(_)) {
                    t.accent
                } else {
                    t.fg
                };
                if item == Theme {
                    paint::theme_glyph(g, r.x + r.w / 2, r.y + r.h / 2, color, bg, self.cfg.dark);
                } else {
                    g.mid(r, label, 14, color);
                }
            }
        }
        let (msg, color) = match p.copied {
            Some(true) => (
                if p.failed_link.is_some() {
                    l("Адрес скопирован", "URL copied")
                } else {
                    l("Диагностика скопирована", "Diagnostics copied")
                },
                t.green,
            ),
            Some(false) => (l("Буфер обмена недоступен", "Clipboard unavailable"), t.red),
            _ if p.failed_link.is_some() => (
                l(
                    "Не удалось открыть ссылку. Скопируйте адрес.",
                    "Could not open the link. Copy the URL instead.",
                ),
                t.red,
            ),
            _ if p.active(Link(0)) => (
                l(
                    "Открыть профиль Hector Geek на GitHub",
                    "View Hector Geek’s GitHub profile",
                ),
                t.accent,
            ),
            _ => (
                l(
                    "← →   Разделы     ·     Tab   Выбор     ·     Esc   Закрыть",
                    "← →   Sections     ·     Tab   Select     ·     Esc   Close",
                ),
                t.dim,
            ),
        };
        g.txt(
            at(24, 472, if p.tab == 2 { 304 } else { 444 }, 40),
            msg,
            13,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_hit_targets_and_tab_order() {
        for dpi in [96, 120, 144, 168, 192] {
            for (w, h) in [(644, 455), (1080, 754), (2160, 1508)] {
                let l = Layout::new(w, h, dpi);
                for tab in 0..4 {
                    let p = Panel {
                        tab,
                        ..Default::default()
                    };
                    let items = p.items().collect::<Vec<_>>();
                    for (i, &item) in items.iter().enumerate() {
                        let r = p.bounds(&l, item);
                        let b = r.inset(-3).scaled(l.scale);
                        assert!(b.x >= 0 && b.y >= 0 && b.x + b.w <= w && b.y + b.h <= h);
                        assert_eq!(p.hit(&l, r.x + r.w / 2, r.y + r.h / 2), Some(item));
                        for &other in &items[i + 1..] {
                            assert!(!p.bounds(&l, other).inset(-3).scaled(l.scale).overlaps(b));
                        }
                    }
                    if tab == 3 {
                        let r = p.bounds(&l, Link(0));
                        assert_eq!(items.iter().filter(|i| **i == Link(0)).count(), 1);
                        for x in [r.x + 40, r.x + 116] {
                            assert_eq!(p.hit(&l, x, r.y + 15), Some(Link(0)));
                        }
                    }
                }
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
}

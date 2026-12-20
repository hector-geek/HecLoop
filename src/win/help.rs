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
    expanded: bool,
    menu: bool,
    offset: i32,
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
                        Copy | Refresh => self.expanded && self.offset == 3,
                        Address => self.failed_link.is_some(),
                        _ => true,
                    }
            })
            .chain((1..=if self.menu { 3 } else { 0 }).map(Link))
    }
    fn bounds(&self, l: &Layout, item: Item) -> Rect {
        let d = l.help();
        let at = |x, y, w, h| rect(d.x + x, d.y + y, w, h);
        match item {
            Expand => at(22, 383 - 72 * self.offset, 856, 40),
            Exit => at(842, 10, 36, 36),
            Menu => at(22, 462, 112, 29),
            Update => l.help_buttons()[0],
            Close => l.help_buttons()[1],
            Auto => at(608, 438, 268, 50),
            Copy => at(614, 379, 262, 39),
            Refresh => at(450, 379, 150, 39),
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
            Close | Exit => {
                self.info = None;
                self.redraw();
                return;
            }
            Expand => {
                p.expanded = !p.expanded;
                p.offset = if p.expanded { 3 } else { 0 };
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
        self.damage(self.layout.help());
    }
    pub fn help_scroll(&mut self, amount: i32) {
        if let Some(p) = &mut self.info
            && p.expanded
            && !p.menu
        {
            let next = (p.offset + amount / 66).clamp(0, 3);
            if next != p.offset {
                p.offset = next;
                p.hover = None;
                p.down = None;
                if matches!(p.focus, Copy | Refresh) {
                    p.focus = Expand;
                }
                self.damage(self.layout.help());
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
            self.damage(self.layout.help());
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
            self.damage(self.layout.help());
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
    fn advice(&self) -> &'static str {
        if !self.cfg.active().rows.iter().any(|r| r.on) {
            self.l(
                "Нет включённых строк. Включите хотя бы одну.",
                "No actions enabled. Turn on at least one row.",
            )
        } else if !self.running {
            self.l(
                "Кликер остановлен. Нажмите «Старт» или клавишу активации.",
                "Stopped. Click Start or press your activation key.",
            )
        } else if !self.everywhere && self.state == 2 {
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
        let d = self.layout.help();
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
        let all = self.everywhere;
        let binding = format!(
            "{}{}",
            hot_name(self.cfg.active().hot, self.cfg.en),
            l(" — запуск.", " starts the clicker.")
        );
        let rows = [
            (
                l("Выбор приложения", "Choose an application"),
                if all {
                    l(
                        "«Работать везде» включено. Нажатия",
                        "Work everywhere is on. Input goes to",
                    )
                } else {
                    l(
                        "Выберите окно или «Авто · Diablo».",
                        "Select a window or Auto · Diablo.",
                    )
                },
                if all {
                    l(
                        "получает текущее активное окно.",
                        "the current foreground window.",
                    )
                } else {
                    l(
                        "Верните фокус выбранному окну.",
                        "Switch back to that window to send input.",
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
                    "Изменения сохраняются автоматически.",
                    "Changes are saved automatically.",
                ),
                l(
                    "Меню «…» рядом с именем — выбор и импорт.",
                    "Use … beside the name to manage or import profiles.",
                ),
            ),
            (
                l("Работать везде", "Work everywhere"),
                l(
                    "Нажатия получает любое активное окно.",
                    "Sends input to whichever window is active.",
                ),
                l(
                    "После перезапуска режим выключен.",
                    "This turns off when you restart HecLoop.",
                ),
            ),
            (
                l("Системный трей", "System tray"),
                l(
                    "Правый клик по значку открывает меню.",
                    "Right-click the tray icon to open the menu.",
                ),
                if all {
                    l(
                        "Здесь можно остановить кликер.",
                        "You can stop the clicker from this menu.",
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
        let shift = p.offset * 72;
        for (col, title) in [l("Управление", "Controls"), l("Возможности", "Features")]
            .into_iter()
            .enumerate()
        {
            let x = 26 + col as i32 * 447;
            g.label(at(x, 62, 390, 26), title, 17, t.fg, true, false);
            for row in p.offset as usize..4 {
                let i = 4 * col + row;
                let y = 94 + row as i32 * 72 - shift;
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
        if p.expanded {
            g.fill(at(886, 69, 3, 350), 1, t.edge);
            g.fill(at(886, 69 + 50 * p.offset, 3, 200), 1, t.dim);
        }
        let y = 383 - shift;
        g.fill(at(24, y - 5, 852, 1), 0, t.edge);
        if p.active(Expand) {
            g.border(bounds(Expand), 7, t.accent, t.hover);
        }
        let s = if p.expanded { -1 } else { 1 };
        for i in [-1, 1] {
            g.line(
                (d.x + 36 + 5 * i, d.y + y + 20 - 2 * s),
                (d.x + 36, d.y + y + 20 + 3 * s),
                2,
                t.accent,
            );
        }
        g.label(
            at(55, y, 440, 40),
            l("Почему нет нажатий?", "Why aren’t keys working?"),
            15,
            t.accent,
            true,
            false,
        );
        if p.expanded {
            g.txt(
                at(594, y, 273, 40),
                l("Прокрутка · ↑ ↓", "Scroll · ↑ ↓"),
                13,
                t.dim,
            );
        }
        if p.offset >= 1 {
            g.label(
                at(32, y + 43, 838, 24),
                self.advice(),
                15,
                t.fg,
                true,
                false,
            );
            g.txt(at(32,y+69,838,24),if all{l("Проверьте активное окно, включённые строки и права Windows.","Check the active window, enabled rows and Windows permissions.")}else{l("Проверьте выбор процесса и права Windows. Пока открыта справка, фокус может быть здесь.","Check the process selection and Windows permissions. Help itself may have focus.")},14,t.dim);
        }
        if p.offset >= 2 {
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
                let x = 32 + 279 * j as i32;
                if !p.menu || j != 0 || p.offset == 3 {
                    icon(j + 2, x, y + 113, 32);
                }
                g.label(at(x + 42, y + 103, 223, 24), title, 14, t.fg, true, false);
                g.txt(at(x + 42, y + 126, 223, 24), body, 14, t.dim);
            }
        }
        if p.offset == 3 {
            let s = p.snapshot;
            g.txt(
                at(32, 327, 835, 24),
                &format!(
                    "{}  {}     ·     {}  {}     ·     {}  {}",
                    l("Циклы", "Cycles"),
                    s.wakes,
                    l("Нажатия", "Presses"),
                    s.sent,
                    l("Ошибки", "Errors"),
                    s.errors
                ),
                14,
                t.fg,
            );
            g.txt(
                at(32, 351, 835, 24),
                &format!(
                    "{}   ·   {}  {}",
                    s.timer(self.cfg.en),
                    l("Последняя ошибка", "Last error"),
                    s.error(self.cfg.en)
                ),
                14,
                t.dim,
            );
            g.txt(
                at(32, 379, 408, 39),
                l(
                    "Технические данные доступны при копировании.",
                    "Copy the report for technical details.",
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
            at(620, 444, 19, 19),
            4,
            if self.updates.auto { 0x3064cc } else { t.dim },
            if self.updates.auto { 0x3064cc } else { t.card },
        );
        if self.updates.auto {
            g.line((d.x + 624, d.y + 453), (d.x + 628, d.y + 457), 2, 0xffffff);
            g.line((d.x + 628, d.y + 457), (d.x + 635, d.y + 449), 2, 0xffffff);
        }
        g.label(
            at(649, 439, 225, 26),
            l("Автообновление", "Automatic updates"),
            14,
            t.fg,
            true,
            false,
        );
        g.txt(
            at(649, 464, 226, 22),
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
        icon(if self.cfg.dark { 6 } else { 5 }, 249, 539, 18);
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
                for offset in 0..=3 {
                    for menu in [false, true] {
                        let p = Panel {
                            menu,
                            offset,
                            expanded: true,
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

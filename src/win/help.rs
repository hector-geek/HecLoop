use super::*;
use renderer::Canvas;
use theme::Theme;

#[derive(Default)]
pub struct Panel {
    pub hover: Option<usize>,
    pub down: Option<usize>,
    focus: usize,
    keyboard: bool,
    copied: Option<bool>,
    snapshot: diagnostics::Snapshot,
}

const RU: [(&str, &str, &str); 7] = [
    (
        "Действия и интервалы",
        "Включите строку и выберите клавишу или кнопку.",
        "Интервал задаёт паузу между нажатиями в мс.",
    ),
    (
        "Повтор и удержание",
        "Повтор чередует нажатие и отпускание.",
        "Удержание оставляет клавишу нажатой.",
    ),
    (
        "Клавиша активации",
        "Нажмите один раз для запуска, ещё раз для",
        "остановки. Клавиша работает и в трее.",
    ),
    (
        "Выбор процесса",
        "Авто ищет игры Diablo. Выбор окна сохраняет",
        "имя EXE. Для кликов наведите курсор на окно.",
    ),
    (
        "Если окно теряет фокус",
        "Кликер делает паузу и отпускает клавиши.",
        "Верните фокус в нужное окно, чтобы продолжить.",
    ),
    (
        "Работать везде",
        "До выхода из программы можно отправлять ввод",
        "в другие приложения. Привязка сохраняется.",
    ),
    (
        "Индикаторы",
        "Зелёный — работа или повтор, синий — удержание.",
        "Серый — выключено, жёлтый — ожидание окна.",
    ),
];
const EN: [(&str, &str, &str); 7] = [
    (
        "Actions and intervals",
        "Enable a row and choose a key or mouse button.",
        "The interval is the delay between presses in ms.",
    ),
    (
        "Repeat and hold",
        "Repeat releases the key after each press.",
        "Hold keeps it down and ignores the interval.",
    ),
    (
        "Activation key",
        "Press once to start and again to stop. This also",
        "works while TenKeyClicker is in the tray.",
    ),
    (
        "Process selection",
        "Auto detects Diablo games. Pick a window to match",
        "its EXE name. Keep the pointer over it for mouse input.",
    ),
    (
        "When the target loses focus",
        "Input pauses and held keys are released. Return to",
        "the target window to resume.",
    ),
    (
        "Work everywhere",
        "Allow input in other apps until you exit TenKeyClicker.",
        "Your saved process selection stays intact.",
    ),
    (
        "Indicators",
        "Green means repeat or running. Blue means hold.",
        "Gray means off. Amber means waiting for the window.",
    ),
];
impl App {
    pub fn show_help(&mut self) {
        self.info = Some(Panel {
            snapshot: self.worker.stats.snapshot(),
            focus: 1,
            keyboard: self.keyboard,
            ..Default::default()
        });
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
    fn rows(&self, p: &Panel, direct: bool) -> [(&'static str, String); 10] {
        let s = p.snapshot;
        let en = self.cfg.en;
        let dpi = unsafe { GetDpiForWindow(self.h) }.max(96);
        [
            (
                self.l("Версия", "Version"),
                concat!(env!("CARGO_PKG_VERSION"), "  ·  Windows x64").into(),
            ),
            (
                self.l("Графика", "Graphics"),
                if direct {
                    "Direct2D + DirectWrite"
                } else {
                    "GDI"
                }
                .into(),
            ),
            (
                self.l("Ввод", "Input"),
                format!("{} + SendInput", self.hot.method(en)),
            ),
            (self.l("Таймер", "Timer"), s.timer(en)),
            (
                self.l("Масштаб окна", "Window scale"),
                format!("{dpi} DPI  ·  {:.0} %", self.layout.scale * 100.),
            ),
            (self.l("Кликер", "Clicker"), self.status().into()),
            (
                self.l("Циклы планировщика", "Scheduler cycles"),
                s.wakes.to_string(),
            ),
            (self.l("Нажатия", "Presses"), s.sent.to_string()),
            (self.l("Ошибки", "Errors"), s.errors.to_string()),
            (self.l("Последняя ошибка", "Last error"), s.error(en)),
        ]
    }
    fn help_action(&mut self, i: usize) {
        unsafe {
            if GetCapture() == self.h {
                ReleaseCapture();
            }
        }
        if i == 1 {
            self.info = None;
            self.redraw();
            return;
        }
        self.refresh_help();
        let Some(panel) = self.info.as_ref() else {
            return;
        };
        let mut data = format!(
            "TenKeyClicker — {}\r\n",
            self.l("Диагностика", "Diagnostics")
        );
        for (label, value) in self.rows(panel, self.canvas.as_ref().is_some_and(Canvas::direct)) {
            data += &format!("{label}\t{value}\r\n");
        }
        let ok = diagnostics::copy(self.h, &data);
        if let Some(p) = &mut self.info {
            p.copied = Some(ok);
        }
        self.damage(self.layout.help());
    }
    pub fn help_key(&mut self, k: u16) {
        let Some(p) = &mut self.info else {
            return;
        };
        let focus = p.focus;
        match k {
            VK_ESCAPE | VK_F1 => self.help_action(1),
            VK_TAB | VK_LEFT | VK_RIGHT => {
                p.keyboard = true;
                p.focus ^= 1;
                p.hover = None;
                self.damage(self.layout.help());
            }
            VK_RETURN | VK_SPACE => self.help_action(focus),
            _ => {}
        }
    }
    pub fn help_motion(&mut self, x: i32, y: i32) {
        let buttons = self.layout.help_buttons();
        let hit = buttons.iter().position(|r| r.has(x, y));
        let Some(p) = &mut self.info else {
            return;
        };
        if p.hover != hit || p.keyboard {
            p.hover = hit;
            p.keyboard = false;
            for r in buttons {
                self.damage(r.inset(-1));
            }
        }
    }
    pub fn help_press(&mut self, x: i32, y: i32) {
        self.help_motion(x, y);
        if let Some(p) = &mut self.info
            && let Some(i) = p.hover
        {
            p.down = Some(i);
            p.focus = i;
            unsafe {
                SetCapture(self.h);
            }
            self.damage(self.layout.help_buttons()[i]);
        }
    }
    pub fn help_release(&mut self, x: i32, y: i32) {
        unsafe {
            if GetCapture() == self.h {
                ReleaseCapture();
            }
        }
        if let Some(i) = self.info.as_mut().and_then(|p| p.down.take()) {
            let r = self.layout.help_buttons()[i];
            self.damage(r);
            if r.has(x, y) {
                self.help_action(i);
            }
        }
    }
    pub fn draw_help(&self, g: &Canvas, p: &Panel, t: &Theme) {
        let d = self.layout.help();
        if !g.visible(d.inset(-6)) {
            return;
        }
        let x = d.x + 26;
        let y = d.y;
        let a = d.x + 442;
        g.fill(
            d.inset(-6),
            18,
            if self.cfg.dark { 0x0a0b10 } else { 0xc8ced8 },
        );
        g.border(d, 14, t.outline, t.card);
        g.fill(rect(d.x + 420, y + 24, 1, 410), 0, t.edge);
        g.fill(rect(x, y + 452, d.w - 52, 1), 0, t.edge);
        let header = |x, s: &str| {
            g.label(rect(x + 32, y + 15, 340, 32), s, 20, t.fg, true, false);
        };
        header(x, self.l("Справка", "Help"));
        header(a, self.l("Диагностика", "Diagnostics"));
        g.border(rect(x, y + 22, 21, 18), 4, t.accent, t.soft);
        g.fill(rect(x + 10, y + 22, 1, 18), 0, t.accent);
        for (u, v) in [(x + 3, 5), (x + 13, 5)] {
            for j in [27, 31] {
                g.fill(rect(u, y + j, v, 1), 0, t.accent);
            }
        }
        let graph = [(0, 32), (5, 32), (9, 23), (14, 39), (18, 32), (23, 32)];
        for pts in graph.windows(2) {
            g.line(
                (a + pts[0].0, y + pts[0].1),
                (a + pts[1].0, y + pts[1].1),
                2,
                t.accent,
            )
        }
        let guide = if self.cfg.en { &EN } else { &RU };
        for (i, (title, l1, l2)) in guide.iter().enumerate() {
            let yy = y + 54 + i as i32 * 56;
            g.label(rect(x, yy, 384, 19), title, 14, t.fg, true, false);
            g.txt(rect(x, yy + 19, 384, 17), l1, 13, t.dim);
            g.txt(rect(x, yy + 36, 384, 17), l2, 13, t.dim);
        }
        if g.visible(rect(a, y + 52, 378, 382)) {
            for (i, (label, value)) in self.rows(p, g.direct()).iter().enumerate() {
                let yy = y + 53 + i as i32 * 30;
                if i == 6 {
                    g.fill(rect(a, yy, 374, 1), 0, t.edge);
                }
                let color = match i {
                    5 => t.status(self.state),
                    8 | 9 if p.snapshot.errors != 0 => t.red,
                    _ => t.fg,
                };
                g.txt(rect(a, yy, 162, 30), label, 13, t.dim);
                g.label(rect(a + 166, yy, 211, 30), value, 13, color, true, false);
            }
            g.fill(rect(a, y + 362, 376, 73), 9, t.field);
            let lines = if self.cfg.en {
                [
                    "Cycles count scheduler wake-ups this session.",
                    "Presses count repeats, wheel steps and new holds.",
                    "Errors count failed input or timer operations.",
                ]
            } else {
                [
                    "Циклы — пробуждения планировщика за сеанс.",
                    "Нажатия — повторы, прокрутка и удержания.",
                    "Ошибки — сбои отправки ввода или таймера.",
                ]
            };
            for (i, s) in lines.iter().enumerate() {
                g.txt(rect(a + 12, y + 370 + i as i32 * 19, 354, 19), s, 13, t.dim);
            }
        }
        let (msg, col) = match p.copied {
            Some(true) => (
                self.l("Диагностика скопирована", "Diagnostics copied"),
                t.green,
            ),
            Some(false) => (
                self.l("Буфер обмена недоступен", "Clipboard unavailable"),
                t.red,
            ),
            None => (
                self.l(
                    "Esc   Закрыть     ·     Tab   Выбрать кнопку",
                    "Esc   Close     ·     Tab   Switch buttons",
                ),
                t.dim,
            ),
        };
        g.txt(rect(x, y + 472, 426, 40), msg, 13, col);
        for (i, r) in self.layout.help_buttons().into_iter().enumerate() {
            let hover = p.hover == Some(i);
            let down = hover && p.down == Some(i);
            if p.keyboard && p.focus == i {
                g.fill(r.inset(-3), 11, t.accent);
                g.fill(r.inset(-1), 9, t.card);
            }
            if i == 0 {
                g.fill(
                    r,
                    8,
                    if down {
                        0x264daa
                    } else if hover {
                        0x507bef
                    } else {
                        0x3967d6
                    },
                );
                g.mid(
                    r,
                    self.l("Копировать диагностику", "Copy diagnostics"),
                    14,
                    0xffffff,
                );
            } else {
                g.border(
                    r,
                    8,
                    if hover { t.accent } else { t.outline },
                    if down {
                        t.soft
                    } else if hover {
                        t.hover
                    } else {
                        t.field
                    },
                );
                g.mid(r, self.l("Закрыть", "Close"), 14, t.fg);
            }
        }
    }
}

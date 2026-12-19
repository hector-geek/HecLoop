use super::*;
use Control::*;
use renderer::Canvas;
use theme::Theme;
fn chevron(g: &Canvas, x: i32, y: i32, c: u32) {
    g.line((x - 4, y - 2), (x, y + 2), 2, c);
    g.line((x, y + 2), (x + 4, y - 2), 2, c);
}
fn check(g: &Canvas, x: i32, y: i32, c: u32) {
    g.line((x - 5, y), (x - 1, y + 4), 2, c);
    g.line((x - 1, y + 4), (x + 6, y - 4), 2, c);
}
fn sun(g: &Canvas, x: i32, y: i32, c: u32, bg: u32) {
    g.border(rect(x - 5, y - 5, 11, 11), 6, c, bg);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let p = |k: f32| {
            (
                x + (a.cos() * k).round() as i32,
                y + (a.sin() * k).round() as i32,
            )
        };
        g.line(p(8.), p(11.), 2, c);
    }
}
fn refresh(g: &Canvas, x: i32, y: i32, fg: u32, bg: u32) {
    g.fill(rect(x - 9, y - 9, 18, 18), 9, fg);
    g.fill(rect(x - 7, y - 7, 14, 14), 7, bg);
    g.fill(rect(x + 5, y - 4, 6, 7), 0, bg);
    g.line((x + 2, y - 3), (x + 9, y - 3), 2, fg);
    g.line((x + 8, y - 3), (x + 8, y - 10), 2, fg);
}
pub(super) fn action_color(running: bool, hover: bool) -> u32 {
    match (running, hover) {
        (true, true) => 0xd84355,
        (true, false) => 0xc03144,
        (false, true) => 0x139366,
        _ => 0x0a8057,
    }
}
pub(super) fn play(g: &Canvas, x: i32, y: i32, running: bool, c: u32) {
    if running {
        g.fill(rect(x - 6, y - 6, 12, 12), 2, c)
    } else {
        for j in 0..10 {
            g.fill(rect(x - 5 + j, y - 7 + j * 2 / 3, 2, 14 - j * 4 / 3), 1, c)
        }
    }
}
impl App {
    pub fn paint(&mut self, dc: HDC, r: RECT, regions: &[RECT]) {
        let mut client = unsafe { zeroed() };
        unsafe {
            GetClientRect(self.h, &mut client);
        }
        if client.right < 1 || client.bottom < 1 || self.hidden {
            return;
        }
        if self
            .canvas
            .as_mut()
            .is_none_or(|c| !c.resize(dc, client.right, client.bottom, self.layout.scale))
        {
            self.canvas = Canvas::new(dc, client.right, client.bottom, self.layout.scale);
        }
        if let Some(mut g) = self.canvas.take() {
            let regions = if regions.is_empty() {
                std::slice::from_ref(&r)
            } else {
                regions
            };
            g.paint_regions(dc, regions, |g| self.draw(g));
            self.canvas = Some(g);
        }
    }
    fn draw(&self, g: &Canvas) {
        let t = Theme::new(self.cfg.dark);
        let l = &self.layout;
        let a = l.left;
        let b = l.right;
        let x = a.x;
        let y = a.y - 92;
        let r = b.x;
        let rw = b.w;
        let p = self.cfg.active();
        g.fill(rect(0, 0, l.w + 4, l.h + 4), 0, t.bg);
        if g.visible(l.footer()) {
            g.txt(
                l.footer(),
                self.hint(),
                13,
                if self.notice.is_empty() { t.dim } else { t.red },
            );
        }
        // A lower dropdown can cover part of the footer on a short window.
        if !g.visible(rect(x - 6, y, b.x + b.w - x + 12, a.y + a.h + 4 - y)) && self.popup.is_none()
        {
            return;
        }
        // App mark: three rows of keycaps.
        g.fill(rect(x, y + 22, 40, 40), 11, 0x416bdc);
        for j in 0..3 {
            for k in 0..3 {
                if j == 2 && k == 1 {
                    continue;
                }
                g.fill(
                    rect(
                        x + 8 + k * 9,
                        y + 32 + j * 8,
                        if j == 2 && k == 0 { 15 } else { 6 },
                        5,
                    ),
                    2,
                    0xffffff,
                );
            }
        }
        g.label(
            rect(x + 52, y + 13, 192, 36),
            "TenKeyClicker",
            22,
            t.fg,
            true,
            false,
        );
        g.txt(
            rect(x + 53, y + 44, 180, 24),
            concat!("v", env!("CARGO_PKG_VERSION"), "   /   Windows x64"),
            12,
            t.dim,
        );
        let card = |d: Rect| {
            g.fill(
                rect(d.x, d.y + 2, d.w, d.h),
                14,
                if self.cfg.dark { 0x0b0d10 } else { 0xe5e9ee },
            );
            g.border(d, 14, t.edge, t.card);
        };
        card(a);
        card(rect(r, b.y, rw, 200));
        card(rect(r, b.y + 214, rw, 106));
        card(rect(r, b.y + 334, rw, b.h - 334));
        let title = |x, y, w, label: &str| g.label(rect(x, y, w, 28), label, 17, t.fg, true, false);
        title(
            x + 20,
            a.y + 13,
            230,
            self.l("Клавиши и интервалы", "Keys and intervals"),
        );
        let count = p.rows.iter().filter(|r| r.on).count();
        g.mid(
            rect(x + a.w - 87, a.y + 13, 68, 28),
            &format!("{count} / 10"),
            14,
            t.dim,
        );
        for (c, name) in [
            (On(0), self.l("Вкл.", "On")),
            (Key(0), self.l("Клавиша", "Key")),
            (Interval(0), self.l("Интервал", "Interval")),
            (Hold(0), self.l("Удержание", "Hold")),
        ] {
            let d = l.at(c);
            g.label(
                rect(d.x - 6, a.y + 47, d.w + 12, 26),
                name,
                13,
                t.dim,
                true,
                !matches!(c, Key(_)),
            );
        }
        g.fill(rect(x + 16, a.y + 78, a.w - 32, 1), 0, t.edge);
        title(r + 20, b.y + 14, 145, self.l("Управление", "Controls"));
        let sc = t.status(self.state);
        g.fill(rect(r + rw - 170, b.y + 25, 8, 8), 4, sc);
        g.label(
            rect(r + rw - 156, b.y + 14, 148, 29),
            self.status(),
            14,
            sc,
            true,
            true,
        );
        g.txt(
            rect(r + 20, b.y + 110, rw - 40, 30),
            self.l("Клавиша активации", "Activation key"),
            14,
            t.dim,
        );
        title(
            r + 20,
            b.y + 226,
            rw - 40,
            self.l("Окно / процесс", "Window / process"),
        );
        title(r + 20, b.y + 344, rw - 40, self.l("Настройки", "Settings"));
        for i in 0..10 {
            let row = p.rows[i];
            let d = l.at(On(i));
            let cy = d.y + 17;
            if self
                .hover
                .is_some_and(|c| matches!(c,On(k)|Key(k)|Interval(k)|Hold(k) if k==i))
            {
                g.fill(rect(x + 9, d.y - 3, a.w - 18, 40), 8, t.hover);
            }
            let color = if !row.on {
                if self.cfg.dark { 0x596477 } else { 0xa6aebc }
            } else if row.hold {
                0x528ffc
            } else {
                0x26b680
            };
            g.fill(rect(x + 18, cy - 4, 8, 8), 4, color);
            g.mid(rect(x + 28, d.y, 26, 34), &(i + 1).to_string(), 14, t.dim);
        }
        for &(c, d) in &l.items {
            if !g.visible(d.inset(-3)) {
                continue;
            }
            let enabled = self.available(c);
            let hover = self.hover == Some(c) && enabled;
            let focus = self.focus == Some(c) && (self.keyboard || matches!(c, Interval(_)));
            let fg = if enabled { t.fg } else { t.dim };
            let bg = if self.down == Some(c) {
                t.soft
            } else if hover {
                t.hover
            } else {
                t.field
            };
            let edge = if focus || hover { t.accent } else { t.outline };
            let cx = d.x + d.w / 2;
            let cy = d.y + d.h / 2;
            let box_ = |s: &str| {
                g.border(d, 8, edge, bg);
                g.txt(rect(d.x + 13, d.y, d.w - 42, d.h), s, 15, fg);
                chevron(g, d.x + d.w - 17, cy, t.dim);
            };
            match c {
                On(i) | Hold(i) => {
                    let on = if c == On(i) {
                        p.rows[i].on
                    } else {
                        p.rows[i].hold
                    };
                    let x = if c == On(i) { a.x + 68 } else { cx };
                    let sq = rect(x - 10, cy - 10, 20, 20);
                    g.border(
                        sq,
                        5,
                        if on { 0x4374df } else { edge },
                        if on { 0x4374df } else { bg },
                    );
                    if on {
                        check(g, x, cy, 0xffffff)
                    }
                    if focus {
                        g.fill(rect(x - 10, cy + 13, 20, 2), 1, t.accent)
                    }
                }
                Key(i) => box_(KEYS[p.rows[i].key].0),
                Interval(i) => {
                    g.border(d, 8, edge, bg);
                    let s = if p.rows[i].hold {
                        "—".into()
                    } else if let Some((k, ref s)) = self.interval
                        && k == i
                    {
                        format!("{s}│")
                    } else {
                        p.rows[i].ms.to_string()
                    };
                    g.label(rect(d.x + 6, d.y, d.w - 40, d.h), &s, 15, fg, false, true);
                    g.txt(
                        rect(d.x + d.w - 33, d.y, 30, d.h),
                        self.l("мс", "ms"),
                        13,
                        t.dim,
                    );
                }
                Profile => {
                    g.border(d, 9, edge, bg);
                    g.fill(rect(d.x + 13, cy - 5, 10, 10), 5, t.accent);
                    g.label(
                        rect(d.x + 33, d.y, d.w - 60, d.h),
                        &p.name,
                        15,
                        fg,
                        true,
                        false,
                    );
                    chevron(g, d.x + d.w - 17, cy, t.dim);
                }
                Manage | Theme | Lang | Refresh | Info => {
                    let pressed = self.down == Some(c)
                        || c == Refresh
                            && self.focus == Some(Refresh)
                            && self
                                .popup
                                .as_ref()
                                .is_some_and(|p| p.list == List::Processes);
                    let face = if pressed {
                        t.soft
                    } else if hover {
                        t.hover
                    } else {
                        t.card
                    };
                    g.border(d, 9, edge, face);
                    match c {
                        Manage => {
                            for m in -1..=1 {
                                g.fill(rect(cx - 2 + 7 * m, cy - 2, 4, 4), 2, fg);
                            }
                        }
                        Lang => g.mid(d, self.l("EN", "RU"), 14, fg),
                        Info => g.mid(d, "?", 19, fg),
                        Refresh => refresh(
                            g,
                            cx,
                            cy + pressed as i32,
                            if pressed { t.accent } else { fg },
                            face,
                        ),
                        _ => {
                            if self.cfg.dark {
                                sun(g, cx, cy, fg, face)
                            } else {
                                g.fill(rect(cx - 10, cy - 10, 20, 20), 10, fg);
                                g.fill(rect(cx - 4, cy - 13, 18, 18), 9, face)
                            }
                        }
                    }
                }
                Start => {
                    let col = action_color(self.running, hover);
                    if focus {
                        g.fill(d.inset(-2), 12, t.accent)
                    }
                    g.fill(d, 10, col);
                    g.mid(
                        rect(d.x + 10, d.y, d.w, d.h),
                        self.start_text(),
                        18,
                        0xffffff,
                    );
                    play(g, cx - 37, cy, self.running, 0xffffff);
                }
                Hot => box_(HOT[p.hot].0),
                Process => box_(self.target_name()),
                Setting(i) => {
                    let on = self.option(i);
                    if hover || focus {
                        g.fill(d.inset(1), 6, if focus { t.soft } else { t.hover })
                    }
                    g.txt(
                        rect(d.x + 5, d.y, d.w - 51, d.h),
                        language::setting(i, self.cfg.en),
                        15,
                        fg,
                    );
                    let u = d.x + d.w - 42;
                    g.fill(
                        rect(u, cy - 10, 38, 20),
                        10,
                        if on {
                            0x4374df
                        } else if self.cfg.dark {
                            0x414a5b
                        } else {
                            0xb7bfce
                        },
                    );
                    g.fill(
                        rect(u + if on { 21 } else { 3 }, cy - 7, 14, 14),
                        7,
                        0xffffff,
                    );
                }
            }
        }
        if let Some(p) = &self.popup {
            let d = p.box_;
            g.fill(
                rect(d.x - 2, d.y + 4, d.w + 4, d.h),
                12,
                if self.cfg.dark { 0x090b10 } else { 0xc8ced8 },
            );
            g.border(d, 11, t.outline, t.card);
            let s = if !p.search.is_empty() {
                &p.search
            } else if p.list == List::Processes && p.selected == usize::MAX {
                self.l(
                    "Процесс не найден. Привязка сохранена. Введите для поиска…",
                    "Process not found. Binding kept. Type to search…",
                )
            } else if p.list == List::Manage {
                self.l("Управление профилями", "Manage profiles")
            } else {
                self.l("Введите для поиска…", "Type to search…")
            };
            g.txt(rect(d.x + 16, d.y + 3, d.w - 30, 36), s, 14, t.dim);
            g.fill(rect(d.x + 10, d.y + 40, d.w - 20, 1), 0, t.edge);
            if p.filtered.is_empty() {
                g.txt(
                    rect(d.x + 16, d.y + 44, d.w - 30, 32),
                    self.l("Нет совпадений", "No matches"),
                    14,
                    t.dim,
                )
            }
            for (j, &idx) in p.filtered.iter().enumerate().skip(p.top).take(p.visible) {
                let row = &p.all[idx];
                let y = d.y + 44 + (j - p.top) as i32 * 32;
                if j == p.cursor {
                    g.fill(rect(d.x + 6, y, d.w - 20, 32), 6, t.soft);
                }
                let mut x = d.x + 16;
                if p.list == List::Processes && row.id > 0 {
                    if let Some(icon) = &self.processes[row.id - 1].icon {
                        g.icon(icon.0, rect(x, y + 7, 18, 18))
                    }
                    x += 26;
                }
                let col = if row.id == p.selected {
                    t.accent
                } else if p.list == List::Manage && row.id == 5 {
                    t.red
                } else {
                    t.fg
                };
                g.txt(rect(x, y, d.x + d.w - x - 40, 32), &row.name, 14, col);
                if row.id == p.selected {
                    check(g, d.x + d.w - 29, y + 16, t.accent)
                }
            }
            if p.limit() > 0 {
                g.fill(p.scroll(), 3, t.dim);
            }
        }
        if let Some(panel) = &self.info {
            self.draw_help(g, panel, &t);
        } else if self.rename.is_some() {
            let d = self.modal();
            let x = d.x + 22;
            let y = d.y;
            g.fill(
                d.inset(-6),
                16,
                if self.cfg.dark { 0x0c0d13 } else { 0xc8ced8 },
            );
            g.border(d, 14, t.outline, t.card);
            if let Some(n) = &self.rename {
                title(x, y + 20, 400, self.l("Название профиля", "Profile name"));
                g.txt(
                    rect(x, y + 50, 410, 30),
                    self.l("До 40 символов", "Up to 40 characters"),
                    14,
                    t.dim,
                );
                g.border(
                    rect(x, y + 88, 416, 42),
                    8,
                    t.accent,
                    if n.select { t.soft } else { t.field },
                );
                g.txt(
                    rect(x + 10, y + 88, 396, 42),
                    &format!("{}│", n.p.name),
                    16,
                    t.fg,
                );
                g.mid(
                    rect(x + 140, y + 150, 136, 42),
                    self.l("Отмена", "Cancel"),
                    15,
                    t.dim,
                );
                let ok = rect(x + 278, y + 150, 138, 42);
                g.fill(ok, 8, 0x416bdc);
                g.mid(ok, self.l("Сохранить", "Save"), 15, 0xffffff);
            }
        }
    }
}

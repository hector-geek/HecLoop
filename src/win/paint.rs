use super::*;
use Control::*;
use renderer::Canvas;
use theme::Theme;
pub(super) fn field_label(
    g: &Canvas,
    catalog: Catalog,
    id: usize,
    en: bool,
    width: i32,
    size: i32,
) -> std::borrow::Cow<'static, str> {
    if id == UNASSIGNED {
        return if en {
            "Select a key"
        } else {
            "Выберите клавишу"
        }
        .into();
    }
    // Reserve the mouse glyph and chevron at the minimum window width.
    if catalog == Catalog::Action && !en && width < 205 && (111..=113).contains(&id) {
        return KEYS[id].0.into();
    }
    let label = catalog.label(id, en);
    if !catalog.supports(id) && g.width(&label, size) > width {
        let name = catalog.name(id, en);
        let reason = if en { "legacy" } else { "устар." };
        return format!("{name} · {reason}").into();
    }
    label
}
// A 20-pixel design grid, scaled by the same canvas as the text.
fn mouse_icon(g: &Canvas, src: Source, x: i32, y: i32, c: u32, bg: u32) {
    g.border(rect(x - 7, y - 9, 15, 19), 7, c, bg);
    g.line((x - 6, y), (x + 6, y), 1, c);
    match src {
        Source::Button(vk) => {
            g.line((x, y - 8), (x, y), 1, c);
            let offset = match vk {
                1 => -5,
                2 => 2,
                _ => -1,
            };
            g.fill(
                rect(x + offset, y - 6, if vk == 4 { 3 } else { 4 }, 5),
                2,
                c,
            );
        }
        Source::WheelUp | Source::WheelDown => {
            let dy = if src == Source::WheelUp { -1 } else { 1 };
            g.fill(rect(x - 4, y - 7, 9, 14), 3, bg);
            g.line((x, y - 4 * dy), (x, y + 5 * dy), 2, c);
            for side in [-1, 1] {
                g.line((x + side * 3, y + dy), (x, y + 5 * dy), 2, c);
            }
        }
        _ => {}
    }
}
fn chevron(g: &Canvas, x: i32, y: i32, c: u32, open: f32) {
    let dy = (2. - 4. * open).round() as i32;
    g.line((x - 4, y - dy), (x, y + dy), 2, c);
    g.line((x, y + dy), (x + 4, y - dy), 2, c);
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
pub(super) fn theme_glyph(g: &Canvas, x: i32, y: i32, fg: u32, face: u32, dark: bool) {
    if !dark {
        sun(g, x, y, fg, face);
    } else {
        g.fill(rect(x - 10, y - 10, 20, 20), 10, fg);
        g.fill(rect(x - 4, y - 13, 18, 18), 9, face);
    }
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
    pub fn prime(&mut self) {
        unsafe {
            let mut r = zeroed();
            if GetClientRect(self.h, &mut r) == 0 {
                return;
            }
            let dc = GetDC(self.h);
            if !dc.is_null() {
                self.paint(dc, r, &[]);
                ReleaseDC(self.h, dc);
            }
        }
    }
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
            let recovered = g.recover(dc);
            if !self.layout.brand_measured || recovered {
                self.layout.align_profile(g.text_width(NAME, 27, true));
            }
            let was_direct = g.direct();
            g.paint_regions(dc, regions, |g| self.draw(g));
            if recovered || was_direct != g.direct() {
                self.redraw()
            }
            self.canvas = Some(g);
        }
    }
    fn draw(&self, g: &Canvas) {
        let now = std::time::Instant::now();
        let level = |key, on| self.motion.value(key, on, now);
        let t = Theme::transition(level(Part::Palette, self.cfg.dark));
        if let Some(panel) = &self.info
            && g.inside(self.layout.help().inset(15))
        {
            self.draw_help(g, panel, &t);
            return;
        }
        if self.profile_dialog.is_some() {
            g.dim
                .set(level(Part::Dialog, true) * if self.cfg.dark { 0.44 } else { 0.28 });
        }
        let l = &self.layout;
        let a = l.left;
        let b = l.right;
        let x = a.x;
        let r = b.x;
        let rw = b.w;
        let p = self.cfg.active();
        g.fill(rect(0, 0, l.w + 4, l.h + 4), 0, t.bg);
        let foot = l.footer();
        if g.visible(foot) && !self.hint().is_empty() {
            let error = !self.notice.is_empty() || self.interval_invalid;
            let custom = if !error
                && let Some(Interval(i)) = if self.keyboard {
                    self.focus
                } else {
                    self.motion.hint
                }
                && p.low_load()
                && !p.rows[i].hold
            {
                let saved = p.rows[i].ms;
                let base = p.rows[i].effective_ms(true);
                let (lo, hi) = interval_bounds(saved);
                let lock = if p.requires_low_load() {
                    self.l(" · Смените цель PoE", " · Change PoE target")
                } else {
                    ""
                };
                Some(if self.cfg.en {
                    format!(
                        "Low load on · Min 500 ms · {base} ms ({lo}–{hi}) · Off · {saved} ms{lock}"
                    )
                } else {
                    format!(
                        "Низкая нагрузка · Мин. 500 мс · {base} мс ({lo}–{hi}) · Без неё {saved} мс{lock}"
                    )
                })
            } else {
                None
            };
            let fade = |color| {
                if !error {
                    blend(t.bg, color, level(Part::Footer, true))
                } else {
                    color
                }
            };
            g.border(
                foot,
                10,
                fade(blend(t.edge, t.accent, 0.24)),
                fade(blend(t.card, t.soft, 0.46)),
            );
            let (cx, cy) = (foot.x + 23, foot.y + foot.h / 2);
            let blue = if self.cfg.dark { 0x7faeff } else { 0x2562cb };
            let blue = fade(blue);
            g.border(rect(cx - 10, cy - 10, 20, 20), 10, blue, fade(t.soft));
            g.fill(rect(cx - 1, cy - 5, 3, 3), 2, blue);
            g.fill(rect(cx - 1, cy, 3, 6), 1, blue);
            let msg = custom.as_deref().unwrap_or_else(|| self.hint());
            let ink = fade(if error { t.red } else { t.fg });
            let width = foot.w - 55;
            if g.width(msg, 15) > width {
                let last = msg
                    .match_indices(' ')
                    .map(|(i, _)| i)
                    .take_while(|&i| g.width(&msg[..i], 14) <= width)
                    .last()
                    .unwrap_or(msg.len());
                for (i, line) in [&msg[..last], msg[last..].trim_start()]
                    .into_iter()
                    .enumerate()
                {
                    g.txt(
                        rect(cx + 20, foot.y + 19 * i as i32, width, 19),
                        line,
                        14,
                        ink,
                    )
                }
            } else {
                g.txt(rect(cx + 20, foot.y, width, foot.h), msg, 15, ink)
            }
        }
        if g.visible(rect(0, 0, l.w, 72)) {
            g.icon(self.tray.icon(1, 42, l.scale), rect(22, 15, 42, 42));
            g.label(rect(74, 14, 134, 44), NAME, 27, t.fg, true, false);
            g.fill(rect(l.w - 169, 20, 1, 32), 0, t.outline);
            let mark = if self.keyboard {
                self.focus
            } else {
                self.hover
            };
            for (first, pos) in [
                (Theme(false), level(Part::Palette, self.cfg.dark)),
                (Lang(false), self.lang_position()),
            ] {
                let mut d = l.at(first);
                d.w *= 2;
                segments(g, d, &t, first, pos, mark, self.keyboard);
            }
        }

        let card = |d: Rect| {
            if g.inside(d.inset(16)) {
                g.fill(d, 0, t.card);
                return;
            }
            g.fill(
                rect(d.x, d.y + 2, d.w, d.h),
                14,
                if self.cfg.dark { 0x0b0d10 } else { 0xe5e9ee },
            );
            g.border(d, 14, t.edge, t.card);
        };
        card(l.settings);
        for (i, d) in l.groups.iter().enumerate() {
            band(g, *d, i, self.cfg.en, &t)
        }
        g.wash.set((0, 0.));
        card(a);
        card(b);
        card(l.process_card);
        if let Some((track, thumb)) = l.scrollbar() {
            g.fill(track, 3, t.field);
            g.fill(thumb, 3, t.dim);
        }
        g.fill(rect(0, 71, l.w, 1), 0, t.edge);
        g.fill(rect(0, l.footer().y - 2, l.w, 1), 0, t.edge);
        let title = |x: i32, y: i32, w: i32, label: &str, icon: usize| {
            let (cx, cy) = (x + 8, y + 14);
            let line = |u, v, a, b| g.line((cx + u, cy + v), (cx + a, cy + b), 1, t.accent);
            match icon {
                0 => {
                    g.border(rect(cx - 8, cy - 6, 17, 13), 2, t.accent, t.card);
                    for dx in [-5, -2, 1, 4] {
                        for dy in [-3, 0] {
                            line(dx, dy, dx + 1, dy)
                        }
                    }
                    line(-4, 3, 4, 3);
                }
                1 => {
                    for (dx, dy) in [(-3, -5), (4, 0), (-1, 5)] {
                        line(-7, dy, 7, dy);
                        g.border(rect(cx + dx - 2, cy + dy - 2, 5, 5), 2, t.accent, t.card);
                    }
                }
                _ => {
                    g.border(rect(cx - 6, cy - 6, 13, 13), 6, t.accent, t.card);
                    for j in [-1, 1] {
                        line(j * 4, 0, j * 9, 0);
                        line(0, j * 4, 0, j * 9);
                    }
                }
            }
            g.label(rect(x + 26, y, w - 26, 28), label, 17, t.fg, true, false)
        };
        title(x + 20, a.y + 13, 210, self.l("Действия", "Actions"), 0);
        let total = l.counter();
        if g.visible(total) {
            g.mid(
                total,
                &format!(
                    "{} / {} {}",
                    p.enabled_rows(),
                    p.rows.len(),
                    self.l("вкл.", "on")
                ),
                14,
                t.dim,
            );
        }
        g.mid(rect(x + 25, a.y + 47, 29, 26), "№", 13, t.dim);
        for (c, name) in [
            (On(0), self.l("Вкл.", "On")),
            (Key(0), self.l("Действие", "Action")),
            (Interval(0), self.l("Интервал", "Interval")),
            (Hold(0), self.l("Удержание", "Hold")),
        ] {
            let d = l.at(c);
            g.label(
                if c == On(0) {
                    rect(x + 45, a.y + 47, 46, 26)
                } else {
                    rect(d.x + 2, a.y + 47, d.w - 4, 26)
                },
                name,
                13,
                t.dim,
                true,
                !matches!(c, Key(_)),
            );
        }
        g.fill(rect(x + 16, a.y + 78, a.w - 32, 1), 0, t.edge);
        title(r + 16, b.y + 9, 151, self.l("Управление", "Controls"), 1);
        let run = level(Part::Run, self.running);
        let sc = blend(t.dim, t.status(self.state), run);
        g.fill(
            rect(r + rw - 168, b.y + 9, 150, 28),
            14,
            blend(t.card, sc, 0.1),
        );
        g.fill(rect(r + rw - 157, b.y + 19, 8, 8), 4, sc);
        g.label(
            rect(r + rw - 147, b.y + 9, 128, 28),
            self.status(),
            14,
            sc,
            true,
            true,
        );
        g.txt(
            rect(r + 20, l.at(Hot).y - 26, rw - 40, 25),
            self.l("Клавиша активации", "Activation key"),
            14,
            t.dim,
        );
        let py = l.at(Process).y - 31;
        title(
            r + 18,
            py,
            rw - 36,
            self.l("Окно / процесс", "Window / process"),
            2,
        );
        // A fading row is paint data only. It has no entry in the live hit map.
        let ghost = self.reflow.as_ref().and_then(|flow| {
            let (i, row) = flow.removed?;
            let old = &flow.from;
            let d = old.at(Key(i));
            let alpha = old.opacity[i]
                * Reflow::deleted_alpha(
                    now.saturating_duration_since(flow.start).as_millis() as u32
                );
            (alpha > 0.
                && d.y >= a.y + 80
                && d.y + d.h <= a.y + a.h
                && !(0..l.count).any(|k| l.opacity[k] > 0. && l.at(Key(k)).overlaps(d)))
            .then_some((i, row, old, alpha))
        });
        let live = p
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| (i, *row, l, l.opacity[i]));
        for (i, row, geometry, alpha) in ghost.into_iter().chain(live) {
            let d = geometry.at(On(i));
            let cy = d.y + 17;
            let line = rect(x + 9, d.y - 1, a.w - 18, 36);
            if !g.visible(line) || alpha <= 0. {
                continue;
            }
            g.wash.set((t.card, 1. - alpha));
            let hot = if std::ptr::eq(geometry, l) {
                level(
                    Part::Row(i),
                    self.hover.and_then(hecloop::motion::row) == Some(i),
                )
            } else {
                0.
            };
            if hot > 0. {
                g.fill(line, 8, blend(t.card, t.hover, hot));
            }
            let color = if !row.on {
                if self.cfg.dark { 0x596477 } else { 0xa6aebc }
            } else if row.hold {
                0x528ffc
            } else {
                0x26b680
            };
            if i > geometry.first && d.y - geometry.step / 2 + 17 > a.y + 80 {
                g.fill(rect(x + 16, cy - geometry.step / 2, a.w - 32, 1), 0, t.edge);
            }
            g.fill(
                rect(x + 17, cy - 4, 8, 8),
                if row.hold { 1 } else { 4 },
                color,
            );
            g.mid(rect(x + 28, d.y, 26, 34), &(i + 1).to_string(), 14, t.dim);
        }
        let fading = ghost.into_iter().flat_map(|(i, row, old, alpha)| {
            [On(i), Key(i), Interval(i), Hold(i)].map(|c| (c, old.at(c), Some(row), alpha))
        });
        let active = l.items.iter().map(|&(c, d)| {
            let alpha = hecloop::motion::row(c).map_or(1., |i| l.opacity[i]);
            (c, d, None, alpha)
        });
        for (c, d, removed, alpha) in fading.chain(active) {
            if alpha <= 0. || !g.visible(d.inset(-3)) {
                continue;
            }
            let live = removed.is_none();
            let item = |i: usize| removed.unwrap_or_else(|| p.rows[i]);
            g.wash.set((t.card, 1. - alpha));
            let locked = c == Setting(LOW_LOAD_SETTING) && p.requires_low_load();
            let enabled = removed.map_or_else(
                || self.available(c) || locked,
                |r| Self::row_available(c, r),
            );
            let hover = live && self.hover == Some(c) && enabled;
            let focus =
                live && self.focus == Some(c) && (self.keyboard || matches!(c, Interval(_)));
            let fg = if enabled { t.fg } else { t.dim };
            let heat = if live && enabled {
                level(Part::Hover(c), hover)
            } else {
                0.
            };
            let pressure = if live {
                level(Part::Press(c), self.down == Some(c))
            } else {
                0.
            };
            let bg = blend(blend(t.field, t.hover, heat), t.soft, pressure);
            let edge = if focus {
                t.accent
            } else {
                blend(t.outline, t.accent, heat)
            };
            let cx = d.x + d.w / 2;
            let cy = d.y + d.h / 2;
            let arrow = if live && self.popup.is_some() && self.focus == Some(c) {
                level(Part::Menu, true)
            } else {
                0.
            };
            let box_ = |s: &str, src: Option<Source>| {
                g.border(d, 8, edge, bg);
                let mut inset = 13;
                if let Some(
                    icon @ (Source::Button(1 | 2 | 4) | Source::WheelUp | Source::WheelDown),
                ) = src
                {
                    mouse_icon(g, icon, d.x + 20, cy, fg, bg);
                    inset = 38;
                }
                g.txt(rect(d.x + inset, d.y, d.w - inset - 29, d.h), s, 15, fg);
                chevron(g, d.x + d.w - 17, cy, t.dim, arrow);
            };
            match c {
                Counter => (),
                Add | Subtract => {
                    let ink = if enabled {
                        fg
                    } else {
                        blend(t.dim, t.field, 0.55)
                    };
                    g.border(d, 7, edge, bg);
                    g.line((cx - 6, cy), (cx + 6, cy), 2, ink);
                    if c == Add {
                        g.line((cx, cy - 6), (cx, cy + 6), 2, ink)
                    }
                }
                Remove(i) => {
                    let amount = if focus {
                        1.
                    } else {
                        level(
                            Part::Row(i),
                            self.hover.and_then(hecloop::motion::row) == Some(i),
                        )
                    };
                    if amount > 0. {
                        if focus {
                            g.border(d.inset(2), 6, t.accent, t.hover)
                        }
                        let paper = blend(t.card, t.hover, amount);
                        let ink = blend(
                            paper,
                            if hover || focus {
                                t.red
                            } else if enabled {
                                t.dim
                            } else {
                                t.outline
                            },
                            amount,
                        );
                        action_icon(g, 5, cx, cy, ink, paper)
                    }
                }
                On(i) | Hold(i) => {
                    let on = if c == On(i) { item(i).on } else { item(i).hold };
                    let x = if c == On(i) { a.x + 68 } else { cx };
                    let sq = rect(x - 10, cy - 10, 20, 20);
                    let mark = if live {
                        level(Part::Toggle(c), on)
                    } else {
                        u8::from(on) as f32
                    };
                    let ink = if c == On(i) { 0x087f63 } else { 0x3269df };
                    let face = blend(bg, ink, mark);
                    g.border(sq, 6, blend(edge, ink, mark), face);
                    if mark > 0. {
                        check(g, x, cy, blend(face, 0xffffff, mark))
                    }
                    if focus {
                        g.fill(rect(x - 10, cy + 13, 20, 2), 1, t.accent)
                    }
                }
                Key(i) => {
                    let id = item(i).key;
                    if id == UNASSIGNED {
                        box_(self.l("Выберите клавишу", "Select a key"), None);
                        continue;
                    }
                    box_(
                        &field_label(g, Catalog::Action, id, self.cfg.en, d.w - 42, 15),
                        Catalog::Action.source(id),
                    )
                }
                Interval(i) => {
                    let invalid = live
                        && self.interval_invalid
                        && self.interval.as_ref().is_some_and(|(k, _)| *k == i);
                    g.border(d, 8, if invalid { t.red } else { edge }, bg);
                    if item(i).hold {
                        g.mid(d, "—", 15, t.dim);
                        continue;
                    }
                    let value = rect(d.x + 9, d.y, d.w - 44, d.h);
                    if let Some((k, ref e)) = self.interval
                        && live
                        && k == i
                    {
                        draw_edit(
                            g,
                            &t,
                            value,
                            EditView {
                                value: &e.text,
                                points: &e.points,
                                caret: e.caret,
                                anchor: e.anchor,
                                focused: focus,
                                placeholder: "",
                                size: 15,
                            },
                        )
                    } else {
                        g.label(
                            value,
                            &item(i).effective_ms(p.low_load()).to_string(),
                            15,
                            fg,
                            false,
                            true,
                        )
                    }
                    g.txt(
                        rect(d.x + d.w - 33, d.y, 30, d.h),
                        self.l("мс", "ms"),
                        13,
                        t.dim,
                    );
                }
                Profile => {
                    g.border(d, 9, edge, bg);
                    if self.badge == Badge::Neutral {
                        g.fill(rect(d.x + 13, cy - 5, 10, 10), 5, t.accent)
                    } else {
                        profile_icon(g, self.badge, d.x + 18, cy, t.accent, bg)
                    }
                    g.label(
                        rect(d.x + 33, d.y, d.w - 60, d.h),
                        &fit(g, &p.name, 15, true, d.w - 60),
                        15,
                        fg,
                        true,
                        false,
                    );
                    chevron(g, d.x + d.w - 17, cy, t.dim, arrow);
                }
                Lang(_) | Theme(_) => {}
                Minimize | Maximize | Close => {
                    let hot = if focus || self.down == Some(c) {
                        1.
                    } else {
                        heat
                    };
                    let ink = if c == Close {
                        blend(fg, 0xffffff, hot)
                    } else {
                        fg
                    };
                    let face = blend(t.bg, if c == Close { 0xc93647 } else { t.hover }, hot);
                    g.border(d, 8, if focus { t.accent } else { face }, face);
                    match c {
                        Minimize => g.line((cx - 7, cy), (cx + 7, cy), 2, ink),
                        Close => {
                            g.line((cx - 6, cy - 6), (cx + 6, cy + 6), 2, ink);
                            g.line((cx + 6, cy - 6), (cx - 6, cy + 6), 2, ink)
                        }
                        _ if unsafe { IsZoomed(self.h) } != 0 => {
                            g.border(rect(cx - 4, cy - 8, 12, 12), 2, ink, face);
                            g.border(rect(cx - 8, cy - 4, 12, 12), 2, ink, face);
                        }
                        _ => g.border(rect(cx - 7, cy - 7, 14, 14), 2, ink, face),
                    }
                }
                Manage | Info => {
                    let face = blend(blend(t.card, t.hover, heat), t.soft, pressure);
                    g.border(d, 9, edge, face);
                    match c {
                        Manage => {
                            for m in -1..=1 {
                                g.fill(rect(cx - 2 + 7 * m, cy - 2, 4, 4), 2, fg);
                            }
                        }

                        Info => {
                            g.mid(d, "?", 19, fg);
                            if self.updates.ready.is_some() {
                                g.fill(rect(d.x + d.w - 12, d.y + 5, 7, 7), 4, t.green);
                            }
                        }
                        _ => unreachable!(),
                    }
                }
                Start => {
                    let face = |on| blend(action_color(on, false), action_color(on, true), heat);
                    let col = blend(
                        blend(face(false), face(true), run),
                        0x000000,
                        0.14 * pressure,
                    );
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
                Hot => box_(
                    &field_label(g, Catalog::Activation, p.hot, self.cfg.en, d.w - 42, 15),
                    Catalog::Activation.source(p.hot),
                ),
                Process => box_(self.target_name(), None),
                Setting(i) => {
                    let on = self.option(i);
                    let face = if focus {
                        t.soft
                    } else if i < LOW_LOAD_SETTING && on {
                        blend(t.card, t.soft, 0.56 + heat * 0.35)
                    } else {
                        blend(t.card, t.hover, heat)
                    };
                    if heat > 0. || focus || i < LOW_LOAD_SETTING && on {
                        g.fill(d.inset(1), 6, face)
                    }
                    tray::glyph(
                        g,
                        i + tray::FIRST_SETTING,
                        d.x + 15,
                        cy,
                        if on && enabled { t.accent } else { t.dim },
                        face,
                    );
                    g.txt(
                        rect(d.x + 32, d.y, d.w - 78, d.h),
                        language::setting(i, self.cfg.en),
                        15,
                        fg,
                    );
                    let u = d.x + d.w - 42;
                    if locked {
                        lock(g, u - 18, cy, cyan(&t), face)
                    }
                    let pos = level(Part::Toggle(c), on);
                    g.fill(
                        rect(u, cy - 10, 38, 20),
                        10,
                        blend(
                            if self.cfg.dark { 0x414a5b } else { 0xb7bfce },
                            0x4374df,
                            pos,
                        ),
                    );
                    g.fill(
                        rect(u + 3 + (pos * 18.).round() as i32, cy - 7, 14, 14),
                        7,
                        0xffffff,
                    );
                }
            }
        }
        g.wash.set((0, 0.));
        if let Some(p) = self.popup.as_ref().or(self.closing.as_ref()) {
            let open = level(Part::Menu, self.popup.is_some());
            let mut d = p.box_;
            let height = p.visible_height(now);
            d.h = height - ((1. - open) * 12.).round() as i32;
            g.wash.set((t.card, (1. - open) * 0.5));
            g.fill(
                rect(d.x - 2, d.y + 4, d.w + 4, d.h),
                12,
                if self.cfg.dark { 0x090b10 } else { 0xc8ced8 },
            );
            g.border(d, 11, blend(t.edge, t.outline, open), t.card);
            if p.list == List::Manage {
                for (i, action) in p.all.iter().enumerate() {
                    let r = p.action(i);
                    if matches!(i, 3 | 5) {
                        g.fill(rect(r.x + 8, r.y - 5, r.w - 16, 1), 0, t.edge)
                    }
                    let disabled = p.disabled(i);
                    let deletion = if p.row.is_some() { i == 3 } else { i == 5 };
                    let active = i == p.cursor && !disabled;
                    let face = if !active {
                        t.card
                    } else if deletion {
                        blend(t.card, t.red, 0.13)
                    } else {
                        t.hover
                    };
                    let color = if disabled {
                        blend(t.dim, t.card, 0.4)
                    } else if deletion {
                        t.red
                    } else {
                        t.fg
                    };
                    if active {
                        g.fill(r, 7, blend(t.card, face, open))
                    }
                    let ink = if disabled || deletion {
                        color
                    } else {
                        t.accent
                    };
                    if p.row.is_some() && matches!(i, 1 | 2) {
                        chevron(g, r.x + 22, r.y + 19, ink, if i == 1 { 1. } else { 0. })
                    } else {
                        action_icon(
                            g,
                            if deletion {
                                5
                            } else if p.row.is_some() {
                                1
                            } else {
                                i
                            },
                            r.x + 22,
                            r.y + 19,
                            ink,
                            face,
                        );
                    }
                    g.txt(rect(r.x + 44, r.y, r.w - 48, r.h), &action.name, 15, color);
                }
                return;
            }
            self.draw_picker(g, p, &t, d);
            g.wash.set((0, 0.));
        }
        if let Some(panel) = &self.info {
            self.draw_help(g, panel, &t);
        } else if let Some(n) = &self.profile_dialog {
            g.dim.set(0.);
            self.draw_dialog(g, n, &t);
        } else if let Some((d, label, Some(start))) = self.tip
            && self.popup.is_none()
            && g.visible(d)
        {
            let f = (start.elapsed().as_secs_f32() / 0.125).min(1.);
            let base = t.bg;
            let f = hecloop::motion::ease(f);
            let tip = d;
            g.border(tip, 7, blend(base, t.outline, f), blend(base, t.hover, f));
            g.label(tip, label, 14, blend(base, t.fg, f), false, true)
        }
    }
    fn draw_dialog(&self, g: &Canvas, n: &ProfileDialog, t: &Theme) {
        let d = self.modal();
        let [field, cancel, ok, close] = n.parts(d);
        let x = d.x + 24;
        let y = d.y;
        let heading = match n.action {
            0 => self.l("Создать профиль", "New profile"),
            1 => self.l("Дублировать профиль", "Duplicate profile"),
            2 => self.l("Переименовать профиль", "Rename profile"),
            3 => self.l("Импортировать профиль", "Import profile"),
            _ => self.l("Удалить профиль?", "Delete profile?"),
        };
        g.fill(
            rect(d.x - 3, d.y - 2, d.w + 6, d.h + 7),
            16,
            if self.cfg.dark { 0x0b0d12 } else { 0x969ca6 },
        );
        g.border(d, 14, t.outline, t.card);
        let offset = if n.deleting() { 36 } else { 0 };
        g.label(
            rect(x + offset, y + 14, 334, 38),
            heading,
            20,
            t.fg,
            true,
            false,
        );
        if n.hover == Some(3) {
            g.fill(close, 7, t.hover)
        }
        for sign in [-1, 1] {
            g.line(
                (close.x + 13, close.y + 18 - sign * 5),
                (close.x + 23, close.y + 18 + sign * 5),
                2,
                t.dim,
            );
        }
        let error = n.error(&self.cfg);
        if n.deleting() {
            action_icon(g, 5, x + 11, y + 33, t.red, t.card);
            let mut cut = n.p.name.len();
            while g.width(&n.p.name[..cut], 16) > 456 {
                cut = n.p.name[..cut]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i)
            }
            g.txt(rect(x, y + 60, 460, 26), &n.p.name[..cut], 16, t.fg);
            g.txt(rect(x, y + 84, 460, 26), &n.p.name[cut..], 16, t.fg);
            g.txt(
                rect(x, y + 115, 460, 30),
                self.l(
                    "Профиль и его настройки будут удалены безвозвратно.",
                    "This permanently deletes the profile and its settings.",
                ),
                15,
                t.dim,
            );
        } else {
            g.border(
                field,
                8,
                if n.focus == 0 { t.accent } else { t.outline },
                t.field,
            );
            profile_icon(
                g,
                n.badge,
                field.x + 20,
                field.y + field.h / 2,
                t.dim,
                t.field,
            );
            let label = rect(field.x + 39, field.y, field.w - 51, field.h);
            let value = &n.p.name;
            draw_edit(
                g,
                t,
                label,
                EditView {
                    value,
                    points: &n.positions,
                    caret: n.cursor,
                    anchor: n.anchor,
                    focused: n.focus == 0,
                    placeholder: self.l("Введите название профиля…", "Enter a profile name…"),
                    size: 16,
                },
            );
            g.mid(
                rect(x + 338, y + 17, 80, 30),
                &format!("{} / 40", value.encode_utf16().count()),
                14,
                t.dim,
            );
            if let Some(issue) = &error
                && (n.edited || !value.is_empty())
            {
                let hint = match issue {
                    _ if n.overflow => self.l(
                        "Название слишком длинное. Максимум — 40.",
                        "The name is too long. The limit is 40.",
                    ),
                    Issue::Duplicate => self.l(
                        "Профиль с таким названием уже есть.",
                        "A profile with this name already exists.",
                    ),
                    Issue::Full => language::issue(Issue::Full, self.cfg.en),
                    _ if value.trim().is_empty() => self.l(
                        "Название не может быть пустым или из пробелов.",
                        "Enter a name that is not blank.",
                    ),
                    _ => self.l(
                        "Проверьте символы в названии.",
                        "Check the characters in the name.",
                    ),
                };
                g.txt(rect(x, y + 115, 460, 30), hint, 14, t.red);
            }
        }
        for (i, r) in [(1, cancel), (2, ok)] {
            let hover = n.hover == Some(i);
            let disabled = i == 2 && error.is_some();
            let face = if disabled {
                t.hover
            } else if i == 1 {
                if hover { t.hover } else { t.field }
            } else if n.deleting() {
                action_color(true, hover)
            } else if hover {
                0x4374df
            } else {
                0x325fcd
            };
            let label = if i == 1 {
                self.l("Отмена", "Cancel")
            } else if n.deleting() {
                self.l("Удалить", "Delete")
            } else {
                self.l("Сохранить", "Save")
            };
            if n.focus == i {
                g.border(r.inset(-3), 10, t.accent, t.card)
            }
            g.border(r, 8, if i == 1 { t.outline } else { face }, face);
            g.mid(
                r,
                label,
                15,
                if disabled {
                    t.dim
                } else if i == 1 {
                    t.fg
                } else {
                    0xffffff
                },
            );
        }
    }
}

pub(super) fn blend(from: u32, to: u32, f: f32) -> u32 {
    let channel = |n: u32| {
        let x = ((from >> n) & 255) as f32;
        let y = ((to >> n) & 255) as f32;
        ((x + (y - x) * f).round() as u32) << n
    };
    channel(0) | channel(8) | channel(16)
}
pub(super) fn segments(
    g: &Canvas,
    d: Rect,
    t: &Theme,
    first: Control,
    pos: f32,
    focus: Option<Control>,
    keyboard: bool,
) {
    let width = d.w / 2;
    g.border(d, 9, t.outline, t.field);
    let theme = matches!(first, Control::Theme(_));
    let mark = match (first, focus) {
        (Control::Theme(_), Some(Control::Theme(i)))
        | (Control::Lang(_), Some(Control::Lang(i))) => Some(i),
        _ => None,
    };
    let part = |en: bool| rect(d.x + width * en as i32, d.y, width, d.h);
    if let Some(en) = mark {
        g.fill(part(en).inset(3), 7, t.hover)
    }
    g.fill(
        rect(d.x + (pos * width as f32).round() as i32, d.y, width, d.h).inset(3),
        7,
        0x3568d6,
    );
    for (en, label) in [(false, "RU"), (true, "EN")] {
        let r = part(en);
        let active = if en { pos >= 0.5 } else { pos < 0.5 };
        let ink = if active {
            0xffffff
        } else if mark == Some(en) {
            t.fg
        } else {
            t.dim
        };
        if theme {
            let face = if active {
                0x3568d6
            } else if mark == Some(en) {
                t.hover
            } else {
                t.field
            };
            theme_glyph(g, r.x + r.w / 2, r.y + r.h / 2, ink, face, en);
        } else {
            g.label(r, label, 14, ink, active, true);
        }
        if keyboard && mark == Some(en) {
            g.fill(rect(r.x + 14, r.y + r.h - 7, width - 28, 2), 1, ink)
        }
    }
}
fn action_icon(g: &Canvas, i: usize, x: i32, y: i32, ink: u32, face: u32) {
    let line = |a, b, c, d| g.line((x + a, y + b), (x + c, y + d), 2, ink);
    let frame = |a, b, w, h| g.border(rect(x + a, y + b, w, h), 3, ink, face);
    match i {
        0 => {
            frame(-9, -9, 19, 19);
            line(-5, 0, 5, 0);
            line(0, -5, 0, 5)
        }
        1 => {
            frame(-9, -9, 14, 14);
            frame(-4, -4, 14, 14)
        }
        2 => {
            line(-8, 8, -6, 2);
            line(-6, 2, 5, -9);
            line(5, -9, 9, -5);
            line(9, -5, -2, 6);
            line(-2, 6, -8, 8);
            line(2, -6, 6, -2)
        }
        3 | 4 => {
            let k = if i == 3 { 1 } else { -1 };
            line(0, -9, 0, 4);
            let end = if i == 3 { 4 } else { -9 };
            line(-5, end - k * 5, 0, end);
            line(0, end, 5, end - k * 5);
            line(-9, 3, -9, 9);
            line(-9, 9, 9, 9);
            line(9, 9, 9, 3)
        }
        _ => {
            frame(-7, -5, 15, 15);
            line(-10, -6, 10, -6);
            line(-3, -9, 3, -9);
            line(-2, -2, -2, 6);
            line(3, -2, 3, 6)
        }
    }
}

// A single 16 DIP outline shared by settings, the tray and Help.
pub(super) fn leaf(g: &Canvas, x: i32, y: i32, ink: u32) {
    let path = [
        (-5, 4),
        (-6, 1),
        (-5, -2),
        (-3, -4),
        (0, -5),
        (4, -6),
        (7, -7),
        (6, 0),
        (5, 3),
        (3, 5),
        (0, 6),
        (-3, 6),
        (-5, 4),
    ];
    for pair in path.windows(2) {
        g.stroke(
            (x + pair[0].0, y + pair[0].1),
            (x + pair[1].0, y + pair[1].1),
            1.5,
            ink,
            true,
        );
    }
    g.stroke((x - 7, y + 7), (x + 3, y - 3), 1.5, ink, true);
}

pub(super) fn profile_icon(g: &Canvas, badge: Badge, x: i32, y: i32, c: u32, bg: u32) {
    match badge {
        Badge::Neutral => {
            g.border(rect(x - 4, y - 8, 8, 8), 4, c, bg);
            g.border(rect(x - 7, y + 1, 14, 6), 3, c, bg);
        }
        _ => tray::glyph(
            g,
            tray::FIRST_SETTING + if badge == Badge::Poe { 1 } else { 2 },
            x,
            y,
            c,
            bg,
        ),
    }
}

struct EditView<'a> {
    value: &'a str,
    points: &'a RefCell<Vec<(usize, i32)>>,
    caret: usize,
    anchor: usize,
    focused: bool,
    placeholder: &'a str,
    size: i32,
}
fn draw_edit(g: &Canvas, t: &Theme, label: Rect, v: EditView<'_>) {
    let mut points = v.points.borrow_mut();
    if points.is_empty() {
        for i in v
            .value
            .char_indices()
            .map(|(i, _)| i)
            .chain([v.value.len()])
        {
            points.push((i, g.width(&v.value[..i], v.size)));
        }
    }
    let caret = points.iter().position(|&(i, _)| i == v.caret).unwrap_or(0);
    let begin = points
        .iter()
        .position(|&(_, px)| points[caret].1 - px <= label.w - 3)
        .unwrap_or(0);
    let shift = label.x - points[begin].1;
    for (_, px) in points.iter_mut() {
        *px += shift
    }
    let end = points
        .iter()
        .rposition(|&(_, px)| px <= label.x + label.w - 2)
        .unwrap_or(begin);
    let cx = points[caret].1;
    let h = v.size + 5;
    let y = label.y + (label.h - h) / 2;
    if v.focused && v.caret != v.anchor {
        let ax = points
            .iter()
            .find(|&&(i, _)| i == v.anchor)
            .map_or(cx, |&(_, px)| px.clamp(label.x, label.x + label.w));
        g.fill(rect(ax.min(cx), y, (ax - cx).abs(), h), 2, t.soft);
    }
    if v.value.is_empty() {
        g.txt(label, v.placeholder, v.size, t.dim)
    } else {
        g.txt(
            label,
            &v.value[points[begin].0..points[end].0],
            v.size,
            t.fg,
        )
    }
    if v.focused {
        g.fill(rect(cx, y, 1, h), 0, t.fg)
    }
}

pub(super) fn cyan(t: &Theme) -> u32 {
    if t.card < 0x808080 {
        0x7dcaff
    } else {
        0x146297
    }
}
fn tint(t: &Theme) -> u32 {
    blend(t.card, cyan(t), 0.12)
}
pub(super) fn band(g: &Canvas, d: Rect, i: usize, en: bool, t: &Theme) {
    g.fill(d, 6, t.soft);
    g.label(
        rect(d.x + 10, d.y, d.w - 16, d.h),
        language::category(i, en),
        13,
        t.accent,
        true,
        false,
    );
}
pub(super) fn lock(g: &Canvas, x: i32, y: i32, c: u32, face: u32) {
    g.border(rect(x - 4, y - 7, 9, 10), 4, c, face);
    g.border(rect(x - 6, y - 2, 13, 9), 2, c, face);
    g.fill(rect(x - 1, y + 1, 3, 3), 1, c);
}
fn category_icon(g: &Canvas, group: hecloop::search::Category, x: i32, y: i32, t: &Theme) {
    use hecloop::search::Category::*;
    let c = cyan(t);
    let line = |a, b, d, e| g.line((x + a, y + b), (x + d, y + e), 1, c);
    match group {
        Mouse => {
            g.border(rect(x - 6, y - 8, 13, 17), 6, c, tint(t));
            line(-5, 0, 5, 0);
            line(0, -7, 0, 0)
        }
        Controls => {
            g.border(rect(x - 11, y - 7, 23, 15), 3, c, tint(t));
            g.label(rect(x - 10, y - 7, 21, 15), "Ctrl", 10, c, true, true)
        }
        Numbers | Letters | Symbols => {
            let label = match group {
                Numbers => "123",
                Letters => "ABC",
                _ => "#",
            };
            g.label(rect(x - 13, y - 10, 26, 20), label, 11, c, true, true)
        }
        Functions => {
            g.border(rect(x - 9, y - 6, 19, 13), 2, c, tint(t));
            for k in [-6, -2, 2, 6] {
                line(k, -3, k, -1)
            }
            line(-4, 3, 4, 3)
        }
        Navigation | System => {
            for s in [-1, 1] {
                line(0, 0, 8 * s, 0);
                line(0, 0, 0, 8 * s);
                for v in [-3, 3] {
                    line(8 * s, 0, 5 * s, v);
                    line(0, 8 * s, v, 5 * s)
                }
            }
        }
        Numpad => {
            for i in [-5, 0, 5] {
                for j in [-5, 0, 5] {
                    g.fill(rect(x + i - 1, y + j - 1, 3, 3), 1, c)
                }
            }
        }
    }
}

// GDI and DirectWrite must elide at the same character boundary.
fn fitting_prefix(g: &Canvas, s: &str, size: i32, bold: bool, w: i32) -> usize {
    if g.text_width(s, size, bold) <= w {
        return s.len();
    }
    let mut lo = 0;
    let mut hi = s.len();
    while lo < hi {
        let mut mid = (lo + hi).div_ceil(2);
        while !s.is_char_boundary(mid) {
            mid -= 1
        }
        if mid <= lo {
            mid = lo + s[lo..].chars().next().unwrap().len_utf8()
        }
        if g.text_width(&s[..mid], size, bold) <= w {
            lo = mid
        } else {
            hi = s[..mid].char_indices().next_back().unwrap().0
        }
    }
    lo
}
fn fit<'a>(g: &Canvas, s: &'a str, size: i32, bold: bool, w: i32) -> std::borrow::Cow<'a, str> {
    if g.text_width(s, size, bold) <= w {
        return s.into();
    }
    let n = fitting_prefix(g, s, size, bold, w - g.text_width("…", size, bold) - 2);
    format!("{}…", &s[..n]).into()
}

// Only accent a literal match in the visible text. Aliases need not be visible.
fn result_text(g: &Canvas, r: Rect, value: &str, query: &str, bold: bool, t: &Theme) {
    let plain = || g.label(r, value, 14, t.fg, bold, false);
    if query.is_empty() {
        return plain();
    }
    let lower = value.to_lowercase();
    let Some(start) = lower.find(query) else {
        return plain();
    };
    let end = start + query.len();
    if value
        .get(start..end)
        .is_none_or(|s| s.to_lowercase() != query)
        || g.text_width(value, 14, bold) > r.w
    {
        return plain();
    }
    let mut x = r.x;
    for (part, c) in [
        (&value[..start], t.fg),
        (&value[start..end], t.accent),
        (&value[end..], t.fg),
    ] {
        g.label(rect(x, r.y, r.x + r.w - x, r.h), part, 14, c, bold, false);
        x += g.text_width(part, 14, bold);
    }
}

impl App {
    fn draw_picker(&self, g: &Canvas, p: &Popup, t: &Theme, d: Rect) {
        let f = p.field();
        let focused = p.focus == FocusPart::Edit;
        let result_count = if p.loading {
            self.l("Обновление…", "Refreshing…").to_owned()
        } else {
            format!(
                "{}  {} / {}",
                self.l("Результаты", "Results"),
                p.filtered.len(),
                p.all.len()
            )
        };
        g.txt(
            rect(d.x + 14, d.y + 44, d.w - 24, 23),
            &result_count,
            12,
            t.dim,
        );
        if p.list == List::Processes {
            let b = p.refresh();
            g.border(b, 8, t.outline, t.field);
            let angle = if p.loading { p.spin as f32 * 0.35 } else { 0. };
            let pt = |i: f32| {
                let a = angle + i * 0.35;
                (
                    b.x + 17 + (8. * a.cos()).round() as i32,
                    b.y + 17 + (8. * a.sin()).round() as i32,
                )
            };
            for i in 0..15 {
                g.line(pt(i as f32), pt(i as f32 + 1.), 2, t.accent)
            }
            let (x, y) = pt(15.);
            for k in [-1., 1.] {
                let a = angle + 0.5 * k;
                g.line(
                    (x, y),
                    (x - (6. * a.cos()) as i32, y - (6. * a.sin()) as i32),
                    2,
                    t.accent,
                )
            }
        }
        g.border(f, 7, if focused { t.accent } else { t.outline }, t.field);
        g.border(rect(f.x + 10, f.y + 9, 13, 13), 6, t.dim, t.field);
        g.line((f.x + 21, f.y + 20), (f.x + 25, f.y + 24), 2, t.dim);
        let e = &p.editor;
        let label = rect(f.x + 35, f.y, f.w - 68, f.h);
        draw_edit(
            g,
            t,
            label,
            EditView {
                value: &e.text,
                points: &e.points,
                caret: e.caret,
                anchor: e.anchor,
                focused,
                placeholder: p.placeholder(self.cfg.en),
                size: 14,
            },
        );
        let clear = self
            .motion
            .value(Part::Erase, !e.text.is_empty(), std::time::Instant::now());
        if clear > 0. {
            let x = p.erase().x + 16;
            let y = f.y + 17;
            for s in [-5, 5] {
                g.line(
                    (x - 5, y + s),
                    (x + 5, y - s),
                    2,
                    blend(t.field, t.dim, clear),
                )
            }
        }
        if p.filtered.is_empty() {
            let message = if p.loading {
                self.l("Загрузка окон…", "Loading windows…")
            } else if p.error {
                self.l("Не удалось загрузить окна", "Could not load windows")
            } else {
                self.l("Ничего не найдено", "No results found")
            };
            g.mid(rect(d.x + 10, d.y + 68, d.w - 20, 34), message, 14, t.dim);
        }
        let query = e.text.trim().to_lowercase();
        let mut tip = None;
        for &(j, header, r) in &p.rows {
            if r.y + r.h > d.y + d.h - if p.bound { 45 } else { 3 } {
                break;
            }
            let item = &p.all[p.filtered[j]];
            if let (Some(h), Some(group)) = (header, item.group) {
                if j != p.top {
                    let inset = 11;
                    g.fill(
                        rect(
                            d.x + inset,
                            h.y - SEPARATOR_AFTER - SEPARATOR_HEIGHT,
                            d.w - 2 * inset - if p.limit() > 0 { 9 } else { 0 },
                            SEPARATOR_HEIGHT,
                        ),
                        0,
                        blend(t.edge, t.dim, 0.45),
                    )
                }
                g.fill(h, 6, tint(t));
                category_icon(g, group, h.x + 19, h.y + 14, t);
                g.label(
                    rect(h.x + 39, h.y, h.w - 42, h.h),
                    &group.title(self.cfg.en).to_uppercase(),
                    13,
                    cyan(t),
                    true,
                    false,
                );
            }
            let selected = item.id == p.selected;
            let hover = p.hover == Some(j);
            let bg = if selected {
                t.soft
            } else if hover {
                t.hover
            } else {
                t.card
            };
            if j == p.cursor && p.focus == FocusPart::Results && !selected {
                g.border(r, 7, blend(bg, t.accent, 0.65), bg)
            } else if bg != t.card {
                g.fill(r, 7, bg)
            }
            let cy = r.y + r.h / 2;
            let indent = if item.group.is_some() { 16 } else { 0 };
            let x = r.x + 19 + indent;
            let right = r.x + r.w - 33;
            let mut left = r.x + 13 + indent;
            if matches!(p.list, List::Profiles | List::Processes) {
                if p.list == List::Profiles {
                    profile_icon(g, item.badge, x, cy, t.fg, bg)
                } else if let Some(icon) = &self.processes[item.id - 1].icon {
                    g.icon(icon.0, rect(x - 9, cy - 9, 18, 18))
                } else {
                    g.border(rect(x - 9, cy - 7, 18, 14), 2, t.dim, bg);
                    g.line((x - 8, cy - 3), (x + 8, cy - 3), 1, t.dim);
                }
                left += 26;
                let width = if item.pid.is_empty() {
                    0
                } else {
                    g.width(&item.pid, 12) + 18
                };
                if width > 0 {
                    g.fill(rect(right - width, cy - 11, width, 22), 5, t.field);
                    g.mid(
                        rect(right - width, cy - 11, width, 22),
                        &item.pid,
                        12,
                        t.dim,
                    )
                }
                let w = right - width - left - 6;
                let y = if item.subtitle.is_empty() {
                    cy - 11
                } else {
                    r.y + 4
                };
                let name = fit(g, &item.name, 14, true, w);
                let subtitle = fit(g, &item.subtitle, 13, false, w);
                result_text(g, rect(left, y, w, 22), &name, &query, true, t);
                g.txt(rect(left, r.y + 25, w, 21), &subtitle, 13, t.dim);
                if hover && (name != item.name || subtitle != item.subtitle) {
                    tip = Some((item, cy))
                }
            } else {
                if let Some(src @ (Source::Button(_) | Source::WheelUp | Source::WheelDown)) =
                    p.list.catalog().and_then(|c| c.source(item.id))
                {
                    mouse_icon(g, src, x, cy, t.fg, bg);
                    left += 26;
                }
                if !query.is_empty()
                    && let Some(group) = item.group
                {
                    let name = group.title(self.cfg.en);
                    let w = g.width(name, 12) + 5;
                    if right - left > w + g.width(&item.name, 14) + 10 {
                        g.txt(rect(right - w, r.y, w, r.h), name, 12, t.dim)
                    }
                }
                result_text(
                    g,
                    rect(left, r.y, right - left, r.h),
                    &item.name,
                    &query,
                    false,
                    t,
                );
            }
            if selected {
                check(g, r.x + r.w - 18, cy, t.accent)
            }
        }
        if p.bound {
            let mut r = p.footer();
            r.y += d.h - p.box_.h;
            g.fill(rect(r.x, r.y - 4, r.w, 1), 0, t.edge);
            if p.focus == FocusPart::Clear {
                g.border(r, 6, t.accent, t.soft)
            }
            g.mid(r, self.l("Снять привязку", "Clear selection"), 14, t.accent);
        }
        if p.limit() > 0 {
            let mut thumb = p.scroll();
            thumb.h = thumb.h.min(d.y + d.h - 6 - thumb.y);
            if thumb.h > 0 {
                g.fill(thumb, 3, t.dim)
            }
        }
        if let Some((item, cy)) = tip {
            let area = p.detail_area(&self.layout);
            let mut lines = Vec::new();
            for mut s in [item.name.as_str(), item.subtitle.as_str()] {
                while !s.is_empty() {
                    let cut = fitting_prefix(g, s, 13, false, area.w - 22);
                    if cut == 0 {
                        break;
                    }
                    lines.push(&s[..cut]);
                    s = &s[cut..]
                }
            }
            let height = (lines.len() as i32 * 18 + 12).min(area.h);
            let y = (cy - height / 2).clamp(area.y, area.y + area.h - height);
            let r = rect(area.x, y, area.w, height);
            p.last_tip.set(Some(r));
            g.border(r, 6, t.outline, t.field);
            for (i, s) in lines.iter().take(((height - 12) / 18) as usize).enumerate() {
                g.txt(
                    rect(r.x + 10, y + 6 + i as i32 * 18, r.w - 20, 18),
                    s,
                    13,
                    t.fg,
                )
            }
        }
    }
}

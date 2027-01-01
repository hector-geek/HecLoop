use super::renderer::Layer;
use super::*;
use Control::*;
use renderer::Canvas;
use theme::Theme;

// The main HWND owns the retry budget. A replacement Canvas does not reset it.
#[derive(Default)]
pub(super) struct PaintRetry(Option<RECT>);

impl PaintRetry {
    pub(super) fn pending(&self) -> Option<RECT> {
        self.0
    }

    // Keep the entire validated bounds, including disjoint failed rectangles.
    // Only the first failure queues a paint. Further retries need new damage.
    pub(super) fn finish(&mut self, bounds: RECT, complete: bool) -> bool {
        if complete {
            self.0 = None;
        } else if bounds.left < bounds.right && bounds.top < bounds.bottom {
            return self.0.replace(bounds).is_none();
        }
        false
    }
}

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
pub(super) fn action_color(t: &Theme, running: bool, hover: bool) -> u32 {
    match (running, hover) {
        (true, true) => t.ink(0xd84355, 0xd03d50),
        (true, false) => 0xc03144,
        (false, true) => t.ink(0x139366, 0x0c855b),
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
    // Prepare the destination size without changing the native restore bounds.
    // WM_NCCALCSIZE maps our maximized client to the monitor work area.
    // present_main checks the actual dimensions again after ShowWindow.
    pub fn prime_maximized(&mut self, width: i32, height: i32) {
        unsafe {
            let dc = GetDC(self.h);
            if !dc.is_null() {
                let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.h).max(96);
                let next = Layout::for_rows(width, height, dpi, self.cfg.active().rows.len());
                let saved = std::mem::replace(&mut self.layout, next);
                let client = RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                };
                self.paint_sized(dc, client, &[], client, true);
                self.layout = saved;
                ReleaseDC(self.h, dc);
            }
        }
    }
    pub fn paint(&mut self, dc: HDC, r: RECT, regions: &[RECT]) -> bool {
        let mut client = unsafe { zeroed() };
        unsafe {
            GetClientRect(self.h, &mut client);
        }
        self.paint_sized(dc, r, regions, client, false)
    }
    fn paint_sized(
        &mut self,
        dc: HDC,
        r: RECT,
        regions: &[RECT],
        client: RECT,
        preparing_max: bool,
    ) -> bool {
        if client.right < 1 || client.bottom < 1 || self.hidden {
            return true;
        }
        // A toggle, interval or engine state can change without a mouse move.
        if (self.hover.is_some() || self.motion.hint.active()) && self.sync_footer_hint() {
            self.schedule_motion();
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
            // The hidden HWND still has its restore size and style. Only
            // present_main may publish this prospective maximized bitmap.
            let dc = if preparing_max { null_mut() } else { dc };
            let complete = if let Some(panel) = &self.info {
                let t = Theme::new(self.cfg.dark);
                let alpha =
                    self.motion
                        .value(Part::Help, !panel.closing, std::time::Instant::now());
                g.modal(
                    dc,
                    regions,
                    alpha,
                    self.layout.help(),
                    |g| self.draw(g, preparing_max),
                    |g| self.draw_help(g, panel, &t),
                )
            } else {
                g.main_frame(dc, regions, |g| self.draw(g, preparing_max))
            };
            if recovered || was_direct != g.direct() {
                self.redraw()
            }
            self.canvas = Some(g);
            complete
        } else {
            false
        }
    }
    fn draw(&self, g: &Canvas, preparing_max: bool) {
        let now = std::time::Instant::now();
        let level = |key, on| self.motion.value(key, on, now);
        let t = Theme::transition(level(Part::Palette, self.cfg.dark));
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
        if let Some(msg) = g
            .visible(foot)
            .then(|| self.footer_text())
            .filter(|s| !s.is_empty())
        {
            let error = !self.notice.is_empty() || self.interval_invalid;
            let alpha = if error || self.keyboard {
                1.
            } else {
                self.motion.hint.level(now)
            };
            let fade = |color| blend(t.bg, color, alpha);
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
            let msg = msg.as_ref();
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
            g.icon(self.tray.icon(1, 34, l.scale), rect(22, 19, 34, 34));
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
        let controls = self.l("Управление", "Controls");
        title(r + 16, b.y + 9, 151, controls, 1);
        let run = level(Part::Run, self.running);
        if g.visible(status_band(b)) {
            let sc = blend(t.dim, t.status(self.state), run);
            if let Some(badge) = main_status(g, b, controls, self.state, self.cfg.en) {
                badge.paint(g, t.card, sc);
            }
        }
        g.txt(
            rect(r + 20, l.at(Hot).y - 26, rw - 40, 25),
            self.l("Клавиша активации", "Activation key"),
            14,
            t.dim,
        );
        let py = l.at(Process).y - 31;
        title(r + 18, py, rw - 36, self.l("Приложение", "Application"), 2);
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
                t.ink(0x596477, 0x68778b)
            } else if row.hold {
                t.ink(0x528ffc, 0x3771df)
            } else {
                t.ink(0x26b680, 0x218468)
            };
            if i > geometry.first && d.y - geometry.step / 2 + 17 > a.y + 80 {
                g.fill(rect(x + 16, cy - geometry.step / 2, a.w - 32, 1), 0, t.edge);
            }
            g.fill(
                rect(x + 17, cy - 4, 8, 8),
                if row.on && row.hold { 1 } else { 4 },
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
                    g.border(d, 8, edge, bg);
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
                    g.border(d, 8, edge, bg);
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
                        _ if preparing_max || unsafe { IsZoomed(self.h) } != 0 => {
                            g.border(rect(cx - 4, cy - 8, 12, 12), 2, ink, face);
                            g.border(rect(cx - 8, cy - 4, 12, 12), 2, ink, face);
                        }
                        _ => g.border(rect(cx - 7, cy - 7, 14, 14), 2, ink, face),
                    }
                }
                Manage | Info => {
                    let face = blend(blend(t.card, t.hover, heat), t.soft, pressure);
                    g.border(d, 8, edge, face);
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
                    let face = |on| {
                        blend(
                            action_color(&t, on, false),
                            action_color(&t, on, true),
                            heat,
                        )
                    };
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
                    } else if i <= LOW_LOAD_SETTING && on {
                        t.selected(i, heat)
                    } else {
                        blend(t.card, t.hover, heat)
                    };
                    if heat > 0. || focus || i <= LOW_LOAD_SETTING && on {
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
                        blend(t.ink(0x414a5b, 0x68778b), t.ink(0x4374df, 0x3b6cd3), pos),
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
            let t = if p.list == List::Manage && self.cfg.dark {
                t
            } else {
                t.picker()
            };
            let open = level(Part::Menu, self.popup.is_some());
            let height = p.visible_height(now);
            let d = p.bounds_at(height - ((1. - open) * 12.).round() as i32);
            g.wash.set((t.card, (1. - open) * 0.5));
            g.surface(d, Layer::List, self.cfg.dark, t.outline, t.card);
            if p.list == List::Manage {
                g.clipped(d.inset(2), || {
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
                            g.fill(r, 6, blend(t.card, face, open))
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
                });
                g.wash.set((0, 0.));
                return;
            }
            self.draw_picker(g, p, &t, d);
            g.wash.set((0, 0.));
        }
        if let Some(n) = &self.profile_dialog {
            g.dim.set(0.);
            self.draw_dialog(g, n, &t);
        } else if let Some(&(d, label)) = self.tip.shown()
            && self.popup.is_none()
            && g.visible(d)
        {
            let f = self.tip.level(now);
            let base = t.bg;
            let tip = d;
            g.surface(
                tip,
                Layer::Tip,
                self.cfg.dark,
                blend(base, t.outline, f),
                blend(base, t.hover, f),
            );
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
        g.surface(d, Layer::Dialog, self.cfg.dark, t.outline, t.card);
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
                action_color(t, true, hover)
            } else if hover {
                t.ink(0x4374df, 0x3b6cd3)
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
pub(super) fn person(g: &Canvas, x: i32, y: i32, ink: u32) {
    let outline = |pts: &[(i32, i32)]| {
        for v in pts.windows(2) {
            g.stroke(
                (x + v[0].0, y + v[0].1),
                (x + v[1].0, y + v[1].1),
                1.5,
                ink,
                true,
            );
        }
    };
    outline(&[
        (-3, -4),
        (-2, -6),
        (0, -7),
        (2, -6),
        (3, -4),
        (2, -2),
        (0, -1),
        (-2, -2),
        (-3, -4),
    ]);
    outline(&[
        (-6, 7),
        (-6, 5),
        (-5, 3),
        (-3, 1),
        (3, 1),
        (5, 3),
        (6, 5),
        (6, 7),
        (-6, 7),
    ]);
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
    t.ink(0x7dcaff, 0x145c90)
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

// One stable damage region includes both the previous and the next pill,
// including antialiased edges. The title never moves on a state change.
pub(super) fn status_band(card: Rect) -> Rect {
    rect(card.x + 14, card.y + 7, card.w - 28, 32)
}

pub(super) struct StatusBadge {
    pub(super) pill: Rect,
    pub(super) label: Rect,
    pub(super) text: &'static str,
    pub(super) dot: Option<Rect>,
}
impl StatusBadge {
    // The canvas caches measured advances by text and physical font. Reserve
    // one DIP per side for rounded advances and fractional device coordinates.
    pub(super) fn fit(g: &Canvas, area: Rect, main: bool, text: &'static str) -> Option<Self> {
        let (min, padding, lead, size) = if main {
            (100, 12, 16, 14)
        } else {
            (76, 10, 0, 12)
        };
        let measured = g.text_width(text, size, true);
        Self::measured(area, text, measured, (min, padding, lead))
    }
    fn measured(
        area: Rect,
        text: &'static str,
        measured: i32,
        (min, padding, lead): (i32, i32, i32),
    ) -> Option<Self> {
        let need = measured.checked_add(2 * padding + lead + 2)?;
        if measured <= 0 || need > area.w {
            return None;
        }
        let w = need.max(min).min(area.w);
        let pill = rect(area.x + area.w - w, area.y, w, area.h);
        let left = pill.x + (w - measured - lead) / 2;
        let dot = (lead != 0).then(|| rect(left, pill.y + (pill.h - 8) / 2, 8, 8));
        let label = rect(left + lead - 1, pill.y, measured + 2, pill.h);
        Some(Self {
            pill,
            label,
            text,
            dot,
        })
    }
    pub(super) fn paint(&self, g: &Canvas, card: u32, status: u32) {
        if let Some(dot) = self.dot {
            g.fill(self.pill, 14, blend(card, status, 0.1));
            g.fill(dot, 4, status);
            g.mid(self.label, self.text, 14, status);
        } else {
            g.fill(self.pill, 12, blend(card, status, 0.13));
            g.mid(self.pill, self.text, 12, status);
        }
    }
}

pub(super) fn main_status(
    g: &Canvas,
    card: Rect,
    title: &str,
    state: usize,
    en: bool,
) -> Option<StatusBadge> {
    let width = g.text_width(title, 17, true);
    let left = card.x + 42 + if width > 0 { width } else { 125 } + 10;
    let area = rect(left, card.y + 9, card.x + card.w - 18 - left, 28);
    let full = tray::tray_status(state, en);
    let fit = |text| StatusBadge::fit(g, area, true, text);
    fit(full).or_else(|| {
        let short = match (state, en) {
            (2, true) => "Awaiting window",
            (4, false) => "Ввод запрещён",
            (5, false) => "Не отпущено",
            _ => tray::compact_status(state, en),
        };
        fit(short).or_else(|| fit(tray::compact_status(state, en)))
    })
}

// GDI and DirectWrite must elide at the same character boundary.
pub(super) fn fitting_prefix(g: &Canvas, s: &str, size: i32, bold: bool, w: i32) -> usize {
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
// Only multiline details wrap. The single-line ellipsis still uses fitting_prefix.
pub(super) fn wrap_detail<'a>(
    text: &'a str,
    lines: &mut Vec<&'a str>,
    fit: impl Fn(&str) -> usize,
) {
    fn joined(s: &str, n: usize) -> bool {
        s[..n].ends_with('\u{200d}')
            || matches!(
                s[n..].chars().next(),
                Some(
                    '\u{0300}'..='\u{036f}'
                    | '\u{200d}'
                    | '\u{fe00}'..='\u{fe0f}'
                    | '\u{1f3fb}'..='\u{1f3ff}',
                )
            )
    }
    for part in text.split('\n') {
        let mut s = part.trim();
        if s.is_empty() {
            lines.push("");
        }
        while !s.is_empty() {
            let mut n = fit(s);
            if n == s.len() {
                lines.push(s);
                break;
            }
            if !s[n..].starts_with(char::is_whitespace)
                && let Some(space) = s[..n].rfind(char::is_whitespace)
            {
                n = space;
            }
            while n > 0 && joined(s, n) {
                n = s[..n].char_indices().next_back().unwrap().0;
            }
            if n == 0 {
                n = s
                    .char_indices()
                    .skip(1)
                    .map(|(i, _)| i)
                    .find(|&i| !joined(s, i))
                    .unwrap_or(s.len());
            }
            lines.push(s[..n].trim_end());
            s = s[n..].trim_start();
        }
    }
}
#[test]
fn wrap_words_before_splitting_a_long_token() {
    let wrap = |s: &'static str, w: usize| {
        let mut rows = Vec::new();
        wrap_detail(s, &mut rows, |p| {
            p.char_indices().nth(w).map_or(p.len(), |a| a.0)
        });
        rows
    };
    assert_eq!(
        wrap("Written in Rust. Portable.", 12),
        ["Written in", "Rust.", "Portable."]
    );
    assert_eq!(wrap(" A   B\n\n C\r\nD  ", 3), ["A", "B", "", "C", "D"]);
    assert_eq!(wrap("a\u{301}b", 1), ["a\u{301}", "b"]);
    assert_eq!(wrap("👩‍💻X", 0), ["👩‍💻", "X"]);
    for s in [
        r"C:\Documents\Long-File.ext",
        "https://example.com/very-long",
        "Заголовок написан на Rust. Продолжение.",
        "hector-geek/HecLoop: A lightweight keyboard and mouse automation tool. Written in Rust. Portable. No installation required. and 4 more pages - Personal - Microsoft Edge",
        "msedge.exe",
    ] {
        for width in 0..80 {
            let v = wrap(s, width);
            assert!(v.iter().all(|line| !line.is_empty()
                && line.trim() == *line
                && line.chars().count() <= width.max(1)));
            assert_eq!(
                v.concat().split_whitespace().collect::<String>(),
                s.split_whitespace().collect::<String>()
            );
            if s.contains("Rust.") && width >= 6 {
                assert!(v.iter().any(|line| line.contains("Rust.")));
            }
        }
    }
}
pub(super) fn fit<'a>(
    g: &Canvas,
    s: &'a str,
    size: i32,
    bold: bool,
    w: i32,
) -> std::borrow::Cow<'a, str> {
    if g.text_width(s, size, bold) <= w {
        return s.into();
    }
    let n = fitting_prefix(g, s, size, bold, w - g.text_width("…", size, bold) - 2);
    format!("{}…", &s[..n]).into()
}

// Preserve the matching segment when the usual right-side truncation
// would hide it. Keep the original font, alignment and row geometry.
fn result_text(
    g: &Canvas,
    r: Rect,
    value: &str,
    needle: Option<&str>,
    size: i32,
    t: &Theme,
) -> bool {
    let bold = size != 13;
    let center = size == 12;
    let fg = if size == 14 { t.fg } else { t.dim };
    let plain = || {
        let label = fit(g, value, size, bold, r.w);
        g.label(r, &label, size, fg, bold, center);
        label != value
    };
    let Some(range) = hecloop::search::Index::span(value, needle) else {
        return plain();
    };
    let (before, matched, after) = (
        &value[..range.start],
        &value[range.clone()],
        &value[range.end..],
    );
    let width = |s: &str| g.text_width(s, size, bold);
    let hit = width(matched);
    let dots = width("…");
    let lead = if width(before) + hit + if after.is_empty() { 0 } else { dots } > r.w {
        "…"
    } else {
        before
    };
    let tail = fit(g, after, size, bold, r.w - width(lead) - hit);
    let total = width(lead) + hit + width(&tail);
    if total > r.w {
        return plain();
    }
    let mut x = r.x + if center { (r.w - total) / 2 } else { 0 };
    for (part, color) in [(lead, fg), (matched, t.accent), (&tail, fg)] {
        if !part.is_empty() {
            g.label(
                rect(x, r.y, r.x + r.w - x, r.h),
                part,
                size,
                color,
                bold,
                false,
            );
            x += width(part);
        }
    }
    lead != before || tail != after
}

// Main and tray results share an axis. Reserve the checkmark gutter
// whether or not the row is selected.
fn result_boxes(
    row: Rect,
    left: i32,
    right: i32,
    width: i32,
    two_lines: bool,
) -> (Rect, Rect, Rect) {
    let cy = row.y + row.h / 2;
    let badge = rect(right - width, cy - 11, width, 22);
    let w = (badge.x - left - 6).max(0);
    (
        badge,
        rect(left, cy - if two_lines { 21 } else { 11 }, w, 22),
        rect(left, cy, w, 21),
    )
}
impl App {
    pub(super) fn draw_picker(&self, g: &Canvas, p: &Popup, t: &Theme, d: Rect) {
        let f = p.field();
        let focused = p.focus == FocusPart::Edit;
        g.border(
            f,
            if p.side { 7 } else { 8 },
            if focused { t.accent } else { t.outline },
            t.field,
        );
        g.border(rect(f.x + 10, f.y + 9, 13, 13), 6, t.dim, t.field);
        g.line((f.x + 21, f.y + 20), (f.x + 25, f.y + 24), 2, t.dim);
        let e = &p.editor;
        let count = p.counter();
        let mut label = rect(f.x + 35, f.y, f.w - 68, f.h);
        if let Some(text) = count {
            let w = g.width(&text, 12) + 12;
            label.w = (label.w - w).max(1);
            g.mid(rect(p.erase().x - w, f.y, w, f.h), &text, 12, t.dim);
        }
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
                placeholder: if p.list == List::Profiles
                    && e.text.is_empty()
                    && g.width(p.placeholder(self.cfg.en), 14) >= label.w
                {
                    self.l("Поиск…", "Search…")
                } else {
                    p.placeholder(self.cfg.en)
                },
                size: 14,
            },
        );
        let clear = if p.side {
            f32::from(!e.text.is_empty())
        } else {
            self.motion
                .value(Part::Erase, !e.text.is_empty(), std::time::Instant::now())
        };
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
                self.l("Не удалось загрузить список", "Could not load applications")
            } else {
                self.l("Ничего не найдено", "No results found")
            };
            g.mid(
                rect(d.x + 10, p.results_y() - 2, d.w - 20, 34),
                message,
                14,
                t.dim,
            );
        }
        let query = hecloop::search::Query::new(&e.text);
        let mut tip = None;
        let viewport = |r: Rect| {
            let y = r.y.max(d.y + 8);
            let lower = p.box_.y + p.box_.h - (p.view().y + p.view().h);
            let end = (r.y + r.h).min(d.y + d.h - lower);
            rect(r.x, y, r.w, (end - y).max(0))
        };
        g.clipped(viewport(p.view()), || {
            for &(group, h, pinned) in &p.headers {
                if !pinned {
                    let inset = 11;
                    g.fill(
                        rect(
                            d.x + inset,
                            h.y - SEPARATOR_AFTER - SEPARATOR_HEIGHT,
                            d.w - 2 * inset - if p.limit() > 0 { 9 } else { 0 },
                            SEPARATOR_HEIGHT,
                        ),
                        0,
                        blend(t.card, blend(t.edge, t.dim, 0.45), 0.55),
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
        });
        g.clipped(viewport(p.body()), || {
            for &(j, r) in &p.rows {
                let item = &p.all[p.filtered[j]];
                let needle = item.index.highlight(&query);
                let selected = item.id == p.selected;
                let hover = p.hover == Some(j);
                let bg = if selected {
                    t.soft
                } else if hover {
                    t.hover
                } else {
                    t.card
                };
                if j == p.cursor && p.focus == FocusPart::Results && (!selected || p.side) {
                    g.border(
                        r,
                        if p.side { 7 } else { 6 },
                        blend(bg, t.accent, if self.cfg.dark { 0.65 } else { 0.85 }),
                        bg,
                    )
                } else if bg != t.card {
                    g.fill(r, if p.side { 7 } else { 6 }, bg)
                }
                let cy = r.y + r.h / 2;
                let indent = if item.group.is_some() { 16 } else { 0 };
                let x = r.x + 19 + indent;
                let right = r.x + r.w - 33;
                let mut left = r.x + 13 + indent;
                if matches!(p.list, List::Profiles | List::Processes) {
                    if p.list == List::Profiles {
                        profile_icon(g, item.badge, x, cy, t.fg, bg)
                    } else if let Some(icon) = self
                        .processes
                        .get(item.id - 1)
                        .and_then(|entry| entry.icon.as_ref())
                    {
                        g.icon(icon.0, rect(x - 9, cy - 9, 18, 18))
                    } else {
                        g.border(rect(x - 9, cy - 7, 18, 14), 2, t.dim, bg);
                        g.line((x - 8, cy - 3), (x + 8, cy - 3), 1, t.dim);
                    }
                    left += 26;
                    let width = if item.pid.is_empty() {
                        0
                    } else {
                        g.text_width(&item.pid, 12, true) + 18
                    };
                    let (pid, title, subtitle) =
                        result_boxes(r, left, right, width, !item.subtitle.is_empty());
                    if width > 0 {
                        g.fill(pid, 5, t.field);
                        g.mid(pid, &item.pid, 12, if selected { t.accent } else { t.dim });
                    }
                    let clipped = result_text(g, title, &item.name, needle, 14, t);
                    let sub_clipped = !item.subtitle.is_empty()
                        && result_text(g, subtitle, &item.subtitle, needle, 13, t);
                    if !p.side && hover && (clipped || sub_clipped) {
                        tip = Some((item, cy))
                    }
                } else {
                    if let Some(src @ (Source::Button(_) | Source::WheelUp | Source::WheelDown)) =
                        p.list.catalog().and_then(|c| c.source(item.id))
                    {
                        mouse_icon(g, src, x, cy, t.fg, bg);
                        left += 26;
                    }
                    if !p.side
                        && !query.empty()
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
                        needle,
                        14,
                        t,
                    );
                }
                if selected {
                    check(g, r.x + r.w - 18, cy, t.accent)
                }
            }
        });
        if p.bound {
            let mut r = p.footer();
            if !p.upwards() {
                r.y += d.h - p.box_.h;
            }
            g.fill(rect(r.x, r.y - 4, r.w, 1), 0, t.edge);
            if p.focus == FocusPart::Clear {
                g.border(r, 6, t.accent, t.soft)
            }
            g.mid(r, self.l("Сбросить выбор", "Clear selection"), 14, t.accent);
        }
        if p.limit() > 0 {
            let mut thumb = p.scroll();
            if thumb.y < d.y + 6 {
                thumb.h -= d.y + 6 - thumb.y;
                thumb.y = d.y + 6;
            }
            thumb.h = thumb.h.min(d.y + d.h - 6 - thumb.y);
            if thumb.h > 0 {
                g.fill(thumb, 3, t.dim)
            }
        }
        if let Some((item, cy)) = tip {
            let area = p.detail_area(&self.layout);
            let mut lines = Vec::new();
            for value in [&item.name, &item.subtitle] {
                if !value.is_empty() {
                    wrap_detail(value, &mut lines, |s| {
                        fitting_prefix(g, s, 13, false, area.w - 22)
                    });
                }
            }
            let height = (lines.len() as i32 * 18 + 12).min(area.h);
            let y = (cy - height / 2).clamp(area.y, area.y + area.h - height);
            let r = rect(area.x, y, area.w, height);
            p.last_tip.set(Some(r));
            if p.side {
                g.border(r, 6, t.outline, t.field);
            } else {
                g.surface(r, Layer::Tip, self.cfg.dark, t.outline, t.field);
            }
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

#[cfg(test)]
#[test]
fn result_blocks_share_the_icon_and_selection_axis() {
    for w in [330, 370, 402, 540] {
        for width in [0, 49, 96, 122] {
            for two in [true, false] {
                let row = rect(7, 71, w - 22, 50);
                let y = row.y + 25;
                let (pid, name, sub) =
                    result_boxes(row, row.x + 39, row.x + row.w - 33, width, two);
                assert_eq!(pid.y + pid.h / 2, y);
                assert_eq!(
                    name.y + if two { sub.y + sub.h } else { name.y + name.h },
                    2 * y
                );
                assert_eq!(name.x + name.w + 6, pid.x);
                assert!(name.x > row.x + 19 + 9 && pid.x + pid.w < row.x + row.w - 18);
                assert!(name.w > 0);
                for dpi in [96, 106, 120, 130, 144, 168, 192] {
                    let scale = dpi as f32 / 96.;
                    for b in [pid, rect(row.x + 10, y - 9, 18, 18), row] {
                        let px = b.scaled(scale);
                        assert!(
                            (2 * px.y + px.h - 2 * (y as f32 * scale).round() as i32).abs() <= 1
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) fn assert_main_status_fits(g: &Canvas, state: usize, en: bool) {
    // Retain the former 128 DIP constraint as a narrow-slot test.
    let title = if en {
        "Controls"
    } else {
        "Управление"
    };
    let w = 42 + g.text_width(title, 17, true) + 10 + 18 + 129 + 40;
    let badge = main_status(g, rect(0, 0, w, 60), title, state, en).unwrap();
    let text = badge.text;
    let width = g.text_width(text, 14, true);
    assert!(
        (1..=128).contains(&width),
        "{text:?} at {}x: {width} DIP",
        g.scale
    );
    let full = tray::tray_status(state, en);
    if g.text_width(full, 14, true) <= 127 {
        assert_eq!(text, full);
    }
}

#[test]
fn badge_limits_reject_invalid_metrics_and_use_only_available_space() {
    let fit = |w, n| StatusBadge::measured(rect(0, 0, w, 28), "test", n, (100, 12, 16));
    assert!(fit(0, 10).is_none());
    assert!(fit(128, 0).is_none());
    assert!(fit(128, i32::MAX).is_none());
    assert!(fit(128, 640).is_none());
    assert_eq!(fit(85, 24).unwrap().pill.w, 85);
    assert_eq!(fit(280, 130).unwrap().pill.w, 172);
}

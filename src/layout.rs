#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(self, p: i32) -> Self {
        rect(self.x + p, self.y + p, self.w - 2 * p, self.h - 2 * p)
    }
    pub fn overlaps(self, r: Self) -> bool {
        self.x < r.x + r.w && r.x < self.x + self.w && self.y < r.y + r.h && r.y < self.y + self.h
    }
    pub fn scaled(self, s: f32) -> Self {
        let f = |n: i32| (n as f32 * s).round() as i32;
        rect(
            f(self.x),
            f(self.y),
            f(self.x + self.w) - f(self.x),
            f(self.y + self.h) - f(self.y),
        )
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Profile,
    Manage,
    Theme(bool),
    Lang(bool),
    Minimize,
    Maximize,
    Close,
    Counter,
    Add,
    Subtract,
    Remove(usize),
    On(usize),
    Key(usize),
    Interval(usize),
    Hold(usize),
    Start,
    Hot,
    Process,
    Setting(usize),
    Info,
}
use Control::*;
#[derive(Default, Clone)]
pub struct Layout {
    pub scale: f32,
    pub w: i32,
    pub h: i32,
    pub left: Rect,
    pub right: Rect,
    pub step: i32,
    pub first: usize,
    pub capacity: usize,
    pub process_card: Rect,
    pub settings: Rect,
    pub groups: [Rect; 2],
    pub count: usize,
    pub opacity: [f32; crate::profiles::MAX_ACTION_ROWS],
    pub brand_measured: bool,
    pub items: Vec<(Control, Rect)>,
}
impl Layout {
    pub fn min_height(count: usize) -> i32 {
        (214 + 36 * count.min(crate::profiles::MAX_ACTION_ROWS) as i32).max(700)
    }
    pub fn new(width: i32, height: i32, dpi: u32) -> Self {
        Self::for_rows(width, height, dpi, crate::profiles::LEGACY_ROWS)
    }
    pub fn for_rows(width: i32, height: i32, dpi: u32, count: usize) -> Self {
        use crate::profiles::{MAX_ACTION_ROWS, MIN_ACTION_ROWS};
        let count = count.clamp(MIN_ACTION_ROWS, MAX_ACTION_ROWS);
        let scale = (dpi as f32 / 96.)
            .min(width as f32 / 960.)
            .min(height as f32 / Self::min_height(MAX_ACTION_ROWS) as f32)
            .max(0.25);
        let w = (width as f32 / scale).round() as i32;
        let h = (height as f32 / scale).round() as i32;
        let cw = w.min(1832);
        let margin = if w < 1100 { 12 } else { 20 };
        let ch = h.min(1030);
        let x = (w - cw) / 2 + margin;
        let y = (h - ch) / 2;
        let rw = ((cw * 29 + 50) / 100).clamp(340, 514);
        let top = y + 78;
        let height = ch - 126;
        let gap = if ch < 760 { 8 } else { 12 };
        let controls = (166 + (ch - 700) / 5).min(192);
        let area = height;
        let bottom = top + area;
        let left = rect(x, top, cw - rw - 2 * margin - 16, bottom - top);
        let r = left.x + left.w + 16;
        let right = rect(r, top, rw, controls);
        let process_card = rect(r, top + controls + gap, rw, (84 + (ch - 700) / 7).min(104));
        let sy = process_card.y + process_card.h + gap;
        let settings = rect(r, sy, rw, bottom - sy);
        let capacity = ((area - 88) / 54).max(1) as usize;
        let step = ((area - 88) / capacity as i32).min(64);
        let profile = Rect::default();
        let mut items = vec![
            (Profile, profile),
            (Manage, Rect::default()),
            (Theme(false), rect(w - 442, 16, 50, 40)),
            (Theme(true), rect(w - 392, 16, 50, 40)),
            (Lang(false), rect(w - 334, 16, 50, 40)),
            (Lang(true), rect(w - 284, 16, 50, 40)),
            (Info, rect(w - 226, 16, 42, 40)),
            (Minimize, rect(w - 154, 15, 48, 42)),
            (Maximize, rect(w - 106, 15, 48, 42)),
            (Close, rect(w - 58, 15, 48, 42)),
        ];
        let end = x + left.w;
        items.extend([
            (Subtract, rect(end - 96, top + 9, 36, 36)),
            (Add, rect(end - 52, top + 9, 36, 36)),
        ]);
        let first = top + 82 + (step - 34) / 2;
        for i in 0..count {
            let a = first + i as i32 * step;
            items.extend([
                (On(i), rect(x + 14, a, 68, 34)),
                (Key(i), rect(x + 90, a, left.w - 341, 34)),
                (Interval(i), rect(end - 239, a, 104, 34)),
                (Hold(i), rect(end - 129, a, 80, 34)),
                (Remove(i), rect(end - 44, a, 34, 34)),
            ]);
        }
        let spare = (controls - 178).max(0);
        let hot_y = top + controls - 46 - spare / 4;
        items.extend([
            (
                Start,
                rect(
                    r + 20,
                    top + 48 + spare / 3,
                    rw - 40,
                    (hot_y - top - 84).min(48),
                ),
            ),
            (Hot, rect(r + 20, hot_y, rw - 40, 36)),
            (
                Process,
                rect(
                    r + 20,
                    process_card.y + (process_card.h - 67) / 2 + 31,
                    rw - 40,
                    36,
                ),
            ),
        ]);
        let mut groups = [Rect::default(); 2];
        let (band, pad, separation) = if settings.h < 340 {
            (22, 4, 2)
        } else {
            (26, 10, 4)
        };
        // Round cumulative positions, so both groups share the same pitch
        // and rounding never accumulates at the lower edge.
        let available = settings.h - 2 * (pad + band) - separation;
        let offset = |i: i32| (available * i + 4) / 8;
        let stripe = |y, h| rect(r + 14, y, rw - 28, h);
        for (g, header) in groups.iter_mut().enumerate() {
            let start = sy + pad + (band + separation) * g as i32;
            *header = stripe(start + offset(g as i32 * 4), band);
            for i in g * 4..g * 4 + 4 {
                let y = offset(i as i32);
                items.push((
                    Setting(i),
                    stripe(start + band + y, offset(i as i32 + 1) - y),
                ));
            }
        }
        let mut layout = Self {
            brand_measured: false,
            scale,
            w,
            h,
            left,
            right,
            step,
            first: 0,
            capacity,
            process_card,
            settings,
            groups,
            count,
            opacity: [1.; MAX_ACTION_ROWS],
            items,
        };
        layout.scroll_to(0);
        layout.align_profile(114);
        layout.brand_measured = false;
        layout
    }
    pub fn scroll_to(&mut self, start: usize) {
        let start = start.min(self.count.saturating_sub(self.capacity));
        for (c, d) in &mut self.items {
            if let Some(i) = crate::motion::row(*c) {
                d.y += (self.first as i32 - start as i32) * self.step;
                self.opacity[i] = if (start..start + self.capacity).contains(&i) {
                    1.
                } else {
                    0.
                };
            }
        }
        self.first = start;
    }
    pub fn reveal(&mut self, i: usize) {
        self.scroll_to(self.first.clamp((i + 1).saturating_sub(self.capacity), i));
    }
    pub fn scrollbar(&self) -> Option<(Rect, Rect)> {
        if self.count <= self.capacity {
            return None;
        }
        let d = self.left;
        let track = rect(d.x + d.w - 10, d.y + 82, 6, d.h - 90);
        let h = track.h * self.capacity as i32 / self.count as i32;
        Some((
            track,
            rect(
                track.x,
                track.y + (track.h - h) * self.first as i32 / (self.count - self.capacity) as i32,
                6,
                h,
            ),
        ))
    }
    pub fn align_profile(&mut self, brand_width: i32) {
        let x = self.left.x.max(74 + brand_width + 32);
        let room = self.at(Theme(false)).x - x - 48 - 40;
        let width = room.clamp(1, 350);
        for (control, r) in &mut self.items {
            match *control {
                Profile => *r = rect(x, 16, width, 40),
                Manage => *r = rect(x + width + 8, 16, 40, 40),
                _ => (),
            }
        }
        self.brand_measured = true
    }
    pub fn at(&self, c: Control) -> Rect {
        if c == Counter {
            return self.counter();
        }
        self.items.iter().find(|(a, _)| *a == c).unwrap().1
    }
    pub fn interactive(&self, c: Control) -> bool {
        crate::motion::row(c).is_none_or(|i| self.opacity[i] > 0.8)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Control> {
        self.items
            .iter()
            .find(|(c, r)| r.has(x, y) && self.interactive(*c))
            .map(|(c, _)| *c)
    }
}

// Sample in logical pixels. Only the destination controls participate in hit testing.
pub struct Reflow {
    pub from: Layout,
    pub to: Layout,
    pub removed: Option<(usize, crate::profiles::Row)>,
    pub start: std::time::Instant,
}
fn cubic(ms: u32, duration: u32) -> f32 {
    1. - (1. - (ms as f32 / duration as f32).min(1.)).powi(3)
}
fn mix(a: Rect, b: Rect, t: f32) -> Rect {
    let f = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
    rect(f(a.x, b.x), f(a.y, b.y), f(a.w, b.w), f(a.h, b.h))
}
impl Reflow {
    const FADE_MS: u32 = 130;
    pub fn duration_ms(&self) -> u32 {
        if self.removed.is_some() { 150 } else { 160 }
    }
    pub fn deleted_alpha(ms: u32) -> f32 {
        1. - cubic(ms, Self::FADE_MS)
    }
    pub fn sample(&self, frame: &mut Layout, ms: u32) {
        let (a, b) = (&self.from, &self.to);
        if ms >= self.duration_ms() {
            frame.clone_from(b);
            return;
        }
        let rows = cubic(ms, 160);
        for ((control, r), (_, goal)) in frame.items.iter_mut().zip(&b.items) {
            let c = *control;
            if let Some(i) = crate::motion::row(c) {
                let old = i + usize::from(self.removed.is_some_and(|(k, _)| i >= k));
                if old < a.count {
                    let origin = match c {
                        On(_) => On(old),
                        Key(_) => Key(old),
                        Hold(_) => Hold(old),
                        Interval(_) => Interval(old),
                        _ => Remove(old),
                    };
                    *r = mix(a.at(origin), *goal, rows);
                    frame.opacity[i] =
                        a.opacity[old] + (b.opacity[i] - a.opacity[old]) * cubic(ms, Self::FADE_MS);
                    if self.removed.is_some_and(|(k, _)| i == k) && ms < 130 {
                        frame.opacity[i] = 0.;
                    }
                } else {
                    *r = mix(
                        Rect {
                            y: goal.y + 6,
                            ..*goal
                        },
                        *goal,
                        rows,
                    );
                    frame.opacity[i] = b.opacity[i] * rows;
                }
                if r.y + r.h > frame.left.y + frame.left.h - 2 || r.y < frame.left.y + 80 {
                    frame.opacity[i] = 0.;
                }
            }
        }
        // As the count changes a new bottom row may share space with a moving row.
        let mut bottom = frame.left.y + 80;
        for i in 0..frame.count {
            let r = frame.at(On(i));
            if r.y < bottom {
                frame.opacity[i] = 0.
            }
            if frame.opacity[i] > 0. {
                bottom = r.y + r.h;
            }
        }
    }
}
pub const SETTING_COUNT: usize = 8;
pub const LOW_LOAD_SETTING: usize = 3;
pub const ALWAYS_ON_TOP_SETTING: usize = LOW_LOAD_SETTING + 1;
pub const MENU_WIDTH: i32 = 340;
pub const TRAY_BAND: i32 = 26;
pub const TRAY_SETTINGS_END: i32 = 180 + 2 * TRAY_BAND + SETTING_COUNT as i32 * 29;
pub const MENU_HEIGHT: i32 = TRAY_SETTINGS_END + 140;
/// The anchor and work area are in virtual-screen pixels, including negative origins.
pub fn place_menu(work: Rect, anchor: (i32, i32), dpi: u32) -> (Rect, f32) {
    let pad = ((dpi as f32 / 16.).round() as i32).min(work.w.min(work.h) / 8);
    let safe = work.inset(pad);
    let scale = (dpi.max(96) as f32 / 96.)
        .min(safe.w as f32 / MENU_WIDTH as f32)
        .min(safe.h as f32 / MENU_HEIGHT as f32);
    let mut r = rect(0, 0, MENU_WIDTH, MENU_HEIGHT).scaled(scale);
    let axis = |a: i32, edge: i32, span: i32, size: i32| {
        let v = if a - pad - size >= edge || a > edge + span / 2 {
            a - pad - size
        } else {
            a + pad
        };
        v.clamp(edge, edge + span - size)
    };
    r.x = axis(anchor.0, safe.x, safe.w, r.w);
    // Reserve space before showing the menu. Move only as far as needed
    // to provide a full-width picker on the side with the larger free span.
    let gap = (6. * scale).round() as i32;
    let room = work.w - r.w - gap;
    let reserve = ((402. * scale).round() as i32).min(room);
    if reserve >= (300. * scale).round() as i32 {
        let left = r.x - work.x;
        if left >= work.w - r.w - left {
            r.x = r.x.max(work.x + reserve + gap);
        } else {
            r.x = r.x.min(work.x + room - reserve);
        }
    }
    r.y = axis(anchor.1, safe.y, safe.h, r.h);
    (r, scale)
}
impl Layout {
    pub fn counter(&self) -> Rect {
        rect(self.left.x + self.left.w - 217, self.left.y + 12, 117, 30)
    }
    pub fn footer(&self) -> Rect {
        rect(
            self.left.x,
            self.settings.y + self.settings.h + 6,
            self.right.x + self.right.w - self.left.x,
            38,
        )
    }
    pub fn help(&self) -> Rect {
        rect((self.w - 900) / 2, (self.h - 584) / 2, 900, 584)
    }
    pub fn help_update_card(&self) -> Rect {
        let d = self.help();
        rect(d.x + 22, d.y + 446, d.w - 44, 82)
    }
    pub fn help_buttons(&self) -> [Rect; 2] {
        let d = self.help();
        let y = d.y + 13;
        let card = self.help_update_card();
        [
            rect(
                card.x + (card.w - 216) / 2,
                card.y + (card.h - 38) / 2,
                216,
                38,
            ),
            rect(d.x + d.w - 62, y, 42, 40),
        ]
    }
}

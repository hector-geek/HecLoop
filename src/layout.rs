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
    pub small: bool,
    pub process_card: Rect,
    pub settings: Rect,
    pub groups: [Rect; 3],
    pub count: usize,
    pub opacity: [f32; crate::profiles::MAX_ACTION_ROWS],
    pub content: f32,
    pub split: f32,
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
        let cw = w.min(1440);
        let small = count <= 5;
        let upper = (88 + 48 * count as i32).max(246);
        let ch = h.min(if small { upper + 446 } else { 980 });
        let x = (w - cw) / 2 + 24;
        // Use a common canvas for every row count. Only the bottom edge grows.
        let y = (h - h.min(980)) / 2;
        let rw = (cw * 37 / 100).clamp(342, 470);
        let top = y + 78;
        let height = ch - 126;
        let gap = if ch < 760 { 8 } else { 12 };
        let controls = if small {
            (height - 260).min(upper)
        } else {
            (166 + (ch - 700) / 4).min(200)
        };
        let area = if small { controls } else { height };
        let left = rect(x, top, cw - rw - 64, area);
        let r = x + cw - rw - 48;
        let right = rect(r, top, rw, controls);
        let process_card = if small {
            rect(r, top + controls - 84, rw, 84)
        } else {
            rect(r, top + controls + gap, rw, (80 + (ch - 700) / 6).min(106))
        };
        let sy = process_card.y + process_card.h + gap;
        let settings = rect(
            if small { x } else { r },
            sy,
            if small { cw - 48 } else { rw },
            top + height - sy,
        );
        let step = ((area - 88) / count as i32).min(if small { 48 } else { 76 });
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
            (Subtract, rect(end - 158, top + 10, 30, 30)),
            (Add, rect(end - 46, top + 10, 30, 30)),
        ]);
        // Center the whole group between the divider and the inner bottom
        // edge. Keep one origin in DIPs so rounding cannot accumulate per row.
        let first = if small {
            let group_height = 34 + (count as i32 - 1) * step;
            top + 79 + (area - 80 - group_height).max(0) / 2
        } else {
            top + 82 + (area - 88 - step * count as i32) / 2 + (step - 34) / 2
        };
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
        let bottom = if small {
            process_card.y
        } else {
            top + controls
        };
        let hot_y = bottom - 46 - if small { (controls - 246) / 2 } else { 0 };
        let hot_y = hot_y.max(top + 120);
        items.extend([
            (
                Start,
                rect(r + 20, top + 48, rw - 40, (hot_y - top - 84).min(48)),
            ),
            (Hot, rect(r + 20, hot_y, rw - 40, 36)),
            (
                Process,
                rect(r + 20, process_card.y + process_card.h - 48, rw - 40, 36),
            ),
        ]);
        let mut groups = [Rect::default(); 3];
        let band = if settings.h < 340 && !small { 22 } else { 26 };
        let pad = if settings.h < 340 && !small { 4 } else { 10 };
        let mut section =
            |g: usize, first: usize, n: usize, left: i32, width: i32, start: i32, h: i32| {
                groups[g] = rect(left + 14, start, width - 28, band);
                for k in 0..n {
                    let at = |k: usize| start + band + (h - band) * k as i32 / n as i32;
                    items.push((
                        Setting(first + k),
                        rect(left + 14, at(k), width - 28, at(k + 1) - at(k)),
                    ));
                }
            };
        let col = if small { settings.w / 2 } else { settings.w };
        let span = settings.h - 2 * pad;
        let rh = (span - if small { 2 } else { 3 } * band) / if small { 4 } else { 8 };
        let a = sy + pad;
        let b = a + band + 3 * rh;
        let c = b + band + rh;
        section(0, 0, 3, settings.x, col, a, b - a);
        section(
            1,
            3,
            1,
            settings.x,
            col,
            b,
            if small { span - (b - a) } else { c - b },
        );
        if small {
            section(2, 4, 4, settings.x + col, settings.w - col, a, span)
        } else {
            section(2, 4, 4, r, col, c, span - (c - a))
        }
        let mut layout = Self {
            brand_measured: false,
            scale,
            w,
            h,
            left,
            right,
            step,
            small,
            process_card,
            settings,
            groups,
            count,
            opacity: [1.; MAX_ACTION_ROWS],
            content: 1.,
            split: if small { 1. } else { 0. },
            items,
        };
        layout.align_profile(114);
        layout.brand_measured = false;
        layout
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
        if matches!(c, Setting(_)) && self.content < 0.9 {
            return false;
        }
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
    const FADE_MS: u32 = 160;
    const MOVE_MS: u32 = 200;
    const REFLOW_MS: u32 = 280;

    fn changes_columns(&self) -> bool {
        (self.from.split - self.to.split).abs() > 0.001
    }
    pub fn duration_ms(&self) -> u32 {
        if self.changes_columns() {
            Self::REFLOW_MS
        } else {
            Self::MOVE_MS
        }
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
        let changing = self.changes_columns();
        // Fade the old column in place. Move switches across other rows
        // only while hidden, then reveal them at their final positions.
        let delay = if changing { 36 } else { 0 };
        let travel = ms.saturating_sub(delay);
        let rows = cubic(travel, if changing { 220 - delay } else { Self::MOVE_MS });
        let cards = if changing {
            cubic(travel, 260 - delay)
        } else {
            rows
        };
        let settings = if changing {
            cubic(travel, Self::REFLOW_MS - delay)
        } else {
            rows
        };
        let switches = if changing {
            cubic(travel, 138)
        } else {
            settings
        };
        frame.left = mix(a.left, b.left, cards);
        frame.right = mix(a.right, b.right, cards);
        frame.process_card = mix(a.process_card, b.process_card, cards);
        frame.settings = mix(a.settings, b.settings, settings);
        frame.groups = std::array::from_fn(|i| mix(a.groups[i], b.groups[i], switches));
        frame.split = a.split + (b.split - a.split) * cards;
        frame.content = if changing {
            if ms < delay {
                a.content * (1. - cubic(ms, delay))
            } else {
                cubic(ms.saturating_sub(174), 106)
            }
        } else {
            a.content + (1. - a.content) * cards
        };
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
                        a.opacity[old] + (1. - a.opacity[old]) * cubic(ms, Self::FADE_MS);
                } else {
                    let enter = cubic(travel, Self::FADE_MS - delay);
                    let previous = a.at(On(a.count - 1));
                    let position = previous.y + 36 * (i + 1 - a.count) as i32 + 7;
                    *r = mix(
                        Rect {
                            y: position,
                            ..*goal
                        },
                        *goal,
                        rows,
                    );
                    frame.opacity[i] = enter;
                }
                // New rows never paint over their neighbours or outside their card.
                if r.y + r.h > frame.left.y + frame.left.h - 2
                    || (i > 0 && r.y < frame.left.y + 82 + 34 * i as i32)
                {
                    frame.opacity[i] = 0.
                }
            } else {
                *r = mix(
                    a.at(c),
                    *goal,
                    if matches!(c, Setting(_)) {
                        switches
                    } else {
                        cards
                    },
                );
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
pub const MENU_WIDTH: i32 = 340;
pub const MENU_HEIGHT: i32 = 710;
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
    r.y = axis(anchor.1, safe.y, safe.h, r.h);
    (r, scale)
}
impl Layout {
    pub fn counter(&self) -> Rect {
        rect(self.left.x + self.left.w - 128, self.left.y + 10, 82, 30)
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
    pub fn help_buttons(&self) -> [Rect; 2] {
        let d = self.help();
        let y = d.y + 530;
        [
            rect(d.x + 307, d.y + 443, 266, 40),
            rect(d.x + d.w - 136, y, 112, 38),
        ]
    }
}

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
#[derive(Default)]
pub struct Layout {
    pub scale: f32,
    pub w: i32,
    pub h: i32,
    pub left: Rect,
    pub right: Rect,
    pub step: i32,
    pub compact: i32,
    pub brand_measured: bool,
    pub items: Vec<(Control, Rect)>,
}
impl Layout {
    pub fn new(width: i32, height: i32, dpi: u32) -> Self {
        let scale = (dpi as f32 / 96.)
            .min(width as f32 / 960.)
            .min(height as f32 / 700.)
            .max(0.25);
        let w = (width as f32 / scale).round() as i32;
        let h = (height as f32 / scale).round() as i32;
        let cw = w.min(1440);
        let ch = h.min(980);
        let x = (w - cw) / 2 + 24;
        let y = (h - ch) / 2;
        let rw = (cw * 37 / 100).clamp(342, 470);
        let left = rect(x, y + 92, cw - rw - 64, ch - 146);
        let right = rect(x + cw - rw - 48, y + 92, rw, ch - 146);
        let r = right.x;
        let step = (left.h - 94) / 10;
        // Recover vertical space from card margins before shrinking a switch.
        let compact = (768 - ch).clamp(0, 68);
        let k = compact * 3 / 5;
        let j = compact / 4;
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
        for i in 0..10 {
            let a = left.y + 86 + i as i32 * step + (step - 34) / 2;
            let d = x + left.w;
            items.extend([
                (On(i), rect(x + 16, a, 66, 34)),
                (Key(i), rect(x + 96, a, left.w - 335, 34)),
                (Interval(i), rect(d - 220, a, 112, 34)),
                (Hold(i), rect(d - 88, a, 70, 34)),
            ]);
        }
        items.extend([
            (Start, rect(r + 20, y + 148 - k / 4, rw - 40, 48 - k / 4)),
            (Hot, rect(r + 20, y + 236 - k, rw - 40, 36)),
            (
                Process,
                rect(r + 20, y + 355 - k - j - compact / 13, rw - 40, 38),
            ),
        ]);
        let settings_y = y + 465 - compact;
        let boundary = |i| settings_y + (ch - 523 + compact) * i as i32 / SETTING_COUNT as i32;
        for i in 0..SETTING_COUNT {
            items.push((
                Setting(i),
                rect(r + 16, boundary(i), rw - 32, boundary(i + 1) - boundary(i)),
            ))
        }
        let mut layout = Self {
            brand_measured: false,
            scale,
            w,
            h,
            left,
            right,
            step,
            compact,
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
        self.items.iter().find(|(a, _)| *a == c).unwrap().1
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Control> {
        self.items
            .iter()
            .find(|(_, r)| r.has(x, y))
            .map(|(c, _)| *c)
    }
}

pub const SETTING_COUNT: usize = 8;
pub const LOW_LOAD_SETTING: usize = 3;
pub const MENU_WIDTH: i32 = 340;
pub const MENU_HEIGHT: i32 = 626;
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
    pub fn footer(&self) -> Rect {
        rect(
            self.left.x,
            self.left.y + self.left.h + 8,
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

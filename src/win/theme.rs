#[derive(Clone, Copy)]
pub struct Theme {
    dark: bool,
    help: u32,
    list: u32,
    pub bg: u32,
    pub card: u32,
    pub edge: u32,
    pub fg: u32,
    pub dim: u32,
    pub field: u32,
    pub hover: u32,
    pub accent: u32,
    pub soft: u32,
    pub green: u32,
    pub amber: u32,
    pub red: u32,
    pub outline: u32,
}
impl Theme {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                help: 0x191f2b,
                list: 0x222837,
                bg: 0x10141d,
                card: 0x191f2b,
                edge: 0x303b4e,
                fg: 0xf0f4fc,
                dim: 0xa4b0c6,
                field: 0x111722,
                hover: 0x252f42,
                accent: 0x86b6ff,
                soft: 0x223754,
                green: 0x55e1b5,
                amber: 0xebaa44,
                red: 0xff8794,
                outline: 0x303b4e,
            }
        } else {
            Self {
                dark,
                help: 0xe3eaf1,
                list: 0xe6edf4,
                bg: 0xcbd4df,
                card: 0xdfe6ee,
                edge: 0xaebdce,
                fg: 0x152139,
                dim: 0x495972,
                field: 0xd2dce7,
                hover: 0xcedcf0,
                accent: 0x2054c1,
                soft: 0xc2d6f1,
                green: 0x006749,
                amber: 0x844800,
                red: 0xa61832,
                outline: 0xaebdce,
            }
        }
    }
}
impl Theme {
    pub fn transition(level: f32) -> Self {
        if level <= 0. || level >= 1. {
            return Self::new(level >= 1.);
        }
        // Switch foreground contrast as a unit, never fade text through its background.
        let light = Self::new(false);
        let dark = Self::new(true);
        let mut t = Self::new(level >= 0.5);
        let blend = |a, b| super::paint::blend(a, b, level);
        t.help = blend(light.help, dark.help);
        t.list = blend(light.list, dark.list);
        t.bg = blend(light.bg, dark.bg);
        t.card = blend(light.card, dark.card);
        t.field = blend(light.field, dark.field);
        t.hover = blend(light.hover, dark.hover);
        t.soft = blend(light.soft, dark.soft);
        t.edge = blend(light.edge, dark.edge);
        t.outline = blend(light.outline, dark.outline);
        t
    }
    pub fn status(&self, state: usize) -> u32 {
        match state {
            0 => self.dim,
            1 => self.green,
            2 | 6 | 7 => self.amber,
            _ => self.red,
        }
    }
}
impl Theme {
    pub fn ink(&self, dark: u32, light: u32) -> u32 {
        if self.dark { dark } else { light }
    }
    pub fn help(mut self) -> Self {
        self.card = self.help;
        self
    }
    pub fn picker(mut self) -> Self {
        self.card = self.list;
        self
    }
    pub fn selected(&self, index: usize, hover: f32) -> u32 {
        let strength = if index == super::LOW_LOAD_SETTING {
            0.56 * 0.60
        } else {
            0.56
        };
        super::paint::blend(self.card, self.soft, strength + hover * 0.35)
    }
}

#[test]
fn light_surfaces_and_dark_are_stable() {
    let l = Theme::transition(0.);
    assert_eq!(
        [
            l.bg,
            l.card,
            l.edge,
            l.field,
            l.soft,
            l.hover,
            l.picker().card
        ],
        [
            0xcbd4df, 0xdfe6ee, 0xaebdce, 0xd2dce7, 0xc2d6f1, 0xcedcf0, 0xe6edf4
        ]
    );
    let d = Theme::transition(1.);
    assert_eq!(
        [
            d.bg,
            d.card,
            d.edge,
            d.fg,
            d.dim,
            d.field,
            d.hover,
            d.accent,
            d.soft,
            d.green,
            d.amber,
            d.red,
            d.outline,
            d.picker().card
        ],
        [
            0x10141d, 0x191f2b, 0x303b4e, 0xf0f4fc, 0xa4b0c6, 0x111722, 0x252f42, 0x86b6ff,
            0x223754, 0x55e1b5, 0xebaa44, 0xff8794, 0x303b4e, 0x222837
        ]
    );
    for i in 1..100 {
        let f = i as f32 / 100.;
        let t = Theme::transition(f);
        assert_eq!(
            t.picker().card,
            super::paint::blend(l.picker().card, d.picker().card, f)
        );
    }
}

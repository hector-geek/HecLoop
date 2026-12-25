pub struct Theme {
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
                bg: 0xeff3f9,
                card: 0xffffff,
                edge: 0xced6e4,
                fg: 0x152139,
                dim: 0x52617a,
                field: 0xf7f9fc,
                hover: 0xeff3fa,
                accent: 0x245ccc,
                soft: 0xe1edff,
                green: 0x007859,
                amber: 0x995700,
                red: 0xb71e38,
                outline: 0xced6e4,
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
        [self.dim, self.green, self.amber][state.min(2)]
    }
}

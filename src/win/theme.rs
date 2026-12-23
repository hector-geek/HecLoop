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
                bg: 0x101217,
                card: 0x191c23,
                edge: 0x2b303b,
                fg: 0xf1f4fb,
                dim: 0xa2acbd,
                field: 0x14171d,
                hover: 0x262c37,
                accent: 0x84afff,
                soft: 0x233554,
                green: 0x59dca6,
                amber: 0xebaa44,
                red: 0xff8794,
                outline: 0x353b47,
            }
        } else {
            Self {
                bg: 0xf3f5f9,
                card: 0xffffff,
                edge: 0xdfe3ea,
                fg: 0x182332,
                dim: 0x555f73,
                field: 0xf8f9fc,
                hover: 0xeff3fa,
                accent: 0x235cc9,
                soft: 0xddeafe,
                green: 0x08734c,
                amber: 0x995700,
                red: 0xb71e38,
                outline: 0xcdd4df,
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

// Main-client overlays only. Never used by a tray HWND.
// Composite after EndDraw and delayed icons, before the dirty-region blit.
// The opaque interior is still native text/graphics. A small premultiplied
// tile supplies the subpixel contour and its shadow, including the Help mask.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::win) enum Layer {
    List,
    Help,
    Dialog,
    Prompt,
    Tip,
}

#[derive(Clone, Copy, PartialEq)]
struct StyleKey {
    layer: Layer,
    scale: f32,
    dark: bool,
    edge: u32,
    face: u32,
}
impl StyleKey {
    fn radius(self) -> i32 {
        match self.layer {
            Layer::List => 12,
            Layer::Tip => 10,
            _ => 14,
        }
    }
    fn shade(self) -> f32 {
        if self.layer != Layer::Help {
            0.
        } else if self.dark {
            0.40
        } else {
            0.25
        }
    }
    fn shadow(self) -> (f32, f32, f32) {
        let (offset, sigma, strength) = match self.layer {
            Layer::Tip => (0., 0., 0.),
            Layer::List => (3., 6., if self.dark { 0.24 } else { 0.14 }),
            _ => (5., 10., if self.dark { 0.28 } else { 0.18 }),
        };
        (offset * self.scale, sigma * self.scale, strength)
    }
    // The source is mirrored before measuring distance, so both sides
    // receive exactly the same coverage even for odd destination sizes.
    fn pixel(self, x: f32, y: f32, bottom: bool) -> u32 {
        let r = self.radius() as f32 * self.scale;
        let distance = |v: f32| {
            let a = (r - x).max(0.);
            let b = (r - v).max(0.);
            r - (a * a + b * b).sqrt()
        };
        let d = distance(y);
        // Overlap the native interior by two physical pixels. Leave
        // everything deeper untouched, including ClearType and icons.
        if d >= inset(self.scale) as f32 + 2. {
            return 0;
        }
        let outer = (d + 0.5).clamp(0., 1.);
        let inner = (d + 0.5 - self.scale).clamp(0., 1.);
        let (dy, sigma, power) = self.shadow();
        let shadow = if sigma == 0. || outer == 1. {
            0.
        } else {
            // Gaussian CDF approximation along the rounded normal.
            let z = distance(if bottom { y + dy } else { y - dy }) / sigma;
            power * (0.5 + 0.5 * (0.7978846 * z * (1. + 0.044715 * z * z)).tanh())
        };
        // Source-over, back to front: dim, black shadow, edge and fill.
        let alpha = 1. - (1. - outer) * (1. - self.shade()) * (1. - shadow);
        let channel = |k: u32| {
            let sample = |color: u32| ((color >> k) & 255) as f32;
            (sample(self.edge) * (outer - inner) + sample(self.face) * inner).round() as u32
        };
        ((alpha * 255.).round() as u32) << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
    }
}
fn inset(s: f32) -> i32 {
    (2. * s).round().max(2.) as i32
}

// Tests intercept a single GDI operation on the calling thread only.
#[cfg(test)]
thread_local! {
    static FAULT: std::cell::Cell<(&'static str, usize, usize)> = const { std::cell::Cell::new(("",0,0)) };
}
#[cfg(test)]
pub(super) fn fail(op: &str) -> bool {
    FAULT.with(|f| {
        let (name, skip, remaining) = f.get();
        if name != op || remaining == 0 {
            return false;
        }
        if skip > 0 {
            f.set((name, skip - 1, remaining));
            return false;
        }
        f.set((name, 0, remaining - 1));
        true
    })
}

struct Buffer {
    dc: HDC,
    old: HGDIOBJ,
    bitmap: HBITMAP,
    w: i32,
    h: i32,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Buffer {
    fn new(w: i32, h: i32, init: impl FnOnce(&mut [u32])) -> Option<Self> {
        if w <= 0 || h <= 0 || w.checked_mul(h)? > 32_000_000 {
            return None;
        }
        unsafe {
            #[cfg(test)]
            if fail("dc") {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let mut create =
                || CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            #[cfg(test)]
            let bitmap = if fail("dib") { null_mut() } else { create() };
            #[cfg(not(test))]
            let bitmap = create();
            let old = if bitmap.is_null() || bits.is_null() {
                null_mut()
            } else {
                #[cfg(test)]
                if fail("select") {
                    null_mut()
                } else {
                    SelectObject(dc, bitmap)
                }
                #[cfg(not(test))]
                SelectObject(dc, bitmap)
            };
            if old.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return None;
            }
            let buffer = Self {
                dc,
                old,
                bitmap,
                w,
                h,
            };
            // Fresh top-down 32-bit BI_RGB. No GDI operation has used the
            // selected section yet and the slice cannot escape this call.
            init(std::slice::from_raw_parts_mut(
                bits.cast(),
                (w * h) as usize,
            ));
            Some(buffer)
        }
    }
    fn blend(&self, dst: HDC, to: Rect, from: Rect, opacity: u8, per_pixel: bool) -> bool {
        if to.w <= 0 || to.h <= 0 {
            return true;
        }
        if from.x < 0
            || from.y < 0
            || from.w <= 0
            || from.h <= 0
            || from.x > self.w - from.w
            || from.y > self.h - from.h
        {
            return false;
        }
        unsafe {
            #[cfg(test)]
            if fail(if per_pixel { "blend" } else { "fade" }) {
                return false;
            }
            GdiAlphaBlend(
                dst,
                to.x,
                to.y,
                to.w,
                to.h,
                self.dc,
                from.x,
                from.y,
                from.w,
                from.h,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity,
                    AlphaFormat: if per_pixel { AC_SRC_ALPHA as u8 } else { 0 },
                },
            ) != 0
        }
    }
}

struct Tile {
    key: StyleKey,
    buffer: Buffer,
    pad: i32,
    span: i32,
}
impl Tile {
    fn new(key: StyleKey) -> Option<Self> {
        let (dy, sigma, _) = key.shadow();
        let pad = (dy + 3. * sigma).ceil() as i32;
        let span = (key.radius() as f32 * key.scale + dy).ceil() as i32 + 1;
        let half = pad + span;
        let size = 2 * half + 1;
        let buffer = Buffer::new(size, size, |bits| {
            let fold = |v: i32| (v.min(2 * half - v) - pad) as f32 + 0.5;
            for (i, pixel) in bits.iter_mut().enumerate() {
                let y = i as i32 / size;
                *pixel = key.pixel(fold(i as i32 % size), fold(y), y > half);
            }
        })?;
        Some(Self {
            key,
            buffer,
            pad,
            span,
        })
    }
    fn apply(&self, dc: HDC, d: Rect, dirty: Rect, fade: f32) -> bool {
        let b = d.inset(-self.pad);
        // The first pixel holds exactly the backdrop tint. Outside this
        // tile only solid black is required. Never tint the panel twice.
        if self.key.layer == Layer::Help {
            for r in [
                rect(dirty.x, dirty.y, dirty.w, b.y - dirty.y),
                rect(dirty.x, b.y + b.h, dirty.w, dirty.y + dirty.h - b.y - b.h),
                rect(dirty.x, b.y, b.x - dirty.x, b.h),
                rect(b.x + b.w, b.y, dirty.x + dirty.w - b.x - b.w, b.h),
            ] {
                if r.overlaps(dirty)
                    && !self.buffer.blend(
                        dc,
                        r,
                        rect(0, 0, 1, 1),
                        (255. * fade).round() as u8,
                        true,
                    )
                {
                    return false;
                }
            }
        }
        if !b.overlaps(dirty) {
            return true;
        }
        let n = self.pad + self.span;
        // A change of width or height stretches only constant 1px strips.
        // The centre is fully native and never sampled by the compositor.
        let slices = |len| [(0, n, 0, n), (n, len - 2 * n, n, 1), (len - n, n, n + 1, n)];
        for (y, h, sy, sh) in slices(b.h) {
            for (x, w, sx, sw) in slices(b.w) {
                let to = rect(b.x + x, b.y + y, w, h);
                if (x != n || y != n)
                    && to.overlaps(dirty)
                    && !self.buffer.blend(dc, to, rect(sx, sy, sw, sh), 255, true)
                {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Default)]
struct Slot {
    tile: Option<Tile>,
    bounds: Option<Rect>,
}
#[derive(Default)]
pub(super) struct Cache {
    slots: [Slot; 5],
    fade: Option<Buffer>,
    plain: bool,
    missing: bool,
    shade: f32,
}
impl Canvas {
    pub(in crate::win) fn surface(&self, d: Rect, layer: Layer, dark: bool, edge: u32, face: u32) {
        let s = self.scale;
        let key = StyleKey {
            layer,
            scale: s,
            dark,
            edge,
            face,
        };
        let mut cache = self.chrome.borrow_mut();
        if cache.plain {
            return self.border(d, key.radius(), edge, face);
        }
        if layer == Layer::Help {
            cache.shade = key.shade();
        }
        let slot = &mut cache.slots[layer as usize];
        if slot.tile.as_ref().is_none_or(|t| t.key != key) {
            slot.tile = Tile::new(key)
        }
        let px = d.scaled(s);
        if let Some(t) = &slot.tile
            && px.w.min(px.h) > 2 * t.span
        {
            slot.bounds = Some(px);
            let i = inset(s);
            self.paint_pixels(
                px.inset(i),
                (s * key.radius() as f32 - i as f32).max(0.),
                face,
            );
        } else {
            slot.bounds = None;
            let missing = slot.tile.is_none() || layer == Layer::Help;
            cache.missing |= missing;
            self.border(d, key.radius(), edge, face)
        }
    }
    pub(in crate::win) fn main_frame(
        &mut self,
        screen: HDC,
        regions: &[RECT],
        render: impl Fn(&Canvas),
    ) -> bool {
        for _ in 0..2 {
            self.begin_chrome();
            self.render_regions(regions, &render);
            if self.finish_chrome(regions, 1.) {
                return self.blit(screen, regions);
            }
        }
        self.plain_frame(screen, regions, render)
    }
    // Never repeat a translucent operation over partially composited pixels.
    // On persistent failure repaint native borders without using the cache.
    fn plain_frame(&mut self, screen: HDC, regions: &[RECT], render: impl Fn(&Canvas)) -> bool {
        self.chrome.get_mut().plain = true;
        self.render_regions(regions, render);
        self.chrome.get_mut().plain = false;
        self.blit(screen, regions)
    }
    fn begin_chrome(&mut self) {
        let cache = self.chrome.get_mut();
        cache.missing = false;
        cache.shade = 0.;
        for slot in &mut cache.slots {
            slot.bounds = None
        }
    }
    fn finish_chrome(&self, regions: &[RECT], fade: f32) -> bool {
        let cache = self.chrome.borrow();
        if cache.missing {
            return false;
        }
        for slot in &cache.slots {
            let (Some(tile), Some(b)) = (&slot.tile, slot.bounds) else {
                continue;
            };
            for r in regions {
                let dirty = rect(r.left, r.top, r.right - r.left, r.bottom - r.top);
                unsafe {
                    let mut clip = IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom);
                    if clip > 1
                        && tile.key.layer == Layer::List
                        && let Some(tip) = cache.slots[Layer::Tip as usize].bounds
                    {
                        clip = ExcludeClipRect(self.dc, tip.x, tip.y, tip.x + tip.w, tip.y + tip.h);
                    }
                    let ok = clip == 1 || (clip > 1 && tile.apply(self.dc, b, dirty, fade));
                    if SelectClipRgn(self.dc, null_mut()) == 0 || !ok {
                        return false;
                    }
                }
            }
        }
        true
    }
    pub(in crate::win) fn modal(
        &mut self,
        screen: HDC,
        regions: &[RECT],
        alpha: f32,
        dialog: Rect,
        background: impl Fn(&Canvas),
        panel: impl Fn(&Canvas),
    ) -> bool {
        // Save only the area affected by the panel transition. The rest
        // of the client uses the same opacity directly on the dim layer.
        let b = dialog
            .scaled(self.scale)
            .inset(-(35. * self.scale).ceil() as i32);
        'attempt: for attempt in 0..2 {
            let mut fade = false;
            if alpha < 1. {
                self.render_regions(regions, &background);
                let cache = self.chrome.get_mut();
                if cache.fade.as_ref().is_none_or(|f| (f.w, f.h) != (b.w, b.h)) {
                    cache.fade = Buffer::new(b.w, b.h, |_| {});
                }
                if let Some(f) = &cache.fade {
                    #[cfg(test)]
                    let skip = fail("save");
                    #[cfg(not(test))]
                    let skip = false;
                    let x = b.x.max(0);
                    let y = b.y.max(0);
                    let w = (b.x + b.w).min(self.width) - x;
                    let h = (b.y + b.h).min(self.height) - y;
                    fade = !skip
                        && w > 0
                        && h > 0
                        && unsafe {
                            BitBlt(f.dc, x - b.x, y - b.y, w, h, self.dc, x, y, SRCCOPY) != 0
                        };
                }
                if !fade && attempt == 0 {
                    continue;
                }
            }
            self.begin_chrome();
            self.render_regions(regions, |g| {
                background(g);
                panel(g)
            });
            if !self.finish_chrome(regions, if fade { alpha } else { 1. }) {
                continue;
            }
            if fade && let Some(f) = &self.chrome.get_mut().fade {
                for r in regions {
                    let x = b.x.max(r.left);
                    let y = b.y.max(r.top);
                    let w = (b.x + b.w).min(r.right) - x;
                    let h = (b.y + b.h).min(r.bottom) - y;
                    if !f.blend(
                        self.dc,
                        rect(x, y, w, h),
                        rect(x - b.x, y - b.y, w, h),
                        ((1. - alpha) * 255.).round() as u8,
                        false,
                    ) {
                        continue 'attempt;
                    }
                }
            }
            return self.blit(screen, regions);
        }
        let shade = self.chrome.get_mut().shade;
        self.plain_frame(screen, regions, |g| {
            g.dim.set(shade);
            background(g);
            g.dim.set(0.);
            panel(g);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_arc_and_fractional_stroke() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for layer in [
                Layer::List,
                Layer::Help,
                Layer::Dialog,
                Layer::Prompt,
                Layer::Tip,
            ] {
                for dark in [true, false] {
                    let key = StyleKey {
                        scale,
                        layer,
                        dark,
                        edge: 0xffffff,
                        face: 0,
                    };
                    let thickness: f32 = (0..6)
                        .map(|i| (key.pixel(99., i as f32 + 0.5, false) & 255) as f32 / 255.)
                        .sum();
                    assert!((thickness - scale).abs() < 0.003);
                    let mut partial = 0;
                    for y in 0..30 {
                        for x in 0..30 {
                            let a = key.pixel(x as f32 + 0.5, y as f32 + 0.5, false);
                            let b = key.pixel(y as f32 + 0.5, x as f32 + 0.5, true);
                            assert_eq!(a & 255, b & 255);
                            assert!((a & 255) <= a >> 24);
                            if a & 255 > 0 && a & 255 < 255 {
                                partial += 1;
                            }
                        }
                    }
                    assert!(partial > 3);
                    if layer != Layer::Tip {
                        let ramp = |bottom| {
                            (1..=80)
                                .map(|i| key.pixel(100., 0.5 - i as f32, bottom) >> 24)
                                .collect::<Vec<_>>()
                        };
                        let top = ramp(false);
                        let bottom = ramp(true);
                        assert!(top[0] < bottom[0]);
                        assert!(bottom.windows(2).all(|x| x[0] >= x[1]));
                        assert_eq!(bottom[79], (key.shade() * 255.).round() as u32);
                    }
                }
            }
        }
    }

    #[test]
    fn partial_paints_do_not_accumulate_shadow_or_dim() {
        assert!(Buffer::new(i32::MAX, 2, |_| panic!()).is_none());
        assert!(Buffer::new(0, 80, |_| panic!()).is_none());
        let dst = Buffer::new(640, 480, |_| {}).unwrap();
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let mut g = Canvas::new(dst.dc, 640, 480, scale).unwrap();
            g.device_lost();
            let d = rect(45, 50, 181, 105);
            let whole = rect(0, 0, 640, 480);
            let bg = |c: &Canvas| c.fill(whole, 0, 0xffffff);
            let panel = |c: &Canvas| c.surface(d, Layer::Help, true, 0x345678, 0x223344);
            let paint = |g: &mut Canvas, r| g.modal(dst.dc, &[native(r)], 1., d, bg, panel);
            paint(&mut g, whole);
            let pixel = |x, y| unsafe { GetPixel(dst.dc, x, y) };
            let px = d.scaled(scale);
            assert_eq!(pixel(1, 1), 0x999999);
            assert_eq!(pixel(px.x + 50, px.y + 50), 0x443322);
            assert_eq!(pixel(px.x, px.y + 50), 0x785634);
            let sample = || {
                (px.y - 10..px.y + 26)
                    .flat_map(|y| (px.x - 10..px.x + 26).map(move |x| pixel(x, y)))
                    .collect::<Vec<_>>()
            };
            let a = sample();
            for _ in 0..3 {
                paint(&mut g, rect(px.x - 4, px.y - 4, 29, 18));
            }
            assert_eq!(a, sample());
            let handle = || g.chrome.borrow().slots[1].tile.as_ref().unwrap().buffer.dc;
            let old = handle();
            g.surface(rect(12, 20, 202, 99), Layer::Help, true, 0x345678, 0x223344);
            assert_eq!(old, handle());
            g.frame(dst.dc, whole, bg);
            assert!(sample().iter().all(|v| *v == 0xffffff));
        }
    }

    fn fault_frame(op: &'static str, skip: usize, count: usize, alpha: f32) {
        let dst = Buffer::new(480, 320, |_| {}).unwrap();
        let whole = rect(0, 0, 480, 320);
        let d = rect(100, 80, 250, 150);
        let run = |inject| {
            let mut c = Canvas::new(dst.dc, 480, 320, 1.).unwrap();
            c.device_lost();
            unsafe {
                PatBlt(dst.dc, 0, 0, 480, 320, BLACKNESS);
            }
            if inject {
                FAULT.with(|f| f.set((op, skip, count)));
            }
            let draw = |c: &mut Canvas| {
                c.modal(
                    dst.dc,
                    &[native(whole)],
                    alpha,
                    d,
                    |g| g.fill(whole, 0, 0xffffff),
                    |g| g.surface(d, Layer::Help, true, 0x345678, 0x223344),
                );
                unsafe {
                    [
                        (1, 1),
                        (470, 310),
                        (2, 100),
                        (400, 120),
                        (100, 130),
                        (250, 160),
                        (96, 105),
                    ]
                    .map(|(x, y)| GetPixel(dst.dc, x, y))
                }
            };
            let frame = draw(&mut c);
            if inject {
                FAULT.with(|f| {
                    assert!(f.get().2 < count);
                    f.set(("", 0, 0));
                });
            }
            (frame, draw(&mut c))
        };
        let expected = run(false).0;
        let (actual, next) = run(true);
        assert_eq!(next, expected, "next clean frame: {op}");
        if count == 1 {
            assert_eq!(actual, expected, "single failure: {op}");
        } else {
            assert_ne!(actual[0], 0xffffff);
            assert_ne!(actual[0], 0);
            assert_eq!(actual[0], actual[1]);
            assert_eq!(actual[5], 0x443322);
        }
    }
    #[test]
    fn interrupted_tile_blend() {
        fault_frame("blend", 2, 1, 1.);
    }
    #[test]
    fn persistent_tile_failure() {
        fault_frame("blend", 2, 20, 1.);
        fault_frame("dib", 0, 20, 1.);
    }
    #[test]
    fn missing_dc() {
        fault_frame("dc", 0, 1, 1.);
    }
    #[test]
    fn missing_dib() {
        fault_frame("dib", 0, 1, 1.);
    }
    #[test]
    fn failed_selection() {
        fault_frame("select", 0, 1, 1.);
    }
    #[test]
    fn interrupted_fade() {
        fault_frame("fade", 0, 1, 0.5);
    }
    #[test]
    fn failed_background_copy() {
        fault_frame("save", 0, 1, 0.5);
    }
    #[test]
    fn failed_client_copy() {
        fault_frame("present", 0, 1, 1.);
    }

    #[test]
    fn main_client_retries_failed_regions_once() {
        let whole = rect(0, 0, 480, 320);
        let patch = rect(85, 65, 300, 205);
        let panel_bounds = rect(100, 80, 250, 150);
        let dirty = native(patch);
        let dst = Buffer::new(480, 320, |_| {}).unwrap();
        for forced_gdi in [true, false] {
            let mut c = Canvas::new(dst.dc, 480, 320, 1.).unwrap();
            if forced_gdi {
                c.device_lost();
            }
            eprintln!(
                "main client test forced_gdi={forced_gdi} direct={}",
                c.direct()
            );
            for layer in [
                None,
                Some(Layer::Help),
                Some(Layer::List),
                Some(Layer::Dialog),
            ] {
                let draw = |c: &mut Canvas| {
                    let bg = |g: &Canvas| g.fill(whole, 0, 0xffffff);
                    let panel = |g: &Canvas| {
                        if let Some(z) = layer {
                            g.surface(panel_bounds, z, true, 0x345678, 0x223344)
                        }
                    };
                    let regions = [dirty];
                    if matches!(layer, Some(Layer::Help)) {
                        c.modal(dst.dc, &regions, 0.65, panel_bounds, bg, panel)
                    } else {
                        c.main_frame(dst.dc, &regions, |g| {
                            bg(g);
                            panel(g)
                        })
                    }
                };
                let sample = || unsafe {
                    [(87, 69), (101, 98), (200, 120), (220, 150), (370, 252)]
                        .map(|(x, y)| GetPixel(dst.dc, x, y))
                };
                assert!(draw(&mut c));
                let clean = sample();
                assert_ne!(clean[3], 0);
                for count in [0, 1, 2, 24] {
                    let mut retry = paint::PaintRetry::default();
                    unsafe {
                        PatBlt(dst.dc, 0, 0, 480, 320, BLACKNESS);
                    }
                    FAULT.with(|f| f.set(("present", 0, count)));
                    let ok = draw(&mut c);
                    assert_eq!(ok, count < 2);
                    assert_eq!(retry.finish(dirty, ok), count >= 2);
                    if !ok {
                        assert_eq!(sample(), [0; 5]);
                        let r = retry.pending().unwrap();
                        assert_eq!((r.left, r.top, r.right, r.bottom), (85, 65, 385, 270));
                        let second = draw(&mut c);
                        assert_eq!(second, count == 2);
                        assert!(!retry.finish(dirty, second));
                        assert_eq!(retry.pending().is_some(), count > 2);
                        if !second {
                            // A persistent fault must wait for an independent repaint.
                            assert_eq!(FAULT.with(|f| f.get().2), 20);
                            FAULT.with(|f| f.set(("", 0, 0)));
                            assert!(draw(&mut c));
                            assert!(!retry.finish(dirty, true));
                        }
                    }
                    assert!(retry.pending().is_none());
                    assert_eq!(sample(), clean);
                    assert_eq!(unsafe { GetPixel(dst.dc, 2, 2) }, 0);
                    FAULT.with(|f| f.set(("", 0, 0)));
                }
            }
        }
    }

    #[test]
    fn failed_second_rectangle_preserves_the_paint_bounds() {
        let dst = Buffer::new(480, 320, |_| {}).unwrap();
        let mut c = Canvas::new(dst.dc, 480, 320, 1.).unwrap();
        c.device_lost();
        unsafe {
            PatBlt(dst.dc, 0, 0, 480, 320, BLACKNESS);
        }
        let regions = [
            native(rect(20, 20, 80, 80)),
            native(rect(320, 160, 100, 80)),
        ];
        let bg = |g: &Canvas| g.fill(rect(0, 0, 480, 320), 0, 0xffffff);
        FAULT.with(|f| f.set(("present", 1, 2)));
        let ok = c.main_frame(dst.dc, &regions, bg);
        assert!(!ok);
        assert_eq!(unsafe { GetPixel(dst.dc, 50, 50) }, 0xffffff);
        assert_eq!(unsafe { GetPixel(dst.dc, 355, 185) }, 0);
        let mut retry = paint::PaintRetry::default();
        assert!(retry.finish(native(rect(20, 20, 400, 220)), ok));
        let r = retry.pending().unwrap();
        assert!(c.main_frame(dst.dc, &[r], bg));
        assert_eq!(unsafe { GetPixel(dst.dc, 355, 185) }, 0xffffff);
        assert_eq!(unsafe { GetPixel(dst.dc, 2, 2) }, 0);
        assert!(!retry.finish(r, true));
        FAULT.with(|f| f.set(("", 0, 0)));
    }

    #[test]
    fn deferred_first_frame_checks_geometry_before_copy() {
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                320,
                240,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            let screen = GetDC(hwnd);
            let mut g = Canvas::new(screen, 320, 240, 1.).unwrap();
            let area = rect(0, 0, 320, 240);
            FAULT.with(|f| f.set(("present", 0, 1)));
            g.frame(null_mut(), area, |c| c.fill(area, 0, 0x123456));
            assert_eq!(FAULT.with(|f| f.get().2), 1);
            FAULT.with(|f| f.set(("first", 0, 1)));
            assert!(!g.present_main(hwnd, 1.5));
            assert!(g.resize(screen, 321, 240, 1.));
            assert!(!g.present_main(hwnd, 1.));
            assert_eq!(FAULT.with(|f| f.get().2), 1);
            assert!(g.resize(screen, 320, 240, 1.));
            g.frame(null_mut(), area, |c| c.fill(area, 0, 0x123456));
            assert!(!g.present_main(hwnd, 1.));
            assert_eq!(FAULT.with(|f| f.get().2), 0);
            assert!(g.present_main(hwnd, 1.));
            FAULT.with(|f| f.set(("", 0, 0)));
            ReleaseDC(hwnd, screen);
            DestroyWindow(hwnd);
        }
    }
}

#[test]
fn first_copy_reports_failure_and_recovers() {
    unsafe {
        let h = CreateWindowExW(
            WS_EX_LAYERED,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            220,
            110,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!h.is_null());
        let dc = GetDC(h);
        let c = Canvas::new(dc, 220, 110, 1.).unwrap();
        ReleaseDC(h, dc);
        for n in [0, 1, 2, 100] {
            FAULT.with(|f| f.set(("present", 0, n)));
            assert_eq!(c.present_first(h), n < 2);
            FAULT.with(|f| assert_eq!(f.get().2, n.saturating_sub(2)));
        }
        FAULT.with(|f| f.set(("", 0, 0)));
        assert!(c.present_first(h));
        DestroyWindow(h);
        assert!(!c.present_first(h));
    }
}

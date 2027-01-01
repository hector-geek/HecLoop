// Direct2D renders into an offscreen DC. Only the damaged region is presented.
// The same drawing commands work on a GDI memory DC if D2D creation fails.
use super::*;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
    core::w,
};
mod chrome;
pub(super) use chrome::Layer;
type Style = (i32, bool, bool);
pub(super) fn popup_diameter(radius: i32, scale: f32) -> i32 {
    (2. * radius as f32 * scale).round() as i32
}
// CreateRoundRectRgn excludes the last pixel on each axis. The caller
// owns this region until SetWindowRgn succeeds.
pub(super) fn rounded_region(r: Rect, diameter: i32) -> HRGN {
    unsafe { CreateRoundRectRgn(r.x, r.y, r.x + r.w + 1, r.y + r.h + 1, diameter, diameter) }
}
fn color(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: 1.,
    }
}
fn bgr(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | (c >> 16)
}
fn bounds(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x as _,
        top: r.y as _,
        right: (r.x + r.w) as _,
        bottom: (r.y + r.h) as _,
    }
}
pub(super) fn help_switch_pixels(card: Rect, right: i32, scale: f32, level: f32) -> (Rect, Rect) {
    let px = |d: i32| (d as f32 * scale).round() as i32;
    let c = card.scaled(scale);
    let (w, h, pad) = (px(35), px(19), px(3));
    let track = rect(px(right) - w, c.y + (c.h - h) / 2, w, h);
    let mut thumb = track.inset(pad);
    thumb.x += ((w - h) as f32 * level).round() as i32;
    thumb.w = thumb.h;
    (track, thumb)
}

pub fn native(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}
// Win32 supplies a bounding box in PAINTSTRUCT, even for two distant areas.
// Keep the actual dirty rectangles for hover, keyboard focus and the footer.
#[repr(C)]
pub struct Regions {
    head: RGNDATAHEADER,
    rects: [RECT; 8],
}
impl Regions {
    pub fn as_slice(&self) -> &[RECT] {
        &self.rects[..(self.head.nCount as usize).min(self.rects.len())]
    }
}
pub fn update_regions(h: HWND) -> Regions {
    unsafe {
        let mut regions: Regions = zeroed();
        let region = CreateRectRgn(0, 0, 0, 0);
        if !region.is_null() {
            if GetUpdateRgn(h, region, 0) == COMPLEXREGION
                && GetRegionData(
                    region,
                    size_of::<Regions>() as u32,
                    (&mut regions as *mut Regions).cast(),
                ) == 0
            {
                regions.head.nCount = 0;
            }
            DeleteObject(region);
        }
        regions
    }
}
struct Direct {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: RefCell<HashMap<Style, IDWriteTextFormat>>,
    write: IDWriteFactory,
}
impl Direct {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&color(0), None)?;
            Ok(Self {
                target,
                brush,
                write,
                fonts: RefCell::new(HashMap::new()),
            })
        }
    }
    fn format(&self, style: Style) -> windows::core::Result<IDWriteTextFormat> {
        unsafe {
            if let Some(f) = self.fonts.borrow().get(&style) {
                return Ok(f.clone());
            }
            let (sz, bold, center) = style;
            let f = self.write.CreateTextFormat(
                w!("Segoe UI"),
                None,
                if bold {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                sz as f32,
                w!("en-us"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if center {
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            self.fonts.borrow_mut().insert(style, f.clone());
            Ok(f)
        }
    }
    fn ink(&self, c: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color(c));
        }
        &self.brush
    }
}
// DWrite may accept a missing family but paint no glyphs (notably Wine).
unsafe extern "system" fn mark_font(
    _: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    found: LPARAM,
) -> i32 {
    unsafe {
        *(found as *mut bool) = true;
    }
    0
}
fn segoe(dc: HDC) -> bool {
    unsafe {
        let mut f: LOGFONTW = zeroed();
        f.lfCharSet = DEFAULT_CHARSET;
        for (c, v) in f.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
            *c = v
        }
        let mut found = false;
        EnumFontFamiliesExW(
            dc,
            &f,
            Some(mark_font),
            (&mut found as *mut bool) as isize,
            0,
        );
        found
    }
}
pub struct Canvas {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    d: Option<Direct>,
    fonts: RefCell<HashMap<Style, HFONT>>,
    widths: RefCell<HashMap<Style, HashMap<String, i32>>>,
    icons: RefCell<Vec<(HICON, Rect, Rect)>>,
    lost: Option<std::time::Instant>,
    pub scale: f32,
    pub width: i32,
    pub height: i32,
    scope: std::cell::Cell<Option<Rect>>,
    damage: Rect,
    chrome: RefCell<chrome::Cache>,
    pub dim: std::cell::Cell<f32>,
    pub wash: std::cell::Cell<(u32, f32)>,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            self.d.take();
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            for h in self.fonts.get_mut().values() {
                DeleteObject(*h);
            }
            DeleteDC(self.dc);
        }
    }
}
impl Canvas {
    pub fn new(screen: HDC, w: i32, h: i32, scale: f32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(screen);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            // Private memory DC. Stock objects are borrowed for its lifetime.
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetBkMode(dc, TRANSPARENT as i32);
            let d = segoe(dc).then(|| Direct::new().ok()).flatten().filter(|d| {
                d.target
                    .BindDC(
                        windows::Win32::Graphics::Gdi::HDC(dc),
                        &windows::Win32::Foundation::RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        },
                    )
                    .is_ok()
            });
            Some(Self {
                dc,
                bitmap,
                old,
                d,
                fonts: RefCell::default(),
                widths: RefCell::default(),
                icons: RefCell::default(),
                lost: None,
                scale,
                width: w,
                height: h,
                dim: Default::default(),
                wash: Default::default(),
                scope: Default::default(),
                chrome: RefCell::default(),
                damage: rect(0, 0, w, h),
            })
        }
    }
    // Rebind the render target instead of rebuilding DirectWrite and device
    // resources on each drag message. Keep the old bitmap until allocation succeeds.
    pub fn resize(&mut self, screen: HDC, w: i32, h: i32, scale: f32) -> bool {
        if (w, h, self.scale) == (self.width, self.height, scale) {
            return true;
        }
        unsafe {
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            if bitmap.is_null() {
                return false;
            }
            if SelectObject(self.dc, bitmap).is_null() {
                DeleteObject(bitmap);
                return false;
            }
            DeleteObject(self.bitmap);
            self.bitmap = bitmap;
            self.width = w;
            self.height = h;
            if self.scale != scale {
                *self.chrome.get_mut() = chrome::Cache::default();
                self.reset_metrics();
            }
            self.scale = scale;
            if let Some(d) = &self.d
                && d.target
                    .BindDC(
                        windows::Win32::Graphics::Gdi::HDC(self.dc),
                        &windows::Win32::Foundation::RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        },
                    )
                    .is_err()
            {
                self.device_lost();
            }
            true
        }
    }
    fn device_lost(&mut self) {
        self.reset_metrics();
        self.d = None;
        self.lost = Some(std::time::Instant::now());
    }
    // Retry only on actual paints and never loop on a failing device. A backend
    // change must redraw the whole client to keep text metrics consistent.
    pub fn recover(&mut self, screen: HDC) -> bool {
        if self.lost.is_some_and(|at| at.elapsed().as_secs() >= 2) {
            self.lost = Some(std::time::Instant::now());
            if let Some(next) = Self::new(screen, self.width, self.height, self.scale)
                && next.direct()
            {
                *self = next;
                return true;
            }
        }
        false
    }
    pub fn direct(&self) -> bool {
        self.d.is_some()
    }
    #[cfg(test)]
    pub fn frame(&mut self, screen: HDC, damage: Rect, render: impl Fn(&Canvas)) {
        self.main_frame(screen, &[native(damage)], render);
    }
    pub(super) fn render_regions(&mut self, regions: &[RECT], render: impl Fn(&Canvas)) {
        unsafe {
            loop {
                self.icons.borrow_mut().clear();
                if let Some(d) = &self.d {
                    d.target.BeginDraw();
                }
                for r in regions {
                    self.damage = rect(r.left, r.top, r.right - r.left, r.bottom - r.top);
                    if let Some(d) = &self.d {
                        d.target
                            .PushAxisAlignedClip(&bounds(self.damage), D2D1_ANTIALIAS_MODE_ALIASED);
                    } else {
                        IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom);
                    }
                    render(self);
                    if let Some(d) = &self.d {
                        d.target.PopAxisAlignedClip();
                    } else {
                        SelectClipRgn(self.dc, null_mut());
                    }
                }
                if let Some(d) = &self.d
                    && d.target.EndDraw(None, None).is_err()
                {
                    self.device_lost();
                    continue;
                }
                break;
            }
            // GDI icon compositing happens after EndDraw. Preserve the source
            // clip as a single translucent icon can intersect several regions.
            for &(icon, r, clip) in self.icons.borrow().iter() {
                IntersectClipRect(self.dc, clip.x, clip.y, clip.x + clip.w, clip.y + clip.h);
                DrawIconEx(self.dc, r.x, r.y, icon, r.w, r.h, 0, null_mut(), DI_NORMAL);
                SelectClipRgn(self.dc, null_mut());
            }
        }
    }
    fn blit(&self, screen: HDC, regions: &[RECT]) -> bool {
        if screen.is_null() {
            return true; // Offscreen preparation only.
        }
        let mut complete = true;
        unsafe {
            'region: for r in regions {
                if r.left >= r.right || r.top >= r.bottom {
                    continue;
                }
                // SRCCOPY is idempotent. Retry once without queuing another WM_PAINT.
                for _ in 0..2 {
                    #[cfg(test)]
                    if chrome::fail("present") {
                        continue;
                    }
                    let ok = BitBlt(
                        screen,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        self.dc,
                        r.left,
                        r.top,
                        SRCCOPY,
                    );
                    if ok != 0 {
                        continue 'region;
                    }
                }
                complete = false;
            }
        }
        complete
    }
    // A hidden HWND can have an empty destination clip. Publish the already
    // rendered bitmap as soon as it is visible, before focus or a queued paint.
    pub fn present_first(&self, hwnd: HWND) -> bool {
        unsafe {
            let mut r = zeroed();
            if GetClientRect(hwnd, &mut r) == 0 || (r.right, r.bottom) != (self.width, self.height)
            {
                return false;
            }
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return false;
            }
            let copied = self.blit(dc, &[r]);
            let flushed = GdiFlush() != 0;
            ReleaseDC(hwnd, dc);
            copied && flushed
        }
    }
    // Main HWND only. The tray retains its original presentation path.
    pub fn present_main(&self, hwnd: HWND, scale: f32) -> bool {
        unsafe {
            let mut r = zeroed();
            if GetClientRect(hwnd, &mut r) == 0
                || (r.right, r.bottom, scale) != (self.width, self.height, self.scale)
            {
                return false;
            }
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return false;
            }
            #[cfg(test)]
            if chrome::fail("first") {
                ReleaseDC(hwnd, dc);
                return false;
            }
            let ok = BitBlt(dc, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
            GdiFlush();
            ReleaseDC(hwnd, dc);
            ok != 0
        }
    }
    pub fn inside(&self, r: Rect) -> bool {
        let r = r.scaled(self.scale);
        let d = self.damage;
        d.x >= r.x && d.y >= r.y && d.x + d.w <= r.x + r.w && d.y + d.h <= r.y + r.h
    }
    pub fn visible(&self, r: Rect) -> bool {
        self.intersects(r.scaled(self.scale), true)
    }
    fn intersects(&self, mut r: Rect, rounded: bool) -> bool {
        // The GDI RoundRect call includes the last row and column, even
        // when only one of them intersects the dirty region.
        if rounded && self.d.is_none() {
            r.w += 1;
            r.h += 1;
        }
        r.overlaps(self.damage)
    }
    // Rows retain their full geometry. Clip both renderers and delayed
    // icon compositing to the same visible region, including during resize.
    pub fn clipped(&self, area: Rect, draw: impl FnOnce()) {
        let r = area.scaled(self.scale);
        let prior = self.scope.get();
        let damage = prior.unwrap_or(self.damage);
        let x = r.x.max(damage.x);
        let y = r.y.max(damage.y);
        let clip = rect(
            x,
            y,
            (r.x + r.w).min(damage.x + damage.w) - x,
            (r.y + r.h).min(damage.y + damage.h) - y,
        );
        if clip.w <= 0 || clip.h <= 0 {
            return;
        }
        unsafe {
            let saved = if let Some(d) = &self.d {
                d.target
                    .PushAxisAlignedClip(&bounds(clip), D2D1_ANTIALIAS_MODE_ALIASED);
                0
            } else {
                let id = SaveDC(self.dc);
                if id == 0 {
                    return;
                }
                if IntersectClipRect(self.dc, x, y, x + clip.w, y + clip.h) == 0 {
                    RestoreDC(self.dc, id);
                    return;
                }
                id
            };
            self.scope.set(Some(clip));
            draw();
            self.scope.set(prior);
            if let Some(d) = &self.d {
                d.target.PopAxisAlignedClip();
            } else {
                RestoreDC(self.dc, saved);
            }
        }
    }
    pub fn icon(&self, h: HICON, r: Rect) {
        if self.visible(r) {
            self.icons.borrow_mut().push((
                h,
                r.scaled(self.scale),
                self.scope.get().unwrap_or(self.damage),
            ))
        }
    }
    pub fn fill(&self, r: Rect, rad: i32, c: u32) {
        let mut px = r.scaled(self.scale);
        if r.w == 1 {
            px.w = px.w.max(1);
        }
        if r.h == 1 {
            px.h = px.h.max(1);
        }
        self.fill_pixels(px, rad, c);
    }
    // Round the two edges around one physical axis. Rounding the thumb's
    // logical edges separately can change its vertical margins at fractional DPI.
    pub(super) fn help_switch(&self, card: Rect, right: i32, level: f32, off: u32) {
        let (track, thumb) = help_switch_pixels(card, right, self.scale, level);
        self.fill_pixels(track, 10, paint::blend(off, 0x3973dc, level));
        self.fill_pixels(thumb, 7, 0xffffff);
    }
    fn tint(&self, ink: u32) -> u32 {
        let (paper, fade) = self.wash.get();
        let ink = if fade > 0. {
            paint::blend(ink, paper, fade)
        } else {
            ink
        };
        if self.dim.get() == 0. {
            ink
        } else {
            paint::blend(ink, 0x050910, self.dim.get())
        }
    }
    fn fill_pixels(&self, r: Rect, rad: i32, c: u32) {
        self.paint_pixels(r, rad as f32 * self.scale, c);
    }
    fn paint_pixels(&self, r: Rect, rad: f32, c: u32) {
        unsafe {
            if !self.intersects(r, rad > 0.) || r.w < 1 || r.h < 1 {
                return;
            }
            let c = self.tint(c);
            let k = rad.min(r.w.min(r.h) as f32 / 2.);
            if let Some(d) = &self.d {
                if rad == 0. {
                    d.target.FillRectangle(&bounds(r), d.ink(c))
                } else {
                    d.target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: bounds(r),
                            radiusX: k,
                            radiusY: k,
                        },
                        d.ink(c),
                    )
                }
                return;
            }
            SetDCBrushColor(self.dc, bgr(c));
            // Avoid rasterizing the corners of a whole card for a small interior repaint.
            let clip = self.damage;
            let pad = k.ceil() as i32 + 1;
            // RoundRect draws through the final pixel (right/bottom + 1).
            // Never substitute a rectangular fill on a clip crossing an edge.
            let inside = clip.x >= r.x
                && clip.y >= r.y
                && clip.x + clip.w <= r.x + r.w
                && clip.y + clip.h <= r.y + r.h;
            let middle = (clip.x >= r.x + pad && clip.x + clip.w <= r.x + r.w - pad)
                || (clip.y >= r.y + pad && clip.y + clip.h <= r.y + r.h - pad);
            if rad == 0. || (inside && middle) {
                let x = r.x.max(clip.x);
                let y = r.y.max(clip.y);
                PatBlt(
                    self.dc,
                    x,
                    y,
                    (r.x + r.w).min(clip.x + clip.w) - x,
                    (r.y + r.h).min(clip.y + clip.h) - y,
                    PATCOPY,
                );
            } else {
                RoundRect(
                    self.dc,
                    r.x,
                    r.y,
                    r.x + r.w + 1,
                    r.y + r.h + 1,
                    (2. * k) as i32,
                    (2. * k) as i32,
                );
            }
        }
    }
    pub fn line(&self, p: (i32, i32), q: (i32, i32), w: i32, c: u32) {
        self.stroke(p, q, w as f32, c, false)
    }
    pub fn stroke(&self, p: (i32, i32), q: (i32, i32), width: f32, c: u32, round: bool) {
        unsafe {
            let c = self.tint(c);
            let s = self.scale;
            let x = |a: i32| a as f32 * s;
            if let Some(d) = &self.d {
                let point = |(a, b)| D2D_POINT_2F { x: x(a), y: x(b) };
                let brush = d.ink(c);
                d.target
                    .DrawLine(point(p), point(q), brush, width * s, None);
                if round {
                    let radius = width * s / 2.;
                    for end in [p, q] {
                        d.target.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: point(end),
                                radiusX: radius,
                                radiusY: radius,
                            },
                            brush,
                        );
                    }
                }
                return;
            }
            let pen = CreatePen(PS_SOLID, ((width * s).round() as i32).max(1), bgr(c));
            let old = SelectObject(self.dc, pen);
            MoveToEx(self.dc, x(p.0) as i32, x(p.1) as i32, null_mut());
            LineTo(self.dc, x(q.0) as i32, x(q.1) as i32);
            SelectObject(self.dc, old);
            DeleteObject(pen);
        }
    }
    fn font(&self, style: Style) -> HFONT {
        let (px, bold, _) = style;
        unsafe {
            let mut fonts = self.fonts.borrow_mut();
            *fonts.entry(style).or_insert_with(|| {
                CreateFontW(
                    -px,
                    0,
                    0,
                    0,
                    if bold { 600 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Segoe UI").as_ptr(),
                )
            })
        }
    }
    pub fn width(&self, value: &str, size: i32) -> i32 {
        self.text_width(value, size, false)
    }
    pub fn text_width(&self, value: &str, size: i32, bold: bool) -> i32 {
        if value.is_empty() {
            return 0;
        }
        let style = ((size as f32 * self.scale).round() as i32, bold, false);
        if let Some(&width) = self.widths.borrow().get(&style).and_then(|m| m.get(value)) {
            return width;
        }
        let result = self.measure(value, style);
        // Do not retain large clipboard entries or grow across arbitrary DPI values.
        if value.len() <= 96 {
            let mut widths = self.widths.borrow_mut();
            if widths.len() >= 24 {
                widths.clear()
            }
            let cache = widths.entry(style).or_default();
            if cache.len() >= 128 {
                cache.clear()
            }
            cache.insert(value.into(), result);
        }
        result
    }
    pub fn reset_metrics(&mut self) {
        self.widths.get_mut().clear()
    }
    fn measure(&self, value: &str, style: Style) -> i32 {
        let b: Vec<_> = value.encode_utf16().collect();
        unsafe {
            if let Some(d) = &self.d
                && let Ok(f) = d.format(style)
                && let Ok(layout) = d.write.CreateTextLayout(&b, &f, 4096., 128.)
            {
                let mut m = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut m).is_ok() {
                    return (m.widthIncludingTrailingWhitespace / self.scale).round() as i32;
                }
            }
            let old = SelectObject(self.dc, self.font(style));
            let mut extent = zeroed();
            GetTextExtentPoint32W(self.dc, b.as_ptr(), b.len() as i32, &mut extent);
            SelectObject(self.dc, old);
            (extent.cx as f32 / self.scale).round() as i32
        }
    }
    pub fn label(&self, r: Rect, t: &str, size: i32, c: u32, bold: bool, center: bool) {
        unsafe {
            let r = r.scaled(self.scale);
            if !r.overlaps(self.damage) || t.is_empty() {
                return;
            }
            let c = self.tint(c);
            let px = (size as f32 * self.scale).round() as i32;
            let style = (px, bold, center);
            let mut short = [0u16; 128];
            let long;
            let b = if t.len() <= short.len() {
                let mut n = 0;
                for ch in t.encode_utf16() {
                    short[n] = ch;
                    n += 1;
                }
                &short[..n]
            } else {
                long = t.encode_utf16().collect::<Vec<_>>();
                long.as_slice()
            };
            if let Some(d) = &self.d {
                if let Ok(f) = d.format(style) {
                    d.target.DrawText(
                        b,
                        &f,
                        &bounds(r),
                        d.ink(c),
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                return;
            }
            let font = self.font(style);
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, bgr(c));
            DrawTextW(
                self.dc,
                b.as_ptr(),
                b.len() as i32,
                &mut native(r),
                DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { 0 },
            );
            SelectObject(self.dc, old);
        }
    }
    pub fn txt(&self, r: Rect, t: &str, sz: i32, c: u32) {
        self.label(r, t, sz, c, false, false)
    }
    pub fn mid(&self, r: Rect, t: &str, sz: i32, c: u32) {
        self.label(r, t, sz, c, true, true)
    }
    // The HWND region clips the outside. Initialize even the corner pixels
    // before presentation. Inset physical edges equally, including at odd DPI.
    pub fn popup_surface(&self, radius: i32, edge: u32, bg: u32) {
        let outer = rect(0, 0, self.width, self.height);
        self.fill_pixels(outer, 0, edge);
        let inset = (self.scale.round() as i32).max(1);
        let inner = outer.inset(inset);
        let diameter = popup_diameter(radius, self.scale) - 2 * inset;
        if self.d.is_some() {
            self.paint_pixels(inner, diameter as f32 / 2., bg);
        } else {
            unsafe {
                // Use the same rasterizer as SetWindowRgn on the fallback path.
                let region = rounded_region(inner, diameter);
                if !region.is_null() {
                    SetDCBrushColor(self.dc, bgr(self.tint(bg)));
                    FillRgn(self.dc, region, GetStockObject(DC_BRUSH));
                    DeleteObject(region);
                } else {
                    self.fill_pixels(inner, radius - 1, bg);
                }
            }
        }
    }
    pub fn border(&self, r: Rect, rad: i32, edge: u32, bg: u32) {
        self.fill(r, rad, edge);
        // A one-DIP inset may round to zero on one edge of a compact view.
        if self.scale < 1.0 {
            self.fill_pixels(r.scaled(self.scale).inset(1), rad - 1, bg)
        } else {
            self.fill(r.inset(1), rad - 1, bg)
        }
    }
}

#[cfg(test)]
#[test]
fn buffers_and_fonts() {
    unsafe {
        let co = windows_sys::Win32::System::Com::CoInitializeEx(null_mut(), 2);
        let dc = GetDC(null_mut());
        assert!(!dc.is_null());
        let first = GetGuiResources(GetCurrentProcess(), 0);
        for i in 0..50 {
            let mut g = Canvas::new(dc, 200, 90, 1. + (i % 5) as f32 * 0.25).unwrap();
            let before = g.direct();
            assert!(g.resize(dc, 210, 100, 1.0));
            assert!(g.resize(dc, 200, 90, 1. + (i % 5) as f32 * 0.25));
            let dst = CreateCompatibleDC(dc);
            let b = CreateCompatibleBitmap(dc, 200, 90);
            let old = SelectObject(dst, b);
            g.frame(dst, rect(0, 0, 200, 90), |c| {
                c.fill(rect(0, 0, 200, 90), 0, 0x151729);
                c.txt(rect(0, 0, 190, 40), "Клавиша / Key", 14, 0xf0f0f0);
            });
            assert_eq!(GetPixel(dst, 1, 89), bgr(0x151729));
            assert!((0..80).any(|y| (0..150).any(|x| GetPixel(dst, x, y) != bgr(0x151729))));
            if i == 0 {
                println!("D2D before/after {} / {}", before, g.direct());
                // Exercise device-loss fallback independently of driver support.
                g.device_lost();
                assert!(!g.recover(dc));
                g.frame(dst, rect(0, 0, 100, 90), |c| {
                    c.fill(rect(0, 0, 200, 90), 0, 0x305172);
                });
                assert_eq!(GetPixel(dst, 99, 80), bgr(0x305172));
                assert_eq!(GetPixel(dst, 100, 80), bgr(0x151729));
                // Moving over a link at the bottom of Help must leave the same
                // border pixels as a full paint, even with a narrow dirty clip.
                let panel = |c: &Canvas| {
                    c.fill(rect(0, 0, 200, 90), 0, 0x101217);
                    c.border(rect(10, 10, 180, 66), 14, 0x353b47, 0x191c23);
                };
                g.frame(dst, rect(0, 0, 200, 90), panel);
                let sample = || (72..80).map(|y| GetPixel(dst, 80, y)).collect::<Vec<_>>();
                let full = sample();
                g.frame(dst, rect(36, 46, 120, 40), panel);
                assert_eq!(full, sample());
                g.frame(dst, rect(36, 75, 120, 1), panel);
                assert_eq!(full, sample());
                g.lost = Some(std::time::Instant::now() - std::time::Duration::from_secs(3));
                let restored = g.recover(dc);
                assert_eq!(restored, g.direct());
                if before {
                    assert!(restored)
                }
            }
            SelectObject(dst, old);
            DeleteObject(b);
            DeleteDC(dst);
        }
        let end = GetGuiResources(GetCurrentProcess(), 0);
        println!("GDI {first} -> {end} (0 = counter unavailable)");
        if first > 0 {
            assert!(end <= first + 8)
        }
        ReleaseDC(null_mut(), dc);
        if co >= 0 {
            windows_sys::Win32::System::Com::CoUninitialize();
        }
    }
}

#[cfg(test)]
#[test]
fn popup_surfaces_cover_every_edge_and_release_fallback_objects() {
    unsafe {
        let dc = GetDC(null_mut());
        assert!(!dc.is_null());
        let dst = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, 201, 111);
        let old = SelectObject(dst, bitmap);
        let first = GetGuiResources(GetCurrentProcess(), 0);
        for dpi in [96, 106, 120, 130, 144, 168, 192] {
            let mut g = Canvas::new(dc, 201, 111, dpi as f32 / 96.).unwrap();
            for fallback in [false, true] {
                if fallback {
                    g.device_lost();
                }
                for radius in [10, 11, 12] {
                    g.frame(dst, rect(0, 0, 201, 111), |c| {
                        c.popup_surface(radius, 0x213042, 0xebeced)
                    });
                    println!("surface {dpi} {radius} direct {}", g.direct());
                    for (x, y) in [
                        (0, 0),
                        (0, 110),
                        (200, 0),
                        (200, 110),
                        (100, 0),
                        (100, 110),
                        (200, 55),
                        (0, 55),
                    ] {
                        assert_eq!(GetPixel(dst, x, y), bgr(0x213042));
                    }
                    assert_eq!(GetPixel(dst, 100, 55), bgr(0xebeced));
                }
            }
        }
        let last = GetGuiResources(GetCurrentProcess(), 0);
        println!("GDI before {first}, after {last}");
        SelectObject(dst, old);
        DeleteObject(bitmap);
        DeleteDC(dst);
        ReleaseDC(null_mut(), dc);
    }
}

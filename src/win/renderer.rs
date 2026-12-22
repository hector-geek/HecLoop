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
type Style = (i32, bool, bool);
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
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    d: Option<Direct>,
    fonts: RefCell<HashMap<Style, HFONT>>,
    icons: RefCell<Vec<(HICON, Rect)>>,
    pub scale: f32,
    pub width: i32,
    pub height: i32,
    damage: Rect,
    pub dim: std::cell::Cell<f32>,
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
                icons: RefCell::default(),
                scale,
                width: w,
                height: h,
                dim: Default::default(),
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
                self.d = None
            }
            true
        }
    }
    pub fn direct(&self) -> bool {
        self.d.is_some()
    }
    pub fn frame(&mut self, screen: HDC, damage: Rect, render: impl Fn(&Canvas)) {
        self.paint_regions(screen, &[native(damage)], render)
    }
    pub fn paint_regions(&mut self, screen: HDC, regions: &[RECT], render: impl Fn(&Canvas)) {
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
                    self.d = None;
                    continue;
                }
                break;
            }
            for &(icon, r) in self.icons.borrow().iter() {
                DrawIconEx(self.dc, r.x, r.y, icon, r.w, r.h, 0, null_mut(), DI_NORMAL);
            }
            for r in regions {
                BitBlt(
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
            }
        }
    }
    pub fn visible(&self, r: Rect) -> bool {
        r.scaled(self.scale).overlaps(self.damage)
    }
    pub fn icon(&self, h: HICON, r: Rect) {
        if self.visible(r) {
            self.icons.borrow_mut().push((h, r.scaled(self.scale)))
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
    fn tint(&self, ink: u32) -> u32 {
        if self.dim.get() == 0. {
            ink
        } else {
            paint::blend(ink, 0x050910, self.dim.get())
        }
    }
    fn fill_pixels(&self, r: Rect, rad: i32, c: u32) {
        unsafe {
            if !r.overlaps(self.damage) || r.w < 1 || r.h < 1 {
                return;
            }
            let c = self.tint(c);
            let k = (rad as f32 * self.scale).min(r.w.min(r.h) as f32 / 2.);
            if let Some(d) = &self.d {
                if rad == 0 {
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
            let prev = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(self.dc, bgr(c));
            if rad == 0 {
                PatBlt(self.dc, r.x, r.y, r.w, r.h, PATCOPY);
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
            SelectObject(self.dc, prev);
            SelectObject(self.dc, pen);
        }
    }
    pub fn line(&self, p: (i32, i32), q: (i32, i32), w: i32, c: u32) {
        unsafe {
            let c = self.tint(c);
            let s = self.scale;
            let x = |a: i32| a as f32 * s;
            if let Some(d) = &self.d {
                let point = |(a, b)| D2D_POINT_2F { x: x(a), y: x(b) };
                d.target.DrawLine(point(p), point(q), d.ink(c), x(w), None);
                return;
            }
            let pen = CreatePen(PS_SOLID, (x(w).round() as i32).max(1), bgr(c));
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
        if value.is_empty() {
            return 0;
        }
        let style = ((size as f32 * self.scale).round() as i32, false, false);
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
            let b: Vec<u16> = t.encode_utf16().collect();
            if let Some(d) = &self.d {
                if let Ok(f) = d.format(style) {
                    d.target.DrawText(
                        &b,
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

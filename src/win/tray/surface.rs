// The content HWND always has exactly the hit-test dimensions. Only zero-alpha
// pixels are outside its silhouette. The shadow cannot intercept cross-thread
// clicks (a separate transparent layered window, not just HTTRANSPARENT).
use super::*;

struct Dib {
    dc: HDC,
    old: HGDIOBJ,
    bitmap: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Dib {
    fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 || w.checked_mul(h)? > 32_000_000 {
            return None;
        }
        unsafe {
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
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = if bitmap.is_null() || bits.is_null() {
                null_mut()
            } else {
                SelectObject(dc, bitmap)
            };
            if old.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                old,
                bitmap,
                bits: bits.cast(),
                w,
                h,
            })
        }
    }
    fn pixels(&mut self) -> &mut [u32] {
        // A top-down BGRA section has a pitch of exactly 4*w. Flush before
        // transferring exclusive access from GDI to this thread.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }
    fn send(&self, h: HWND, x: i32, y: i32, alpha: u8) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                h,
                null_mut(),
                &POINT { x, y },
                &SIZE {
                    cx: self.w,
                    cy: self.h,
                },
                self.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            ) != 0
        }
    }
}
// Signed distance at the pixel centre, positive inside. Opposite edges
// are reflected before evaluation, including odd-sized physical rectangles.
fn distance(x: f32, y: f32, r: f32) -> f32 {
    let a = r - x;
    let b = r - y;
    if a <= 0. || b <= 0. {
        x.min(y)
    } else {
        r - (a * a + b * b).sqrt()
    }
}
fn coverage(d: f32) -> f32 {
    (d + 0.5).clamp(0., 1.)
}
fn pixel(d: f32, scale: f32, t: Theme) -> u32 {
    let a = coverage(d);
    let inner = coverage(d - scale);
    let channel = |k: u32| {
        let val = |c: u32| ((c >> k) & 255) as f32;
        (val(t.outline) * (a - inner) + val(t.card) * inner).round() as u32
    };
    ((a * 255.).round() as u32) << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
}
struct Shadow {
    hwnd: HWND,
    mask: Dib,
    pad: i32,
    dy: i32,
    last: Option<(i32, i32, u8)>,
}
impl Drop for Shadow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
impl Shadow {
    fn new(w: i32, h: i32, s: f32, r: f32) -> Option<Self> {
        // CSS blur radius 12 DIP corresponds to sigma 6. Approximate the
        // Gaussian integral along the normal, truncated at three sigma.
        let sigma = 6. * s;
        let pad = (3. * sigma).ceil() as i32;
        let dy = (3. * s).round() as i32;
        let mut mask = Dib::new(w + 2 * pad, h + 2 * pad)?;
        let stride = mask.w as usize;
        for (j, row) in mask.pixels().chunks_exact_mut(stride).enumerate() {
            let y = j as i32 - pad;
            let yt = y.min(h - 1 - y) as f32 + 0.5;
            let y0 = (y + dy).min(h - 1 - y - dy) as f32 + 0.5;
            for (i, p) in row.iter_mut().enumerate() {
                let x = i as i32 - pad;
                let xt = x.min(w - 1 - x) as f32 + 0.5;
                if xt > r && y0 > r {
                    continue;
                }
                let outside = 1. - coverage(distance(xt, y0, r));
                if outside <= 0. {
                    continue;
                }
                let z = distance(xt, yt, r) / sigma;
                let cdf = 0.5 + 0.5 * (0.7978846 * z * (1. + 0.044715 * z * z)).tanh();
                *p = ((255. * outside * cdf).round() as u32) << 24;
            }
        }
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED
                    | WS_EX_TOPMOST,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            Some(Self {
                hwnd,
                mask,
                pad,
                dy,
                last: None,
            })
        }
    }
    fn sync(&mut self, owner: HWND, x: i32, y: i32, alpha: u8) {
        if self.last == Some((x, y, alpha)) {
            return;
        }
        unsafe {
            if alpha == 0
                || !self
                    .mask
                    .send(self.hwnd, x - self.pad, y - self.pad + self.dy, alpha)
            {
                ShowWindow(self.hwnd, SW_HIDE);
            } else {
                SetWindowPos(
                    self.hwnd,
                    owner,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            }
        }
        self.last = Some((x, y, alpha));
    }
}
#[derive(Default)]
pub(super) struct Surface {
    layer: Option<Dib>,
    shadow: Option<Shadow>,
    fallback: bool,
    dark: bool,
}
impl Surface {
    fn compose(&mut self, c: &Canvas, radius: i32, t: Theme) -> bool {
        let (w, h, s) = (c.width, c.height, c.scale);
        let r = radius as f32 * s;
        if self.layer.as_ref().is_none_or(|b| (b.w, b.h) != (w, h)) {
            self.layer = Dib::new(w, h);
            self.shadow = Shadow::new(w, h, s, r);
        }
        let Some(dib) = &mut self.layer else {
            return false;
        };
        if unsafe { BitBlt(dib.dc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY) } == 0 {
            return false;
        }
        let end = (r + 1.).ceil() as usize;
        for (j, row) in dib.pixels().chunks_exact_mut(w as usize).enumerate() {
            let y = j.min(h as usize - 1 - j) as f32 + 0.5;
            // Force opaque alpha for GDI text and icons. Only edge bands
            // need analytic colour and alpha, independent of backend.
            for p in &mut *row {
                *p |= 0xff000000;
            }
            let len = row.len();
            let count = if y < s + 1.5 {
                len.div_ceil(2)
            } else {
                end.min(len)
            };
            for i in 0..count {
                let d = distance(i as f32 + 0.5, y, r);
                if d < s + 1.5 {
                    let col = pixel(d, s, t);
                    row[i] = col;
                    row[len - 1 - i] = col;
                }
            }
        }
        true
    }
    pub(super) fn show(&mut self, h: HWND, b: Rect, alpha: f32) -> bool {
        let a = (255. * alpha).round() as u8;
        if self.fallback {
            unsafe {
                return SetLayeredWindowAttributes(h, 0, a, LWA_ALPHA) != 0;
            }
        }
        if !self.layer.as_ref().is_some_and(|v| v.send(h, b.x, b.y, a)) {
            return false;
        }
        if let Some(sh) = &mut self.shadow {
            sh.sync(
                h,
                b.x,
                b.y,
                (a as f32 * if self.dark { 0.24 } else { 0.14 }).round() as u8,
            );
        }
        true
    }
    pub(super) fn present(
        &mut self,
        h: HWND,
        c: &Canvas,
        b: Rect,
        alpha: f32,
        radius: i32,
        t: Theme,
    ) -> bool {
        self.dark = t.fg == Theme::new(true).fg;
        if !self.fallback {
            // Retry a transient blit or upload once before changing HWND mode.
            for _ in 0..2 {
                if self.compose(c, radius, t) && self.show(h, b, alpha) {
                    return true;
                }
            }
        }
        self.shadow = None;
        self.layer = None;
        if !self.fallback {
            // Switch the HWND once. Never mix constant and per-pixel alpha.
            unsafe {
                let style = GetWindowLongW(h, GWL_EXSTYLE);
                SetWindowLongW(h, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
                SetWindowLongW(h, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
            }
            self.fallback = true;
        }
        unsafe {
            if SetWindowPos(
                h,
                null_mut(),
                b.x,
                b.y,
                b.w,
                b.h,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS,
            ) == 0
                || !shape(h, b, c.scale, radius)
                || !self.show(h, b, alpha)
            {
                return false;
            }
        }
        c.present_first(h)
    }
    pub(super) fn first(&self, h: HWND, c: &Canvas) -> bool {
        !self.fallback || c.present_first(h)
    }
}

#[cfg(test)]
pub(super) fn region_mask(region: HRGN, w: i32, h: i32) -> Vec<bool> {
    let mut dib = Dib::new(w, h).expect("region test bitmap");
    dib.pixels().fill(0);
    unsafe {
        assert_ne!(FillRgn(dib.dc, region, GetStockObject(WHITE_BRUSH)), 0);
    }
    dib.pixels().iter().map(|p| p & 0xffffff != 0).collect()
}

#[test]
fn fractional_stroke_and_transparent_corners() {
    for dpi in [96, 120, 144, 168, 192] {
        let s = dpi as f32 / 96.;
        for radius in [10, 12] {
            let r = radius as f32 * s;
            for dark in [false, true] {
                let t = Theme::new(dark);
                assert_eq!(pixel(distance(0.5, 0.5, r), s, t), 0);
                let mut weight = 0.;
                for i in 0..4 {
                    let d = distance(i as f32 + 0.5, r + 1., r);
                    weight += coverage(d) - coverage(d - s);
                }
                assert!((weight - s).abs() < 0.001);
                assert!((0..32).any(|i| {
                    let a = pixel(distance(i as f32 + 0.5, 0.5, r), s, t) >> 24;
                    a > 0 && a < 255
                }));
            }
        }
    }
}

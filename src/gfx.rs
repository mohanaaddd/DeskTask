//! Drawing with Direct2D and DirectWrite into a bitmap that a layered window can show.
//! All coordinates are logical pixels; the screen scale is applied here.

use crate::theme::Color;
use std::cell::RefCell;
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows_numerics::{Matrix3x2, Vector2};

struct Factories {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    round: ID2D1StrokeStyle,
    family: PCWSTR,
}

thread_local! {
    static FACTORIES: RefCell<Option<std::rc::Rc<Factories>>> = const { RefCell::new(None) };
}

fn factories() -> std::rc::Rc<Factories> {
    FACTORIES.with(|f| {
        f.borrow_mut()
            .get_or_insert_with(|| std::rc::Rc::new(create().expect("Direct2D is unavailable")))
            .clone()
    })
}

fn create() -> windows::core::Result<Factories> {
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        // Drawing on the processor avoids reading every frame back from the graphics card.
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let target = d2d.CreateDCRenderTarget(&props)?;
        let round = d2d.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            },
            None,
        )?;
        // Windows 11 has the nicer variable Segoe; Windows 10 has the classic one.
        let mut fonts = None;
        dwrite.GetSystemFontCollection(&mut fonts, false)?;
        let mut family = w!("Segoe UI");
        if let Some(fonts) = fonts {
            let (mut index, mut exists) = (0, Default::default());
            let better = w!("Segoe UI Variable Display");
            if fonts.FindFamilyName(better, &mut index, &mut exists).is_ok() && exists.as_bool() {
                family = better;
            }
        }
        Ok(Factories { d2d, dwrite, target, round, family })
    }
}

/// A premultiplied 32-bit bitmap selected into its own device context.
pub struct Bitmap {
    pub dc: HDC,
    handle: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Bitmap {
    pub fn new(w: i32, h: i32) -> Option<Bitmap> {
        let (w, h) = (w.max(1), h.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            match CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(handle) if !bits.is_null() => {
                    let old = SelectObject(dc, handle.into());
                    Some(Bitmap { dc, handle, old, bits: bits.cast(), w, h })
                }
                _ => {
                    let _ = DeleteDC(dc);
                    None
                }
            }
        }
    }

    pub fn handle(&self) -> HBITMAP {
        self.handle
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the DIB section holds exactly w * h 32-bit pixels and lives as long as self.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    /// A resized copy (bilinear; the pixels are premultiplied, so edges stay clean).
    pub fn scaled(&mut self, s: f32) -> Option<Bitmap> {
        let mut out = Bitmap::new((self.w as f32 * s).round() as i32, (self.h as f32 * s).round() as i32)?;
        let (sw, sh, dw, dh) = (self.w as usize, self.h as usize, out.w as usize, out.h as usize);
        // Source position of each destination pixel, in 1/256 pixels.
        let map = |i: usize, from: usize, to: usize| {
            let p = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, (from - 1) as f32);
            (p as usize, (p as usize + 1).min(from - 1), (p.fract() * 256.0) as u32)
        };
        let columns: Vec<_> = (0..dw).map(|x| map(x, sw, dw)).collect();
        let src = self.pixels();
        let dst = out.pixels();
        // Mixes two pixels, two channels at a time.
        let mix = |a: u32, b: u32, t: u32| {
            let rb = (((a & 0x00FF_00FF) * (256 - t) + (b & 0x00FF_00FF) * t) >> 8) & 0x00FF_00FF;
            let ag = (((a >> 8) & 0x00FF_00FF) * (256 - t) + ((b >> 8) & 0x00FF_00FF) * t) & 0xFF00_FF00;
            rb | ag
        };
        for y in 0..dh {
            let (y0, y1, ty) = map(y, sh, dh);
            let (top, bottom) = (&src[y0 * sw..][..sw], &src[y1 * sw..][..sw]);
            for (x, &(x0, x1, tx)) in columns.iter().enumerate() {
                dst[y * dw + x] = mix(mix(top[x0], top[x1], tx), mix(bottom[x0], bottom[x1], tx), ty);
            }
        }
        Some(out)
    }

    /// Puts a soft black shadow of a rounded rectangle (in pixels) behind what is drawn.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, alpha: f32) {
        let (bw, bh) = (self.w, self.h);
        let sigma = blur.max(0.5) * std::f32::consts::SQRT_2;
        let reach = blur * 3.0;
        let x0 = (x - reach).floor().max(0.0) as i32;
        let x1 = ((x + w + reach).ceil() as i32).min(bw);
        let y0 = (y - reach).floor().max(0.0) as i32;
        let y1 = ((y + h + reach).ceil() as i32).min(bh);
        let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        // Every pixel's shade depends only on its distance from the shape, so work each
        // distance out once, in quarter pixels.
        let first = -(r + reach) * 4.0;
        let shades: Vec<f32> = (0..((r + 2.0 * reach) * 4.0) as usize + 8)
            .map(|i| {
                // A logistic curve is a close, cheap stand-in for a blurred edge.
                let dist = (first + i as f32) / 4.0;
                alpha / (1.0 + (dist / sigma * 2.4).exp())
            })
            .collect();
        let last = shades.len() - 1;
        let px = self.pixels();
        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - hh;
            let row = &mut px[(py * bw + x0) as usize..(py * bw + x1.max(x0)) as usize];
            for (ix, p) in (x0..).zip(row) {
                let a = *p >> 24;
                if a == 255 {
                    continue;
                }
                let dx = (ix as f32 + 0.5 - cx).abs() - hw;
                // Only the corners need a square root.
                let dist = if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) } - r;
                let shade = shades[((dist * 4.0 - first) as usize).min(last)];
                let under = shade as u32 * (255 - a) / 255;
                *p = (*p & 0x00FF_FFFF) | ((a + under).min(255) << 24);
            }
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.handle.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A laid-out piece of text, ready to measure and draw.
pub struct Text {
    layout: IDWriteTextLayout,
    pub w: f32,
    pub h: f32,
    pub lines: u32,
    len: u32,
}

impl Text {
    pub fn strike(&self) {
        unsafe {
            let _ = self
                .layout
                .SetStrikethrough(true, DWRITE_TEXT_RANGE { startPosition: 0, length: self.len });
        }
    }
}

pub fn weight_number(name: &str) -> i32 {
    match name {
        "regular" => 400,
        "bold" => 700,
        "extra" => 900,
        _ => 600,
    }
}

/// Lays out `text` in a box. With `wrap` it breaks into lines, otherwise it ends in an ellipsis.
pub fn layout(text: &str, size: f32, weight: i32, width: f32, max_height: f32, wrap: bool, align: Align) -> Text {
    let f = factories();
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let format = f
            .dwrite
            .CreateTextFormat(
                f.family,
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
            .expect("text format");
        let _ = format.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        });
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        if let Ok(sign) = f.dwrite.CreateEllipsisTrimmingSign(&format) {
            let _ = format.SetTrimming(&trimming, &sign);
        }
        let layout = f
            .dwrite
            .CreateTextLayout(&wide, &format, width.max(1.0), max_height.max(size * 1.4))
            .expect("text layout");
        let _ = layout.SetTextAlignment(match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        });
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = layout.GetMetrics(&mut m);
        Text { layout, w: m.width, h: m.height, lines: m.lineCount, len: wide.len() as u32 }
    }
}

pub fn text_width(text: &str, size: f32, weight: i32) -> f32 {
    layout(text, size, weight, 10_000.0, 100.0, false, Align::Left).w
}

fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Draws onto a fresh transparent bitmap.
pub struct Canvas {
    f: std::rc::Rc<Factories>,
    bmp: Bitmap,
    scale: f32,
}

impl Canvas {
    /// `w` and `h` are logical; the origin is moved by (`ox`, `oy`) to leave room for shadows.
    pub fn new(w: f32, h: f32, scale: f32, ox: f32, oy: f32) -> Option<Canvas> {
        let bmp = Bitmap::new((w * scale) as i32, (h * scale) as i32)?;
        let f = factories();
        unsafe {
            let rect = RECT { left: 0, top: 0, right: bmp.w, bottom: bmp.h };
            f.target.BindDC(bmp.dc, &rect).ok()?;
            f.target.BeginDraw();
            f.target.SetTransform(&Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: ox * scale,
                M32: oy * scale,
            });
            f.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            f.target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        Some(Canvas { f, bmp, scale })
    }

    /// Moves everything drawn from now on.
    pub fn shift(&self, dx: f32, dy: f32) {
        unsafe {
            let mut m = Matrix3x2::default();
            self.f.target.GetTransform(&mut m);
            m.M31 += dx * self.scale;
            m.M32 += dy * self.scale;
            self.f.target.SetTransform(&m);
        }
    }

    /// Limits drawing to a rectangle until `unclip`.
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe { self.f.target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn unclip(&self) {
        unsafe { self.f.target.PopAxisAlignedClip() }
    }

    fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.f.target.CreateSolidColorBrush(&color(c), None).ok() }
    }

    fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
            radiusX: r,
            radiusY: r,
        }
    }

    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        if let Some(b) = self.brush(c) {
            unsafe { self.f.target.FillRoundedRectangle(&Self::rounded(x, y, w, h, r), &b) }
        }
    }

    /// An outline drawn just inside the rectangle.
    pub fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color, width: f32) {
        if let Some(b) = self.brush(c) {
            let half = width / 2.0;
            let rr = Self::rounded(x + half, y + half, w - width, h - width, (r - half).max(0.0));
            unsafe { self.f.target.DrawRoundedRectangle(&rr, &b, width, None) }
        }
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, c: Color) {
        if let Some(b) = self.brush(c) {
            let e = D2D1_ELLIPSE { point: v(cx, cy), radiusX: r, radiusY: r };
            unsafe { self.f.target.FillEllipse(&e, &b) }
        }
    }

    pub fn ring(&self, cx: f32, cy: f32, r: f32, c: Color, width: f32) {
        if let Some(b) = self.brush(c) {
            let r = r - width / 2.0;
            let e = D2D1_ELLIPSE { point: v(cx, cy), radiusX: r, radiusY: r };
            unsafe { self.f.target.DrawEllipse(&e, &b, width, None) }
        }
    }

    pub fn line(&self, points: &[(f32, f32)], width: f32, c: Color) {
        if points.len() < 2 {
            return;
        }
        // One path, so see-through joints are not painted twice.
        self.path(points, false, |g, b| unsafe {
            self.f.target.DrawGeometry(g, b, width, &self.f.round)
        }, c);
    }

    pub fn polygon(&self, points: &[(f32, f32)], c: Color) {
        self.path(points, true, |g, b| unsafe { self.f.target.FillGeometry(g, b, None) }, c);
    }

    fn path(
        &self,
        points: &[(f32, f32)],
        closed: bool,
        draw: impl FnOnce(&ID2D1PathGeometry, &ID2D1SolidColorBrush),
        c: Color,
    ) {
        let Some(brush) = self.brush(c) else { return };
        unsafe {
            let Ok(geometry) = self.f.d2d.CreatePathGeometry() else { return };
            let Ok(sink) = geometry.Open() else { return };
            sink.BeginFigure(v(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for p in &points[1..] {
                sink.AddLine(v(p.0, p.1));
            }
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            if sink.Close().is_ok() {
                draw(&geometry, &brush);
            }
        }
    }

    /// Draws laid-out text with its box's top-left corner at (x, y).
    pub fn draw(&self, t: &Text, x: f32, y: f32, c: Color) {
        if let Some(b) = self.brush(c) {
            unsafe {
                self.f.target.DrawTextLayout(v(x, y), &t.layout, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT)
            }
        }
    }

    /// One line of text, vertically centred on `cy`. `x` is the left edge, centre or right edge.
    pub fn label(&self, x: f32, cy: f32, text: &str, size: f32, weight: i32, c: Color, align: Align) {
        self.label_in(x, cy, text, size, weight, c, align, 2000.0);
    }

    /// Like `label`, but ends in an ellipsis when wider than `max`.
    #[allow(clippy::too_many_arguments)]
    pub fn label_in(&self, x: f32, cy: f32, text: &str, size: f32, weight: i32, c: Color, align: Align, max: f32) {
        let t = layout(text, size, weight, max, size * 1.6, false, align);
        let left = match align {
            Align::Left => x,
            Align::Center => x - max / 2.0,
            Align::Right => x - max,
        };
        self.draw(&t, left, cy - t.h / 2.0, c);
    }

    pub fn finish(self) -> (Bitmap, f32) {
        unsafe {
            let _ = self.f.target.EndDraw(None, None);
        }
        (self.bmp, self.scale)
    }
}

//! A thin, safe wrapper over GDI+ for smooth shapes, text and icons.

use crate::geom::Rect;
use std::{cell::{Cell, RefCell}, collections::HashMap, marker::PhantomData, ptr::{null, null_mut}};
use windows_sys::Win32::Graphics::GdiPlus::*;

const RGB32: i32 = 0x0002_2009;
const PARGB32: i32 = 0x000E_200B;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A font and its text format, with the size and weight they were made for.
type Face = (u32, bool, *mut GpFont, *mut GpStringFormat);

thread_local! {
    static TOKEN: Cell<usize> = const { Cell::new(0) };
    static FACES: RefCell<Vec<Face>> = const { RefCell::new(vec![]) };
    static SIZES: RefCell<HashMap<(String, u32, bool), (f32, f32)>> = RefCell::default();
}

/// Loads GDI+ if it is not loaded yet. Cheap to call again.
pub fn start() {
    if TOKEN.get() == 0 {
        let mut token = 0;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
        TOKEN.set(token);
    }
}

/// Unloads GDI+. Only when nothing is drawing or saving.
pub fn stop() {
    SIZES.with(|s| *s.borrow_mut() = HashMap::new());
    for (_, _, font, fmt) in FACES.take() {
        unsafe {
            GdipDeleteStringFormat(fmt);
            GdipDeleteFont(font);
        }
    }
    let t = TOKEN.replace(0);
    if t != 0 {
        unsafe { GdiplusShutdown(t) };
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Arrow, Box, Pen, Text, Highlight, Blur, Undo, Redo, Copy, Save, Pin, Close, Minimize,
    Area, Monitor, Again, Folder, Sliders, Power, Heart,
}

type Stroke = &'static [(f32, f32)];

impl Icon {
    /// Strokes on a 24 by 24 grid.
    fn strokes(self) -> &'static [Stroke] {
        match self {
            Icon::Arrow => &[&[(5., 19.), (19., 5.)], &[(9.5, 5.), (19., 5.), (19., 14.5)]],
            Icon::Box => &[&[(4., 6.), (20., 6.), (20., 18.), (4., 18.), (4., 6.)]],
            Icon::Pen => &[
                &[(4., 20.), (5.2, 15.2), (16.2, 4.2), (19.8, 7.8), (8.8, 18.8), (4., 20.)],
                &[(13.6, 6.8), (17.2, 10.4)],
            ],
            Icon::Text => &[&[(5., 7.5), (5., 5.), (19., 5.), (19., 7.5)], &[(12., 5.), (12., 19.)], &[(9.5, 19.), (14.5, 19.)]],
            Icon::Highlight => &[
                &[(8.5, 11.5), (15.5, 4.), (20., 8.5), (12.5, 15.5), (8.5, 11.5)],
                &[(8.5, 11.5), (6.5, 14.5), (9.5, 17.5), (12.5, 15.5)],
                &[(4., 20.5), (15., 20.5)],
            ],
            Icon::Blur => &[],
            Icon::Heart => &[&[(12.0, 9.0), (12.1, 8.4), (13.0, 6.9), (14.9, 5.7), (17.3, 5.7), (19.4, 7.2), (20.2, 9.5), (19.4, 12.1), (17.3, 14.4), (14.9, 16.5), (13.0, 18.4), (12.1, 19.8), (12.0, 20.3), (11.9, 19.8), (11.0, 18.4), (9.1, 16.5), (6.7, 14.4), (4.6, 12.1), (3.8, 9.6), (4.6, 7.2), (6.7, 5.7), (9.1, 5.7), (11.0, 6.9), (11.9, 8.4), (12.0, 9.0)]],
            Icon::Undo => &[&[(8., 4.5), (4., 8.5), (8., 12.5)], &[(4., 8.5), (14., 8.5), (17.6, 10.), (19.2, 13.6), (17.6, 17.3), (14., 18.8), (8.5, 18.8)]],
            Icon::Redo => &[&[(16., 4.5), (20., 8.5), (16., 12.5)], &[(20., 8.5), (10., 8.5), (6.4, 10.), (4.8, 13.6), (6.4, 17.3), (10., 18.8), (15.5, 18.8)]],
            Icon::Copy => &[&[(9., 9.), (20., 9.), (20., 20.), (9., 20.), (9., 9.)], &[(5.5, 15.), (4., 15.), (4., 4.), (15., 4.), (15., 5.5)]],
            Icon::Save => &[&[(12., 4.), (12., 15.)], &[(7., 10.5), (12., 15.5), (17., 10.5)], &[(4., 16.), (4., 20.), (20., 20.), (20., 16.)]],
            Icon::Pin => &[
                &[(8., 4.), (16., 4.)],
                &[(9.5, 4.), (9.5, 10.), (6., 14.), (6., 15.5), (18., 15.5), (18., 14.), (14.5, 10.), (14.5, 4.)],
                &[(12., 15.5), (12., 21.)],
            ],
            Icon::Minimize => &[&[(5., 12.), (19., 12.)]],
            Icon::Area => &[
                &[(4., 8.5), (4., 4.), (8.5, 4.)], &[(15.5, 4.), (20., 4.), (20., 8.5)],
                &[(20., 15.5), (20., 20.), (15.5, 20.)], &[(8.5, 20.), (4., 20.), (4., 15.5)],
            ],
            Icon::Monitor => &[&[(3.5, 4.5), (20.5, 4.5), (20.5, 16.), (3.5, 16.), (3.5, 4.5)], &[(12., 16.), (12., 20.)], &[(8.5, 20.), (15.5, 20.)]],
            Icon::Again => &[
                &[(4.5, 12.), (5.5, 15.8), (8.2, 18.5), (12., 19.5), (15.8, 18.5), (18.5, 15.8), (19.5, 12.), (18.5, 8.2), (15.8, 5.5), (12., 4.5), (8.2, 5.5), (5., 8.6)],
                &[(5., 4.), (5., 8.6), (9.6, 8.6)],
            ],
            Icon::Folder => &[&[(3.5, 18.5), (3.5, 5.5), (9.5, 5.5), (11.5, 8.), (20.5, 8.), (20.5, 18.5), (3.5, 18.5)]],
            Icon::Sliders => &[
                &[(4., 7.5), (12., 7.5)], &[(17.5, 7.5), (20., 7.5)], &[(14.8, 4.8), (14.8, 10.2)],
                &[(4., 16.5), (6.5, 16.5)], &[(12., 16.5), (20., 16.5)], &[(9.2, 13.8), (9.2, 19.2)],
            ],
            Icon::Power => &[
                &[(12., 3.5), (12., 11.)],
                &[(16.6, 6.6), (18.9, 9.4), (19.5, 13.), (18.5, 16.7), (15.8, 19.5), (12., 20.5), (8.2, 19.5), (5.5, 16.7), (4.5, 13.), (5.1, 9.4), (7.4, 6.6)],
            ],
            Icon::Close => &[&[(6., 6.), (18., 18.)], &[(18., 6.), (6., 18.)]],
        }
    }
}

/// Draws onto a block of pixels it borrows for its lifetime.
pub struct Canvas<'a> {
    g: *mut GpGraphics,
    bmp: *mut GpBitmap,
    life: PhantomData<&'a mut [u32]>,
}

impl<'a> Canvas<'a> {
    /// `alpha` keeps per-pixel transparency; otherwise the target is opaque.
    pub fn new(px: &'a mut [u32], w: i32, h: i32, alpha: bool) -> Self {
        assert!(px.len() >= w as usize * h as usize);
        start();
        let (mut bmp, mut g) = (null_mut(), null_mut());
        unsafe {
            GdipCreateBitmapFromScan0(w, h, w * 4, if alpha { PARGB32 } else { RGB32 }, px.as_mut_ptr().cast(), &mut bmp);
            GdipGetImageGraphicsContext(bmp.cast(), &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            // Unhinted text keeps the letters' true shapes.
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias);
        }
        Self { g, bmp, life: PhantomData }
    }

    pub fn clip(&self, r: Rect) {
        unsafe { GdipSetClipRectI(self.g, r.l, r.t, r.w().max(0), r.h().max(0), 0) };
    }
    pub fn offset(&self, x: f32, y: f32) {
        unsafe { GdipTranslateWorldTransform(self.g, x, y, 0) };
    }

    fn brush(&self, color: u32, f: impl FnOnce(*mut GpBrush)) {
        let mut b = null_mut();
        unsafe {
            GdipCreateSolidFill(color, &mut b);
            f(b.cast());
            GdipDeleteBrush(b.cast());
        }
    }
    fn pen(&self, color: u32, width: f32, f: impl FnOnce(*mut GpPen)) {
        let mut p = null_mut();
        unsafe {
            GdipCreatePen1(color, width, UnitPixel, &mut p);
            GdipSetPenStartCap(p, LineCapRound);
            GdipSetPenEndCap(p, LineCapRound);
            GdipSetPenLineJoin(p, LineJoinRound);
            f(p);
            GdipDeletePen(p);
        }
    }

    pub fn fill(&self, r: Rect, color: u32) {
        self.brush(color, |b| unsafe {
            GdipFillRectangle(self.g, b, r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
        });
    }

    /// A rounded panel, with an optional hairline just inside its edge.
    pub fn round(&self, r: Rect, radius: f32, fill: u32, line: u32) {
        if fill >> 24 != 0 {
            rounded(r, radius, 0., |p| self.brush(fill, |b| unsafe { GdipFillPath(self.g, b, p); }));
        }
        if line >> 24 != 0 {
            rounded(r, radius, 0.5, |p| self.pen(line, 1., |n| unsafe { GdipDrawPath(self.g, n, p); }));
        }
    }

    /// A rounded area that may sit between whole pixels, so it can move smoothly.
    pub fn round_at(&self, area: (f32, f32, f32, f32), radius: f32, fill: u32) {
        rounded_at(area, radius, |p| self.brush(fill, |b| unsafe { GdipFillPath(self.g, b, p); }));
    }

    /// Runs `draw` with everything outside the rounded area left untouched.
    pub fn within(&self, area: (f32, f32, f32, f32), radius: f32, draw: impl FnOnce()) {
        let mut before = 0;
        unsafe { GdipSaveGraphics(self.g, &mut before) };
        // 1 keeps within any clip already set.
        rounded_at(area, radius, |p| unsafe {
            GdipSetClipPath(self.g, p, 1);
        });
        draw();
        unsafe { GdipRestoreGraphics(self.g, before) };
    }

    /// A rounded area filled with a picture of the same size.
    pub fn round_image(&self, r: Rect, radius: f32, img: &crate::pixels::Image) {
        if img.w <= 0 || img.h <= 0 {
            return;
        }
        let (mut b, mut t) = (null_mut(), null_mut());
        unsafe {
            GdipCreateBitmapFromScan0(img.w, img.h, img.w * 4, RGB32, img.px.as_ptr().cast(), &mut b);
            GdipCreateTexture(b.cast(), WrapModeTileFlipXY, &mut t);
            GdipTranslateTextureTransform(t, r.l as f32, r.t as f32, 0);
            rounded(r, radius, 0., |p| {
                GdipFillPath(self.g, t.cast(), p);
            });
            GdipDeleteBrush(t.cast());
            GdipDisposeImage(b.cast());
        }
    }

    /// A hairline inside a rounded edge, lit from above.
    pub fn round_edge(&self, r: Rect, radius: f32, top: u32, bottom: u32) {
        let (a, z) = (PointF { X: 0., Y: r.t as f32 - 1. }, PointF { X: 0., Y: r.b as f32 + 1. });
        let (mut b, mut p) = (null_mut(), null_mut());
        unsafe {
            GdipCreateLineBrush(&a, &z, top, bottom, WrapModeTileFlipXY, &mut b);
            GdipCreatePen2(b.cast(), 1., UnitPixel, &mut p);
            rounded(r, radius, 0.5, |path| {
                GdipDrawPath(self.g, p, path);
            });
            GdipDeletePen(p);
            GdipDeleteBrush(b.cast());
        }
    }

    /// A line of any width along a rounded edge, `inset` pixels inside it.
    pub fn outline(&self, r: Rect, radius: f32, inset: f32, color: u32, width: f32) {
        rounded(r, radius, inset, |p| self.pen(color, width, |n| unsafe { GdipDrawPath(self.g, n, p); }));
    }

    pub fn rect(&self, l: f32, t: f32, r: f32, b: f32, color: u32, width: f32) {
        self.pen(color, width, |p| unsafe {
            GdipDrawRectangle(self.g, p, l, t, r - l, b - t);
        });
    }
    pub fn dot(&self, x: f32, y: f32, radius: f32, color: u32) {
        self.brush(color, |b| unsafe {
            GdipFillEllipse(self.g, b, x - radius, y - radius, radius * 2., radius * 2.);
        });
    }
    pub fn ring(&self, x: f32, y: f32, radius: f32, color: u32, width: f32) {
        self.pen(color, width, |p| unsafe {
            GdipDrawEllipse(self.g, p, x - radius, y - radius, radius * 2., radius * 2.);
        });
    }

    pub fn line(&self, pts: &[(f32, f32)], color: u32, width: f32, smooth: bool) {
        let p: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
        match p.len() {
            0 => {}
            1 => self.dot(pts[0].0, pts[0].1, width / 2., color),
            n => self.pen(color, width, |pen| unsafe {
                if smooth && n > 2 {
                    GdipDrawCurve(self.g, pen, p.as_ptr(), n as i32);
                } else {
                    GdipDrawLines(self.g, pen, p.as_ptr(), n as i32);
                }
            }),
        }
    }
    pub fn polygon(&self, pts: &[(f32, f32)], color: u32) {
        let p: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
        self.brush(color, |b| unsafe {
            GdipFillPolygon(self.g, b, p.as_ptr(), p.len() as i32, FillModeAlternate);
        });
    }

    /// Draws `img` with its top-left corner at (x, y).
    pub fn image(&self, img: &crate::pixels::Image, x: i32, y: i32) {
        if img.w <= 0 || img.h <= 0 {
            return;
        }
        let (w, h) = (img.w as f32, img.h as f32);
        let mut b: *mut GpBitmap = null_mut();
        unsafe {
            GdipCreateBitmapFromScan0(img.w, img.h, img.w * 4, RGB32, img.px.as_ptr().cast(), &mut b);
            GdipSetInterpolationMode(self.g, InterpolationModeNearestNeighbor);
            GdipDrawImageRectRect(self.g, b.cast(), x as f32, y as f32, w, h, 0., 0., w, h, UnitPixel, null(), 0, null_mut());
            GdipDisposeImage(b.cast());
        }
    }

    pub fn icon(&self, icon: Icon, x: f32, y: f32, size: f32, color: u32) {
        let k = size / 24.;
        for s in icon.strokes() {
            let p: Vec<_> = s.iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect();
            self.line(&p, color, 1.85 * k, false);
        }
        if icon == Icon::Blur {
            for (i, a) in [255u32, 190, 110].into_iter().enumerate() {
                for j in 0..3 {
                    let c = color & 0xFF_FFFF | a << 24;
                    self.dot(x + (6. + 6. * i as f32) * k, y + (6. + 6. * j as f32) * k, 2.1 * k, c);
                }
            }
        }
    }

    /// Text centred vertically in `r`, on one line.
    pub fn label(&self, s: &str, r: Rect, size: f32, bold: bool, color: u32, align: Align) {
        let box_ = RectF { X: r.l as f32, Y: r.t as f32, Width: r.w() as f32, Height: r.h() as f32 };
        with_font(size, bold, |font, fmt| unsafe {
            GdipSetStringFormatAlign(fmt, if align == Align::Center { StringAlignmentCenter } else { StringAlignmentNear });
            GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
            self.brush(color, |b| {
                GdipDrawString(self.g, wide(s).as_ptr(), -1, font, &box_, fmt, b);
            });
        });
    }

    /// Text starting at a point, which may hold several lines.
    pub fn text(&self, s: &str, x: f32, y: f32, size: f32, bold: bool, color: u32) {
        let at = RectF { X: x, Y: y, Width: 0., Height: 0. };
        with_font(size, bold, |font, fmt| {
            self.brush(color, |b| unsafe {
                GdipDrawString(self.g, wide(s).as_ptr(), -1, font, &at, fmt, b);
            })
        });
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.bmp.cast());
        }
    }
}

/// Calls `f` with the outline of a rounded rectangle, pulled in by `inset`.
fn rounded(r: Rect, radius: f32, inset: f32, f: impl FnOnce(*mut GpPath)) {
    let (x, y) = (r.l as f32 + inset, r.t as f32 + inset);
    let (w, h) = (r.w() as f32 - inset * 2., r.h() as f32 - inset * 2.);
    rounded_at((x, y, w, h), radius - inset, f);
}

/// The same for an area between whole pixels: left, top, width, height.
fn rounded_at((x, y, w, h): (f32, f32, f32, f32), radius: f32, f: impl FnOnce(*mut GpPath)) {
    let d = (radius * 2.).min(w).min(h).max(0.1);
    unsafe {
        let mut p = null_mut();
        GdipCreatePath(FillModeAlternate, &mut p);
        GdipAddPathArc(p, x, y, d, d, 180., 90.);
        GdipAddPathArc(p, x + w - d, y, d, d, 270., 90.);
        GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0., 90.);
        GdipAddPathArc(p, x, y + h - d, d, d, 90., 90.);
        GdipClosePathFigure(p);
        f(p);
        GdipDeletePath(p);
    }
}

fn with_font(size: f32, bold: bool, f: impl FnOnce(*mut GpFont, *mut GpStringFormat)) {
    let known = FACES.with(|v| v.borrow().iter().find(|x| x.0 == size.to_bits() && x.1 == bold).map(|x| (x.2, x.3)));
    let (font, fmt) = known.unwrap_or_else(|| {
        let (font, fmt) = make_font(size, bold);
        FACES.with(|v| v.borrow_mut().push((size.to_bits(), bold, font, fmt)));
        (font, fmt)
    });
    unsafe {
        GdipSetStringFormatAlign(fmt, StringAlignmentNear);
        GdipSetStringFormatLineAlign(fmt, StringAlignmentNear);
    }
    f(font, fmt);
}

fn make_font(size: f32, bold: bool) -> (*mut GpFont, *mut GpStringFormat) {
    start();
    unsafe {
        let (mut family, mut font, mut generic, mut fmt) = (null_mut(), null_mut(), null_mut(), null_mut());
        // The Windows 11 face first, cut for its size, then the classic one.
        let names: [&str; 2] = match (bold, size >= 20.) {
            (true, true) => ["Segoe UI Variable Display Semib", "Segoe UI Semibold"],
            (true, false) => ["Segoe UI Variable Text Semibold", "Segoe UI Semibold"],
            (false, _) => ["Segoe UI Variable Text", "Segoe UI"],
        };
        if !names.iter().any(|n| GdipCreateFontFamilyFromName(wide(n).as_ptr(), null_mut(), &mut family) == 0) {
            GdipGetGenericFontFamilySansSerif(&mut family);
        }
        GdipCreateFont(family, size, FontStyleRegular, UnitPixel, &mut font);
        // The typographic format measures text without GDI+'s extra padding.
        GdipStringFormatGetGenericTypographic(&mut generic);
        GdipCloneStringFormat(generic, &mut fmt);
        GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap | StringFormatFlagsNoClip | StringFormatFlagsMeasureTrailingSpaces);
        GdipDeleteFontFamily(family);
        (font, fmt)
    }
}

/// Snap's logo: two crop corners on a dark tile, together tracing an S.
pub fn logo(c: &Canvas, r: Rect) {
    logo_open(c, r, 0.);
}

/// The logo with its corners drifted apart by `gap`.
pub fn logo_open(c: &Canvas, r: Rect, gap: f32) {
    let (n, k) = (r.w(), r.w() as f32 / 472.);
    let mut px = Vec::with_capacity((n * n) as usize);
    for y in 0..n {
        let t = y as f32 / n as f32;
        let mix = |a: f32, b: f32, z: f32| if t < 0.5 { a + (b - a) * t * 2. } else { b + (z - b) * (t * 2. - 1.) };
        let p = 0xFF00_0000 | (mix(84., 40., 18.) as u32) << 16 | (mix(86., 41., 19.) as u32) << 8 | mix(94., 47., 22.) as u32;
        px.resize(px.len() + n as usize, p);
    }
    c.round_image(r, 124. * k, &crate::pixels::Image { w: n, h: n, px });
    c.round_edge(r, 124. * k, 0x99FF_FFFF, 0x30FF_FFFF);
    // Small tiles get a bolder mark, like the icon does.
    let (far, w) = if n < 40 { (242., 60.) } else { (220., 46.) };
    let (x, y) = ((r.l + r.r) as f32 / 2., (r.t + r.b) as f32 / 2.);
    let mark = |s: f32, dy: f32, color: u32| {
        let a = far / 2.;
        let mut p = vec![(a - 12., -a)];
        for i in 0..=8 {
            let q = i as f32 / 8. * std::f32::consts::FRAC_PI_2;
            p.push((-a + 60. - 60. * q.sin(), -a + 60. - 60. * q.cos()));
        }
        p.push((-a, -a + 94.));
        let p: Vec<_> = p.iter().map(|p| (x + (p.0 - gap) * s * k, y + (p.1 - gap) * s * k + dy)).collect();
        c.line(&p, color, w * k, false);
    };
    if n >= 40 {
        mark(1., 9. * k, 0x4000_0000);
        mark(-1., 9. * k, 0x4000_0000);
    }
    mark(1., 0., 0xFFFF_FFFF);
    mark(-1., 0., if n < 40 { 0xFFFF_FFFF } else { 0xFFDD_DFE6 });
}

/// Splits `s` into lines no wider than `room`.
pub fn wrap(s: &str, size: f32, room: f32) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    for word in s.split_whitespace() {
        let last = out.len() - 1;
        let longer = if out[last].is_empty() { word.to_string() } else { format!("{} {word}", out[last]) };
        if out[last].is_empty() || measure(&longer, size, false).0 <= room {
            out[last] = longer;
        } else {
            out.push(word.into());
        }
    }
    out
}

/// Width and height of `s`, in pixels.
pub fn measure(s: &str, size: f32, bold: bool) -> (f32, f32) {
    let id = (s.to_string(), size.to_bits(), bold);
    if let Some(v) = SIZES.with(|m| m.borrow().get(&id).copied()) {
        return v;
    }
    let mut px = [0u32; 1];
    let c = Canvas::new(&mut px, 1, 1, false);
    let mut out = RectF::default();
    with_font(size, bold, |font, fmt| unsafe {
        GdipMeasureString(c.g, wide(s).as_ptr(), -1, font, &RectF::default(), fmt, &mut out, null_mut(), null_mut());
    });
    SIZES.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 500 {
            m.clear();
        }
        m.insert(id, (out.Width, out.Height));
    });
    (out.Width, out.Height)
}

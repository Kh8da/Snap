//! Plain images: cropping, blurring and the clipboard byte layout.

use crate::geom::Rect;

/// Pixels are 0xAARRGGBB, top row first.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

#[cfg(test)]
impl Image {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, px: vec![0; w.max(0) as usize * h.max(0) as usize] }
    }
}

/// Copies `r` out of a larger picture, clamped to it, fully opaque.
pub fn crop(src: &[u32], w: i32, h: i32, r: Rect) -> Image {
    let r = r.and(&Rect::new(0, 0, w, h));
    if r.empty() {
        return Image::default();
    }
    let mut px = Vec::with_capacity(r.w() as usize * r.h() as usize);
    for y in r.t..r.b {
        let at = y as usize * w as usize;
        px.extend(src[at + r.l as usize..at + r.r as usize].iter().map(|p| p | 0xFF00_0000));
    }
    Image { w: r.w(), h: r.h(), px }
}

/// A small version that fills `w` by `h`, cutting off whatever does not fit.
pub fn thumbnail(img: &Image, w: i32, h: i32) -> Image {
    if img.w <= 0 || img.h <= 0 {
        return Image::default();
    }
    let k = (img.w as f32 / w as f32).min(img.h as f32 / h as f32);
    let (ox, oy) = ((img.w as f32 - w as f32 * k) / 2., (img.h as f32 - h as f32 * k) / 2.);
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut s = [0u32; 3];
            for i in 0..36 {
                let sx = ox + (x as f32 + (i % 6) as f32 / 6. + 0.08) * k;
                let sy = oy + (y as f32 + (i / 6) as f32 / 6. + 0.08) * k;
                let p = img.px[(sy as i32).min(img.h - 1) as usize * img.w as usize + (sx as i32).min(img.w - 1) as usize];
                s[0] += p >> 16 & 255;
                s[1] += p >> 8 & 255;
                s[2] += p & 255;
            }
            px.push(0xFF00_0000 | s[0] / 36 << 16 | s[1] / 36 << 8 | s[2] / 36);
        }
    }
    Image { w, h, px }
}

/// Replaces the picture with a smooth version built only from coarse block
/// averages, so the detail underneath is discarded rather than softened.
pub fn blur(img: &mut Image) {
    let (w, h) = (img.w, img.h);
    if w <= 0 || h <= 0 {
        return;
    }
    let cell = (w.min(h) / 4).clamp(16, 40);
    let (cw, ch) = ((w + cell - 1) / cell, (h + cell - 1) / cell);
    let mut sum = vec![[0u32; 4]; (cw * ch) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = img.px[(y * w + x) as usize];
            let s = &mut sum[(y / cell * cw + x / cell) as usize];
            s[0] += p >> 16 & 255;
            s[1] += p >> 8 & 255;
            s[2] += p & 255;
            s[3] += 1;
        }
    }
    // Rounding to steps of 8 drops the last faint trace of the original.
    let grid: Vec<[i32; 3]> =
        sum.iter().map(|s| std::array::from_fn(|c| ((s[c] / s[3] + 4) & !7).min(255) as i32)).collect();
    // Blend between block centres, in 1/256 steps.
    let axis = |v: i32, n: i32| {
        let f = ((v * 2 + 1) * 128 / cell - 128).clamp(0, (n - 1) * 256);
        (f >> 8, ((f >> 8) + 1).min(n - 1), f & 255)
    };
    let xs: Vec<_> = (0..w).map(|x| axis(x, cw)).collect();
    for y in 0..h {
        let (y0, y1, fy) = axis(y, ch);
        for x in 0..w {
            let (x0, x1, fx) = xs[x as usize];
            let g = |cx: i32, cy: i32| grid[(cy * cw + cx) as usize];
            let (a, b, c, d) = (g(x0, y0), g(x1, y0), g(x0, y1), g(x1, y1));
            let mut p = 0xFFu32;
            for i in 0..3 {
                let top = a[i] * (256 - fx) + b[i] * fx;
                let bot = c[i] * (256 - fx) + d[i] * fx;
                p = p << 8 | ((top * (256 - fy) + bot * fy) >> 16) as u32;
            }
            img.px[(y * w + x) as usize] = p;
        }
    }
}

/// A 24-bit CF_DIB block: 40-byte header, then rows bottom-up, padded to 4 bytes.
/// 24-bit has no alpha channel, so no app can mistake the shot for transparent.
pub fn dib_size(img: &Image) -> usize {
    40 + (img.w as usize * 3).next_multiple_of(4) * img.h as usize
}

pub fn write_dib(img: &Image, out: &mut [u8]) {
    let stride = (img.w as usize * 3).next_multiple_of(4);
    let mut head = [0u8; 40];
    head[0..4].copy_from_slice(&40u32.to_le_bytes());
    head[4..8].copy_from_slice(&img.w.to_le_bytes());
    head[8..12].copy_from_slice(&img.h.to_le_bytes());
    head[12..14].copy_from_slice(&1u16.to_le_bytes());
    head[14..16].copy_from_slice(&24u16.to_le_bytes());
    head[20..24].copy_from_slice(&((stride * img.h as usize) as u32).to_le_bytes());
    out[..40].copy_from_slice(&head);
    for (row, line) in img.px.chunks_exact(img.w as usize).rev().zip(out[40..].chunks_exact_mut(stride)) {
        line[img.w as usize * 3..].fill(0);
        for (p, o) in row.iter().zip(line.chunks_exact_mut(3)) {
            o.copy_from_slice(&p.to_le_bytes()[..3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: i32, h: i32) -> Image {
        let mut s = 7u32;
        let px = (0..w * h)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                0xFF00_0000 | s >> 8
            })
            .collect();
        Image { w, h, px }
    }

    #[test]
    fn crop_takes_exact_pixels_and_clamps() {
        let n = noise(20, 10);
        let c = crop(&n.px, 20, 10, Rect::new(3, 2, 7, 5));
        assert_eq!((c.w, c.h), (4, 3));
        assert_eq!(c.px[0], n.px[2 * 20 + 3]);
        assert_eq!(c.px[11], n.px[4 * 20 + 6]);
        let c = crop(&n.px, 20, 10, Rect::new(-5, -5, 100, 100));
        assert_eq!(c.px, n.px);
        assert_eq!(crop(&n.px, 20, 10, Rect::new(30, 30, 40, 40)), Image::default());
    }

    #[test]
    fn crop_is_opaque() {
        assert_eq!(crop(&[0x0012_3456], 1, 1, Rect::new(0, 0, 1, 1)).px, [0xFF12_3456]);
    }

    #[test]
    fn blur_depends_only_on_block_averages() {
        // Shuffling pixels inside a block keeps its average, so the result must match.
        let a = noise(64, 64);
        let mut b = a.clone();
        for by in 0..4 {
            for bx in 0..4 {
                let at = |x: usize, y: usize| (by * 16 + y) * 64 + bx * 16 + x;
                for y in 0..8 {
                    for x in 0..16 {
                        b.px.swap(at(x, y), at(15 - x, 15 - y));
                    }
                }
            }
        }
        assert_ne!(a.px, b.px);
        let (mut a, mut b) = (a, b);
        blur(&mut a);
        blur(&mut b);
        assert_eq!(a.px, b.px);
    }

    #[test]
    fn blur_handles_tiny_and_flat_areas() {
        for (w, h) in [(0, 0), (1, 1), (3, 50), (17, 1)] {
            blur(&mut noise(w, h));
        }
        let mut f = Image { w: 40, h: 40, px: vec![0xFF80_8080; 1600] };
        blur(&mut f);
        assert!(f.px.iter().all(|p| *p == 0xFF80_8080));
    }

    #[test]
    fn dib_layout_is_bottom_up_bgr() {
        let i = Image { w: 1, h: 2, px: vec![0xFF11_2233, 0xFF44_5566] };
        let mut d = vec![9u8; dib_size(&i)];
        write_dib(&i, &mut d);
        assert_eq!(d.len(), 48);
        assert_eq!(&d[40..], &[0x66, 0x55, 0x44, 0, 0x33, 0x22, 0x11, 0]);
    }
}

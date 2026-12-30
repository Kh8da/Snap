//! Things drawn on a shot. Coordinates are in the capture picture.

use crate::{geom::Rect, gfx::{self, Canvas, Icon}, pixels::Image};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Arrow, Box, Pen, Text, Highlight, Blur,
}

pub const TOOLS: [(Tool, Icon, &str); 6] = [
    (Tool::Arrow, Icon::Arrow, "Arrow"),
    (Tool::Box, Icon::Box, "Box"),
    (Tool::Pen, Icon::Pen, "Pen"),
    (Tool::Text, Icon::Text, "Text"),
    (Tool::Highlight, Icon::Highlight, "Highlight"),
    (Tool::Blur, Icon::Blur, "Blur"),
];
pub const COLORS: [u32; 6] = [0xFFFF_453A, 0xFFFF_9F0A, 0xFF30_D158, 0xFF0A_84FF, 0xFFFF_FFFF, 0xFF1C_1C1E];
pub const SIZES: [f32; 3] = [3., 5., 9.];

#[derive(Clone, Debug)]
pub struct Shape {
    pub tool: Tool,
    pub pts: Vec<(f32, f32)>,
    pub color: u32,
    /// Stroke width in pixels, already scaled for the monitor.
    pub width: f32,
    pub text: String,
    /// The finished picture of a blurred area.
    pub patch: Option<Image>,
}

impl Shape {
    pub fn new(tool: Tool, at: (i32, i32), color: u32, width: f32) -> Self {
        let p = (at.0 as f32 + 0.5, at.1 as f32 + 0.5);
        Self { tool, pts: vec![p], color, width, text: String::new(), patch: None }
    }

    /// Follows the mouse to `at`.
    pub fn drag(&mut self, at: (i32, i32)) {
        let p = (at.0 as f32 + 0.5, at.1 as f32 + 0.5);
        match self.tool {
            Tool::Pen | Tool::Highlight => {
                let q = self.pts[self.pts.len() - 1];
                if (p.0 - q.0).abs() + (p.1 - q.1).abs() >= 2. {
                    self.pts.push(p);
                }
            }
            _ => {
                self.pts.truncate(1);
                self.pts.push(p);
            }
        }
    }

    pub fn font(&self) -> f32 {
        self.width * 3. + 11.
    }
    fn mark(&self) -> f32 {
        self.width * 3. + 8.
    }

    /// The whole-pixel area between the first and last point.
    pub fn area(&self) -> Rect {
        let p = |i: usize| (self.pts[i].0 as i32, self.pts[i].1 as i32);
        let r = Rect::span(p(0), p(self.pts.len() - 1));
        Rect::new(r.l, r.t, r.r + 1, r.b + 1)
    }

    /// Whether it is big enough to have been meant.
    pub fn real(&self) -> bool {
        match self.tool {
            Tool::Text => !self.text.trim().is_empty(),
            Tool::Pen | Tool::Highlight => true,
            _ => self.pts.len() > 1 && (self.area().w() > 4 || self.area().h() > 4),
        }
    }

    pub fn bounds(&self) -> Rect {
        if self.tool == Tool::Text {
            let (w, h) = gfx::measure(&(self.text.clone() + "M"), self.font(), true);
            return Rect::xywh(self.pts[0].0 as i32, self.pts[0].1 as i32, w as i32 + 2, h as i32 + 2).grow(4);
        }
        let f = |p: &(f32, f32)| Rect::xywh(p.0 as i32, p.1 as i32, 1, 1);
        let r = self.pts.iter().fold(Rect::default(), |a, p| a.or(&f(p)));
        r.grow(match self.tool {
            Tool::Blur => 1,
            Tool::Highlight => self.mark() as i32 + 2,
            _ => (self.width * 5. + 12.) as i32,
        })
    }

    pub fn draw(&self, c: &Canvas) {
        let (a, b) = (self.pts[0], self.pts[self.pts.len() - 1]);
        match self.tool {
            Tool::Pen => c.line(&self.pts, self.color, self.width, true),
            Tool::Highlight => c.line(&self.pts, self.color & 0xFF_FFFF | 0x6E00_0000, self.mark(), true),
            Tool::Box => {
                if self.pts.len() > 1 {
                    c.rect(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1), self.color, self.width)
                }
            }
            Tool::Arrow => {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = (dx * dx + dy * dy).sqrt();
                if len < 1. {
                    return;
                }
                let (ux, uy) = (dx / len, dy / len);
                let head = (self.width * 3.2 + 8.).min(len);
                let half = head * 0.52;
                let base = (b.0 - ux * head, b.1 - uy * head);
                let neck = (b.0 - ux * head * 0.8, b.1 - uy * head * 0.8);
                c.line(&[a, neck], self.color, self.width, false);
                c.polygon(&[b, (base.0 - uy * half, base.1 + ux * half), neck, (base.0 + uy * half, base.1 - ux * half)], self.color);
            }
            Tool::Text => c.text(&self.text, a.0, a.1, self.font(), true, self.color),
            Tool::Blur => {
                if let Some(p) = &self.patch {
                    c.image(p, self.area().l, self.area().t)
                }
            }
        }
    }
}

/// Draws shapes onto an image cut from the capture at `at`.
pub fn flatten(img: &mut Image, at: (i32, i32), shapes: &[Shape]) {
    if shapes.is_empty() || img.px.is_empty() {
        return;
    }
    let (w, h) = (img.w, img.h);
    let c = Canvas::new(&mut img.px, w, h, false);
    c.offset(-at.0 as f32, -at.1 as f32);
    shapes.iter().for_each(|s| s.draw(&c));
    drop(c);
    img.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
}

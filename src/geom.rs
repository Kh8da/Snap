//! Rectangles and placement. Pure arithmetic, no Windows calls.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }
    pub const fn xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { l: x, t: y, r: x + w, b: y + h }
    }
    /// The rectangle spanned by two points, whichever way they were dragged.
    pub fn span(a: (i32, i32), b: (i32, i32)) -> Self {
        Self { l: a.0.min(b.0), t: a.1.min(b.1), r: a.0.max(b.0), b: a.1.max(b.1) }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
    pub fn area(&self) -> i64 {
        if self.empty() { 0 } else { self.w() as i64 * self.h() as i64 }
    }
    pub fn has(&self, p: (i32, i32)) -> bool {
        p.0 >= self.l && p.0 < self.r && p.1 >= self.t && p.1 < self.b
    }
    pub fn grow(&self, n: i32) -> Self {
        Self { l: self.l - n, t: self.t - n, r: self.r + n, b: self.b + n }
    }
    pub fn shift(&self, dx: i32, dy: i32) -> Self {
        Self { l: self.l + dx, t: self.t + dy, r: self.r + dx, b: self.b + dy }
    }
    pub fn and(&self, o: &Rect) -> Self {
        Self { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
    pub fn or(&self, o: &Rect) -> Self {
        if self.empty() {
            return *o;
        }
        if o.empty() {
            return *self;
        }
        Self { l: self.l.min(o.l), t: self.t.min(o.t), r: self.r.max(o.r), b: self.b.max(o.b) }
    }
    pub fn touches(&self, o: &Rect) -> bool {
        !self.and(o).empty()
    }
    /// Moves the rectangle, without resizing it, so it stays inside `o`.
    pub fn keep_in(&self, o: &Rect) -> Self {
        let dx = self.l.min(o.r - self.w()).max(o.l) - self.l;
        let dy = self.t.min(o.b - self.h()).max(o.t) - self.t;
        self.shift(dx, dy)
    }
}

/// The parts of `a` that `b` does not cover, as up to four rectangles.
pub fn minus(a: Rect, b: Rect) -> Vec<Rect> {
    let i = a.and(&b);
    if a.empty() {
        return vec![];
    }
    if i.empty() {
        return vec![a];
    }
    [
        Rect::new(a.l, a.t, a.r, i.t),
        Rect::new(a.l, i.b, a.r, a.b),
        Rect::new(a.l, i.t, i.l, i.b),
        Rect::new(i.r, i.t, a.r, i.b),
    ]
    .into_iter()
    .filter(|r| !r.empty())
    .collect()
}

/// What must be redrawn when the lit area changes, including a border of `pad`.
pub fn changed(old: Rect, new: Rect, pad: i32) -> Vec<Rect> {
    if old == new {
        return vec![];
    }
    let edge = |r: Rect| if r.empty() { r } else { r.grow(pad) };
    let core = |r: Rect| if r.w() <= 2 * pad || r.h() <= 2 * pad { Rect::default() } else { r.grow(-pad) };
    let mut v = minus(edge(old), core(new));
    v.extend(minus(edge(new), core(old)));
    v
}

/// Where a floating panel goes: below the selection, else above, else inside it.
pub fn place(sel: Rect, size: (i32, i32), mon: Rect, gap: i32) -> Rect {
    let x = (sel.l + sel.r - size.0) / 2;
    let y = if sel.b + gap + size.1 + gap <= mon.b {
        sel.b + gap
    } else if sel.t - gap - size.1 >= mon.t + gap {
        sel.t - gap - size.1
    } else {
        sel.b.min(mon.b) - gap * 2 - size.1
    };
    Rect::xywh(x, y, size.0, size.1).keep_in(&mon.grow(-gap))
}

/// Which edges a point grabs: bit 1 left, 2 top, 4 right, 8 bottom. 0 for none.
pub fn grip(r: Rect, p: (i32, i32), reach: i32) -> u8 {
    if !r.grow(reach).has(p) {
        return 0;
    }
    let near = |a: i32, b: i32| (a - b).abs() <= reach;
    let mut g = 0;
    if near(p.0, r.l) {
        g |= 1;
    } else if near(p.0, r.r) {
        g |= 4;
    }
    if near(p.1, r.t) {
        g |= 2;
    } else if near(p.1, r.b) {
        g |= 8;
    }
    g
}

/// Moves the grabbed edges to `p`. Crossing over flips the rectangle.
pub fn resize(r: Rect, g: u8, p: (i32, i32)) -> Rect {
    let (mut a, mut b) = ((r.l, r.t), (r.r, r.b));
    if g & 1 != 0 {
        a.0 = p.0;
    }
    if g & 4 != 0 {
        b.0 = p.0;
    }
    if g & 2 != 0 {
        a.1 = p.1;
    }
    if g & 8 != 0 {
        b.1 = p.1;
    }
    Rect::span(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MON: Rect = Rect::new(1920, 0, 4480, 1440);

    #[test]
    fn dragging_backwards_gives_the_same_area() {
        assert_eq!(Rect::span((50, 60), (10, 20)), Rect::span((10, 20), (50, 60)));
    }

    #[test]
    fn minus_covers_exactly_the_difference() {
        let (a, b) = (Rect::new(0, 0, 20, 16), Rect::new(5, 4, 30, 9));
        let parts = minus(a, b);
        for y in -2..20 {
            for x in -2..34 {
                let want = (a.has((x, y)) && !b.has((x, y))) as usize;
                assert_eq!(parts.iter().filter(|r| r.has((x, y))).count(), want, "{x},{y}");
            }
        }
    }

    #[test]
    fn changed_covers_every_pixel_that_differs() {
        let cases = [
            (Rect::new(10, 10, 60, 50), Rect::new(10, 10, 75, 62)),
            (Rect::new(10, 10, 60, 50), Rect::new(30, 5, 40, 20)),
            (Rect::default(), Rect::new(30, 5, 90, 70)),
            (Rect::new(10, 10, 14, 12), Rect::new(12, 10, 16, 12)),
        ];
        for (a, b) in cases {
            let parts = changed(a, b, 3);
            for y in 0..90 {
                for x in 0..110 {
                    if a.has((x, y)) != b.has((x, y)) {
                        assert!(parts.iter().any(|r| r.has((x, y))), "{a:?} {b:?} at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn panel_is_always_fully_on_the_monitor() {
        let size = (460, 44);
        for sel in [
            MON,
            Rect::new(1920, 0, 1930, 10),
            Rect::new(4470, 1430, 4480, 1440),
            Rect::new(2000, 100, 2600, 500),
            Rect::new(2000, 20, 2600, 1430),
            Rect::new(0, 0, 4480, 1649),
        ] {
            let p = place(sel, size, MON, 10);
            assert_eq!((p.w(), p.h()), size);
            assert_eq!(p.and(&MON), p, "{sel:?} -> {p:?}");
        }
    }

    #[test]
    fn panel_prefers_below_then_above() {
        assert_eq!(place(Rect::new(2000, 100, 2600, 500), (400, 44), MON, 10).t, 510);
        assert_eq!(place(Rect::new(2000, 900, 2600, 1430), (400, 44), MON, 10).b, 890);
    }

    #[test]
    fn grips_and_resizing() {
        let r = Rect::new(100, 100, 300, 200);
        assert_eq!(grip(r, (100, 100), 6), 3);
        assert_eq!(grip(r, (303, 150), 6), 4);
        assert_eq!(grip(r, (200, 150), 6), 0);
        assert_eq!(resize(r, 4, (350, 0)), Rect::new(100, 100, 350, 200));
        assert_eq!(resize(r, 4, (40, 0)), Rect::new(40, 100, 100, 200));
    }

    #[test]
    fn keep_in_pins_oversized_to_the_top_left() {
        let o = Rect::new(0, 0, 100, 100);
        assert_eq!(Rect::xywh(90, -5, 20, 20).keep_in(&o), Rect::xywh(80, 0, 20, 20));
        assert_eq!(Rect::xywh(50, 50, 200, 20).keep_in(&o), Rect::xywh(0, 50, 200, 20));
    }
}

//! The capture screen's behaviour and appearance, without any window. Input goes
//! in, `Out` says what to do next, and `compose` redraws only what changed.

use crate::{
    config::Config,
    geom::{changed, grip, place, resize, Rect},
    gfx::{self, Align, Canvas, Icon},
    pixels::{self, Image},
    screen::{Monitor, Shot},
    shapes::{flatten, Shape, Tool, COLORS, SIZES, TOOLS},
    ui::{self, Anim, Glow, Spring, Sprite, CHOSEN, FAINT, HAIR, INK, SOFT, WHITE},
};
use std::{cell::RefCell, hash::{DefaultHasher, Hash, Hasher}, rc::Rc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Finish {
    Copy,
    Save,
    Pin,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    None,
    Cancel,
    /// Simple mode: this area is the shot, nothing more to ask.
    Simple(Rect),
    Finish(Finish),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Idle,
    Drag((i32, i32)),
    Edit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    None,
    Edge(u8, Rect),
    Move((i32, i32), Rect),
    Draw,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Tool(usize),
    Color(usize),
    Size(usize),
    Undo,
    Redo,
    Finish(Finish),
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pointer {
    Cross,
    Arrow,
    Move,
    Text,
    Diagonal,
    AntiDiagonal,
    Horizontal,
    Vertical,
}

#[derive(Default)]
struct Bar {
    panel: Rect,
    items: Vec<(Rect, Act)>,
    gaps: Vec<i32>,
    /// Colours and sizes, shown while a tool is chosen.
    extra: Rect,
}

/// The floating pieces, back to front.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Label,
    Switch,
    Bar,
    Extra,
    Tip,
    Loupe,
}

/// One floating piece as it should appear this frame.
#[derive(Clone, Copy, PartialEq, Debug)]
struct View {
    kind: Kind,
    rect: Rect,
    /// Changes whenever the picture inside does.
    key: u64,
    alpha: f32,
    dy: i32,
}

#[derive(Default)]
struct Motion {
    now: f64,
    on: bool,
    bar: Anim,
    extra: Anim,
    tip: Anim,
    /// 0 at Simple, 100 at Full.
    thumb: Spring,
    /// The chosen tool's distance from the toolbar's left edge, and where it goes.
    pill: Spring,
    pill_to: f32,
    lens: Lens,
    /// The highlight in the toolbar.
    glow: Glow,
    /// The tooltip now showing or fading away, and its middle as it glides along.
    tip_now: Option<(Rect, &'static str, &'static str)>,
    tip_x: Spring,
}

/// The magnifier's motion. It moves exactly with the cursor, and swings to the
/// other side when it meets the edge of the screen.
#[derive(Default)]
struct Lens {
    /// From the cursor to the magnifier's centre.
    arm: [Spring; 2],
    /// Which side of the cursor it hangs on: 1 right or below, -1 left or above.
    side: [f32; 2],
    placed: bool,
    /// Its centre when it was last drawn.
    last: [f32; 2],
    /// It hangs over onto the next monitor: since when, and where the cursor was.
    /// Passing through is no reason to swing, staying there is.
    over: bool,
    wait: f32,
    from: (i32, i32),
}
/// The magnifier is this many screen pixels across.
const LENS: i32 = 17;

pub struct Scene {
    pub shot: Shot,
    motion: Motion,
    sprites: RefCell<Vec<(Kind, Rect, u64, Rc<Sprite>)>>,
    /// The magnifier's shadow, for the size and scale it was made for.
    shadow: RefCell<Option<((i32, i32), f32, Sprite)>>,
    /// Stay in the editor after a shot, instead of copying right away.
    full: bool,
    /// The mode picked on the switch, if it was used. Only this is remembered.
    pub chosen: Option<bool>,
    cfg: Config,
    phase: Phase,
    grab: Grab,
    at: (i32, i32),
    sel: Rect,
    /// The selection to return to if a new drag turns out to be a stray click.
    before: Option<Rect>,
    tool: Option<Tool>,
    color: usize,
    size: usize,
    shapes: Vec<Shape>,
    undone: Vec<Shape>,
    /// The shape being drawn or typed.
    live: Option<Shape>,
    surrogate: u16,
    dirty: Vec<Rect>,
}

fn key(v: impl std::fmt::Debug) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{v:?}").hash(&mut h);
    h.finish()
}

const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;

impl Scene {
    /// `sel` starts in the editor with that area already chosen.
    pub fn new(shot: Shot, sel: Option<Rect>, full: bool, cfg: Config) -> Self {
        let all = shot.surf.bounds();
        let motion = Motion {
            on: ui::motion(),
            bar: Anim::still(1.),
            extra: Anim::still(1.),
            tip: Anim::still(0.),
            thumb: Spring { x: full as u8 as f32 * 100., v: 0. },
            ..Default::default()
        };
        Self {
            motion,
            sprites: Default::default(),
            shadow: Default::default(),
            at: shot.cursor,
            shot,
            full,
            chosen: None,
            cfg,
            phase: if sel.is_some() { Phase::Edit } else { Phase::Idle },
            grab: Grab::None,
            sel: sel.unwrap_or_default(),
            before: None,
            tool: None,
            color: 0,
            size: 1,
            shapes: vec![],
            undone: vec![],
            live: None,
            surrogate: 0,
            dirty: vec![all],
        }
    }

    fn typing(&self) -> bool {
        self.live.as_ref().is_some_and(|s| s.tool == Tool::Text)
    }

    /// The bright area: the selection, or whatever a click would take.
    pub fn lit(&self) -> Rect {
        if self.phase == Phase::Idle { self.shot.target_at(self.at) } else { self.sel }
    }

    fn mon(&self) -> Monitor {
        match self.phase {
            Phase::Edit => self.shot.monitor_of(self.sel),
            _ => self.shot.monitor_at(self.at),
        }
    }

    // ---- layout ----

    /// The panel at the top while nothing is chosen yet: Simple, Full and the way out.
    fn switch(&self) -> Option<[Rect; 4]> {
        if self.phase != Phase::Idle {
            return None;
        }
        let m = self.mon();
        let u = |v: f32| (v * m.scale).round() as i32;
        let (w, h) = (u(272.), u(44.));
        let p = Rect::xywh((m.rect.l + m.rect.r - w) / 2, m.rect.t + u(28.), w, h);
        let half = |i: i32| Rect::xywh(p.l + u(5.) + i * u(80.), p.t + u(5.), u(80.), h - u(10.));
        let close = Rect::new(p.r - u(45.), p.t + u(5.), p.r - u(5.), p.b - u(5.));
        Some([p, half(0), half(1), close])
    }

    fn bar(&self) -> Option<Bar> {
        if self.phase != Phase::Edit || matches!(self.grab, Grab::Edge(..) | Grab::Move(..)) {
            return None;
        }
        let m = self.mon();
        let u = |v: f32| (v * m.scale).round() as i32;
        let (b, pad, gap) = (u(38.), u(6.), u(13.));
        let wide = gfx::measure("Copy", 13. * m.scale, true).0 as i32 + u(46.);
        let mut groups: Vec<Vec<Act>> = vec![];
        let tools: Vec<_> = (0..6).filter(|i| self.cfg.tools[*i]).map(Act::Tool).collect();
        if !tools.is_empty() {
            groups.push(tools);
            groups.push(vec![Act::Undo, Act::Redo]);
        }
        groups.push(vec![Act::Close, Act::Finish(Finish::Pin), Act::Finish(Finish::Save)]);
        let n: usize = groups.iter().map(Vec::len).sum();
        let w = pad * 2 + n as i32 * b + (groups.len() as i32 - 1) * gap + u(4.) + wide;
        let panel = place(self.sel, (w, b + pad * 2), m.rect, u(14.));
        let mut out = Bar { panel, ..Default::default() };
        let mut x = panel.l + pad;
        for (i, g) in groups.into_iter().enumerate() {
            if i > 0 {
                out.gaps.push(x + gap / 2);
                x += gap;
            }
            for a in g {
                out.items.push((Rect::xywh(x, panel.t + pad, b, b), a));
                x += b;
            }
        }
        out.items.push((Rect::xywh(x + u(4.), panel.t + pad, wide, b), Act::Finish(Finish::Copy)));
        if let Some(t) = self.tool {
            let c = u(30.);
            let colors = if t == Tool::Blur { 0 } else { COLORS.len() as i32 };
            let sizes = if t == Tool::Blur { 0 } else { SIZES.len() as i32 };
            if colors + sizes > 0 {
                let w = pad * 2 + (colors + sizes) * c + gap;
                let below = Rect::xywh((panel.l + panel.r - w) / 2, panel.b + u(8.), w, c + pad * 2).keep_in(&m.rect);
                let fits = below.b + u(6.) <= m.rect.b && panel.t >= self.sel.b;
                out.extra = if fits { below } else { below.shift(0, panel.t - u(8.) - below.b) };
                let mut x = out.extra.l + pad;
                for i in 0..colors as usize {
                    out.items.push((Rect::xywh(x, out.extra.t + pad, c, c), Act::Color(i)));
                    x += c;
                }
                out.gaps.push(x + gap / 2);
                x += gap;
                for i in 0..sizes as usize {
                    out.items.push((Rect::xywh(x, out.extra.t + pad, c, c), Act::Size(i)));
                    x += c;
                }
            }
        }
        Some(out)
    }

    fn hover(&self, bar: &Bar) -> Option<(Rect, Act)> {
        if self.grab != Grab::None {
            return None;
        }
        bar.items.iter().find(|i| i.0.has(self.at)).copied()
    }

    /// A tooltip: where, what it says, and its shortcut.
    fn tip(&self, bar: &Bar) -> Option<(Rect, &'static str, &'static str)> {
        let (r, a) = self.hover(bar)?;
        let (s, keys) = match a {
            Act::Tool(i) => (TOOLS[i].2, ""),
            Act::Undo => ("Undo", "Ctrl+Z"),
            Act::Redo => ("Redo", "Ctrl+Y"),
            Act::Finish(Finish::Copy) => ("Copy", "Enter"),
            Act::Finish(Finish::Save) => ("Save", "Ctrl+S"),
            Act::Finish(Finish::Pin) => ("Pin on top", ""),
            Act::Close => ("Cancel", "Esc"),
            _ => return None,
        };
        let m = self.mon();
        let u = |v: f32| (v * m.scale).round() as i32;
        let caps = if keys.is_empty() { 0 } else { ui::keycaps_width(keys, m.scale) + u(4.) };
        let w = gfx::measure(s, 12.5 * m.scale, false).0 as i32 + u(22.) + caps;
        let mut t = Rect::xywh((r.l + r.r - w) / 2, bar.panel.t - u(42.), w, u(34.));
        if t.t < m.rect.t || t.touches(&bar.extra) {
            t = t.shift(0, bar.panel.b + u(8.) - t.t);
        }
        Some((t.keep_in(&m.rect), s, keys))
    }

    fn size_label(&self) -> Option<(Rect, String)> {
        let r = self.lit();
        if r.empty() || self.phase == Phase::Idle && self.switch().is_some_and(|s| s[0].has(self.at)) {
            return None;
        }
        let m = self.mon();
        let u = |v: f32| (v * m.scale).round() as i32;
        let s = format!("{} × {}", r.w(), r.h());
        let w = gfx::measure(&s, 12. * m.scale, true).0 as i32 + u(20.);
        let mut p = Rect::xywh(r.l, r.t - u(38.), w, u(26.));
        if p.t < m.rect.t {
            p = p.shift(u(12.), r.t + u(12.) - p.t);
        }
        Some((p.keep_in(&m.rect), s))
    }

    fn lens_on(&self) -> bool {
        let over = self.switch().is_some_and(|s| s[0].has(self.at));
        self.cfg.magnifier && self.phase != Phase::Edit && !over
    }

    /// Its width at rest.
    fn lens_size(&self) -> f32 {
        LENS as f32 * (8. * self.mon().scale).round()
    }
    /// Where its centre belongs, seen from the cursor.
    fn lens_goal(&self) -> [f32; 2] {
        let arm = self.lens_size() / 2. + 24. * self.mon().scale;
        self.motion.lens.side.map(|s| s * arm)
    }
    /// The area it covers at rest with its centre `arm` away from the cursor.
    fn lens_rect(&self, arm: [f32; 2]) -> Rect {
        let (n, half) = (self.lens_size() as i32, self.lens_size() / 2.);
        Rect::xywh((self.at.0 as f32 + arm[0] - half).round() as i32, (self.at.1 as f32 + arm[1] - half).round() as i32, n, n)
    }
    /// Whether monitors show every part of `r`.
    fn on_screen(&self, r: Rect) -> bool {
        self.shot.monitors.iter().map(|m| m.rect.and(&r).area()).sum::<i64>() >= r.area()
    }
    /// It goes straight to its place instead of swinging there.
    fn lens_still(&self) -> bool {
        !self.motion.on || !self.motion.lens.placed || !self.lens_on()
    }

    /// Changes sides where it no longer fits beside the cursor, and stays there
    /// until it does not fit on that side either.
    fn lens_sides(&mut self, dt: f32) {
        let (m, still, at) = (self.mon(), self.lens_still(), self.at);
        for s in self.motion.lens.side.iter_mut().filter(|s| **s == 0.) {
            *s = 1.;
        }
        let goal = self.lens_goal();
        let fits = |arm: [f32; 2]| {
            let r = self.lens_rect(arm);
            [r.l >= m.rect.l && r.r <= m.rect.r, r.t >= m.rect.t && r.b <= m.rect.b]
        };
        let (here, there) = (fits(goal), fits(goal.map(|g| -g)));
        let flip = [!here[0] && there[0], !here[1] && there[1]];
        let over = !still && self.on_screen(self.lens_rect(goal)) && flip.contains(&true);
        let l = &mut self.motion.lens;
        let strayed = (at.0 - l.from.0).abs().max((at.1 - l.from.1).abs()) as f32 > 60. * m.scale;
        if !over || !l.over || strayed {
            (l.wait, l.from) = (0., at);
        } else {
            l.wait += dt;
        }
        l.over = over && l.wait < 0.1;
        if !l.over {
            (0..2).filter(|i| flip[*i]).for_each(|i| l.side[i] = -l.side[i]);
        }
    }

    /// Keeps it on the screen without ever making it jump: it may be pushed along
    /// by an edge, but is never put anywhere it was not already next to.
    fn lens_keep(&mut self) {
        let (goal, still, at) = (self.lens_goal(), self.lens_still(), [self.at.0 as f32, self.at.1 as f32]);
        let (m, half) = (self.mon().rect, self.lens_size() / 2.);
        let free = self.on_screen(self.lens_rect(self.motion.lens.arm.map(|a| a.x)));
        let l = &mut self.motion.lens;
        for (i, (lo, hi)) in [(m.l, m.r), (m.t, m.b)].into_iter().enumerate() {
            if still {
                l.arm[i] = Spring { x: goal[i], v: 0. };
            } else if !free {
                let (lo, hi) = ((lo as f32 + half).min(l.last[i]), (hi as f32 - half).max(l.last[i]));
                let x = (at[i] + l.arm[i].x).clamp(lo, hi) - at[i];
                if (l.arm[i].x - x) * l.arm[i].v > 0. {
                    l.arm[i].v = 0.;
                }
                l.arm[i].x = x;
            }
            l.last[i] = at[i] + l.arm[i].x;
        }
    }

    fn lens_step(&mut self, dt: f32) {
        self.lens_sides(dt);
        let goal = self.lens_goal();
        if !self.lens_still() {
            for (a, to) in self.motion.lens.arm.iter_mut().zip(goal) {
                // Enough friction never to swing past its place and back.
                a.step(to, dt, 0.3, 1.);
                a.land(to);
            }
        }
        self.lens_keep();
        self.motion.lens.placed = true;
    }

    fn thumb_to(&self) -> f32 {
        self.full as u8 as f32 * 100.
    }

    fn tip_to(&self) -> f32 {
        self.motion.tip_now.map_or(self.motion.tip_x.x, |t| ((t.0.l + t.0.r) / 2) as f32)
    }
    fn tip_moving(&self) -> bool {
        self.motion.on && (self.motion.tip_x.x != self.tip_to() || self.motion.tip_x.v != 0.)
    }

    /// The two highlights that travel: the mode's slider and the chosen tool's.
    fn slide_step(&mut self, dt: f32) {
        let (to, tip) = (self.thumb_to(), self.tip_to());
        let m = &mut self.motion;
        m.glow.step(m.now, &[]);
        for (s, to, response) in [(&mut m.thumb, to, 0.36), (&mut m.pill, m.pill_to, 0.32), (&mut m.tip_x, tip, 0.24)] {
            s.step(to, dt, response, 1.);
            s.land(to);
        }
    }

    fn lens_moving(&self) -> bool {
        let arm = self.lens_goal();
        let l = &self.motion.lens;
        self.motion.on && self.lens_on() && (l.over || (0..2).any(|i| l.arm[i].x != arm[i] || l.arm[i].v != 0.))
    }

    /// The magnifier now. It stretches along the way it swings, like a drop.
    fn loupe(&self) -> Option<Rect> {
        if !self.lens_on() {
            return None;
        }
        let m = self.mon();
        let l = &self.motion.lens;
        let side = self.lens_size();
        let pull = |v: f32| (v.abs() * 0.022).min(side * 0.42);
        let (n, rest) = (side as i32, self.lens_rect(l.arm.map(|a| a.x)));
        // Grows by the same whole pixels on both sides, so its centre stays put.
        let shape = |sx: f32, sy: f32| {
            let half = |more: f32| (more / 2.).round() as i32;
            let (x, y) = (half(sx - sy * 0.45), half(sy - sx * 0.45));
            Rect::xywh(rest.l - x, rest.t - y, n + x * 2, n + y * 2)
        };
        let (sx, sy) = (pull(l.arm[0].v), pull(l.arm[1].v));
        let r = shape(sx, sy);
        if self.on_screen(r) {
            return Some(r);
        }
        // Beside an edge it stretches only as far as there is room.
        let room = |a: i32, b: i32| (a.min(b).max(0) * 2) as f32;
        let (x, y) = (room(rest.l - m.rect.l, m.rect.r - rest.r), room(rest.t - m.rect.t, m.rect.b - rest.b));
        Some(shape(sx.min(x), sy.min(y)))
    }

    fn views(&self) -> Vec<View> {
        let mo = &self.motion;
        let mut v = vec![];
        let still = |kind, rect, key| View { kind, rect, key, alpha: 1., dy: 0 };
        // Panels rise a few pixels into place as they fade in.
        let rise = |kind, rect, key, a: Anim| {
            let t = a.at(mo.now);
            View { kind, rect, key, alpha: t, dy: ((1. - t) * 8.).round() as i32 }
        };
        if let Some((r, s)) = self.size_label() {
            v.push(still(Kind::Label, r, key(s)));
        }
        if let Some(s) = self.switch() {
            let k = key((mo.thumb.x, mo.thumb.v, mo.glow.key()));
            v.push(still(Kind::Switch, s[0], k));
        }
        if let Some(b) = self.bar() {
            let look = (mo.glow.key(), self.tool, self.color, self.size);
            let k = key((look, self.shapes.is_empty(), self.undone.is_empty(), (mo.pill.x, mo.pill.v)));
            v.push(rise(Kind::Bar, b.panel, k, mo.bar));
            if !b.extra.empty() {
                v.push(rise(Kind::Extra, b.extra, key(look), if mo.bar.busy(mo.now) { mo.bar } else { mo.extra }));
            }
            if let Some((r, s, _)) = mo.tip_now.filter(|_| mo.tip.at(mo.now) > 0.) {
                let r = r.shift(mo.tip_x.x.round() as i32 - (r.l + r.r) / 2, 0);
                v.push(View { dy: 0, ..rise(Kind::Tip, r, key(s), mo.tip) });
            }
        }
        if let Some(r) = self.loupe() {
            v.push(still(Kind::Loupe, r, key(self.at)));
        }
        v
    }

    fn depth(kind: Kind) -> f32 {
        match kind {
            Kind::Bar | Kind::Extra | Kind::Switch => 1.,
            Kind::Loupe => 0.7,
            Kind::Tip | Kind::Label => 0.35,
        }
    }

    /// The area a piece covers on screen, shadow included.
    fn reach_of(&self, v: &View) -> Rect {
        v.rect.grow(ui::margin(Self::depth(v.kind), self.mon().scale)).shift(0, v.dy)
    }

    /// Moves the clock on. True while something is still moving.
    pub fn tick(&mut self, now: f64) -> bool {
        if self.moving() || !self.motion.lens.placed {
            self.track(|s| {
                // After a pause the first step is one short frame, not the whole pause.
                let dt = (now - s.motion.now).clamp(0., 0.05) as f32;
                s.motion.now = now;
                s.lens_step(dt);
                s.slide_step(dt);
            });
        } else {
            self.motion.now = now;
        }
        self.moving()
    }

    pub fn moving(&self) -> bool {
        let m = &self.motion;
        let sliding = m.on && (m.thumb.x != self.thumb_to() || m.thumb.v != 0. || m.pill.x != m.pill_to || m.pill.v != 0.);
        [m.bar, m.extra, m.tip].iter().any(|a| a.busy(m.now)) || sliding || m.glow.moving() || self.tip_moving() || self.lens_moving()
    }

    /// Runs an input handler and works out what it changed on screen.
    fn track<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (lit, phase, tool) = (self.lit(), self.phase, self.tool);
        let (views, bar) = (self.views(), self.bar());
        let old: Vec<Rect> = views.iter().map(|v| self.reach_of(v)).collect();
        let out = f(self);
        self.lens_sides(0.);
        self.lens_keep();
        if !self.motion.on {
            self.motion.thumb = Spring { x: self.thumb_to(), v: 0. };
        }

        let (now, on) = (self.motion.now, self.motion.on as u8 as f64);
        if let Some(b) = self.bar() {
            if bar.is_none() {
                self.motion.bar = Anim::play(0., 1., now, 0.2 * on);
            }
            if tool.is_none() && self.tool.is_some() {
                self.motion.extra = Anim::play(0., 1., now, 0.18 * on);
            }
            let tip = self.tip(&b);
            if let Some(t) = tip {
                let x = ((t.0.l + t.0.r) / 2) as f32;
                // Fades in where it is first needed, then follows along.
                if self.motion.tip.at(now) == 0. || !self.motion.on || self.motion.tip_now.is_none() {
                    self.motion.tip_x = Spring { x, v: 0. };
                }
                self.motion.tip_now = tip;
            }
            self.motion.tip.go(tip.is_some() as u8 as f32, now, 0.14 * on);
            let lit = self.hover(&b).map(|(r, a)| {
                let off = a == Act::Undo && self.shapes.is_empty() || a == Act::Redo && self.undone.is_empty();
                let own = match a {
                    Act::Tool(i) => self.tool == Some(TOOLS[i].0),
                    Act::Size(i) => self.size == i,
                    Act::Color(_) | Act::Finish(Finish::Copy) => true,
                    _ => off,
                };
                (r, !own)
            });
            self.motion.glow.aim(lit, 15. * self.mon().scale, self.motion.on);
            let chosen = b.items.iter().find(|i| matches!(i.1, Act::Tool(t) if self.tool == Some(TOOLS[t].0)));
            if let Some((r, _)) = chosen {
                let x = (r.l - b.panel.l) as f32;
                if tool.is_none() || bar.is_none() || !self.motion.on {
                    self.motion.pill = Spring { x, v: 0. };
                }
                self.motion.pill_to = x;
            }
        }

        if self.bar().is_none() {
            (self.motion.tip_now, self.motion.tip) = (None, Anim::still(0.));
            if let Some([_, a, b, close]) = self.switch() {
                let other = if self.full { a } else { b };
                let lit = [other, close].into_iter().find(|r| r.has(self.at)).map(|r| (r, true));
                self.motion.glow.aim(lit, 0., self.motion.on);
            } else {
                self.motion.glow = Glow::default();
            }
        }

        let (lit2, views2) = (self.lit(), self.views());
        self.dirty.extend(changed(lit, lit2, 8));
        if phase != self.phase {
            self.dirty.extend(changed(Rect::default(), lit2, 8));
        }
        self.dirty.extend(views.iter().zip(old).filter(|(v, _)| !views2.contains(v)).map(|(_, r)| r));
        let new: Vec<Rect> = views2.iter().filter(|v| !views.contains(v)).map(|v| self.reach_of(v)).collect();
        self.dirty.extend(new);
        out
    }

    // ---- input ----

    fn clamp(&self, p: (i32, i32)) -> (i32, i32) {
        (p.0.clamp(0, self.shot.surf.w - 1), p.1.clamp(0, self.shot.surf.h - 1))
    }

    pub fn moved(&mut self, p: (i32, i32)) {
        let p = self.clamp(p);
        if p != self.at {
            self.track(|s| s.do_move(p));
        }
    }

    fn do_move(&mut self, p: (i32, i32)) {
        self.at = p;
        let all = self.shot.surf.bounds();
        if let Phase::Drag(from) = self.phase {
            let r = Rect::span(from, p);
            self.sel = Rect::new(r.l, r.t, r.r + 1, r.b + 1);
            return;
        }
        match self.grab {
            Grab::Edge(g, r) => {
                let q = (p.0 + (g & 4 != 0) as i32, p.1 + (g & 8 != 0) as i32);
                let mut r = resize(r, g, q);
                r.r = r.r.max(r.l + 1);
                r.b = r.b.max(r.t + 1);
                self.sel = r.and(&all);
            }
            Grab::Move(from, r) => self.sel = r.shift(p.0 - from.0, p.1 - from.1).keep_in(&all),
            Grab::Draw => {
                if let Some(mut s) = self.live.take() {
                    self.dirty.push(s.bounds());
                    s.drag(p);
                    if s.tool == Tool::Blur {
                        s.patch = Some(self.blurred(s.area()));
                    }
                    self.dirty.push(s.bounds());
                    self.live = Some(s);
                }
            }
            Grab::None => {}
        }
    }

    fn blurred(&self, r: Rect) -> Image {
        let mut i = self.cut(r, &self.shapes);
        pixels::blur(&mut i);
        i
    }

    fn cut(&self, r: Rect, shapes: &[Shape]) -> Image {
        let mut i = pixels::crop(self.shot.surf.pixels(), self.shot.surf.w, self.shot.surf.h, r);
        flatten(&mut i, (r.l, r.t), shapes);
        i
    }

    pub fn pressed(&mut self, p: (i32, i32)) -> Out {
        let p = self.clamp(p);
        self.track(|s| {
            s.do_move(p);
            s.do_press(p)
        })
    }

    fn do_press(&mut self, p: (i32, i32)) -> Out {
        match self.phase {
            Phase::Idle => {
                if let Some([all, simple, full, close]) = self.switch() {
                    if close.has(p) {
                        return Out::Cancel;
                    }
                    if all.has(p) {
                        self.choose(full.has(p) || self.full && !simple.has(p));
                        return Out::None;
                    }
                }
                self.phase = Phase::Drag(p);
                self.sel = Rect::xywh(p.0, p.1, 1, 1);
                Out::None
            }
            Phase::Drag(_) => Out::None,
            Phase::Edit => {
                if let Some(b) = self.bar() {
                    if b.panel.has(p) || b.extra.has(p) {
                        return self.hover(&b).map_or(Out::None, |(_, a)| self.act(a));
                    }
                }
                self.commit();
                match self.tool {
                    Some(t) if self.sel.has(p) => {
                        let scale = self.mon().scale;
                        let mut s = Shape::new(t, p, COLORS[self.color], SIZES[self.size] * scale);
                        if t == Tool::Text {
                            s.pts[0].1 -= s.font() * 0.65;
                        } else {
                            self.grab = Grab::Draw;
                        }
                        self.dirty.push(s.bounds());
                        self.live = Some(s);
                    }
                    Some(_) => {}
                    None => {
                        let g = grip(self.sel, p, self.reach());
                        if g != 0 {
                            self.grab = Grab::Edge(g, self.sel);
                        } else if self.sel.has(p) {
                            self.grab = Grab::Move(p, self.sel);
                        } else if self.shapes.is_empty() {
                            self.before = Some(self.sel);
                            self.phase = Phase::Drag(p);
                            self.sel = Rect::xywh(p.0, p.1, 1, 1);
                        }
                    }
                }
                Out::None
            }
        }
    }

    fn choose(&mut self, full: bool) {
        self.full = full;
        self.chosen = Some(full);
    }

    fn reach(&self) -> i32 {
        (7. * self.mon().scale) as i32
    }

    pub fn released(&mut self, p: (i32, i32)) -> Out {
        let p = self.clamp(p);
        self.track(|s| {
            s.do_move(p);
            if let Phase::Drag(from) = s.phase {
                let before = s.before.take();
                if (p.0 - from.0).abs() < 4 && (p.1 - from.1).abs() < 4 {
                    s.sel = before.unwrap_or_else(|| s.shot.target_at(p));
                }
                s.phase = Phase::Edit;
                return if s.full { Out::None } else { Out::Simple(s.sel) };
            }
            if s.grab == Grab::Draw {
                s.commit();
            }
            s.grab = Grab::None;
            Out::None
        })
    }

    /// The mouse was taken away mid-drag, for example by Alt+Tab.
    pub fn interrupted(&mut self) {
        self.track(|s| {
            if let Phase::Drag(_) = s.phase {
                s.phase = if s.before.is_some() { Phase::Edit } else { Phase::Idle };
                s.sel = s.before.take().unwrap_or_default();
                s.dirty.push(s.shot.surf.bounds());
            }
            if s.grab == Grab::Draw {
                s.commit();
            }
            s.grab = Grab::None;
        })
    }

    pub fn wheel(&mut self, up: bool) {
        if self.tool.is_some() {
            let i = if up { (self.size + 1).min(SIZES.len() - 1) } else { self.size.saturating_sub(1) };
            self.track(|s| s.act(Act::Size(i)));
        }
    }

    /// Keeps the shape being drawn or typed, if it amounts to anything.
    fn commit(&mut self) {
        if let Some(s) = self.live.take() {
            self.dirty.push(s.bounds());
            if s.real() {
                self.shapes.push(s);
                self.undone.clear();
            }
        }
    }

    fn act(&mut self, a: Act) -> Out {
        match a {
            Act::Tool(i) => {
                self.commit();
                let t = TOOLS[i].0;
                self.tool = if self.tool == Some(t) { None } else { Some(t) };
                self.dirty.extend(changed(Rect::default(), self.sel, 8));
            }
            Act::Color(_) | Act::Size(_) => {
                if let Act::Color(i) = a {
                    self.color = i;
                }
                if let Act::Size(i) = a {
                    self.size = i;
                }
                let scale = self.mon().scale;
                if let Some(s) = &mut self.live {
                    self.dirty.push(s.bounds());
                    s.color = COLORS[self.color];
                    s.width = SIZES[self.size] * scale;
                    self.dirty.push(s.bounds());
                }
            }
            Act::Undo => {
                if let Some(s) = self.live.take().filter(|s| s.tool != Tool::Text || !s.text.is_empty()) {
                    self.dirty.push(s.bounds());
                } else if let Some(s) = self.shapes.pop() {
                    self.dirty.push(s.bounds());
                    self.undone.push(s);
                }
                self.dirty.push(self.sel.grow(8));
            }
            Act::Redo => {
                if let Some(s) = self.undone.pop() {
                    self.dirty.push(s.bounds());
                    self.shapes.push(s);
                }
            }
            Act::Finish(f) => {
                self.commit();
                return Out::Finish(f);
            }
            Act::Close => return Out::Cancel,
        }
        Out::None
    }

    pub fn key(&mut self, vk: u32, ctrl: bool, shift: bool) -> Out {
        self.track(|s| s.do_key(vk, ctrl, shift))
    }

    fn do_key(&mut self, vk: u32, ctrl: bool, shift: bool) -> Out {
        let edit = self.phase == Phase::Edit && self.grab == Grab::None;
        match vk {
            VK_ESCAPE => return self.back(),
            VK_TAB if self.phase == Phase::Idle => self.choose(!self.full),
            VK_RETURN if self.typing() => {
                if shift {
                    self.edit_text(|t| t.push('\n'));
                } else {
                    self.commit();
                }
            }
            VK_BACK if self.typing() => self.edit_text(|t| {
                t.pop();
            }),
            _ if !edit => {}
            VK_RETURN => return self.act(Act::Finish(Finish::Copy)),
            0x43 if ctrl => return self.act(Act::Finish(Finish::Copy)),
            0x53 if ctrl => return self.act(Act::Finish(Finish::Save)),
            0x5A if ctrl && shift => return self.act(Act::Redo),
            0x5A if ctrl => return self.act(Act::Undo),
            0x59 if ctrl => return self.act(Act::Redo),
            _ => {}
        }
        Out::None
    }

    /// Esc and right-click undo one level: the text, then the tool, then everything.
    pub fn back(&mut self) -> Out {
        if self.typing() {
            let s = self.live.take();
            self.dirty.extend(s.map(|s| s.bounds()));
            Out::None
        } else if self.grab == Grab::None && self.phase == Phase::Edit && self.tool.is_some() {
            self.track(|s| {
                s.tool = None;
                s.dirty.extend(changed(Rect::default(), s.sel, 8));
            });
            Out::None
        } else {
            Out::Cancel
        }
    }

    fn edit_text(&mut self, f: impl FnOnce(&mut String)) {
        if let Some(s) = &mut self.live {
            self.dirty.push(s.bounds());
            f(&mut s.text);
            self.dirty.push(s.bounds());
        }
    }

    /// One UTF-16 unit of typed text.
    pub fn typed(&mut self, unit: u16) {
        if !self.typing() {
            return;
        }
        if (0xD800..0xDC00).contains(&unit) {
            self.surrogate = unit;
            return;
        }
        let pair = [std::mem::take(&mut self.surrogate), unit];
        let from = if pair[0] == 0 { &pair[1..] } else { &pair[..] };
        let s: String = char::decode_utf16(from.iter().copied()).flatten().filter(|c| !c.is_control()).collect();
        if !s.is_empty() {
            self.edit_text(|t| t.push_str(&s));
        }
    }

    pub fn pointer(&self) -> Pointer {
        let p = self.at;
        match self.phase {
            Phase::Idle if self.switch().is_some_and(|s| s[0].has(p)) => Pointer::Arrow,
            Phase::Idle | Phase::Drag(_) => Pointer::Cross,
            Phase::Edit => {
                let g = match self.grab {
                    Grab::Edge(g, _) => g,
                    Grab::Move(..) => return Pointer::Move,
                    Grab::Draw => return Pointer::Cross,
                    Grab::None => {
                        if self.bar().is_some_and(|b| b.panel.has(p) || b.extra.has(p)) {
                            return Pointer::Arrow;
                        }
                        match self.tool {
                            Some(_) if !self.sel.has(p) => return Pointer::Arrow,
                            Some(Tool::Text) => return Pointer::Text,
                            Some(_) => return Pointer::Cross,
                            None => grip(self.sel, p, self.reach()),
                        }
                    }
                };
                match g {
                    3 | 12 => Pointer::Diagonal,
                    6 | 9 => Pointer::AntiDiagonal,
                    1 | 4 => Pointer::Horizontal,
                    2 | 8 => Pointer::Vertical,
                    _ if self.sel.has(p) => Pointer::Move,
                    _ => Pointer::Cross,
                }
            }
        }
    }

    /// The finished picture, drawings included.
    pub fn result(&self) -> (Image, Rect) {
        (self.cut(self.sel, &self.shapes), self.sel)
    }

    // ---- drawing ----

    pub fn dirty(&self) -> &[Rect] {
        &self.dirty
    }

    pub fn take_dirty(&mut self) -> Vec<Rect> {
        let all = self.shot.surf.bounds();
        let mut v: Vec<Rect> = vec![];
        for r in self.dirty.drain(..).map(|r| r.and(&all)).filter(|r| !r.empty()) {
            if !v.iter().any(|o| o.and(&r) == r) {
                v.retain(|o| r.and(o) != *o);
                v.push(r);
            }
        }
        // Many small pieces cost more than one larger one.
        if v.len() > 24 {
            v = vec![v.iter().fold(Rect::default(), |a, r| a.or(r))];
        }
        v
    }

    pub fn compose(&self, back: &mut [u32], area: Rect) {
        let (w, h) = (self.shot.surf.w, self.shot.surf.h);
        let base = self.shot.surf.pixels();
        let lit = self.lit().and(&area);
        for y in area.t..area.b {
            let row = (y * w) as usize;
            let (l, r) = (row + area.l as usize, row + area.r as usize);
            let (a, b) = if y >= lit.t && y < lit.b && !lit.empty() {
                (row + lit.l as usize, row + lit.r as usize)
            } else {
                (r, r)
            };
            let dim = |to: &mut [u32], from: &[u32]| {
                to.iter_mut().zip(from).for_each(|(o, p)| *o = p >> 1 & 0x7F_7F7F);
            };
            dim(&mut back[l..a], &base[l..a]);
            back[a..b].copy_from_slice(&base[a..b]);
            dim(&mut back[b..r], &base[b..r]);
        }

        let c = Canvas::new(back, w, h, false);
        if self.phase == Phase::Edit {
            c.clip(lit);
            for s in self.shapes.iter().chain(&self.live) {
                if s.bounds().touches(&lit) {
                    s.draw(&c);
                }
            }
        }
        c.clip(area);
        self.draw_frame(&c);
        self.draw_caret(&c);
        drop(c);
        for v in self.views() {
            if self.reach_of(&v).touches(&area) {
                ui::blend(back, w, area, &self.sprite(&v), v.dy, v.alpha);
            }
        }
    }

    /// The picture for a piece, drawn again only when it has changed.
    fn sprite(&self, v: &View) -> Rc<Sprite> {
        let mut all = self.sprites.borrow_mut();
        if let Some(s) = all.iter().find(|s| s.0 == v.kind && s.1 == v.rect && s.2 == v.key) {
            return s.3.clone();
        }
        all.retain(|s| s.0 != v.kind);
        let s = Rc::new(self.build(v));
        all.push((v.kind, v.rect, v.key, s.clone()));
        s
    }

    fn build(&self, v: &View) -> Sprite {
        let (k, r) = (self.mon().scale, v.rect);
        let base = &self.shot.surf;
        let radius = k * match v.kind {
            Kind::Label => 8.,
            Kind::Switch => 14.,
            Kind::Bar | Kind::Extra => 15.,
            Kind::Tip => 10.,
            Kind::Loupe => return self.build_loupe(r),
        };
        let fill = ui::glass(base.pixels(), base.w, base.h, r);
        ui::panel(r, radius, k, Self::depth(v.kind), &fill, |c| match v.kind {
            Kind::Label => {
                if let Some((_, s)) = self.size_label() {
                    c.label(&s, r, 12. * k, true, WHITE, Align::Center);
                }
            }
            Kind::Switch => self.draw_switch(c),
            Kind::Bar | Kind::Extra => self.draw_bar(c, v.kind == Kind::Extra),
            Kind::Tip => {
                if let Some((_, s, keys)) = self.motion.tip_now {
                    let x = r.l + (11. * k) as i32;
                    c.label(s, Rect::new(x, r.t, r.r, r.b), 12.5 * k, false, WHITE, Align::Left);
                    if !keys.is_empty() {
                        let w = ui::keycaps_width(keys, k);
                        ui::keycaps(c, keys, r.r - w - (7. * k) as i32, (r.t + r.b) / 2, k, WHITE);
                    }
                }
            }
            Kind::Loupe => {}
        })
    }

    fn build_loupe(&self, r: Rect) -> Sprite {
        let s = &self.shot.surf;
        let k = self.mon().scale;
        let (base, cell) = (s.pixels(), (8. * k).round() as i32);
        // The pixel under the cursor stays in the middle, whatever the shape.
        let (ox, oy) = ((r.w() - cell) / 2, (r.h() - cell) / 2);
        let mut zoom = Vec::with_capacity((r.w() * r.h()) as usize);
        for y in 0..r.h() {
            let sy = self.at.1 + (y - oy).div_euclid(cell);
            for x in 0..r.w() {
                let sx = self.at.0 + (x - ox).div_euclid(cell);
                let inside = sx >= 0 && sy >= 0 && sx < s.w && sy < s.h;
                zoom.push(if inside { base[(sy * s.w + sx) as usize] } else { INK });
            }
        }
        let zoom = Image { w: r.w(), h: r.h(), px: zoom };
        let round = r.w().min(r.h()) as f32 / 2.;
        // The shadow is the slow part and only changes with the size.
        let mut kept = self.shadow.borrow_mut();
        if kept.as_ref().is_none_or(|(size, scale, _)| *size != (r.w(), r.h()) || *scale != k) {
            *kept = Some(((r.w(), r.h()), k, ui::shadow(r, round, k, Self::depth(Kind::Loupe))));
        }
        let mut sprite = kept.as_ref().unwrap().2.clone();
        sprite.at = r.grow(ui::margin(Self::depth(Kind::Loupe), k));
        ui::fill_in(&mut sprite, r, round, &zoom);
        ui::draw_on(&mut sprite, |c| {
            c.outline(r, round, 1.5 * k, 0xE6FF_FFFF, 3. * k);
            c.outline(r, round, 3.4 * k, 0x4000_0000, 1.);
            let m = Rect::xywh(r.l + ox, r.t + oy, cell, cell);
            let edge = |g: f32, color, w| {
                c.rect(m.l as f32 - g, m.t as f32 - g, m.r as f32 + g, m.b as f32 + g, color, w)
            };
            edge(1.5, 0x8C00_0000, 1.);
            edge(0.5, 0xFFFF_FFFF, 1.);
            let px = base[(self.at.1 * s.w + self.at.0) as usize] & 0xFF_FFFF;
            let u = |v: f32| (v * k).round() as i32;
            let tag = Rect::xywh((r.l + r.r) / 2 - u(33.), r.b - u(36.), u(66.), u(20.));
            c.round(tag, 10. * k, 0xD617_181B, 0);
            c.label(&format!("#{px:06X}"), tag, 10.5 * k, true, WHITE, Align::Center);
        });
        sprite
    }

    /// The outline sits just outside the shot, so it never hides a pixel of it.
    fn draw_frame(&self, c: &Canvas) {
        let r = self.lit();
        if r.empty() {
            return;
        }
        let all = self.shot.surf.bounds();
        let k = self.mon().scale;
        let edge = |n: i32, w: i32, color: u32| {
            let o = r.grow(n).and(&all);
            c.fill(Rect::new(o.l, o.t, o.r, o.t + w), color);
            c.fill(Rect::new(o.l, o.b - w, o.r, o.b), color);
            c.fill(Rect::new(o.l, o.t + w, o.l + w, o.b - w), color);
            c.fill(Rect::new(o.r - w, o.t + w, o.r, o.b - w), color);
        };
        let n = if self.phase == Phase::Idle { 2 } else { 1 };
        edge(n + 1, 1, 0x5900_0000);
        edge(n, n, WHITE);
        if self.phase != Phase::Edit || self.tool.is_some() {
            return;
        }
        // Thick corners and middles show where to grab.
        let t = (3. * k).round() as i32;
        let o = r.grow(t).and(&all);
        let len = (20. * k) as i32;
        let (lw, lh) = (len.min(o.w() / 3).max(t), len.min(o.h() / 3).max(t));
        let (x, y) = ((o.l + o.r) / 2, (o.t + o.b) / 2);
        let mut bars = vec![];
        for (cx, cy) in [(o.l, o.t), (o.r - t, o.t), (o.l, o.b - t), (o.r - t, o.b - t)] {
            bars.push(Rect::xywh(if cx == o.l { cx } else { cx + t - lw }, cy, lw, t));
            bars.push(Rect::xywh(cx, if cy == o.t { cy } else { cy + t - lh }, t, lh));
        }
        if o.w() > len * 5 {
            bars.push(Rect::xywh(x - len / 2, o.t, len, t));
            bars.push(Rect::xywh(x - len / 2, o.b - t, len, t));
        }
        if o.h() > len * 5 {
            bars.push(Rect::xywh(o.l, y - len / 2, t, len));
            bars.push(Rect::xywh(o.r - t, y - len / 2, t, len));
        }
        bars.iter().for_each(|b| c.fill(*b, 0xFFFF_FFFF));
    }

    fn draw_caret(&self, c: &Canvas) {
        if let Some(s) = self.live.as_ref().filter(|s| s.tool == Tool::Text) {
            let last = s.text.rsplit('\n').next().unwrap_or("");
            let line = s.font() * 1.33;
            let lines = s.text.matches('\n').count() as f32;
            let x = s.pts[0].0 + gfx::measure(last, s.font(), true).0 + 1.;
            let y = s.pts[0].1 + line * lines;
            let at = [(x, y + line * 0.12), (x, y + line * 0.92)];
            c.line(&at, 0x7300_0000, 4., false);
            c.line(&at, 0xFFFF_FFFF, 2., false);
        }
    }

    fn draw_switch(&self, c: &Canvas) {
        let Some([p, a, b, close]) = self.switch() else { return };
        let k = self.mon().scale;
        let u = |v: f32| (v * k).round() as i32;
        self.motion.glow.draw(c, p, 9. * k);
        let s = self.motion.thumb;
        ui::tabs(c, [a, b], ["Simple", "Full"], (s.x / 100., (s.v.abs() * 0.022).min(12.) * k), 9. * k, 13. * k, k);
        let w = ui::keycaps_width("Tab", k);
        let hair = close.l - u(5.);
        ui::keycaps(c, "Tab", (b.r + hair - w) / 2, (p.t + p.b) / 2, k, SOFT);
        c.fill(Rect::new(hair, p.t + u(12.), hair + 1, p.b - u(12.)), HAIR);
        let color = ui::mix(SOFT, WHITE, self.motion.glow.level(close));
        c.icon(Icon::Close, (close.l + close.r) as f32 / 2. - 8. * k, close.t as f32 + 3. * k, 16. * k, color);
        c.label("ESC", Rect::new(close.l, close.t + u(18.), close.r, close.b - u(2.)), 9.5 * k, true, color, Align::Center);
    }

    /// The toolbar, or the row of colours and sizes under it.
    fn draw_bar(&self, c: &Canvas, extra: bool) {
        let Some(bar) = self.bar() else { return };
        let k = self.mon().scale;
        let u = |v: f32| (v * k).round() as i32;
        let p = if extra { bar.extra } else { bar.panel };
        for x in bar.gaps.iter().enumerate().filter(|(i, _)| extra == (!bar.extra.empty() && *i == bar.gaps.len() - 1)).map(|g| g.1) {
            c.fill(Rect::new(*x, p.t + u(14.), x + 1, p.b - u(14.)), HAIR);
        }
        if !extra && self.tool.is_some() {
            if let Some((r, _)) = bar.items.first().filter(|i| matches!(i.1, Act::Tool(_))) {
                let s = self.motion.pill;
                let pull = (s.v.abs() * 0.016).min(14. * k);
                let x = p.l as f32 + s.x - pull / 2.;
                c.round_at((x, r.t as f32, r.w() as f32 + pull, r.h() as f32), 9. * k, CHOSEN);
            }
        }
        self.motion.glow.draw(c, p, 9. * k);
        for (r, a) in bar.items.iter().filter(|i| p.has((i.0.l, i.0.t))) {
            let (x, y) = ((r.l + r.r) as f32 / 2., (r.t + r.b) as f32 / 2.);
            let hot = self.motion.glow.level(*r);
            let off = *a == Act::Undo && self.shapes.is_empty() || *a == Act::Redo && self.undone.is_empty();
            let mut color = if off { FAINT } else { WHITE };
            let icon = match a {
                Act::Color(i) => {
                    let big = if self.color == *i { 8. } else { 8. + hot };
                    c.dot(x, y, big * k, COLORS[*i]);
                    c.ring(x, y, big * k - 0.5, 0x38FF_FFFF, 1.);
                    if self.color == *i {
                        c.ring(x, y, 11.5 * k, 0xFFFF_FFFF, 1.75 * k);
                    }
                    continue;
                }
                Act::Size(i) => {
                    let on = self.size == *i;
                    if on {
                        c.round(*r, 8. * k, CHOSEN, 0);
                    }
                    c.dot(x, y, (2. + 2.1 * *i as f32) * k, if on { 0xFFFF_FFFF } else { SOFT });
                    continue;
                }
                Act::Finish(Finish::Copy) => {
                    // The one filled button: what you want nearly every time.
                    c.round(r.shift(0, 1), 9. * k, 0x3800_0000, 0);
                    c.round(*r, 9. * k, ui::mix(0xFFE9_E9ED, 0xFFFF_FFFF, hot), 0);
                    c.icon(Icon::Copy, r.l as f32 + 12. * k, y - 8. * k, 16. * k, INK);
                    c.label("Copy", Rect::new(r.l + u(34.), r.t, r.r, r.b), 13. * k, true, INK, Align::Left);
                    continue;
                }
                Act::Tool(i) => {
                    if self.tool == Some(TOOLS[*i].0) {
                        // The chosen tool wears the colour it will draw in.
                        let plain = TOOLS[*i].0 == Tool::Blur || self.color == COLORS.len() - 1;
                        color = if plain { 0xFFFF_FFFF } else { COLORS[self.color] };
                    }
                    TOOLS[*i].1
                }
                Act::Undo => Icon::Undo,
                Act::Redo => Icon::Redo,
                Act::Finish(Finish::Save) => Icon::Save,
                Act::Finish(Finish::Pin) => Icon::Pin,
                Act::Close => Icon::Close,
            };
            c.icon(icon, x - 10. * k, y - 10. * k, 20. * k, color);
        }
    }
}

#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;

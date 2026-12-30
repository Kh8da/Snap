//! The small bar that says "Copied" and offers extras, then goes away by itself.

use crate::{
    app::{self, Action},
    config,
    float::{self, Float, Panel},
    geom::{place, Rect},
    gfx::{self, Align, Icon},
    pixels::{self, Image},
    screen::{self, Shot},
    ui::{self, Glow, Sheet, Sprite, HAIR, WHITE},
    win,
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, WindowsAndMessaging::*},
};

const WAIT: usize = 1;
const LINGER: u32 = 3000;
/// Room for the widest bar, so its glass can be cut once.
const ROOM: i32 = 480;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Save,
    Draw,
    Pin,
}

struct State {
    text: &'static str,
    items: Vec<(Rect, Item)>,
    hover: Option<Item>,
    glow: Glow,
    k: f32,
    f: Float,
    thumb: Image,
    /// The capture and the chosen area, while there is something left to do with it.
    shot: Option<(Shot, Rect)>,
    near: Rect,
    mon: Rect,
    /// The screen around the bar, for its glass, and where that is.
    under: (Image, Rect),
}

thread_local!(static OPEN: Cell<HWND> = const { Cell::new(null_mut()) });

pub fn is_open() -> bool {
    !OPEN.get().is_null()
}

pub fn close() -> bool {
    let h = OPEN.replace(null_mut());
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
        app::post(Action::Closed);
    }
    !h.is_null()
}

/// Sharp enough for the largest display scaling.
pub fn thumb(img: &Image) -> Image {
    pixels::thumbnail(img, 104, 72)
}

/// `near` is the captured area on the screen. With `area`, the same area within
/// `shot`, the bar offers more to do with it.
pub fn show(text: &'static str, near: Rect, thumb: &Image, shot: Shot, area: Option<Rect>) {
    close();
    let m = shot.monitor_of(near.shift(-shot.origin.0, -shot.origin.1));
    let mon = m.rect.shift(shot.origin.0, shot.origin.1);
    let u = |v: i32| (v as f32 * m.scale) as i32;
    let mut s = State {
        text, items: vec![], hover: None, glow: Glow::default(), k: m.scale, f: Float::new(Rect::default(), Sprite::default(), 12. * m.scale, 0.24),
        thumb: pixels::thumbnail(thumb, u(46), u(32)), shot: None, near, mon,
        under: Default::default(),
    };
    // The capture is the screen as it looks right now, so the glass comes from it.
    let around = place(near, (u(ROOM), u(50)), mon, u(14)).grow(u(60));
    let local = around.shift(-shot.origin.0, -shot.origin.1).and(&shot.surf.bounds());
    s.under = (pixels::crop(shot.surf.pixels(), shot.surf.w, shot.surf.h, local), local.shift(shot.origin.0, shot.origin.1));
    s.shot = area.map(|r| (shot, r));
    s.layout();
    let h = win::create("SnapBar", "Snap", proc_, float::STYLE | WS_EX_NOACTIVATE, WS_POPUP, Rect::xywh(near.l, near.t, 10, 10), s);
    if h.is_null() {
        return;
    }
    OPEN.set(h);
    unsafe {
        present(h);
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(h, WAIT, LINGER, None);
    }
}

/// Changes what the open bar says.
pub fn say(text: &'static str) {
    let h = OPEN.get();
    if h.is_null() {
        return;
    }
    if let Some(s) = unsafe { win::state::<State>(h) } {
        s.text = text;
        s.layout();
        s.f.stay();
    }
    present(h);
    unsafe { SetTimer(h, WAIT, LINGER, None) };
}

impl State {
    fn u(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    fn layout(&mut self) {
        let on = config::get().bar_items;
        let saved = self.text != "Copied";
        let mut x = self.u(64.) + gfx::measure(self.text, 13.5 * self.k, true).0 as i32 + self.u(16.);
        let mut items = vec![];
        if self.shot.is_some() {
            for (i, item, name) in [(0, Item::Save, "Save"), (1, Item::Draw, "Draw"), (2, Item::Pin, "Pin")] {
                if on[i] && !(item == Item::Save && saved) {
                    if items.is_empty() {
                        x += self.u(6.);
                    }
                    let w = self.u(42.) + gfx::measure(name, 13. * self.k, false).0 as i32;
                    items.push((Rect::xywh(x, self.u(7.), w, self.u(36.)), item));
                    x += w + self.u(2.);
                }
            }
        }
        let size = (x + if items.is_empty() { 0 } else { self.u(5.) }, self.u(50.));
        self.f.rect = place(self.near, size, self.mon, self.u(14.));
        self.items = items;
        self.f.stale();
        // A longer bar than expected, or one whose capture is gone: look again.
        if self.f.rect.and(&self.under.1) != self.f.rect {
            if let Some(i) = screen::peek(self.f.rect) {
                self.under = (i, self.f.rect);
            }
        }
        let ((img, at), k) = (&self.under, self.k);
        let fill = ui::glass(&img.px, img.w, img.h, self.f.rect.shift(-at.l, -at.t));
        self.f.blank = ui::blank(Rect::new(0, 0, size.0, size.1), 15. * k, k, 1., &fill);
    }

    fn image(&self) -> Option<Image> {
        let (s, r) = self.shot.as_ref()?;
        Some(pixels::crop(s.surf.pixels(), s.surf.w, s.surf.h, *r))
    }
}

impl Panel for State {
    fn float(&mut self) -> &mut Float {
        &mut self.f
    }

    fn paint(&self, s: &mut Sheet) {
        let (k, r) = (self.k, Rect::new(0, 0, self.f.rect.w(), self.f.rect.h()));
        let u = |v: f32| (v * k).round() as i32;
        s.draw(|c| {
            let mid = r.b as f32 / 2.;
            let t = Rect::xywh(u(9.), (r.b - self.thumb.h) / 2, self.thumb.w, self.thumb.h);
            c.round(t.grow(1), 8. * k, 0x4000_0000, 0);
            c.round_image(t, 7. * k, &self.thumb);
            c.round_edge(t, 7. * k, 0x4DFF_FFFF, 0x26FF_FFFF);
            c.label(self.text, Rect::new(u(66.), 0, r.r, r.b), 13.5 * k, true, WHITE, Align::Left);
            if let Some((first, _)) = self.items.first() {
                let x = first.l - u(7.);
                c.fill(Rect::new(x, u(15.), x + 1, r.b - u(15.)), HAIR);
            }
            self.glow.draw(c, r, 9. * k);
            for (r, item) in &self.items {
                let (icon, name) = match item {
                    Item::Save => (Icon::Save, "Save"),
                    Item::Draw => (Icon::Pen, "Draw"),
                    Item::Pin => (Icon::Pin, "Pin"),
                };
                c.icon(icon, r.l as f32 + 9. * k, mid - 9. * k, 18. * k, WHITE);
                c.label(name, Rect::new(r.l + u(32.), r.t, r.r, r.b), 13. * k, false, WHITE, Align::Left);
            }
        });
    }
}

fn present(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    let on = s.items.iter().find(|i| Some(i.1) == s.hover).map(|i| (i.0, true));
    s.glow.aim(on, 15. * s.k, ui::motion());
    let items: Vec<Rect> = s.items.iter().map(|i| i.0).collect();
    let parts = s.glow.step(ui::now(), &items);
    s.f.touch(parts);
    let more = s.glow.moving();
    if float::present(s, h, more) {
        close();
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = win::state::<State>(h) else {
        return DefWindowProcW(h, msg, w, l);
    };
    let at = |s: &State| s.items.iter().find(|i| i.0.has(s.f.local(l))).map(|i| i.1);
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => return s.f.hit(l),
        win::WM_FRAME => {
            s.f.frame();
            present(h);
        }
        WM_MOUSEMOVE => {
            let hover = at(s);
            KillTimer(h, WAIT);
            win::watch_leave(h);
            if s.f.leaving() || hover != s.hover {
                s.f.stay();
                s.hover = hover;
                s.f.ask(h);
            }
        }
        WM_MOUSELEAVE => {
            s.hover = None;
            present(h);
            SetTimer(h, WAIT, LINGER / 2, None);
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), if s.hover.is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_LBUTTONUP => {
            let near = s.near;
            match at(s) {
                Some(Item::Save) => {
                    if let Some(i) = s.image() {
                        app::post(Action::Save(i, Some(near)));
                    }
                }
                Some(Item::Draw) => {
                    if let Some((shot, r)) = s.shot.take() {
                        close();
                        app::post(Action::Edit(shot, r));
                    }
                }
                Some(Item::Pin) => {
                    if let Some(i) = s.image() {
                        close();
                        app::post(Action::Pin(i, (near.l, near.t)));
                    }
                }
                None => {
                    close();
                }
            }
        }
        WM_RBUTTONUP => {
            close();
        }
        WM_TIMER if w == WAIT => {
            KillTimer(h, WAIT);
            s.f.leave();
            present(h);
        }
        WM_NCDESTROY => drop(win::take::<State>(h)),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks() {
        let mut bg = Image::new(700, 200);
        for (i, p) in bg.px.iter_mut().enumerate() {
            let (x, y) = (i as u32 % 700, i as u32 / 700);
            *p = 0xFF00_0000 | (60 + x / 4) << 16 | (90 + y / 3) << 8 | (200 - x / 6);
        }
        let mut s = State {
            text: "Copied", items: vec![], hover: Some(Item::Draw), glow: Glow::default(), k: 1., f: Float::new(Rect::default(), Sprite::default(), 0., 0.),
            thumb: pixels::thumbnail(&bg, 46, 32),
            shot: Some((crate::screen::Shot {
                surf: crate::screen::Surface::new(4, 4).unwrap(), origin: (0, 0), monitors: vec![], windows: vec![], active: None, cursor: (0, 0),
            }, Rect::new(0, 0, 4, 4))),
            near: Rect::new(150, 0, 550, 70), mon: Rect::new(0, 0, 700, 200), under: (bg.clone(), Rect::new(0, 0, 700, 200)),
        };
        s.layout();
        assert_eq!(s.items.len(), 3);
        let mut d = float::picture(&mut s);
        d.at = d.at.shift(s.f.rect.l, s.f.rect.t);
        ui::blend(&mut bg.px, 700, Rect::new(0, 0, 700, 200), &d, 0, 1.);
        bg.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        crate::output::look(&bg, "bar");
    }
}

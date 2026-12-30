//! Snap's own pop-up menu.

use crate::{
    app::{self, Action},
    float::{self, Float, Panel},
    geom::Rect,
    gfx::{self, Align, Icon},
    screen,
    ui::{self, Glow, Sheet, HAIR, SOFT, WHITE},
    win,
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub struct Entry {
    pub icon: Icon,
    pub text: &'static str,
    /// A shortcut such as "Ctrl+PrtSc", or nothing.
    pub keys: String,
    /// Starts a new group.
    pub split: bool,
}

impl Entry {
    pub fn new(icon: Icon, text: &'static str) -> Self {
        Self { icon, text, keys: String::new(), split: false }
    }
    pub fn keys(mut self, k: String) -> Self {
        self.keys = k;
        self
    }
    pub fn split(mut self) -> Self {
        self.split = true;
        self
    }
}

type Pick = Box<dyn FnOnce(usize)>;

struct State {
    f: Float,
    k: f32,
    list: Vec<Entry>,
    rows: Vec<Rect>,
    on: Option<usize>,
    glow: Glow,
    pick: Option<Pick>,
    title: bool,
}

thread_local!(static OPEN: Cell<HWND> = const { Cell::new(null_mut()) });

pub fn is_open() -> bool {
    !OPEN.get().is_null()
}

fn layout(list: &[Entry], k: f32, title: bool) -> ((i32, i32), Vec<Rect>) {
    let u = |v: f32| (v * k).round() as i32;
    let wide = list.iter().map(|e| {
        let caps = if e.keys.is_empty() { 0 } else { ui::keycaps_width(&e.keys, k) + u(28.) };
        gfx::measure(e.text, 13. * k, false).0 as i32 + caps
    });
    let w = wide.max().unwrap_or(0) + u(64.);
    let mut y = if title { u(54.) } else { u(6.) };
    let rows = list.iter().enumerate().map(|(i, e)| {
        if e.split && i > 0 {
            y += u(11.);
        }
        let r = Rect::xywh(u(6.), y, w - u(12.), u(36.));
        y = r.b;
        r
    }).collect();
    ((w, y + u(6.)), rows)
}

/// Opens at the cursor. `pick` runs with the chosen row, after the menu has gone.
pub fn open(list: Vec<Entry>, title: bool, pick: impl FnOnce(usize) + 'static) {
    close();
    let p = win::cursor();
    let mons = screen::monitors();
    let Some(m) = mons.iter().find(|m| m.rect.has(p)).or(mons.first()) else { return };
    let (size, rows) = layout(&list, m.scale, title);
    // Grows away from the nearer screen edge, so it never covers the cursor.
    let up = p.1 > (m.rect.t + m.rect.b) / 2;
    let left = p.0 + size.0 > m.rect.r;
    let r = Rect::xywh(if left { p.0 - size.0 } else { p.0 }, if up { p.1 - size.1 - 6 } else { p.1 + 6 }, size.0, size.1);
    let r = r.keep_in(&win::work_area(p).grow(-(8. * m.scale) as i32));
    let f = Float::new(r, float::glass(r, 14. * m.scale, m.scale), if up { 8. } else { -8. } * m.scale, 0.16);
    let s = State { f, k: m.scale, list, rows, on: None, glow: Glow::default(), pick: Some(Box::new(pick)), title };
    let h = win::create("SnapMenu", "Snap menu", proc_, float::STYLE, WS_POPUP, r, s);
    if h.is_null() {
        return;
    }
    OPEN.set(h);
    present(h);
    unsafe {
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        SetForegroundWindow(h);
    }
}

pub fn close() {
    let h = OPEN.replace(null_mut());
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
        app::post(Action::Closed);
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
            if self.title {
                gfx::logo(c, Rect::xywh(u(14.), u(13.), u(28.), u(28.)));
                c.label("Snap", Rect::new(u(52.), 0, r.r, u(54.)), 14.5 * k, true, WHITE, Align::Left);
                c.label(concat!("v", env!("CARGO_PKG_VERSION")), Rect::new(r.r - u(60.), 0, r.r - u(4.), u(54.)), 11.5 * k, false, SOFT, Align::Center);
                c.fill(Rect::new(u(14.), u(53.), r.r - u(14.), u(53.) + 1), HAIR);
            }
            self.glow.draw(c, r, 9. * k);
            for (i, (e, row)) in self.list.iter().zip(&self.rows).enumerate() {
                if e.split && i > 0 {
                    let y = row.t - u(6.);
                    c.fill(Rect::new(u(14.), y, r.r - u(14.), y + 1), HAIR);
                }
                let mid = (row.t + row.b) / 2;
                let color = ui::mix(SOFT, 0xFFFF_FFFF, self.glow.level(*row));
                c.icon(e.icon, row.l as f32 + 9. * k, mid as f32 - 9. * k, 18. * k, color);
                c.label(e.text, Rect::new(row.l + u(38.), row.t, row.r, row.b), 13. * k, false, WHITE, Align::Left);
                if !e.keys.is_empty() {
                    let w = ui::keycaps_width(&e.keys, k);
                    ui::keycaps(c, &e.keys, row.r - w - u(8.), mid, k, WHITE);
                }
            }
        });
    }
}

fn present(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    s.glow.aim(s.on.map(|i| (s.rows[i], true)), 15. * s.k, ui::motion());
    let parts = s.glow.step(ui::now(), &s.rows);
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
    let n = s.list.len();
    let mut chosen = None;
    match msg {
        WM_NCHITTEST => return s.f.hit(l),
        win::WM_FRAME => s.f.frame(),
        WM_MOUSEMOVE => {
            let p = s.f.local(l);
            win::watch_leave(h);
            let on = s.rows.iter().position(|r| r.has(p));
            if on != s.on {
                s.on = on;
                s.f.ask(h);
            }
            return 0;
        }
        WM_MOUSELEAVE => s.on = None,
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let p = s.f.local(l);
            chosen = s.rows.iter().position(|r| r.has(p));
        }
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => {
                close();
                return 0;
            }
            VK_DOWN | VK_TAB => s.on = Some(s.on.map_or(0, |i| (i + 1) % n)),
            VK_UP => s.on = Some(s.on.map_or(n - 1, |i| (i + n - 1) % n)),
            VK_RETURN | VK_SPACE => chosen = s.on,
            _ => return 0,
        },
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), if s.on.is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        // Clicking anywhere else closes it.
        WM_ACTIVATE if w as u16 as u32 == WA_INACTIVE => {
            if !s.f.leaving() {
                s.f.leave();
            }
        }
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            return 0;
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    if let Some(i) = chosen {
        if let Some(pick) = s.pick.take() {
            close();
            pick(i);
        }
        return 0;
    }
    present(h);
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Image;

    #[test]
    fn looks() {
        let list = app::tray_entries(&crate::config::Config::default());
        let (size, rows) = layout(&list, 1., true);
        assert!(rows.windows(2).all(|w| w[1].t >= w[0].b) && rows.last().unwrap().b < size.1);
        let mut bg = Image { w: size.0 + 120, h: size.1 + 120, px: vec![] };
        bg.px = (0..bg.w * bg.h).map(|i| {
            let (x, y) = ((i % bg.w) as u32, (i / bg.w) as u32);
            0xFF00_0000 | (50 + x / 3) << 16 | (80 + y / 5) << 8 | (190 - x / 5)
        }).collect();
        let r = Rect::xywh(60, 60, size.0, size.1);
        let fill = ui::glass(&bg.px, bg.w, bg.h, r);
        let blank = ui::blank(Rect::new(0, 0, r.w(), r.h()), 14., 1., 1., &fill);
        let mut s = State { f: Float::new(r, blank, 0., 0.), k: 1., list, rows, on: None, glow: Glow::default(), pick: None, title: true };
        s.glow.aim(Some((s.rows[1], true)), 15., false);
        let mut d = float::picture(&mut s);
        // On to the next row, then far away before that has finished, then off.
        let mut now = 1.;
        for to in [Some(2), Some(0), Some(s.rows.len() - 1), Some(1), None] {
            s.glow.aim(to.map(|i| (s.rows[i], true)), 15., true);
            for _ in 0..12 {
                now += 0.004;
                let parts = s.glow.step(now, &s.rows);
                s.f.touch(parts);
                float::same_as_whole(&mut s);
            }
        }
        d.at = d.at.shift(60, 60);
        let (w, all) = (bg.w, Rect::new(0, 0, bg.w, bg.h));
        ui::blend(&mut bg.px, w, all, &d, 0, 1.);
        bg.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        crate::output::look(&bg, "menu");
    }
}

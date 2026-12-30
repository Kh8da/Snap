//! Short notices in the corner of the screen, in Snap's own style.

use crate::{
    app::{self, Action},
    float::{self, Float, Panel},
    geom::Rect,
    gfx::{self, Align},
    screen,
    ui::{Sheet, WHITE},
    win,
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, WindowsAndMessaging::*},
};

const WAIT: usize = 1;

struct State {
    f: Float,
    k: f32,
    lines: Vec<String>,
}

thread_local!(static OPEN: Cell<HWND> = const { Cell::new(null_mut()) });

pub fn is_open() -> bool {
    !OPEN.get().is_null()
}

pub fn close() {
    let h = OPEN.replace(null_mut());
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
        app::post(Action::Closed);
    }
}

pub fn show(text: &str) {
    close();
    let mons = screen::monitors();
    // The main monitor always starts at the origin; that is where the tray is.
    let Some(m) = mons.iter().find(|m| m.rect.has((0, 0))).or(mons.first()) else { return };
    let k = m.scale;
    let u = |v: f32| (v * k).round() as i32;
    let lines = gfx::wrap(text, 13. * k, 300. * k);
    let wide = lines.iter().map(|l| gfx::measure(l, 13. * k, false).0 as i32).max().unwrap_or(0);
    let (w, h) = (wide + u(80.), (u(19.) * lines.len() as i32 + u(30.)).max(u(60.)));
    let area = win::work_area((m.rect.l, m.rect.t));
    let r = Rect::xywh(area.r - w - u(18.), area.b - h - u(18.), w, h);
    let s = State { f: Float::new(r, float::glass(r, 15. * k, k), 14. * k, 0.28), k, lines };
    let h = win::create("SnapNote", "Snap", proc_, float::STYLE | WS_EX_NOACTIVATE, WS_POPUP, r, s);
    if h.is_null() {
        return;
    }
    OPEN.set(h);
    present(h);
    unsafe {
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(h, WAIT, 6000, None);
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
            gfx::logo(c, Rect::xywh(u(14.), (r.b - u(32.)) / 2, u(32.), u(32.)));
            let top = (r.b - u(19.) * self.lines.len() as i32) / 2;
            for (i, l) in self.lines.iter().enumerate() {
                c.label(l, Rect::xywh(u(60.), top + u(19.) * i as i32, r.r, u(19.)), 13. * k, false, WHITE, Align::Left);
            }
        });
    }
}

fn present(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    if float::present(s, h, false) {
        close();
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = win::state::<State>(h) else {
        return DefWindowProcW(h, msg, w, l);
    };
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => return s.f.hit(l),
        win::WM_FRAME => s.f.frame(),
        // Stays while you are reading it.
        WM_MOUSEMOVE => {
            KillTimer(h, WAIT);
            win::watch_leave(h);
            s.f.stay();
        }
        WM_MOUSELEAVE => {
            SetTimer(h, WAIT, 1500, None);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => s.f.leave(),
        WM_TIMER if w == WAIT => {
            KillTimer(h, WAIT);
            s.f.leave();
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            return 1;
        }
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            return 0;
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    present(h);
    0
}

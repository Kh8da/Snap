//! A shot kept on top of other windows.

use crate::{
    app::{self, Action},
    geom::Rect,
    gfx::{Canvas, Icon},
    menu::{self, Entry},
    pixels::Image,
    screen::Surface,
    ui::{self, Anim, Spring},
    win,
};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*},
};

const LEAVE: usize = 1;

struct State {
    img: Image,
    surf: Surface,
    zoom: f64,
    /// Where the zoom is heading, on a logarithmic scale so every step feels alike.
    to: f32,
    glide: Spring,
    /// The point that stays put: on the screen, and as parts of the picture.
    hold: ((i32, i32), (f64, f64)),
    clock: f64,
    button: Anim,
    asked: bool,
    /// The mouse is over the pin, so its close button shows.
    near: bool,
    on_close: bool,
}

thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });

pub fn count() -> usize {
    COUNT.get()
}

pub fn show(img: Image, at: (i32, i32)) {
    let Some(mut surf) = Surface::new(img.w, img.h) else {
        return app::post(Action::Notify("There isn't enough memory to pin that shot.".into()));
    };
    surf.pixels_mut().copy_from_slice(&img.px);
    let r = Rect::xywh(at.0, at.1, img.w, img.h);
    let state = State {
        img, surf, zoom: 1., to: 0., glide: Spring::default(), hold: Default::default(), clock: 0.,
        button: Anim::still(0.), asked: false, near: false, on_close: false,
    };
    let h = win::create("SnapPin", "Snap pin", proc_, WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP, r, state);
    if !h.is_null() {
        COUNT.set(COUNT.get() + 1);
        unsafe {
            // Windows rounds the corners and adds its own shadow.
            let (round, edge) = (DWMWCP_ROUND, 0x0078_7470u32);
            DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), 4);
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, (&raw const edge).cast(), 4);
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

/// The close button, or nothing when the pin is too small for one.
unsafe fn close_button(h: HWND) -> Rect {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let k = win::scale_of(h);
    let u = |v: f32| (v * k) as i32;
    if r.right < u(60.) || r.bottom < u(44.) {
        return Rect::default();
    }
    Rect::xywh(r.right - u(36.), u(8.), u(28.), u(28.))
}

/// Moves the zoom and the button's fade along by one frame.
unsafe fn step(h: HWND) {
    let Some(s) = win::state::<State>(h) else { return };
    let now = ui::now();
    let to = s.to * 1000.;
    let zooming = s.glide.x != to || s.glide.v != 0.;
    if zooming {
        let dt = if s.clock > 0. { (now - s.clock).clamp(0.001, 0.05) as f32 } else { 0.004 };
        if ui::motion() {
            s.glide.step(to, dt, 0.24, 1.);
            s.glide.land(to);
        } else {
            s.glide = Spring { x: to, v: 0. };
        }
        s.zoom = if s.glide.x == 0. { 1. } else { (s.glide.x as f64 / 1000.).exp() };
        let size = |n: i32| (n as f64 * s.zoom).round().max(1.) as i32;
        let (w, t) = (size(s.surf.w), size(s.surf.h));
        let ((px, py), (fx, fy)) = s.hold;
        let (x, y) = (px - (fx * w as f64).round() as i32, py - (fy * t as f64).round() as i32);
        SetWindowPos(h, HWND_TOPMOST, x, y, w, t, SWP_NOACTIVATE | SWP_NOCOPYBITS);
        win::invalidate(h, Rect::new(0, 0, w, t));
    }
    // Setting the size sent messages here, so look the state up again.
    let Some(s) = win::state::<State>(h) else { return };
    let fading = s.button.busy(now);
    if fading {
        win::invalidate(h, close_button(h));
    }
    let more = s.glide.x != to || s.glide.v != 0. || fading;
    s.clock = if more { now } else { 0. };
    if more && !s.asked {
        s.asked = true;
        UpdateWindow(h);
        win::next_frame(h);
    } else if fading || zooming {
        win::invalidate(h, close_button(h));
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = win::state::<State>(h) else {
        return DefWindowProcW(h, msg, w, l);
    };
    let local = |l: LPARAM| {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let p = win::point(l);
        (p.0 - r.left, p.1 - r.top)
    };
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let b = close_button(h);
            let shown = s.button.at(ui::now());
            let picture = |to: HDC, x: i32, y: i32| {
                if s.zoom == 1. {
                    BitBlt(to, x, y, s.surf.w, s.surf.h, s.surf.dc, 0, 0, SRCCOPY);
                } else {
                    // Quick while it is changing size, fine once it rests.
                    SetStretchBltMode(to, if s.glide.v == 0. { HALFTONE } else { COLORONCOLOR });
                    StretchBlt(to, x, y, r.right, r.bottom, s.surf.dc, 0, 0, s.surf.w, s.surf.h, SRCCOPY);
                }
            };
            if shown > 0. && !b.empty() {
                if let Some(mut t) = Surface::new(b.w(), b.h()) {
                    // Put together first, so it never flickers.
                    picture(t.dc, -b.l, -b.t);
                    GdiFlush();
                    let k = win::scale_of(h);
                    let (tw, th) = (t.w, t.h);
                    {
                        let c = Canvas::new(t.pixels_mut(), tw, th, false);
                        let all = Rect::new(0, 0, tw, th);
                        let fade = |color: u32| ui::mix(color & 0xFF_FFFF, color, shown);
                        c.round(all, tw as f32 / 2., fade(if s.on_close { 0xF24A_4B52 } else { 0xD91C_1D21 }), 0);
                        c.round_edge(all, tw as f32 / 2., fade(0x59FF_FFFF), fade(0x26FF_FFFF));
                        c.icon(Icon::Close, tw as f32 / 2. - 8. * k, th as f32 / 2. - 8. * k, 16. * k, fade(ui::WHITE));
                    }
                    BitBlt(dc, b.l, b.t, tw, th, t.dc, 0, 0, SRCCOPY);
                    ExcludeClipRect(dc, b.l, b.t, b.r, b.b);
                }
            }
            picture(dc, 0, 0);
            EndPaint(h, &ps);
        }
        WM_ERASEBKGND => return 1,
        // The picture acts as a title bar, so Windows handles the dragging.
        WM_NCHITTEST => {
            return if close_button(h).has(local(l)) { HTCLOSE as LRESULT } else { HTCAPTION as LRESULT };
        }
        WM_NCMOUSEMOVE => {
            let on_close = w as u32 == HTCLOSE;
            if !s.near || on_close != s.on_close {
                (s.near, s.on_close) = (true, on_close);
                s.button.go(1., ui::now(), if ui::motion() { 0.16 } else { 0. });
                step(h);
                win::invalidate(h, close_button(h));
                SetTimer(h, LEAVE, 150, None);
            }
        }
        // Checked only while the mouse is over the pin.
        WM_TIMER if w == LEAVE => {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if !Rect::new(r.left, r.top, r.right, r.bottom).has(win::cursor()) {
                KillTimer(h, LEAVE);
                (s.near, s.on_close) = (false, false);
                s.button.go(0., ui::now(), if ui::motion() { 0.2 } else { 0. });
                step(h);
                win::invalidate(h, close_button(h));
            }
        }
        WM_NCLBUTTONDOWN if w as u32 == HTCLOSE => {}
        WM_NCLBUTTONUP if w as u32 == HTCLOSE => {
            DestroyWindow(h);
        }
        WM_SETCURSOR => {
            let id = if l as u16 as u32 == HTCLOSE { IDC_HAND } else { IDC_SIZEALL };
            SetCursor(LoadCursorW(std::ptr::null_mut(), id));
            return 1;
        }
        WM_MOUSEWHEEL => {
            let up = (w >> 16) as i16 > 0;
            let small = (24. / s.surf.w.min(s.surf.h) as f32).min(1.).ln();
            let mut to = (s.to + if up { 0.0953 } else { -0.0953 }).clamp(small, 6f32.ln());
            if to.abs() < 0.04 {
                to = 0.;
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let p = win::cursor();
            // Keep the point under the cursor where it is.
            let part = |p: i32, a: i32, z: i32| (p - a) as f64 / (z - a).max(1) as f64;
            s.hold = (p, (part(p.0, r.left, r.right), part(p.1, r.top, r.bottom)));
            s.to = to;
            step(h);
        }
        win::WM_FRAME => {
            s.asked = false;
            step(h);
        }
        // Taken hold of: it stays the size it is.
        WM_ENTERSIZEMOVE => {
            s.to = s.glide.x / 1000.;
            s.glide = Spring { x: s.to * 1000., v: 0. };
            win::invalidate(h, Rect::new(0, 0, i16::MAX as i32, i16::MAX as i32));
        }
        WM_NCRBUTTONUP => {
            let list = vec![
                Entry::new(Icon::Copy, "Copy"),
                Entry::new(Icon::Save, "Save"),
                Entry::new(Icon::Close, "Close").keys("Esc".into()).split(),
            ];
            menu::open(list, false, move |i| {
                // The pin may have been closed while the menu was open.
                let Some(s) = win::state::<State>(h).filter(|_| IsWindow(h) != 0) else { return };
                match i {
                    0 => app::post(Action::Copy(s.img.clone())),
                    1 => app::post(Action::Save(s.img.clone(), None)),
                    _ => {
                        DestroyWindow(h);
                    }
                }
            });
        }
        WM_NCLBUTTONDBLCLK => {
            DestroyWindow(h);
        }
        WM_KEYDOWN if w == VK_ESCAPE as usize => {
            DestroyWindow(h);
        }
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            COUNT.set(COUNT.get() - 1);
            app::post(Action::Closed);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

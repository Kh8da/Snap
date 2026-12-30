//! The full-desktop window that shows a `Scene`.

use crate::{
    app::{self, Action},
    config,
    geom::Rect,
    scene::{Out, Pointer, Scene},
    screen::{Shot, Surface},
    ui, win,
};
use std::{cell::Cell, ptr::null_mut, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const WM_INTERRUPTED: u32 = WM_APP + 1;
const ESC_HOTKEY: i32 = 1;

struct State {
    scene: Scene,
    back: Surface,
    painted: Instant,
    /// A frame has been requested and not yet arrived.
    asked: bool,
}

thread_local!(static OPEN: Cell<HWND> = const { Cell::new(null_mut()) });

pub fn is_open() -> bool {
    !OPEN.get().is_null()
}

pub fn open(shot: Shot, sel: Option<Rect>, full: bool) {
    let Some(back) = Surface::new(shot.surf.w, shot.surf.h) else {
        return app::post(Action::Notify("There isn't enough memory for a screenshot right now.".into()));
    };
    let at = shot.surf.bounds().shift(shot.origin.0, shot.origin.1);
    let state = State { scene: Scene::new(shot, sel, full, config::get()), back, painted: Instant::now(), asked: false };
    unsafe {
        let h = win::create("SnapCapture", "Snap", proc_, WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP, at, state);
        if h.is_null() {
            return app::post(Action::Notify("The capture screen could not be opened.".into()));
        }
        OPEN.set(h);
        // Stay invisible until the first frame is drawn, then appear in one step.
        let (on, off) = (1i32, 0i32);
        DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const on).cast(), 4);
        DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, (&raw const on).cast(), 4);
        SetWindowPos(h, HWND_TOPMOST, at.l, at.t, at.w(), at.h(), SWP_SHOWWINDOW);
        win::invalidate(h, Rect::new(0, 0, at.w(), at.h()));
        UpdateWindow(h);
        DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, (&raw const off).cast(), 4);
        SetForegroundWindow(h);
        SetFocus(h);
        // If Windows kept the keyboard elsewhere, Esc must still get you out.
        if GetForegroundWindow() != h {
            RegisterHotKey(h, ESC_HOTKEY, MOD_NOREPEAT, VK_ESCAPE as u32);
        }
        set_pointer(h);
    }
}

unsafe fn set_pointer(h: HWND) {
    if let Some(s) = win::state::<State>(h) {
        let id = match s.scene.pointer() {
            Pointer::Cross => IDC_CROSS,
            Pointer::Arrow => IDC_ARROW,
            Pointer::Move => IDC_SIZEALL,
            Pointer::Text => IDC_IBEAM,
            Pointer::Diagonal => IDC_SIZENWSE,
            Pointer::AntiDiagonal => IDC_SIZENESW,
            Pointer::Horizontal => IDC_SIZEWE,
            Pointer::Vertical => IDC_SIZENS,
        };
        SetCursor(LoadCursorW(null_mut(), id));
    }
}

/// Closes the window and hands the outcome to the app.
unsafe fn finish(h: HWND, out: Out) {
    let Some(s) = win::take::<State>(h) else { return };
    OPEN.set(null_mut());
    DestroyWindow(h);
    let State { scene, back, .. } = *s;
    drop(back);
    if let Some(full) = scene.chosen.filter(|f| *f != config::get().full) {
        app::saved_config(config::update(|c| c.full = full));
    }
    match out {
        Out::Simple(r) => app::post(Action::Simple(scene.shot, r)),
        Out::Finish(f) => {
            let (img, r) = scene.result();
            let at = r.shift(scene.shot.origin.0, scene.shot.origin.1);
            app::post(Action::Finish(f, img, at, scene.shot));
        }
        _ => {}
    }
    app::post(Action::Closed);
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = win::state::<State>(h) else {
        return DefWindowProcW(h, msg, w, l);
    };
    let mut out = Out::None;
    let moving = s.scene.tick(ui::now());
    match msg {
        win::WM_FRAME => s.asked = false,
        WM_PAINT => {
            GdiFlush();
            for r in s.scene.take_dirty() {
                s.scene.compose(s.back.pixels_mut(), r);
            }
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let r = ps.rcPaint;
            BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, s.back.dc, r.left, r.top, SRCCOPY);
            EndPaint(h, &ps);
            s.painted = Instant::now();
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_SETCURSOR => {
            set_pointer(h);
            return 1;
        }
        WM_MOUSEMOVE => s.scene.moved(win::point(l)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            out = s.scene.pressed(win::point(l));
            SetCapture(h);
        }
        WM_LBUTTONUP => {
            out = s.scene.released(win::point(l));
            ReleaseCapture();
        }
        WM_CAPTURECHANGED => {
            PostMessageW(h, WM_INTERRUPTED, 0, 0);
            return 0;
        }
        // Harmless after a normal release: there is no drag left to interrupt.
        WM_INTERRUPTED => {
            if GetCapture() != h {
                s.scene.interrupted()
            }
        }
        WM_MOUSEWHEEL => s.scene.wheel((w >> 16) as i16 > 0),
        WM_RBUTTONUP => out = s.scene.back(),
        WM_HOTKEY => out = s.scene.back(),
        WM_KEYDOWN => out = s.scene.key(w as u32, win::held(VK_CONTROL), win::held(VK_SHIFT)),
        WM_CHAR => s.scene.typed(w as u16),
        WM_CLOSE | WM_DISPLAYCHANGE => out = Out::Cancel,
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            OPEN.set(null_mut());
            return 0;
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    if out != Out::None {
        finish(h, out);
        return 0;
    }
    if let Some(s) = win::state::<State>(h) {
        s.scene.dirty().iter().for_each(|r| win::invalidate(h, *r));
        // A fast mouse can keep the queue busy, which would starve WM_PAINT.
        if s.painted.elapsed() > Duration::from_millis(3) {
            UpdateWindow(h);
        }
    }
    if let Some(s) = win::state::<State>(h) {
        if (moving || s.scene.moving()) && !s.asked {
            s.asked = true;
            win::next_frame(h);
        }
    }
    set_pointer(h);
    0
}

//! Reading the screen: pixels, monitors and windows at one moment.

use crate::{geom::Rect, pixels::Image};
use std::{ffi::c_void, mem::size_of, ptr::null_mut};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{Dwm::*, Gdi::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

/// A picture GDI can draw to and from, whose pixels we can also touch directly.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    px: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut px: *mut c_void = null_mut();
            let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut px, null_mut(), 0);
            if bmp.is_null() || px.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                DeleteObject(bmp);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Self { dc, bmp, old, px: px.cast(), w, h })
        }
    }
    pub fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.px, self.w as usize * self.h as usize) }
    }
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.px, self.w as usize * self.h as usize) }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub rect: Rect,
    /// 1.0 at 100% scaling.
    pub scale: f32,
}

/// Everything about the desktop at the instant of capture. Coordinates are
/// relative to the picture; add `origin` for screen coordinates.
pub struct Shot {
    pub surf: Surface,
    pub origin: (i32, i32),
    pub monitors: Vec<Monitor>,
    /// Visible windows, front to back.
    pub windows: Vec<Rect>,
    pub active: Option<Rect>,
    pub cursor: (i32, i32),
}

fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// A window's real outline, without the invisible resize border.
fn outline(h: HWND) -> Option<Rect> {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let p = (&raw mut r).cast();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, p, size_of::<RECT>() as u32) < 0
            && GetWindowRect(h, &mut r) == 0
        {
            return None;
        }
        Some(rect(r)).filter(|r| !r.empty())
    }
}

unsafe extern "system" fn add_monitor(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    let mut i: MONITORINFO = std::mem::zeroed();
    i.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(m, &mut i) != 0 {
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (*(out as *mut Vec<Monitor>)).push(Monitor { rect: rect(i.rcMonitor), scale: x as f32 / 96.0 });
    }
    1
}

unsafe extern "system" fn add_window(h: HWND, out: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let mut class = [0u16; 32];
    let n = GetClassNameW(h, class.as_mut_ptr(), 32).max(0) as usize;
    let class = String::from_utf16_lossy(&class[..n]);
    // Click-through overlays and the wallpaper are not things to point at.
    if cloaked != 0 || ex & WS_EX_TRANSPARENT != 0 || class == "Progman" || class == "WorkerW" {
        return 1;
    }
    if let Some(r) = outline(h).filter(|r| r.w() > 8 && r.h() > 8) {
        (*(out as *mut Vec<Rect>)).push(r);
    }
    1
}

pub fn monitors() -> Vec<Monitor> {
    let mut v: Vec<Monitor> = vec![];
    unsafe { EnumDisplayMonitors(null_mut(), std::ptr::null(), Some(add_monitor), (&raw mut v) as LPARAM) };
    v
}

pub fn grab() -> Option<Shot> {
    unsafe {
        let mut mons = monitors();
        let all = mons.iter().fold(Rect::default(), |a, m| a.or(&m.rect));
        if all.empty() {
            return None;
        }
        let surf = Surface::new(all.w(), all.h())?;
        let dc = GetDC(null_mut());
        let ok = BitBlt(surf.dc, 0, 0, surf.w, surf.h, dc, all.l, all.t, SRCCOPY | CAPTUREBLT);
        GdiFlush();
        ReleaseDC(null_mut(), dc);
        if ok == 0 {
            return None;
        }
        let local = |r: Rect| r.shift(-all.l, -all.t).and(&surf.bounds());
        let mut windows: Vec<Rect> = vec![];
        EnumWindows(Some(add_window), (&raw mut windows) as LPARAM);
        windows.iter_mut().for_each(|r| *r = local(*r));
        windows.retain(|r| !r.empty());
        mons.iter_mut().for_each(|m| m.rect = local(m.rect));
        let front = GetForegroundWindow();
        let active = if front.is_null() { None } else { outline(front).map(local).filter(|r| !r.empty()) };
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        Some(Shot { surf, origin: (all.l, all.t), monitors: mons, windows, active, cursor: (p.x - all.l, p.y - all.t) })
    }
}

/// A copy of part of the screen as it is now, in screen coordinates.
pub fn peek(r: Rect) -> Option<Image> {
    let surf = Surface::new(r.w(), r.h())?;
    unsafe {
        let dc = GetDC(null_mut());
        BitBlt(surf.dc, 0, 0, r.w(), r.h(), dc, r.l, r.t, SRCCOPY);
        GdiFlush();
        ReleaseDC(null_mut(), dc);
    }
    Some(Image { w: r.w(), h: r.h(), px: surf.pixels().to_vec() })
}

impl Shot {
    pub fn monitor_at(&self, p: (i32, i32)) -> Monitor {
        *self.monitors.iter().find(|m| m.rect.has(p)).unwrap_or(&self.monitors[0])
    }
    /// The monitor showing most of `r`.
    pub fn monitor_of(&self, r: Rect) -> Monitor {
        *self.monitors.iter().max_by_key(|m| m.rect.and(&r).area()).unwrap_or(&self.monitors[0])
    }
    /// What a plain click takes: the window there, or else the whole monitor.
    pub fn target_at(&self, p: (i32, i32)) -> Rect {
        let m = self.monitor_at(p).rect;
        self.windows.iter().find(|r| r.has(p)).map_or(m, |r| *r)
    }
}

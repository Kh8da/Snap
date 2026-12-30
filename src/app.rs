//! The resident part: shortcuts, the tray icon, and carrying out actions.

use crate::{
    bar, config,
    geom::Rect,
    gfx::{self, wide, Icon},
    menu::{self, Entry},
    note, output, overlay, pin,
    pixels::{self, Image},
    scene::Finish,
    screen::{self, Shot},
    settings, setup, snip, update, win,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io,
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::DwmFlush,
    System::{LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

pub enum Action {
    /// 0 area, 1 monitor, 2 active window, 3 last area
    Capture(usize),
    /// A finished Simple mode shot; the area is within the capture.
    Simple(Shot, Rect),
    /// A finished Full mode shot; the area is on the screen.
    Finish(Finish, Image, Rect, Shot),
    /// Open the editor on an existing capture.
    Edit(Shot, Rect),
    Copy(Image),
    /// Save, then say so near this area.
    Save(Image, Option<Rect>),
    Pin(Image, (i32, i32)),
    Notify(String),
    /// A window went away; memory may be handed back.
    Closed,
}

pub const CLASS: &str = "SnapMain";
pub const WM_SETTINGS: u32 = WM_APP + 1;
const WM_ACTION: u32 = WM_APP + 2;
const WM_TRAY: u32 = WM_APP + 3;
const WM_SAVED: u32 = WM_APP + 4;
pub const WM_UPDATE: u32 = WM_APP + 5;
const REST: usize = 1;

static SAVING: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static QUEUE: RefCell<VecDeque<Action>> = const { RefCell::new(VecDeque::new()) };
    static FAILED: Cell<[bool; 4]> = const { Cell::new([false; 4]) };
    static LAST: Cell<Option<Rect>> = const { Cell::new(None) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

struct Saved {
    result: io::Result<()>,
    near: Option<Rect>,
}

pub fn window() -> HWND {
    MAIN.get()
}

/// Queues something for the main window, so no window ever calls into another.
pub fn post(a: Action) {
    QUEUE.with(|q| q.borrow_mut().push_back(a));
    unsafe { PostMessageW(MAIN.get(), WM_ACTION, 0, 0) };
}

/// Called after every change to the settings.
pub fn saved_config(r: io::Result<()>) {
    settings::refresh();
    if let Err(e) = r {
        post(Action::Notify(format!("Your settings could not be saved: {e}")));
    }
}

pub fn run(first_run: bool, updated: bool, show_settings: bool) {
    unsafe {
        TASKBAR.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let h = win::create(CLASS, "Snap", proc_, WS_EX_TOOLWINDOW, WS_POPUP, Rect::default(), ());
        MAIN.set(h);
        tray(NIM_ADD);
        register_keys();
        let c = config::get();
        let lost: Vec<String> = (0..4).filter(|i| FAILED.get()[*i]).filter_map(|i| Some(c.keys[i]?.name())).collect();
        if !lost.is_empty() {
            post(Action::Notify(format!("Another app is using {}. Choose a different shortcut in Snap's settings.", lost.join(", "))));
        } else if first_run {
            let key = c.keys[0].map_or("the tray icon".into(), |k| k.name());
            post(Action::Notify(format!("Snap is ready. Press {key}, then drag an area or click a window.")));
        } else if updated {
            post(Action::Notify(format!("Snap is now version {}.", setup::VERSION)));
        }
        if updated {
            update::tidy();
        }
        if show_settings {
            settings::show();
        }
        update::schedule(60);
        SetTimer(h, REST, 1500, None);
        win::run_messages();
        tray(NIM_DELETE);
        update::stop();
        // Let a save that has already started finish.
        for _ in 0..500 {
            if SAVING.load(SeqCst) == 0 {
                break;
            }
            Sleep(10);
        }
    }
}

// ---- shortcuts ----

pub fn register_keys() {
    unregister_keys();
    let c = config::get();
    // Checked on every start, because Windows can take the key back.
    if c.owns_prtsc() {
        if snip::take_prtsc() && !c.prtsc_taken {
            saved_config(config::update(|c| c.prtsc_taken = true));
        }
    } else if c.prtsc_taken {
        snip::give_prtsc_back();
        saved_config(config::update(|c| c.prtsc_taken = false));
    }
    let mut failed = [false; 4];
    for (i, k) in config::get().keys.iter().enumerate() {
        if let Some(k) = k {
            failed[i] = unsafe { RegisterHotKey(MAIN.get(), i as i32 + 1, k.mods | MOD_NOREPEAT, k.vk) } == 0;
        }
    }
    FAILED.set(failed);
}

pub fn unregister_keys() {
    (1..=4).for_each(|i| unsafe {
        UnregisterHotKey(MAIN.get(), i);
    });
}

pub fn failed_keys() -> [bool; 4] {
    FAILED.get()
}

// ---- tray ----

fn tray(what: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = MAIN.get();
        n.uID = 1;
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = WM_TRAY;
        let size = GetSystemMetrics(SM_CXSMICON);
        n.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, LR_SHARED).cast();
        let put = |to: &mut [u16], s: &str| {
            let room = to.len() - 1;
            to.iter_mut().take(room).zip(s.encode_utf16()).for_each(|(o, c)| *o = c);
        };
        put(&mut n.szTip, "Snap");
        Shell_NotifyIconW(what, &n);
    }
}

pub fn tray_entries(c: &config::Config) -> Vec<Entry> {
    let key = |i: usize| c.keys[i].map_or(String::new(), |k| k.name());
    vec![
        Entry::new(Icon::Area, "Capture area").keys(key(0)),
        Entry::new(Icon::Monitor, "Capture monitor").keys(key(1)),
        Entry::new(Icon::Again, "Last area again").keys(key(3)),
        Entry::new(Icon::Folder, "Open folder").split(),
        Entry::new(Icon::Sliders, "Settings"),
        Entry::new(Icon::Power, "Quit Snap").split(),
    ]
}

fn tray_menu() {
    menu::open(tray_entries(&config::get()), true, |i| match i {
        0 => post(Action::Capture(0)),
        1 => post(Action::Capture(1)),
        2 => post(Action::Capture(3)),
        3 => {
            let d = output::folder();
            let _ = std::fs::create_dir_all(&d);
            unsafe { ShellExecuteW(null_mut(), null(), wide(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL) };
        }
        4 => settings::show(),
        _ => unsafe { PostQuitMessage(0) },
    });
}

// ---- actions ----

fn capture(kind: usize) {
    if overlay::is_open() {
        return;
    }
    let shown = note::is_open() || menu::is_open();
    note::close();
    menu::close();
    if bar::close() || shown {
        // Wait one frame, so Snap's own panels are not in the picture.
        unsafe { DwmFlush() };
    }
    let Some(shot) = screen::grab() else {
        return post(Action::Notify("Windows would not let Snap read the screen just now. Please try again.".into()));
    };
    let o = shot.origin;
    let sel = match kind {
        1 => Some(shot.monitor_at(shot.cursor).rect),
        2 => Some(shot.active.unwrap_or_else(|| shot.monitor_at(shot.cursor).rect)),
        3 => LAST.get().map(|r| r.shift(-o.0, -o.1).and(&shot.surf.bounds())).filter(|r| !r.empty()),
        _ => None,
    };
    match sel {
        Some(r) if !config::get().full => simple(shot, r),
        _ => overlay::open(shot, sel, config::get().full),
    }
}

fn copy(img: &Image) -> bool {
    let ok = output::copy(MAIN.get(), img);
    if !ok {
        post(Action::Notify("The shot could not be copied because another app is holding the clipboard.".into()));
    }
    ok
}

fn simple(shot: Shot, r: Rect) {
    let c = config::get();
    let near = r.shift(shot.origin.0, shot.origin.1);
    LAST.set(Some(near));
    let img = pixels::crop(shot.surf.pixels(), shot.surf.w, shot.surf.h, r);
    let thumb = bar::thumb(&img);
    let ok = copy(&img);
    if c.auto_save {
        save(img, None);
    }
    if ok && c.bar {
        let keep = c.bar_items.contains(&true);
        bar::show("Copied", near, &thumb, shot, keep.then_some(r));
    }
}

/// Writes the file on another thread, so nothing waits for the disk.
fn save(img: Image, near: Option<Rect>) {
    gfx::start();
    SAVING.fetch_add(1, SeqCst);
    let (dir, main) = (output::folder(), MAIN.get() as usize);
    std::thread::spawn(move || {
        let result = output::save(&img, &dir).map(|_| ());
        drop(img);
        let p = Box::into_raw(Box::new(Saved { result, near }));
        SAVING.fetch_sub(1, SeqCst);
        unsafe { PostMessageW(main as HWND, WM_SAVED, 0, p as LPARAM) };
    });
}

fn act(a: Action) {
    match a {
        Action::Capture(k) => capture(k),
        Action::Simple(shot, r) => simple(shot, r),
        Action::Edit(shot, r) => overlay::open(shot, Some(r), true),
        Action::Finish(f, img, r, shot) => {
            LAST.set(Some(r));
            match f {
                Finish::Copy => {
                    if copy(&img) && config::get().bar {
                        bar::show("Copied", r, &bar::thumb(&img), shot, None);
                    }
                    if config::get().auto_save {
                        save(img, None);
                    }
                }
                Finish::Save => {
                    if config::get().bar {
                        bar::show("Saving", r, &bar::thumb(&img), shot, None);
                    }
                    save(img, Some(r));
                }
                Finish::Pin => {
                    if config::get().auto_save {
                        save(img.clone(), None);
                    }
                    pin::show(img, (r.l, r.t));
                }
            }
        }
        Action::Copy(img) => {
            copy(&img);
        }
        Action::Save(img, near) => save(img, near),
        Action::Pin(img, at) => pin::show(img, at),
        Action::Notify(s) => note::show(&s),
        Action::Closed => {}
    }
    unsafe { SetTimer(MAIN.get(), REST, 700, None) };
}

/// Something of Snap is on the screen or being saved.
pub fn busy() -> bool {
    overlay::is_open() || bar::is_open() || note::is_open() || menu::is_open() || settings::is_open() || pin::count() > 0 || SAVING.load(SeqCst) > 0
}

/// Hands memory back to Windows once nothing is open.
fn rest() {
    if !busy() {
        gfx::stop();
    }
    if !overlay::is_open() {
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => capture(w - 1),
        WM_ACTION => {
            let a = QUEUE.with(|q| q.borrow_mut().pop_front());
            if let Some(a) = a {
                act(a);
            }
        }
        WM_SAVED => {
            let s = Box::from_raw(l as *mut Saved);
            match (s.result, s.near) {
                (Err(e), _) => {
                    bar::close();
                    post(Action::Notify(format!("The shot could not be saved: {e}")));
                }
                (Ok(()), Some(_)) if config::get().bar => bar::say("Saved"),
                _ => {}
            }
            SetTimer(h, REST, 700, None);
        }
        WM_TIMER if w == REST => {
            KillTimer(h, REST);
            rest();
        }
        WM_TIMER if w == update::TIMER => {
            KillTimer(h, update::TIMER);
            update::tick();
        }
        WM_UPDATE => {
            update::heard(&Box::from_raw(l as *mut String));
            SetTimer(h, REST, 700, None);
        }
        WM_TRAY => match l as u32 {
            WM_LBUTTONUP => settings::show(),
            WM_RBUTTONUP => tray_menu(),
            _ => {}
        },
        WM_SETTINGS => settings::show(),
        WM_CLOSE => PostQuitMessage(0),
        // Explorer restarted, so the icon has to be added again.
        m if m == TASKBAR.get() && m != 0 => {
            tray(NIM_ADD);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

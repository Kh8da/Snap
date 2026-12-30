//! Snap: a tiny screenshot tool.
#![windows_subsystem = "windows"]

mod app;
mod bar;
mod card;
mod com;
mod config;
mod float;
mod geom;
mod gfx;
mod menu;
mod note;
mod output;
mod overlay;
mod pin;
mod pixels;
mod reg;
mod scene;
mod screen;
mod settings;
mod setup;
mod shapes;
mod snip;
mod ui;
mod update;
mod win;
mod wizard;

use std::{ptr::null, sync::OnceLock, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS},
    System::{Diagnostics::Debug::*, Ole::OleInitialize, Threading::CreateMutexW},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

static BORN: OnceLock<Instant> = OnceLock::new();

/// Starts a fresh copy after a crash, so PrtSc never quietly stops working.
/// Not in the first seconds, where a crash would just repeat.
fn revive() {
    if BORN.get().is_some_and(|b| b.elapsed() > Duration::from_secs(10)) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--again").spawn();
        }
    }
}

unsafe extern "system" fn crashed(_: *const EXCEPTION_POINTERS) -> i32 {
    revive();
    1 // end the process without a dialog
}

/// True when this is the only running copy.
fn only_copy() -> bool {
    unsafe {
        let m = CreateMutexW(null(), 0, gfx::wide("Local\\SnapScreenshotTool").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(m);
            return false;
        }
        true // the handle is kept until the process ends
    }
}

fn main() {
    let _ = BORN.set(Instant::now());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    if has("--version") {
        return println!("{}", setup::VERSION);
    }
    if has("--find-update") {
        return print!("{}", update::find());
    }
    // The installer, the program and the uninstaller are all this one file.
    let named_setup = std::env::current_exe().is_ok_and(|p| {
        p.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup"))
    });
    let removing = has("--uninstall");
    if removing || named_setup || has("--setup") {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            OleInitialize(null());
        }
        let from = if removing {
            let Some(d) = setup::uninstall_from_outside(&args) else { return };
            Some(d)
        } else {
            None
        };
        if has("--quiet") {
            std::process::exit(setup::quietly(&args, from));
        }
        return wizard::run(from);
    }
    if setup::leave_old_name(&args) {
        return;
    }
    let again = has("--again");
    let mut tries = if again { 30 } else { 1 };
    while !only_copy() {
        tries -= 1;
        if tries == 0 {
            // Already running: show its settings instead.
            unsafe {
                let h = FindWindowW(gfx::wide(app::CLASS).as_ptr(), null());
                AllowSetForegroundWindow(u32::MAX);
                PostMessageW(h, app::WM_SETTINGS, 0, 0);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::panic::set_hook(Box::new(|_| revive()));
    unsafe {
        SetUnhandledExceptionFilter(Some(crashed));
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(null());
    }
    let known = config::load();
    if !known {
        let _ = config::update(|_| {});
    }
    app::run(!known, has("--updated"), has("--settings"));
}

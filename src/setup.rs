//! Installing, updating and removing Snap. Everything stays within the current
//! user's own folders and registry, so no administrator rights are needed.

use crate::{app, com, config::Config, gfx::wide, reg, snip};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    ptr::null,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Ole::OleInitialize, Threading::*},
    UI::WindowsAndMessaging::*,
};

const ABOUT: &str = "Take a screenshot";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Snap";
pub const SITE: &str = "https://github.com/Kh8da/Snap";
pub const MAKER: &str = "https://github.com/Kh8da";
pub const HOMEPAGE: &str = "https://kh8da.com";
/// Fills in what it is for and leaves the amount to the giver.
pub const DONATE: &str = "https://bunq.me/pouvid?description=Donate";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const EXE: &str = "SnapTool.exe";
/// The name until 1.1.1. Discord takes any Snap.exe for the game MARVEL SNAP.
const OLD_EXE: &str = "Snap.exe";

// ---- start with Windows ----

fn quoted(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

pub fn starts_with_windows(exe: &Path) -> bool {
    reg::text(RUN, "Snap").is_some_and(|v| v.eq_ignore_ascii_case(&quoted(exe)))
}

pub fn set_start_with_windows(exe: &Path, on: bool) -> bool {
    if on { reg::set_text(RUN, "Snap", &quoted(exe)) } else { reg::remove(RUN, "Snap") }
}

// ---- where things are ----

/// Where Snap is installed now, if it is.
pub fn home() -> Option<PathBuf> {
    let d = PathBuf::from(reg::text(APPS, "InstallLocation")?);
    program_in(&d).exists().then_some(d)
}

/// The program file in `dir`, which an older version may have left under its old name.
fn program_in(dir: &Path) -> PathBuf {
    let old = dir.join(OLD_EXE);
    if old.exists() && !dir.join(EXE).exists() { old } else { dir.join(EXE) }
}

pub fn default_dir() -> PathBuf {
    home().unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Snap"))
}

/// True when this very program is the installed one.
pub fn is_installed_copy() -> bool {
    let me = std::env::current_exe().unwrap_or_default();
    home().is_some_and(|d| same(&program_in(&d), &me))
}

fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Snap always gets a folder of its own inside the one that was picked.
pub fn dir_in(picked: PathBuf) -> PathBuf {
    if picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("snap")) { picked } else { picked.join("Snap") }
}

fn start_menu() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Snap.lnk")
}

// ---- the old name ----

/// Gives a copy that is still called Snap.exe its present name and starts it
/// again. True when that one has taken over.
pub fn leave_old_name(args: &[String]) -> bool {
    let me = std::env::current_exe().unwrap_or_default();
    if !me.file_name().is_some_and(|n| n.eq_ignore_ascii_case(OLD_EXE)) {
        return false;
    }
    let (installed, startup, now) = (is_installed_copy(), starts_with_windows(&me), me.with_file_name(EXE));
    let start = || {
        if startup {
            set_start_with_windows(&now, true);
        }
        Command::new(&now).args(args).arg("--again").spawn().map(|_| ())
    };
    if rename_and(&me, &now, start).is_err() {
        if startup {
            set_start_with_windows(&me, true);
        }
        return false;
    }
    if installed {
        unsafe { OleInitialize(null()) };
        com::shortcut(&start_menu(), &now, ABOUT);
        list_in_windows(&now);
    }
    true
}

/// The old name comes back when `start` fails.
fn rename_and(from: &Path, to: &Path, start: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    fs::rename(from, to)?;
    start().inspect_err(|_| {
        let _ = fs::rename(to, from);
    })
}

// ---- the running copy ----

/// The running Snap: its window, its process and its program file.
struct Running {
    window: HWND,
    process: HANDLE,
    exe: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.process) };
    }
}

/// Ok(None) when Snap is not running, Err when Windows will not let us near it.
fn running() -> Result<Option<Running>, ()> {
    unsafe {
        let window = FindWindowW(wide(app::CLASS).as_ptr(), null());
        if window.is_null() {
            return Ok(None);
        }
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return Err(());
        }
        let (mut b, mut n) = ([0u16; 2048], 2048);
        QueryFullProcessImageNameW(process, 0, b.as_mut_ptr(), &mut n);
        let exe = PathBuf::from(String::from_utf16_lossy(&b[..n as usize]));
        Ok(Some(Running { window, process, exe }))
    }
}

/// Asks a running Snap to close and waits for it. `only` limits this to a copy
/// in that folder. False when it is still there.
fn close_running(only: Option<&Path>) -> bool {
    match running() {
        Ok(None) => true,
        Err(()) => false,
        Ok(Some(r)) => only.is_some_and(|d| !same(&program_in(d), &r.exe)) || unsafe {
            PostMessageW(r.window, WM_CLOSE, 0, 0);
            WaitForSingleObject(r.process, 9000) == WAIT_OBJECT_0
        },
    }
}

/// Opens the settings of the running Snap, waiting a moment for it to start.
pub fn open_settings() {
    for _ in 0..40 {
        unsafe {
            let h = FindWindowW(wide(app::CLASS).as_ptr(), null());
            if !h.is_null() {
                AllowSetForegroundWindow(u32::MAX);
                PostMessageW(h, app::WM_SETTINGS, 0, 0);
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Files can stay locked for a moment after a program ends.
pub fn patiently<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..50 {
        match f() {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            r => return r,
        }
    }
    f()
}

// ---- install ----

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub dir: PathBuf,
    pub startup: bool,
    /// PrtSc opens Snap instead of Snipping Tool.
    pub prtsc: bool,
    pub remove_snip: bool,
}

/// The settings an installation in `dir` starts from: its own, else those of an
/// installation elsewhere, else those of a portable copy, else the defaults.
pub fn settings_for(dir: &Path) -> Config {
    let portable = running().ok().flatten().map(|r| r.exe.clone());
    let exes = [Some(dir.join(EXE)), home().map(|d| d.join(EXE)), portable, std::env::current_exe().ok()];
    let bytes = exes.into_iter().flatten().find_map(|e| fs::read(e.with_file_name("snap.ini")).ok());
    Config::parse(&String::from_utf8_lossy(&bytes.unwrap_or_default()))
}

impl Plan {
    /// What the installer suggests: the present choices when updating.
    pub fn suggest() -> Self {
        let dir = default_dir();
        let startup = home().is_none_or(|d| starts_with_windows(&program_in(&d)));
        Self { startup, prtsc: settings_for(&dir).owns_prtsc(), remove_snip: false, dir }
    }
}

/// Installs or updates Snap and starts it. `say` hears how far along it is.
/// Ok may carry a note about something optional that did not work.
pub fn install(plan: &Plan, say: impl Fn(f32, &str)) -> Result<Option<String>, String> {
    let (dir, exe) = (&plan.dir, plan.dir.join(EXE));
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    say(0.15, "Copying Snap");
    let mut cfg = settings_for(dir);
    let before = home();
    let fresh = !dir.join("snap.ini").exists() && !cfg.prtsc_taken;
    fs::create_dir_all(dir).map_err(|e| format!("The folder could not be created: {e}"))?;
    if !close_running(None) {
        return Err("Snap is still running. Quit it from the tray, then try again.".into());
    }
    if !same(&me, &exe) {
        // Written next to the old copy first, so a failure never leaves half a program.
        let new = dir.join("Snap.new");
        let copy = || {
            let bytes = fs::read(&me)?;
            patiently(|| fs::write(&new, &bytes))?;
            patiently(|| fs::rename(&new, &exe))
        };
        if let Err(e) = copy() {
            let _ = fs::remove_file(&new);
            return Err(format!("Snap could not be copied: {e}"));
        }
    }

    say(0.45, "Saving your choices");
    if plan.prtsc != cfg.owns_prtsc() {
        cfg.set_prtsc(plan.prtsc);
        if fresh {
            // Nothing was ever taken from Windows, so there is nothing to give back.
            cfg.prtsc_taken = false;
        }
    }
    fs::write(dir.join("snap.ini"), cfg.text()).map_err(|e| format!("Your choices could not be saved: {e}"))?;
    let mut note = None;
    if !set_start_with_windows(&exe, plan.startup) && plan.startup {
        note = Some("Snap could not be set to start with Windows.".to_string());
    }

    say(0.6, "Adding Snap to Windows");
    com::shortcut(&start_menu(), &exe, ABOUT);
    list_in_windows(&exe);

    if !same(&me, &dir.join(OLD_EXE)) {
        let _ = patiently(|| fs::remove_file(dir.join(OLD_EXE)));
    }
    // Moved to another folder: the old copy goes.
    if let Some(old) = before.filter(|d| !same(d, dir)) {
        let _ = patiently(|| fs::remove_file(program_in(&old)));
        let _ = fs::remove_file(old.join("snap.ini"));
        let _ = fs::remove_dir(old);
    }

    if plan.remove_snip && snip::installed() {
        say(0.75, "Removing Snipping Tool");
        if let Err(e) = snip::remove() {
            note = Some(format!("Snipping Tool could not be removed. {e}. You can try again in Snap's settings."));
        }
    }
    say(0.95, "Starting Snap");
    Command::new(&exe).current_dir(dir).spawn().map_err(|e| format!("Snap is installed but did not start: {e}"))?;
    Ok(note)
}

/// Puts Snap among Windows' installed apps, with the version it has now.
pub fn list_in_windows(exe: &Path) {
    let size = fs::metadata(exe).map_or(0, |m| m.len() / 1024) as u32;
    let dir = exe.parent().unwrap_or(exe);
    let gone = format!("{} --uninstall", quoted(exe));
    for (n, v) in [
        ("DisplayName", "Snap"), ("DisplayVersion", VERSION), ("Publisher", "Kh8da"),
        ("DisplayIcon", &exe.display().to_string()), ("InstallLocation", &dir.display().to_string()),
        ("UninstallString", &gone), ("QuietUninstallString", &format!("{gone} --quiet")), ("URLInfoAbout", SITE),
    ] {
        reg::set_text(APPS, n, v);
    }
    for (n, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        reg::set_number(APPS, n, v);
    }
}

// ---- uninstall ----

/// Removes Snap from `dir`. Only files Snap made are deleted.
pub fn uninstall(dir: &Path, keep_settings: bool, say: impl Fn(f32, &str)) -> Result<(), String> {
    let exe = program_in(dir);
    say(0.2, "Closing Snap");
    if !close_running(Some(dir)) {
        return Err("Snap is still running. Quit it from the tray, then try again.".into());
    }
    say(0.5, "Giving PrtSc back to Windows");
    let ini = dir.join("snap.ini");
    let mut cfg = Config::parse(&String::from_utf8_lossy(&fs::read(&ini).unwrap_or_default()));
    if cfg.prtsc_taken {
        snip::give_prtsc_back();
        cfg.prtsc_taken = false;
    }
    say(0.7, "Removing files");
    match patiently(|| fs::remove_file(&exe)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("Snap could not be deleted: {e}")),
        _ => {}
    }
    if starts_with_windows(&exe) {
        set_start_with_windows(&exe, false);
    }
    if keep_settings {
        let _ = fs::write(&ini, cfg.text());
    } else {
        let _ = fs::remove_file(&ini);
    }
    for left in ["snap.tmp", "Snap.new", "Snap.old", "SnapTool.new", "SnapTool.old", OLD_EXE] {
        let _ = fs::remove_file(dir.join(left));
    }
    // Fails, as it should, when anything else is in there.
    let _ = fs::remove_dir(dir);
    let _ = fs::remove_file(start_menu());
    reg::remove_key(APPS);
    say(1., "Done");
    Ok(())
}

/// A program cannot delete itself, so a copy in the temporary folder does it.
/// Returns the folder to clean once running as that copy.
pub fn uninstall_from_outside(args: &[String]) -> Option<PathBuf> {
    if let Some(d) = args.iter().find_map(|a| a.strip_prefix("--from=")) {
        return Some(d.into());
    }
    let me = std::env::current_exe().ok()?;
    // Only ever an installed copy: a portable one is just a file to delete.
    let dir = home()?;
    if !same(me.parent()?, &dir) {
        return Some(dir);
    }
    let copy = std::env::temp_dir().join("Snap uninstall.exe");
    let started = fs::read(&me).and_then(|b| patiently(|| fs::write(&copy, &b))).and_then(|_| {
        unsafe { AllowSetForegroundWindow(u32::MAX) };
        Command::new(&copy).args(args).arg(format!("--from={}", dir.display())).current_dir(std::env::temp_dir()).spawn()
    });
    // Without a copy, everything but the program file itself can still go.
    if started.is_ok() { None } else { Some(dir) }
}

/// Installs or removes without showing anything. Returns the exit code.
pub fn quietly(args: &[String], uninstall_dir: Option<PathBuf>) -> i32 {
    let has = |s: &str| args.iter().any(|a| a == s);
    let result = match uninstall_dir {
        Some(d) => uninstall(&d, has("--keep-settings"), |_, _| {}),
        None => {
            let mut p = Plan::suggest();
            if let Some(d) = args.iter().find_map(|a| a.strip_prefix("--dir=")) {
                p.dir = d.into();
            }
            p.startup &= !has("--no-startup");
            p.prtsc &= !has("--keep-snipping-key");
            p.remove_snip = has("--remove-snipping-tool");
            install(&p, |_, _| {}).map(|_| ())
        }
    };
    result.is_err() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_gets_its_own_folder() {
        assert_eq!(dir_in(r"D:\Apps".into()), PathBuf::from(r"D:\Apps\Snap"));
        assert_eq!(dir_in(r"D:\Apps\snap".into()), PathBuf::from(r"D:\Apps\snap"));
        assert_eq!(dir_in(r"D:\".into()), PathBuf::from(r"D:\Snap"));
    }

    #[test]
    fn the_old_name_is_found_and_left_behind() {
        let dir = std::env::current_dir().unwrap().join("target/test-out/names");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join(OLD_EXE), dir.join(EXE));
        assert_eq!(program_in(&dir), new);
        fs::write(&old, "one").unwrap();
        assert_eq!(program_in(&dir), old);
        // It does not start under its new name.
        assert!(rename_and(&old, &new, || Err(io::Error::other("no"))).is_err());
        assert!(old.exists() && !new.exists());
        rename_and(&old, &new, || Ok(())).unwrap();
        assert!(!old.exists() && new.exists());
        fs::write(&old, "two").unwrap();
        assert_eq!(program_in(&dir), new, "the present name comes first");
    }
}

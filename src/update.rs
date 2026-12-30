//! Keeping Snap up to date from its releases on GitHub.
//!
//! A short-lived second copy of Snap does the looking and downloading, so the
//! one that waits for PrtSc never loads anything for the internet.

use crate::{
    app::{self, Action},
    config,
    gfx::wide,
    settings,
    setup::{self, patiently, EXE, SITE, VERSION},
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    fs,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::*,
    Networking::WinHttp::*,
    Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
    System::{SystemInformation::GetTickCount, Threading::BELOW_NORMAL_PRIORITY_CLASS},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

/// Set only while building a copy for tests, which then asks this server and hurries.
const TEST: Option<&str> = option_env!("SNAP_TEST_SERVER");
const LATEST: &str = "https://api.github.com/repos/Kh8da/Snap/releases/latest";
/// The timer of the main window that belongs to this file.
pub const TIMER: usize = 2;
const MINUTE: u32 = 60;
const HOUR: u32 = 60 * MINUTE;

fn seconds(n: u32) -> u32 {
    if TEST.is_some() { n / 30 } else { n }
}

// ---- in the Snap that is always running ----

#[derive(Clone, PartialEq, Debug)]
pub enum Stage {
    Idle,
    Checking,
    Current,
    Failed,
    /// This version is downloaded, checked and waiting.
    Ready(String),
}

thread_local! {
    static STAGE: RefCell<Stage> = const { RefCell::new(Stage::Idle) };
    /// Someone pressed the button and wants to hear what went wrong.
    static ASKED: Cell<bool> = const { Cell::new(false) };
}
static HELPER: Mutex<Option<Child>> = Mutex::new(None);

pub fn stage() -> Stage {
    STAGE.with(|s| s.borrow().clone())
}

pub fn set(s: Stage) {
    STAGE.with(|x| *x.borrow_mut() = s);
    settings::refresh();
}

/// The result of an earlier look is old news.
pub fn forget() {
    if matches!(stage(), Stage::Current | Stage::Failed) {
        set(Stage::Idle);
    }
}

fn wait(secs: u32) {
    unsafe { SetTimer(app::window(), TIMER, seconds(secs) * 1000, None) };
}

/// Starts or stops looking by itself, after a start or a change in the settings.
pub fn schedule(first: u32) {
    if config::get().updates {
        wait(first);
    } else {
        unsafe { KillTimer(app::window(), TIMER) };
    }
}

pub fn tick() {
    match stage() {
        Stage::Ready(_) if away() => apply(false),
        Stage::Ready(_) => wait(MINUTE / 2),
        _ => look(false),
    }
}

/// Nobody would notice Snap being gone for a moment: nothing of it is open, and
/// the PC has been left alone for a while and is not playing a film or a game.
fn away() -> bool {
    unsafe {
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut last);
        let mut state = 0;
        SHQueryUserNotificationState(&mut state);
        !app::busy()
            && GetTickCount().wrapping_sub(last.dwTime) > seconds(MINUTE) * 1000
            && !matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
    }
}

/// Looks for a new version and downloads it, without holding anything up.
pub fn look(asked: bool) {
    ASKED.set(asked || ASKED.get());
    if stage() == Stage::Checking {
        return;
    }
    set(Stage::Checking);
    let main = app::window() as usize;
    std::thread::spawn(move || {
        let answer = ask_helper().unwrap_or_else(|e| format!("failed {e}"));
        let p = Box::into_raw(Box::new(answer));
        unsafe { PostMessageW(main as HWND, app::WM_UPDATE, 0, p as LPARAM) };
    });
}

fn ask_helper() -> io::Result<String> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--find-update")
        .stdout(Stdio::piped())
        .creation_flags(BELOW_NORMAL_PRIORITY_CLASS)
        .spawn()?;
    let mut out = child.stdout.take();
    let keep = |c| HELPER.lock().map(|mut h| std::mem::replace(&mut *h, c)).ok().flatten();
    keep(Some(child));
    let mut answer = String::new();
    if let Some(o) = &mut out {
        o.read_to_string(&mut answer)?;
    }
    if let Some(mut c) = keep(None) {
        c.wait()?;
    }
    Ok(answer)
}

/// Ends a look that is still going on, so it never outlives Snap.
pub fn stop() {
    if let Some(mut c) = HELPER.lock().ok().and_then(|mut h| h.take()) {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// The helper has answered.
pub fn heard(answer: &str) {
    let (word, rest) = answer.trim().split_once(' ').unwrap_or((answer.trim(), ""));
    let (stage, next) = match word {
        "new" => (Stage::Ready(rest.into()), MINUTE / 2),
        "same" => (Stage::Current, 24 * HOUR),
        _ => (Stage::Failed, HOUR),
    };
    if ASKED.take() && stage == Stage::Failed {
        let why = if rest.is_empty() { "Please try again later." } else { rest };
        app::post(Action::Notify(format!("Snap could not look for a new version. {why}")));
    }
    set(stage);
    schedule(next);
}

/// Where the new version waits, and where the present one goes.
fn beside(exe: &Path) -> (PathBuf, PathBuf) {
    (exe.with_extension("new"), exe.with_extension("old"))
}

/// Trades places with the new version and lets it take over. A running program
/// cannot be overwritten, but it can be renamed.
pub fn apply(asked: bool) {
    let exe = std::env::current_exe().unwrap_or_default();
    let start = || {
        let mut c = Command::new(&exe);
        c.args(["--again", "--updated"]).args(asked.then_some("--settings"));
        c.spawn().map(|_| ())
    };
    match swap(&exe, start) {
        Ok(()) => unsafe { PostQuitMessage(0) },
        Err(e) => {
            set(Stage::Failed);
            schedule(24 * HOUR);
            if asked {
                app::post(Action::Notify(format!("The new version could not be put in place: {e}")));
            }
        }
    }
}

/// Everything goes back to how it was when the new version does not start.
fn swap(exe: &Path, start: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let (new, old) = beside(exe);
    fs::rename(exe, &old)?;
    fs::rename(&new, exe).and_then(|_| start()).inspect_err(|_| {
        let _ = fs::rename(exe, &new);
        let _ = fs::rename(&old, exe);
    })
}

/// The first thing a new version does after taking over.
pub fn tidy() {
    std::thread::spawn(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        // Up to 1.1.1 it was called Snap.exe, which leaves a Snap.old.
        for old in [beside(&exe).1, exe.with_file_name("Snap.old")] {
            let _ = patiently(|| fs::remove_file(&old));
        }
        if setup::is_installed_copy() {
            setup::list_in_windows(&exe);
        }
    });
}

// ---- in the helper ----

/// Downloads a newer version if there is one, and says how it went.
pub fn find() -> String {
    match fetch() {
        Ok(Some(v)) => format!("new {v}"),
        Ok(None) => "same".into(),
        Err(e) => format!("failed {e}"),
    }
}

fn fetch() -> Result<Option<String>, String> {
    let page = match TEST {
        Some(s) => get(&format!("{s}/latest"), 4 << 20)?,
        None => get(LATEST, 4 << 20)?,
    };
    let r = Release::read(&String::from_utf8_lossy(&page)).ok_or("GitHub gave an unexpected answer.")?;
    if numbers(&r.version) <= numbers(VERSION) {
        return Ok(None);
    }
    let (new, _) = beside(&std::env::current_exe().map_err(|e| e.to_string())?);
    // It may still be there from last time.
    if fs::read(&new).map(|b| sha256(&b)).ok().as_ref() != Some(&r.sha256) {
        let bytes = get(&format!("{}/releases/download/v{}/{EXE}", TEST.unwrap_or(SITE), r.version), 32 << 20)?;
        if sha256(&bytes) != r.sha256 {
            return Err("The download was damaged, so it was thrown away.".into());
        }
        fs::write(&new, bytes).map_err(|e| format!("The new version could not be saved: {e}"))?;
    }
    // It has to run on this PC, and be what it says it is.
    let says = Command::new(&new).arg("--version").output().map(|o| o.stdout).unwrap_or_default();
    if String::from_utf8_lossy(&says).trim() != r.version {
        let _ = fs::remove_file(&new);
        return Err("The new version does not run on this PC.".into());
    }
    Ok(Some(r.version))
}

#[derive(PartialEq, Debug)]
struct Release {
    version: String,
    /// Of the program file, as GitHub worked it out when it was uploaded.
    sha256: String,
}

impl Release {
    /// Picks the few things that matter out of GitHub's answer. A quote inside a
    /// JSON text is always escaped, so release notes cannot pass for a field.
    fn read(json: &str) -> Option<Self> {
        let version = field(json, "tag_name")?.0.strip_prefix('v')?;
        numbers(version)?;
        let mut rest = json;
        loop {
            let (name, after) = field(rest, "name")?;
            if name == EXE {
                let sha256 = field(after, "digest")?.0.strip_prefix("sha256:")?;
                return (sha256.len() == 64).then(|| Self { version: version.into(), sha256: sha256.into() });
            }
            rest = after;
        }
    }
}

/// The next text called `name`, and everything after it.
fn field<'a>(json: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let mut rest = json;
    loop {
        let key = format!("\"{name}\"");
        rest = &rest[rest.find(&key)? + key.len()..];
        if let Some(v) = rest.trim_start().strip_prefix(':').and_then(|v| v.trim_start().strip_prefix('"')) {
            return v.split_once('"');
        }
    }
}

/// "1.2.3" as numbers that can be compared.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

fn sha256(bytes: &[u8]) -> String {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, bytes.as_ptr(), bytes.len() as u32, h.as_mut_ptr(), 32) };
    h.iter().map(|b| format!("{b:02x}")).collect()
}

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Reads a page or file of at most `most` bytes. Windows checks the server's
/// certificate and never follows a link from https to plain http.
fn get(url: &str, most: usize) -> Result<Vec<u8>, String> {
    let (scheme, rest) = url.split_once("://").unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let secure = scheme == "https";
    let (host, port) = host.split_once(':').unwrap_or((host, if secure { "443" } else { "80" }));
    let lost = "GitHub could not be reached. Check your internet connection.";
    unsafe {
        let session = Handle::new(WinHttpOpen(wide("Snap").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0)).ok_or(lost)?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 20_000);
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), port.parse().unwrap_or(443), 0)).ok_or(lost)?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let ask = WinHttpOpenRequest(server.0, null(), wide(&format!("/{path}")).as_ptr(), null(), null(), null(), flags);
        let ask = Handle::new(ask).ok_or(lost)?;
        if WinHttpSendRequest(ask.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(ask.0, null_mut()) == 0 {
            return Err(lost.into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut code).cast(), &mut n, null_mut());
        if code != 200 {
            return Err(format!("GitHub answered with error {code}."));
        }
        let (mut all, mut part) = (vec![], vec![0u8; 64 << 10]);
        loop {
            let mut n = 0;
            if WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return Err(lost.into());
            }
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() > most {
                return Err("GitHub gave an unexpected answer.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(numbers("1.10.0") > numbers("1.9.9") && numbers("2.0.0") > numbers("1.99.99"));
        assert!(numbers(VERSION).is_some(), "Snap's own version can be compared");
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.-3", "1.+2.3", "1..3", "1.2.3/../x", "1.2.99999999999"] {
            assert_eq!(numbers(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_release_is_read() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let page = |tag: &str, sha: &str| format!(
            r#"{{"tag_name": "{tag}", "name":"Snap 9", "body":"says \"tag_name\":\"v99.0.0\" and \"name\":\"SnapTool.exe\",\"digest\":\"sha256:x\"",
            "assets":[{{"name":"SnapSetup.exe","label":null,"digest":"sha256:{b}"}},{{"name":"Snap.exe","digest":"sha256:{b}"}},{{"name" : "SnapTool.exe","label":"","digest": "sha256:{sha}"}}]}}"#);
        assert_eq!(Release::read(&page("v1.2.3", &a)), Some(Release { version: "1.2.3".into(), sha256: a.clone() }));
        for bad in [page("nightly", &a), page("v1.2", &a), page("v1.2.3", "short"), page("v1.2.3", &a).replace("SnapTool.exe", "Other.exe"),
            page("v1.2.3", &a).replace("digest", "size"), String::new(), "<html>".into(), "\"tag_name\"".into(), "\"tag_name\":\"v1.2.3".into()] {
            assert_eq!(Release::read(&bad), None, "{bad}");
        }
    }

    #[test]
    fn hashes_match_the_standard() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn a_failed_swap_leaves_everything_as_it_was() {
        let dir = std::env::current_dir().unwrap().join("target/test-out/swap");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(EXE);
        let (new, old) = beside(&exe);
        let is = |p: &Path, t: &str| assert_eq!(fs::read_to_string(p).unwrap(), t);
        fs::write(&exe, "one").unwrap();
        // The new version is gone.
        assert!(swap(&exe, || Ok(())).is_err());
        is(&exe, "one");
        // It does not start.
        fs::write(&new, "two").unwrap();
        assert!(swap(&exe, || Err(io::Error::other("no"))).is_err());
        (is(&exe, "one"), is(&new, "two"));
        // It works, also over something left from an earlier update.
        fs::write(&old, "zero").unwrap();
        swap(&exe, || Ok(())).unwrap();
        (is(&exe, "two"), is(&old, "one"));
        assert!(!new.exists());
    }

    /// Needs the internet: the real page and the real file.
    #[test]
    #[ignore]
    fn github_answers() {
        let r = Release::read(&String::from_utf8_lossy(&get(LATEST, 4 << 20).unwrap())).unwrap();
        let file = get(&format!("{SITE}/releases/download/v{}/{EXE}", r.version), 32 << 20).unwrap();
        println!("version {} with {} bytes", r.version, file.len());
        assert_eq!(sha256(&file), r.sha256);
        assert!(get("https://api.github.com/repos/Kh8da/Snap/releases/tags/none", 4 << 20).unwrap_err().contains("404"));
        assert!(get("https://nobody.invalid/", 99).unwrap_err().contains("could not be reached"));
        assert!(get("https://expired.badssl.com/", 1 << 20).is_err(), "a bad certificate is refused");
    }
}

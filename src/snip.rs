//! Windows' own Snipping Tool: its hold on PrtSc, and removing it.

use crate::{com::Com, gfx::wide, reg};
use std::{ffi::c_void, ptr::{null, null_mut}, time::{Duration, Instant}};
use windows_sys::Win32::{
    Storage::Packaging::Appx::GetPackagesByPackageFamily,
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

const KEYBOARD: &str = r"Control Panel\Keyboard";
const HOLD: &str = "PrintScreenKeyForSnippingEnabled";
/// Snipping Tool on Windows 11, Snip & Sketch on Windows 10.
const FAMILY: &str = "Microsoft.ScreenSketch_8wekyb3d8bbwe";

/// Windows 11 can keep a plain PrtSc for its Snipping Tool. It then still lets
/// apps claim the key, but never tells them it was pressed. Turning that off is
/// the only way to receive it. True when something had to change.
pub fn take_prtsc() -> bool {
    reg::number(KEYBOARD, HOLD) != Some(0) && reg::set_number(KEYBOARD, HOLD, 0)
}

/// Back to what Windows does by itself.
pub fn give_prtsc_back() {
    reg::remove(KEYBOARD, HOLD);
}

/// The full name of the installed package, if there is one.
fn package(family: &str) -> Option<String> {
    let family = wide(family);
    let (mut count, mut len) = (0u32, 0u32);
    unsafe {
        GetPackagesByPackageFamily(family.as_ptr(), &mut count, null_mut(), &mut len, null_mut());
        if count == 0 {
            return None;
        }
        let mut names = vec![null_mut(); count as usize];
        let mut buf = vec![0u16; len as usize];
        if GetPackagesByPackageFamily(family.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, buf.as_mut_ptr()) != 0 {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0)?;
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

pub fn installed() -> bool {
    package(FAMILY).is_some()
}

/// Removes Snipping Tool for this user. Takes a few seconds, so call it off the
/// main thread. The Microsoft Store can bring it back.
pub fn remove() -> Result<(), String> {
    match package(FAMILY) {
        Some(p) => remove_package(&p),
        None => Ok(()),
    }
}

fn remove_package(full_name: &str) -> Result<(), String> {
    type Text = *mut c_void;
    let fail = |code: i32| format!("Windows reported error 0x{code:08X}");
    unsafe {
        // Looked up when needed, so everyday Snap never loads any of this.
        let lib = LoadLibraryW(wide("combase.dll").as_ptr());
        let find = |n: &std::ffi::CStr| GetProcAddress(lib, n.as_ptr().cast()).ok_or("This Windows version cannot do that.".to_string());
        let init: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(find(c"RoInitialize")?);
        let text: unsafe extern "system" fn(*const u16, u32, *mut Text) -> i32 = std::mem::transmute(find(c"WindowsCreateString")?);
        let free: unsafe extern "system" fn(Text) -> i32 = std::mem::transmute(find(c"WindowsDeleteString")?);
        let activate: unsafe extern "system" fn(Text, *mut *mut c_void) -> i32 = std::mem::transmute(find(c"RoActivateInstance")?);
        init(1);
        let make = |s: &str| {
            let (w, mut t) = (wide(s), null_mut());
            text(w.as_ptr(), w.len() as u32 - 1, &mut t);
            t
        };
        let (class, mut p) = (make("Windows.Management.Deployment.PackageManager"), null_mut());
        let r = activate(class, &mut p);
        free(class);
        let manager = Com::own(p).ok_or(fail(r))?;
        let manager = manager.cast(0x9A7D4B65_5E8F_4FC7_A2E5_7F6925CB8B53).ok_or("This Windows version cannot do that.")?;
        let remove: unsafe extern "system" fn(*mut c_void, Text, *mut *mut c_void) -> i32 = manager.method(8);
        let (name, mut p) = (make(full_name), null_mut());
        let r = remove(manager.ptr(), name, &mut p);
        free(name);
        let job = Com::own(p).ok_or(fail(r))?;
        // IAsyncInfo tells how the work is going.
        let info = job.cast(0x00000036_0000_0000_C000_000000000046).ok_or("Windows did not start the removal.")?;
        let status: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = info.method(7);
        let error: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = info.method(8);
        let began = Instant::now();
        loop {
            let mut s = 0;
            status(info.ptr(), &mut s);
            match s {
                0 if began.elapsed() < Duration::from_secs(90) => std::thread::sleep(Duration::from_millis(60)),
                0 => return Err("Windows is taking too long. It may still finish by itself.".into()),
                1 => return Ok(()),
                _ => {
                    let mut e = 0;
                    error(info.ptr(), &mut e);
                    return Err(fail(e));
                }
            }
        }
    }
}

pub fn open(link: &str) {
    unsafe { ShellExecuteW(null_mut(), null(), wide(link).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// Snipping Tool's page in the Microsoft Store.
pub fn open_store() {
    open("ms-windows-store://pdp/?ProductId=9MZ95KL8MR0L");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_found_by_family() {
        assert_eq!(package("Nobody.Nothing_8wekyb3d8bbwe"), None);
        // Part of every Windows 10 and 11.
        let p = package("Microsoft.Windows.ShellExperienceHost_cw5n1h2txyewy");
        assert!(p.is_some_and(|p| p.starts_with("Microsoft.Windows.ShellExperienceHost_")));
    }

    /// Goes all the way to Windows' package service with a name that cannot exist.
    #[test]
    fn a_failed_removal_is_reported() {
        for apartment in [0, 2] {
            let run = move || unsafe {
                windows_sys::Win32::System::Com::CoInitializeEx(null(), apartment);
                remove_package("Nobody.Nothing_1.0.0.0_x64__8wekyb3d8bbwe").unwrap_err()
            };
            let e = std::thread::spawn(run).join().unwrap();
            assert!(e.contains("0x80073CF1") || e.contains("0x80070490"), "{e}");
        }
    }
}

//! Where finished shots go: the clipboard and PNG files.

use crate::{config, gfx, pixels::{self, Image}};
use std::{io, path::{Path, PathBuf}, ptr::null_mut, time::Duration};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::{GlobalFree, HWND},
        Graphics::GdiPlus::*,
        Storage::FileSystem::MoveFileExW,
        System::{Com::CoTaskMemFree, DataExchange::*, Memory::*, SystemInformation::GetLocalTime},
        UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath},
    },
};

const CF_DIB: u32 = 8;
const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);

/// Copies the picture. Other apps can hold the clipboard for a moment, so it
/// keeps trying for a quarter of a second before giving up.
pub fn copy(owner: HWND, img: &Image) -> bool {
    if img.px.is_empty() {
        return false;
    }
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, pixels::dib_size(img));
        if mem.is_null() {
            return false;
        }
        let p = GlobalLock(mem);
        if p.is_null() {
            GlobalFree(mem);
            return false;
        }
        pixels::write_dib(img, std::slice::from_raw_parts_mut(p.cast(), pixels::dib_size(img)));
        GlobalUnlock(mem);
        for _ in 0..25 {
            if OpenClipboard(owner) != 0 {
                EmptyClipboard();
                let ok = !SetClipboardData(CF_DIB, mem).is_null();
                CloseClipboard();
                if !ok {
                    GlobalFree(mem);
                }
                return ok;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        GlobalFree(mem);
        false
    }
}

pub fn folder() -> PathBuf {
    let set = config::get().folder;
    if !set.is_empty() {
        return set.into();
    }
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) >= 0 && !p.is_null();
        let base = if ok {
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
        } else {
            std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Pictures")
        };
        CoTaskMemFree(p.cast());
        base.join("Screenshots")
    }
}

fn stamp() -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("Snap {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Writes a PNG with a new name. GDI+ must already be running.
pub fn save(img: &Image, dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    save_as(img, dir, &stamp())
}

fn save_as(img: &Image, dir: &Path, name: &str) -> io::Result<PathBuf> {
    // Written under a temporary name first, so a half-written PNG is never left behind.
    let id = format!("{:?}", std::thread::current().id()).replace(['(', ')'], "");
    let tmp = dir.join(format!(".snap-{}-{id}.tmp", std::process::id()));
    let status = unsafe {
        let mut b: *mut GpBitmap = null_mut();
        GdipCreateBitmapFromScan0(img.w, img.h, img.w * 4, 0x0002_2009, img.px.as_ptr().cast(), &mut b);
        let s = GdipSaveImageToFile(b.cast(), gfx::wide(&tmp.to_string_lossy()).as_ptr(), &PNG, std::ptr::null());
        GdipDisposeImage(b.cast());
        s
    };
    if status != 0 {
        let _ = std::fs::remove_file(&tmp);
        return Err(io::Error::other("the picture could not be written"));
    }
    for n in 1..1000 {
        let to = dir.join(if n == 1 { format!("{name}.png") } else { format!("{name} ({n}).png") });
        // No "replace" flag: an existing file makes this fail instead of being lost.
        let ok = unsafe { MoveFileExW(gfx::wide(&tmp.to_string_lossy()).as_ptr(), gfx::wide(&to.to_string_lossy()).as_ptr(), 0) };
        if ok != 0 {
            return Result::Ok(to);
        }
        if !to.exists() {
            break;
        }
    }
    let e = io::Error::last_os_error();
    let _ = std::fs::remove_file(&tmp);
    Err(e)
}

/// Keeps a picture of a screen for a person to look at.
#[cfg(test)]
pub fn look(img: &Image, name: &str) {
    gfx::start();
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/look");
    let to = d.join(format!("{name}.png"));
    let _ = std::fs::remove_file(&to);
    std::fs::rename(save(img, &d.join("new").join(name)).unwrap(), to).unwrap();
}

/// Reads a picture file back. Only the tests need it.
#[cfg(test)]
pub fn load(path: &Path) -> Option<Image> {
    gfx::start();
    unsafe {
        let mut b: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromFile(gfx::wide(&path.to_string_lossy()).as_ptr(), &mut b) != 0 {
            return None;
        }
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(b.cast(), &mut w);
        GdipGetImageHeight(b.cast(), &mut h);
        let mut img = Image::new(w as i32, h as i32);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                GdipBitmapGetPixel(b, x, y, &mut img.px[(y * w as i32 + x) as usize]);
            }
        }
        GdipDisposeImage(b.cast());
        Some(img)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Image {
        Image { w: 7, h: 5, px: (0..35u32).map(|i| 0xFF00_0000 | i * 463_121 & 0xFF_FFFF).collect() }
    }
    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-out").join(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn png_keeps_every_pixel_and_never_overwrites() {
        gfx::start();
        let d = dir("save").join("made ü here");
        std::fs::create_dir_all(&d).unwrap();
        let a = save_as(&sample(), &d, "same").unwrap();
        let b = save_as(&sample(), &d, "same").unwrap();
        assert_ne!(a, b);
        assert_eq!(load(&a).unwrap(), sample());
        assert_eq!(load(&b).unwrap(), sample());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "no temporary files left");
    }

    #[test]
    fn missing_folder_is_created_and_bad_folder_is_reported() {
        gfx::start();
        let d = dir("nested").join("a/b");
        assert!(save(&sample(), &d).unwrap().exists());
        let file = d.join("file");
        std::fs::write(&file, "x").unwrap();
        assert!(save(&sample(), &file).is_err());
    }
}

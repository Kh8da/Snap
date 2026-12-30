//! Settings, kept as `key=value` lines in `snap.ini` beside the program.

use std::{cell::RefCell, path::PathBuf};

pub const MOD_ALT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;
pub const VK_PRTSC: u32 = 0x2C;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

const KEYS: &[(u32, &str)] = &[
    (0x2C, "PrtSc"), (0x2D, "Insert"), (0x2E, "Delete"), (0x24, "Home"), (0x23, "End"),
    (0x21, "PageUp"), (0x22, "PageDown"), (0x91, "ScrollLock"), (0x13, "Pause"), (0x20, "Space"),
    (0x25, "Left"), (0x26, "Up"), (0x27, "Right"), (0x28, "Down"), (0xC0, "`"),
];

impl Hotkey {
    pub fn name(&self) -> String {
        let mut s = String::new();
        for (m, n) in [(MOD_WIN, "Win+"), (MOD_CTRL, "Ctrl+"), (MOD_ALT, "Alt+"), (MOD_SHIFT, "Shift+")] {
            if self.mods & m != 0 {
                s += n;
            }
        }
        match self.vk {
            v @ (0x30..=0x39 | 0x41..=0x5A) => s.push(v as u8 as char),
            v @ 0x70..=0x87 => s += &format!("F{}", v - 0x6F),
            v => match KEYS.iter().find(|k| k.0 == v) {
                Some(k) => s += k.1,
                None => s += &format!("Key{v}"),
            },
        }
        s
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (mut mods, mut vk) = (0, None);
        for part in text.split('+').map(str::trim) {
            match part {
                "Win" => mods |= MOD_WIN,
                "Ctrl" => mods |= MOD_CTRL,
                "Alt" => mods |= MOD_ALT,
                "Shift" => mods |= MOD_SHIFT,
                p => {
                    let b = p.as_bytes();
                    vk = if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
                        Some(b[0] as u32)
                    } else if let Some(k) = KEYS.iter().find(|k| k.1 == p) {
                        Some(k.0)
                    } else if let Some(n) = p.strip_prefix("Key").and_then(|n| n.parse().ok()) {
                        (1..255).contains(&n).then_some(n)
                    } else {
                        let n: u32 = p.strip_prefix('F')?.parse().ok()?;
                        (1..=24).contains(&n).then_some(n + 0x6F)
                    };
                    vk?;
                }
            }
        }
        Some(Self { mods, vk: vk? })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub full: bool,
    pub magnifier: bool,
    pub bar: bool,
    /// Save, Draw, Pin
    pub bar_items: [bool; 3],
    /// Arrow, Box, Pen, Text, Highlight, Blur
    pub tools: [bool; 6],
    pub auto_save: bool,
    /// Empty means Pictures\Screenshots.
    pub folder: String,
    /// Area, Monitor, Window, Last area
    pub keys: [Option<Hotkey>; 4],
    /// Snap turned off Windows' own use of PrtSc, and owes it back.
    pub prtsc_taken: bool,
    /// Look for new versions and move to them.
    pub updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        let k = |mods| Some(Hotkey { mods, vk: VK_PRTSC });
        Self {
            full: false,
            magnifier: true,
            bar: true,
            bar_items: [true; 3],
            tools: [true; 6],
            auto_save: false,
            folder: String::new(),
            keys: [k(0), k(MOD_CTRL), k(MOD_ALT), k(MOD_SHIFT)],
            prtsc_taken: false,
            updates: true,
        }
    }
}

const KEY_NAMES: [&str; 4] = ["key_area", "key_monitor", "key_window", "key_last"];

fn bits(v: &[bool]) -> String {
    v.iter().map(|b| if *b { '1' } else { '0' }).collect()
}

fn read_bits(s: &str, out: &mut [bool]) {
    if s.len() == out.len() && s.bytes().all(|b| b == b'0' || b == b'1') {
        out.iter_mut().zip(s.bytes()).for_each(|(o, b)| *o = b == b'1');
    }
}

const PLAIN: Option<Hotkey> = Some(Hotkey { mods: 0, vk: VK_PRTSC });
/// Opens Snap when Snipping Tool has PrtSc.
const SPARE: Option<Hotkey> = Some(Hotkey { mods: MOD_CTRL | MOD_SHIFT, vk: VK_PRTSC });

impl Config {
    /// True when a plain PrtSc opens Snap rather than Snipping Tool.
    pub fn owns_prtsc(&self) -> bool {
        self.keys.contains(&PLAIN)
    }
    pub fn set_prtsc(&mut self, on: bool) {
        if on {
            if !self.owns_prtsc() {
                self.keys[0] = PLAIN;
            }
            return;
        }
        let spare = if self.keys.contains(&SPARE) { None } else { SPARE };
        self.keys.iter_mut().filter(|k| **k == PLAIN).for_each(|k| *k = spare);
        self.prtsc_taken = true;
    }

    /// Anything missing or damaged keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.trim_start_matches('\u{feff}').split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            let flag = |o: &mut bool| read_bits(v, std::slice::from_mut(o));
            match k {
                "full" => flag(&mut c.full),
                "magnifier" => flag(&mut c.magnifier),
                "bar" => flag(&mut c.bar),
                "auto_save" => flag(&mut c.auto_save),
                "prtsc_taken" => flag(&mut c.prtsc_taken),
                "updates" => flag(&mut c.updates),
                "bar_items" => read_bits(v, &mut c.bar_items),
                "tools" => read_bits(v, &mut c.tools),
                "folder" => c.folder = v.into(),
                _ => {
                    if let Some(i) = KEY_NAMES.iter().position(|n| *n == k) {
                        if v == "none" {
                            c.keys[i] = None;
                        } else if let Some(h) = Hotkey::parse(v) {
                            c.keys[i] = Some(h);
                        }
                    }
                }
            }
        }
        c
    }

    pub fn text(&self) -> String {
        let mut s = format!(
            "full={}\r\nmagnifier={}\r\nbar={}\r\nbar_items={}\r\ntools={}\r\nauto_save={}\r\nfolder={}\r\nprtsc_taken={}\r\nupdates={}\r\n",
            self.full as u8, self.magnifier as u8, self.bar as u8, bits(&self.bar_items),
            bits(&self.tools), self.auto_save as u8, self.folder, self.prtsc_taken as u8, self.updates as u8
        );
        for (n, k) in KEY_NAMES.iter().zip(&self.keys) {
            s += &format!("{n}={}\r\n", k.map_or("none".into(), |k| k.name()));
        }
        s
    }
}

thread_local!(static CURRENT: RefCell<Config> = RefCell::new(Config::default()));

pub fn path() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name("snap.ini")
}

/// Returns false on the very first run.
pub fn load() -> bool {
    let bytes = std::fs::read(path());
    let known = bytes.is_ok();
    let c = Config::parse(&String::from_utf8_lossy(&bytes.unwrap_or_default()));
    CURRENT.with(|x| *x.borrow_mut() = c);
    known
}

pub fn get() -> Config {
    CURRENT.with(|x| x.borrow().clone())
}

/// Changes the settings and writes them, never leaving a half-written file.
pub fn update(f: impl FnOnce(&mut Config)) -> std::io::Result<()> {
    let mut c = get();
    f(&mut c);
    CURRENT.with(|x| *x.borrow_mut() = c.clone());
    let (to, tmp) = (path(), path().with_extension("tmp"));
    std::fs::write(&tmp, c.text())?;
    std::fs::rename(tmp, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let mut c = Config::default();
        c.full = true;
        c.bar_items = [true, false, true];
        c.tools[3] = false;
        c.prtsc_taken = true;
        c.updates = false;
        c.folder = r"D:\My shots = good\ü".into();
        c.keys = [Hotkey::parse("Win+Shift+S"), None, Hotkey::parse("Ctrl+F12"), Hotkey::parse("Alt+Key222")];
        assert_eq!(Config::parse(&c.text()), c);
    }

    #[test]
    fn damaged_settings_fall_back_to_defaults() {
        for t in ["", "\0\0\0", "full", "full=maybe\ntools=11\nkey_area=Banana\nbar_items=1x1", "=\n==\n"] {
            assert_eq!(Config::parse(t), Config::default(), "{t:?}");
        }
    }

    #[test]
    fn prtsc_can_go_to_windows_and_back() {
        let first = Config::default();
        let mut c = first.clone();
        c.set_prtsc(false);
        assert!(!c.owns_prtsc() && c.prtsc_taken);
        assert_eq!(c.keys[0].unwrap().name(), "Ctrl+Shift+PrtSc");
        assert_eq!(c.keys[1..], first.keys[1..], "the other shortcuts stay");
        c.set_prtsc(true);
        assert_eq!(c.keys, first.keys);
    }

    #[test]
    fn shortcut_names() {
        assert_eq!(Hotkey { mods: MOD_CTRL | MOD_SHIFT, vk: 0x2C }.name(), "Ctrl+Shift+PrtSc");
        for bad in ["", "Ctrl", "Ctrl+", "F0", "F25", "a", "Key0", "Key999"] {
            assert_eq!(Hotkey::parse(bad), None, "{bad}");
        }
    }
}

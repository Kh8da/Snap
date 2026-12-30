//! The settings window. Every change applies and is saved at once.

use crate::{
    app::{self, Action},
    card::{self, Card},
    com,
    config::{self, Config, Hotkey, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN, VK_PRTSC},
    float::{self, Float, Panel},
    geom::Rect,
    gfx::{self, Align, Canvas, Icon},
    output,
    setup,
    shapes::TOOLS,
    snip,
    ui::{self, Anim, Glow, Sheet, FAINT, HAIR, HOVER, SOFT, WHITE},
    update::{self, Stage},
    win,
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const WIDTH: f32 = 860.;
const HEIGHT: f32 = 694.;
const WM_REFRESH: u32 = WM_APP + 41;
const WM_REMOVED: u32 = WM_APP + 42;
const BAD: u32 = 0xFFFF_7A70;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Id {
    Key(usize),
    Mode(bool),
    Magnifier,
    Bar,
    BarItem(usize),
    Tool(usize),
    AutoSave,
    Folder,
    Startup,
    /// PrtSc opens Snap rather than Snipping Tool.
    PrtSc,
    Snipping,
    Updates,
    /// Look for a new version now, or move to the one that was found.
    Check,
    /// Opens a web page.
    Link(&'static str),
    Setup,
    Minimize,
    Close,
}

enum Look {
    Toggle(bool),
    /// Two choices side by side; true picks the second.
    Segment(bool),
    /// A picture of a button that can be shown or hidden.
    Tile(Icon, &'static str, bool),
    /// A shortcut, drawn as keycaps.
    Keys(String),
    /// Plain words in a button, and their colour.
    Words(String, u32),
    /// The same with a picture in front.
    Badge(Icon, &'static str),
    /// One of the window's own buttons.
    Corner(Icon),
}

/// How things stand with Snipping Tool.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Snip {
    Here,
    /// Asked to remove it, waiting for a second click.
    Sure,
    Leaving,
    Gone,
}

struct Item {
    r: Rect,
    id: Id,
    look: Look,
}

#[derive(Default)]
struct Layout {
    items: Vec<Item>,
    /// Section names.
    heads: Vec<(Rect, &'static str)>,
    cards: Vec<Rect>,
    labels: Vec<(Rect, &'static str)>,
    /// Hairlines between rows.
    lines: Vec<Rect>,
}

struct State {
    card: Card,
    /// Where everything is, worked out again whenever something changes.
    view: Layout,
    snip: Snip,
    /// False for a portable copy.
    installed: bool,
    hover: Option<Id>,
    glow: Glow,
    focus: Option<Id>,
    /// The shortcut waiting for a key press, and what to tell the user meanwhile.
    record: Option<usize>,
    hint: &'static str,
    /// Switches on their way from one side to the other.
    anims: Vec<(Id, Anim)>,
    /// The moment being drawn.
    now: f64,
}

thread_local!(static OPEN: Cell<HWND> = const { Cell::new(null_mut()) });

pub fn is_open() -> bool {
    !OPEN.get().is_null()
}

/// Draws the window again soon. Safe to call from anywhere.
pub fn refresh() {
    let h = OPEN.get();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_REFRESH, 0, 0) };
    }
}

pub fn show() {
    unsafe {
        if is_open() {
            ShowWindow(OPEN.get(), SW_RESTORE);
            SetForegroundWindow(OPEN.get());
            return;
        }
        update::forget();
        let card = Card::new(WIDTH, HEIGHT);
        let at = card.f.rect;
        let snip = if snip::installed() { Snip::Here } else { Snip::Gone };
        let s = State { card, view: Layout::default(), snip, installed: setup::is_installed_copy(), hover: None, glow: Glow::default(), focus: None, record: None, hint: "", anims: vec![], now: 0. };
        let h = win::create("SnapSettings", "Snap", proc_, card::EX_STYLE, card::STYLE, at, s);
        if h.is_null() {
            return;
        }
        OPEN.set(h);
        present(h);
        card::reveal(h);
    }
}

fn present(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    if s.card.f.is_stale() {
        s.view = s.layout(&config::get());
    }
    s.aim(ui::motion());
    s.step(ui::now());
    let more = s.glow.moving() || !s.anims.is_empty();
    if float::present(s, h, more) {
        unsafe { DestroyWindow(h) };
    }
}

impl Panel for State {
    fn float(&mut self) -> &mut Float {
        &mut self.card.f
    }

    fn paint(&self, s: &mut Sheet) {
        let area = s.area;
        s.draw(|c| self.contents(c, area));
    }
}

impl State {
    fn u(&self, v: f32) -> i32 {
        (v * self.card.k).round() as i32
    }

    fn layout(&self, c: &Config) -> Layout {
        let (u, k) = (|v| self.u(v), self.card.k);
        let row = u(46.);
        let mut o = Layout::default();
        let text = |s: &str| gfx::measure(s, 13. * k, false).0 as i32;
        // Two columns of cards; `start` opens a card and returns its first row.
        let start = |o: &mut Layout, x: i32, y: i32, name: &'static str, h: i32| {
            o.heads.push((Rect::xywh(x + u(4.), y, u(300.), u(20.)), name));
            o.cards.push(Rect::xywh(x, y + u(28.), u(392.), h));
            Rect::xywh(x + u(16.), y + u(28.), u(392. - 32.), row)
        };
        let next = |o: &mut Layout, r: Rect, h: i32| {
            o.lines.push(Rect::new(r.l, r.b, r.r, r.b + 1));
            Rect::xywh(r.l, r.b, r.w(), h)
        };
        let right = |r: Rect, w: i32, h: i32| Rect::xywh(r.r - w, r.t + (r.h() - h) / 2, w, h);
        let toggle = |o: &mut Layout, r: Rect, name: &'static str, id: Id, on: bool| {
            o.labels.push((r, name));
            o.items.push(Item { r: right(r, u(42.), u(24.)), id, look: Look::Toggle(on) });
        };
        let tiles = |o: &mut Layout, r: Rect, list: Vec<(Id, Icon, &'static str, bool)>| {
            let w = (r.w() + u(16.)) / 6;
            for (i, (id, icon, name, on)) in list.into_iter().enumerate() {
                let r = Rect::xywh(r.l - u(8.) + i as i32 * w, r.t + u(8.), w, r.h() - u(16.));
                o.items.push(Item { r, id, look: Look::Tile(icon, name, on) });
            }
        };
        let (left, second, top) = (u(28.), u(440.), u(66.));

        let mut r = start(&mut o, left, top, "Shortcuts", row * 4);
        let failed = app::failed_keys();
        for (i, name) in ["Area or window", "Whole monitor", "Active window", "Last area again"].into_iter().enumerate() {
            if i > 0 {
                r = next(&mut o, r, row);
            }
            o.labels.push((r, name));
            let look = if self.record == Some(i) {
                Look::Words(if self.hint.is_empty() { "Press the new keys" } else { self.hint }.into(), WHITE)
            } else {
                match c.keys[i] {
                    Some(k) if failed[i] => Look::Words(format!("{} is in use by another app", k.name()), BAD),
                    Some(k) => Look::Keys(k.name()),
                    None => Look::Words("Off".into(), SOFT),
                }
            };
            let w = match &look {
                Look::Keys(s) => ui::keycaps_width(s, k) + u(12.),
                Look::Words(s, _) => text(s) + u(24.),
                _ => 0,
            };
            // The button's padding hangs outside the text column, so edges line up.
            o.items.push(Item { r: right(r, w, u(34.)).shift(u(6.), 0), id: Id::Key(i), look });
        }

        let mut r = start(&mut o, left, top + u(28. + 22.) + row * 4, "Files", u(52.) * 3);
        // Slightly taller rows, so both columns end level.
        r.b = r.t + u(52.);
        toggle(&mut o, r, "Save every shot", Id::AutoSave, c.auto_save);
        r = next(&mut o, r, u(52.));
        o.labels.push((r, "Folder"));
        let mut path = output::folder().to_string_lossy().into_owned();
        while text(&path) > u(236.) && path.chars().count() > 8 {
            path = format!("…{}", path.chars().skip(4).collect::<String>());
        }
        let w = text(&path) + u(24.);
        o.items.push(Item { r: right(r, w, u(32.)).shift(u(4.), 0), id: Id::Folder, look: Look::Words(path, WHITE) });
        r = next(&mut o, r, u(52.));
        toggle(&mut o, r, "Start with Windows", Id::Startup, setup::starts_with_windows(&std::env::current_exe().unwrap_or_default()));

        let tall = u(76.);
        let mut r = start(&mut o, second, top, "Capture", row * 2);
        o.labels.push((r, "Mode"));
        let seg = right(r, u(152.), u(32.));
        o.items.push(Item { r: Rect::new(seg.l, seg.t, seg.l + seg.w() / 2, seg.b), id: Id::Mode(false), look: Look::Segment(c.full) });
        o.items.push(Item { r: Rect::new(seg.l + seg.w() / 2, seg.t, seg.r, seg.b), id: Id::Mode(true), look: Look::Segment(c.full) });
        r = next(&mut o, r, row);
        toggle(&mut o, r, "Magnifier", Id::Magnifier, c.magnifier);

        let y = top + u(28. + 22.) + row * 2;
        let mut r = start(&mut o, second, y, "After a shot", row + tall);
        toggle(&mut o, r, "Show the bar", Id::Bar, c.bar);
        r = next(&mut o, r, tall);
        let on = c.bar_items;
        tiles(&mut o, r, vec![
            (Id::BarItem(0), Icon::Save, "Save", on[0]),
            (Id::BarItem(1), Icon::Pen, "Draw", on[1]),
            (Id::BarItem(2), Icon::Pin, "Pin", on[2]),
        ]);

        let y = y + u(28. + 22.) + row + tall;
        let mut r = start(&mut o, second, y, "Drawing tools", tall);
        r.b = r.t + tall;
        tiles(&mut o, r, (0..6).map(|i| (Id::Tool(i), TOOLS[i].1, TOOLS[i].2, c.tools[i])).collect());

        // A row that ends in a button with words on it.
        let button = |o: &mut Layout, r: Rect, name: &'static str, id: Id, word: &str, color: u32| {
            o.labels.push((r, name));
            o.items.push(Item { r: right(r, text(word) + u(28.), u(32.)).shift(u(4.), 0), id, look: Look::Words(word.into(), color) });
        };
        let y = top + u(28. + 22. + 28. + 22.) + row * 4 + u(52.) * 3;
        let mut r = start(&mut o, left, y, "Snipping Tool", row * 2);
        toggle(&mut o, r, "Open Snap with PrtSc instead", Id::PrtSc, c.owns_prtsc());
        r = next(&mut o, r, row);
        let (name, word, color) = match self.snip {
            Snip::Here => ("Remove it from this PC", "Remove", WHITE),
            Snip::Sure => ("The Microsoft Store can bring it back", "Yes, remove it", BAD),
            Snip::Leaving => ("Remove it from this PC", "Removing…", SOFT),
            Snip::Gone => ("Not on this PC", "Get it back", WHITE),
        };
        button(&mut o, r, name, Id::Snipping, word, color);

        let mut r = start(&mut o, second, y, concat!("Snap ", env!("CARGO_PKG_VERSION")), row * 2);
        toggle(&mut o, r, "Update automatically", Id::Updates, c.updates);
        let (word, color) = match update::stage() {
            Stage::Idle => ("Check now".into(), WHITE),
            Stage::Checking => ("Checking…".into(), SOFT),
            Stage::Current => ("Up to date".into(), SOFT),
            Stage::Failed => ("Try again".into(), WHITE),
            Stage::Ready(v) => (format!("Get {v}"), WHITE),
        };
        // To the left of the switch.
        r.r -= u(42. + 18.);
        button(&mut o, r, "", Id::Check, &word, color);
        r.r += u(42. + 18.);
        r = next(&mut o, r, row);
        let word = if self.installed { "Uninstall" } else { "Install" };
        button(&mut o, r, "", Id::Setup, word, WHITE);
        r.r -= text(word) + u(28. + 10.);
        button(&mut o, r, "More", Id::Link(setup::SITE), "Source code", WHITE);

        // Who made it, along the bottom.
        let mut r = Rect::new(left + u(4.), u(HEIGHT - 52.), u(WIDTH - 28.), u(HEIGHT - 20.));
        o.heads.push((r, "Made by Kh8da"));
        let w = text("Donate") + u(28. + 21.);
        o.items.push(Item { r: right(r, w, u(32.)), id: Id::Link(setup::DONATE), look: Look::Badge(Icon::Heart, "Donate") });
        r.r -= w + u(14.);
        for (word, link) in [("GitHub", setup::MAKER), ("kh8da.com", setup::HOMEPAGE)] {
            button(&mut o, r, "", Id::Link(link), word, WHITE);
            r.r -= text(word) + u(28. + 10.);
        }
        for (i, (id, icon)) in [(Id::Close, Icon::Close), (Id::Minimize, Icon::Minimize)].into_iter().enumerate() {
            let x = u(WIDTH - 46. - 36. * i as f32);
            o.items.push(Item { r: Rect::xywh(x, u(14.), u(32.), u(32.)), id, look: Look::Corner(icon) });
        }
        o
    }

    fn at(&self, p: (i32, i32)) -> Option<Id> {
        self.view.items.iter().find(|i| i.r.has(p)).map(|i| i.id)
    }

    /// Sends the highlight to whatever is under the mouse.
    fn aim(&mut self, motion: bool) {
        let on = self.hover.and_then(|h| self.view.items.iter().find(|i| i.id == h)).map(|i| (i.r, !matches!(i.look, Look::Toggle(_) | Look::Segment(_))));
        self.glow.aim(on, 15. * self.card.k, motion);
    }

    /// Moves everything along and marks what has to be drawn again for it.
    fn step(&mut self, now: f64) {
        self.now = now;
        let items: Vec<Rect> = self.view.items.iter().map(|i| i.r).collect();
        self.card.f.touch(self.glow.step(now, &items));
        for (id, _) in &self.anims {
            let parts = self.view.items.iter().filter(|i| i.id == *id || *id == Id::Mode(false) && matches!(i.look, Look::Segment(_)));
            self.card.f.touch(parts.map(|i| i.r));
        }
        // One that has just arrived was marked too, to land exactly.
        self.anims.retain(|a| a.1.busy(now));
    }

    /// Where a switch is now, between 0 and 1.
    fn slide(&self, id: Id, on: bool) -> f32 {
        self.anims.iter().find(|a| a.0 == id).map_or(on as u8 as f32, |a| a.1.at(self.now))
    }

    fn contents(&self, c: &Canvas, area: Rect) {
        let (k, u, l) = (self.card.k, |v| self.u(v), &self.view);
        let seen = |r: &Rect| r.touches(&area);
        gfx::logo(c, Rect::xywh(u(28.), u(18.), u(26.), u(26.)));
        c.label("Settings", Rect::xywh(u(65.), u(18.), u(300.), u(26.)), 15.5 * k, true, WHITE, Align::Left);
        for (r, s) in l.heads.iter().filter(|h| seen(&h.0)) {
            c.label(s, *r, 13. * k, true, SOFT, Align::Left);
        }
        for r in l.cards.iter().filter(|r| seen(&r.grow(2))) {
            card::group(c, *r, k);
        }
        for r in l.lines.iter().filter(|r| seen(r)) {
            c.fill(*r, 0x12FF_FFFF);
        }
        for (r, s) in l.labels.iter().filter(|l| seen(&l.0)) {
            c.label(s, *r, 13.5 * k, false, WHITE, Align::Left);
        }
        self.glow.draw(c, self.card.bounds(), 9. * k);
        for i in &l.items {
            // The first half of a pair draws both.
            let all = if i.id == Id::Mode(false) { Rect { r: i.r.r + i.r.w(), ..i.r } } else { i.r };
            if !seen(&all.grow(u(5.))) {
                continue;
            }
            let hot = self.glow.level(i.r);
            let (r, mid) = (i.r, (i.r.t + i.r.b) / 2);
            match &i.look {
                Look::Toggle(on) => {
                    card::toggle(c, r, self.slide(i.id, *on), hot, k);
                }
                Look::Corner(icon) => card::corner_button(c, *icon, r, hot, k),
                Look::Segment(full) if i.id == Id::Mode(false) => {
                    c.round(all, 10. * k, 0xFF16_171A, 0);
                    c.round_edge(all, 10. * k, 0x0FFF_FFFF, 0x1CFF_FFFF);
                    let t = self.slide(Id::Mode(false), *full);
                    let a = Rect::new(r.l + u(3.), r.t + u(3.), r.r, r.b - u(3.));
                    let b = Rect::new(r.r, a.t, all.r - u(3.), a.b);
                    ui::tabs(c, [a, b], ["Simple", "Full"], (t, 0.), 7.5 * k, 12.5 * k, k);
                }
                Look::Segment(..) => {}
                Look::Tile(icon, name, on) => {
                    let x = (r.l + r.r) as f32 / 2.;
                    c.icon(*icon, x - 10.5 * k, r.t as f32 + 9. * k, 21. * k, if *on { WHITE } else { FAINT });
                    if !*on {
                        // Struck through: this button is hidden.
                        let y = r.t as f32 + 19.5 * k;
                        c.line(&[(x - 11. * k, y + 11. * k), (x + 11. * k, y - 11. * k)], 0xFF23_2428, 5. * k, false);
                        c.line(&[(x - 11. * k, y + 11. * k), (x + 11. * k, y - 11. * k)], 0x80FF_FFFF, 1.6 * k, false);
                    }
                    let t = Rect::new(r.l, r.b - u(22.), r.r, r.b - u(4.));
                    c.label(name, t, 11.5 * k, false, if *on { SOFT } else { FAINT }, Align::Center);
                }
                Look::Keys(s) => {
                    ui::keycaps(c, s, r.l + u(6.), mid, k, WHITE);
                }
                Look::Badge(icon, s) => {
                    c.round(r, 9. * k, 0x0DFF_FFFF, HAIR);
                    c.icon(*icon, r.l as f32 + 13. * k, mid as f32 - 8. * k, 16. * k, WHITE);
                    c.label(s, Rect { l: r.l + u(35.), ..r }, 13. * k, false, WHITE, Align::Left);
                }
                Look::Words(s, color) => {
                    let waiting = matches!(i.id, Id::Key(n) if self.record == Some(n));
                    if waiting {
                        c.round(r, 9. * k, HOVER, 0x99FF_FFFF);
                    } else if !matches!(i.id, Id::Key(_)) {
                        c.round(r, 9. * k, 0x0DFF_FFFF, HAIR);
                    }
                    c.label(s, r, 13. * k, false, *color, Align::Center);
                }
            }
            if self.focus == Some(i.id) {
                card::focus_ring(c, r, 9. * k, k);
            }
        }
    }

    /// A key press while recording. Returns true when recording is over.
    fn press(&mut self, vk: u32) -> bool {
        let Some(i) = self.record else { return true };
        if matches!(vk as u16, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_CAPITAL) {
            return false;
        }
        let mut mods = 0;
        for (m, keys) in [(MOD_SHIFT, [VK_SHIFT; 2]), (MOD_CTRL, [VK_CONTROL; 2]), (MOD_ALT, [VK_MENU; 2]), (MOD_WIN, [VK_LWIN, VK_RWIN])] {
            if keys.iter().any(|k| win::held(*k)) {
                mods |= m;
            }
        }
        let new = match vk as u16 {
            VK_ESCAPE if mods == 0 => {
                self.record = None;
                return true;
            }
            VK_BACK | VK_DELETE if mods == 0 => None,
            _ => {
                // A bare letter would stop working everywhere else.
                let alone = vk == VK_PRTSC || (0x70..=0x87).contains(&vk) || matches!(vk as u16, VK_PAUSE | VK_SCROLL | VK_INSERT);
                if !alone && mods & !MOD_SHIFT == 0 {
                    self.hint = "Add Ctrl, Alt or Win";
                    return false;
                }
                Some(Hotkey { mods, vk })
            }
        };
        self.record = None;
        app::saved_config(config::update(|c| {
            if new.is_some() {
                c.keys.iter_mut().filter(|k| **k == new).for_each(|k| *k = None);
            }
            c.keys[i] = new;
        }));
        true
    }
}

/// Starts a switch sliding from where it is now.
fn slide(h: HWND, id: Id, on: bool) {
    if !ui::motion() {
        return;
    }
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    let (now, from) = (ui::now(), s.slide(id, !on));
    s.anims.retain(|a| a.0 != id && a.1.busy(now));
    let mut a = Anim::gliding(from);
    a.go(on as u8 as f32, now, if id == Id::Mode(false) { 0.42 } else { 0.32 });
    s.anims.push((id, a));
}

fn use_(h: HWND, id: Id) {
    let c = config::get();
    let result = match id {
        Id::Key(i) => {
            // Snap's own shortcuts must not fire while one is being chosen.
            app::unregister_keys();
            if let Some(s) = unsafe { win::state::<State>(h) } {
                (s.record, s.hint) = (Some(i), "");
            }
            Ok(())
        }
        Id::Mode(full) => {
            if full != c.full {
                slide(h, Id::Mode(false), full);
            }
            config::update(|c| c.full = full)
        }
        Id::Magnifier => {
            slide(h, id, !c.magnifier);
            config::update(|c| c.magnifier ^= true)
        }
        Id::Bar => {
            slide(h, id, !c.bar);
            config::update(|c| c.bar ^= true)
        }
        Id::BarItem(i) => config::update(|c| c.bar_items[i] ^= true),
        Id::Tool(i) => config::update(|c| c.tools[i] ^= true),
        Id::AutoSave => {
            slide(h, id, !c.auto_save);
            config::update(|c| c.auto_save ^= true)
        }
        Id::Startup => {
            let me = std::env::current_exe().unwrap_or_default();
            let on = !setup::starts_with_windows(&me);
            if setup::set_start_with_windows(&me, on) {
                slide(h, id, on);
            } else {
                app::post(Action::Notify("Windows did not allow that change.".into()));
            }
            Ok(())
        }
        Id::Folder => match com::pick_folder(h, "Where should Snap save screenshots?") {
            Some(p) => config::update(|c| c.folder = p.to_string_lossy().into_owned()),
            None => Ok(()),
        },
        Id::PrtSc => {
            let on = !c.owns_prtsc();
            slide(h, id, on);
            let r = config::update(|c| c.set_prtsc(on));
            app::register_keys();
            r
        }
        Id::Snipping => {
            snipping(h);
            Ok(())
        }
        Id::Updates => {
            slide(h, id, !c.updates);
            let r = config::update(|c| c.updates ^= true);
            update::schedule(3);
            r
        }
        Id::Check => {
            match update::stage() {
                Stage::Ready(_) => update::apply(true),
                _ => update::look(true),
            }
            Ok(())
        }
        Id::Link(to) => {
            snip::open(to);
            Ok(())
        }
        Id::Setup => {
            let arg = if setup::is_installed_copy() { "--uninstall" } else { "--setup" };
            let me = std::env::current_exe().unwrap_or_default();
            unsafe { AllowSetForegroundWindow(u32::MAX) };
            if std::process::Command::new(me).arg(arg).spawn().is_err() {
                app::post(Action::Notify("That could not be started.".into()));
            }
            Ok(())
        }
        Id::Minimize => {
            unsafe { ShowWindow(h, SW_MINIMIZE) };
            Ok(())
        }
        Id::Close => {
            if let Some(s) = unsafe { win::state::<State>(h) } {
                s.card.f.leave();
            }
            Ok(())
        }
    };
    app::saved_config(result);
    refresh();
}

/// Removing takes two clicks and happens on another thread.
fn snipping(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    match s.snip {
        Snip::Here => s.snip = Snip::Sure,
        Snip::Sure => {
            s.snip = Snip::Leaving;
            let main = h as usize;
            std::thread::spawn(move || {
                let r = Box::into_raw(Box::new(snip::remove()));
                unsafe { PostMessageW(main as HWND, WM_REMOVED, 0, r as LPARAM) };
            });
        }
        Snip::Leaving => {}
        Snip::Gone => snip::open_store(),
    }
}

fn stop_recording(h: HWND) {
    if let Some(s) = unsafe { win::state::<State>(h) } {
        if s.record.take().is_some() {
            app::register_keys();
            refresh();
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = win::state::<State>(h) else {
        return DefWindowProcW(h, msg, w, l);
    };
    let me: *const State = s;
    if let Some(r) = s.card.handle(h, msg, l, |_, p| (*me).at(p).is_some()) {
        if msg == WM_EXITSIZEMOVE || msg == WM_DPICHANGED {
            present(h);
        }
        return r;
    }
    let recording = s.record.is_some();
    match msg {
        win::WM_FRAME => {
            s.card.f.frame();
            present(h);
        }
        WM_REFRESH => {
            s.card.f.stale();
            present(h);
        }
        WM_REMOVED => {
            let r = *Box::from_raw(l as *mut Result<(), String>);
            s.snip = if snip::installed() { Snip::Here } else { Snip::Gone };
            if let Err(e) = r {
                app::post(Action::Notify(format!("Snipping Tool could not be removed. {e}.")));
            }
            refresh();
        }
        // Coming back from the Store or from being minimized.
        WM_SIZE => refresh(),
        WM_CLOSE => {
            s.card.f.leave();
            present(h);
        }
        WM_SETCURSOR if l as u16 as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(null_mut(), if s.hover.is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_MOUSEMOVE => {
            let hover = s.at(s.card.f.local(l));
            win::watch_leave(h);
            if hover != s.hover {
                s.hover = hover;
                s.card.f.ask(h);
            }
        }
        WM_MOUSELEAVE => {
            s.hover = None;
            s.card.f.ask(h);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            s.focus = None;
            let id = s.at(s.card.f.local(l));
            if s.snip == Snip::Sure && id != Some(Id::Snipping) {
                s.snip = Snip::Here;
            }
            stop_recording(h);
            if let Some(id) = id {
                use_(h, id);
            }
            refresh();
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if recording => {
            if s.press(w as u32) {
                app::register_keys();
            }
            refresh();
        }
        // Windows only reports PrtSc when it is let go.
        WM_KEYUP | WM_SYSKEYUP if recording => {
            if w == VK_SNAPSHOT as usize && s.press(w as u32) {
                app::register_keys();
            }
            refresh();
        }
        WM_SYSCHAR if recording => {}
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => {
                s.card.f.leave();
                present(h);
            }
            VK_TAB => {
                let ids: Vec<Id> = s.view.items.iter().map(|i| i.id).collect();
                s.focus = win::next_focus(&ids, s.focus);
                refresh();
            }
            VK_SPACE | VK_RETURN => {
                if let Some(id) = s.focus {
                    use_(h, id);
                }
            }
            _ => {}
        },
        WM_ACTIVATE => {
            if w as u16 as u32 == WA_INACTIVE {
                stop_recording(h);
            } else if matches!(s.snip, Snip::Here | Snip::Gone) {
                s.snip = if snip::installed() { Snip::Here } else { Snip::Gone };
                refresh();
            }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            OPEN.set(null_mut());
            app::register_keys();
            app::post(Action::Closed);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks() {
        for k in [1.0f32, 1.5] {
            let mut c = Config::default();
            c.tools[3] = false;
            c.auto_save = true;
            c.folder = r"C:\Users\You\Pictures\Screenshots".into();
            let _ = config::update(|x| *x = c.clone());
            let (w, h) = ((WIDTH * k) as i32, (HEIGHT * k) as i32);
            let card = Card::at(Rect::xywh(0, 0, w, h), k, (WIDTH, HEIGHT));
            let mut s = State {
                card, view: Layout::default(), snip: Snip::Here, installed: true, hover: Some(Id::Key(3)), glow: Glow::default(), focus: None, record: Some(1), hint: "", anims: vec![], now: 0.,
            };
            for (n, stage) in [Stage::Checking, Stage::Current, Stage::Failed, Stage::Ready("10.20.30".into()), Stage::Idle].into_iter().enumerate() {
                update::set(stage);
                s.view = s.layout(&c);
                let l = &s.view;
                for i in &l.items {
                    assert_eq!(i.r.and(&Rect::new(0, 0, w, h)), i.r, "{:?} fits", i.id);
                    let apart = l.items.iter().filter(|o| o.id != i.id && o.r.touches(&i.r)).count();
                    assert_eq!(apart, 0, "{:?} overlaps nothing", i.id);
                }
                let (label, _) = l.labels.iter().find(|l| l.1 == "Update automatically").unwrap();
                let check = l.items.iter().find(|i| i.id == Id::Check).unwrap();
                let end = label.l + gfx::measure("Update automatically", 13.5 * k, false).0 as i32;
                assert!(end + (10. * k) as i32 <= check.r.l, "the words and the button stay apart");
                let mut img = float::picture(&mut s).img;
                img.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
                output::look(&img, &format!("settings-update-{n}-{k}"));
                s.card.f.stale();
            }
            let l = &s.view;
            let low = l.cards.iter().map(|c| c.b).max().unwrap();
            assert!(low <= h - (20. * k) as i32, "cards end at {low} of {h}");
            s.aim(false);
            let mut img = float::picture(&mut s).img;
            // The highlight and the switches move on, near and far.
            let (mut now, mut spent, mut n) = (ui::now(), 0., 0.);
            for to in [Id::Key(2), Id::Magnifier, Id::Tool(0), Id::Tool(1), Id::Mode(true), Id::Close] {
                s.hover = Some(to);
                s.aim(true);
                let mut a = Anim::gliding(0.);
                a.go(1., now, 0.03);
                s.anims = vec![(Id::Mode(false), a), (Id::Bar, a)];
                for _ in 0..12 {
                    now += 0.004;
                    let from = std::time::Instant::now();
                    s.step(now);
                    float::picture(&mut s);
                    (spent, n) = (spent + from.elapsed().as_secs_f64() * 1000., n + 1.);
                    float::same_as_whole(&mut s);
                }
            }
            println!("settings at {k}: {:.2} ms a frame", spent / n);
            img.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
            output::look(&img, &format!("settings-{k}"));
        }
    }
}

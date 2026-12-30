//! The installer and uninstaller windows.

use crate::{
    card::{self, Card},
    com,
    float::{self, Float, Panel},
    geom::Rect,
    gfx::{self, Align, Canvas, Icon},
    pixels::Image,
    setup::{self, Plan},
    snip,
    ui::{self, Anim, Glow, Sheet, Spring, SOFT, WHITE},
    win,
};
use std::{path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const CLASS: &str = "SnapWizard";
const WM_STEP: u32 = WM_APP + 1;
const WM_ENDED: u32 = WM_APP + 2;
const WM_PICK: u32 = WM_APP + 3;
const WIDTH: f32 = 440.;
const ROW: f32 = 62.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Id {
    Row(usize),
    Folder,
    Go,
    Second,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Choose,
    Work,
    Done,
    Failed,
}

struct Row {
    name: &'static str,
    about: &'static str,
    on: bool,
    /// False when there is nothing to choose.
    live: bool,
    anim: Anim,
    /// Where its switch was last drawn.
    drawn: f32,
}

type Outcome = Result<Option<String>, String>;

struct State {
    card: Card,
    /// The folder being cleaned, when removing Snap.
    from: Option<PathBuf>,
    update: bool,
    plan: Plan,
    rows: Vec<Row>,
    page: Page,
    /// Fades the page's contents in, over what was there before.
    enter: Anim,
    old: Option<Image>,
    hover: Option<Id>,
    glow: Glow,
    down: Option<Id>,
    focus: Option<Id>,
    step: String,
    progress: Anim,
    /// How it ended, kept until the bar has filled up.
    outcome: Option<Outcome>,
    note: String,
    /// The logo's two corners, drifting apart and snapping together.
    gap: Spring,
    since: f64,
    last: f64,
    motion: bool,
}

fn rows_for(from: bool, plan: &Plan) -> Vec<Row> {
    let row = |name, about, on, live| Row { name, about, on, live, anim: Anim::gliding(on as u8 as f32), drawn: on as u8 as f32 };
    let snip = snip::installed();
    if from {
        let mut v = vec![row("Keep my settings", "Handy if you might come back", false, true)];
        if !snip {
            v.push(row("Get Snipping Tool back", "Opens its page in the Microsoft Store", false, true));
        }
        return v;
    }
    vec![
        row("Start with Windows", "So your shortcuts always work", plan.startup, true),
        row("Replace Snipping Tool", "PrtSc opens Snap instead", plan.prtsc, true),
        if snip {
            row("Remove Snipping Tool", "The Microsoft Store can bring it back", plan.remove_snip, true)
        } else {
            row("Remove Snipping Tool", "It is not on this PC", false, false)
        },
    ]
}

fn height(rows: usize, from: bool) -> f32 {
    228. + rows as f32 * ROW + if from { 24. } else { 54. } + 46. + 28.
}

/// Shows the window and runs until it is closed. `from` is the folder to clean
/// when removing Snap.
pub fn run(from: Option<PathBuf>) {
    unsafe {
        let open = FindWindowW(gfx::wide(CLASS).as_ptr(), null());
        if !open.is_null() {
            SetForegroundWindow(open);
            return;
        }
        let plan = Plan::suggest();
        let rows = rows_for(from.is_some(), &plan);
        let c = Card::new(WIDTH, height(rows.len(), from.is_some()));
        let at = c.f.rect;
        let s = State::new(c, from, setup::home().is_some(), plan, rows);
        let title = if s.from.is_some() { "Remove Snap" } else { "Install Snap" };
        let h = win::create(CLASS, title, proc_, card::EX_STYLE, card::STYLE, at, s);
        if h.is_null() {
            return;
        }
        present(h);
        card::reveal(h);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

impl State {
    fn new(card: Card, from: Option<PathBuf>, update: bool, plan: Plan, rows: Vec<Row>) -> Self {
        let (now, motion) = (ui::now(), ui::motion());
        Self {
            card, from, update, plan, rows, motion,
            page: Page::Choose, enter: Anim::still(1.), old: None, hover: None, glow: Glow::default(), down: None, focus: None,
            step: String::new(), progress: Anim::still(0.), outcome: None, note: String::new(),
            gap: Spring { x: if motion { 46. } else { 0. }, v: 0. }, since: now, last: now,
        }
    }

    fn u(&self, v: f32) -> i32 {
        (v * self.card.k).round() as i32
    }

    /// Everything that can be clicked, in the order Tab visits it.
    fn items(&self) -> Vec<(Rect, Id)> {
        let u = |v| self.u(v);
        let (w, h) = (self.card.bounds().r, self.card.bounds().b);
        let mut o = vec![];
        let low = |n: f32| Rect::xywh(u(28.), h - u(28. + 46. * n + 10. * (n - 1.)), w - u(56.), u(46.));
        match self.page {
            Page::Choose => {
                for (i, r) in self.rows.iter().enumerate() {
                    if r.live {
                        o.push((Rect::xywh(u(28.), u(228. + ROW * i as f32), w - u(56.), u(ROW)), Id::Row(i)));
                    }
                }
                if self.from.is_none() {
                    let tw = gfx::measure(&self.where_(), 12. * self.card.k, false).0 as i32 + u(24.);
                    let y = u(228. + ROW * self.rows.len() as f32 + 13.);
                    o.push((Rect::xywh((w - tw) / 2, y, tw, u(28.)), Id::Folder));
                }
                o.push((low(1.), Id::Go));
            }
            Page::Work => return o,
            Page::Done if self.from.is_none() => o.extend([(low(2.), Id::Go), (low(1.), Id::Second)]),
            Page::Done | Page::Failed => o.push((low(1.), Id::Go)),
        }
        o.push((Rect::xywh(w - u(44.), u(12.), u(32.), u(32.)), Id::Close));
        o
    }

    fn at(&self, p: (i32, i32)) -> Option<Id> {
        self.items().iter().find(|i| i.0.has(p)).map(|i| i.1)
    }

    fn where_(&self) -> String {
        let mut p = self.plan.dir.display().to_string();
        while gfx::measure(&p, 12. * self.card.k, false).0 > 250. * self.card.k && p.chars().count() > 8 {
            p = format!("…{}", p.chars().skip(4).collect::<String>());
        }
        format!("{p}   Change")
    }

    fn go_to(&mut self, p: Page) {
        // What is on the card now fades away as the new page arrives.
        self.old = self.motion.then(|| self.layer());
        self.page = p;
        self.card.f.stale();
        self.enter = if self.motion { Anim::play(0., 1., ui::now(), 0.34) } else { Anim::still(1.) };
        (self.hover, self.down, self.focus) = (None, None, None);
        if p == Page::Work {
            self.since = ui::now();
        }
    }

    fn logo_y(&self, p: Page) -> f32 {
        let h = self.card.bounds().b as f32 / self.card.k;
        if p == Page::Choose { 84. } else { h * 0.5 - 92. }
    }

    fn set_row(&mut self, i: usize, on: bool) {
        let r = &mut self.rows[i];
        if r.on != on {
            r.on = on;
            r.anim.go(on as u8 as f32, ui::now(), if self.motion { 0.32 } else { 0. });
        }
    }

    /// Moves the logo along and moves on when the work is over.
    fn tick(&mut self) {
        let now = ui::now();
        let dt = (now - self.last).clamp(0., 0.05) as f32;
        self.last = now;
        let to = if self.page == Page::Work && self.motion {
            // Breathes while busy.
            let t = (now - self.since) as f32;
            20. - 20. * (t * 5.2).cos()
        } else {
            0.
        };
        if self.motion {
            self.gap.step(to, dt, 0.36, if self.page == Page::Work { 1. } else { 0.5 });
        }
        if self.page == Page::Work && self.outcome.is_some() && !self.progress.busy(now) {
            match self.outcome.take().unwrap() {
                Ok(note) => {
                    self.note = note.unwrap_or_default();
                    self.go_to(Page::Done);
                }
                Err(e) => {
                    self.note = e;
                    self.go_to(Page::Failed);
                }
            }
        }
        // While one page turns into another, everything changes.
        if self.old.is_some() {
            self.card.f.stale();
        }
        if !self.enter.busy(now) {
            self.old = None;
        }
    }

    /// Marks what has to be drawn again since the last frame.
    fn mark(&mut self, gap: f32) {
        let (now, b) = (ui::now(), self.card.bounds());
        let items: Vec<Rect> = self.items().iter().map(|i| i.0).collect();
        let mut parts = self.glow.step(now, &items);
        if gap != self.gap.x {
            parts.push(self.logo_at(self.logo_y(self.page)).grow(self.u(32.)));
        }
        if self.page == Page::Work {
            parts.push(self.bar().grow(1));
        }
        for i in 0..self.rows.len() {
            let (at, list) = (self.rows[i].anim.at(now), self.u(228. + ROW * i as f32));
            if at != self.rows[i].drawn {
                self.rows[i].drawn = at;
                parts.push(Rect::new(0, list, b.r, list + self.u(ROW)));
            }
        }
        self.card.f.touch(parts);
    }

    fn logo_at(&self, y: f32) -> Rect {
        let n = self.u(84.);
        Rect::xywh((self.card.bounds().r - n) / 2, self.u(y) - n / 2, n, n)
    }

    /// The track of the progress bar.
    fn bar(&self) -> Rect {
        Rect::xywh((self.card.bounds().r - self.u(200.)) / 2, self.u(self.logo_y(Page::Work) + 142.), self.u(200.), self.u(4.))
    }

    fn moving(&self) -> bool {
        let now = ui::now();
        self.page == Page::Work && self.motion
            || self.page == Page::Work && (self.outcome.is_some() || self.progress.busy(now))
            || self.enter.busy(now)
            || self.motion && !self.gap.resting(0.)
            || self.rows.iter().any(|r| r.anim.busy(now))
            || self.glow.moving()
    }

    /// The page's contents on a clear sheet, without the logo.
    fn layer(&self) -> Image {
        let b = self.card.bounds();
        let mut img = Image { w: b.r, h: b.b, px: vec![0; (b.r * b.b) as usize] };
        let c = Canvas::new(&mut img.px, b.r, b.b, true);
        self.contents(&c);
        drop(c);
        img
    }

    fn contents(&self, c: &Canvas) {
        let (k, u, b) = (self.card.k, |v| self.u(v), self.card.bounds());
        let line = |s: &str, y: f32, size: f32, bold: bool, color: u32| {
            c.label(s, Rect::xywh(0, u(y), b.r, u(size * 1.5)), size * k, bold, color, Align::Center);
        };
        let paragraph = |s: &str, y: f32| {
            for (i, l) in gfx::wrap(s, 13. * k, 340. * k).iter().enumerate() {
                line(l, y + 20. * i as f32, 13., false, SOFT);
            }
        };
        let removing = self.from.is_some();
        let below = self.logo_y(self.page) + 66.;
        let now = ui::now();
        match self.page {
            Page::Choose => {
                let (title, about) = match (removing, self.update) {
                    (true, _) => ("Remove Snap?", "Your screenshots stay where they are"),
                    (_, true) => ("Update Snap", concat!("To version ", env!("CARGO_PKG_VERSION"))),
                    _ => ("Snap", "Screenshots, the moment you press the key"),
                };
                line(title, 143., 27., true, WHITE);
                line(about, 185., 13.5, false, SOFT);
                let list = Rect::xywh(u(28.), u(228.), b.r - u(56.), u(ROW * self.rows.len() as f32));
                card::group(c, list, k);
                for (i, r) in self.rows.iter().enumerate() {
                    let y = 228. + ROW * i as f32;
                    if i > 0 {
                        c.fill(Rect::xywh(u(44.), u(y), b.r - u(88.), 1), 0x12FF_FFFF);
                    }
                    let (x, w) = (u(44.), u(280.));
                    c.label(r.name, Rect::xywh(x, u(y + 11.), w, u(21.)), 13.5 * k, false, if r.live { WHITE } else { SOFT }, Align::Left);
                    c.label(r.about, Rect::xywh(x, u(y + 31.), w, u(19.)), 12. * k, false, 0x94FF_FFFF, Align::Left);
                    if r.live {
                        let t = Rect::xywh(b.r - u(44. + 42.), u(y + (ROW - 24.) / 2.), u(42.), u(24.));
                        let row = Rect::xywh(u(28.), u(y), b.r - u(56.), u(ROW));
                        card::toggle(c, t, r.drawn, self.glow.level(row), k);
                    }
                }
            }
            Page::Work => {
                line(if removing { "Removing Snap" } else if self.update { "Updating Snap" } else { "Installing Snap" }, below, 21., true, WHITE);
                line(&self.step, below + 36., 13., false, SOFT);
                let bar = self.bar();
                c.round(bar, 2. * k, 0x24FF_FFFF, 0);
                let full = Rect { r: bar.l + (bar.w() as f32 * self.progress.at(now)) as i32, ..bar };
                if full.w() >= u(4.) {
                    c.round(full, 2. * k, WHITE, 0);
                }
            }
            Page::Done if removing => {
                line("Snap is removed", below, 21., true, WHITE);
                paragraph("Thanks for giving it a try.", below + 38.);
            }
            Page::Done => {
                line("Snap is ready", below, 21., true, WHITE);
                let cfg = setup::settings_for(&self.plan.dir);
                if let Some(key) = cfg.keys[0].map(|k| k.name()) {
                    // "Press [PrtSc] to take a shot", centred as one line.
                    let (a, z, size) = ("Press", "to take your first shot", 13. * k);
                    let (wa, wz) = (gfx::measure(a, size, false).0 as i32, gfx::measure(z, size, false).0 as i32);
                    let wk = ui::keycaps_width(&key, k);
                    let mut x = (b.r - wa - wz - wk - u(16.)) / 2;
                    let y = u(below + 50.);
                    let row = |x: i32, w: i32| Rect::xywh(x, y - u(12.), w + u(4.), u(24.));
                    c.label(a, row(x, wa), size, false, SOFT, Align::Left);
                    x += wa + u(8.);
                    ui::keycaps(c, &key, x, y, k, WHITE);
                    x += wk + u(8.);
                    c.label(z, row(x, wz), size, false, SOFT, Align::Left);
                }
                paragraph(&self.note, below + 76.);
            }
            Page::Failed => {
                line("That did not work", below, 21., true, WHITE);
                paragraph(&self.note, below + 38.);
            }
        }
        self.glow.draw(c, b, 9. * k);
        for (r, id) in self.items() {
            let (hot, down) = (self.glow.level(r), self.down == Some(id));
            match id {
                Id::Row(_) => {}
                Id::Folder => {
                    c.label(&self.where_(), r, 12. * k, false, ui::mix(0x94FF_FFFF, 0xFFFF_FFFF, hot), Align::Center);
                }
                Id::Go => {
                    let text = match self.page {
                        Page::Choose if removing => "Remove Snap",
                        Page::Choose if self.update => "Update",
                        Page::Choose => "Install",
                        Page::Failed => "Back",
                        _ => "Done",
                    };
                    card::big_button(c, text, r, true, hot, down, k);
                }
                Id::Second => card::big_button(c, "Open settings", r, false, hot, down, k),
                Id::Close => card::corner_button(c, Icon::Close, r, hot, k),
            }
            if self.focus == Some(id) {
                let (r, round) = if let Id::Row(_) = id { (r.grow(-self.u(5.)), 9. * k) } else { (r, 12. * k) };
                card::focus_ring(c, r, round, k);
            }
        }
    }
}

impl Panel for State {
    fn float(&mut self) -> &mut Float {
        &mut self.card.f
    }

    fn paint(&self, s: &mut Sheet) {
        let (t, k) = (self.enter.at(ui::now()), self.card.k);
        let mut y = self.logo_y(self.page);
        if let Some(old) = &self.old {
            let drift = |v: f32| (v * 10. * k).round() as i32;
            // Gone by the halfway point, so the two never tangle.
            s.lay(old, drift(-t), (1. - t * 2.).max(0.));
            if t > 0.5 {
                s.lay(&self.layer(), drift(1. - t), t * 2. - 1.);
            }
            // The logo travels between the first page and the next.
            let from = match self.page {
                Page::Work => self.logo_y(Page::Choose),
                Page::Choose => self.logo_y(Page::Work),
                _ => y,
            };
            y = from + (y - from) * t;
        } else {
            s.draw(|c| self.contents(c));
        }
        let r = self.logo_at(y);
        s.draw(|c| {
            for (g, a) in [(15., 0x0Bu32), (9., 0x10), (4., 0x1A)] {
                c.round(r.grow((g * k) as i32).shift(0, (5. * k) as i32), (22. + g) * k, a << 24, 0);
            }
            gfx::logo_open(c, r, self.gap.x);
        });
    }
}

fn present(h: HWND) {
    let Some(s) = (unsafe { win::state::<State>(h) }) else { return };
    let gap = s.gap.x;
    s.tick();
    let on = s.hover.and_then(|h| s.items().into_iter().find(|i| i.1 == h));
    s.glow.aim(on.map(|(r, id)| (r, matches!(id, Id::Folder | Id::Close))), 15. * s.card.k, s.motion);
    s.mark(gap);
    let more = s.moving();
    if float::present(s, h, more) {
        unsafe { DestroyWindow(h) };
    }
}

fn begin(h: HWND, s: &mut State) {
    s.go_to(Page::Work);
    s.progress = Anim::still(0.);
    s.outcome = None;
    let on: Vec<bool> = s.rows.iter().map(|r| r.on).collect();
    if s.from.is_none() {
        (s.plan.startup, s.plan.prtsc, s.plan.remove_snip) = (on[0], on[1], on[2]);
    }
    let (plan, from, main) = (s.plan.clone(), s.from.clone(), h as usize);
    std::thread::spawn(move || unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(null(), 2);
        let say = |t: f32, what: &str| {
            PostMessageW(main as HWND, WM_STEP, (t * 1000.) as usize, Box::into_raw(Box::new(what.to_string())) as LPARAM);
        };
        let r: Outcome = match from {
            Some(d) => setup::uninstall(&d, on[0], say).map(|_| {
                if on.get(1) == Some(&true) {
                    snip::open_store();
                }
                None
            }),
            None => setup::install(&plan, say),
        };
        PostMessageW(main as HWND, WM_ENDED, 0, Box::into_raw(Box::new(r)) as LPARAM);
    });
}

fn press(h: HWND, s: &mut State, id: Id) {
    match (id, s.page) {
        (Id::Row(i), _) => {
            let on = !s.rows[i].on;
            s.set_row(i, on);
            // Without Snipping Tool, PrtSc should not be left doing nothing.
            match (s.from.is_none(), i, on) {
                (true, 2, true) => s.set_row(1, true),
                (true, 1, false) => s.set_row(2, false),
                _ => {}
            }
        }
        // Opened from a message of its own, because this window lives on meanwhile.
        (Id::Folder, _) => unsafe {
            PostMessageW(h, WM_PICK, 0, 0);
        },
        (Id::Go, Page::Choose) => begin(h, s),
        (Id::Go, Page::Failed) => s.go_to(Page::Choose),
        (Id::Second, _) => {
            setup::open_settings();
            s.card.f.leave();
        }
        _ => s.card.f.leave(),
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
    match msg {
        win::WM_FRAME => {
            s.card.f.frame();
            present(h);
            return 0;
        }
        WM_PICK => {
            let picked = com::pick_folder(h, "Where should Snap live?");
            // It may have been closed while the folder window was open.
            if let (Some(p), Some(s)) = (picked, win::state::<State>(h)) {
                s.plan.dir = setup::dir_in(p);
                s.card.f.stale();
                present(h);
            }
            return 0;
        }
        WM_SIZE => {}
        WM_STEP => {
            s.step = *Box::from_raw(l as *mut String);
            s.progress.go(w as f32 / 1000., ui::now(), 0.45);
        }
        WM_ENDED => {
            s.outcome = Some(*Box::from_raw(l as *mut Outcome));
            s.progress.go(1., ui::now(), 0.4);
        }
        WM_MOUSEMOVE => {
            let on = s.at(s.card.f.local(l));
            win::watch_leave(h);
            if on != s.hover {
                s.hover = on;
                s.card.f.ask(h);
            }
            return 0;
        }
        WM_MOUSELEAVE => (s.hover, s.down) = (None, None),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            s.focus = None;
            s.down = s.at(s.card.f.local(l));
        }
        WM_LBUTTONUP => {
            let on = s.at(s.card.f.local(l));
            if let Some(id) = s.down.take().filter(|d| on == Some(*d)) {
                press(h, s, id);
            }
        }
        // Holding a key down counts once.
        WM_KEYDOWN if l & (1 << 30) != 0 && w as u16 != VK_TAB => return 0,
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE if s.page != Page::Work => s.card.f.leave(),
            VK_TAB => {
                let ids: Vec<Id> = s.items().iter().map(|i| i.1).collect();
                s.focus = win::next_focus(&ids, s.focus);
            }
            VK_SPACE => {
                if let Some(id) = s.focus {
                    press(h, s, id);
                }
            }
            VK_RETURN if s.page != Page::Work => press(h, s, s.focus.unwrap_or(Id::Go)),
            _ => return 0,
        },
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), if s.hover.is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_CLOSE => {
            // Half an installation helps nobody, so this waits until it is over.
            if s.page != Page::Work {
                s.card.f.leave();
            }
        }
        WM_NCDESTROY => {
            drop(win::take::<State>(h));
            PostQuitMessage(0);
            return 0;
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    s.card.f.stale();
    present(h);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(k: f32, from: Option<PathBuf>, page: Page, note: &str) -> Image {
        let plan = Plan { dir: r"C:\Users\You\AppData\Local\Programs\Snap".into(), startup: true, prtsc: true, remove_snip: false };
        let mut rows = rows_for(from.is_some(), &plan);
        if from.is_none() {
            // As on a PC that has Snipping Tool.
            (rows[2].live, rows[2].about) = (true, "The Microsoft Store can bring it back");
        }
        let size = (WIDTH, height(rows.len(), from.is_some()));
        let c = Card::at(Rect::xywh(0, 0, (size.0 * k) as i32, (size.1 * k) as i32), k, size);
        let mut s = State::new(c, from, false, plan, rows);
        (s.gap, s.page, s.note, s.step) = (Spring::default(), page, note.into(), "Copying Snap".into());
        if page == Page::Work {
            (s.gap.x, s.progress) = (34., Anim::still(0.45));
        }
        let b = s.card.bounds();
        let items = s.items();
        for (i, a) in items.iter().enumerate() {
            assert_eq!(a.0.and(&b), a.0, "{:?} fits", a.1);
            assert!(items[i + 1..].iter().all(|z| !z.0.touches(&a.0)), "{:?} overlaps nothing", a.1);
        }
        let mut d = float::picture(&mut s);
        // Everything that moves on a page, moving.
        let steps = [0, items.len() - 1, items.len() / 2];
        for i in steps.into_iter().filter(|i| !items.is_empty() && *i < items.len()) {
            s.glow.aim(Some((items[i].0, true)), 15., true);
            for step in 0..6 {
                let gap = s.gap.x;
                s.gap.x = 9. * step as f32 - 8.;
                s.rows[0].anim = Anim::still(step as f32 / 5.);
                std::thread::sleep(std::time::Duration::from_millis(1));
                s.mark(gap);
                float::same_as_whole(&mut s);
            }
        }
        let (w, h) = (d.at.w(), d.at.h());
        d.at = Rect::xywh(0, 0, w, h);
        let mut back = Image { w, h, px: (0..w * h).map(|i| 0xFF00_0000 | (90 + (i % w) as u32 / 8) << 16 | 0x6A00 | 150).collect() };
        ui::blend(&mut back.px, w, Rect::new(0, 0, w, h), &d, 0, 1.);
        back.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        back
    }

    #[test]
    fn looks() {
        for (name, k, from, page, note) in [
            ("setup-1", 1., None, Page::Choose, ""),
            ("setup-1.5", 1.5, None, Page::Choose, ""),
            ("setup-2", 1., None, Page::Work, ""),
            ("setup-3", 1., None, Page::Done, ""),
            ("setup-4", 1., None, Page::Failed, "Snap is still running. Quit it from the tray, then try again."),
            ("remove-1", 1., Some(PathBuf::from("x")), Page::Choose, ""),
            ("remove-2", 1., Some(PathBuf::from("x")), Page::Done, ""),
        ] {
            crate::output::look(&sheet(k, from, page, note), name);
        }
    }
}

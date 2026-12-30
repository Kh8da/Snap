use super::*;
use crate::screen::Surface;

/// A made-up desktop shaped like a 1080p screen beside a higher 1440p one.
fn shot() -> Shot {
    let mut surf = Surface::new(4480, 1649).unwrap();
    let w = surf.w;
    for (i, p) in surf.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let stripe = (x / 40 + y / 40) % 2 * 18;
        let c = |v: i32| (v + stripe).clamp(0, 255) as u32;
        *p = c(70 + x / 40) << 16 | c(120 + y / 20) << 8 | c(190 - x / 60);
    }
    Shot {
        surf,
        origin: (0, -209),
        monitors: vec![
            Monitor { rect: Rect::new(0, 209, 1920, 1289), scale: 1. },
            Monitor { rect: Rect::new(1920, 0, 4480, 1440), scale: 1. },
        ],
        windows: vec![Rect::new(2300, 300, 3200, 900), Rect::new(100, 300, 900, 800)],
        active: None,
        cursor: (2500, 600),
    }
}

fn scene(full: bool) -> Scene {
    Scene::new(shot(), None, full, Config::default())
}

fn drag(s: &mut Scene, a: (i32, i32), b: (i32, i32)) -> Out {
    s.moved(a);
    s.pressed(a);
    s.moved(((a.0 + b.0) / 2, (a.1 + b.1) / 2 + 7));
    s.moved(b);
    s.released(b)
}

fn click(s: &mut Scene, a: Act) -> Out {
    let r = s.bar().unwrap().items.iter().find(|i| i.1 == a).expect("button is shown").0;
    let p = ((r.l + r.r) / 2, (r.t + r.b) / 2);
    s.moved(p);
    let o = s.pressed(p);
    s.released(p);
    o
}

fn settle(s: &mut Scene) {
    for _ in 0..200 {
        let now = s.motion.now + 0.016;
        s.tick(now);
    }
}

fn picture(s: &mut Scene, name: &str, part: Rect) {
    settle(s);
    frame(s, name, part);
}

fn frame(s: &Scene, name: &str, part: Rect) {
    let mut back = vec![0; s.shot.surf.pixels().len()];
    s.compose(&mut back, s.shot.surf.bounds());
    let img = pixels::crop(&back, s.shot.surf.w, s.shot.surf.h, part);
    crate::output::look(&img, name);
}

#[test]
fn simple_mode_is_done_on_release_with_exact_pixels() {
    let mut s = scene(false);
    let out = drag(&mut s, (2700, 700), (2401, 501));
    assert_eq!(out, Out::Simple(Rect::new(2401, 501, 2701, 701)));
    let (img, r) = s.result();
    assert_eq!((img.w, img.h), (300, 200));
    assert_eq!(img.px[0] & 0xFF_FFFF, s.shot.surf.pixels()[(r.t * 4480 + r.l) as usize]);
}

#[test]
fn a_click_takes_the_window_or_the_whole_monitor() {
    let mut s = scene(false);
    s.moved((2500, 600));
    s.pressed((2500, 600));
    assert_eq!(s.released((2501, 601)), Out::Simple(Rect::new(2300, 300, 3200, 900)));
    let mut s = scene(false);
    s.pressed((50, 1200));
    assert_eq!(s.released((50, 1200)), Out::Simple(Rect::new(0, 209, 1920, 1289)));
}

#[test]
fn a_drag_can_reach_every_edge_and_cross_monitors() {
    let mut s = scene(false);
    assert_eq!(drag(&mut s, (0, 0), (9999, 9999)), Out::Simple(Rect::new(0, 0, 4480, 1649)));
}

#[test]
fn the_switch_and_tab_change_mode_without_starting_a_shot() {
    let mut s = scene(false);
    let full = s.switch().unwrap()[2];
    s.pressed((full.l + 5, full.t + 5));
    s.released((full.l + 5, full.t + 5));
    assert!(s.full && s.phase == Phase::Idle);
    assert_eq!(s.chosen, Some(true));
    s.key(VK_TAB, false, false);
    assert!(!s.full);
    assert_eq!(s.chosen, Some(false));
    // The choice outlives the shot that follows it.
    assert!(matches!(drag(&mut s, (100, 300), (500, 700)), Out::Simple(_)));
    assert_eq!(s.chosen, Some(false));
}

#[test]
fn drawing_on_one_shot_does_not_choose_full_mode() {
    // As the Draw button does it: the editor opens while Simple is the mode.
    let mut s = Scene::new(shot(), Some(Rect::new(100, 300, 900, 800)), true, Config::default());
    click(&mut s, Act::Tool(0));
    drag(&mut s, (200, 400), (400, 600));
    s.key(VK_TAB, false, false);
    assert_eq!(click(&mut s, Act::Finish(Finish::Copy)), Out::Finish(Finish::Copy));
    assert_eq!(s.chosen, None);
}

#[test]
fn the_x_beside_the_switch_leaves_in_either_mode() {
    for full in [false, true] {
        let mut s = scene(full);
        let [all, a, b, x] = s.switch().unwrap();
        assert!(all.and(&x) == x && !x.touches(&a) && !x.touches(&b));
        let p = ((x.l + x.r) / 2, (x.t + x.b) / 2);
        s.moved(p);
        assert_eq!(s.pointer(), Pointer::Arrow);
        settle(&mut s);
        assert_eq!(s.motion.glow.level(x), 1.);
        assert_eq!(s.pressed(p), Out::Cancel);
        assert!(s.full == full && s.phase == Phase::Idle);
        // Just beside it nothing happens.
        assert_eq!(s.pressed((x.l - 3, p.1)), Out::None);
        assert!(s.full == full && s.phase == Phase::Idle);
    }
}

#[test]
fn full_mode_waits_and_copies_only_when_asked() {
    let mut s = scene(true);
    assert_eq!(drag(&mut s, (2400, 500), (2699, 699)), Out::None);
    assert_eq!(s.tool, None);
    assert_eq!(drag(&mut s, (2699, 699), (2799, 749)), Out::None);
    assert_eq!(s.sel, Rect::new(2400, 500, 2800, 750), "corner drag resizes");
    drag(&mut s, (2500, 600), (2510, 620));
    assert_eq!(s.sel, Rect::new(2410, 520, 2810, 770), "inside drag moves");
    drag(&mut s, (3500, 1000), (3501, 1001));
    assert_eq!(s.sel, Rect::new(2410, 520, 2810, 770), "a stray click keeps it");
    assert_eq!(s.key(VK_RETURN, false, false), Out::Finish(Finish::Copy));
    assert_eq!(s.key(0x53, true, false), Out::Finish(Finish::Save));
}

#[test]
fn drawing_undo_redo_and_export() {
    let mut s = scene(true);
    drag(&mut s, (2400, 400), (2999, 799));
    let clean = s.result().0;
    click(&mut s, Act::Tool(1));
    drag(&mut s, (2450, 450), (2600, 600));
    let boxed = s.result().0;
    assert_ne!(clean, boxed);
    assert_eq!(boxed.px[50 * 600 + 100], COLORS[0], "the box edge is solid colour");
    s.key(0x5A, true, false);
    assert_eq!(s.result().0, clean);
    s.key(0x59, true, false);
    assert_eq!(s.result().0, boxed);
    drag(&mut s, (2450, 450), (2451, 451));
    assert_eq!(s.shapes.len(), 1, "a stray click draws nothing");
}

#[test]
fn typing_text() {
    let mut s = scene(true);
    drag(&mut s, (2400, 400), (2999, 799));
    click(&mut s, Act::Tool(3));
    s.pressed((2450, 500));
    s.released((2450, 500));
    "Hï 😀x".encode_utf16().for_each(|u| s.typed(u));
    s.key(VK_BACK, false, false);
    s.typed(8);
    s.key(VK_RETURN, false, true);
    s.typed(b'!' as u16);
    assert_eq!(s.live.as_ref().unwrap().text, "Hï 😀\n!");
    assert_eq!(s.key(VK_RETURN, false, false), Out::None, "Enter finishes the text, not the shot");
    assert_eq!(s.shapes.len(), 1);
    s.pressed((2450, 600));
    s.released((2450, 600));
    s.typed(b'z' as u16);
    assert_eq!(s.key(VK_ESCAPE, false, false), Out::None);
    assert_eq!(s.shapes.len(), 1);
    assert_eq!(s.key(VK_ESCAPE, false, false), Out::None, "then the tool");
    assert_eq!(s.key(VK_ESCAPE, false, false), Out::Cancel, "then the shot");
}

#[test]
fn blur_covers_what_was_drawn_before_it() {
    let mut s = scene(true);
    drag(&mut s, (2400, 400), (2999, 799));
    click(&mut s, Act::Tool(2));
    drag(&mut s, (2480, 500), (2560, 505));
    click(&mut s, Act::Tool(5));
    drag(&mut s, (2440, 440), (2640, 600));
    let (img, _) = s.result();
    let red = |x: i32, y: i32| img.px[(y * 600 + x) as usize] >> 16 & 255;
    assert!(red(120, 105) < 240, "the pen line is no longer solid");
    let steps = (45..230).map(|x| red(x, 105).abs_diff(red(x + 1, 105))).max().unwrap();
    assert!(steps < 24, "no sharp edges survive, got {steps}");
}

#[test]
fn hidden_tools_are_not_shown() {
    let mut cfg = Config::default();
    cfg.tools = [false; 6];
    let s = Scene::new(shot(), Some(Rect::new(2400, 400, 3000, 800)), true, cfg);
    assert_eq!(s.bar().unwrap().items.len(), 4, "only close, pin, save and copy");
}

#[test]
fn the_magnifier_glides_round_the_cursor_at_an_edge() {
    let mut s = scene(false);
    s.moved((3000, 700));
    settle(&mut s);
    let rest = s.loupe().unwrap();
    assert_eq!((rest.w(), rest.h()), (136, 136), "round at rest");
    assert!(rest.l > 3000 && !s.moving(), "right of the cursor, and nothing left to animate");
    // Away from the edges it moves exactly with the cursor, with no delay at all.
    for p in [(3001, 700), (3090, 655), (2400, 900)] {
        s.moved(p);
        assert_eq!(s.loupe().unwrap(), rest.shift(p.0 - 3000, p.1 - 700));
        assert!(!s.moving());
    }

    // After an edge it stays on its new side when the cursor moves away again.
    s.moved((4470, 700));
    settle(&mut s);
    let left = s.loupe().unwrap();
    assert!(left.r < 4470 && left.w() == 136 && !s.moving());
    for p in [(4300, 700), (3500, 720), (2400, 700)] {
        s.moved(p);
        assert_eq!(s.loupe().unwrap(), left.shift(p.0 - 4470, p.1 - 700));
        assert!(!s.moving());
    }
}

#[test]
fn the_mode_switch_glides() {
    let mut s = scene(false);
    settle(&mut s);
    s.key(VK_TAB, false, false);
    let (mut last, mut most, mut frames) = (s.motion.thumb.x, 0f32, 0);
    while s.moving() {
        if [3, 6, 9, 13].contains(&frames) {
            let r = s.switch().unwrap()[0].grow(14);
            frame(&s, &format!("7-tab-{frames:02}"), r);
        }
        let now = s.motion.now + 1. / 60.;
        s.tick(now);
        most = most.max((s.motion.thumb.x - last).abs());
        last = s.motion.thumb.x;
        frames += 1;
        assert!(frames < 60, "it comes to rest");
    }
    assert_eq!(last, 100.);
    assert!(most < 11., "no jumps: {most}");
    // Changing your mind halfway turns it round without a jump.
    s.key(VK_TAB, false, false);
    (0..6).for_each(|_| { let now = s.motion.now + 1. / 60.; s.tick(now); });
    let mid = s.motion.thumb.x;
    s.key(VK_TAB, false, false);
    assert_eq!(s.motion.thumb.x, mid);
}

/// Redrawing only the changed parts must look the same as redrawing everything.
#[test]
fn partial_redraws_leave_nothing_stale() {
    let mut s = scene(true);
    let all = s.shot.surf.bounds();
    let mut back = vec![0; s.shot.surf.pixels().len()];
    let mut check = |s: &mut Scene, step: &str| {
        // Look both part-way through any motion and once it has settled.
        for later in [0.05, 1.] {
        let now = s.motion.now + later;
        s.tick(now);
        for r in s.take_dirty() {
            s.compose(&mut back, r);
        }
        let mut fresh = vec![0; back.len()];
        s.compose(&mut fresh, all);
        // Clipped smooth edges may differ by a hair; anything more is stale.
        let near = |a: u32, b: u32| (0..3).all(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255) <= 6);
        let bad = back.iter().zip(&fresh).position(|(a, b)| !near(*a, *b));
        assert_eq!(bad.map(|i| (i % 4480, i / 4480)), None, "after {step}");
        }
    };
    check(&mut s, "opening");
    s.moved((400, 500));
    check(&mut s, "hovering another window");
    s.key(VK_TAB, false, false);
    s.key(VK_TAB, false, false);
    for i in [1, 3] {
        let r = s.switch().unwrap()[i];
        s.moved((r.l + 9, r.t + 9));
        check(&mut s, "pointing at the switch and the X");
    }
    s.moved((2400, 420));
    check(&mut s, "changing monitor");
    s.pressed((2400, 420));
    s.moved((2900, 800));
    check(&mut s, "dragging out");
    s.moved((2600, 380));
    check(&mut s, "dragging back over");
    s.moved((3000, 800));
    s.released((3000, 800));
    check(&mut s, "releasing");
    for t in 0..6 {
        click(&mut s, Act::Tool(t));
        check(&mut s, "choosing a tool");
        s.pressed((2450 + 40 * t as i32, 450));
        s.moved((2550 + 40 * t as i32, 650));
        check(&mut s, "drawing");
        s.moved((2500 + 40 * t as i32, 560));
        s.typed(b'A' as u16);
        check(&mut s, "drawing back");
        s.released((2500 + 40 * t as i32, 560));
        check(&mut s, "finishing a shape");
    }
    click(&mut s, Act::Tool(3));
    click(&mut s, Act::Color(3));
    click(&mut s, Act::Size(2));
    check(&mut s, "changing colour");
    for _ in 0..3 {
        s.key(0x5A, true, false);
        check(&mut s, "undoing");
    }
    s.key(0x59, true, false);
    check(&mut s, "redoing");
    s.key(VK_ESCAPE, false, false);
    check(&mut s, "leaving the tool");
    drag(&mut s, (3000, 600), (3100, 610));
    check(&mut s, "resizing");
}

#[test]
fn looks() {
    let mut s = scene(false);
    s.moved((2700, 560));
    picture(&mut s, "1-idle", Rect::new(2200, 0, 4200, 1000));
    let r = s.switch().unwrap();
    picture(&mut s, "8-exit", r[0].grow(24));
    s.moved((r[3].l + 20, r[3].t + 12));
    picture(&mut s, "8-exit-hot", r[0].grow(24));
    s.moved((4300, 500));
    settle(&mut s);
    s.moved((4460, 500));
    for _ in 0..7 {
        let now = s.motion.now + 0.016;
        s.tick(now);
    }
    frame(&s, "6-swing", Rect::new(3980, 380, 4480, 780));
    s.pressed((2400, 420));
    s.moved((3000, 760));
    picture(&mut s, "2-drag", Rect::new(2300, 340, 3300, 980));
    let mut s = scene(true);
    drag(&mut s, (2400, 300), (3199, 799));
    s.moved((2700, 500));
    picture(&mut s, "5-ready", Rect::new(2340, 240, 3340, 960));
    for (t, a, b) in [
        (0, (2460, 700), (2620, 560)),
        (1, (2660, 360), (2860, 460)),
        (2, (2900, 380), (3100, 440)),
        (4, (2460, 380), (2620, 380)),
        (5, (2900, 560), (3140, 720)),
    ] {
        click(&mut s, Act::Tool(t));
        click_if(&mut s, Act::Color(t % 4));
        drag(&mut s, a, b);
    }
    click(&mut s, Act::Tool(3));
    click(&mut s, Act::Color(4));
    s.pressed((2660, 640));
    "Text here".encode_utf16().for_each(|u| s.typed(u));
    let p = s.bar().unwrap().items.iter().find(|i| i.1 == Act::Finish(Finish::Save)).unwrap().0;
    s.moved((p.l + 9, p.t + 9));
    picture(&mut s, "3-edit", Rect::new(2340, 240, 3340, 960));
    let mut s = Scene::new(shot(), Some(Rect::new(0, 209, 1920, 1289)), true, Config::default());
    picture(&mut s, "4-monitor", Rect::new(400, 900, 1500, 1289));
}

fn click_if(s: &mut Scene, a: Act) {
    if s.bar().unwrap().items.iter().any(|i| i.1 == a) {
        click(s, a);
    }
}

/// Run with `cargo test --release speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn speed_of_moving_the_magnifier() {
    let mut s = scene(false);
    let mut back = s.shot.surf.pixels().to_vec();
    settle(&mut s);
    for r in s.take_dirty() {
        s.compose(&mut back, r);
    }
    let (mut t, mut worst) = (vec![], 0f64);
    for i in 0..300 {
        let from = std::time::Instant::now();
        let now = s.motion.now + 1. / 144.;
        s.tick(now);
        s.moved((2300 + i * 5, 500 + i % 40));
        for r in s.take_dirty() {
            s.compose(&mut back, r);
        }
        let ms = from.elapsed().as_secs_f64() * 1000.;
        worst = worst.max(ms);
        t.push(ms);
    }
    t.sort_by(f64::total_cmp);
    println!("median {:.2} ms, worst {worst:.2} ms", t[150]);
}

/// Follows the cursor along `path` at 240 frames a second. Returns how far the
/// magnifier ended up from the cursor, how wide it got, and how often it turned round.
fn follow(path: impl Fn(i32) -> (i32, i32)) -> ((i32, i32), i32, usize) {
    let mut s = scene(false);
    s.moved(path(0));
    settle(&mut s);
    let middle = |r: Rect| ((r.l + r.r) / 2, (r.t + r.b) / 2);
    let (mut was, mut p) = (middle(s.loupe().unwrap()), path(0));
    let (mut wide, mut turns, mut way) = (0, 0, [0, 0]);
    for i in 1..500 {
        let now = s.motion.now + 1. / 240.;
        s.tick(now);
        let (old, r0) = (p, was);
        p = path(i);
        s.moved(p);
        let r = s.loupe().unwrap();
        was = middle(r);
        wide = wide.max(r.w()).max(r.h());
        assert!(s.on_screen(r), "always whole and on a monitor: {r:?}");
        for (n, (moved, cursor)) in [(was.0 - r0.0, p.0 - old.0), (was.1 - r0.1, p.1 - old.1)].into_iter().enumerate() {
            assert!(moved.abs() <= cursor.abs() + 9, "frame {i}: jumped {moved} while the cursor moved {cursor}");
            // Which way it goes, seen from the cursor.
            let d = (moved - cursor).signum();
            if d != 0 && d != way[n] {
                turns += (way[n] != 0) as usize;
                way[n] = d;
            }
        }
    }
    assert!(!s.moving(), "comes to rest");
    ((was.0 - p.0, was.1 - p.1), wide, turns)
}

#[test]
fn the_magnifier_swings_once_and_never_back() {
    // Up to the outer edge at several speeds, stopping there.
    for speed in [1, 2, 5, 12, 40] {
        let (end, wide, turns) = follow(|i| ((4000 + i * speed).min(4475), 700));
        assert_eq!((end, turns), ((-92, 92), 0), "speed {speed}");
        assert!(speed > 2 || wide > 150, "stretches on the way, got {wide}");
        let (end, _, turns) = follow(|i| (3000, (1000 + i * speed).min(1435)));
        assert_eq!((end, turns), ((92, -92), 0), "down, speed {speed}");
        let (end, _, turns) = follow(|i| ((4000 + i * speed).min(4475), (1000 + i * speed).min(1435)));
        assert_eq!((end, turns), ((-92, -92), 0), "corner, speed {speed}");
    }
    // To the edge and a little back: no second swing.
    let (end, _, turns) = follow(|i| (4475 - (i * 4 - 475).abs().min(300), 700));
    assert_eq!((end, turns), ((-92, 92), 0));
}

#[test]
fn the_magnifier_passes_between_monitors_untouched() {
    for speed in [4, 8, 20, 60] {
        assert_eq!(follow(|i| ((1300 + i * speed).min(3000), 700)), ((92, 92), 136, 0), "speed {speed}");
        assert_eq!(follow(|i| ((3000 - i * speed).max(1100), 700)), ((92, 92), 136, 0), "back, speed {speed}");
    }
    // Staying beside the gap brings it over to the cursor's own monitor, once.
    let (end, _, turns) = follow(|i| ((1500 + i * 4).min(1900), 700));
    assert_eq!((end, turns), ((-92, 92), 0));
}

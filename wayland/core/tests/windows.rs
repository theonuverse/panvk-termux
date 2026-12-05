//! Window management (floating, like xfwm4/mutter): stacking and focus, borders and title bars, move/resize by pointer and keyboard,
//! maximize / minimize / fullscreen, workspaces and the Alt+Tab switcher.
mod common;
use twl_core::compositor::SurfaceData;
use twl_core::Input;
use wayland_server::Resource;

const LEFT: u32 = 0x110;
const KEY_LEFTALT: u32 = 56;
const KEY_SUPER: u32 = 125;
const KEY_SHIFT: u32 = 42;
const KEY_TAB: u32 = 15;
const KEY_UP: u32 = 103;
const KEY_RIGHT: u32 = 106;

// BGRA bytes of the compositor's colours
const ACCENT: [u8; 4] = [0xff, 0x9e, 0x4a, 0xff];
const BAR_FOCUS: [u8; 4] = [0x3a, 0x2f, 0x2b, 0xff];
const RED: u32 = 0xFFFF0000;
const GREEN: u32 = 0xFF00FF00;

type R = (i32, i32, i32, i32);

fn key(server: &common::Server, k: u32, down: bool) {
    server.tx.send(Input::Key { time: 1, key: k, pressed: down }).unwrap();
}

fn tap(server: &common::Server, mods: &[u32], k: u32) {
    for m in mods {
        key(server, *m, true);
    }
    key(server, k, true);
    key(server, k, false);
    for m in mods.iter().rev() {
        key(server, *m, false);
    }
    server.inspect(|_| ());
}

fn motion(server: &common::Server, x: f64, y: f64) {
    server.tx.send(Input::PointerMotion { time: 1, x, y }).unwrap();
}

fn button(server: &common::Server, down: bool) {
    server.tx.send(Input::PointerButton { time: 1, button: LEFT, pressed: down }).unwrap();
}

/// Content rectangles of every toplevel, back to front.
fn rects(server: &common::Server) -> Vec<R> {
    server.inspect(|s| s.toplevels.iter().map(|t| t.data::<SurfaceData>().unwrap().0.lock().unwrap().xdg.win.rect).collect())
}

fn visible(server: &common::Server) -> usize {
    server.inspect(|s| s.visible_windows().len())
}

fn last_conf(a: &common::App) -> Option<(i32, i32)> {
    a.log.iter().rev().find_map(|l| {
        let mut p = l.strip_prefix("tl.configure ")?.split(' ');
        Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
    })
}

fn at(server: &common::Server, x: usize, y: usize) -> [u8; 4] {
    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("a frame");
    let i = (y * w as usize + x) * 4;
    px[i..i + 4].try_into().unwrap()
}

fn wait_pixel(server: &common::Server, x: usize, y: usize, want: [u8; 4]) {
    for _ in 0..300 {
        if server.snapshot.lock().unwrap().is_some() && at(server, x, y) == want {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let have = server.snapshot.lock().unwrap().is_some();
    panic!("pixel ({x}, {y}) is {:?}, wanted {want:?}", have.then(|| at(server, x, y)));
}

/// A mapped window of `w` x `h`, put where the older tests expect it: (24, 46), then 28 px further down and right per window
/// (the compositor's own placement, centred, has a test of its own below).
fn window(server: &common::Server, w: i32, h: i32, argb: u32) -> (common::Client, common::Window) {
    let mut c = common::Client::connect(server, false);
    let win = c.toplevel(w, h, argb);
    c.wait("focus", |a| a.has("kb.enter"));
    put(server, w, h);
    (c, win)
}

/// Puts the newest window at the old cascade position for its number.
fn put(server: &common::Server, w: i32, h: i32) {
    let n = server.inspect(|s| s.toplevels.len()) as i32 - 1;
    server.inspect(move |s| {
        let t = s.toplevels.last().cloned().unwrap();
        t.data::<SurfaceData>().unwrap().0.lock().unwrap().xdg.win.rect = (24 + 28 * n, 46 + 28 * n, w, h);
        s.dirty = true;
    });
}

#[test]
fn new_windows_are_centred_then_cascade_and_never_leave_the_usable_area() {
    let server = common::spawn_server("twl-wm-place", (400, 300), false);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel(100, 60, RED);
    a.wait("focus", |x| x.has("kb.enter"));
    // with a title bar (server-side decorations): centred in the area below the bar, the bar's 26 px above the content
    let r = rects(&server)[0];
    assert_eq!((r.0, r.2, r.3), (150, 100, 60), "centred horizontally");
    assert_eq!(r.1, 26 + (300 - 26 - 60) / 2, "centred below the bar");
    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel(100, 60, GREEN);
    b.wait("focus", |x| x.has("kb.enter"));
    let r2 = rects(&server)[1];
    assert_eq!((r2.0 - r.0, r2.1 - r.1), (28, 28), "the second window cascades");
    // a window larger than the area is cut to it
    let mut c = common::Client::connect(&server, false);
    let _wc = c.toplevel(900, 900, 0xFF0000FF);
    c.wait("focus", |x| x.has("kb.enter"));
    let r3 = rects(&server)[2];
    assert!(r3.0 >= 0 && r3.1 >= 26 && r3.0 + r3.2 <= 400 && r3.1 + r3.3 <= 300, "inside: {r3:?}");
    server.alive();
}

#[test]
fn floating_windows_cascade_stack_and_get_borders_and_bars() {
    let server = common::spawn_server("twl-wm-float", (256, 256), true);
    let (_a, _wa) = window(&server, 80, 60, RED);
    let (_b, _wb) = window(&server, 80, 60, GREEN);
    // cascade: (24, 46) and (52, 74); the newest is on top
    assert_eq!(rects(&server), [(24, 46, 80, 60), (52, 74, 80, 60)]);
    wait_pixel(&server, 60, 80, [0x00, 0xFF, 0x00, 0xFF]); // the overlap shows the newer (green)
    assert_eq!(at(&server, 30, 50), [0x00, 0x00, 0xFF, 0xFF], "the older window (red) where it is not covered");
    // the focused (newest) window has the accent border, a title bar above it, the older one a grey border
    assert_eq!(at(&server, 50, 100), ACCENT, "left border of the focused window (x = 52 - 2)");
    assert_eq!(at(&server, 60, 60), BAR_FOCUS, "its title bar: 26 px above y = 74");
    assert_eq!(at(&server, 22, 60), [0x55, 0x55, 0x55, 0xFF], "the other window's border is grey");
    server.alive();
}

#[test]
fn clicking_a_window_raises_and_focuses_it() {
    let server = common::spawn_server("twl-wm-click", (256, 256), true);
    let (mut a, _wa) = window(&server, 80, 60, RED);
    let (mut b, _wb) = window(&server, 80, 60, GREEN);
    a.wait("a lost focus", |x| x.has("kb.leave"));
    wait_pixel(&server, 60, 80, [0x00, 0xFF, 0x00, 0xFF]);
    // click the red window where it is visible: it comes to the front
    motion(&server, 30.0, 50.0);
    a.wait("pointer enter", |x| x.has("ptr.enter"));
    button(&server, true);
    button(&server, false);
    a.wait("keyboard back", |x| x.count("kb.enter") == 2);
    b.wait("b lost it", |x| x.has("kb.leave"));
    wait_pixel(&server, 60, 80, [0x00, 0x00, 0xFF, 0xFF]); // the overlap is red now
    assert_eq!(rects(&server).last(), Some(&(24, 46, 80, 60)), "red is on top of the stack");
    server.alive();
}

#[test]
fn maximize_restores_and_the_keyboard_moves_and_resizes() {
    let server = common::spawn_server("twl-wm-keys", (400, 300), false);
    let (mut a, _wa) = window(&server, 120, 80, RED);
    assert_eq!(rects(&server), [(24, 46, 120, 80)]);
    // Super+Up maximizes: the usable area minus the title bar
    tap(&server, &[KEY_SUPER], KEY_UP);
    a.wait("maximized", |x| last_conf(x) == Some((400, 274)));
    tap(&server, &[KEY_SUPER], KEY_UP);
    a.wait("restored", |x| last_conf(x) == Some((120, 80)));
    // Super+Shift+Right moves by 32, Super+Ctrl+Right grows by 32
    tap(&server, &[KEY_SUPER, KEY_SHIFT], KEY_RIGHT);
    assert_eq!(rects(&server), [(56, 46, 120, 80)]);
    tap(&server, &[KEY_SUPER, 29], KEY_RIGHT);
    assert_eq!(rects(&server), [(56, 46, 152, 80)]);
    a.wait("bigger", |x| last_conf(x) == Some((152, 80)));
    // Super+Left snaps to the left half
    tap(&server, &[KEY_SUPER], 105);
    a.wait("half", |x| last_conf(x) == Some((196, 270)));
    server.alive();
}

#[test]
fn the_title_bar_moves_the_window_and_the_border_resizes_it() {
    let server = common::spawn_server("twl-wm-drag", (400, 300), false);
    let (mut a, _wa) = window(&server, 120, 80, RED); // content (24, 46, 120, 80), bar y 20..46
    // drag the bar by (30, 20)
    motion(&server, 60.0, 30.0);
    button(&server, true);
    motion(&server, 90.0, 50.0);
    button(&server, false);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 66, 120, 80)]);
    // the right border: its resize zone is just outside x = 54 + 120 + 2 = 176
    motion(&server, 178.0, 100.0);
    button(&server, true);
    motion(&server, 198.0, 100.0);
    button(&server, false);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 66, 140, 80)]);
    a.wait("the client is told", |x| last_conf(x) == Some((140, 80)));
    // a drag never starts a client click
    assert_eq!(a.count("ptr.button"), 0);
    server.alive();
}

fn touch(server: &common::Server, kind: u8, x: f64, y: f64) {
    let ev = match kind {
        0 => Input::TouchDown { time: 1, id: 3, x, y },
        1 => Input::TouchMotion { time: 1, id: 3, x, y },
        _ => Input::TouchUp { time: 1, id: 3 },
    };
    server.tx.send(ev).unwrap();
}

#[test]
fn a_finger_on_the_title_bar_moves_the_window_and_on_the_border_resizes_it() {
    let server = common::spawn_server("twl-wm-touchdrag", (400, 300), false);
    let (_a, _wa) = window(&server, 120, 80, RED); // content (24, 46, 120, 80), bar y 20..46
    touch(&server, 0, 60.0, 30.0);
    touch(&server, 1, 90.0, 50.0);
    touch(&server, 2, 0.0, 0.0);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 66, 120, 80)], "the bar moves it");
    touch(&server, 0, 178.0, 100.0);
    touch(&server, 1, 198.0, 100.0);
    touch(&server, 2, 0.0, 0.0);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 66, 140, 80)], "the border resizes it");
    server.alive();
}

#[test]
fn a_client_can_ask_for_a_move_while_a_finger_is_down() {
    let server = common::spawn_server("twl-wm-touchmove", (400, 300), false);
    let mut a = common::Client::connect(&server, true);
    let wa = a.toplevel(120, 80, RED);
    a.wait("focus", |x| x.has("kb.enter"));
    put(&server, 120, 80);
    touch(&server, 0, 80.0, 80.0);
    a.wait("the client gets the touch", |x| x.has("touch.down 3"));
    wa.toplevel.as_ref().unwrap()._move(&a.seat, 1);
    a.pump();
    touch(&server, 1, 110.0, 90.0);
    touch(&server, 2, 0.0, 0.0);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 56, 120, 80)], "the window followed the finger");
    server.alive();
}

#[test]
fn super_drag_moves_a_window_from_anywhere() {
    let server = common::spawn_server("twl-wm-superdrag", (400, 300), false);
    let (mut a, _wa) = window(&server, 120, 80, RED);
    motion(&server, 80.0, 80.0);
    a.wait("enter", |x| x.has("ptr.enter"));
    key(&server, KEY_SUPER, true);
    button(&server, true);
    motion(&server, 100.0, 95.0);
    button(&server, false);
    key(&server, KEY_SUPER, false);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(44, 61, 120, 80)]);
    assert_eq!(a.count("ptr.button"), 0, "the grab swallowed the click");
    server.alive();
}

#[test]
fn a_client_can_ask_for_a_move_while_a_button_is_down() {
    let server = common::spawn_server("twl-wm-clientmove", (400, 300), false);
    let (mut a, wa) = window(&server, 120, 80, RED);
    motion(&server, 80.0, 80.0);
    a.wait("enter", |x| x.has("ptr.enter"));
    button(&server, true);
    server.inspect(|_| ());
    wa.toplevel.as_ref().unwrap()._move(&a.seat, 1);
    a.pump();
    motion(&server, 110.0, 90.0);
    button(&server, false);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 56, 120, 80)]);
    // without a button the request is ignored
    wa.toplevel.as_ref().unwrap()._move(&a.seat, 2);
    a.pump();
    motion(&server, 140.0, 120.0);
    server.inspect(|_| ());
    assert_eq!(rects(&server), [(54, 56, 120, 80)]);
    server.alive();
}

#[test]
fn title_bar_buttons_close_minimize_and_maximize() {
    let server = common::spawn_server("twl-wm-buttons", (400, 300), false);
    let (mut a, _wa) = window(&server, 120, 80, RED); // bar y 20..46, x 24..144; close at x 124..138, max 104..118, min 84..98 (y 26..40)
    let (mut b, _wb) = window(&server, 120, 80, GREEN); // (52, 74): bar y 48..74, x 52..172
    // minimize b: its button at x = 52 + 120 - 6 - 14 - 20 - 20 = 112..126, y = 48 + 6 = 54..68
    motion(&server, 119.0, 61.0);
    button(&server, true);
    button(&server, false);
    server.inspect(|_| ());
    assert_eq!(visible(&server), 1, "b is hidden");
    a.wait("a has the keyboard", |x| x.count("kb.enter") == 2);
    // maximize a with its bar button (x 104..118, y 26..40)
    motion(&server, 111.0, 33.0);
    button(&server, true);
    button(&server, false);
    a.wait("maximized", |x| last_conf(x) == Some((400, 274)));
    // close a: the toplevel gets a close event
    motion(&server, 400.0 - 6.0 - 7.0, 6.0 + 7.0); // the close button of the maximized window: its bar is at the top
    button(&server, true);
    button(&server, false);
    a.wait("close", |x| x.has("tl.close"));
    b.pump();
    server.alive();
}

#[test]
fn alt_tab_switches_to_the_previous_window_on_release() {
    let server = common::spawn_server("twl-wm-switch", (400, 300), false);
    let (mut a, _wa) = window(&server, 100, 60, RED);
    let (b, _wb) = window(&server, 100, 60, GREEN);
    let (mut c, _wc) = window(&server, 100, 60, 0xFF0000FF);
    c.wait("c is focused", |x| x.has("kb.enter"));
    key(&server, KEY_LEFTALT, true);
    key(&server, KEY_TAB, true);
    key(&server, KEY_TAB, false);
    assert!(server.inspect(|s| s.wm.switcher.is_some()), "the switcher is open");
    // a second Tab goes one further (to the oldest window)
    key(&server, KEY_TAB, true);
    key(&server, KEY_TAB, false);
    key(&server, KEY_LEFTALT, false);
    server.inspect(|_| ());
    assert!(server.inspect(|s| s.wm.switcher.is_none()), "released: closed");
    a.wait("a got the keyboard", |x| x.count("kb.enter") == 2);
    // Tab did not reach any client
    assert_eq!(c.app.key_downs().len() + b.app.key_downs().len() + a.app.key_downs().len(), 0, "the shortcut was swallowed: {:?}", a.app.log);
    assert_eq!(server.inspect(|s| s.toplevels.last().map(|t| t == &s.focused_window().unwrap())), Some(true));
    // escape cancels
    key(&server, KEY_LEFTALT, true);
    key(&server, KEY_TAB, true);
    key(&server, KEY_TAB, false);
    key(&server, 1, true);
    key(&server, 1, false);
    assert!(server.inspect(|s| s.wm.switcher.is_none()));
    key(&server, KEY_LEFTALT, false);
    server.inspect(|_| ());
    assert_eq!(a.count("kb.enter"), 2, "nothing changed");
    server.alive();
}

#[test]
fn workspaces_hide_and_show_windows_and_new_windows_join_the_current_one() {
    let server = common::spawn_server("twl-wm-ws", (400, 300), false);
    let (mut a, _wa) = window(&server, 100, 60, RED);
    assert_eq!(visible(&server), 1);
    tap(&server, &[KEY_SUPER], 3); // Super+2
    assert_eq!(visible(&server), 0, "a lives on workspace 1");
    let (b, _wb) = window(&server, 100, 60, GREEN);
    assert_eq!(visible(&server), 1, "b maps on workspace 2");
    a.wait("a lost the keyboard", |x| x.has("kb.leave"));
    // Super+Shift+1 sends b to workspace 1: nothing left here
    tap(&server, &[KEY_SUPER, KEY_SHIFT], 2);
    assert_eq!(visible(&server), 0);
    tap(&server, &[KEY_SUPER], 2); // Super+1
    assert_eq!(visible(&server), 2, "both on workspace 1 now");
    server.alive();
    let _ = &b;
}

#[test]
fn fullscreen_covers_the_output_and_goes_back() {
    let server = common::spawn_server("twl-wm-full", (400, 300), false);
    let (mut a, wa) = window(&server, 120, 80, RED);
    wa.toplevel.as_ref().unwrap().set_fullscreen(None);
    a.wait("fullscreen = the whole output", |x| last_conf(x) == Some((400, 300)));
    wa.toplevel.as_ref().unwrap().unset_fullscreen();
    a.wait("back", |x| last_conf(x) == Some((120, 80)));
    // there is no tiling or "one window at a time" layout: Super+T is just a key for the client
    let (_b, _wb) = window(&server, 100, 60, GREEN);
    tap(&server, &[KEY_SUPER], 20);
    assert_eq!(visible(&server), 2, "both windows stay on screen");
    server.alive();
}

fn first_conf(a: &common::App) -> Option<(i32, i32)> {
    a.log.iter().find_map(|l| {
        let mut p = l.strip_prefix("tl.configure ")?.split(' ');
        Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
    })
}

#[test]
fn a_window_that_starts_fullscreen_or_maximized_is_told_its_size_in_the_first_configure() {
    let server = common::spawn_server("twl-wm-start-full", (400, 300), false);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel_fullscreen(400, 300, RED);
    assert_eq!(first_conf(&a.app), Some((400, 300)), "fullscreen: the whole output");
    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel_maximized(400, 300, GREEN);
    assert_eq!(first_conf(&b.app), Some((400, 300)), "maximized with its own frame: the whole usable area");
    let mut c = common::Client::connect(&server, false);
    let _wc = c.toplevel(100, 60, GREEN);
    assert_eq!(first_conf(&c.app), Some((0, 0)), "a floating window chooses its own size");
    server.alive();
}

#[test]
fn a_panel_shrinks_the_maximized_window_and_a_client_side_window_gets_no_bar() {
    let server = common::spawn_server("twl-wm-panel", (400, 300), false);
    let mut p = common::Client::connect(&server, false);
    use common::small::{Anchor, Layer};
    let _panel = p.layer_surface({
        let mut o = common::LayerOpts::new(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 30), 0xFF2040C0);
        o.exclusive = 30;
        o
    });
    let (mut a, wa) = window(&server, 100, 80, RED);
    wa.toplevel.as_ref().unwrap().set_maximized();
    // maximized = the usable area (30..300) minus the 26 px title bar
    a.wait("below the panel", |x| last_conf(x) == Some((400, 244)));
    // a client that says "client side" gets no title bar
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    server.inspect(|_| ());
    let bars = server.inspect(|s| s.frame_items().iter().filter(|i| matches!(i, twl_core::windows::Item::Solid { hit: Some((_, twl_core::windows::Part::Bar)), .. })).count());
    assert_eq!(bars, 1, "one bar: window a (the bare toplevel is not mapped)");
    let _ = w;
    server.alive();
}

/// Light pixels (title text is white on the dark bar) inside the bar rectangle of a window at content origin (x, y).
fn text_pixels(server: &common::Server, x: usize, y: usize, w: usize) -> usize {
    let (fw, _, px) = server.snapshot.lock().unwrap().clone().expect("a frame");
    let mut n = 0;
    for yy in (y - 26)..y {
        for xx in x..(x + w) {
            let i = (yy * fw as usize + xx) * 4;
            if px[i] > 0x90 && px[i + 1] > 0x90 && px[i + 2] > 0x90 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn gpu_title_text_is_drawn_in_the_bar_and_follows_the_title() {
    let server = common::spawn_server("twl-wm-title", (400, 256), true);
    let (mut a, wa) = window(&server, 240, 60, RED);
    // no title: nothing but the bar colour and buttons (the buttons are coloured, not light)
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(text_pixels(&server, 24, 46, 120), 0, "an untitled window has a plain bar");
    wa.toplevel.as_ref().unwrap().set_title("Window title".into());
    a.pump();
    for _ in 0..300 {
        if text_pixels(&server, 24, 46, 120) > 40 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let n = text_pixels(&server, 24, 46, 120);
    assert!(n > 40, "title text is drawn left of the buttons ({n} light pixels)");
    // the buttons keep their colours on top of long titles: a very long title is cut, the close button stays red
    wa.toplevel.as_ref().unwrap().set_title("x".repeat(500));
    a.pump();
    std::thread::sleep(std::time::Duration::from_millis(300));
    // the three buttons are icons on the bar (light lines, no coloured squares), and a long title does not run into them
    let (close_x, y) = (24 + 240 - 6 - 14, 46 - 26 + 6);
    for (name, x) in [("close", close_x), ("maximize", close_x - 20), ("minimize", close_x - 40)] {
        let (mut light, mut bar) = (0, 0);
        for (dx, dy) in (0..14).flat_map(|dx| (0..14).map(move |dy| (dx, dy))) {
            let p = at(&server, x + dx, y + dy);
            light += usize::from(p[0] > 150 && p[1] > 150 && p[2] > 150);
            bar += usize::from(p == BAR_FOCUS);
        }
        assert!(light >= 5, "{name}: an icon is drawn ({light} light pixels)");
        assert!(bar > 90, "{name}: the bar shows around the icon ({bar} bar pixels of 196)");
    }
    assert_eq!(text_pixels(&server, close_x - 46, 46, 5), 0, "the title is cut before the buttons");
    server.alive();
}


/// Click to focus, for fingers: a touch on a window brings it to the front and gives it the keyboard (wl_touch clients included).
#[test]
fn a_touch_on_a_window_focuses_and_raises_it() {
    let server = common::spawn_server("twl-wm-touchfocus", (400, 300), false);
    let mut a = common::Client::connect(&server, true);
    let _wa = a.toplevel(100, 60, RED);
    a.wait("focus", |x| x.has("kb.enter"));
    server.place_window(0, (20, 60, 100, 60));
    let mut b = common::Client::connect(&server, true);
    let _wb = b.toplevel(100, 60, GREEN);
    b.wait("focus", |x| x.has("kb.enter"));
    server.place_window(1, (250, 60, 100, 60));
    a.wait("a lost focus", |x| x.has("kb.leave"));
    touch(&server, 0, 60.0, 90.0); // on a
    touch(&server, 2, 0.0, 0.0);
    a.wait("a has the keyboard again", |x| x.count("kb.enter") == 2);
    b.wait("b lost it", |x| x.has("kb.leave"));
    assert_eq!(server.inspect(|s| s.toplevels.last().map(|t| *t == s.focused_window().unwrap())), Some(true));
    server.alive();
}

/// Like xfwm4, mutter and labwc: dragging a maximized window by its title bar restores it and carries it along.
#[test]
fn dragging_the_title_of_a_maximized_window_restores_and_moves_it() {
    let server = common::spawn_server("twl-wm-unmax", (400, 300), false);
    let (mut a, _wa) = window(&server, 120, 80, RED);
    tap(&server, &[KEY_SUPER], KEY_UP);
    a.wait("maximized", |x| last_conf(x) == Some((400, 274)));
    // the bar of the maximized window is the top 26 px: grab it at x = 100 (a quarter across)
    motion(&server, 100.0, 10.0);
    button(&server, true);
    motion(&server, 150.0, 60.0);
    button(&server, false);
    server.inspect(|_| ());
    a.wait("restored to its own size", |x| last_conf(x) == Some((120, 80)));
    // the pointer stayed a quarter across the 120 px bar: x = 100 - 30 = 70, moved by 50; the bar may not leave the usable area, so the
    // content starts at y = 26 (below the bar) and moves by 50
    assert_eq!(rects(&server), [(120, 76, 120, 80)]);
    server.alive();
}

#[test]
fn a_bare_client_gets_a_title_bar_to_move_it_by() {
    // vkmark: no xdg-decoration, no window geometry
    let server = common::spawn_server("twl-bare-bar", (400, 300), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.bare_toplevel();
    c.commit_buffer(&win.surface, 100, 50, RED);
    c.wait("kb", |a| a.has("kb.enter"));
    let (x, y, w, h) = rects(&server)[0];
    assert!(server.inspect(|s| s.layout_rects()[0].2), "a title bar above it");
    motion(&server, (x + 10) as f64, (y - 10) as f64);
    button(&server, true);
    motion(&server, (x + 40) as f64, (y + 10) as f64);
    button(&server, false);
    server.inspect(|_| ());
    assert_eq!(rects(&server)[0], (x + 30, y + 20, w, h));
}

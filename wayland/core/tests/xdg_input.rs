//! xdg-shell, xdg-decoration and seat input end to end (no GPU needed).
mod common;
use twl_core::{keymap::default_layout, Input};

const BTN_LEFT: u32 = 0x110;

#[test]
fn toplevel_configure_decoration_keymap_and_focus() {
    let server = common::spawn_server("twl-xdg", (200, 100), false);
    let mut c = common::Client::connect(&server, true);
    c.toplevel(100, 50, 0xFF00FF00);
    // a window chooses its own size (0 x 0), and the compositor offers server-side decorations
    c.wait("configure", |a| a.has("tl.configure 0 0"));
    assert!(c.app.has("ServerSide"));
    c.wait("keyboard focus", |a| a.has("kb.enter"));
    // the keymap arrives through a memfd, complete and with nothing left to include from the system
    let km = c.app.keymap.clone().expect("keymap");
    assert_eq!(km, default_layout().keymap);
    assert!(!km.contains("include"), "keymap must be self-contained");
    assert!(km.contains("xkb_keycodes") && km.contains("xkb_symbols") && km.contains("xkb_types") && km.contains("xkb_compat"));
    server.alive();
}

#[test]
fn keyboard_and_pointer_events() {
    let server = common::spawn_server("twl-input", (200, 100), false);
    let tx = &server.tx;
    let mut c = common::Client::connect(&server, false);
    c.toplevel_filling(100, 50, 0xFF0000FF);
    c.wait("keyboard focus", |a| a.has("kb.enter"));

    tx.send(Input::Key { time: 1, key: 30, pressed: true }).unwrap(); // A
    tx.send(Input::Key { time: 2, key: 30, pressed: false }).unwrap();
    tx.send(Input::Key { time: 3, key: 42, pressed: true }).unwrap(); // left shift
    c.wait("keys", |a| a.has("kb.key 30 down") && a.has("kb.key 30 up") && a.has("kb.mods 1 0"));
    tx.send(Input::Key { time: 4, key: 42, pressed: false }).unwrap();
    tx.send(Input::Key { time: 5, key: 58, pressed: true }).unwrap(); // caps lock toggles the locked bit
    c.wait("mods", |a| a.has("kb.mods 0 0") && a.has("kb.mods 0 2"));

    tx.send(Input::PointerMotion { time: 10, x: 70.0, y: 35.0 }).unwrap();
    tx.send(Input::PointerButton { time: 11, button: BTN_LEFT, pressed: true }).unwrap();
    tx.send(Input::PointerAxis { time: 12, dx: 0.0, dy: 10.0 }).unwrap();
    c.wait("pointer", |a| a.has("ptr.enter 20 10") && a.has("ptr.motion 20 10") && a.has(&format!("ptr.button {BTN_LEFT} down")) && a.has("ptr.axis 10"));
    // outside the 100x50 surface: leave
    tx.send(Input::PointerMotion { time: 13, x: 150.0, y: 80.0 }).unwrap();
    c.wait("leave", |a| a.has("ptr.leave"));
    server.alive();
}

#[test]
fn touch_goes_to_wl_touch_or_emulates_the_pointer() {
    let server = common::spawn_server("twl-touch", (200, 100), false);
    let tx = &server.tx;
    let mut with = common::Client::connect(&server, true);
    with.toplevel_filling(100, 50, 0xFF222222);
    with.pump();
    tx.send(Input::TouchDown { time: 1, id: 7, x: 80.0, y: 45.0 }).unwrap();
    tx.send(Input::TouchMotion { time: 2, id: 7, x: 81.0, y: 46.0 }).unwrap();
    tx.send(Input::TouchUp { time: 3, id: 7 }).unwrap();
    with.wait("touch", |a| a.has("touch.down 7 30 20") && a.has("touch.motion 7 31 21") && a.has("touch.up 7"));
    assert!(!with.app.has("ptr.button"));

    // a second compositor-side client without wl_touch: same compositor, so use a new client on the same server
    let mut without = common::Client::connect(&server, false);
    without.toplevel_filling(100, 50, 0xFF444444); // newest toplevel is the one on top
    without.pump();
    server.center_windows();
    tx.send(Input::TouchDown { time: 4, id: 1, x: 90.0, y: 55.0 }).unwrap();
    tx.send(Input::TouchUp { time: 5, id: 1 }).unwrap();
    without.wait("emulated pointer", |a| a.has("ptr.enter 40 30") && a.has(&format!("ptr.button {BTN_LEFT} down")) && a.has(&format!("ptr.button {BTN_LEFT} up")));
    server.alive();
}

#[test]
fn popup_is_placed_hit_tested_and_dismissed() {
    let server = common::spawn_server("twl-popup", (200, 100), false);
    let tx = &server.tx;
    let mut c = common::Client::connect(&server, false);
    let parent = c.toplevel_filling(150, 80, 0xFF000000);
    c.pump();
    let _popup = c.popup(&parent, 30, 30, 0xFFFFFFFF);
    // anchor rect (10,10,20,20), bottom-right anchor, bottom-right gravity: top-left at (30,30)
    assert!(c.app.log.iter().any(|l| l.starts_with("popup.configure") && l.ends_with(" 30 30 30 30")));
    tx.send(Input::PointerMotion { time: 1, x: 60.0, y: 46.0 }).unwrap();
    c.wait("pointer on the popup", |a| a.has("ptr.enter 5 6"));
    // a click outside the popup dismisses the grab
    tx.send(Input::PointerMotion { time: 2, x: 120.0, y: 70.0 }).unwrap();
    tx.send(Input::PointerButton { time: 3, button: BTN_LEFT, pressed: true }).unwrap();
    c.wait("popup_done", |a| a.has("popup.done"));
    server.alive();
}

#[test]
fn output_resize_reconfigures_the_toplevel() {
    let server = common::spawn_server("twl-resize", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.toplevel_maximized(100, 50, 0xFF123456);
    c.wait("first configure", |a| a.has("tl.configure 200 100"));
    server.tx.send(Input::Window { ptr: 0, width: 300, height: 150, scale: 120 }).unwrap();
    c.wait("resized configure", |a| a.has("tl.configure 300 150"));
    server.alive();
}

/// Events newer than the bound wl_seat version must not be sent (toolkits with old listener tables abort on them).
#[test]
fn seat_events_follow_the_bound_version() {
    use twl_core::Input;
    for (name, ver, newer_expected) in [("twl-seat-v1", 1u32, false), ("twl-seat-v7", 7, true)] {
        let server = common::spawn_server(name, (200, 100), false);
        let mut c = common::Client::connect_seat_version(&server, false, ver);
        c.toplevel_filling(100, 50, 0xFF202020);
        c.wait("keyboard focus", |a| a.has("kb.enter"));
        server.tx.send(Input::PointerMotion { time: 1, x: 70.0, y: 35.0 }).unwrap();
        c.wait("pointer", |a| a.has("ptr.motion"));
        for ev in ["ptr.frame", "kb.repeat", "seat.name"] {
            assert_eq!(c.app.has(ev), newer_expected, "{ev} at wl_seat v{ver}: {:?}", c.app.log);
        }
        server.alive();
    }
}

/// Output scale: configure uses logical units, wl_output announces the scale, pointer input in pixels is divided by it
/// and a smaller window is centred.
#[test]
fn output_scale_and_centering() {
    let server = common::spawn_server("twl-scale", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    server.tx.send(Input::Window { ptr: 0, width: 400, height: 200, scale: 240 }).unwrap();
    c.wait("scaled configure", |a| a.has("output.scale 2"));
    // 400x200 px at scale 2 = 200x100 logical; a 100x50 window (buffer scale 1) is centred at (50, 25)
    c.toplevel_filling(100, 50, 0xFF303030);
    c.wait("keyboard focus", |a| a.has("kb.enter"));
    // pixel (140, 70) = logical (70, 35) = window-local (20, 10)
    server.tx.send(Input::PointerMotion { time: 1, x: 140.0, y: 70.0 }).unwrap();
    c.wait("pointer", |a| a.has("ptr.enter 20 10"));
    server.alive();
}

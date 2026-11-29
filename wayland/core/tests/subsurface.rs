//! wl_subcompositor: position, stacking order and hit testing of subsurfaces.
mod common;
use twl_core::Input;

#[test]
fn gpu_subsurface_is_drawn_at_its_position_and_can_go_below() {
    let server = common::spawn_server("twl-sub-gpu", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel(100, 50, 0xFF0000FF); // blue parent, centred: origin (14, 39)
    let sub = c.plain_surface();
    let rel = c.subcompositor.clone().expect("subcompositor").get_subsurface(&sub, &win.surface, &c.qh(), ());
    rel.set_position(10, 5); // lands at (24, 44), 20x20 green
    c.attach(&sub, 20, 20, 0xFF00FF00);
    c.attach(&win.surface, 100, 50, 0xFF0000FF); // parent commit

    let pixel = |c: &mut common::Client, x: usize, y: usize| -> [u8; 4] {
        c.pump();
        let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("frame");
        let i = (y * w as usize + x) * 4;
        px[i..i + 4].try_into().unwrap()
    };
    assert_eq!(pixel(&mut c, 30, 50), [0x00, 0xFF, 0x00, 0xFF], "inside the subsurface: green (BGRA)");
    assert_eq!(pixel(&mut c, 100, 60), [0xFF, 0x00, 0x00, 0xFF], "parent only: blue");

    // below the (opaque) parent the subsurface is hidden
    rel.place_below(&win.surface);
    c.attach(&win.surface, 100, 50, 0xFF0000FF);
    assert_eq!(pixel(&mut c, 30, 50), [0xFF, 0x00, 0x00, 0xFF], "subsurface below the parent: blue shows");
    server.alive();
}

#[test]
fn pointer_enters_the_subsurface_with_its_own_coordinates() {
    let server = common::spawn_server("twl-sub-hit", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel(100, 50, 0xFF202020); // origin (50, 25)
    let sub = c.plain_surface();
    let rel = c.subcompositor.clone().expect("subcompositor").get_subsurface(&sub, &win.surface, &c.qh(), ());
    rel.set_position(10, 5);
    c.attach(&sub, 20, 20, 0xFFFFFFFF);
    c.attach(&win.surface, 100, 50, 0xFF202020);
    c.wait("kb", |a| a.has("kb.enter"));
    // logical (63, 34) = parent-local (13, 9) = subsurface-local (3, 4)
    server.tx.send(Input::PointerMotion { time: 1, x: 63.0, y: 34.0 }).unwrap();
    c.wait("enter on the subsurface", |a| a.has("ptr.enter 3 4"));
    server.alive();
}

#[test]
fn bad_subsurface_requests_are_protocol_errors() {
    let server = common::spawn_server("twl-sub-err", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let s = c.plain_surface();
    let _ = c.subcompositor.clone().unwrap().get_subsurface(&s, &s, &c.qh(), ()); // its own parent
    assert!(c.queue.roundtrip(&mut c.app).is_err());
    server.alive();
}

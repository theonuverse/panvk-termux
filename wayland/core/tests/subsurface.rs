//! wl_subcompositor: position, stacking order and hit testing of subsurfaces.
mod common;
use twl_core::Input;

#[test]
fn gpu_subsurface_is_drawn_at_its_position_and_can_go_below() {
    let server = common::spawn_server("twl-sub-gpu", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF0000FF); // blue parent, centred: origin (14, 39)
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
    let win = c.toplevel_filling(100, 50, 0xFF202020); // origin (50, 25)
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

fn sub_of(c: &mut common::Client, parent: &wayland_client::protocol::wl_surface::WlSurface, pos: (i32, i32), size: (i32, i32), argb: u32) -> (wayland_client::protocol::wl_surface::WlSurface, wayland_client::protocol::wl_subsurface::WlSubsurface) {
    let s = c.plain_surface();
    let rel = c.subcompositor.clone().expect("subcompositor").get_subsurface(&s, parent, &c.qh(), ());
    rel.set_position(pos.0, pos.1);
    c.attach(&s, size.0, size.1, argb);
    (s, rel)
}

fn mapped_parent(server: &common::Server) -> (common::Client, common::Window) {
    let mut c = common::Client::connect(server, false);
    let w = c.toplevel_filling(100, 50, 0xFF202020); // origin (50, 25) in a 200x100 output
    c.wait("mapped", |a| a.has("kb.enter"));
    (c, w)
}

#[test]
fn nested_subsurface_positions_accumulate() {
    let server = common::spawn_server("twl-sub-nest", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let (child, _) = sub_of(&mut c, &w.surface, (10, 5), (40, 20), 0xFF303030); // abs (60, 30)
    let _grand = sub_of(&mut c, &child, (5, 5), (10, 10), 0xFFFFFFFF); // abs (65, 35)
    c.attach(&child, 40, 20, 0xFF303030);
    c.attach(&w.surface, 100, 50, 0xFF202020);
    server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 68.0, y: 37.0 }).unwrap();
    c.wait("pointer on the grandchild", |a| a.has("ptr.enter 3 2"));
    server.alive();
}

#[test]
fn sibling_order_decides_who_gets_the_pointer() {
    let server = common::spawn_server("twl-sub-sib", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let (_a, rel_a) = sub_of(&mut c, &w.surface, (10, 5), (30, 20), 0xFF303030); // abs (60,30)-(90,50)
    let (b, _rel_b) = sub_of(&mut c, &w.surface, (20, 5), (30, 20), 0xFF404040); // abs (70,30)-(100,50), created later: above
    c.attach(&w.surface, 100, 50, 0xFF202020);
    // (75, 35) overlaps both: b is above a. b-local = (5, 5)
    server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 75.0, y: 35.0 }).unwrap();
    c.wait("b is on top", |x| x.has("ptr.enter 5 5"));

    // a goes above b: the same point is now a-local (15, 5)
    rel_a.place_above(&b);
    c.attach(&w.surface, 100, 50, 0xFF202020);
    server.tx.send(twl_core::Input::PointerMotion { time: 2, x: 75.0, y: 35.0 }).unwrap();
    server.tx.send(twl_core::Input::PointerMotion { time: 3, x: 76.0, y: 35.0 }).unwrap();
    c.wait("a is on top: a-local (15, 5)", |x| x.has("ptr.enter 15 5"));
    server.alive();
}

#[test]
fn pointer_moving_between_parent_and_child_leaves_and_enters_in_order() {
    let server = common::spawn_server("twl-sub-move", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let _child = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF303030); // abs (60,30)-(80,50)
    c.attach(&w.surface, 100, 50, 0xFF202020);
    server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 55.0, y: 28.0 }).unwrap(); // parent-local (5, 3)
    c.wait("on the parent", |a| a.has("ptr.enter 5 3"));
    server.tx.send(twl_core::Input::PointerMotion { time: 2, x: 63.0, y: 34.0 }).unwrap(); // child-local (3, 4)
    c.wait("on the child", |a| a.has("ptr.enter 3 4"));
    common::assert_order(&c.app.log, &["ptr.enter 5 3", "ptr.leave", "ptr.enter 3 4"]);
    server.alive();
}

#[test]
fn a_subsurface_input_region_lets_the_pointer_fall_through_to_the_parent() {
    let server = common::spawn_server("twl-sub-region", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let (child, _) = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF303030); // abs (60,30)-(80,50)
    let region = c.compositor_create_region(0, 0, 10, 20); // only the left half takes input
    child.set_input_region(Some(&region));
    c.attach(&child, 20, 20, 0xFF303030);
    c.attach(&w.surface, 100, 50, 0xFF202020);
    server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 75.0, y: 40.0 }).unwrap(); // child-local (15, 10): outside the region
    c.wait("the parent gets it: parent-local (25, 15)", |a| a.has("ptr.enter 25 15"));
    server.alive();
}

#[test]
fn a_cycle_of_subsurfaces_is_a_protocol_error() {
    let server = common::spawn_server("twl-sub-cycle", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let (a, b) = (c.plain_surface(), c.plain_surface());
    let sc = c.subcompositor.clone().unwrap();
    let _ab = sc.get_subsurface(&a, &b, &c.qh(), ()); // a is a child of b
    c.pump();
    let _ba = sc.get_subsurface(&b, &a, &c.qh(), ()); // b a child of a: a cycle
    assert!(c.queue.roundtrip(&mut c.app).is_err());
    server.alive();
}

#[test]
fn destroying_the_parent_first_leaves_the_compositor_running() {
    let server = common::spawn_server("twl-sub-orphan", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let (_child, _rel) = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF303030);
    w.toplevel.as_ref().unwrap().destroy();
    w.xdg.destroy();
    w.surface.destroy();
    c.pump();
    // a new client can still map a window
    let mut d = common::Client::connect(&server, false);
    d.toplevel_filling(100, 50, 0xFF404040);
    d.wait("a new window maps", |a| a.has("kb.enter"));
    server.alive();
}

#[test]
fn frame_callbacks_work_on_a_subsurface() {
    let server = common::spawn_server("twl-sub-frame", (200, 100), false);
    let (mut c, w) = mapped_parent(&server);
    let (child, _) = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF303030); // sub_of waits for the callback
    c.app.frame_done = false;
    c.attach(&child, 20, 20, 0xFF404040); // waits for a second callback
    server.alive();
}

#[test]
fn gpu_desync_subsurface_commit_shows_without_a_parent_commit() {
    let server = common::spawn_server("twl-sub-desync", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFF0000FF); // origin (14, 39)
    let (child, rel) = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF00FF00); // abs (24, 44)
    rel.set_desync();
    c.attach(&child, 20, 20, 0xFFFF0000); // red, no parent commit
    c.pump();
    let (width, _, px) = server.snapshot.lock().unwrap().clone().expect("frame");
    let i = (50 * width as usize + 30) * 4;
    assert_eq!(&px[i..i + 4], &[0x00, 0x00, 0xFF, 0xFF], "desync: the child's own commit is visible at once (red, BGRA)");
    server.alive();
}

#[test]
#[ignore = "gap: sync subsurfaces are not cached until the parent commits (treated as desync)"]
fn gpu_sync_subsurface_commit_waits_for_the_parent() {
    let server = common::spawn_server("twl-sub-sync", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFF0000FF);
    let (child, rel) = sub_of(&mut c, &w.surface, (10, 5), (20, 20), 0xFF00FF00);
    rel.set_sync();
    c.attach(&child, 20, 20, 0xFFFF0000); // cached
    c.pump();
    let (width, _, px) = server.snapshot.lock().unwrap().clone().expect("frame");
    let i = (50 * width as usize + 30) * 4;
    assert_eq!(&px[i..i + 4], &[0x00, 0xFF, 0x00, 0xFF], "sync: still the old green until the parent commits");
    server.alive();
}

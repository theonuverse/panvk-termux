//! relative pointer and pointer constraints (lock, confine).
mod common;
use twl_core::Input;
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::Lifetime;

fn count(c: &common::Client, prefix: &str) -> usize {
    c.app.log.iter().filter(|l| l.starts_with(prefix)).count()
}

fn motion(tx: &twl_core::Sender<Input>, x: f64, y: f64) {
    tx.send(Input::PointerMotion { time: 1, x, y }).unwrap();
}

#[test]
fn relative_motion_lock_and_confine() {
    let server = common::spawn_server("twl-ptr", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF181818); // origin (50, 25)
    c.wait("kb", |a| a.has("kb.enter"));
    let pointer = c.app.pointer.clone().expect("wl_pointer");
    let _rel = c.rel_mgr.clone().expect("relative pointer manager").get_relative_pointer(&pointer, &c.qh(), ());

    // entering the surface gives no bogus delta; moving inside gives the difference
    motion(&server.tx, 70.0, 35.0);
    c.wait("enter", |a| a.has("ptr.enter 20 10"));
    assert_eq!(count(&c, "rel "), 0);
    motion(&server.tx, 75.0, 38.0);
    c.wait("relative", |a| a.has("rel 5 3"));

    // locked: the pointer does not move (no absolute motion) but relative motion continues
    let lock = c.constraints.clone().unwrap().lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    let motions = count(&c, "ptr.motion");
    motion(&server.tx, 90.0, 40.0);
    c.wait("relative while locked", |a| a.has("rel 15 2"));
    assert_eq!(count(&c, "ptr.motion"), motions, "no absolute motion while locked");
    lock.destroy();
    c.pump();

    // confined to a 10x10 region at the surface's top-left: motion outside is dropped, inside is delivered
    let region = c.compositor_create_region(0, 0, 10, 10);
    let _cp = c.constraints.clone().unwrap().confine_pointer(&win.surface, &pointer, Some(&region), Lifetime::Persistent, &c.qh(), ());
    c.wait("confined", |a| a.has("confine.confined"));
    let motions = count(&c, "ptr.motion");
    motion(&server.tx, 150.0, 70.0); // outside the region
    motion(&server.tx, 58.0, 32.0); // surface-local (8, 7): inside
    c.wait("inside the region", |a| a.has("ptr.motion 8 7"));
    assert_eq!(count(&c, "ptr.motion"), motions + 1, "the motion outside the region was dropped");
    server.alive();
}

#[test]
fn a_second_constraint_on_the_same_surface_is_an_error() {
    let server = common::spawn_server("twl-ptr-twice", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    let pointer = c.app.pointer.clone().unwrap();
    let pc = c.constraints.clone().unwrap();
    let _first = pc.lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    let _second = pc.confine_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "already_constrained must be a protocol error");
    server.alive();
}

/// A surface that appears under a stationary pointer gets the pointer focus without the pointer moving (a desktop that starts under it).
#[test]
fn a_surface_mapping_under_a_stationary_pointer_gets_the_focus() {
    let server = common::spawn_server("twl-ptr-refocus", (200, 100), false);
    server.tx.send(Input::PointerMotion { time: 1, x: 100.0, y: 50.0 }).unwrap();
    let mut c = common::Client::connect(&server, false);
    let _w = c.toplevel_filling(100, 50, 0xFF202020); // centred: covers (50,25)..(150,75), the pointer is inside
    c.wait("the pointer enters without moving", |a| a.has("ptr.enter 50 25"));
    server.alive();
}

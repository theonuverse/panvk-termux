//! Android's captured pointer (View.requestPointerCapture): the compositor asks for capture while a lock/confine is active, and the
//! unbounded deltas it delivers (Input::PointerRelative, output pixels) become zwp_relative_pointer_v1 motion.
mod common;
use twl_core::Input;
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::Lifetime;

fn rel(tx: &twl_core::Sender<Input>, dx: f64, dy: f64) {
    tx.send(Input::PointerRelative { time: 1, dx, dy }).unwrap();
}

fn calls(c: &std::sync::Arc<std::sync::Mutex<Vec<bool>>>) -> Vec<bool> {
    c.lock().unwrap().clone()
}

/// A client with a pointer, a relative pointer, and the pointer inside its window (origin (50, 25) in the 200x100 output).
fn ready(name: &'static str) -> (common::Server, common::Client, common::Window, std::sync::Arc<std::sync::Mutex<Vec<bool>>>, wayland_client::protocol::wl_pointer::WlPointer) {
    let (server, cap) = common::spawn_capture_server(name, (200, 100));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    let pointer = c.app.pointer.clone().expect("wl_pointer");
    let _ = c.rel_mgr.clone().unwrap().get_relative_pointer(&pointer, &c.qh(), ());
    server.tx.send(Input::PointerMotion { time: 1, x: 100.0, y: 50.0 }).unwrap();
    c.wait("pointer enter", |a| a.has("ptr.enter 50 25"));
    (server, c, win, cap, pointer)
}

#[test]
fn capture_is_requested_while_a_lock_or_confine_is_active() {
    let (server, mut c, win, cap, pointer) = ready("twl-cap-request");
    assert!(calls(&cap).is_empty(), "no capture without a constraint");
    let lock = c.constraints.clone().unwrap().lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    assert_eq!(calls(&cap), [true]);
    lock.destroy();
    c.pump();
    let t = std::time::Instant::now();
    while calls(&cap).len() < 2 && t.elapsed().as_secs() < 2 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(calls(&cap), [true, false], "released when the client destroys the lock");

    let _cp = c.constraints.clone().unwrap().confine_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("confined", |a| a.has("confine.confined"));
    assert_eq!(calls(&cap), [true, false, true]);
    server.alive();
}

#[test]
fn capture_ends_when_the_pointer_leaves_the_constrained_surface() {
    let (server, mut c, win, cap, pointer) = ready("twl-cap-leave");
    // confine to the surface, then lose pointer focus by dropping the window under the pointer: the client disconnects
    let _l = c.constraints.clone().unwrap().lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    assert_eq!(calls(&cap), [true]);
    c.disconnect();
    let t = std::time::Instant::now();
    while calls(&cap).len() < 2 && t.elapsed().as_secs() < 2 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(calls(&cap), [true, false], "a dead client's lock does not keep the pointer captured");
    server.alive();
}

#[test]
fn captured_deltas_become_unbounded_relative_motion_while_locked() {
    let (server, mut c, win, _cap, pointer) = ready("twl-cap-lock");
    let _l = c.constraints.clone().unwrap().lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    let motions = c.count("ptr.motion");
    // far more than the 200x100 screen in one direction: nothing clamps, the pointer never moves
    for _ in 0..50 {
        rel(&server.tx, 40.0, -30.0);
    }
    c.wait("all deltas", |a| a.count("rel 40 -30") == 50);
    assert_eq!(c.count("ptr.motion"), motions, "no absolute motion while locked");
    // the lock survives it: a normal absolute event is still ignored
    server.tx.send(Input::PointerMotion { time: 2, x: 10.0, y: 10.0 }).unwrap();
    rel(&server.tx, 1.0, 2.0);
    c.wait("still locked", |a| a.has("rel 1 2"));
    assert_eq!(c.count("ptr.motion"), motions);
    server.alive();
}

#[test]
fn captured_deltas_are_divided_by_the_output_scale() {
    let (server, mut c, win, _cap, pointer) = ready("twl-cap-scale");
    server.tx.send(Input::Window { ptr: 0, width: 400, height: 200, scale: 240 }).unwrap(); // logical 200x100 again, scale 2.0
    c.wait("scale", |a| a.has("output.scale 2"));
    let _l = c.constraints.clone().unwrap().lock_pointer(&win.surface, &pointer, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    rel(&server.tx, 10.0, -6.0); // pixels
    c.wait("logical delta", |a| a.has("rel 5 -3"));
    server.alive();
}

#[test]
fn without_a_constraint_captured_deltas_move_the_pointer_and_stop_at_the_screen_edge() {
    let (server, mut c, _win, _cap, _pointer) = ready("twl-cap-free");
    rel(&server.tx, 5.0, 3.0);
    c.wait("moved", |a| a.has("ptr.motion 55 28"));
    c.wait("and reported", |a| a.has("rel 5 3"));
    // a huge delta runs into the edge of the output: the pointer leaves the 100x50 window at the right, and keeps its place
    rel(&server.tx, 100000.0, 0.0);
    c.wait("leaves the window", |a| a.has("ptr.leave"));
    // the pointer sits at the right edge (x = 199), not 100000 away: a short move back lands inside the window again
    rel(&server.tx, -60.0, 0.0);
    c.wait("re-enters at 139 - 50 = 89", |a| a.has("ptr.enter 89 28"));
    server.alive();
}

#[test]
fn a_confine_keeps_captured_motion_inside_its_region() {
    let (server, mut c, win, _cap, pointer) = ready("twl-cap-confine");
    let region = c.compositor_create_region(0, 0, 100, 50);
    let _cp = c.constraints.clone().unwrap().confine_pointer(&win.surface, &pointer, Some(&region), Lifetime::Persistent, &c.qh(), ());
    c.wait("confined", |a| a.has("confine.confined"));
    let motions = c.count("ptr.motion");
    rel(&server.tx, 1000.0, 0.0); // would leave the window: dropped
    rel(&server.tx, 4.0, 0.0); // inside: delivered (from (50, 25))
    c.wait("inside", |a| a.has("ptr.motion 54 25"));
    assert_eq!(c.count("ptr.motion"), motions + 1);
    server.alive();
}

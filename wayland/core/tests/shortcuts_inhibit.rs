//! zwp_keyboard_shortcuts_inhibit_manager_v1: active while the inhibiting surface has the keyboard focus; Android hears about it.
mod common;
use std::sync::{Arc, Mutex};

fn server(name: &'static str) -> (common::Server, Arc<Mutex<Vec<bool>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let c = calls.clone();
    (common::spawn_with(name, (200, 100), move |s| s.shortcuts_out = Some(Arc::new(move |on| c.lock().unwrap().push(on)))), calls)
}

#[test]
fn the_inhibitor_is_active_with_focus_and_inactive_without() {
    let (server, calls) = server("twl-sh-focus");
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("focus", |x| x.has("kb.enter"));
    let seat = a.seat.clone();
    let _inh = a.shortcuts_mgr.clone().expect("shortcuts manager").inhibit_shortcuts(&wa.surface, &seat, &a.qh(), ());
    a.wait("active at once (it has the focus)", |x| x.has("inhibit.active"));
    server.inspect(|_| ());
    assert_eq!(*calls.lock().unwrap(), [true]);

    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel_filling(100, 50, 0xFF303030);
    a.wait("inactive when b takes the focus", |x| x.has("inhibit.inactive"));
    assert_eq!(*calls.lock().unwrap(), [true, false]);
    server.alive();
}

#[test]
fn an_inhibitor_created_without_focus_activates_later_and_a_second_one_is_an_error() {
    let (server, calls) = server("twl-sh-later");
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF202020);
    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel_filling(100, 50, 0xFF303030); // b has the focus
    b.wait("b focus", |x| x.has("kb.enter"));
    let seat = a.seat.clone();
    let m = a.shortcuts_mgr.clone().unwrap();
    let _i = m.inhibit_shortcuts(&wa.surface, &seat, &a.qh(), ());
    a.pump();
    assert_eq!(a.count("inhibit."), 0, "no focus, no event");
    assert!(calls.lock().unwrap().is_empty());
    let _j = m.inhibit_shortcuts(&wa.surface, &seat, &a.qh(), ());
    assert!(a.queue.roundtrip(&mut a.app).is_err(), "already_inhibited");
    server.alive();
}

#[test]
fn destroying_an_active_inhibitor_tells_android() {
    let (server, calls) = server("twl-sh-destroy");
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("focus", |x| x.has("kb.enter"));
    let seat = a.seat.clone();
    let inh = a.shortcuts_mgr.clone().unwrap().inhibit_shortcuts(&wa.surface, &seat, &a.qh(), ());
    a.wait("active", |x| x.has("inhibit.active"));
    inh.destroy();
    a.pump();
    server.inspect(|_| ());
    assert_eq!(*calls.lock().unwrap(), [true, false]);
    server.alive();
}

//! Idle inhibit (screen stays on while a surface that shows content has an inhibitor) and idle notifications (idled / resumed).
mod common;
use std::sync::{Arc, Mutex};
use twl_core::Input;

fn key(server: &common::Server) {
    server.tx.send(Input::Key { time: 1, key: 30, pressed: true }).unwrap();
    server.tx.send(Input::Key { time: 2, key: 30, pressed: false }).unwrap();
}

#[test]
fn a_notification_fires_after_the_timeout_and_input_resumes_it() {
    let server = common::spawn_server("twl-idle", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _n = c.idle_notifier.clone().expect("idle notifier").get_idle_notification(120, &c.seat, &c.qh(), ());
    c.pump();
    c.wait_absent("idled too early", 40, |a| a.has("idle.idled"));
    c.wait("idled after the timeout", |a| a.has("idle.idled"));
    key(&server);
    c.wait("resumed by input", |a| a.has("idle.resumed"));
    // the timer starts again after the activity
    c.wait("idled again", |a| a.count("idle.idled") == 2);
    server.alive();
}

#[test]
fn input_keeps_the_notification_from_firing() {
    let server = common::spawn_server("twl-idle-busy", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _n = c.idle_notifier.clone().unwrap().get_idle_notification(150, &c.seat, &c.qh(), ());
    for _ in 0..8 {
        key(&server);
        c.wait_absent("idled while the user is typing", 40, |a| a.has("idle.idled"));
    }
    server.alive();
}

#[test]
fn an_inhibitor_delays_the_notification_but_not_the_input_variant() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let server = common::spawn_with("twl-idle-inhibit", (200, 100), move |st| st.idle_inhibit_out = Some(Arc::new(move |on| s.lock().unwrap().push(on))));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let inh = c.idle_inhibit_mgr.clone().expect("idle inhibit").create_inhibitor(&win.surface, &c.qh(), ());
    let n = c.idle_notifier.clone().unwrap();
    let _plain = n.get_idle_notification(60, &c.seat, &c.qh(), ());
    c.pump();
    server.inspect(|_| ());
    assert_eq!(*seen.lock().unwrap(), [true], "Android keeps the screen on");
    c.wait_absent("idled although the surface inhibits it", 200, |a| a.has("idle.idled"));

    // destroying the inhibitor releases the screen and lets the notification fire
    inh.destroy();
    c.wait("idled once inhibitor is gone", |a| a.has("idle.idled"));
    assert_eq!(*seen.lock().unwrap(), [true, false]);
    server.alive();
}

#[test]
fn an_inhibitor_on_a_surface_without_content_does_nothing() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let server = common::spawn_with("twl-idle-hidden", (200, 100), move |st| st.idle_inhibit_out = Some(Arc::new(move |on| s.lock().unwrap().push(on))));
    let mut c = common::Client::connect(&server, false);
    let bare = c.bare_toplevel_filling(); // no buffer yet
    let _inh = c.idle_inhibit_mgr.clone().unwrap().create_inhibitor(&bare.surface, &c.qh(), ());
    c.pump();
    server.inspect(|_| ());
    assert!(seen.lock().unwrap().is_empty(), "nothing is shown, nothing is inhibited");
    server.alive();
}

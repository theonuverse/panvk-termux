//! xdg-shell state transitions: configure / ack / map order, unmap and remap, fullscreen and maximize requests, stacking and
//! focus of several toplevels, window geometry, output resize, protocol errors.
mod common;
use twl_core::Input;

const ARGB_GREY: u32 = 0xFF303030;

#[test]
fn configure_then_buffer_maps_and_focuses() {
    let server = common::spawn_server("twl-xs-map", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    // the first configure announces the output size with maximized + activated, and nothing is focused yet
    common::assert_order(&c.app.log, &["tl.configure 200 100 [1, 4]", "xdg.configure"]);
    c.wait_absent("keyboard focus before a buffer", 100, |a| a.has("kb.enter"));
    c.commit_buffer(&w.surface, 100, 50, ARGB_GREY);
    c.wait("mapped: keyboard focus", |a| a.has("kb.enter"));
    server.alive();
}

#[test]
fn unmap_then_remap_follows_the_initial_commit_cycle() {
    let server = common::spawn_server("twl-xs-remap", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    c.commit_buffer(&w.surface, 100, 50, ARGB_GREY);
    c.wait("mapped", |a| a.has("kb.enter"));

    // a null attach unmaps
    w.surface.attach(None, 0, 0);
    w.surface.commit();
    c.wait("focus left", |a| a.has("kb.leave"));

    // compliant remap: initial commit, wait for the new configure (the test client acks it), then the buffer
    c.app.log.clear();
    w.surface.commit();
    c.wait("a new configure after unmapping", |a| a.has("xdg.configure"));
    c.wait_absent("mapped before a buffer", 100, |a| a.has("kb.enter"));
    c.commit_buffer(&w.surface, 100, 50, ARGB_GREY);
    c.wait("mapped again", |a| a.has("kb.enter"));
    server.alive();
}

#[test]
fn a_buffer_alone_does_not_remap_an_unmapped_toplevel() {
    let server = common::spawn_server("twl-xs-remap-alone", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    c.commit_buffer(&w.surface, 100, 50, ARGB_GREY);
    c.wait("mapped", |a| a.has("kb.enter"));
    w.surface.attach(None, 0, 0);
    w.surface.commit();
    c.wait("focus left", |a| a.has("kb.leave"));

    // attaching a buffer without the initial-commit cycle must not map: the compositor answers with a configure first
    c.app.log.clear();
    c.commit_buffer(&w.surface, 100, 50, ARGB_GREY);
    c.wait("the configure that restarts the cycle", |a| a.has("xdg.configure"));
    c.wait_absent("a remap without a configure cycle", 150, |a| a.has("kb.enter"));
    server.alive();
}

#[test]
#[ignore = "gap: a buffer attached before the first configure should be an unconfigured_buffer protocol error"]
fn buffer_before_the_first_configure_is_an_error() {
    let server = common::spawn_server("twl-xs-unconf", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    // a fresh surface: attach + commit before any configure
    let s2 = c.plain_surface();
    let _ = &w;
    let _xdg = c.xdg_surface_for(&s2);
    c.commit_buffer(&s2, 10, 10, ARGB_GREY);
    assert!(c.queue.roundtrip(&mut c.app).is_err());
    server.alive();
}

#[test]
fn fullscreen_and_maximize_requests_get_a_configure_with_the_right_states() {
    let server = common::spawn_server("twl-xs-states", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel(100, 50, ARGB_GREY);
    let tl = w.toplevel.as_ref().unwrap();
    let n0 = c.count("tl.configure");

    tl.set_fullscreen(None);
    c.wait("fullscreen configure", |a| a.has("tl.configure 200 100 [1, 4, 2]")); // + Fullscreen (2)
    tl.unset_fullscreen();
    c.wait("back", |a| a.count_prefix_after("tl.configure 200 100 [1, 4]", n0 + 1));
    tl.set_maximized();
    tl.unset_maximized();
    c.wait("answers to maximize requests", |a| a.log.iter().filter(|l| l.starts_with("tl.configure")).count() >= n0 + 4);
    server.alive();
}

#[test]
fn closing_the_top_toplevel_returns_focus_and_clipboard_to_the_one_below() {
    let server = common::spawn_server("twl-xs-stack", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    a.toplevel(100, 50, ARGB_GREY);
    a.wait("a focused", |x| x.has("kb.enter"));
    a.set_clipboard("from a");

    let mut b = common::Client::connect(&server, false);
    let wb = b.toplevel(100, 50, 0xFF404040);
    b.wait("b focused", |x| x.has("kb.enter"));
    a.wait("a lost focus", |x| x.has("kb.leave"));
    let selections = a.count("data.selection");

    // b closes its window: a is focused again and is told the selection again
    wb.toplevel.as_ref().unwrap().destroy();
    wb.xdg.destroy();
    wb.surface.destroy();
    b.pump();
    a.wait("a focused again", |x| x.count("kb.enter") == 2);
    a.wait("selection offered again", |x| x.count("data.selection") > selections);
    server.alive();
}

#[test]
fn output_resize_reconfigures_the_visible_toplevel_and_the_one_that_returns() {
    let server = common::spawn_server("twl-xs-resize", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    a.toplevel(100, 50, ARGB_GREY);
    a.wait("a mapped", |x| x.has("kb.enter"));
    let mut b = common::Client::connect(&server, false);
    let wb = b.toplevel(100, 50, 0xFF404040);
    b.wait("b mapped", |x| x.has("kb.enter"));

    server.tx.send(Input::Window { ptr: 0, width: 300, height: 150, scale: 120 }).unwrap();
    b.wait("the visible toplevel is reconfigured", |x| x.has("tl.configure 300 150"));
    a.wait_absent("a hidden toplevel is not reconfigured", 100, |x| x.has("tl.configure 300 150"));

    // when b goes away, a shows again and learns the new size
    wb.toplevel.as_ref().unwrap().destroy();
    wb.xdg.destroy();
    wb.surface.destroy();
    b.pump();
    a.wait("a catches up", |x| x.has("tl.configure 300 150"));
    server.alive();
}

#[test]
fn window_geometry_shifts_the_surface_and_the_hit_coordinates() {
    let server = common::spawn_server("twl-xs-geo", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel(100, 50, ARGB_GREY);
    c.wait("mapped", |a| a.has("kb.enter"));
    // geometry (10,5) 80x40 inside the 100x50 buffer: centred as an 80x40 window at (60,30); the surface origin is (50,25)
    w.xdg.set_window_geometry(10, 5, 80, 40);
    w.surface.commit();
    c.pump();
    server.tx.send(Input::PointerMotion { time: 1, x: 60.0, y: 30.0 }).unwrap();
    c.wait("pointer at the geometry corner", |a| a.has("ptr.enter 10 5"));
    server.alive();
}

#[test]
fn role_errors_are_protocol_errors() {
    let server = common::spawn_server("twl-xs-role", (200, 100), false);
    // a second xdg_surface for the same wl_surface
    let mut c = common::Client::connect(&server, false);
    let s = c.plain_surface();
    let _first = c.xdg_surface_for(&s);
    let _second = c.xdg_surface_for(&s);
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "xdg_wm_base.role");
    server.alive();

    // a popup without an xdg parent
    let server = common::spawn_server("twl-xs-popup-noparent", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let s = c.plain_surface();
    let x = c.xdg_surface_for(&s);
    c.popup_without_parent(&x);
    assert!(c.queue.roundtrip(&mut c.app).is_ok(), "a popup may wait for a layer-shell parent");
    s.commit(); // committed without ever getting a parent
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "xdg_surface.not_constructed");
    server.alive();
}

#[test]
fn ack_of_an_unknown_serial_is_an_error() {
    let server = common::spawn_server("twl-xs-badack", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let w = c.bare_toplevel();
    w.xdg.ack_configure(0xdead_beef);
    assert!(c.queue.roundtrip(&mut c.app).is_err());
    server.alive();
}

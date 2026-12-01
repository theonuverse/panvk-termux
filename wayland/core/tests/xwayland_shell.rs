//! xwayland_shell_v1: a surface gets the X11 window role and one serial, which the compositor can look up (what the window manager does).
mod common;

#[test]
fn a_surface_takes_a_serial_once_and_the_compositor_can_find_it() {
    let server = common::spawn_server("twl-xwl", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let surface = c.plain_surface();
    let xs = c.xwl_shell.clone().expect("xwayland shell").get_xwayland_surface(&surface, &c.qh(), ());
    xs.set_serial(0x1234_5678, 0x9);
    c.queue.roundtrip(&mut c.app).unwrap();
    assert!(server.inspect(|s| s.xwayland_surface_for_serial(0x9_1234_5678).is_some()), "the serial is known to the compositor");
    assert!(server.inspect(|s| s.xwayland_surface_for_serial(0x9_1234_5679).is_none()), "another serial is not");
    server.alive();
}

#[test]
fn a_second_serial_on_the_same_surface_is_an_error() {
    let server = common::spawn_server("twl-xwl-twice", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let surface = c.plain_surface();
    let xs = c.xwl_shell.clone().unwrap().get_xwayland_surface(&surface, &c.qh(), ());
    xs.set_serial(1, 0);
    xs.set_serial(2, 0);
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "already_associated");
    server.alive();
}

#[test]
fn two_surfaces_cannot_share_a_serial() {
    let server = common::spawn_server("twl-xwl-dup", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let a = c.plain_surface();
    let b = c.plain_surface();
    let shell = c.xwl_shell.clone().unwrap();
    shell.get_xwayland_surface(&a, &c.qh(), ()).set_serial(7, 0);
    shell.get_xwayland_surface(&b, &c.qh(), ()).set_serial(7, 0);
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "invalid_serial");
    server.alive();
}

#[test]
fn a_surface_with_a_role_cannot_become_an_x11_window() {
    let server = common::spawn_server("twl-xwl-role", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.bare_toplevel_filling();
    c.xwl_shell.clone().unwrap().get_xwayland_surface(&win.surface, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "role");
    server.alive();
}

#[test]
fn an_x11_surface_cannot_take_a_second_xwayland_surface() {
    let server = common::spawn_server("twl-xwl-again", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let surface = c.plain_surface();
    let shell = c.xwl_shell.clone().unwrap();
    shell.get_xwayland_surface(&surface, &c.qh(), ());
    shell.get_xwayland_surface(&surface, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "role");
    server.alive();
}

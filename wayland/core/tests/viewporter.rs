//! wp_viewporter: destination size changes the surface (hit area), source rectangle + destination change the picture.
mod common;
use twl_core::Input;

#[test]
fn destination_size_scales_the_hit_area() {
    let server = common::spawn_server("twl-vp-hit", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    // the viewport is set before the first buffer: the window is placed (centred) at its final size
    let win = c.bare_toplevel_filling();
    let vp = c.viewporter.clone().expect("viewporter").get_viewport(&win.surface, &c.qh(), ());
    vp.set_destination(200, 100);
    c.attach(&win.surface, 100, 50, 0xFF404040); // commit applies it
    c.wait("kb", |a| a.has("kb.enter"));
    // without the viewport a 100x50 window would end at x=150
    server.tx.send(Input::PointerMotion { time: 1, x: 190.0, y: 90.0 }).unwrap();
    c.wait("pointer inside the scaled surface", |a| a.has("ptr.motion 190 90"));
    server.alive();
}

#[test]
fn gpu_crop_and_scale_reach_the_framebuffer() {
    let server = common::spawn_server("twl-vp-gpu", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    // the viewport is set before the first buffer: the window is placed (centred) at its final size
    let win = c.bare_toplevel_filling();
    let vp = c.viewporter.clone().expect("viewporter").get_viewport(&win.surface, &c.qh(), ());
    vp.set_source(0.0, 0.0, 50.0, 50.0); // the red left half only
    vp.set_destination(64, 64);
    c.attach_halves(&win.surface, 100, 50, 0xFFFF0000, 0xFF0000FF);

    let (w, h, px) = server.snapshot.lock().unwrap().clone().expect("frame");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!((w, h), (128, 128));
    // 64x64 centred in 128x128: origin (32, 32). Left and right part of it are both red (the blue half is cropped away).
    assert_eq!(at(40, 60), [0x00, 0x00, 0xFF, 0xFF], "left of the scaled window: red (BGRA)");
    assert_eq!(at(90, 60), [0x00, 0x00, 0xFF, 0xFF], "right of the scaled window: red, not the cropped blue");
    assert_eq!(at(10, 10), [0x00, 0x00, 0x00, 0xFF], "outside: black");
    server.alive();
}


fn viewport_for(c: &mut common::Client, s: &wayland_client::protocol::wl_surface::WlSurface) -> wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport {
    c.viewporter.clone().expect("viewporter").get_viewport(s, &c.qh(), ())
}

#[test]
fn every_viewport_error_is_a_protocol_error() {
    type Case = (&'static str, fn(&mut common::Client, &common::Window));
    let cases: [Case; 6] = [
        ("bad_value: negative source x", |c, w| viewport_for(c, &w.surface).set_source(-0.5, 0.0, 10.0, 10.0)),
        ("bad_value: zero source width", |c, w| viewport_for(c, &w.surface).set_source(0.0, 0.0, 0.0, 10.0)),
        ("bad_value: zero destination", |c, w| viewport_for(c, &w.surface).set_destination(0, 10)),
        ("bad_size: fractional source without a destination", |c, w| {
            let vp = viewport_for(c, &w.surface);
            vp.set_source(0.0, 0.0, 10.5, 10.0);
            w.surface.commit();
        }),
        ("out_of_buffer: source beyond the 100x50 buffer", |c, w| {
            let vp = viewport_for(c, &w.surface);
            vp.set_source(60.0, 0.0, 50.0, 10.0);
            w.surface.commit();
        }),
        ("viewport_exists: a second viewport", |c, w| {
            let _a = viewport_for(c, &w.surface);
            let _b = viewport_for(c, &w.surface);
        }),
    ];
    for (i, (name, f)) in cases.iter().enumerate() {
        let sock: &'static str = Box::leak(format!("twl-vp-err{i}").into_boxed_str());
        let server = common::spawn_server(sock, (200, 100), false);
        let mut c = common::Client::connect(&server, false);
        let w = c.toplevel_filling(100, 50, 0xFF404040);
        f(&mut c, &w);
        assert!(c.queue.roundtrip(&mut c.app).is_err(), "{name}");
        server.alive();
    }
}

#[test]
fn destroying_the_viewport_restores_the_surface() {
    let server = common::spawn_server("twl-vp-destroy", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    // the viewport is set before the first buffer: the window is placed (centred) at its final size
    let win = c.bare_toplevel_filling();
    let vp = viewport_for(&mut c, &win.surface);
    vp.set_destination(200, 100);
    c.attach(&win.surface, 100, 50, 0xFF404040);
    c.wait("kb", |a| a.has("kb.enter"));
    server.tx.send(Input::PointerMotion { time: 1, x: 190.0, y: 90.0 }).unwrap();
    c.wait("inside the scaled window", |a| a.has("ptr.motion 190 90"));

    vp.destroy();
    c.attach(&win.surface, 100, 50, 0xFF404040); // commit: the surface is 100x50 again, at the window's origin (0, 0)
    server.tx.send(Input::PointerMotion { time: 2, x: 190.0, y: 90.0 }).unwrap();
    c.wait("outside again", |a| a.has("ptr.leave"));
    server.alive();
}

#[test]
fn a_fractional_source_with_a_destination_is_accepted() {
    let server = common::spawn_server("twl-vp-frac", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF404040);
    let vp = viewport_for(&mut c, &win.surface);
    vp.set_source(0.5, 0.5, 49.5, 24.5);
    vp.set_destination(100, 50);
    c.attach(&win.surface, 100, 50, 0xFF404040);
    c.wait("still alive and mapped", |a| a.has("kb.enter"));
    server.alive();
}

#[test]
fn the_source_rectangle_is_in_surface_units_with_a_buffer_scale() {
    let server = common::spawn_server("twl-vp-bscale", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF404040);
    win.surface.set_buffer_scale(2);
    let vp = viewport_for(&mut c, &win.surface);
    vp.set_source(0.0, 0.0, 50.0, 25.0); // fits the 100x50 surface (200x100 buffer pixels)
    c.attach(&win.surface, 200, 100, 0xFF404040);
    c.pump();
    // beyond the surface (150 > 100 wide) is out_of_buffer
    vp.set_source(0.0, 0.0, 150.0, 25.0);
    win.surface.commit();
    assert!(c.queue.roundtrip(&mut c.app).is_err());
    server.alive();
}

#[test]
fn gpu_destination_is_in_logical_units_so_the_output_scale_multiplies_it() {
    let server = common::spawn_server("twl-vp-oscale", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    server.tx.send(Input::Window { ptr: 0, width: 128, height: 128, scale: 240 }).unwrap(); // logical 64x64
    c.wait("scale", |a| a.has("output.scale 2"));
    // the viewport is set before the first buffer: the window is placed (centred) at its final size
    let win = c.bare_toplevel_filling();
    let vp = viewport_for(&mut c, &win.surface);
    vp.set_destination(40, 20); // logical: 80x40 pixels, centred at logical (12, 22) = pixel (24, 44)
    c.attach_halves(&win.surface, 100, 50, 0xFFFF0000, 0xFFFF0000);

    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("frame");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!(at(30, 50), [0x00, 0x00, 0xFF, 0xFF], "inside the 80x40 pixel window");
    assert_eq!(at(100, 80), [0x00, 0x00, 0xFF, 0xFF], "near its bottom right corner");
    assert_eq!(at(110, 50), [0x00, 0x00, 0x00, 0xFF], "right of it: black");
    assert_eq!(at(30, 90), [0x00, 0x00, 0x00, 0xFF], "below it: black");
    server.alive();
}

/// Chromium resizes its buffer and its source rectangle in one commit: the source is checked against the NEW buffer.
#[test]
fn a_larger_source_with_a_larger_buffer_in_the_same_commit_is_valid() {
    let server = common::spawn_server("twl-vp-resize", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF404040);
    let vp = viewport_for(&mut c, &win.surface);
    vp.set_source(0.0, 0.0, 100.0, 50.0);
    vp.set_destination(100, 50);
    win.surface.commit();
    c.pump();
    // a bigger buffer and a source that only fits it, together
    vp.set_source(0.0, 0.0, 180.0, 90.0);
    c.attach(&win.surface, 200, 100, 0xFF404040);
    c.pump();
    assert!(c.queue.roundtrip(&mut c.app).is_ok(), "no protocol error");
    // and the check still holds: a source beyond the new buffer is an error
    vp.set_source(0.0, 0.0, 250.0, 90.0);
    win.surface.commit();
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "out_of_buffer");
    server.alive();
}

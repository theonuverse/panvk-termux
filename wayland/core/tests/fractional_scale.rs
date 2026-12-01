//! wp_fractional_scale_v1: the exact output scale in 120ths, logical units, input and rendering with a fractional scale.
mod common;
use twl_core::Input;

fn with_scale(server: &common::Server, w: i32, h: i32, scale120: i32) {
    server.tx.send(Input::Window { ptr: 0, width: w, height: h, scale: scale120 }).unwrap();
}

#[test]
fn preferred_scale_is_sent_on_creation_and_on_every_change() {
    let server = common::spawn_server("twl-fs-events", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let fs = c.fractional_mgr.clone().expect("fractional scale manager").get_fractional_scale(&win.surface, &c.qh(), ());
    c.wait("the current scale at once", |a| a.has("fscale 120"));
    with_scale(&server, 375, 188, 225); // 1.875
    c.wait("the new scale", |a| a.has("fscale 225"));
    with_scale(&server, 375, 188, 225); // unchanged: nothing new
    with_scale(&server, 400, 200, 240);
    c.wait("2.0", |a| a.has("fscale 240"));
    assert_eq!(c.count("fscale"), 3, "{:?}", c.app.log);
    // a client that binds later is told the current scale
    let mut d = common::Client::connect(&server, false);
    let w2 = d.toplevel_filling(10, 10, 0xFF202020);
    d.fractional_mgr.clone().unwrap().get_fractional_scale(&w2.surface, &d.qh(), ());
    d.wait("late binder", |a| a.has("fscale 240"));
    fs.destroy();
    c.pump();
    server.alive();
}

#[test]
fn a_second_fractional_scale_object_for_one_surface_is_an_error() {
    let server = common::spawn_server("twl-fs-twice", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let m = c.fractional_mgr.clone().unwrap();
    let _a = m.get_fractional_scale(&win.surface, &c.qh(), ());
    let _b = m.get_fractional_scale(&win.surface, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "a second fractional scale object is a protocol error");
    server.alive();
}

#[test]
fn logical_size_and_wl_output_follow_the_fractional_scale() {
    let server = common::spawn_server("twl-fs-logical", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.toplevel_maximized(100, 50, 0xFF202020);
    // 1500x750 px at 1.5 = 1000x500 logical; wl_output.scale is the integer ceiling (2)
    with_scale(&server, 1500, 750, 180);
    c.wait("integer scale for old clients", |a| a.has("output.scale 2"));
    c.wait("configure in logical units", |a| a.log.iter().any(|l| l.starts_with("tl.configure 1000 500")));
    // pointer pixels are divided by the exact scale: pixel (75, 37.5) = logical (50, 25); the maximized window starts at the origin
    server.tx.send(Input::PointerMotion { time: 1, x: 75.0, y: 37.5 }).unwrap();
    c.wait("pointer in logical coordinates", |a| a.has("ptr.motion 50 25"));
    server.alive();
}

#[test]
fn gpu_fractional_scale_places_and_sizes_the_surface_in_pixels() {
    // 192x96 px at 1.5 = 128x64 logical. A 48x24 px buffer shown through a 32x16 logical destination is 48x24 px, centred at
    // logical (48, 24) = pixel (72, 36).
    let server = common::spawn_server("twl-fs-gpu", (192, 96), true);
    let mut c = common::Client::connect(&server, false);
    with_scale(&server, 192, 96, 180);
    c.wait("scale", |a| a.has("fscale 180") || a.has("output.scale 2"));
    let win = c.bare_toplevel_filling(); // the viewport comes before the first buffer: the window is placed at its final size
    let vp = c.viewporter.clone().unwrap().get_viewport(&win.surface, &c.qh(), ());
    vp.set_destination(32, 16);
    c.attach_halves(&win.surface, 48, 24, 0xFFFF0000, 0xFFFF0000);
    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("frame");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!(at(80, 44), [0x00, 0x00, 0xFF, 0xFF], "inside the 48x24 px window");
    assert_eq!(at(117, 59), [0x00, 0x00, 0xFF, 0xFF], "near its bottom right corner");
    assert_eq!(at(125, 44), [0x00, 0x00, 0x00, 0xFF], "right of it: black (an integer scale of 2 would be 64 px wide)");
    assert_eq!(at(80, 66), [0x00, 0x00, 0x00, 0xFF], "below it: black");
    server.alive();
}

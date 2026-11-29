//! wp_viewporter: destination size changes the surface (hit area), source rectangle + destination change the picture.
mod common;
use twl_core::Input;

#[test]
fn destination_size_scales_the_hit_area() {
    let server = common::spawn_server("twl-vp-hit", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel(100, 50, 0xFF404040);
    let vp = c.viewporter.clone().expect("viewporter").get_viewport(&win.surface, &c.qh(), ());
    vp.set_destination(200, 100);
    c.attach(&win.surface, 100, 50, 0xFF404040); // commit applies it
    c.wait("kb", |a| a.has("kb.enter"));
    // without the viewport a 100x50 window would end at x=150
    server.tx.send(Input::PointerMotion { time: 1, x: 190.0, y: 90.0 }).unwrap();
    c.wait("pointer inside the scaled surface", |a| a.has("ptr.enter 190 90"));
    server.alive();
}

#[test]
fn gpu_crop_and_scale_reach_the_framebuffer() {
    let server = common::spawn_server("twl-vp-gpu", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel(100, 50, 0xFF000000);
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

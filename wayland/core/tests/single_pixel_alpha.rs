//! wp_single_pixel_buffer_v1 (a stretched colour) and wp_alpha_modifier_v1 (surface opacity), checked on rendered pixels.
mod common;

/// Colour (BGRA bytes) at a pixel of the last frame.
fn at(server: &common::Server, x: usize, y: usize) -> [u8; 4] {
    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("a frame");
    let i = (y * w as usize + x) * 4;
    px[i..i + 4].try_into().unwrap()
}

fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter().zip(want).all(|(g, w)| (*g as i32 - w as i32).abs() <= 2)
}

fn commit_and_wait(c: &mut common::Client, win: &common::Window) {
    c.app.frame_done = false;
    win.surface.frame(&c.qh(), ());
    win.surface.commit();
    c.wait("frame callback", |a| a.frame_done);
}

#[test]
fn gpu_a_single_pixel_buffer_fills_its_viewport_destination() {
    let server = common::spawn_server("twl-sp", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.bare_toplevel_filling();
    let buf = c.single_pixel_mgr.clone().expect("single pixel manager").create_u32_rgba_buffer(0, u32::MAX, 0, u32::MAX, &c.qh(), ());
    let vp = c.viewporter.clone().unwrap().get_viewport(&win.surface, &c.qh(), ());
    vp.set_destination(40, 20); // centred at (44, 54)
    win.surface.attach(Some(&buf), 0, 0);
    commit_and_wait(&mut c, &win);
    assert_eq!(at(&server, 60, 60), [0x00, 0xFF, 0x00, 0xFF], "green inside");
    assert_eq!(at(&server, 83, 73), [0x00, 0xFF, 0x00, 0xFF], "green at the bottom right corner");
    assert_eq!(at(&server, 10, 10), [0x00, 0x00, 0x00, 0xFF], "black outside");
    assert_eq!(at(&server, 90, 60), [0x00, 0x00, 0x00, 0xFF], "black right of it");
    server.alive();
}

#[test]
fn gpu_a_translucent_single_pixel_is_premultiplied() {
    let server = common::spawn_server("twl-sp-alpha", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.bare_toplevel_filling();
    // 50 % green: premultiplied values (0, 0x80.., 0, 0x80..)
    let buf = c.single_pixel_mgr.clone().unwrap().create_u32_rgba_buffer(0, 0x8000_0000, 0, 0x8000_0000, &c.qh(), ());
    c.viewporter.clone().unwrap().get_viewport(&win.surface, &c.qh(), ()).set_destination(40, 20);
    win.surface.attach(Some(&buf), 0, 0);
    commit_and_wait(&mut c, &win);
    assert!(near(at(&server, 60, 60), [0x00, 0x80, 0x00, 0xFF]), "{:?}", at(&server, 60, 60));
    server.alive();
}

#[test]
fn gpu_the_alpha_multiplier_dims_a_surface_at_commit() {
    let server = common::spawn_server("twl-alpha", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(64, 64, 0xFF0000FF); // blue at (32, 32)
    assert_eq!(at(&server, 60, 60), [0xFF, 0x00, 0x00, 0xFF], "blue before");
    let am = c.alpha_mgr.clone().expect("alpha modifier").get_surface(&win.surface, &c.qh(), ());
    am.set_multiplier(0x8000_0000);
    c.pump();
    assert_eq!(at(&server, 60, 60), [0xFF, 0x00, 0x00, 0xFF], "double buffered: nothing changes before the commit");
    commit_and_wait(&mut c, &win);
    assert!(near(at(&server, 60, 60), [0x80, 0x00, 0x00, 0xFF]), "half blue over black: {:?}", at(&server, 60, 60));
    assert_eq!(at(&server, 10, 10), [0x00, 0x00, 0x00, 0xFF]);

    // destroying the object restores full opacity with the next commit
    am.destroy();
    c.pump();
    commit_and_wait(&mut c, &win);
    assert_eq!(at(&server, 60, 60), [0xFF, 0x00, 0x00, 0xFF], "opaque again");
    server.alive();
}

#[test]
fn a_second_alpha_modifier_object_is_an_error() {
    let server = common::spawn_server("twl-alpha2", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let m = c.alpha_mgr.clone().unwrap();
    let _a = m.get_surface(&win.surface, &c.qh(), ());
    let _b = m.get_surface(&win.surface, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "already_constructed");
    server.alive();
}

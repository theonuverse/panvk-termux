//! The pointer image on screen: the compositor's arrow and shapes, a client's own cursor surface with its hotspot, hidden when asked.
mod common;
use twl_core::Input;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::Lifetime;

const GREY: u32 = 0xFF808080;
const BG: [u8; 4] = [0x80, 0x80, 0x80, 0xFF];
const BLACK: [u8; 4] = [0, 0, 0, 0xFF];
const WHITE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

fn at(server: &common::Server, x: usize, y: usize) -> [u8; 4] {
    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("a frame");
    let i = (y * w as usize + x) * 4;
    px[i..i + 4].try_into().unwrap()
}

/// Waits (up to 3 s) for a rendered pixel to take a value.
fn wait_pixel(server: &common::Server, x: usize, y: usize, want: [u8; 4]) {
    for _ in 0..300 {
        if server.snapshot.lock().unwrap().is_some() && at(server, x, y) == want {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let have = server.snapshot.lock().unwrap().is_some();
    panic!("pixel ({x}, {y}) is {:?}, wanted {want:?}", have.then(|| at(server, x, y)));
}

/// A 128x128 output with a grey 64x64 window at (32, 32) and the pointer inside it at (50, 50); the pointer is shown.
fn setup(name: &'static str) -> (common::Server, common::Client, common::Window) {
    let server = common::spawn_server(name, (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(64, 64, GREY);
    c.wait("focus", |a| a.has("kb.enter"));
    server.tx.send(Input::ShowCursor(true)).unwrap();
    server.tx.send(Input::PointerMotion { time: 1, x: 50.0, y: 50.0 }).unwrap();
    c.wait("pointer enter", |a| a.has("ptr.enter 18 18"));
    (server, c, win)
}

#[test]
fn gpu_the_default_arrow_is_drawn_at_the_pointer() {
    let (server, _c, _w) = setup("twl-cd-arrow");
    wait_pixel(&server, 50, 50, BLACK); // the tip is the hotspot
    assert_eq!(at(&server, 49, 50), WHITE, "halo left of the tip");
    assert_eq!(at(&server, 90, 90), BG, "the rest of the window is untouched");
    server.alive();
}

#[test]
fn gpu_the_pointer_is_not_drawn_until_a_pointing_device_is_in_use() {
    let server = common::spawn_server("twl-cd-hidden", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let _w = c.toplevel_filling(64, 64, GREY);
    server.tx.send(Input::PointerMotion { time: 1, x: 50.0, y: 50.0 }).unwrap();
    c.wait("enter", |a| a.has("ptr.enter"));
    wait_pixel(&server, 50, 50, BG);
    server.tx.send(Input::ShowCursor(true)).unwrap();
    wait_pixel(&server, 50, 50, BLACK);
    server.tx.send(Input::ShowCursor(false)).unwrap();
    wait_pixel(&server, 50, 50, BG);
    server.alive();
}

#[test]
fn gpu_the_cursor_follows_the_pointer() {
    let (server, _c, _w) = setup("twl-cd-follow");
    wait_pixel(&server, 50, 50, BLACK);
    server.tx.send(Input::PointerMotion { time: 2, x: 70.0, y: 80.0 }).unwrap();
    wait_pixel(&server, 70, 80, BLACK);
    assert_eq!(at(&server, 50, 50), BG, "gone from the old place");
    server.alive();
}

#[test]
fn gpu_a_client_cursor_surface_is_drawn_with_its_hotspot() {
    let (server, mut c, _w) = setup("twl-cd-surface");
    let image = c.plain_surface();
    c.commit_buffer(&image, 8, 8, 0xFFFF0000); // red
    c.app.pointer.clone().unwrap().set_cursor(1, Some(&image), 2, 3);
    c.pump();
    // drawn at the pointer minus the hotspot: (48, 47) .. (55, 54)
    wait_pixel(&server, 48, 47, [0x00, 0x00, 0xFF, 0xFF]);
    assert_eq!(at(&server, 55, 54), [0x00, 0x00, 0xFF, 0xFF], "far corner");
    assert_eq!(at(&server, 56, 54), BG, "one pixel past it");
    assert_eq!(at(&server, 47, 47), BG);
    server.alive();
}

#[test]
fn gpu_a_client_can_hide_the_cursor() {
    let (server, mut c, _w) = setup("twl-cd-hide");
    wait_pixel(&server, 50, 50, BLACK);
    c.app.pointer.clone().unwrap().set_cursor(1, None, 0, 0);
    c.pump();
    wait_pixel(&server, 50, 50, BG);
    server.alive();
}

#[test]
fn gpu_a_named_shape_selects_another_glyph() {
    let (server, mut c, _w) = setup("twl-cd-shape");
    wait_pixel(&server, 50, 50, BLACK);
    let dev = c.cursor_shape_mgr.clone().unwrap().get_pointer(&c.app.pointer.clone().unwrap(), &c.qh(), ());
    dev.set_shape(1, Shape::Text);
    c.pump();
    // the I-beam is centred on the hotspot: its vertical bar passes through the pointer, the arrow's pixel to the right of the tip is background
    wait_pixel(&server, 50, 55, BLACK);
    assert_eq!(at(&server, 53, 50), BG, "no arrow body right of the bar");
    server.alive();
}

#[test]
fn gpu_the_cursor_is_sharp_at_a_higher_output_scale() {
    let server = common::spawn_server("twl-cd-scale", (256, 256), true);
    let mut c = common::Client::connect(&server, false);
    server.tx.send(Input::Window { ptr: 0, width: 256, height: 256, scale: 240 }).unwrap(); // logical 128x128
    c.wait("scale", |a| a.has("output.scale 2"));
    let _w = c.toplevel_filling(64, 64, GREY); // 128x128 pixels at (64, 64)
    server.tx.send(Input::ShowCursor(true)).unwrap();
    server.tx.send(Input::PointerMotion { time: 1, x: 100.0, y: 100.0 }).unwrap(); // logical (50, 50)
    wait_pixel(&server, 100, 100, BLACK);
    assert_eq!(at(&server, 101, 101), BLACK, "2x2 pixels for each glyph pixel");
    assert_eq!(at(&server, 98, 100), WHITE, "2 pixel wide halo");
    server.alive();
}

#[test]
fn gpu_a_locked_pointer_is_not_drawn() {
    let (server, mut c, win) = setup("twl-cd-lock");
    wait_pixel(&server, 50, 50, BLACK);
    let p = c.app.pointer.clone().unwrap();
    let _l = c.constraints.clone().unwrap().lock_pointer(&win.surface, &p, None, Lifetime::Persistent, &c.qh(), ());
    c.wait("locked", |a| a.has("lock.locked"));
    wait_pixel(&server, 50, 50, BG);
    server.alive();
}

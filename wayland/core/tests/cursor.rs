//! The cursor image a client asks for (wl_pointer.set_cursor, wp_cursor_shape_v1): only the client with pointer focus may set it,
//! and it is forgotten when the focus changes.
mod common;
use twl_core::cursor::Cursor;
use twl_core::Input;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

fn motion(server: &common::Server, x: f64, y: f64) {
    server.tx.send(Input::PointerMotion { time: 1, x, y }).unwrap();
}

fn cursor(server: &common::Server) -> Cursor {
    server.inspect(|s| s.seat.cursor.clone())
}

#[test]
fn set_cursor_with_a_surface_a_hidden_cursor_and_the_reset_on_focus_change() {
    let server = common::spawn_server("twl-cur", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("kb", |x| x.has("kb.enter"));
    motion(&server, 100.0, 50.0);
    a.wait("pointer enter", |x| x.has("ptr.enter"));
    assert!(cursor(&server) == Cursor::Default);

    let p = a.app.pointer.clone().unwrap();
    let image = a.plain_surface();
    p.set_cursor(1, Some(&image), 3, 4);
    a.pump();
    assert!(matches!(cursor(&server), Cursor::Surface { hotspot: (3, 4), .. }));
    p.set_cursor(1, None, 0, 0);
    a.pump();
    assert!(cursor(&server) == Cursor::Hidden);

    // the pointer leaves the window: the next client starts from the default again
    motion(&server, 5.0, 5.0);
    a.wait("leave", |x| x.has("ptr.leave"));
    assert!(cursor(&server) == Cursor::Default);
    server.alive();
}

#[test]
fn a_client_without_pointer_focus_cannot_set_the_cursor() {
    let server = common::spawn_server("twl-cur-focus", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel_filling(100, 50, 0xFF202020);
    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel_filling(100, 50, 0xFF303030);
    b.wait("kb", |x| x.has("kb.enter"));
    motion(&server, 100.0, 50.0); // over b (the newest window)
    b.wait("enter", |x| x.has("ptr.enter"));
    let image = a.plain_surface();
    a.app.pointer.clone().unwrap().set_cursor(1, Some(&image), 0, 0);
    a.pump();
    assert!(cursor(&server) == Cursor::Default, "a does not have the pointer focus");
    server.alive();
}

#[test]
fn cursor_shapes_are_stored() {
    let server = common::spawn_server("twl-cur-shape", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("kb", |x| x.has("kb.enter"));
    motion(&server, 100.0, 50.0);
    a.wait("enter", |x| x.has("ptr.enter"));
    let dev = a.cursor_shape_mgr.clone().expect("cursor shape").get_pointer(&a.app.pointer.clone().unwrap(), &a.qh(), ());
    dev.set_shape(1, Shape::Text);
    a.pump();
    assert!(cursor(&server) == Cursor::Shape(Shape::Text as u32));
    dev.set_shape(1, Shape::Pointer);
    a.pump();
    assert!(cursor(&server) == Cursor::Shape(Shape::Pointer as u32));
    server.alive();
}

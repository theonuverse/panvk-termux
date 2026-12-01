//! A right click on the bare desktop asks the app for its application menu; on a window it goes to the window.
mod common;
use std::sync::{Arc, Mutex};
use twl_core::Input;

const RIGHT: u32 = 0x111;

fn setup(name: &'static str) -> (common::Server, Arc<Mutex<Vec<(f32, f32)>>>) {
    let server = common::spawn_server(name, (400, 300), false);
    let log: Arc<Mutex<Vec<(f32, f32)>>> = Default::default();
    let l = log.clone();
    server.inspect(move |s| s.desktop_menu_out = Some(Arc::new(move |x, y| l.lock().unwrap().push((x, y)))));
    (server, log)
}

#[test]
fn a_right_click_on_the_empty_desktop_opens_the_menu_at_the_pointer() {
    let (server, log) = setup("twl-desktop-menu");
    server.tx.send(Input::PointerMotion { time: 1, x: 120.0, y: 90.0 }).unwrap();
    server.tx.send(Input::PointerButton { time: 2, button: RIGHT, pressed: true }).unwrap();
    server.tx.send(Input::PointerButton { time: 3, button: RIGHT, pressed: false }).unwrap();
    server.inspect(|_| ());
    assert_eq!(log.lock().unwrap().as_slice(), &[(120.0, 90.0)], "one menu request, at the pointer (device pixels = logical at scale 1)");
    // the left button does not
    server.tx.send(Input::PointerButton { time: 4, button: 0x110, pressed: true }).unwrap();
    server.tx.send(Input::PointerButton { time: 5, button: 0x110, pressed: false }).unwrap();
    server.inspect(|_| ());
    assert_eq!(log.lock().unwrap().len(), 1);
    server.alive();
}

#[test]
fn a_right_click_on_a_window_goes_to_the_window_not_the_menu() {
    let (server, log) = setup("twl-desktop-menu-win");
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel(300, 200, 0xFF00FF00);
    c.wait("focus", |a| a.has("kb.enter"));
    server.tx.send(Input::PointerMotion { time: 1, x: 100.0, y: 100.0 }).unwrap();
    c.wait("enter", |a| a.has("ptr.enter"));
    server.tx.send(Input::PointerButton { time: 2, button: RIGHT, pressed: true }).unwrap();
    server.tx.send(Input::PointerButton { time: 3, button: RIGHT, pressed: false }).unwrap();
    c.wait("the window got the button", |a| a.count("ptr.button") >= 2);
    assert!(log.lock().unwrap().is_empty(), "no menu over a window");
    server.alive();
}

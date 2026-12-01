//! zwlr_virtual_pointer_v1, zwp_virtual_keyboard_v1 and zwp_pointer_gestures_v1.
mod common;
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use twl_core::gestures::{GestureKind, GesturePhase};
use twl_core::Input;
use wayland_client::protocol::wl_pointer::{Axis, ButtonState};

fn memfd_with(text: &str) -> (OwnedFd, u32) {
    let raw = unsafe { libc::memfd_create(c"vk-test".as_ptr(), 0) };
    let mut f = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(raw) });
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    f.write_all(&bytes).unwrap();
    (OwnedFd::from(f), bytes.len() as u32)
}

#[test]
fn virtual_pointer_moves_clicks_and_scrolls() {
    let server = common::spawn_server("twl-vptr", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818); // origin (50, 25)
    c.wait("kb", |a| a.has("kb.enter"));
    let vp = c.vp_mgr.clone().expect("virtual pointer manager").create_virtual_pointer(None, &c.qh(), ());
    // absolute: the middle of the output is the middle of the window
    vp.motion_absolute(1, 50, 25, 100, 50);
    vp.frame();
    c.wait("enter", |a| a.has("ptr.enter"));
    // relative motion moves from there
    vp.motion(2, 3.0, 4.0);
    vp.frame();
    c.wait("moved", |a| a.log.iter().filter(|l| l.starts_with("ptr.motion")).count() >= 2);
    vp.button(3, 0x110, ButtonState::Pressed);
    vp.button(4, 0x110, ButtonState::Released);
    vp.frame();
    c.wait("click", |a| a.has("ptr.button 272 down") && a.has("ptr.button 272 up"));
    vp.axis(5, Axis::VerticalScroll, 10.0);
    vp.frame();
    c.wait("scroll", |a| a.has("ptr.axis 10"));
    // motion far past the edge is clamped to the output, the pointer stays alive
    vp.motion(6, 5000.0, 5000.0);
    vp.frame();
    c.pump();
    server.alive();
}

#[test]
fn virtual_keyboard_brings_its_keymap_and_gives_the_seat_keymap_back() {
    let server = common::spawn_server("twl-vkb", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    let seat_keymaps = c.app.keymaps.len();
    let vk = c.vk_mgr.clone().expect("virtual keyboard manager").create_virtual_keyboard(&c.seat, &c.qh(), ());
    let (fd, size) = memfd_with("xkb_keymap { virtual-marker };");
    vk.keymap(1, fd.as_fd(), size);
    vk.key(10, 30, 1);
    vk.key(11, 30, 0);
    c.wait("typed", |a| a.has("kb.key 30 down") && a.has("kb.key 30 up"));
    assert!(c.app.keymaps.len() > seat_keymaps && c.app.keymaps.last().unwrap().contains("virtual-marker"), "the client holds the virtual keyboard's keymap while it types");
    // the virtual keyboard goes away: the seat's keymap comes back
    vk.destroy();
    c.wait("restored", |a| a.keymaps.last().is_some_and(|k| !k.contains("virtual-marker")));
    // and a real key after a virtual one does not reuse the virtual keymap
    server.tx.send(Input::Key { time: 20, key: 31, pressed: true }).unwrap();
    c.wait("real key", |a| a.has("kb.key 31 down"));
    server.alive();
}

#[test]
fn virtual_keyboard_key_before_keymap_is_an_error() {
    let server = common::spawn_server("twl-vkb-err", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let vk = c.vk_mgr.clone().unwrap().create_virtual_keyboard(&c.seat, &c.qh(), ());
    vk.key(1, 30, 1);
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "no_keymap must be a protocol error");
    server.alive();
}

#[test]
fn gestures_reach_the_client_under_the_pointer() {
    let server = common::spawn_server("twl-gest", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    let pointer = c.app.pointer.clone().expect("wl_pointer");
    let g = c.gestures_mgr.clone().expect("pointer gestures");
    let _swipe = g.get_swipe_gesture(&pointer, &c.qh(), ());
    let _pinch = g.get_pinch_gesture(&pointer, &c.qh(), ());
    let _hold = g.get_hold_gesture(&pointer, &c.qh(), ());
    c.pump();
    server.tx.send(Input::PointerMotion { time: 1, x: 70.0, y: 35.0 }).unwrap();
    c.wait("enter", |a| a.has("ptr.enter"));

    let send = |kind, phase| server.tx.send(Input::Gesture { time: 5, kind, phase }).unwrap();
    send(GestureKind::Swipe, GesturePhase::Begin { fingers: 3 });
    send(GestureKind::Swipe, GesturePhase::Update { dx: 12.0, dy: -4.0, scale: 1.0, rotation: 0.0 });
    send(GestureKind::Swipe, GesturePhase::End { cancelled: false });
    c.wait("swipe", |a| a.has("swipe.begin 3") && a.has("swipe.update 12 -4") && a.has("swipe.end 0"));

    send(GestureKind::Pinch, GesturePhase::Begin { fingers: 2 });
    send(GestureKind::Pinch, GesturePhase::Update { dx: 1.0, dy: 2.0, scale: 1.5, rotation: 10.0 });
    send(GestureKind::Pinch, GesturePhase::End { cancelled: true });
    c.wait("pinch", |a| a.has("pinch.begin 2") && a.has("pinch.update 1 2 1.5 10") && a.has("pinch.end 1"));

    send(GestureKind::Hold, GesturePhase::Begin { fingers: 1 });
    send(GestureKind::Hold, GesturePhase::End { cancelled: false });
    c.wait("hold", |a| a.has("hold.begin 1") && a.has("hold.end 0"));

    // an update without a begin goes nowhere
    let before = c.app.log.len();
    send(GestureKind::Swipe, GesturePhase::Update { dx: 1.0, dy: 1.0, scale: 1.0, rotation: 0.0 });
    c.pump();
    assert!(!c.app.log[before..].iter().any(|l| l.starts_with("swipe.update")));
    server.alive();
}

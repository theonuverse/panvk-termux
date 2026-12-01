//! Drag and drop between clients through wl_data_device.
mod common;
use twl_core::Input;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::wl_data_source::WlDataSource;

const LEFT: u32 = 0x110;

fn motion(server: &common::Server, x: f64, y: f64) {
    server.tx.send(Input::PointerMotion { time: 1, x, y }).unwrap();
}
fn button(server: &common::Server, down: bool) {
    server.tx.send(Input::PointerButton { time: 1, button: LEFT, pressed: down }).unwrap();
}

/// Two clients side by side (a on the left at x 20..120, b on the right at x 200..300) in a 400x200 output.
fn two_clients(name: &'static str) -> (common::Server, common::Client, common::Client, common::Window) {
    let server = common::spawn_server(name, (400, 200), false);
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF101010);
    a.wait("a focus", |x| x.has("kb.enter"));
    let mut b = common::Client::connect(&server, false);
    b.toplevel_filling(100, 50, 0xFF202020);
    b.wait("b focus", |x| x.has("kb.enter"));
    server.place_window(0, (20, 30, 100, 50));
    server.place_window(1, (200, 30, 100, 50));
    a.pump();
    b.pump();
    (server, a, b, wa)
}

/// a presses on its window and starts a drag offering text/plain with the given actions.
fn start(server: &common::Server, a: &mut common::Client, wa: &common::Window, actions: DndAction) -> WlDataSource {
    motion(server, 50.0, 50.0);
    a.wait("a pointer", |x| x.has("ptr.enter"));
    button(server, true);
    a.pump();
    let src = a.data_mgr.as_ref().unwrap().create_data_source(&a.qh(), ());
    src.offer("text/plain".into());
    src.set_actions(actions);
    a.data_device.as_ref().unwrap().start_drag(Some(&src), &wa.surface, None, 1);
    a.pump();
    src
}

#[test]
fn drag_enters_moves_and_drops_with_negotiated_action() {
    let (server, mut a, mut b, wa) = two_clients("twl-dnd");
    a.app.clip_payload = "dragged text".into();
    let _src = start(&server, &mut a, &wa, DndAction::Copy | DndAction::Move);

    // over b: enter with an offer of the source's types and actions, then motion
    motion(&server, 250.0, 50.0);
    b.wait("enter", |x| x.has("dnd.enter") && x.has("true"));
    assert_eq!(b.app.offered, ["text/plain"]);
    b.wait("source actions", |x| x.has(&format!("dnd.source_actions {}", 1 | 2)));
    motion(&server, 255.0, 52.0);
    b.wait("motion", |x| x.has("dnd.motion"));
    assert_eq!(b.app.count("ptr."), 0, "a drag sends no pointer events to the target");

    // b accepts the type and picks move
    let offer = b.app.dnd_offer.clone().expect("offer");
    offer.accept(1, Some("text/plain".into()));
    offer.set_actions(DndAction::Move, DndAction::Move);
    b.pump();
    a.pump();
    b.wait("action", |x| x.has(&format!("dnd.offer_action {}", 2)));
    a.wait("source sees target and action", |x| x.has("dnd.target true") && x.has(&format!("dnd.src_action {}", 2)));

    // releasing the button drops
    button(&server, false);
    b.wait("drop", |x| x.has("dnd.drop"));
    a.wait("drop performed", |x| x.has("dnd.drop_performed"));
    // the data flows through the source on receive, then finish
    {
        use std::io::Read;
        use std::os::fd::{AsFd, FromRawFd, OwnedFd};
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        offer.receive("text/plain".into(), w.as_fd());
        drop(w);
        b.pump();
        a.pump();
        let mut out = String::new();
        std::fs::File::from(r).read_to_string(&mut out).unwrap();
        assert_eq!(out, "dragged text");
    }
    offer.finish();
    b.pump();
    a.wait("finished", |x| x.has("dnd.finished"));
    server.alive();
}

#[test]
fn drag_over_a_client_that_does_not_accept_is_cancelled_on_release() {
    let (server, mut a, mut b, wa) = two_clients("twl-dnd-cancel");
    let _src = start(&server, &mut a, &wa, DndAction::Copy.into());
    motion(&server, 250.0, 50.0);
    b.wait("enter", |x| x.has("dnd.enter"));
    button(&server, false);
    a.wait("cancelled", |x| x.has("data.cancelled"));
    b.wait("leave", |x| x.has("dnd.leave"));
    assert!(!b.app.has("dnd.drop"));
    // normal pointer delivery is back
    motion(&server, 260.0, 50.0);
    b.wait("pointer again", |x| x.has("ptr.enter"));
    server.alive();
}

#[test]
fn moving_between_clients_leaves_and_enters() {
    let (server, mut a, mut b, wa) = two_clients("twl-dnd-move");
    let _src = start(&server, &mut a, &wa, DndAction::Copy.into());
    motion(&server, 250.0, 50.0);
    b.wait("b enter", |x| x.has("dnd.enter"));
    motion(&server, 60.0, 50.0); // back over a
    b.wait("b leave", |x| x.has("dnd.leave"));
    a.wait("a enter (its own window)", |x| x.has("dnd.enter"));
    server.alive();
}

#[test]
fn start_drag_without_a_pressed_button_is_cancelled() {
    let (server, mut a, _b, wa) = two_clients("twl-dnd-nobutton");
    let src = a.data_mgr.as_ref().unwrap().create_data_source(&a.qh(), ());
    src.offer("text/plain".into());
    a.data_device.as_ref().unwrap().start_drag(Some(&src), &wa.surface, None, 1);
    a.wait("cancelled", |x| x.has("data.cancelled"));
    server.alive();
}

//! Robustness: a client can vanish at any moment. After every possible kill point of a realistic session the compositor
//! must still be running and serve a fresh client with working focus and input.
mod common;
use twl_core::Input;
use wayland_client::protocol::{wl_subsurface::WlSubsurface, wl_surface::WlSurface};
use wayland_protocols::wp::pointer_constraints::zv1::client::{zwp_locked_pointer_v1::ZwpLockedPointerV1, zwp_pointer_constraints_v1::Lifetime};

struct Session {
    c: common::Client,
    top: Option<common::Window>,
    sub: Option<(WlSurface, WlSubsurface)>,
    popup: Option<common::Window>,
    lock: Option<ZwpLockedPointerV1>,
}

type Step = (&'static str, fn(&mut Session, &common::Server));

const STEPS: &[Step] = &[
    ("create the toplevel", |s, _| s.top = Some(s.c.bare_toplevel_filling())),
    ("map it", |s, _| {
        let w = s.top.as_ref().unwrap();
        s.c.commit_buffer(&w.surface, 100, 50, 0xFF202020);
    }),
    ("add a subsurface", |s, _| {
        let parent = s.top.as_ref().unwrap().surface.clone();
        let child = s.c.plain_surface();
        let rel = s.c.subcompositor.clone().unwrap().get_subsurface(&child, &parent, &s.c.qh(), ());
        rel.set_position(10, 5);
        s.c.commit_buffer(&child, 20, 20, 0xFF303030);
        s.sub = Some((child, rel));
    }),
    ("open a grabbing popup", |s, _| {
        let xdg = s.top.as_ref().unwrap().xdg.clone();
        s.popup = Some(s.c.popup_with(&xdg, common::PopupOpts::default(), 0xFF404040));
    }),
    ("own the clipboard", |s, _| s.c.set_clipboard("clip")),
    ("attach a viewport", |s, _| {
        let surface = s.top.as_ref().unwrap().surface.clone();
        let vp = s.c.viewporter.clone().unwrap().get_viewport(&surface, &s.c.qh(), ());
        vp.set_destination(100, 50);
        s.c.commit_buffer(&surface, 100, 50, 0xFF202020);
    }),
    ("ask for presentation feedback", |s, _| {
        let surface = s.top.as_ref().unwrap().surface.clone();
        s.c.presentation.clone().unwrap().feedback(&surface, &s.c.qh(), ());
        s.c.commit_buffer(&surface, 100, 50, 0xFF202020);
    }),
    ("lock the pointer", |s, server| {
        // (55, 28) is on the parent only: the subsurface covers (60..80, 30..50)
        server.tx.send(Input::PointerMotion { time: 1, x: 55.0, y: 28.0 }).unwrap();
        s.c.wait("pointer enters", |a| a.has("ptr.enter"));
        let surface = s.top.as_ref().unwrap().surface.clone();
        let pointer = s.c.app.pointer.clone().unwrap();
        s.lock = Some(s.c.constraints.clone().unwrap().lock_pointer(&surface, &pointer, None, Lifetime::Persistent, &s.c.qh(), ()));
        s.c.wait("locked", |a| a.has("lock.locked"));
    }),
    ("destroy the popup", |s, _| {
        if let Some(p) = s.popup.take() {
            p.popup.as_ref().unwrap().destroy();
            p.xdg.destroy();
            p.surface.destroy();
            s.c.pump();
        }
    }),
    ("unmap the toplevel", |s, _| {
        let w = s.top.as_ref().unwrap();
        w.surface.attach(None, 0, 0);
        w.surface.commit();
        s.c.pump();
    }),
];

/// A fresh client must be able to map a window, get focus and receive input.
/// `at` is a point inside the fresh 100x50 window (centred in this server's output) and `local` the expected surface-local coordinates.
fn fresh_client_works(server: &common::Server, round: &str, at: (f64, f64), local: &str) {
    let mut f = common::Client::connect(server, false);
    f.toplevel_filling(100, 50, 0xFF505050);
    f.wait(&format!("[{round}] a fresh client is focused"), |a| a.has("kb.enter"));
    server.center_windows(); // survivors of earlier rounds would have it cascade
    server.tx.send(Input::Key { time: 1, key: 30, pressed: true }).unwrap();
    server.tx.send(Input::Key { time: 2, key: 30, pressed: false }).unwrap();
    f.wait(&format!("[{round}] and gets keys"), |a| a.has("kb.key 30 up"));
    server.tx.send(Input::PointerMotion { time: 3, x: at.0, y: at.1 }).unwrap();
    f.wait(&format!("[{round}] and pointer events (no stale lock or grab)"), |a| a.has(&format!("ptr.enter {local}")) || a.has(&format!("ptr.motion {local}")));
    f.disconnect();
    server.alive();
}

#[test]
fn the_compositor_survives_a_client_dying_at_every_step_of_a_session() {
    let server = common::spawn_server("twl-dc-steps", (200, 100), false);
    for upto in 0..=STEPS.len() {
        let mut s = Session { c: common::Client::connect(&server, false), top: None, sub: None, popup: None, lock: None };
        for (_, step) in &STEPS[..upto] {
            step(&mut s, &server);
        }
        let killed_after = if upto == 0 { "connecting" } else { STEPS[upto - 1].0 };
        s.c.disconnect();
        fresh_client_works(&server, killed_after, (70.0, 35.0), "20 10");
    }
}

#[test]
fn a_client_dying_while_a_dmabuf_commit_and_feedback_are_pending() {
    // lavapipe cannot import: every dma-buf import fails, which exercises the release and discard paths
    let server = common::spawn_gpu_dmabuf_server("twl-dc-dmabuf", (128, 128));
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFF202020);
    let pres = c.presentation.clone().unwrap();
    for _ in 0..5 {
        let buf = c.dmabuf_immed(64, 32, 0x3432_5241);
        pres.feedback(&w.surface, &c.qh(), ());
        w.surface.attach(Some(&buf), 0, 0);
        w.surface.commit();
    }
    c.disconnect(); // at once: buffers and feedback objects are still pending in the compositor
    server.alive();
    fresh_client_works(&server, "dmabuf", (70.0, 50.0), "56 11"); // 100x50 centred in 128x128: origin (14, 39)
}

#[test]
fn a_client_dying_with_a_clipboard_transfer_in_flight() {
    let server = common::spawn_server("twl-dc-xfer", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("a focused", |x| x.has("kb.enter"));
    a.set_clipboard("data");
    let mut b = common::Client::connect(&server, false);
    b.toplevel_filling(100, 50, 0xFF303030);
    b.wait("b offered", |x| x.has("data.selection true"));
    let offer = b.app.selection.clone().unwrap();
    // b asks for the data and the owner dies before answering
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let w = unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fds[1]) };
    offer.receive("text/plain".into(), std::os::fd::AsFd::as_fd(&w));
    a.disconnect();
    b.pump();
    drop(w);
    unsafe { libc::close(fds[0]) };
    server.alive();
    fresh_client_works(&server, "transfer", (70.0, 35.0), "20 10");
}

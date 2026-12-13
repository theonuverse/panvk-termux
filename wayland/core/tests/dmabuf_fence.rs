//! Implicit sync: a commit of a dma-buf whose GPU work is still running waits for its fence, and later commits wait behind it.
//! No GPU here: the server's fence source hands out eventfds that the test signals.
mod common;

use std::collections::VecDeque;
use std::io::Write;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::{Arc, Mutex};

const ARGB8888: u32 = 0x3432_5241;

/// An eventfd: signalled once something was written to it (or at once, with `signalled`).
fn fence(signalled: bool) -> OwnedFd {
    // SAFETY: plain eventfd creation; the fd is ours
    unsafe { OwnedFd::from_raw_fd(libc::eventfd(signalled.into(), libc::EFD_CLOEXEC)) }
}

fn signal(fence: &OwnedFd) {
    std::fs::File::from(fence.try_clone().unwrap()).write_all(&1u64.to_ne_bytes()).unwrap();
}

/// A dma-buf server that gives the n-th dma-buf commit the n-th fence, and a mapped window on it.
fn setup(name: &'static str, fences: &[&OwnedFd]) -> (common::Server, common::Client, common::Window) {
    let queue: VecDeque<OwnedFd> = fences.iter().map(|f| f.try_clone().unwrap()).collect();
    let queue = Arc::new(Mutex::new(queue));
    let server = common::spawn_dmabuf_with(name, (200, 100), move |st| {
        st.fence_source = Some(Box::new(move |_| queue.lock().unwrap().pop_front()));
    });
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(10, 10, 0xFF000000);
    c.wait("keyboard focus", |a| a.has("kb.enter")); // mapped
    c.pump();
    c.app.log.clear();
    (server, c, win)
}

fn commit_dmabuf(c: &mut common::Client, win: &common::Window) {
    let buf = c.dmabuf_immed(64, 32, ARGB8888);
    win.surface.attach(Some(&buf), 0, 0);
    win.surface.commit();
    c.pump();
}

fn released(n: usize) -> impl Fn(&common::App) -> bool {
    move |a| a.log.iter().filter(|l| *l == "buffer.release").count() == n
}

#[test]
fn a_commit_waits_until_its_buffer_is_finished() {
    let f = fence(false);
    let (server, mut c, win) = setup("twl-fence-wait", &[&f]);
    c.app.frame_done = false;
    win.surface.frame(&c.qh(), ());
    commit_dmabuf(&mut c, &win);
    c.wait_absent("release or frame callback", 200, |a| a.frame_done || a.has("buffer.release"));
    signal(&f);
    // no renderer: once applied, nothing samples the buffer, so it comes back
    c.wait("release and frame callback", |a| a.frame_done && a.has("buffer.release"));
    server.alive();
}

#[test]
fn later_commits_are_applied_in_order() {
    let (first, third) = (fence(false), fence(false));
    let (server, mut c, win) = setup("twl-fence-order", &[&first, &third]);
    commit_dmabuf(&mut c, &win);
    c.commit_buffer(&win.surface, 10, 10, 0xFF202020); // shared memory: nothing of its own to wait for
    commit_dmabuf(&mut c, &win);
    signal(&third);
    c.wait_absent("anything before the first commit", 200, |a| a.has("buffer.release"));
    signal(&first);
    c.wait("all three", released(3));
    server.alive();
}

#[test]
fn finished_work_is_applied_at_once() {
    let done = fence(true);
    let (server, mut c, win) = setup("twl-fence-done", &[&done]);
    commit_dmabuf(&mut c, &win);
    c.wait("release", released(1));
    server.alive();
}

#[test]
fn destroying_the_surface_gives_waiting_buffers_back() {
    let never = fence(false);
    let (server, mut c, win) = setup("twl-fence-destroy", &[&never]);
    commit_dmabuf(&mut c, &win);
    win.toplevel.as_ref().unwrap().destroy();
    win.xdg.destroy();
    win.surface.destroy();
    c.wait("release", released(1));
    server.alive();
}

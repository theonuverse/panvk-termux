//! The app in the background: no window, but clients must not stall. Frame callbacks come from a timer, dma-bufs are
//! still released, feedback is discarded, and everything committed meanwhile shows when the window returns.
mod common;
use std::time::{Duration, Instant};

fn pixel(server: &common::Server, x: usize, y: usize) -> Option<[u8; 4]> {
    let snap = server.snapshot.lock().unwrap().clone()?;
    let i = (y * snap.0 as usize + x) * 4;
    Some(snap.2[i..i + 4].try_into().unwrap())
}

#[test]
fn gpu_frame_callbacks_keep_coming_without_a_window_at_a_timer_pace() {
    let server = common::spawn_server("twl-bg-pace", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFF202020);
    server.lose_window();

    // ten commits, each waiting for its frame callback (attach() waits): a stalled client would time out here
    let t0 = Instant::now();
    for i in 0..10u32 {
        c.attach(&w.surface, 100, 50, 0xFF000000 | (i * 20));
    }
    let took = t0.elapsed();
    assert!(took >= Duration::from_millis(100), "callbacks must be paced by a timer, not spin: {took:?}");
    assert!(took < Duration::from_secs(2), "callbacks must not stall: {took:?}");
    server.alive();
}

#[test]
fn gpu_content_committed_in_the_background_shows_when_the_window_returns() {
    let server = common::spawn_server("twl-bg-return", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFFFF0000); // red
    server.lose_window();
    c.attach(&w.surface, 100, 50, 0xFF0000FF); // blue, committed while away
    server.window_back(128, 128);

    let end = Instant::now() + Duration::from_secs(2);
    loop {
        c.pump();
        // 100x50 centred in 128x128: origin (14, 39); BGRA of blue is [FF, 00, 00, FF]
        if pixel(&server, 30, 50) == Some([0xFF, 0x00, 0x00, 0xFF]) {
            break;
        }
        assert!(Instant::now() < end, "the blue frame never appeared after the window returned: {:?}", pixel(&server, 30, 50));
        std::thread::sleep(Duration::from_millis(10));
    }
    // and drawing continues normally
    c.attach(&w.surface, 100, 50, 0xFF00FF00);
    assert_eq!(pixel(&server, 30, 50), Some([0x00, 0xFF, 0x00, 0xFF]));
    server.alive();
}

#[test]
fn gpu_dmabuf_buffers_are_released_while_in_the_background() {
    let server = common::spawn_gpu_dmabuf_server("twl-bg-dmabuf", (128, 128));
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(10, 10, 0xFF000000);
    c.wait("mapped", |a| a.has("kb.enter"));
    server.lose_window();
    c.app.log.clear();
    for _ in 0..20 {
        let buf = c.dmabuf_immed(64, 32, 0x3432_5241);
        w.surface.attach(Some(&buf), 0, 0);
        w.surface.commit();
    }
    // every replaced buffer comes back at once; only the newest may stay pending until the window returns
    c.wait("19 of 20 released", |a| a.count("buffer.release") >= 19);
    server.alive();
}

#[test]
fn gpu_presentation_feedback_is_discarded_in_the_background() {
    let server = common::spawn_server("twl-bg-fb", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let w = c.toplevel_filling(100, 50, 0xFF202020);
    server.lose_window();
    c.presentation.clone().unwrap().feedback(&w.surface, &c.qh(), ());
    c.attach(&w.surface, 100, 50, 0xFF303030);
    c.wait("discarded: nothing was shown", |a| a.has("pres.discarded"));
    assert!(!c.app.has("pres.presented"));
    server.alive();
}

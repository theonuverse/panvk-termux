//! zwlr_screencopy_manager_v1: a client takes a screenshot of the output or a region of it.
mod common;
use wayland_client::protocol::wl_shm::Format;

#[test]
fn gpu_a_client_copies_the_whole_output_and_a_region() {
    let server = common::spawn_server("twl-copy", (200, 100), true);
    let mut app = common::Client::connect(&server, false);
    app.toplevel_filling(200, 100, 0xFF00FF00); // green
    app.wait("focus", |a| a.has("kb.enter"));
    std::thread::sleep(std::time::Duration::from_millis(300));

    let mut shooter = common::Client::connect(&server, false);
    let mgr = shooter.copy_mgr.clone().expect("screencopy manager");
    let frame = mgr.capture_output(0, &shooter.output, &shooter.qh(), ());
    shooter.wait("buffer info", |a| a.has("copy.buffer Value(Xrgb8888) 200 100 800") && a.has("copy.buffer_done"));
    let (buf, map) = shooter.empty_shm_buffer(200, 100, Format::Xrgb8888);
    frame.copy(&buf);
    shooter.wait("ready", |a| a.has("copy.ready"));
    assert_eq!(&map[(50 * 200 + 100) * 4..][..4], [0x00, 0xFF, 0x00, 0xFF], "green, opaque");
    assert!(shooter.app.has("copy.damage 200 100"));

    // a region (logical coordinates): its own buffer size
    shooter.app.log.clear();
    let region = mgr.capture_output_region(0, &shooter.output, 10, 20, 50, 30, &shooter.qh(), ());
    shooter.wait("region buffer", |a| a.has("copy.buffer Value(Xrgb8888) 50 30 200"));
    let (rbuf, rmap) = shooter.empty_shm_buffer(50, 30, Format::Xrgb8888);
    region.copy(&rbuf);
    shooter.wait("region ready", |a| a.has("copy.ready"));
    assert_eq!(&rmap[(10 * 50 + 10) * 4..][..4], [0x00, 0xFF, 0x00, 0xFF]);
    server.alive();
}

#[test]
fn a_buffer_of_the_wrong_size_and_a_second_copy_are_errors() {
    let server = common::spawn_server("twl-copy-err", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let mgr = c.copy_mgr.clone().unwrap();
    let frame = mgr.capture_output(0, &c.output, &c.qh(), ());
    c.wait("info", |a| a.has("copy.buffer_done"));
    let (small, _m) = c.empty_shm_buffer(10, 10, Format::Xrgb8888);
    frame.copy(&small);
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "invalid_buffer");

    let mut d = common::Client::connect(&server, false);
    let mgr = d.copy_mgr.clone().unwrap();
    let frame = mgr.capture_output(0, &d.output, &d.qh(), ());
    d.wait("info", |a| a.has("copy.buffer_done"));
    let (ok, _m2) = d.empty_shm_buffer(200, 100, Format::Xrgb8888);
    frame.copy(&ok);
    frame.copy(&ok);
    assert!(d.queue.roundtrip(&mut d.app).is_err(), "already_used");
    server.alive();
}

#[test]
fn an_empty_region_fails_the_frame() {
    let server = common::spawn_server("twl-copy-empty", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _f = c.copy_mgr.clone().unwrap().capture_output_region(0, &c.output, 500, 500, 10, 10, &c.qh(), ());
    c.wait("failed", |a| a.has("copy.failed"));
    server.alive();
}

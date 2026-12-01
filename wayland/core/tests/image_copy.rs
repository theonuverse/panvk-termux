//! ext_image_copy_capture_v1 + ext_image_capture_source_v1: the standard screenshot protocol (output sources, shm buffers).
mod common;
use wayland_client::protocol::wl_shm::Format;

#[test]
fn gpu_a_session_describes_its_buffers_and_a_frame_is_captured() {
    let server = common::spawn_server("twl-icc", (200, 100), true);
    let mut app = common::Client::connect(&server, false);
    app.toplevel_filling(200, 100, 0xFF00FF00);
    app.wait("focus", |a| a.has("kb.enter"));
    std::thread::sleep(std::time::Duration::from_millis(300));

    let mut c = common::Client::connect(&server, false);
    let source = c.ext_src_mgr.clone().expect("output source manager").create_source(&c.output, &c.qh(), ());
    let session = c.ext_copy_mgr.clone().expect("copy manager").create_session(&source, wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options::empty(), &c.qh(), ());
    c.wait("constraints", |a| a.has("icc.size 200 100") && a.has("icc.format Value(Xrgb8888)") && a.has("icc.done"));
    let frame = session.create_frame(&c.qh(), ());
    let (buf, map) = c.empty_shm_buffer(200, 100, Format::Xrgb8888);
    frame.attach_buffer(&buf);
    frame.damage_buffer(0, 0, 200, 100);
    frame.capture();
    c.wait("ready", |a| a.has("icc.ready") && a.has("icc.damage 200 100"));
    assert_eq!(&map[(50 * 200 + 100) * 4..][..4], [0x00, 0xFF, 0x00, 0xFF]);

    // the next frame of the same session (a recorder asks again and again)
    let frame2 = session.create_frame(&c.qh(), ());
    frame2.attach_buffer(&buf);
    frame2.capture();
    c.wait("second ready", |a| a.count("icc.ready") == 2);
    server.alive();
}

#[test]
fn bad_buffers_fail_and_a_second_frame_in_flight_is_an_error() {
    let server = common::spawn_server("twl-icc-bad", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let source = c.ext_src_mgr.clone().unwrap().create_source(&c.output, &c.qh(), ());
    let session = c.ext_copy_mgr.clone().unwrap().create_session(&source, wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options::PaintCursors, &c.qh(), ());
    c.wait("done", |a| a.has("icc.done"));
    let frame = session.create_frame(&c.qh(), ());
    let (small, _m) = c.empty_shm_buffer(10, 10, Format::Xrgb8888);
    frame.attach_buffer(&small);
    frame.capture();
    c.wait("buffer constraints", |a| a.has("icc.failed Value(BufferConstraints)"));
    // the frame finished, so a new one is fine; two at once are not
    let _f2 = session.create_frame(&c.qh(), ());
    let _f3 = session.create_frame(&c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "duplicate_frame");
    server.alive();
}

#[test]
fn capture_without_a_buffer_is_an_error() {
    let server = common::spawn_server("twl-icc-nobuf", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let source = c.ext_src_mgr.clone().unwrap().create_source(&c.output, &c.qh(), ());
    let session = c.ext_copy_mgr.clone().unwrap().create_session(&source, wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options::empty(), &c.qh(), ());
    c.wait("done", |a| a.has("icc.done"));
    session.create_frame(&c.qh(), ()).capture();
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "no_buffer");
    server.alive();
}

//! zwp_linux_dmabuf_v1 protocol: advertised formats, validation, and the buffer lifecycle without a GPU
//! (the Vulkan import itself needs a Mali phone; lavapipe cannot import with DRM modifiers).
mod common;

const ARGB8888: u32 = 0x3432_5241;
const NV12: u32 = 0x3231_564e;

#[test]
fn advertises_formats_with_linear_and_invalid_modifiers() {
    let server = common::spawn_dmabuf_server("twl-dma-fmt", (200, 100));
    let c = common::Client::connect(&server, false);
    let n = c.app.log.iter().filter(|l| l.starts_with("dmabuf.modifier")).count();
    assert_eq!(n, 18, "9 formats x 2 modifiers: {:?}", c.app.log);
    assert!(c.app.has("dmabuf.modifier 34325241 0"));
    assert!(c.app.has("dmabuf.modifier 34325258 ffffffffffffff"));
    server.alive();
}

#[test]
fn immed_buffer_is_shown_and_released() {
    let server = common::spawn_dmabuf_server("twl-dma-show", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(10, 10, 0xFF000000);
    c.wait("keyboard focus", |a| a.has("kb.enter")); // mapped
    c.app.log.clear();
    let buf = c.dmabuf_immed(64, 32, ARGB8888);
    win.surface.attach(Some(&buf), 0, 0);
    win.surface.commit();
    // no renderer: nothing samples the buffer, so it comes back at once
    c.wait("release", |a| a.has("buffer.release"));
    server.alive();
}

#[test]
fn async_create_succeeds_and_rejects_unsupported_modifiers() {
    let server = common::spawn_dmabuf_server("twl-dma-create", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let p = c.fake_dmabuf_params(64 * 32 * 4, 64 * 4, 0);
    p.create(64, 32, ARGB8888, wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags::empty());
    c.wait("created", |a| a.has("params.created"));

    let afbc = 0x0800_0000_0000_0001; // an ARM modifier we do not advertise
    let p = c.fake_dmabuf_params(64 * 32 * 4, 64 * 4, afbc);
    p.create(64, 32, ARGB8888, wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags::empty());
    c.wait("failed", |a| a.has("params.failed"));
    server.alive();
}

#[test]
fn protocol_errors_kill_the_client() {
    for (name, w, h, size, stride, format) in [
        ("twl-dma-small", 64, 32, 100u64, 256u32, ARGB8888),   // buffer larger than the fd: out_of_bounds
        ("twl-dma-fmt-bad", 64, 32, 8192, 256, NV12),          // format not advertised: invalid_format
        ("twl-dma-dim", 0, 32, 8192, 256, ARGB8888),           // invalid_dimensions
    ] {
        let server = common::spawn_dmabuf_server(name, (200, 100));
        let mut c = common::Client::connect(&server, false);
        let p = c.fake_dmabuf_params(size, stride, 0);
        p.create_immed(w, h, format, wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags::empty(), &c.queue.handle(), ());
        assert!(c.queue.roundtrip(&mut c.app).is_err(), "{name} must be a protocol error");
        server.alive();
    }
}

/// With a renderer, commits are imported lazily when a frame is drawn: a buffer replaced before that is never
/// imported, and every buffer still comes back to the client (here every import fails on lavapipe).
#[test]
fn gpu_lazy_import_releases_replaced_and_failed_buffers() {
    let server = common::spawn_gpu_dmabuf_server("twl-dma-lazy", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(10, 10, 0xFF000000);
    c.wait("mapped", |a| a.has("kb.enter"));
    c.app.log.clear();
    for _ in 0..3 {
        let buf = c.dmabuf_immed(64, 32, ARGB8888);
        win.surface.attach(Some(&buf), 0, 0);
        win.surface.commit();
    }
    c.wait("all three released", |a| a.log.iter().filter(|l| *l == "buffer.release").count() == 3);
    server.alive();
}

const NO_FLAGS: wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags = wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags::empty();

#[test]
fn params_protocol_errors() {
    type Case = (&'static str, fn(&mut common::Client));
    let cases: [Case; 5] = [
        ("already_used: create_immed twice on one params", |c| {
            let p = c.fake_dmabuf_params(64 * 32 * 4, 64 * 4, 0);
            p.create_immed(64, 32, ARGB8888, NO_FLAGS, &c.queue.handle(), ());
            p.create_immed(64, 32, ARGB8888, NO_FLAGS, &c.queue.handle(), ());
        }),
        ("already_used: create after create_immed", |c| {
            let p = c.fake_dmabuf_params(64 * 32 * 4, 64 * 4, 0);
            p.create_immed(64, 32, ARGB8888, NO_FLAGS, &c.queue.handle(), ());
            p.create(64, 32, ARGB8888, NO_FLAGS);
        }),
        ("plane_idx: only plane 0 exists for these formats", |c| {
            let p = c.empty_params();
            c.add_plane(&p, 1, 8192, 256);
        }),
        ("plane_set: plane 0 added twice", |c| {
            let p = c.empty_params();
            c.add_plane(&p, 0, 8192, 256);
            c.add_plane(&p, 0, 8192, 256);
        }),
        ("incomplete: no plane added", |c| {
            let p = c.empty_params();
            p.create_immed(64, 32, ARGB8888, NO_FLAGS, &c.queue.handle(), ());
        }),
    ];
    for (i, (name, f)) in cases.iter().enumerate() {
        let sock: &'static str = Box::leak(format!("twl-dma-perr{i}").into_boxed_str());
        let server = common::spawn_dmabuf_server(sock, (200, 100));
        let mut c = common::Client::connect(&server, false);
        f(&mut c);
        assert!(c.queue.roundtrip(&mut c.app).is_err(), "{name} must be a protocol error");
        server.alive();
    }
}

/// A burst of commits: with lazy import most buffers are replaced before they are drawn; every one still comes back.
#[test]
fn gpu_a_burst_of_dmabuf_commits_releases_every_buffer() {
    let server = common::spawn_gpu_dmabuf_server("twl-dma-burst", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(10, 10, 0xFF000000);
    c.wait("mapped", |a| a.has("kb.enter"));
    c.app.log.clear();
    for _ in 0..50 {
        let buf = c.dmabuf_immed(64, 32, ARGB8888);
        win.surface.attach(Some(&buf), 0, 0);
        win.surface.commit();
    }
    c.wait("all 50 released", |a| a.count("buffer.release") == 50);
    server.alive();
}

#[test]
fn a_64_bit_format_needs_eight_bytes_a_pixel_of_stride() {
    use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags;
    const ABGR16161616F: u32 = 0x4834_4241;
    let server = common::spawn_dmabuf_server("twl-dma-wide", (200, 100));
    let mut c = common::Client::connect(&server, false);
    c.fake_dmabuf_params(64 * 32 * 8, 64 * 8, 0).create(64, 32, ABGR16161616F, Flags::empty());
    c.wait("created", |a| a.has("params.created"));
    // a stride that would do for 8-bit pixels
    c.fake_dmabuf_params(64 * 32 * 8, 64 * 4, 0).create(64, 32, ABGR16161616F, Flags::empty());
    c.wait("failed", |a| a.has("params.failed"));
    server.alive();
}

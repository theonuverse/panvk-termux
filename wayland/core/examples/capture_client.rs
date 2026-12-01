//! Screenshot client for the phone tests (what grim does): `capture_client [region x y w h | ext]` copies the output through
//! zwlr_screencopy_v1 (or, with `ext`, ext_image_copy_capture_v1) into an shm buffer and prints "capture: <w>x<h> nonblack=<percent> avg=<r>,<g>,<b>" (and writes
//! `$HOME/capture.ppm`).
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_output::WlOutput, wl_registry::WlRegistry, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::image_capture_source::v1::client::{ext_image_capture_source_v1::ExtImageCaptureSourceV1, ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

#[derive(Default)]
struct App {
    info: Option<(u32, u32, u32)>,
    ready: bool,
    failed: bool,
    session_done: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ZwlrScreencopyFrameV1, ()> for App {
    fn event(app: &mut Self, _: &ZwlrScreencopyFrameV1, e: zwlr_screencopy_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwlr_screencopy_frame_v1::Event::Buffer { width, height, stride, .. } => app.info = Some((width, height, stride)),
            zwlr_screencopy_frame_v1::Event::Ready { .. } => app.ready = true,
            zwlr_screencopy_frame_v1::Event::Failed => app.failed = true,
            _ => {}
        }
    }
}
impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for App {
    fn event(app: &mut Self, _: &ExtImageCopyCaptureSessionV1, e: ext_image_copy_capture_session_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => app.info = Some((width, height, width * 4)),
            ext_image_copy_capture_session_v1::Event::Done => app.session_done = true,
            ext_image_copy_capture_session_v1::Event::Stopped => app.failed = true,
            _ => {}
        }
    }
}
impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for App {
    fn event(app: &mut Self, _: &ExtImageCopyCaptureFrameV1, e: ext_image_copy_capture_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            ext_image_copy_capture_frame_v1::Event::Ready => app.ready = true,
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => app.failed = true,
            _ => {}
        }
    }
}
delegate_noop!(App: ExtImageCaptureSourceV1);
delegate_noop!(App: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(App: ExtImageCopyCaptureManagerV1);
delegate_noop!(App: ZwlrScreencopyManagerV1);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: ignore WlOutput);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let output: WlOutput = globals.bind(&qh, 1..=4, ()).unwrap();
    let mut app = App::default();
    let ext = args.first().map(String::as_str) == Some("ext");
    // the protocol-specific part: ask for a frame, learn the buffer size, then `copy` into a buffer
    let mut wlr_frame = None;
    let mut ext_session = None;
    if ext {
        let src_mgr: ExtOutputImageCaptureSourceManagerV1 = globals.bind(&qh, 1..=1, ()).expect("ext_output_image_capture_source_manager_v1");
        let copy_mgr: ExtImageCopyCaptureManagerV1 = globals.bind(&qh, 1..=1, ()).expect("ext_image_copy_capture_manager_v1");
        let source = src_mgr.create_source(&output, &qh, ());
        ext_session = Some(copy_mgr.create_session(&source, Options::empty(), &qh, ()));
        while !app.session_done && !app.failed {
            queue.blocking_dispatch(&mut app).unwrap();
        }
    } else {
        let mgr: ZwlrScreencopyManagerV1 = globals.bind(&qh, 1..=3, ()).expect("zwlr_screencopy_manager_v1");
        wlr_frame = Some(if args.first().map(String::as_str) == Some("region") {
            let n: Vec<i32> = args[1..].iter().map(|a| a.parse().unwrap()).collect();
            mgr.capture_output_region(0, &output, n[0], n[1], n[2], n[3], &qh, ())
        } else {
            mgr.capture_output(0, &output, &qh, ())
        });
        while app.info.is_none() && !app.failed {
            queue.blocking_dispatch(&mut app).unwrap();
        }
    }
    if app.failed {
        println!("capture: failed");
        return;
    }
    let (w, h, stride) = app.info.unwrap();
    let size = (stride * h) as usize;
    let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"capture".as_ptr(), 0u32) };
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let file = std::fs::File::from(fd.try_clone().unwrap());
    file.set_len(size as u64).unwrap();
    let map = unsafe { memmap2::MmapMut::map_mut(&file).unwrap() };
    let pool = shm.create_pool(fd.as_fd(), size as i32, &qh, ());
    let buf = pool.create_buffer(0, w as i32, h as i32, stride as i32, Format::Xrgb8888, &qh, ());
    if let Some(frame) = wlr_frame {
        frame.copy(&buf);
    } else if let Some(session) = ext_session {
        let frame = session.create_frame(&qh, ());
        frame.attach_buffer(&buf);
        frame.damage_buffer(0, 0, w as i32, h as i32);
        frame.capture();
    }
    while !app.ready && !app.failed {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    if app.failed {
        println!("capture: failed");
        return;
    }
    let (mut nonblack, mut sum) = (0u64, [0u64; 3]);
    for px in map.chunks_exact(4) {
        if px[0] > 8 || px[1] > 8 || px[2] > 8 {
            nonblack += 1;
        }
        for (i, c) in [px[2], px[1], px[0]].into_iter().enumerate() {
            sum[i] += c as u64;
        }
    }
    let n = (w * h) as u64;
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(mut f) = std::fs::File::create(format!("{home}/capture.ppm")) {
            let _ = write!(f, "P6\n{w} {h}\n255\n");
            let rgb: Vec<u8> = map.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
            let _ = f.write_all(&rgb);
        }
    }
    println!("capture: {w}x{h} nonblack={} avg={},{},{}", nonblack * 100 / n, sum[0] / n, sum[1] / n, sum[2] / n);
}

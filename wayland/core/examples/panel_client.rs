//! A minimal panel for the phone tests: a bar on one edge (layer-shell, exclusive zone), solid colour with a few coloured squares.
//! `panel_client [top|bottom] [height-in-logical-px]` prints "panel: configured <w>x<h>" and "panel: mapped".
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

struct App {
    shm: WlShm,
    surface: WlSurface,
    mapped: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for App {
    fn event(app: &mut Self, ls: &ZwlrLayerSurfaceV1, e: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        match e {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                ls.ack_configure(serial);
                println!("panel: configured {width}x{height}");
                let (w, h) = (width as i32, height as i32);
                let stride = w * 4;
                let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"panel".as_ptr(), 1u32) };
                let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
                std::fs::File::from(fd.try_clone().unwrap()).set_len((stride * h) as u64).unwrap();
                let mut map = unsafe { memmap2::MmapMut::map_mut(&std::fs::File::from(fd.try_clone().unwrap())).unwrap() };
                for (i, px) in map.chunks_exact_mut(4).enumerate() {
                    let (x, y) = ((i as i32) % w, (i as i32) / w);
                    // blue bar (BGRA), with a red, a green and a yellow square near the left end
                    let sq = |n: i32| x >= 12 + n * (h + 6) && x < 12 + n * (h + 6) + h - 12 && y >= 6 && y < h - 6;
                    let c: [u8; 4] = if sq(0) { [0x40, 0x40, 0xe0, 255] } else if sq(1) { [0x40, 0xc0, 0x40, 255] } else if sq(2) { [0x30, 0xd0, 0xe0, 255] } else { [0xc0, 0x40, 0x20, 255] };
                    px.copy_from_slice(&c);
                }
                let pool = app.shm.create_pool(fd.as_fd(), stride * h, qh, ());
                let buf = pool.create_buffer(0, w, h, stride, Format::Argb8888, qh, ());
                app.surface.attach(Some(&buf), 0, 0);
                app.surface.commit();
                if !app.mapped {
                    app.mapped = true;
                    println!("panel: mapped");
                }
            }
            zwlr_layer_surface_v1::Event::Closed => std::process::exit(0),
            _ => {}
        }
    }
}
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: ZwlrLayerShellV1);

fn main() {
    let mut args = std::env::args().skip(1);
    let edge = args.next().unwrap_or_else(|| "top".into());
    let height: u32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(48);
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=5, ()).expect("zwlr_layer_shell_v1");
    let surface = compositor.create_surface(&qh, ());
    let ls = shell.get_layer_surface(&surface, None, Layer::Top, "panel_client".into(), &qh, ());
    let side = if edge == "bottom" { Anchor::Bottom } else { Anchor::Top };
    ls.set_anchor(side | Anchor::Left | Anchor::Right);
    ls.set_size(0, height);
    ls.set_exclusive_zone(height as i32);
    surface.commit();
    let mut app = App { shm, surface, mapped: false };
    loop {
        queue.blocking_dispatch(&mut app).unwrap();
    }
}

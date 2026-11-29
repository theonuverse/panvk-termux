//! Test client for the phone (build with `cargo build --release --target aarch64-linux-android --example phone_client`,
//! run inside Termux): `phone_client shm` or `phone_client dmabuf`. Draws colour bars and a moving white bar so
//! stale or torn frames are visible, and prints the frame rate every second.
//!
//! dmabuf buffers come from /dev/dma_heap/system (LINEAR XRGB8888), written by the CPU between DMA_BUF_IOCTL_SYNC calls.
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::time::Instant;
use wayland_client::protocol::{wl_buffer::{self, WlBuffer}, wl_callback::WlCallback, wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{zwp_linux_buffer_params_v1::Flags, zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1};
use wayland_protocols::xdg::shell::client::{xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase}};

const XRGB8888: u32 = 0x3432_5258;

struct Buf {
    wl: WlBuffer,
    map: memmap2::MmapMut,
    fd: Option<OwnedFd>, // dma-buf, for the sync ioctls
    free: bool,
}

struct App {
    size: (i32, i32),
    configured: bool,
    frame_pending: bool,
    bufs: Vec<Buf>,
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<XdgWmBase, ()> for App {
    fn event(_: &mut Self, b: &XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            b.pong(serial);
        }
    }
}
impl Dispatch<XdgSurface, ()> for App {
    fn event(a: &mut Self, s: &XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            s.ack_configure(serial);
            a.configured = true;
        }
    }
}
impl Dispatch<XdgToplevel, ()> for App {
    fn event(a: &mut Self, _: &XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => a.size = (width, height),
            xdg_toplevel::Event::Close => std::process::exit(0),
            _ => {}
        }
    }
}
impl Dispatch<WlCallback, ()> for App {
    fn event(a: &mut Self, _: &WlCallback, _: wayland_client::protocol::wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        a.frame_pending = false;
    }
}
impl Dispatch<WlBuffer, usize> for App {
    fn event(a: &mut Self, _: &WlBuffer, e: wl_buffer::Event, i: &usize, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_buffer::Event::Release = e {
            a.bufs[*i].free = true;
        }
    }
}
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore ZwpLinuxDmabufV1);
impl Dispatch<wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1, ()> for App {
    fn event(_: &mut Self, _: &wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1, _: wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

#[repr(C)]
struct HeapAlloc {
    len: u64,
    fd: u32,
    fd_flags: u32,
    heap_flags: u64,
}

fn dma_heap_alloc(len: u64) -> std::io::Result<OwnedFd> {
    let heap = std::fs::OpenOptions::new().read(true).open("/dev/dma_heap/system")?; // the heap nodes are 0444: the alloc ioctl works on a read-only fd
    let mut a = HeapAlloc { len, fd: 0, fd_flags: (libc::O_RDWR | libc::O_CLOEXEC) as u32, heap_flags: 0 };
    const DMA_HEAP_IOCTL_ALLOC: libc::c_ulong = 0xC018_4800; // _IOWR('H', 0, struct dma_heap_allocation_data)
    if unsafe { libc::ioctl(heap.as_raw_fd(), DMA_HEAP_IOCTL_ALLOC as _, &mut a) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(a.fd as i32) })
}

fn sync(fd: &OwnedFd, flags: u64) {
    const DMA_BUF_IOCTL_SYNC: libc::c_ulong = 0x4008_6200; // _IOW('b', 0, struct dma_buf_sync)
    unsafe { libc::ioctl(fd.as_raw_fd(), DMA_BUF_IOCTL_SYNC as _, &flags) };
}

/// Colour bars with a white bar at `t`; XRGB8888.
fn paint(px: &mut [u8], w: usize, h: usize, stride: usize, t: usize) {
    const BARS: [u32; 6] = [0xFFFF0000, 0xFF00FF00, 0xFF0000FF, 0xFFFFFF00, 0xFF00FFFF, 0xFFFF00FF];
    let bar_x = (t * 12) % w;
    for y in 0..h {
        let row = &mut px[y * stride..y * stride + w * 4];
        for x in 0..w {
            let c = if x >= bar_x && x < bar_x + 16 { 0xFFFFFFFF } else { BARS[y * 6 / h] };
            row[x * 4..x * 4 + 4].copy_from_slice(&c.to_le_bytes());
        }
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode != "shm" && mode != "dmabuf" {
        eprintln!("usage: phone_client shm|dmabuf");
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR (is the app running?)");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm: XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let dmabuf: Option<ZwpLinuxDmabufV1> = globals.bind(&qh, 3..=3, ()).ok();

    let surface = compositor.create_surface(&qh, ());
    let xs = wm.get_xdg_surface(&surface, &qh, ());
    let tl = xs.get_toplevel(&qh, ());
    tl.set_title(format!("phone_client {mode}"));
    surface.commit();

    let mut app = App { size: (640, 480), configured: false, frame_pending: false, bufs: vec![] };
    while !app.configured {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    let (w, h) = (app.size.0 as usize, app.size.1 as usize);
    // the GPU wants an aligned row pitch for dma-bufs (a window width such as 683 at scale 1.875 is not); shm takes any
    let stride = if mode == "dmabuf" { (w * 4).next_multiple_of(64) } else { w * 4 };
    let len = stride * h;
    println!("{mode}: {w}x{h}");

    for i in 0..3 {
        if mode == "shm" {
            let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"phone_client".as_ptr(), 1u32) }; // no libc wrapper below API 30
            assert!(raw >= 0);
            let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
            std::fs::File::from(fd.try_clone().unwrap()).set_len(len as u64).unwrap();
            let map = unsafe { memmap2::MmapMut::map_mut(&std::fs::File::from(fd.try_clone().unwrap())).unwrap() };
            let pool = shm.create_pool(fd.as_fd(), len as i32, &qh, ());
            let wl = pool.create_buffer(0, w as i32, h as i32, stride as i32, Format::Xrgb8888, &qh, i);
            app.bufs.push(Buf { wl, map, fd: None, free: true });
        } else {
            let dmabuf = dmabuf.as_ref().expect("the compositor has no linux-dmabuf (renderer without dma-buf import?)");
            let fd = dma_heap_alloc(len as u64).expect("/dev/dma_heap/system");
            let map = unsafe { memmap2::MmapMut::map_mut(&std::fs::File::from(fd.try_clone().unwrap())).unwrap() };
            let params = dmabuf.create_params(&qh, ());
            params.add(fd.as_fd(), 0, 0, stride as u32, 0, 0); // LINEAR
            let wl = params.create_immed(w as i32, h as i32, XRGB8888, Flags::empty(), &qh, i);
            app.bufs.push(Buf { wl, map, fd: Some(fd), free: true });
        }
    }

    let (mut t, mut frames, mut last) = (0usize, 0u32, Instant::now());
    loop {
        // wait for a free buffer and the previous frame callback
        loop {
            queue.dispatch_pending(&mut app).unwrap();
            if !app.frame_pending && app.bufs.iter().any(|b| b.free) {
                break;
            }
            queue.flush().unwrap();
            queue.blocking_dispatch(&mut app).unwrap();
        }
        let i = app.bufs.iter().position(|b| b.free).unwrap();
        let b = &mut app.bufs[i];
        if let Some(fd) = &b.fd {
            sync(fd, 0b010); // START | WRITE
        }
        paint(&mut b.map, w, h, stride, t);
        if let Some(fd) = &b.fd {
            sync(fd, 0b110); // END | WRITE
        }
        b.free = false;
        surface.attach(Some(&b.wl), 0, 0);
        surface.damage_buffer(0, 0, w as i32, h as i32);
        surface.frame(&qh, ());
        app.frame_pending = true;
        surface.commit();
        t += 1;
        frames += 1;
        if last.elapsed().as_secs() >= 1 {
            println!("{frames} fps");
            frames = 0;
            last = Instant::now();
        }
    }
}

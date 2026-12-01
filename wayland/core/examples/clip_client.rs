//! Clipboard test client for the phone: `clip_client set <word>` becomes the selection owner offering <word> as text,
//! `clip_client get` prints "types: <the offered mime types>" and "clip: <text>" for every selection it is offered. Maps a small window so it gets keyboard focus.
const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfd, 0xd4, 0x9a, 0x73, 0x00, 0x00, 0x00, 0x10, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x44, 0x0c, 0x10, 0x0a, 0x00, 0x1f, 0xee, 0x03, 0xfd, 0x8b, 0x5f, 0x14, 0xd4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
use std::io::{Read, Write};
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_data_device::{self, WlDataDevice}, wl_data_device_manager::WlDataDeviceManager,
    wl_data_offer::{self, WlDataOffer}, wl_data_source::{self, WlDataSource}, wl_keyboard::{self, WlKeyboard}, wl_registry::WlRegistry,
    wl_seat::{self, WlSeat}, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase}};

struct App {
    text: String,
    serial: Option<u32>,
    selection: Option<WlDataOffer>,
    changed: bool,
    /// the types the newest selection offer lists
    types: Vec<String>,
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
    fn event(_: &mut Self, s: &XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            s.ack_configure(serial);
        }
    }
}
impl Dispatch<XdgToplevel, ()> for App {
    fn event(_: &mut Self, _: &XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_toplevel::Event::Close = e {
            std::process::exit(0);
        }
    }
}
impl Dispatch<WlSeat, ()> for App {
    fn event(_: &mut Self, seat: &WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { .. } = e {
            seat.get_keyboard(qh, ());
        }
    }
}
impl Dispatch<WlKeyboard, ()> for App {
    fn event(app: &mut Self, _: &WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_keyboard::Event::Enter { serial, .. } = e {
            app.serial = Some(serial);
        }
    }
}
impl Dispatch<WlDataDevice, ()> for App {
    fn event(app: &mut Self, _: &WlDataDevice, e: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_device::Event::DataOffer { .. } => app.types.clear(),
            wl_data_device::Event::Selection { id } => {
                app.selection = id;
                app.changed = true;
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ())]);
}
impl Dispatch<WlDataOffer, ()> for App {
    fn event(app: &mut Self, _: &WlDataOffer, e: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            app.types.push(mime_type);
        }
    }
}
impl Dispatch<WlDataSource, ()> for App {
    fn event(app: &mut Self, _: &WlDataSource, e: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_source::Event::Send { fd, mime_type } => {
                let _ = std::fs::File::from(fd).write_all(if mime_type == "image/png" { PNG } else { app.text.as_bytes() });
            }
            wl_data_source::Event::Cancelled => println!("cancelled"),
            _ => {}
        }
    }
}
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: WlDataDeviceManager);

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    let text = args.next().unwrap_or_default();
    if mode != "set" && mode != "set-png" && mode != "get" {
        eprintln!("usage: clip_client set <word> | set-png | get");
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm: XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).unwrap();
    let mgr: WlDataDeviceManager = globals.bind(&qh, 1..=3, ()).unwrap();
    let device = mgr.get_data_device(&seat, &qh, ());

    let surface = compositor.create_surface(&qh, ());
    let xs = wm.get_xdg_surface(&surface, &qh, ());
    xs.get_toplevel(&qh, ()).set_title(format!("clip_client {mode}"));
    surface.commit();
    let mut app = App { text, serial: None, selection: None, changed: false, types: Vec::new() };
    queue.roundtrip(&mut app).unwrap();

    // a small window so the client maps and gets keyboard focus (the selection is offered to the focused client)
    let (w, h) = (64i32, 64i32);
    let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"clip_client".as_ptr(), 1u32) };
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    std::fs::File::from(fd.try_clone().unwrap()).set_len((w * h * 4) as u64).unwrap();
    let pool = shm.create_pool(fd.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, Format::Xrgb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    println!("{mode}: ready");

    let mut done_set = false;
    loop {
        queue.blocking_dispatch(&mut app).unwrap();
        if (mode == "set" || mode == "set-png") && !done_set {
            if let Some(serial) = app.serial {
                let src = mgr.create_data_source(&qh, ());
                let offers: &[&str] = if mode == "set-png" { &["image/png"] } else { &["text/plain;charset=utf-8", "text/plain"] };
                for m in offers {
                    src.offer((*m).into());
                }
                device.set_selection(Some(&src), serial);
                std::mem::forget(src);
                done_set = true;
                println!("set: selection owned");
            }
        }
        if mode == "get" && app.changed {
            app.changed = false;
            if let Some(offer) = app.selection.clone() {
                println!("types: {}", app.types.join(","));
                if app.types.iter().any(|t| t == "image/png") {
                    let mut fds = [0i32; 2];
                    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
                    let (r, wr) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
                    offer.receive("image/png".into(), wr.as_fd());
                    drop(wr);
                    queue.flush().unwrap();
                    let mut bytes = Vec::new();
                    std::fs::File::from(r).read_to_end(&mut bytes).unwrap();
                    println!("png: {} {}", bytes.len(), if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { "valid" } else { "invalid" });
                    continue;
                }
                let mut fds = [0i32; 2];
                assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
                let (r, wr) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
                offer.receive("text/plain;charset=utf-8".into(), wr.as_fd());
                drop(wr);
                queue.flush().unwrap();
                let mut got = String::new();
                std::fs::File::from(r).read_to_string(&mut got).unwrap();
                println!("clip: {got}");
            }
        }
    }
}

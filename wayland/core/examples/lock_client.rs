//! Pointer-lock test client for the phone: maps a window, locks the pointer when it enters, and prints the running total of the
//! zwp_relative_pointer_v1 deltas ("rel <sum x> <sum y> <events>", every 10th event and the first).
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_pointer::{self, WlPointer}, wl_registry::WlRegistry, wl_seat::{self, WlSeat},
    wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::pointer_constraints::zv1::client::{
    zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
    zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
    zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
};
use wayland_protocols::xdg::shell::client::{xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase}};

struct App {
    constraints: ZwpPointerConstraintsV1,
    surface: WlSurface,
    pointer: Option<WlPointer>,
    locked: bool,
    sum: (f64, f64),
    events: u32,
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
    fn event(app: &mut Self, seat: &WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities } = e {
            if app.pointer.is_none() && capabilities.into_result().is_ok_and(|c| c.contains(wl_seat::Capability::Pointer)) {
                app.pointer = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}
impl Dispatch<WlPointer, ()> for App {
    fn event(app: &mut Self, p: &WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_pointer::Event::Enter { .. } = e {
            println!("enter");
            if !app.locked {
                app.locked = true;
                std::mem::forget(app.constraints.lock_pointer(&app.surface, p, None, Lifetime::Persistent, qh, ()));
            }
        }
    }
}
impl Dispatch<ZwpLockedPointerV1, ()> for App {
    fn event(_: &mut Self, _: &ZwpLockedPointerV1, e: zwp_locked_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_locked_pointer_v1::Event::Locked => println!("locked"),
            zwp_locked_pointer_v1::Event::Unlocked => println!("unlocked"),
            _ => {}
        }
    }
}
impl Dispatch<ZwpRelativePointerV1, ()> for App {
    fn event(app: &mut Self, _: &ZwpRelativePointerV1, e: zwp_relative_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = e {
            app.sum = (app.sum.0 + dx, app.sum.1 + dy);
            app.events += 1;
            if app.events == 1 || app.events % 10 == 0 {
                println!("rel {} {} {}", app.sum.0.round(), app.sum.1.round(), app.events);
            }
        }
    }
}
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: ZwpPointerConstraintsV1);
delegate_noop!(App: ZwpRelativePointerManagerV1);

fn main() {
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm: XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let _seat: WlSeat = globals.bind(&qh, 1..=7, ()).unwrap(); // its capabilities event creates the pointer
    let constraints: ZwpPointerConstraintsV1 = globals.bind(&qh, 1..=1, ()).unwrap();
    let rel_mgr: ZwpRelativePointerManagerV1 = globals.bind(&qh, 1..=1, ()).unwrap();

    let surface = compositor.create_surface(&qh, ());
    let xs = wm.get_xdg_surface(&surface, &qh, ());
    xs.get_toplevel(&qh, ()).set_title("lock_client".into());
    surface.commit();
    let mut app = App { constraints, surface: surface.clone(), pointer: None, locked: false, sum: (0.0, 0.0), events: 0 };
    queue.roundtrip(&mut app).unwrap();
    let pointer = app.pointer.clone().expect("a pointer (is a mouse attached?)");
    std::mem::forget(rel_mgr.get_relative_pointer(&pointer, &qh, ()));

    // a window of 256x256 in the middle of the screen (the compositor centres it), so the Android pointer can be inside it
    let (w, h) = (256i32, 256i32);
    let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"lock_client".as_ptr(), 1u32) };
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    std::fs::File::from(fd.try_clone().unwrap()).set_len((w * h * 4) as u64).unwrap();
    let pool = shm.create_pool(fd.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, Format::Xrgb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    println!("ready");
    loop {
        queue.blocking_dispatch(&mut app).unwrap();
    }
}

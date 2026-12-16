//! Input test client for the phone tests. Maps a window as big as the screen and prints what arrives:
//!   `input_client tablet`  binds zwp_tablet_v2 and prints "tablet: tool_added", "proximity_in", "down", "motion <x> <y>", "pressure <n>", "up", "proximity_out"
//!   `input_client dnd`     a touch that starts on the left half starts a drag (text/plain "dnd-payload"); the right half is the drop target.
//!   `input_client touch`   prints "touch: down <id>", "touch: motion <id>", "touch: up <id>", "gesture: pinch begin|update <scale>|end", "gesture: swipe begin <fingers>|end", "pointer: axis <v>", "key <evdev code> down|up", "mods <depressed>"
//!                          (dnd) prints "dnd: started", "enter <x> <y>", "drop", "got <text>", "finished"
use std::io::{Read, Write};
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_data_device::{self, WlDataDevice}, wl_data_device_manager::{DndAction, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer}, wl_data_source::{self, WlDataSource}, wl_keyboard::{self, WlKeyboard}, wl_registry::WlRegistry, wl_pointer::{self, WlPointer}, wl_seat::{self, WlSeat}, wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool, wl_surface::WlSurface, wl_touch::{self, WlTouch},
};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1::{self, ZwpPointerGesturePinchV1}, zwp_pointer_gesture_swipe_v1::{self, ZwpPointerGestureSwipeV1}, zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2, zwp_tablet_pad_v2::ZwpTabletPadV2, zwp_tablet_seat_v2::{self, ZwpTabletSeatV2}, zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::ZwpTabletV2,
};
use wayland_protocols::xdg::shell::client::{xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase}};

struct App {
    size: (i32, i32),
    configured: bool,
    surface: Option<WlSurface>,
    touch_log: bool,
    device: Option<WlDataDevice>,
    mgr: Option<WlDataDeviceManager>,
    offer: Option<WlDataOffer>,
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
    fn event(app: &mut Self, s: &XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            s.ack_configure(serial);
            app.configured = true;
        }
    }
}
impl Dispatch<XdgToplevel, ()> for App {
    fn event(app: &mut Self, _: &XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => app.size = (width, height),
            xdg_toplevel::Event::Close => std::process::exit(0),
            _ => {}
        }
    }
}
impl Dispatch<WlSeat, ()> for App {
    fn event(_: &mut Self, _: &WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlTouch, ()> for App {
    fn event(app: &mut Self, _: &WlTouch, e: wl_touch::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        match &e {
            wl_touch::Event::Down { id, .. } if app.touch_log => println!("touch: down {id}"),
            wl_touch::Event::Motion { id, .. } if app.touch_log => println!("touch: motion {id}"),
            wl_touch::Event::Up { id, .. } if app.touch_log => println!("touch: up {id}"),
            _ => {}
        }
        if let wl_touch::Event::Down { serial, x, .. } = e {
            if app.mgr.is_some() && x < app.size.0 as f64 / 2.0 {
                let (mgr, device, surface) = (app.mgr.as_ref().unwrap(), app.device.as_ref().unwrap(), app.surface.as_ref().unwrap());
                let src = mgr.create_data_source(qh, ());
                src.offer("text/plain".into());
                src.set_actions(DndAction::Copy);
                device.start_drag(Some(&src), surface, None, serial);
                std::mem::forget(src);
                println!("dnd: started");
            }
        }
    }
}
impl Dispatch<WlDataDevice, ()> for App {
    fn event(app: &mut Self, _: &WlDataDevice, e: wl_data_device::Event, _: &(), conn: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_device::Event::Enter { serial, x, y, id, .. } => {
                println!("dnd: enter {} {}", x as i32, y as i32);
                if let Some(offer) = id {
                    offer.accept(serial, Some("text/plain".into()));
                    offer.set_actions(DndAction::Copy, DndAction::Copy);
                    app.offer = Some(offer);
                }
            }
            wl_data_device::Event::Drop => {
                println!("dnd: drop");
                if let Some(offer) = app.offer.clone() {
                    let mut fds = [0i32; 2];
                    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
                    let (r, wr) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
                    offer.receive("text/plain".into(), wr.as_fd());
                    drop(wr);
                    let _ = conn.flush();
                    // the source (this same client) answers `send` through the event loop below, so the pipe is read on another thread
                    let conn = conn.clone();
                    std::thread::spawn(move || {
                        let mut got = String::new();
                        let _ = std::fs::File::from(r).read_to_string(&mut got);
                        println!("dnd: got {got}");
                        offer.finish();
                        let _ = conn.flush();
                    });
                }
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ())]);
}
impl Dispatch<WlDataOffer, ()> for App {
    fn event(_: &mut Self, _: &WlDataOffer, _: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataSource, ()> for App {
    fn event(_: &mut Self, _: &WlDataSource, e: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_source::Event::Send { fd, .. } => {
                let _ = std::fs::File::from(fd).write_all(b"dnd-payload");
            }
            wl_data_source::Event::DndFinished => println!("dnd: finished"),
            wl_data_source::Event::Cancelled => println!("dnd: cancelled"),
            _ => {}
        }
    }
}
impl Dispatch<WlPointer, ()> for App {
    fn event(_: &mut Self, _: &WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_pointer::Event::Axis { value, .. } => println!("pointer: axis {}", value as i32),
            wl_pointer::Event::Button { button, state, .. } => println!("pointer: button {button} {state:?}"),
            wl_pointer::Event::Enter { .. } => println!("pointer: enter"),
            _ => {}
        }
    }
}
impl Dispatch<ZwpPointerGesturePinchV1, ()> for App {
    fn event(_: &mut Self, _: &ZwpPointerGesturePinchV1, e: zwp_pointer_gesture_pinch_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_pointer_gesture_pinch_v1::Event::Begin { fingers, .. } => println!("gesture: pinch begin {fingers}"),
            zwp_pointer_gesture_pinch_v1::Event::Update { scale, .. } => println!("gesture: pinch update {:.2}", scale),
            zwp_pointer_gesture_pinch_v1::Event::End { .. } => println!("gesture: pinch end"),
            _ => {}
        }
    }
}
impl Dispatch<ZwpPointerGestureSwipeV1, ()> for App {
    fn event(_: &mut Self, _: &ZwpPointerGestureSwipeV1, e: zwp_pointer_gesture_swipe_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_pointer_gesture_swipe_v1::Event::Begin { fingers, .. } => println!("gesture: swipe begin {fingers}"),
            zwp_pointer_gesture_swipe_v1::Event::Update { dx, .. } => println!("gesture: swipe update {}", dx as i32),
            zwp_pointer_gesture_swipe_v1::Event::End { .. } => println!("gesture: swipe end"),
            _ => {}
        }
    }
}
impl Dispatch<WlKeyboard, ()> for App {
    fn event(_: &mut Self, _: &WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Key { key, state, .. } => println!("key {key} {}", if matches!(state, wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed)) { "down" } else { "up" }),
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => println!("mods {mods_depressed}"),
            _ => {}
        }
    }
}
delegate_noop!(App: ZwpPointerGesturesV1);
impl Dispatch<ZwpTabletSeatV2, ()> for App {
    fn event(_: &mut Self, _: &ZwpTabletSeatV2, e: zwp_tablet_seat_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let zwp_tablet_seat_v2::Event::ToolAdded { .. } = e {
            println!("tablet: tool_added");
        }
    }
    wayland_client::event_created_child!(App, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ())
    ]);
}
impl Dispatch<ZwpTabletToolV2, ()> for App {
    fn event(_: &mut Self, _: &ZwpTabletToolV2, e: zwp_tablet_tool_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwp_tablet_tool_v2::Event;
        match e {
            Event::ProximityIn { .. } => println!("tablet: proximity_in"),
            Event::ProximityOut => println!("tablet: proximity_out"),
            Event::Down { .. } => println!("tablet: down"),
            Event::Up => println!("tablet: up"),
            Event::Motion { x, y } => println!("tablet: motion {} {}", x as i32, y as i32),
            Event::Pressure { pressure } => println!("tablet: pressure {pressure}"),
            _ => {}
        }
    }
}
delegate_noop!(App: ignore ZwpTabletV2);
delegate_noop!(App: ignore ZwpTabletPadV2);
delegate_noop!(App: ZwpTabletManagerV2);
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: WlDataDeviceManager);

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode != "tablet" && mode != "dnd" && mode != "touch" {
        eprintln!("usage: input_client tablet | dnd | touch");
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY / XDG_RUNTIME_DIR");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm: XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).unwrap();
    let mut app = App { size: (400, 400), configured: false, surface: None, touch_log: false, device: None, mgr: None, offer: None };

    let surface = compositor.create_surface(&qh, ());
    let xs = wm.get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_title(format!("input_client {mode}"));
    top.set_fullscreen(None); // new windows float; the tests send input to screen positions
    surface.commit();
    while !app.configured {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    let (w, h) = app.size;
    let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"input_client".as_ptr(), 1u32) };
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let file = std::fs::File::from(fd.try_clone().unwrap());
    file.set_len((w * h * 4) as u64).unwrap();
    let mut map = unsafe { memmap2::MmapMut::map_mut(&file).unwrap() };
    for (i, px) in map.chunks_exact_mut(4).enumerate() {
        // left half dark blue (drag source), right half dark green (drop target)
        let left = (i as i32 % w) < w / 2;
        px.copy_from_slice(if left { &[0x80, 0x20, 0x20, 0xFF] } else { &[0x20, 0x80, 0x20, 0xFF] });
    }
    let pool = shm.create_pool(fd.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, Format::Xrgb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    app.surface = Some(surface);

    if mode == "tablet" {
        let mgr: ZwpTabletManagerV2 = globals.bind(&qh, 1..=2, ()).expect("zwp_tablet_manager_v2");
        let _ts = mgr.get_tablet_seat(&seat, &qh, ());
        std::mem::forget(_ts);
    } else if mode == "touch" {
        app.touch_log = true;
        let touch = seat.get_touch(&qh, ());
        let pointer = seat.get_pointer(&qh, ());
        let gestures: ZwpPointerGesturesV1 = globals.bind(&qh, 1..=3, ()).expect("zwp_pointer_gestures_v1");
        let pinch = gestures.get_pinch_gesture(&pointer, &qh, ());
        let swipe = gestures.get_swipe_gesture(&pointer, &qh, ());
        let keyboard = seat.get_keyboard(&qh, ());
        std::mem::forget((touch, pointer, keyboard, pinch, swipe));
    } else {
        let mgr: WlDataDeviceManager = globals.bind(&qh, 1..=3, ()).unwrap();
        app.device = Some(mgr.get_data_device(&seat, &qh, ()));
        app.mgr = Some(mgr);
        let touch = seat.get_touch(&qh, ());
        std::mem::forget(touch);
    }
    println!("{mode}: ready {w}x{h}");
    loop {
        queue.blocking_dispatch(&mut app).unwrap();
    }
}

//! Types and moves through zwp_virtual_keyboard_v1 / zwlr_virtual_pointer_v1 (what wtype and ydotool-style tools do) for the phone tests.
//! `vinput_client type <text>` types the text (lowercase letters, digits, space and punctuation of the us layout) and presses Enter;
//! `vinput_client point` moves the pointer to the middle of the screen, scrolls once and clicks.
//! Prints "vinput: ..." lines.
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{wl_pointer::{Axis, ButtonState}, wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;

struct App;
impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(App: ignore WlSeat);
delegate_noop!(App: ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ZwlrVirtualPointerManagerV1);
delegate_noop!(App: wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1);
delegate_noop!(App: wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let conn = Connection::connect_to_env().expect("no Wayland display");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).expect("wl_seat");
    let mut app = App;
    let ms = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u32;
    match args.get(1).map(String::as_str) {
        Some("type") => {
            let text = args[2..].join(" ");
            let mgr: ZwpVirtualKeyboardManagerV1 = globals.bind(&qh, 1..=1, ()).expect("zwp_virtual_keyboard_manager_v1");
            let vk = mgr.create_virtual_keyboard(&seat, &qh, ());
            // the us keymap of the compositor itself: its keycodes are the evdev codes `char_key` gives
            let layout = twl_core::keymap::Layout::find("us").unwrap();
            let mut bytes = layout.keymap.as_bytes().to_vec();
            bytes.push(0);
            let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"vk".as_ptr(), 0u32) };
            let mut f = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(raw as i32) });
            f.write_all(&bytes).unwrap();
            vk.keymap(1, f.as_fd(), bytes.len() as u32);
            let mut typed = 0;
            for c in text.chars() {
                let Some((key, mods)) = layout.char_key(c) else { continue };
                if mods != 0 {
                    continue;
                }
                vk.key(ms(), key, 1);
                vk.key(ms(), key, 0);
                typed += 1;
            }
            vk.key(ms(), 28, 1);
            vk.key(ms(), 28, 0);
            queue.roundtrip(&mut app).unwrap();
            vk.destroy();
            queue.roundtrip(&mut app).unwrap();
            println!("vinput: typed {typed}");
        }
        Some("point") => {
            let mgr: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ()).expect("zwlr_virtual_pointer_manager_v1");
            let vp = mgr.create_virtual_pointer(Some(&seat), &qh, ());
            vp.motion_absolute(ms(), 50, 50, 100, 100);
            vp.frame();
            vp.axis(ms(), Axis::VerticalScroll, 15.0);
            vp.frame();
            vp.button(ms(), 0x110, ButtonState::Pressed);
            vp.button(ms(), 0x110, ButtonState::Released);
            vp.frame();
            queue.roundtrip(&mut app).unwrap();
            println!("vinput: pointed");
        }
        Some("drag") => {
            // vinput_client drag <x0> <y0> <x1> <y1>: percentages of the screen: press at the first point, move to the second in steps, release
            let mgr: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ()).expect("zwlr_virtual_pointer_manager_v1");
            let vp = mgr.create_virtual_pointer(Some(&seat), &qh, ());
            let n: Vec<f64> = args[2..6].iter().map(|a| a.parse().unwrap()).collect();
            vp.motion_absolute(ms(), (n[0] * 10.0) as u32, (n[1] * 10.0) as u32, 1000, 1000);
            vp.frame();
            queue.roundtrip(&mut app).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            vp.button(ms(), 0x110, ButtonState::Pressed);
            vp.frame();
            queue.roundtrip(&mut app).unwrap();
            let steps = 30;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                vp.motion_absolute(ms(), ((n[0] + (n[2] - n[0]) * t) * 10.0) as u32, ((n[1] + (n[3] - n[1]) * t) * 10.0) as u32, 1000, 1000);
                vp.frame();
                queue.roundtrip(&mut app).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            vp.button(ms(), 0x110, ButtonState::Released);
            vp.frame();
            queue.roundtrip(&mut app).unwrap();
            println!("vinput: dragged");
        }
        _ => {
            eprintln!("usage: vinput_client type <text> | point | drag <x0%> <y0%> <x1%> <y1%>");
            std::process::exit(2);
        }
    }
}

//! `termux-wayland ime-bridge`: the input method of a nested KWin. KWin tells an input method client when one of its own windows has a focused
//! text field (input-method-v1 activate / deactivate); this tells the real compositor, which asks Pave for the soft keyboard. The keys the
//! keyboard types reach KWin as ordinary key events, so nothing has to be committed from here.

use crate::paths::Paths;
use wayland_client::{protocol::wl_registry, Connection, Dispatch, Proxy, QueueHandle};

mod proto {
    #![allow(non_upper_case_globals, non_camel_case_types, unused)]
    use wayland_client;
    pub mod __interfaces {
        wayland_scanner::generate_interfaces!("protocols/input-method-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/input-method-unstable-v1.xml");
}
use proto::{zwp_input_method_context_v1::ZwpInputMethodContextV1, zwp_input_method_v1::{self, ZwpInputMethodV1}};

struct Bridge {
    paths: Paths,
    /// a text field is focused
    active: usize,
}

impl Bridge {
    fn tell(&self, on: bool) {
        let _ = crate::ctl::request(&self.paths.ctl_socket(), &serde_json::json!({"cmd": "ime", "on": on}));
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Bridge {
    fn event(_: &mut Self, reg: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = ev {
            if interface == ZwpInputMethodV1::interface().name {
                reg.bind::<ZwpInputMethodV1, _, _>(name, 1, qh, ());
            }
        }
    }
}

impl Dispatch<ZwpInputMethodV1, ()> for Bridge {
    fn event(b: &mut Self, _: &ZwpInputMethodV1, ev: zwp_input_method_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            zwp_input_method_v1::Event::Activate { .. } => {
                b.active = 1;
                b.tell(true);
            }
            zwp_input_method_v1::Event::Deactivate { .. } => {
                // KWin has one text field focused at most: the last word wins
                b.active = 0;
                b.tell(false);
            }
        }
    }
    wayland_client::event_created_child!(Bridge, ZwpInputMethodV1, [
        zwp_input_method_v1::EVT_ACTIVATE_OPCODE => (ZwpInputMethodContextV1, ()),
    ]);
}

impl Dispatch<ZwpInputMethodContextV1, ()> for Bridge {
    fn event(_: &mut Self, _: &ZwpInputMethodContextV1, _: proto::zwp_input_method_context_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

/// Runs until KWin goes away; the keyboard request is withdrawn on the way out.
pub fn run(paths: Paths) -> i32 {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ime-bridge: no Wayland display: {e}");
            return 1;
        }
    };
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut b = Bridge { paths, active: 0 };
    while queue.blocking_dispatch(&mut b).is_ok() {}
    b.tell(false);
    0
}

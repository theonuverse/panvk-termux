//! Test client for the compositor: wl_shm + xdg-shell + seat + xdg-decoration, recording every event as a string.
#![allow(dead_code)]
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::{Arc, Mutex};
use twl_core::{channel, Input, State};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_callback::WlCallback, wl_compositor::WlCompositor, wl_keyboard::{self, WlKeyboard}, wl_pointer::{self, WlPointer}, wl_registry::WlRegistry,
    wl_seat::{self, WlSeat}, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface, wl_touch::{self, WlTouch},
};
use wayland_client::Proxy;
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
};
use wayland_protocols::xdg::decoration::zv1::client::{zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, zxdg_toplevel_decoration_v1::{self, ZxdgToplevelDecorationV1}};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::{self, XdgPopup}, xdg_positioner::{Anchor, Gravity, XdgPositioner}, xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase},
};

#[derive(Default)]
pub struct App {
    pub log: Vec<String>,
    /// the wl_output model and name the compositor sent
    pub output_model: Option<String>,
    pub output_name: Option<String>,
    pub keymap: Option<String>,
    /// every keymap the compositor sent, in order
    pub keymaps: Vec<String>,
    /// primary selection: the current offer and the mime types it offers
    pub primary: Option<small::ZwpPrimarySelectionOfferV1>,
    pub primary_offered: Vec<String>,
    /// dma-buf feedback: the format table (16-byte entries) and the indices of the tranche
    pub format_table: Vec<u8>,
    pub tranche_indices: Vec<u16>,
    pub frame_done: bool,
    want_touch: bool,
    seat_max: u32,
    pub pointer: Option<WlPointer>,
    /// ("enter" | "leave", serial) of keyboard focus events
    pub serials: Vec<(&'static str, u32)>,
    pub selection: Option<wayland_client::protocol::wl_data_offer::WlDataOffer>,
    /// the offer of the drag that entered this client
    /// data-control: the selection offer a control device was given, its types, and the payload its sources send
    pub control_offer: Option<Box<dyn std::any::Any>>,
    pub control_mimes: Vec<String>,
    /// foreign-toplevel handles a panel received (kept alive here)
    pub tl_handles: Vec<Box<dyn std::any::Any>>,
    /// output-management: the serial of the last `done`
    pub om_serial: u32,
    pub dnd_offer: Option<wayland_client::protocol::wl_data_offer::WlDataOffer>,
    pub offered: Vec<String>,
    pub clip_payload: String,
}

impl App {
    pub fn has(&self, s: &str) -> bool {
        self.log.iter().any(|l| l.contains(s))
    }

    /// Number of log entries that start with `prefix`.
    pub fn count(&self, prefix: &str) -> usize {
        self.log.iter().filter(|l| l.starts_with(prefix)).count()
    }

    /// The evdev codes of all key presses so far, in order (releases left out).
    pub fn key_downs(&self) -> Vec<u32> {
        self.log.iter().filter_map(|l| l.strip_prefix("kb.key ")?.strip_suffix(" down")?.parse().ok()).collect()
    }

    /// At least `n` entries contain `s`.
    pub fn count_prefix_after(&self, s: &str, n: usize) -> bool {
        self.log.iter().filter(|l| l.contains(s)).count() >= n
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlCallback, ()> for App {
    fn event(app: &mut Self, _: &WlCallback, _: wayland_client::protocol::wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        app.frame_done = true;
    }
}
impl Dispatch<XdgWmBase, ()> for App {
    fn event(_: &mut Self, base: &XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            base.pong(serial);
        }
    }
}
impl Dispatch<XdgSurface, ()> for App {
    fn event(app: &mut Self, xs: &XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            app.log.push("xdg.configure".into());
        }
    }
}
impl Dispatch<XdgToplevel, ()> for App {
    fn event(app: &mut Self, _: &XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_toplevel::Event::Close = e {
            app.log.push("tl.close".into());
            return;
        }
        if let xdg_toplevel::Event::Configure { width, height, states } = e {
            let st: Vec<u32> = states.chunks_exact(4).map(|c| u32::from_ne_bytes(c.try_into().unwrap())).collect();
            app.log.push(format!("tl.configure {width} {height} {st:?}"));
        }
    }
}
impl Dispatch<XdgPopup, ()> for App {
    fn event(app: &mut Self, popup: &XdgPopup, e: xdg_popup::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            xdg_popup::Event::Configure { x, y, width, height } => app.log.push(format!("popup.configure {} {x} {y} {width} {height}", popup.id().protocol_id())),
            xdg_popup::Event::PopupDone => app.log.push(format!("popup.done {}", popup.id().protocol_id())),
            xdg_popup::Event::Repositioned { token } => app.log.push(format!("popup.repositioned {token}")),
            _ => {}
        }
    }
}
impl Dispatch<ZxdgToplevelDecorationV1, ()> for App {
    fn event(app: &mut Self, _: &ZxdgToplevelDecorationV1, e: zxdg_toplevel_decoration_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let zxdg_toplevel_decoration_v1::Event::Configure { mode } = e else { return };
        app.log.push(format!("deco {mode:?}"));
    }
}
impl Dispatch<wayland_client::protocol::wl_output::WlOutput, ()> for App {
    fn event(app: &mut Self, _: &wayland_client::protocol::wl_output::WlOutput, e: wayland_client::protocol::wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_client::protocol::wl_output::Event;
        match e {
            Event::Scale { factor } => app.log.push(format!("output.scale {factor}")),
            Event::Geometry { model, .. } => { app.log.push("output.geometry".into()); app.output_model = Some(model); }
            Event::Mode { width, height, refresh, .. } => app.log.push(format!("output.mode {width} {height} {refresh}")),
            Event::Done => app.log.push("output.done".into()),
            Event::Name { name } => { app.log.push("output.name".into()); app.output_name = Some(name); }
            Event::Description { .. } => app.log.push("output.description".into()),
            _ => {}
        }
    }
}
impl Dispatch<WlSeat, ()> for App {
    fn event(app: &mut Self, seat: &WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Name { .. } = e {
            app.log.push("seat.name".into());
        }
        if let wl_seat::Event::Capabilities { .. } = e {
            app.pointer = Some(seat.get_pointer(qh, ()));
            seat.get_keyboard(qh, ());
            if app.want_touch {
                seat.get_touch(qh, ());
            }
        }
    }
}
impl Dispatch<WlKeyboard, ()> for App {
    fn event(app: &mut Self, _: &WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Keymap { fd, size, .. } => {
                let file = std::fs::File::from(fd);
                let map = unsafe { memmap2::MmapOptions::new().len(size as usize).map_copy_read_only(&file).unwrap() };
                // the protocol says the text is NUL terminated
                let text = String::from_utf8(map[..size as usize - 1].to_vec()).unwrap();
                app.keymaps.push(text.clone());
                app.keymap = Some(text);
                app.log.push(format!("kb.keymap {size}"));
            }
            wl_keyboard::Event::RepeatInfo { .. } => app.log.push("kb.repeat".into()),
            wl_keyboard::Event::Enter { serial, .. } => {
                app.serials.push(("enter", serial));
                app.log.push("kb.enter".into());
            }
            wl_keyboard::Event::Leave { serial, .. } => {
                app.serials.push(("leave", serial));
                app.log.push("kb.leave".into());
            }
            wl_keyboard::Event::Key { key, state, .. } => app.log.push(format!("kb.key {key} {}", pressed(&state))),
            wl_keyboard::Event::Modifiers { mods_depressed, mods_locked, .. } => app.log.push(format!("kb.mods {mods_depressed} {mods_locked}")),
            _ => {}
        }
    }
}
fn pressed<T: std::fmt::Debug>(s: &WEnum<T>) -> &'static str {
    if format!("{s:?}").contains("ressed") && !format!("{s:?}").contains("Released") { "down" } else { "up" }
}
impl Dispatch<WlPointer, ()> for App {
    fn event(app: &mut Self, _: &WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_pointer::Event::Enter { surface_x, surface_y, .. } => app.log.push(format!("ptr.enter {surface_x} {surface_y}")),
            wl_pointer::Event::Leave { .. } => app.log.push("ptr.leave".into()),
            wl_pointer::Event::Frame => app.log.push("ptr.frame".into()),
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => app.log.push(format!("ptr.motion {surface_x} {surface_y}")),
            wl_pointer::Event::Button { button, state, .. } => app.log.push(format!("ptr.button {button} {}", pressed(&state))),
            wl_pointer::Event::Axis { value, .. } => app.log.push(format!("ptr.axis {value}")),
            _ => {}
        }
    }
}
impl Dispatch<WlTouch, ()> for App {
    fn event(app: &mut Self, _: &WlTouch, e: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_touch::Event::Down { id, x, y, .. } => app.log.push(format!("touch.down {id} {x} {y}")),
            wl_touch::Event::Motion { id, x, y, .. } => app.log.push(format!("touch.motion {id} {x} {y}")),
            wl_touch::Event::Up { id, .. } => app.log.push(format!("touch.up {id}")),
            _ => {}
        }
    }
}
impl Dispatch<wayland_protocols::wp::presentation_time::client::wp_presentation::WpPresentation, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::presentation_time::client::wp_presentation::WpPresentation, e: wayland_protocols::wp::presentation_time::client::wp_presentation::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_protocols::wp::presentation_time::client::wp_presentation::Event::ClockId { clk_id } = e {
            app.log.push(format!("pres.clock {clk_id}"));
        }
    }
}
impl Dispatch<wayland_protocols::wp::presentation_time::client::wp_presentation_feedback::WpPresentationFeedback, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::presentation_time::client::wp_presentation_feedback::WpPresentationFeedback, e: wayland_protocols::wp::presentation_time::client::wp_presentation_feedback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::presentation_time::client::wp_presentation_feedback::Event;
        match e {
            Event::Presented { tv_sec_lo, tv_nsec, .. } => app.log.push(format!("pres.presented {}", tv_sec_lo > 0 || tv_nsec > 0)),
            Event::Discarded => app.log.push("pres.discarded".into()),
            _ => {}
        }
    }
}
impl Dispatch<wayland_client::protocol::wl_data_device::WlDataDevice, ()> for App {
    fn event(app: &mut Self, _: &wayland_client::protocol::wl_data_device::WlDataDevice, e: wayland_client::protocol::wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_client::protocol::wl_data_device::Event;
        match e {
            Event::DataOffer { .. } => app.offered.clear(),
            Event::Enter { x, y, id, .. } => {
                app.log.push(format!("dnd.enter {x} {y} {}", id.is_some()));
                app.dnd_offer = id;
            }
            Event::Motion { x, y, .. } => app.log.push(format!("dnd.motion {x} {y}")),
            Event::Leave => app.log.push("dnd.leave".into()),
            Event::Drop => app.log.push("dnd.drop".into()),
            Event::Selection { id } => {
                app.log.push(format!("data.selection {}", id.is_some()));
                app.selection = id;
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, wayland_client::protocol::wl_data_device::WlDataDevice, [
        wayland_client::protocol::wl_data_device::EVT_DATA_OFFER_OPCODE => (wayland_client::protocol::wl_data_offer::WlDataOffer, ())
    ]);
}
impl Dispatch<wayland_client::protocol::wl_data_offer::WlDataOffer, ()> for App {
    fn event(app: &mut Self, _: &wayland_client::protocol::wl_data_offer::WlDataOffer, e: wayland_client::protocol::wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_client::protocol::wl_data_offer::Event;
        match e {
            Event::Offer { mime_type } => app.offered.push(mime_type),
            Event::SourceActions { source_actions } => app.log.push(format!("dnd.source_actions {}", u32::from(source_actions))),
            Event::Action { dnd_action } => app.log.push(format!("dnd.offer_action {}", u32::from(dnd_action))),
            _ => {}
        }
    }
}
impl Dispatch<wayland_client::protocol::wl_data_source::WlDataSource, ()> for App {
    fn event(app: &mut Self, _: &wayland_client::protocol::wl_data_source::WlDataSource, e: wayland_client::protocol::wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use std::io::Write;
        use wayland_client::protocol::wl_data_source::Event;
        match e {
            Event::Send { fd, .. } => {
                let mut f = std::fs::File::from(fd);
                let _ = f.write_all(app.clip_payload.as_bytes());
            }
            Event::Cancelled => app.log.push("data.cancelled".into()),
            Event::Target { mime_type } => app.log.push(format!("dnd.target {}", mime_type.is_some())),
            Event::Action { dnd_action } => app.log.push(format!("dnd.src_action {}", u32::from(dnd_action))),
            Event::DndDropPerformed => app.log.push("dnd.drop_performed".into()),
            Event::DndFinished => app.log.push("dnd.finished".into()),
            _ => {}
        }
    }
}
delegate_noop!(App: wayland_client::protocol::wl_data_device_manager::WlDataDeviceManager);
impl Dispatch<wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::ZwpRelativePointerV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::ZwpRelativePointerV1, e: wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = e else { return };
        app.log.push(format!("rel {dx} {dy}"));
    }
}
impl Dispatch<wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::ZwpLockedPointerV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::ZwpLockedPointerV1, e: wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::Event;
        app.log.push(match e { Event::Locked => "lock.locked", Event::Unlocked => "lock.unlocked", _ => "lock.other" }.into());
    }
}
impl Dispatch<wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::ZwpConfinedPointerV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::ZwpConfinedPointerV1, e: wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::Event;
        app.log.push(match e { Event::Confined => "confine.confined", Event::Unconfined => "confine.unconfined", _ => "confine.other" }.into());
    }
}
delegate_noop!(App: wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1);
delegate_noop!(App: wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1);
delegate_noop!(App: wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1);
delegate_noop!(App: wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1);
delegate_noop!(App: wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1);
delegate_noop!(App: wayland_protocols::wp::tablet::zv2::client::zwp_tablet_manager_v2::ZwpTabletManagerV2);
mod icc {
    pub use wayland_protocols::ext::image_capture_source::v1::client::{ext_image_capture_source_v1::ExtImageCaptureSourceV1, ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1};
    pub use wayland_protocols::ext::image_copy_capture::v1::client::{
        ext_image_copy_capture_cursor_session_v1::ExtImageCopyCaptureCursorSessionV1, ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1, ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    };
}
delegate_noop!(App: icc::ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(App: icc::ExtImageCaptureSourceV1);
delegate_noop!(App: icc::ExtImageCopyCaptureManagerV1);
delegate_noop!(App: icc::ExtImageCopyCaptureCursorSessionV1);
impl Dispatch<icc::ExtImageCopyCaptureSessionV1, ()> for App {
    fn event(app: &mut Self, _: &icc::ExtImageCopyCaptureSessionV1, e: icc::ext_image_copy_capture_session_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use icc::ext_image_copy_capture_session_v1::Event;
        app.log.push(match e {
            Event::BufferSize { width, height } => format!("icc.size {width} {height}"),
            Event::ShmFormat { format } => format!("icc.format {format:?}"),
            Event::Done => "icc.done".into(),
            Event::Stopped => "icc.stopped".into(),
            _ => return,
        });
    }
}
impl Dispatch<icc::ExtImageCopyCaptureFrameV1, ()> for App {
    fn event(app: &mut Self, _: &icc::ExtImageCopyCaptureFrameV1, e: icc::ext_image_copy_capture_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use icc::ext_image_copy_capture_frame_v1::Event;
        app.log.push(match e {
            Event::Ready => "icc.ready".into(),
            Event::Failed { reason } => format!("icc.failed {reason:?}"),
            Event::Damage { width, height, .. } => format!("icc.damage {width} {height}"),
            _ => return,
        });
    }
}
mod omc {
    pub use wayland_protocols_wlr::output_management::v1::client::{
        zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1, zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
        zwlr_output_head_v1::{self, ZwlrOutputHeadV1}, zwlr_output_manager_v1::{self, ZwlrOutputManagerV1}, zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
    };
}
impl Dispatch<omc::ZwlrOutputManagerV1, ()> for App {
    fn event(app: &mut Self, _: &omc::ZwlrOutputManagerV1, e: omc::zwlr_output_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            omc::zwlr_output_manager_v1::Event::Done { serial } => {
                app.om_serial = serial;
                app.log.push("om.done".into());
            }
            omc::zwlr_output_manager_v1::Event::Head { .. } => app.log.push("om.head".into()),
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, omc::ZwlrOutputManagerV1, [omc::zwlr_output_manager_v1::EVT_HEAD_OPCODE => (omc::ZwlrOutputHeadV1, ())]);
}
impl Dispatch<omc::ZwlrOutputHeadV1, ()> for App {
    fn event(app: &mut Self, h: &omc::ZwlrOutputHeadV1, e: omc::zwlr_output_head_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use omc::zwlr_output_head_v1::Event;
        if !app.tl_handles.iter().any(|x| x.downcast_ref::<omc::ZwlrOutputHeadV1>().is_some_and(|y| y.id() == h.id())) {
            app.tl_handles.push(Box::new(h.clone()));
        }
        match e {
            Event::Name { name } => app.log.push(format!("om.name {name}")),
            Event::Scale { scale } => app.log.push(format!("om.scale {scale}")),
            Event::Enabled { enabled } => app.log.push(format!("om.enabled {enabled}")),
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, omc::ZwlrOutputHeadV1, [omc::zwlr_output_head_v1::EVT_MODE_OPCODE => (omc::ZwlrOutputModeV1, ())]);
}
impl Dispatch<omc::ZwlrOutputModeV1, ()> for App {
    fn event(app: &mut Self, _: &omc::ZwlrOutputModeV1, e: omc::zwlr_output_mode_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            omc::zwlr_output_mode_v1::Event::Size { width, height } => app.log.push(format!("om.mode {width} {height}")),
            omc::zwlr_output_mode_v1::Event::Refresh { refresh } => app.log.push(format!("om.refresh {refresh}")),
            _ => {}
        }
    }
}
impl Dispatch<omc::ZwlrOutputConfigurationV1, ()> for App {
    fn event(app: &mut Self, _: &omc::ZwlrOutputConfigurationV1, e: omc::zwlr_output_configuration_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use omc::zwlr_output_configuration_v1::Event;
        app.log.push(match e {
            Event::Succeeded => "cfg.succeeded",
            Event::Failed => "cfg.failed",
            Event::Cancelled => "cfg.cancelled",
            _ => return,
        }.into());
    }
}
delegate_noop!(App: omc::ZwlrOutputConfigurationHeadV1);
mod sc {
    pub use wayland_protocols_wlr::screencopy::v1::client::{zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1}, zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1};
}
delegate_noop!(App: sc::ZwlrScreencopyManagerV1);
impl Dispatch<sc::ZwlrScreencopyFrameV1, ()> for App {
    fn event(app: &mut Self, _: &sc::ZwlrScreencopyFrameV1, e: sc::zwlr_screencopy_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use sc::zwlr_screencopy_frame_v1::Event;
        app.log.push(match e {
            Event::Buffer { format, width, height, stride } => format!("copy.buffer {format:?} {width} {height} {stride}"),
            Event::BufferDone => "copy.buffer_done".into(),
            Event::Flags { .. } => "copy.flags".into(),
            Event::Damage { width, height, .. } => format!("copy.damage {width} {height}"),
            Event::Ready { .. } => "copy.ready".into(),
            Event::Failed => "copy.failed".into(),
            _ => return,
        });
    }
}
mod lockc {
    pub use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1}, ext_session_lock_v1::{self, ExtSessionLockV1},
    };
}
delegate_noop!(App: lockc::ExtSessionLockManagerV1);
impl Dispatch<lockc::ExtSessionLockV1, ()> for App {
    fn event(app: &mut Self, _: &lockc::ExtSessionLockV1, e: lockc::ext_session_lock_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        app.log.push(match e {
            lockc::ext_session_lock_v1::Event::Locked => "lock.locked",
            lockc::ext_session_lock_v1::Event::Finished => "lock.finished",
            _ => return,
        }.into());
    }
}
impl Dispatch<lockc::ExtSessionLockSurfaceV1, ()> for App {
    fn event(app: &mut Self, _: &lockc::ExtSessionLockSurfaceV1, e: lockc::ext_session_lock_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let lockc::ext_session_lock_surface_v1::Event::Configure { serial, width, height } = e {
            app.log.push(format!("lock.configure {serial} {width} {height}"));
        }
    }
}
mod extws {
    pub use wayland_protocols::ext::workspace::v1::client::{
        ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1}, ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1}, ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
    };
}
impl Dispatch<extws::ExtWorkspaceManagerV1, ()> for App {
    fn event(app: &mut Self, _: &extws::ExtWorkspaceManagerV1, e: extws::ext_workspace_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let extws::ext_workspace_manager_v1::Event::Done = e {
            app.log.push("ws.done".into());
        }
    }
    wayland_client::event_created_child!(App, extws::ExtWorkspaceManagerV1, [
        extws::ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (extws::ExtWorkspaceGroupHandleV1, ()),
        extws::ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (extws::ExtWorkspaceHandleV1, ())
    ]);
}
impl Dispatch<extws::ExtWorkspaceGroupHandleV1, ()> for App {
    fn event(app: &mut Self, _: &extws::ExtWorkspaceGroupHandleV1, e: extws::ext_workspace_group_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            extws::ext_workspace_group_handle_v1::Event::WorkspaceEnter { .. } => app.log.push("ws.enter".into()),
            extws::ext_workspace_group_handle_v1::Event::OutputEnter { output } => app.log.push(format!("ws.output_enter {}", output.id().protocol_id())),
            _ => {}
        }
    }
}
impl Dispatch<extws::ExtWorkspaceHandleV1, ()> for App {
    fn event(app: &mut Self, h: &extws::ExtWorkspaceHandleV1, e: extws::ext_workspace_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use extws::ext_workspace_handle_v1::Event;
        if !app.tl_handles.iter().any(|x| x.downcast_ref::<extws::ExtWorkspaceHandleV1>().is_some_and(|y| y.id() == h.id())) {
            app.tl_handles.push(Box::new(h.clone()));
        }
        match e {
            Event::Name { name } => app.log.push(format!("ws.name {name} {}", h.id())),
            Event::State { state } => app.log.push(format!("ws.state {} {:?}", h.id(), state)),
            _ => {}
        }
    }
}
mod wlr_tl {
    pub use wayland_protocols_wlr::foreign_toplevel::v1::client::{zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1}, zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1}};
}
impl Dispatch<wlr_tl::ZwlrForeignToplevelManagerV1, ()> for App {
    fn event(app: &mut Self, _: &wlr_tl::ZwlrForeignToplevelManagerV1, e: wlr_tl::zwlr_foreign_toplevel_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wlr_tl::zwlr_foreign_toplevel_manager_v1::Event::Finished = e {
            app.log.push("wlr.finished".into());
        }
    }
    wayland_client::event_created_child!(App, wlr_tl::ZwlrForeignToplevelManagerV1, [wlr_tl::zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (wlr_tl::ZwlrForeignToplevelHandleV1, ())]);
}
impl Dispatch<wlr_tl::ZwlrForeignToplevelHandleV1, ()> for App {
    fn event(app: &mut Self, h: &wlr_tl::ZwlrForeignToplevelHandleV1, e: wlr_tl::zwlr_foreign_toplevel_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wlr_tl::zwlr_foreign_toplevel_handle_v1::Event;
        if !app.tl_handles.iter().any(|x| x.downcast_ref::<wlr_tl::ZwlrForeignToplevelHandleV1>().is_some_and(|y| y.id() == h.id())) {
            app.tl_handles.push(Box::new(h.clone()));
        }
        app.log.push(match e {
            Event::Title { title } => format!("wlr.title {title}"),
            Event::AppId { app_id } => format!("wlr.app_id {app_id}"),
            Event::State { state } => {
                let v: Vec<u32> = state.chunks_exact(4).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect();
                format!("wlr.state {v:?}")
            }
            Event::Done => "wlr.done".into(),
            Event::Closed => "wlr.closed".into(),
            Event::OutputEnter { .. } => "wlr.output_enter".into(),
            _ => return,
        });
    }
}
mod ext_tl {
    pub use wayland_protocols::ext::foreign_toplevel_list::v1::client::{ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1}, ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1}};
}
impl Dispatch<ext_tl::ExtForeignToplevelListV1, ()> for App {
    fn event(_: &mut Self, _: &ext_tl::ExtForeignToplevelListV1, _: ext_tl::ext_foreign_toplevel_list_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    wayland_client::event_created_child!(App, ext_tl::ExtForeignToplevelListV1, [ext_tl::ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ext_tl::ExtForeignToplevelHandleV1, ())]);
}
impl Dispatch<ext_tl::ExtForeignToplevelHandleV1, ()> for App {
    fn event(app: &mut Self, _: &ext_tl::ExtForeignToplevelHandleV1, e: ext_tl::ext_foreign_toplevel_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use ext_tl::ext_foreign_toplevel_handle_v1::Event;
        app.log.push(match e {
            Event::Title { title } => format!("ext.title {title}"),
            Event::AppId { app_id } => format!("ext.app_id {app_id}"),
            Event::Identifier { identifier } => format!("ext.identifier {identifier}"),
            Event::Done => "ext.done".into(),
            Event::Closed => "ext.closed".into(),
            _ => return,
        });
    }
}
macro_rules! control_client {
    ($tag:literal, $krate:path, $mgr:ident, $dev:ident, $src:ident, $off:ident, $mgr_mod:ident, $dev_mod:ident, $src_mod:ident, $off_mod:ident) => {
        mod $mgr_mod {
            pub use $krate::{$mgr_mod::$mgr, $dev_mod::{self, $dev}, $src_mod::{self, $src}, $off_mod::{self, $off}};
        }
        delegate_noop!(App: $mgr_mod::$mgr);
        impl Dispatch<$mgr_mod::$dev, ()> for App {
            fn event(app: &mut Self, _: &$mgr_mod::$dev, e: $mgr_mod::$dev_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                use $mgr_mod::$dev_mod::Event;
                match e {
                    Event::DataOffer { .. } => app.control_mimes.clear(),
                    Event::Selection { id } => {
                        app.log.push(format!(concat!($tag, ".selection {}"), id.is_some()));
                        app.control_offer = id.map(|o| Box::new(o) as Box<dyn std::any::Any>);
                    }
                    _ => {}
                }
            }
            wayland_client::event_created_child!(App, $mgr_mod::$dev, [$mgr_mod::$dev_mod::EVT_DATA_OFFER_OPCODE => ($mgr_mod::$off, ())]);
        }
        impl Dispatch<$mgr_mod::$off, ()> for App {
            fn event(app: &mut Self, _: &$mgr_mod::$off, e: $mgr_mod::$off_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                if let $mgr_mod::$off_mod::Event::Offer { mime_type } = e {
                    app.control_mimes.push(mime_type);
                }
            }
        }
        impl Dispatch<$mgr_mod::$src, ()> for App {
            fn event(app: &mut Self, _: &$mgr_mod::$src, e: $mgr_mod::$src_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                use std::io::Write;
                match e {
                    $mgr_mod::$src_mod::Event::Send { fd, .. } => {
                        let _ = std::fs::File::from(fd).write_all(app.clip_payload.as_bytes());
                    }
                    $mgr_mod::$src_mod::Event::Cancelled => app.log.push(concat!($tag, ".cancelled").into()),
                    _ => {}
                }
            }
        }
    };
}
control_client!("wlr", wayland_protocols_wlr::data_control::v1::client, ZwlrDataControlManagerV1, ZwlrDataControlDeviceV1, ZwlrDataControlSourceV1, ZwlrDataControlOfferV1,
    zwlr_data_control_manager_v1, zwlr_data_control_device_v1, zwlr_data_control_source_v1, zwlr_data_control_offer_v1);
control_client!("ext", wayland_protocols::ext::data_control::v1::client, ExtDataControlManagerV1, ExtDataControlDeviceV1, ExtDataControlSourceV1, ExtDataControlOfferV1,
    ext_data_control_manager_v1, ext_data_control_device_v1, ext_data_control_source_v1, ext_data_control_offer_v1);
impl Dispatch<wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::ZwpTabletSeatV2, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::ZwpTabletSeatV2, e: wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::Event;
        match e {
            Event::TabletAdded { .. } => app.log.push("tablet.added".into()),
            Event::ToolAdded { .. } => app.log.push("tablet.tool_added".into()),
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::ZwpTabletSeatV2, [
        wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (wayland_protocols::wp::tablet::zv2::client::zwp_tablet_v2::ZwpTabletV2, ()),
        wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::ZwpTabletToolV2, ()),
        wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_v2::ZwpTabletPadV2, ())
    ]);
}
delegate_noop!(App: ignore wayland_protocols::wp::tablet::zv2::client::zwp_tablet_v2::ZwpTabletV2);
delegate_noop!(App: ignore wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_v2::ZwpTabletPadV2);
impl Dispatch<wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::ZwpTabletToolV2, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::ZwpTabletToolV2, e: wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::Event;
        app.log.push(match e {
            Event::Type { tool_type } => format!("tool.type {tool_type:?}"),
            Event::ProximityIn { .. } => "tool.in".into(),
            Event::ProximityOut => "tool.out".into(),
            Event::Down { .. } => "tool.down".into(),
            Event::Up => "tool.up".into(),
            Event::Motion { x, y } => format!("tool.motion {x} {y}"),
            Event::Pressure { pressure } => format!("tool.pressure {pressure}"),
            Event::Tilt { tilt_x, tilt_y } => format!("tool.tilt {tilt_x} {tilt_y}"),
            Event::Button { button, state, .. } => format!("tool.button {button} {}", pressed(&state)),
            Event::Frame { .. } => "tool.frame".into(),
            _ => return,
        });
    }
}
impl Dispatch<wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_swipe_v1::ZwpPointerGestureSwipeV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_swipe_v1::ZwpPointerGestureSwipeV1, e: wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_swipe_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_swipe_v1::Event;
        app.log.push(match e {
            Event::Begin { fingers, .. } => format!("swipe.begin {fingers}"),
            Event::Update { dx, dy, .. } => format!("swipe.update {dx} {dy}"),
            Event::End { cancelled, .. } => format!("swipe.end {cancelled}"),
            _ => return,
        });
    }
}
impl Dispatch<wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1, e: wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_pinch_v1::Event;
        app.log.push(match e {
            Event::Begin { fingers, .. } => format!("pinch.begin {fingers}"),
            Event::Update { dx, dy, scale, rotation, .. } => format!("pinch.update {dx} {dy} {scale} {rotation}"),
            Event::End { cancelled, .. } => format!("pinch.end {cancelled}"),
            _ => return,
        });
    }
}
impl Dispatch<wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_hold_v1::ZwpPointerGestureHoldV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_hold_v1::ZwpPointerGestureHoldV1, e: wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_hold_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gesture_hold_v1::Event;
        app.log.push(match e {
            Event::Begin { fingers, .. } => format!("hold.begin {fingers}"),
            Event::End { cancelled, .. } => format!("hold.end {cancelled}"),
            _ => return,
        });
    }
}
delegate_noop!(App: wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::ZwpPointerConstraintsV1);
delegate_noop!(App: wayland_client::protocol::wl_region::WlRegion);
delegate_noop!(App: wayland_protocols::wp::tearing_control::v1::client::wp_tearing_control_manager_v1::WpTearingControlManagerV1);
impl Dispatch<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3, e: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::Event;
        app.log.push(match e {
            Event::Enter { .. } => "ti.enter".to_string(),
            Event::Leave { .. } => "ti.leave".to_string(),
            Event::PreeditString { text, cursor_begin, cursor_end } => format!("ti.preedit {} {cursor_begin} {cursor_end}", text.unwrap_or_else(|| "-".into())),
            Event::CommitString { text } => format!("ti.commit {}", text.unwrap_or_else(|| "-".into())),
            Event::DeleteSurroundingText { before_length, after_length } => format!("ti.delete {before_length} {after_length}"),
            Event::Done { serial } => format!("ti.done {serial}"),
            _ => "ti.other".to_string(),
        });
    }
}
delegate_noop!(App: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3);
delegate_noop!(App: WlCompositor);
delegate_noop!(App: wayland_client::protocol::wl_subcompositor::WlSubcompositor);
delegate_noop!(App: wayland_client::protocol::wl_subsurface::WlSubsurface);
impl Dispatch<wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1, e: wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event::PreferredScale { scale } = e else { return };
        app.log.push(format!("fscale {scale}"));
    }
}
delegate_noop!(App: wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);

// ---- small desktop protocols (xdg-output, activation, hints, shortcuts inhibit, cursor shape) ----
pub mod small {
    pub use wayland_protocols::wp::content_type::v1::client::{wp_content_type_manager_v1::WpContentTypeManagerV1, wp_content_type_v1::WpContentTypeV1};
    pub use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1::WpCursorShapeDeviceV1, wp_cursor_shape_manager_v1::WpCursorShapeManagerV1};
    pub use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1, zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1};
    pub use wayland_protocols::xdg::activation::v1::client::{xdg_activation_token_v1::XdgActivationTokenV1, xdg_activation_v1::XdgActivationV1};
    pub use wayland_protocols::xdg::dialog::v1::client::{xdg_dialog_v1::XdgDialogV1, xdg_wm_dialog_v1::XdgWmDialogV1};
    pub use wayland_protocols::xdg::system_bell::v1::client::xdg_system_bell_v1::XdgSystemBellV1;
    pub use wayland_protocols::xdg::toplevel_icon::v1::client::{xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1, xdg_toplevel_icon_v1::XdgToplevelIconV1};
    pub use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1::ZxdgOutputManagerV1, zxdg_output_v1::ZxdgOutputV1};
    pub use wayland_protocols::xwayland::shell::v1::client::{xwayland_shell_v1::XwaylandShellV1, xwayland_surface_v1::XwaylandSurfaceV1};
    pub use wayland_protocols::wp::alpha_modifier::v1::client::{wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1, wp_alpha_modifier_v1::WpAlphaModifierV1};
    pub use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
    pub use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
        zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
    };
    pub use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1::ExtIdleNotificationV1, ext_idle_notifier_v1::ExtIdleNotifierV1};
    pub use wayland_protocols::wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1};
    pub use wayland_protocols::wp::primary_selection::zv1::client::{
        zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1, zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1,
        zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1, zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1,
    };
}
delegate_noop!(App: small::ZwlrLayerShellV1);
impl Dispatch<small::ZwlrLayerSurfaceV1, ()> for App {
    fn event(app: &mut Self, s: &small::ZwlrLayerSurfaceV1, e: wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event;
        match e {
            Event::Configure { serial, width, height } => {
                s.ack_configure(serial);
                app.log.push(format!("layer.configure {width} {height}"));
            }
            Event::Closed => app.log.push("layer.closed".into()),
            _ => {}
        }
    }
}
delegate_noop!(App: small::WpAlphaModifierV1);
delegate_noop!(App: small::WpAlphaModifierSurfaceV1);
delegate_noop!(App: small::XwaylandShellV1);
delegate_noop!(App: small::XwaylandSurfaceV1);
delegate_noop!(App: small::WpSinglePixelBufferManagerV1);
delegate_noop!(App: small::ZwpIdleInhibitManagerV1);
delegate_noop!(App: small::ZwpIdleInhibitorV1);
delegate_noop!(App: small::ExtIdleNotifierV1);
delegate_noop!(App: small::ZwpPrimarySelectionDeviceManagerV1);
impl Dispatch<small::ExtIdleNotificationV1, ()> for App {
    fn event(app: &mut Self, _: &small::ExtIdleNotificationV1, e: wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::Event;
        app.log.push(match e { Event::Idled => "idle.idled".into(), Event::Resumed => "idle.resumed".into(), _ => "idle.other".into() });
    }
}
impl Dispatch<small::ZwpPrimarySelectionDeviceV1, ()> for App {
    fn event(app: &mut Self, _: &small::ZwpPrimarySelectionDeviceV1, e: wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_device_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_device_v1::Event;
        match e {
            Event::DataOffer { .. } => app.primary_offered.clear(),
            Event::Selection { id } => {
                app.log.push(format!("primary.selection {}", id.is_some()));
                app.primary = id;
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, small::ZwpPrimarySelectionDeviceV1, [
        wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (small::ZwpPrimarySelectionOfferV1, ())
    ]);
}
impl Dispatch<small::ZwpPrimarySelectionOfferV1, ()> for App {
    fn event(app: &mut Self, _: &small::ZwpPrimarySelectionOfferV1, e: wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_offer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_offer_v1::Event::Offer { mime_type } = e {
            app.primary_offered.push(mime_type);
        }
    }
}
impl Dispatch<small::ZwpPrimarySelectionSourceV1, ()> for App {
    fn event(app: &mut Self, _: &small::ZwpPrimarySelectionSourceV1, e: wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_source_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use std::io::Write;
        use wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_source_v1::Event;
        match e {
            Event::Send { fd, .. } => {
                let _ = std::fs::File::from(fd).write_all(app.clip_payload.as_bytes());
            }
            Event::Cancelled => app.log.push("primary.cancelled".into()),
            _ => {}
        }
    }
}
delegate_noop!(App: small::WpContentTypeManagerV1);
delegate_noop!(App: small::WpContentTypeV1);
delegate_noop!(App: small::WpCursorShapeManagerV1);
delegate_noop!(App: small::WpCursorShapeDeviceV1);
delegate_noop!(App: small::ZwpKeyboardShortcutsInhibitManagerV1);
delegate_noop!(App: small::XdgActivationV1);
delegate_noop!(App: small::XdgWmDialogV1);
delegate_noop!(App: small::XdgDialogV1);
delegate_noop!(App: small::XdgSystemBellV1);
delegate_noop!(App: small::XdgToplevelIconV1);
delegate_noop!(App: small::ZxdgOutputManagerV1);
impl Dispatch<small::ZxdgOutputV1, ()> for App {
    fn event(app: &mut Self, _: &small::ZxdgOutputV1, e: wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::Event;
        app.log.push(match e {
            Event::LogicalPosition { x, y } => format!("xo.pos {x} {y}"),
            Event::LogicalSize { width, height } => format!("xo.size {width} {height}"),
            Event::Name { name } => format!("xo.name {name}"),
            Event::Description { .. } => "xo.description".into(),
            Event::Done => "xo.done".into(),
            _ => "xo.other".into(),
        });
    }
}
impl Dispatch<small::XdgActivationTokenV1, ()> for App {
    fn event(app: &mut Self, _: &small::XdgActivationTokenV1, e: wayland_protocols::xdg::activation::v1::client::xdg_activation_token_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let wayland_protocols::xdg::activation::v1::client::xdg_activation_token_v1::Event::Done { token } = e else { return };
        app.log.push(format!("token {token}"));
    }
}
impl Dispatch<small::ZwpKeyboardShortcutsInhibitorV1, ()> for App {
    fn event(app: &mut Self, _: &small::ZwpKeyboardShortcutsInhibitorV1, e: wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::zwp_keyboard_shortcuts_inhibitor_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::zwp_keyboard_shortcuts_inhibitor_v1::Event;
        app.log.push(match e { Event::Active => "inhibit.active".into(), Event::Inactive => "inhibit.inactive".into(), _ => "inhibit.other".into() });
    }
}
impl Dispatch<small::XdgToplevelIconManagerV1, ()> for App {
    fn event(app: &mut Self, _: &small::XdgToplevelIconManagerV1, e: wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::Event;
        app.log.push(match e { Event::IconSize { size } => format!("icon_size {size}"), Event::Done => "icon.done".into(), _ => "icon.other".into() });
    }
}
delegate_noop!(App: wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter);
delegate_noop!(App: wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: ignore WlSurface);
impl Dispatch<WlBuffer, ()> for App {
    fn event(app: &mut Self, _: &WlBuffer, e: wayland_client::protocol::wl_buffer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_client::protocol::wl_buffer::Event::Release = e {
            app.log.push("buffer.release".into());
        }
    }
}
impl Dispatch<ZwpLinuxDmabufV1, ()> for App {
    fn event(app: &mut Self, _: &ZwpLinuxDmabufV1, e: zwp_linux_dmabuf_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_linux_dmabuf_v1::Event::Modifier { format, modifier_hi, modifier_lo } => app.log.push(format!("dmabuf.modifier {format:08x} {:x}", ((modifier_hi as u64) << 32) | modifier_lo as u64)),
            zwp_linux_dmabuf_v1::Event::Format { format } => app.log.push(format!("dmabuf.format {format:08x}")),
            _ => {}
        }
    }
}
impl Dispatch<wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::ZwpLinuxDmabufFeedbackV1, ()> for App {
    fn event(app: &mut Self, _: &wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::ZwpLinuxDmabufFeedbackV1, e: wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::Event;
        let dev = |a: Vec<u8>| u64::from_ne_bytes(a.try_into().expect("dev_t is 8 bytes"));
        app.log.push(match e {
            Event::FormatTable { fd, size } => {
                let file = std::fs::File::from(fd);
                let map = unsafe { memmap2::MmapOptions::new().len(size as usize).map_copy_read_only(&file).unwrap() };
                app.format_table = map.to_vec();
                format!("fb.table {size}")
            }
            Event::MainDevice { device } => format!("fb.main {:x}", dev(device)),
            Event::TrancheTargetDevice { device } => format!("fb.target {:x}", dev(device)),
            Event::TrancheFlags { flags } => format!("fb.flags {flags:?}"),
            Event::TrancheFormats { indices } => {
                app.tranche_indices = indices.chunks(2).map(|c| u16::from_ne_bytes([c[0], c[1]])).collect();
                format!("fb.formats {}", app.tranche_indices.len())
            }
            Event::TrancheDone => "fb.tranche_done".into(),
            Event::Done => "fb.done".into(),
            _ => "fb.other".into(),
        });
    }
}
impl Dispatch<ZwpLinuxBufferParamsV1, ()> for App {
    fn event(app: &mut Self, _: &ZwpLinuxBufferParamsV1, e: zwp_linux_buffer_params_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_linux_buffer_params_v1::Event::Created { .. } => app.log.push("params.created".into()),
            zwp_linux_buffer_params_v1::Event::Failed => app.log.push("params.failed".into()),
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, ZwpLinuxBufferParamsV1, [zwp_linux_buffer_params_v1::EVT_CREATED_OPCODE => (WlBuffer, ())]);
}
delegate_noop!(App: XdgPositioner);
delegate_noop!(App: ZxdgDecorationManagerV1);

pub mod lockc_types {
    pub use wayland_protocols::ext::session_lock::v1::client::{ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ext_session_lock_v1::ExtSessionLockV1};
}

/// Options of `Client::layer_surface`.
pub struct LayerOpts {
    pub layer: small::Layer,
    pub anchor: small::Anchor,
    pub size: (u32, u32),
    pub exclusive: i32,
    pub kb: small::KeyboardInteractivity,
    /// top, right, bottom, left
    pub margin: (i32, i32, i32, i32),
    pub argb: u32,
    pub namespace: &'static str,
}

impl LayerOpts {
    pub fn new(layer: small::Layer, anchor: small::Anchor, size: (u32, u32), argb: u32) -> LayerOpts {
        LayerOpts { layer, anchor, size, exclusive: 0, kb: small::KeyboardInteractivity::None, margin: (0, 0, 0, 0), argb, namespace: "test" }
    }
}

pub struct LayerWin {
    pub surface: WlSurface,
    pub layer: small::ZwlrLayerSurfaceV1,
    /// the size the compositor configured
    pub size: (i32, i32),
}

pub struct Client {
    pub app: App,
    pub queue: EventQueue<App>,
    qh: QueueHandle<App>,
    registry: WlRegistry,
    output_name: u32,
    compositor: WlCompositor,
    shm: WlShm,
    wm: XdgWmBase,
    deco: Option<ZxdgDecorationManagerV1>,
    dmabuf: Option<ZwpLinuxDmabufV1>,
    dmabuf_v4: Option<ZwpLinuxDmabufV1>,
    pub data_device: Option<wayland_client::protocol::wl_data_device::WlDataDevice>,
    pub data_mgr: Option<wayland_client::protocol::wl_data_device_manager::WlDataDeviceManager>,
    pub vp_mgr: Option<wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1>,
    pub vk_mgr: Option<wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1>,
    pub gestures_mgr: Option<wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1>,
    pub tablet_mgr: Option<wayland_protocols::wp::tablet::zv2::client::zwp_tablet_manager_v2::ZwpTabletManagerV2>,
    pub wlr_dc: Option<wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_manager_v1::ZwlrDataControlManagerV1>,
    pub ext_dc: Option<wayland_protocols::ext::data_control::v1::client::ext_data_control_manager_v1::ExtDataControlManagerV1>,
    pub wlr_tl: Option<wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1>,
    pub ext_tl: Option<wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1>,
    pub ws_mgr: Option<wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::ExtWorkspaceManagerV1>,
    pub lock_mgr: Option<wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
    pub copy_mgr: Option<wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
    pub om_mgr: Option<wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1::ZwlrOutputManagerV1>,
    pub ext_src_mgr: Option<wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1>,
    pub ext_copy_mgr: Option<wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1>,
    pub rel_mgr: Option<wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1>,
    pub constraints: Option<wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::ZwpPointerConstraintsV1>,
    pub text_input: Option<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3>,
    ti_mgr: Option<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    pub presentation: Option<wayland_protocols::wp::presentation_time::client::wp_presentation::WpPresentation>,
    pub subcompositor: Option<wayland_client::protocol::wl_subcompositor::WlSubcompositor>,
    pub viewporter: Option<wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter>,
    pub layer_mgr: Option<small::ZwlrLayerShellV1>,
    pub alpha_mgr: Option<small::WpAlphaModifierV1>,
    pub xwl_shell: Option<small::XwaylandShellV1>,
    pub single_pixel_mgr: Option<small::WpSinglePixelBufferManagerV1>,
    pub idle_inhibit_mgr: Option<small::ZwpIdleInhibitManagerV1>,
    pub idle_notifier: Option<small::ExtIdleNotifierV1>,
    pub primary_mgr: Option<small::ZwpPrimarySelectionDeviceManagerV1>,
    pub primary_device: Option<small::ZwpPrimarySelectionDeviceV1>,
    pub xdg_output_mgr: Option<small::ZxdgOutputManagerV1>,
    pub content_type_mgr: Option<small::WpContentTypeManagerV1>,
    pub dialog_mgr: Option<small::XdgWmDialogV1>,
    pub bell: Option<small::XdgSystemBellV1>,
    pub icon_mgr: Option<small::XdgToplevelIconManagerV1>,
    pub activation: Option<small::XdgActivationV1>,
    pub cursor_shape_mgr: Option<small::WpCursorShapeManagerV1>,
    pub shortcuts_mgr: Option<small::ZwpKeyboardShortcutsInhibitManagerV1>,
    pub output: wayland_client::protocol::wl_output::WlOutput,
    pub fractional_mgr: Option<wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    pub seat: WlSeat,
    keep: Vec<Box<dyn std::any::Any>>,
    sock: std::os::unix::net::UnixStream,
}

pub struct Window {
    pub surface: WlSurface,
    pub xdg: XdgSurface,
    pub toplevel: Option<XdgToplevel>,
    pub popup: Option<XdgPopup>,
}

/// Positioner settings for `Client::popup_with`.
#[derive(Clone, Copy)]
pub struct PopupOpts {
    pub size: (i32, i32),
    pub anchor_rect: (i32, i32, i32, i32),
    pub anchor: Anchor,
    pub gravity: Gravity,
    pub adjust: u32,
    pub grab: bool,
}

impl Default for PopupOpts {
    fn default() -> Self {
        PopupOpts { size: (30, 30), anchor_rect: (10, 10, 20, 20), anchor: Anchor::BottomRight, gravity: Gravity::BottomRight, adjust: 0, grab: true }
    }
}

impl Client {
    pub fn connect(server: &Server, touch: bool) -> Client {
        Self::connect_seat_version(server, touch, 7)
    }

    /// Binds wl_seat at most at `seat_max` (older toolkits bind old versions and abort on unknown events).
    pub fn connect_seat_version(server: &Server, touch: bool, seat_max: u32) -> Client {
        let stream = std::os::unix::net::UnixStream::connect(&server.socket).unwrap();
        let sock = stream.try_clone().unwrap();
        let conn = Connection::from_socket(stream).unwrap();
        let (globals, queue) = registry_queue_init::<App>(&conn).unwrap();
        let qh = queue.handle();
        let seat: WlSeat = globals.bind(&qh, 1..=seat_max, ()).unwrap();
        let output: wayland_client::protocol::wl_output::WlOutput = globals.bind(&qh, 2..=4, ()).unwrap();
        // a toolkit and a helper library each bind their own wl_output: every client below holds two
        let output2: wayland_client::protocol::wl_output::WlOutput = globals.bind(&qh, 2..=4, ()).unwrap();
        let output_name = globals.contents().clone_list().iter().find(|g| g.interface == "wl_output").map(|g| g.name).unwrap();
        let registry = globals.registry().clone();
        let mut c = Client {
            registry,
            output_name,
            compositor: globals.bind(&qh, 1..=6, ()).unwrap(),
            shm: globals.bind(&qh, 1..=1, ()).unwrap(),
            wm: globals.bind(&qh, 1..=5, ()).unwrap(),
            deco: globals.bind(&qh, 1..=1, ()).ok(),
            dmabuf: globals.bind(&qh, 3..=3, ()).ok(),
            dmabuf_v4: globals.bind(&qh, 4..=4, ()).ok(),
            viewporter: globals.bind(&qh, 1..=1, ()).ok(),
            fractional_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            layer_mgr: globals.bind(&qh, 1..=5, ()).ok(),
            alpha_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            xwl_shell: globals.bind(&qh, 1..=1, ()).ok(),
            single_pixel_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            idle_inhibit_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            idle_notifier: globals.bind(&qh, 1..=2, ()).ok(),
            primary_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            primary_device: None,
            xdg_output_mgr: globals.bind(&qh, 1..=3, ()).ok(),
            content_type_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            dialog_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            bell: globals.bind(&qh, 1..=1, ()).ok(),
            icon_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            activation: globals.bind(&qh, 1..=1, ()).ok(),
            cursor_shape_mgr: globals.bind(&qh, 1..=2, ()).ok(),
            shortcuts_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            output: output.clone(),
            subcompositor: globals.bind(&qh, 1..=1, ()).ok(),
            presentation: globals.bind(&qh, 1..=1, ()).ok(),
            data_mgr: globals.bind(&qh, 1..=3, ()).ok(),
            ti_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            text_input: None,
            vp_mgr: globals.bind(&qh, 1..=2, ()).ok(),
            vk_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            gestures_mgr: globals.bind(&qh, 1..=3, ()).ok(),
            tablet_mgr: globals.bind(&qh, 1..=2, ()).ok(),
            wlr_dc: globals.bind(&qh, 1..=2, ()).ok(),
            ext_dc: globals.bind(&qh, 1..=1, ()).ok(),
            wlr_tl: globals.bind(&qh, 1..=3, ()).ok(),
            ext_tl: globals.bind(&qh, 1..=1, ()).ok(),
            ws_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            lock_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            copy_mgr: globals.bind(&qh, 1..=3, ()).ok(),
            om_mgr: globals.bind(&qh, 1..=4, ()).ok(),
            ext_src_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            ext_copy_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            rel_mgr: globals.bind(&qh, 1..=1, ()).ok(),
            constraints: globals.bind(&qh, 1..=1, ()).ok(),
            data_device: None,
            seat,
            app: App { want_touch: touch, seat_max, ..Default::default() },
            queue,
            qh,
            keep: vec![Box::new(output), Box::new(output2)],
            sock,
        };
        if let Some(m) = c.ti_mgr.clone() {
            c.text_input = Some(m.get_text_input(&c.seat, &c.qh, ()));
        }
        if let Some(m) = c.primary_mgr.clone() {
            c.primary_device = Some(m.get_device(&c.seat, &c.qh, ()));
        }
        if let Some(m) = c.data_mgr.clone() {
            c.data_device = Some(m.get_data_device(&c.seat, &c.qh, ()));
        }
        c.pump();
        c
    }

    /// Becomes the clipboard owner with `text` offered as text/plain.
    pub fn set_clipboard(&mut self, text: &str) {
        self.set_clipboard_mimes(text, &["text/plain"]);
    }

    /// Becomes the clipboard owner offering `text` under the given mime types.
    pub fn set_clipboard_mimes(&mut self, text: &str, mimes: &[&str]) {
        self.app.clip_payload = text.to_string();
        let src = self.data_mgr.as_ref().unwrap().create_data_source(&self.qh, ());
        for m in mimes {
            src.offer((*m).into());
        }
        self.data_device.as_ref().unwrap().set_selection(Some(&src), 1);
        self.keep.push(Box::new(src));
        self.pump();
    }

    /// Clears the clipboard (set_selection with no source).
    pub fn clear_clipboard(&mut self) {
        self.data_device.as_ref().unwrap().set_selection(None, 1);
        self.pump();
    }

    /// Same source offered twice (set_selection with the same source again).
    pub fn set_clipboard_twice(&mut self, text: &str) {
        self.app.clip_payload = text.to_string();
        let src = self.data_mgr.as_ref().unwrap().create_data_source(&self.qh, ());
        src.offer("text/plain".into());
        self.data_device.as_ref().unwrap().set_selection(Some(&src), 1);
        self.data_device.as_ref().unwrap().set_selection(Some(&src), 2);
        self.keep.push(Box::new(src));
        self.pump();
    }

    /// Asks the current selection offer for its text/plain data; `owner` answers (single thread: both are pumped).
    pub fn read_clipboard(&mut self, owner: &mut Client) -> String {
        use std::io::Read;
        let offer = self.app.selection.clone().expect("a selection offer");
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        offer.receive("text/plain".into(), w.as_fd());
        drop(w);
        self.pump();
        owner.pump();
        let mut out = String::new();
        std::fs::File::from(r).read_to_string(&mut out).unwrap();
        out
    }

    /// Creates a layer surface, waits for its configure, attaches a solid buffer of the configured size and maps it.
    pub fn layer_surface(&mut self, o: LayerOpts) -> LayerWin {
        let surface = self.compositor.create_surface(&self.qh, ());
        let layer = self.layer_mgr.clone().expect("layer shell").get_layer_surface(&surface, None, o.layer, o.namespace.into(), &self.qh, ());
        layer.set_anchor(o.anchor);
        layer.set_size(o.size.0, o.size.1);
        layer.set_exclusive_zone(o.exclusive);
        layer.set_margin(o.margin.0, o.margin.1, o.margin.2, o.margin.3);
        layer.set_keyboard_interactivity(o.kb);
        let seen = self.count("layer.configure");
        surface.commit();
        self.wait("layer configure", |a| a.log.iter().filter(|l| l.starts_with("layer.configure")).count() > seen);
        let (w, h) = self.app.log.iter().rev().find_map(|l| {
            let mut p = l.strip_prefix("layer.configure ")?.split(' ');
            Some((p.next()?.parse::<i32>().ok()?, p.next()?.parse::<i32>().ok()?))
        }).unwrap();
        self.commit_buffer(&surface, w, h, o.argb);
        LayerWin { surface, layer, size: (w, h) }
    }

    /// A shm buffer of `w` x `h` (XRGB8888) filled with zeros whose bytes can be read back through the returned map.
    pub fn empty_shm_buffer(&mut self, w: i32, h: i32, format: Format) -> (WlBuffer, memmap2::MmapMut) {
        let size = (w * h * 4) as usize;
        let raw = unsafe { libc::memfd_create(c"twl-copy".as_ptr(), 0) };
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let file = std::fs::File::from(fd.try_clone().unwrap());
        file.set_len(size as u64).unwrap();
        let map = unsafe { memmap2::MmapMut::map_mut(&file).unwrap() };
        let pool = self.shm.create_pool(fd.as_fd(), size as i32, &self.qh, ());
        (pool.create_buffer(0, w, h, w * 4, format, &self.qh, ()), map)
    }

    /// Takes the session lock; a lock surface covers the output with `argb` (acked, committed). Returns the lock and the surface.
    pub fn lock_session(&mut self, argb: u32) -> (lockc_types::ExtSessionLockV1, lockc_types::ExtSessionLockSurfaceV1, WlSurface) {
        let lock = self.lock_mgr.clone().expect("session lock manager").lock(&self.qh, ());
        let surface = self.compositor.create_surface(&self.qh, ());
        let ls = lock.get_lock_surface(&surface, &self.output, &self.qh, ());
        self.wait("lock configure", |a| a.has("lock.configure"));
        let (serial, w, h) = self.app.log.iter().rev().find_map(|l| {
            let mut p = l.strip_prefix("lock.configure ")?.split(' ');
            Some((p.next()?.parse::<u32>().ok()?, p.next()?.parse::<i32>().ok()?, p.next()?.parse::<i32>().ok()?))
        }).unwrap();
        ls.ack_configure(serial);
        self.commit_buffer(&surface, w, h, argb);
        (lock, ls, surface)
    }

    /// Becomes the owner of the primary selection offering `text`.
    pub fn set_primary(&mut self, text: &str) {
        self.app.clip_payload = text.to_string();
        let src = self.primary_mgr.as_ref().unwrap().create_source(&self.qh, ());
        src.offer("text/plain".into());
        self.primary_device.as_ref().unwrap().set_selection(Some(&src), 1);
        self.keep.push(Box::new(src));
        self.pump();
    }

    /// Reads the current primary selection offer; `owner` answers.
    pub fn read_primary(&mut self, owner: &mut Client) -> String {
        use std::io::Read;
        let offer = self.app.primary.clone().expect("a primary selection offer");
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        offer.receive("text/plain".into(), w.as_fd());
        drop(w);
        self.pump();
        owner.pump();
        let mut out = String::new();
        std::fs::File::from(r).read_to_string(&mut out).unwrap();
        out
    }

    /// Number of log entries that start with `prefix`.
    pub fn count(&self, prefix: &str) -> usize {
        self.app.log.iter().filter(|l| l.starts_with(prefix)).count()
    }

    /// Kills the connection the way a crashing client does: no destroy requests, the socket just closes.
    pub fn disconnect(self) {
        let _ = self.sock.shutdown(std::net::Shutdown::Both);
    }

    /// Pumps for `ms` milliseconds and fails if `pred` becomes true (an event that must NOT arrive).
    pub fn wait_absent(&mut self, what: &str, ms: u64, pred: impl Fn(&App) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < end {
            self.pump();
            assert!(!pred(&self.app), "{what} arrived but must not; log: {:#?}", self.app.log);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// One round trip: delivers everything the compositor has sent so far.
    /// Binds one more wl_output object (the client already holds two).
    pub fn bind_another_output(&mut self) {
        let o: wayland_client::protocol::wl_output::WlOutput = self.registry.bind(self.output_name, 4, &self.qh, ());
        self.keep.push(Box::new(o));
    }

    pub fn pump(&mut self) {
        self.queue.roundtrip(&mut self.app).unwrap();
    }

    /// Pumps until `pred` holds on the log (5 s limit).
    pub fn wait(&mut self, what: &str, pred: impl Fn(&App) -> bool) {
        for _ in 0..1000 {
            self.pump();
            if pred(&self.app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timeout waiting for {what}; log: {:#?}", self.app.log);
    }

    fn buffer(&mut self, w: i32, h: i32, argb: u32) -> WlBuffer {
        self.buffer_halves(w, h, argb, argb)
    }

    /// Left half `left`, right half `right`.
    pub fn buffer_halves(&mut self, w: i32, h: i32, left: u32, right: u32) -> WlBuffer {
        let size = (w * h * 4) as usize;
        let raw = unsafe { libc::memfd_create(c"twl-test".as_ptr(), 0) };
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let file = std::fs::File::from(fd.try_clone().unwrap());
        file.set_len(size as u64).unwrap();
        let mut map = unsafe { memmap2::MmapMut::map_mut(&file).unwrap() };
        for (i, px) in map.chunks_exact_mut(4).enumerate() {
            let c = if (i as i32 % w) < w / 2 { left } else { right };
            px.copy_from_slice(&c.to_le_bytes());
        }
        let pool = self.shm.create_pool(fd.as_fd(), size as i32, &self.qh, ());
        pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &self.qh, ())
    }

    /// Creates a toplevel, waits for its configure, attaches a `w` x `h` solid buffer and commits.
    /// Like `toplevel`, for a toolkit that draws its own frame (GTK, Qt): client-side decorations, so the window is centred with no compositor title bar.
    pub fn toplevel_filling(&mut self, w: i32, h: i32, argb: u32) -> Window {
        self.toplevel_with(w, h, argb, 1)
    }

    /// Like `toplevel_filling`, for a client that also asks to be maximized: it gets the whole usable area as its size.
    pub fn toplevel_maximized(&mut self, w: i32, h: i32, argb: u32) -> Window {
        self.toplevel_with(w, h, argb, 2)
    }

    /// A client that asks for fullscreen before its first commit (video players, games).
    pub fn toplevel_fullscreen(&mut self, w: i32, h: i32, argb: u32) -> Window {
        self.toplevel_with(w, h, argb, 3)
    }

    pub fn toplevel(&mut self, w: i32, h: i32, argb: u32) -> Window {
        self.toplevel_with(w, h, argb, 0)
    }

    fn toplevel_with(&mut self, w: i32, h: i32, argb: u32, kind: u8) -> Window {
        let surface = self.compositor.create_surface(&self.qh, ());
        let xdg = self.wm.get_xdg_surface(&surface, &self.qh, ());
        let tl = xdg.get_toplevel(&self.qh, ());
        if kind == 2 {
            tl.set_maximized();
        }
        if kind == 3 {
            tl.set_fullscreen(None);
        }
        if let Some(d) = &self.deco {
            let d = d.get_toplevel_decoration(&tl, &self.qh, ());
            if kind == 1 || kind == 2 {
                // a toolkit that draws its own frame (GTK, Qt): no compositor title bar
                d.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
            }
            self.keep.push(Box::new(d));
        }
        surface.commit();
        self.wait("first configure", |a| a.has("xdg.configure"));
        self.attach(&surface, w, h, argb);
        Window { surface, xdg, toplevel: Some(tl), popup: None }
    }

    /// Attaches a buffer with differently coloured halves and waits for the frame callback.
    /// Creates xdg_surface + toplevel, commits (no buffer) and waits for the first configure, which the client acks.
    /// Nothing is attached: tests drive mapping themselves.
    pub fn bare_toplevel(&mut self) -> Window {
        self.bare_toplevel_with(false)
    }

    pub fn bare_toplevel_filling(&mut self) -> Window {
        self.bare_toplevel_with(true)
    }

    fn bare_toplevel_with(&mut self, own_frame: bool) -> Window {
        let surface = self.compositor.create_surface(&self.qh, ());
        let xdg = self.wm.get_xdg_surface(&surface, &self.qh, ());
        let tl = xdg.get_toplevel(&self.qh, ());
        if let Some(d) = self.deco.as_ref().filter(|_| own_frame) {
            let d = d.get_toplevel_decoration(&tl, &self.qh, ());
            d.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
            self.keep.push(Box::new(d));
        }
        let seen = self.count("xdg.configure");
        surface.commit();
        self.wait("first configure", |a| a.log.iter().filter(|l| *l == "xdg.configure").count() > seen);
        Window { surface, xdg, toplevel: Some(tl), popup: None }
    }

    /// Attaches a solid buffer and commits, without waiting for anything.
    pub fn commit_buffer(&mut self, surface: &WlSurface, w: i32, h: i32, argb: u32) {
        let b = self.buffer(w, h, argb);
        surface.attach(Some(&b), 0, 0);
        surface.commit();
        self.pump();
    }

    pub fn attach_halves(&mut self, surface: &WlSurface, w: i32, h: i32, left: u32, right: u32) {
        let b = self.buffer_halves(w, h, left, right);
        self.app.frame_done = false;
        surface.attach(Some(&b), 0, 0);
        surface.frame(&self.qh, ());
        surface.commit();
        self.wait("frame callback", |a| a.frame_done);
    }

    /// A plain wl_surface (no role yet) for subsurfaces.
    pub fn plain_surface(&mut self) -> WlSurface {
        self.compositor.create_surface(&self.qh, ())
    }

    /// A wl_region with one rectangle.
    pub fn compositor_create_region(&mut self, x: i32, y: i32, w: i32, h: i32) -> wayland_client::protocol::wl_region::WlRegion {
        let r = self.compositor.create_region(&self.qh, ());
        r.add(x, y, w, h);
        r
    }

    /// An xdg_surface for a plain wl_surface (no role object yet).
    pub fn xdg_surface_for(&mut self, surface: &WlSurface) -> XdgSurface {
        self.wm.get_xdg_surface(surface, &self.qh, ())
    }

    /// get_popup with a null parent: a protocol error.
    pub fn popup_without_parent(&mut self, xdg: &XdgSurface) {
        let pos = self.wm.create_positioner(&self.qh, ());
        pos.set_size(10, 10);
        pos.set_anchor_rect(0, 0, 1, 1);
        let _ = xdg.get_popup(None, &pos, &self.qh, ());
    }

    /// Enables the text input with the given surrounding text and content type, and commits.
    pub fn ti_enable_with(&mut self, text: &str, cursor: i32, anchor: i32, purpose: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ContentPurpose) {
        use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ContentHint;
        let ti = self.text_input.as_ref().expect("text input").clone();
        ti.enable();
        ti.set_surrounding_text(text.into(), cursor, anchor);
        ti.set_content_type(ContentHint::None, purpose);
        ti.commit();
        self.pump();
    }

    /// `ti_enable_with` for a plain text field.
    pub fn ti_enable(&mut self, text: &str, cursor: i32, anchor: i32) {
        self.ti_enable_with(text, cursor, anchor, wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ContentPurpose::Normal);
    }

    /// A second text input object (created after the client already has the keyboard focus).
    pub fn new_text_input(&mut self) -> wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3 {
        let t = self.ti_mgr.as_ref().unwrap().get_text_input(&self.seat, &self.qh, ());
        self.pump();
        t
    }

    pub fn qh(&self) -> QueueHandle<App> {
        self.qh.clone()
    }

    pub fn attach(&mut self, surface: &WlSurface, w: i32, h: i32, argb: u32) {
        let b = self.buffer(w, h, argb);
        self.app.frame_done = false;
        surface.attach(Some(&b), 0, 0);
        surface.frame(&self.qh, ());
        surface.commit();
        self.wait("frame callback", |a| a.frame_done);
    }

    /// The dma-buf feedback of the whole client (`None`) or of one surface; the events land in `app.log` as `fb.*`.
    pub fn dmabuf_feedback(&mut self, surface: Option<&WlSurface>) -> wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::ZwpLinuxDmabufFeedbackV1 {
        let d = self.dmabuf_v4.as_ref().expect("dmabuf v4");
        let fb = match surface {
            Some(s) => d.get_surface_feedback(s, &self.qh, ()),
            None => d.get_default_feedback(&self.qh, ()),
        };
        self.pump();
        fb
    }

    /// A fake dma-buf (memfd of `size` bytes) described to the compositor as one plane.
    pub fn fake_dmabuf_params(&mut self, size: u64, stride: u32, modifier: u64) -> ZwpLinuxBufferParamsV1 {
        let raw = unsafe { libc::memfd_create(c"twl-dmabuf".as_ptr(), 0) };
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        std::fs::File::from(fd.try_clone().unwrap()).set_len(size).unwrap();
        let params = self.dmabuf.as_ref().expect("dmabuf global").create_params(&self.qh, ());
        params.add(fd.as_fd(), 0, 0, stride, (modifier >> 32) as u32, modifier as u32);
        params
    }

    /// params without any plane added yet.
    pub fn empty_params(&mut self) -> ZwpLinuxBufferParamsV1 {
        self.dmabuf.as_ref().expect("dmabuf global").create_params(&self.qh, ())
    }

    /// Adds a fresh fake dma-buf (memfd of `size` bytes) as plane `idx`.
    pub fn add_plane(&mut self, params: &ZwpLinuxBufferParamsV1, idx: u32, size: u64, stride: u32) {
        let raw = unsafe { libc::memfd_create(c"twl-plane".as_ptr(), 0) };
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        std::fs::File::from(fd.try_clone().unwrap()).set_len(size).unwrap();
        params.add(fd.as_fd(), idx, 0, stride, 0, 0);
    }

    pub fn dmabuf_immed(&mut self, w: i32, h: i32, format: u32) -> WlBuffer {
        let params = self.fake_dmabuf_params((w * h * 4) as u64, (w * 4) as u32, 0);
        params.create_immed(w, h, format, zwp_linux_buffer_params_v1::Flags::empty(), &self.qh, ())
    }

    /// A positioner built from `o`.
    pub fn positioner(&mut self, o: PopupOpts) -> XdgPositioner {
        let pos = self.wm.create_positioner(&self.qh, ());
        pos.set_size(o.size.0, o.size.1);
        pos.set_anchor_rect(o.anchor_rect.0, o.anchor_rect.1, o.anchor_rect.2, o.anchor_rect.3);
        pos.set_anchor(o.anchor);
        pos.set_gravity(o.gravity);
        pos.set_constraint_adjustment(wayland_protocols::xdg::shell::client::xdg_positioner::ConstraintAdjustment::from_bits_truncate(o.adjust));
        pos
    }

    /// Creates a popup of `parent` (a toplevel's or another popup's xdg_surface), waits for its configure and maps it
    /// with a solid buffer. Returns the window; `popup` holds the xdg_popup.
    pub fn popup_with(&mut self, parent: &XdgSurface, o: PopupOpts, argb: u32) -> Window {
        let pos = self.positioner(o);
        let surface = self.compositor.create_surface(&self.qh, ());
        let xdg = self.wm.get_xdg_surface(&surface, &self.qh, ());
        let popup = xdg.get_popup(Some(parent), &pos, &self.qh, ());
        if o.grab {
            popup.grab(&self.seat, 1);
        }
        let seen = self.count("popup.configure");
        surface.commit();
        self.wait("popup configure", |a| a.log.iter().filter(|l| l.starts_with("popup.configure")).count() > seen);
        self.attach(&surface, o.size.0, o.size.1, argb);
        Window { surface, xdg, toplevel: None, popup: Some(popup) }
    }

    /// Popup of `parent`: anchor rect (10,10,20,20), BottomRight/BottomRight, size w x h, grabbing.
    pub fn popup(&mut self, parent: &Window, w: i32, h: i32, argb: u32) -> Window {
        let pos = self.wm.create_positioner(&self.qh, ());
        pos.set_size(w, h);
        pos.set_anchor_rect(10, 10, 20, 20);
        pos.set_anchor(Anchor::BottomRight);
        pos.set_gravity(Gravity::BottomRight);
        let surface = self.compositor.create_surface(&self.qh, ());
        let xdg = self.wm.get_xdg_surface(&surface, &self.qh, ());
        let popup = xdg.get_popup(Some(&parent.xdg), &pos, &self.qh, ());
        popup.grab(&self.seat, 1);
        surface.commit();
        self.wait("popup configure", |a| a.has("popup.configure"));
        self.attach(&surface, w, h, argb);
        self.keep.push(Box::new(popup));
        Window { surface, xdg, toplevel: None, popup: None }
    }
}

pub struct Server {
    pub tx: twl_core::Sender<Input>,
    pub snapshot: Arc<Mutex<Option<(u32, u32, Vec<u8>)>>>,
    pub socket: std::path::PathBuf,
    /// set when the compositor thread ends; the message is the panic text if it panicked
    ended: Arc<Mutex<Option<String>>>,
}

impl Server {
    /// Puts toplevel number `index` (mapping order) at `rect` (logical pixels), the way a user dragging it there would.
    pub fn place_window(&self, index: usize, rect: (i32, i32, i32, i32)) {
        use wayland_server::Resource;
        self.inspect(move |s| {
            let t = s.toplevels[index].clone();
            t.data::<twl_core::compositor::SurfaceData>().unwrap().0.lock().unwrap().xdg.win.rect = rect;
            s.relayout = true;
            s.dirty = true;
        });
    }

    /// Moves every toplevel to the middle of the output (the place a lone window gets): tests that map several windows and then point at
    /// one spot want them stacked there, not cascaded.
    pub fn center_windows(&self) {
        use wayland_server::Resource;
        self.inspect(|s| {
            let (ow, oh) = s.logical_output();
            for t in s.toplevels.clone() {
                let mut d = t.data::<twl_core::compositor::SurfaceData>().unwrap().0.lock().unwrap();
                let (_, _, w, h) = d.xdg.win.rect;
                d.xdg.win.rect = ((ow - w) / 2, (oh - h) / 2, w, h);
            }
            s.relayout = true;
            s.dirty = true;
        });
    }

    /// Runs `f` on the compositor's state (on its thread) and returns the result.
    pub fn inspect<R: Send + 'static>(&self, f: impl FnOnce(&mut State) -> R + Send + 'static) -> R {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tx.send(Input::Inspect(twl_core::seat::Inspector::new(move |s| { let _ = tx.send(f(s)); }))).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(2)).expect("the compositor answers")
    }

    /// A handle to a compositor somebody else runs (`cargo run --example headless`): only the socket is known.
    pub fn external(socket: std::path::PathBuf) -> Server {
        Server { tx: channel().0, snapshot: Default::default(), socket, ended: Default::default() }
    }

    /// The Android window goes away (the app moved to the background). Returns once the compositor has dropped its target.
    pub fn lose_window(&self) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tx.send(Input::WindowLost(tx)).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(2)).expect("the compositor acknowledges the lost window");
    }

    /// A window of `w` x `h` is back (the app returned to the foreground).
    pub fn window_back(&self, w: i32, h: i32) {
        self.tx.send(Input::Window { ptr: 0, width: w, height: h, scale: 120 }).unwrap();
    }

    /// Fails the test if the compositor thread panicked or stopped: call it at the end of every test.
    pub fn alive(&self) {
        if let Some(why) = self.ended.lock().unwrap().as_ref() {
            panic!("the compositor thread ended: {why}");
        }
    }
}

/// Protocol globals every compositor must advertise, with their maximum versions.
/// (zwp_linux_dmabuf_v1 3 is only advertised when the renderer can import dma-bufs.)
pub const EXPECTED_GLOBALS: &[(&str, u32)] = &[
    ("wl_compositor", 6),
    ("wl_shm", 1),
    ("wl_output", 4),
    ("wl_seat", 7),
    ("wl_data_device_manager", 3),
    ("wl_subcompositor", 1),
    ("xdg_wm_base", 5),
    ("zxdg_decoration_manager_v1", 1),
    ("wp_viewporter", 1),
    ("wp_presentation", 1),
    ("wp_tearing_control_manager_v1", 1),
    ("zwp_relative_pointer_manager_v1", 1),
    ("zwp_pointer_constraints_v1", 1),
    ("zwp_text_input_manager_v3", 1),
    ("zxdg_output_manager_v1", 3),
    ("wp_content_type_manager_v1", 1),
    ("xdg_wm_dialog_v1", 1),
    ("xdg_system_bell_v1", 1),
    ("xdg_toplevel_icon_manager_v1", 1),
    ("xdg_activation_v1", 1),
    ("wp_cursor_shape_manager_v1", 2),
    ("zwp_keyboard_shortcuts_inhibit_manager_v1", 1),
    ("zwp_idle_inhibit_manager_v1", 1),
    ("ext_idle_notifier_v1", 2),
    ("zwp_primary_selection_device_manager_v1", 1),
    ("wp_fractional_scale_manager_v1", 1),
    ("wp_single_pixel_buffer_manager_v1", 1),
    ("zwlr_layer_shell_v1", 5),
    ("zwlr_virtual_pointer_manager_v1", 2),
    ("zwp_virtual_keyboard_manager_v1", 1),
    ("zwp_pointer_gestures_v1", 3),
    ("zwp_tablet_manager_v2", 2),
    ("zwlr_data_control_manager_v1", 2),
    ("ext_data_control_manager_v1", 1),
    ("zwlr_foreign_toplevel_manager_v1", 3),
    ("ext_foreign_toplevel_list_v1", 1),
    ("ext_workspace_manager_v1", 1),
    ("ext_session_lock_manager_v1", 1),
    ("zwlr_screencopy_manager_v1", 3),
    ("zwlr_output_manager_v1", 4),
    ("ext_output_image_capture_source_manager_v1", 1),
    ("ext_image_copy_capture_manager_v1", 1),
    ("wp_alpha_modifier_v1", 1),
    ("xwayland_shell_v1", 1),
];

/// A server that records every `ImeState` it hands to Android.
pub fn spawn_ime_server(name: &'static str, output: (i32, i32)) -> (Server, Arc<Mutex<Vec<twl_core::text_input::ImeState>>>) {
    let states = Arc::new(Mutex::new(Vec::new()));
    let s = states.clone();
    let server = spawn_inner(name, output, false, false, Some(Box::new(move |st| st.ime_out = Some(Arc::new(move |i| s.lock().unwrap().push(i))))));
    (server, states)
}

/// A server whose `State` is prepared by `setup` before it runs (callbacks to Android, recorded by the test).
pub fn spawn_with(name: &'static str, output: (i32, i32), setup: impl FnOnce(&mut State) + Send + 'static) -> Server {
    spawn_inner(name, output, false, false, Some(Box::new(setup)))
}

/// A server that records every capture request it makes to Android (true = capture the pointer).
pub fn spawn_capture_server(name: &'static str, output: (i32, i32)) -> (Server, Arc<Mutex<Vec<bool>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let c = calls.clone();
    let server = spawn_inner(name, output, false, false, Some(Box::new(move |st| st.capture_out = Some(Arc::new(move |on| c.lock().unwrap().push(on))))));
    (server, calls)
}

/// Like `spawn_server` without a renderer, but with the dma-buf global (protocol tests).
pub fn spawn_dmabuf_server(name: &'static str, output: (i32, i32)) -> Server {
    spawn(name, output, false, true)
}

/// `spawn_dmabuf_server` with `State` prepared by `setup` before it runs.
pub fn spawn_dmabuf_with(name: &'static str, output: (i32, i32), setup: impl FnOnce(&mut State) + Send + 'static) -> Server {
    spawn_inner(name, output, false, true, Some(Box::new(setup)))
}

/// With the offscreen Vulkan renderer AND the dma-buf global. lavapipe cannot import dma-bufs, so every import fails:
/// this exercises the lazy-import and release bookkeeping.
pub fn spawn_gpu_dmabuf_server(name: &'static str, output: (i32, i32)) -> Server {
    spawn(name, output, true, true)
}

/// Starts a compositor on its own socket in a thread. `gpu` adds an offscreen Vulkan renderer (lavapipe).
/// No environment variables are touched, so tests can run in parallel.
pub fn spawn_server(name: &'static str, output: (i32, i32), gpu: bool) -> Server {
    spawn(name, output, gpu, false)
}

/// A server whose Android clipboard callback records every text a client selection exports.
pub fn spawn_bridge_server(name: &'static str, output: (i32, i32)) -> (Server, Arc<Mutex<Vec<String>>>) {
    let out = Arc::new(Mutex::new(Vec::new()));
    let o = out.clone();
    let server = spawn_inner(name, output, false, false, Some(Box::new(move |s| s.clipboard_out = Some(Arc::new(move |t| o.lock().unwrap().push(t))))));
    (server, out)
}

/// Like `spawn_bridge_server` for the richer export: every (mime type, bytes) set a client selection exports.
pub fn spawn_bridge_data_server(name: &'static str, output: (i32, i32)) -> (Server, Arc<Mutex<Vec<Vec<(String, Vec<u8>)>>>>) {
    let out = Arc::new(Mutex::new(Vec::new()));
    let o = out.clone();
    let server = spawn_inner(name, output, false, false, Some(Box::new(move |s| s.clipboard_data_out = Some(Arc::new(move |t| o.lock().unwrap().push(t))))));
    (server, out)
}

fn spawn(name: &'static str, output: (i32, i32), gpu: bool, dmabuf: bool) -> Server {
    spawn_inner(name, output, gpu, dmabuf, None)
}

type Setup = Box<dyn FnOnce(&mut State) + Send>;

fn spawn_inner(name: &'static str, output: (i32, i32), gpu: bool, dmabuf: bool, setup: Option<Setup>) -> Server {
    let dir = std::env::temp_dir().join(format!("twl-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join(name);
    let snapshot = Arc::new(Mutex::new(None));
    let snap = snapshot.clone();
    let (tx, rx) = channel();
    let path = socket.clone();
    let ended = Arc::new(Mutex::new(None));
    let ended_in_thread = ended.clone();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let display = wayland_server::Display::<State>::new().unwrap();
        let mut state = State::new(&display.handle(), output);
        if let Some(f) = setup {
            f(&mut state);
        }
        if gpu {
            state.set_renderer(&display.handle(), twl_core::render::Renderer::offscreen(output.0 as u32, output.1 as u32).expect("vulkan renderer"));
            state.snapshot = Some(snap);
        }
        if dmabuf {
            twl_core::dmabuf::init(&display.handle());
        }
        twl_core::run(&path, state, display, rx).unwrap();
        }));
        let why = match result {
            Ok(()) => "run() returned".to_string(),
            Err(e) => e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into()),
        };
        *ended_in_thread.lock().unwrap() = Some(why);
    });
    // The GPU servers build a software Vulkan renderer first, which took over 5 s on a loaded CI runner:
    // wait for the socket as long as the thread lives, and say why when it ended without one.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !socket.exists() {
        if let Some(why) = ended.lock().unwrap().clone() {
            panic!("the test compositor {name} ended before it listened: {why}");
        }
        assert!(std::time::Instant::now() < deadline, "the test compositor {name} did not listen within 120 s");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Server { tx, snapshot, socket, ended }
}

/// The log contains `wanted` as an ordered subsequence (other entries may be in between).
pub fn assert_order(log: &[String], wanted: &[&str]) {
    let mut at = 0;
    for w in wanted {
        match log[at..].iter().position(|l| l.contains(w)) {
            Some(i) => at += i + 1,
            None => panic!("{w:?} not found (in order) after position {at}; wanted {wanted:?}; log: {log:#?}"),
        }
    }
}

/// Reads the text of a selection offer with `receive` (pumping `c` once so a compositor-served offer answers).
pub fn read_offer_bytes(c: &mut Client, offer: &wayland_client::protocol::wl_data_offer::WlDataOffer, mime: &str) -> Vec<u8> {
    use std::io::Read;
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    offer.receive(mime.into(), w.as_fd());
    drop(w);
    c.pump();
    let mut out = Vec::new();
    std::fs::File::from(r).read_to_end(&mut out).unwrap();
    out
}

pub fn read_offer(c: &mut Client, offer: &wayland_client::protocol::wl_data_offer::WlDataOffer, mime: &str) -> String {
    use std::io::Read;
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    offer.receive(mime.into(), w.as_fd());
    drop(w);
    c.pump();
    let mut out = String::new();
    std::fs::File::from(r).read_to_string(&mut out).unwrap();
    out
}

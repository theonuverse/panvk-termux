//! Protocol version negotiation: the advertised globals are exactly the expected ones, every global binds at every version
//! it advertises, and events newer than the bound version are never sent (libwayland clients abort on unknown opcodes).
mod common;

use std::collections::BTreeSet;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_data_device_manager::WlDataDeviceManager, wl_output::WlOutput, wl_seat::WlSeat, wl_shm::WlShm, wl_subcompositor::WlSubcompositor};
use wayland_client::{Connection, Proxy};
use wayland_protocols::wp::{
    linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
    pointer_constraints::zv1::client::zwp_pointer_constraints_v1::ZwpPointerConstraintsV1,
    presentation_time::client::wp_presentation::WpPresentation,
    relative_pointer::zv1::client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
    tearing_control::v1::client::wp_tearing_control_manager_v1::WpTearingControlManagerV1,
    viewporter::client::wp_viewporter::WpViewporter,
};
use wayland_protocols::xdg::{decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, shell::client::xdg_wm_base::XdgWmBase};

fn raw(server: &common::Server) -> (Connection, wayland_client::globals::GlobalList, wayland_client::EventQueue<common::App>) {
    let stream = std::os::unix::net::UnixStream::connect(&server.socket).unwrap();
    let conn = Connection::from_socket(stream).unwrap();
    let (globals, queue) = registry_queue_init::<common::App>(&conn).unwrap();
    (conn, globals, queue)
}

#[test]
fn registry_advertises_exactly_the_expected_globals() {
    let server = common::spawn_server("twl-ver-table", (200, 100), false);
    let (_conn, globals, _q) = raw(&server);
    let got: BTreeSet<(String, u32)> = globals.contents().clone_list().into_iter().map(|g| (g.interface, g.version)).collect();
    let want: BTreeSet<(String, u32)> = common::EXPECTED_GLOBALS.iter().map(|(i, v)| (i.to_string(), *v)).collect();
    assert_eq!(got.difference(&want).collect::<Vec<_>>(), Vec::<&(String, u32)>::new(), "unexpected globals or versions");
    assert_eq!(want.difference(&got).collect::<Vec<_>>(), Vec::<&(String, u32)>::new(), "missing globals or versions");
    server.alive();
}

#[test]
fn dmabuf_is_advertised_at_version_4_when_enabled() {
    let server = common::spawn_dmabuf_server("twl-ver-dmabuf-adv", (200, 100));
    let (_conn, globals, _q) = raw(&server);
    assert!(globals.contents().clone_list().iter().any(|g| g.interface == "zwp_linux_dmabuf_v1" && g.version == 4));
    server.alive();
}

/// Binds `I` at every version from 1 to `max`, one proxy per version, and round-trips after each.
fn bind_every_version<I: Proxy + 'static>(c: &mut (Connection, wayland_client::globals::GlobalList, wayland_client::EventQueue<common::App>), app: &mut common::App, max: u32)
where
    common::App: wayland_client::Dispatch<I, ()>,
{
    let qh = c.2.handle();
    for v in 1..=max {
        let p: I = c.1.bind(&qh, v..=v, ()).unwrap_or_else(|e| panic!("{} v{v}: {e}", I::interface().name));
        assert_eq!(p.version(), v);
        c.2.roundtrip(app).unwrap_or_else(|e| panic!("{} v{v} killed the connection: {e}", I::interface().name));
    }
}

#[test]
fn every_global_binds_at_every_version() {
    let server = common::spawn_dmabuf_server("twl-ver-bind", (200, 100));
    let mut c = raw(&server);
    let mut app = common::App::default();
    bind_every_version::<WlCompositor>(&mut c, &mut app, 6);
    bind_every_version::<WlShm>(&mut c, &mut app, 1);
    bind_every_version::<WlOutput>(&mut c, &mut app, 4);
    bind_every_version::<WlSeat>(&mut c, &mut app, 7);
    bind_every_version::<WlDataDeviceManager>(&mut c, &mut app, 3);
    bind_every_version::<WlSubcompositor>(&mut c, &mut app, 1);
    bind_every_version::<XdgWmBase>(&mut c, &mut app, 5);
    bind_every_version::<ZxdgDecorationManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<WpViewporter>(&mut c, &mut app, 1);
    bind_every_version::<WpPresentation>(&mut c, &mut app, 1);
    bind_every_version::<WpTearingControlManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<ZwpRelativePointerManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<ZwpPointerConstraintsV1>(&mut c, &mut app, 1);
    bind_every_version::<ZwpLinuxDmabufV1>(&mut c, &mut app, 4);
    bind_every_version::<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3>(&mut c, &mut app, 1);
    bind_every_version::<common::small::ZxdgOutputManagerV1>(&mut c, &mut app, 3);
    bind_every_version::<common::small::WpContentTypeManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::XdgWmDialogV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::XdgSystemBellV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::XdgToplevelIconManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::ZwpIdleInhibitManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::ExtIdleNotifierV1>(&mut c, &mut app, 2);
    bind_every_version::<common::small::ZwpPrimarySelectionDeviceManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::WpAlphaModifierV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::WpSinglePixelBufferManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::ZwlrLayerShellV1>(&mut c, &mut app, 5);
    bind_every_version::<common::small::XdgActivationV1>(&mut c, &mut app, 1);
    bind_every_version::<common::small::WpCursorShapeManagerV1>(&mut c, &mut app, 2);
    bind_every_version::<common::small::ZwpKeyboardShortcutsInhibitManagerV1>(&mut c, &mut app, 1);
    bind_every_version::<wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>(&mut c, &mut app, 1);
    server.alive();
}

#[test]
fn wl_output_events_per_version() {
    let server = common::spawn_server("twl-ver-output", (200, 100), false);
    for (v, want) in [
        (1u32, vec!["output.geometry", "output.mode"]),
        (2, vec!["output.geometry", "output.mode", "output.scale", "output.done"]),
        (3, vec!["output.geometry", "output.mode", "output.scale", "output.done"]),
        (4, vec!["output.geometry", "output.mode", "output.scale", "output.name", "output.description", "output.done"]),
    ] {
        let mut c = raw(&server);
        let mut app = common::App::default();
        let qh = c.2.handle();
        let _o: WlOutput = c.1.bind(&qh, v..=v, ()).unwrap();
        c.2.roundtrip(&mut app).unwrap();
        let got: BTreeSet<&str> = app.log.iter().map(|s| s.split(' ').next().unwrap()).collect();
        let want: BTreeSet<&str> = want.into_iter().collect();
        assert_eq!(got, want, "wl_output v{v}");
    }
    server.alive();
}

#[test]
fn wl_seat_events_per_version() {
    let server = common::spawn_server("twl-ver-seat", (200, 100), false);
    for v in 1..=7u32 {
        let mut c = common::Client::connect_seat_version(&server, false, v);
        c.toplevel_filling(100, 50, 0xFF202020);
        c.wait("keyboard focus", |a| a.has("kb.enter"));
        server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 70.0, y: 35.0 }).unwrap();
        c.wait("pointer", |a| a.has("ptr.motion"));
        assert_eq!(c.app.has("seat.name"), v >= 2, "wl_seat.name at v{v}");
        assert_eq!(c.app.has("kb.repeat"), v >= 4, "wl_keyboard.repeat_info at v{v}");
        assert_eq!(c.app.has("ptr.frame"), v >= 5, "wl_pointer.frame at v{v}");
    }
    server.alive();
}

#[test]
fn dmabuf_events_per_version() {
    let server = common::spawn_dmabuf_server("twl-ver-dmabuf", (200, 100));
    for v in 1..=4u32 {
        let mut c = raw(&server);
        let mut app = common::App::default();
        let qh = c.2.handle();
        let _d: ZwpLinuxDmabufV1 = c.1.bind(&qh, v..=v, ()).unwrap();
        c.2.roundtrip(&mut app).unwrap();
        let (formats, modifiers) = (app.log.iter().filter(|l| l.starts_with("dmabuf.format")).count(), app.log.iter().filter(|l| l.starts_with("dmabuf.modifier")).count());
        if v < 3 {
            assert_eq!((formats, modifiers), (9, 0), "v{v}: format events only");
        } else if v == 3 {
            assert_eq!((formats, modifiers), (0, 18), "v3: modifier events only (9 formats x LINEAR, INVALID)");
        } else {
            assert_eq!((formats, modifiers), (0, 0), "v4: the feedback object replaces both events");
        }
    }
    server.alive();
}

//! Hint protocols without rendering: content type, xdg dialog, system bell, toplevel icon.
mod common;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use wayland_protocols::wp::content_type::v1::client::wp_content_type_v1::Type;

#[test]
fn content_type_is_stored_per_surface_and_cleared_on_destroy() {
    let server = common::spawn_server("twl-hint-ct", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let ct = c.content_type_mgr.clone().expect("content type manager").get_surface_content_type(&win.surface, &c.qh(), ());
    ct.set_content_type(Type::Video);
    c.pump();
    let top = || server.inspect(|s| s.toplevels.last().map(|t| twl_core::compositor::SurfaceData::content_type_of(t)));
    assert_eq!(top(), Some(2), "video");
    ct.destroy();
    c.pump();
    assert_eq!(top(), Some(0), "none again");
    server.alive();
}

#[test]
fn a_second_content_type_object_for_a_surface_is_an_error() {
    let server = common::spawn_server("twl-hint-ct2", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let m = c.content_type_mgr.clone().unwrap();
    let _a = m.get_surface_content_type(&win.surface, &c.qh(), ());
    let _b = m.get_surface_content_type(&win.surface, &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "already_constructed");
    server.alive();
}

#[test]
fn dialog_modal_state_follows_the_requests() {
    let server = common::spawn_server("twl-hint-dialog", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let d = c.dialog_mgr.clone().expect("dialog manager").get_xdg_dialog(win.toplevel.as_ref().unwrap(), &c.qh(), ());
    let modal = || server.inspect(|s| s.toplevels.last().map(|t| twl_core::compositor::SurfaceData::modal_of(t)));
    d.set_modal();
    c.pump();
    assert_eq!(modal(), Some(true));
    d.unset_modal();
    c.pump();
    assert_eq!(modal(), Some(false));
    d.set_modal();
    d.destroy();
    c.pump();
    assert_eq!(modal(), Some(false), "destroying the dialog object ends the modality");
    server.alive();
}

#[test]
fn a_second_dialog_object_for_a_toplevel_is_an_error() {
    let server = common::spawn_server("twl-hint-dialog2", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let m = c.dialog_mgr.clone().unwrap();
    let _a = m.get_xdg_dialog(win.toplevel.as_ref().unwrap(), &c.qh(), ());
    let _b = m.get_xdg_dialog(win.toplevel.as_ref().unwrap(), &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "already_used");
    server.alive();
}

#[test]
fn the_system_bell_reaches_android() {
    let rings = Arc::new(AtomicU32::new(0));
    let r = rings.clone();
    let server = common::spawn_with("twl-hint-bell", (200, 100), move |s| s.bell_out = Some(Arc::new(move || { r.fetch_add(1, Ordering::SeqCst); })));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let bell = c.bell.clone().expect("system bell");
    bell.ring(Some(&win.surface));
    bell.ring(None);
    c.pump();
    server.inspect(|_| ()); // the compositor has handled both requests
    assert_eq!(rings.load(Ordering::SeqCst), 2);
    server.alive();
}

#[test]
fn toplevel_icons_announce_a_size_and_remember_the_name() {
    let server = common::spawn_server("twl-hint-icon", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.wait("icon size", |a| a.has("icon_size 64") && a.has("icon.done"));
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let mgr = c.icon_mgr.clone().unwrap();
    let icon = mgr.create_icon(&c.qh(), ());
    icon.set_name("utilities-terminal".into());
    mgr.set_icon(win.toplevel.as_ref().unwrap(), Some(&icon));
    c.pump();
    let name = server.inspect(|s| s.toplevels.last().map(|t| twl_core::compositor::SurfaceData::icon_name_of(t)));
    assert_eq!(name.as_deref(), Some("utilities-terminal"));
    mgr.set_icon(win.toplevel.as_ref().unwrap(), None);
    c.pump();
    server.alive();
}

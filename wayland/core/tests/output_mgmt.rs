//! zwlr_output_manager_v1: wlr-randr sees the display and may change its scale.
mod common;
use wayland_client::protocol::wl_output::Transform;
use wayland_client::Proxy;
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_head_v1::ZwlrOutputHeadV1;

fn head(c: &common::Client) -> ZwlrOutputHeadV1 {
    c.app.tl_handles.iter().find_map(|h| h.downcast_ref::<ZwlrOutputHeadV1>().cloned()).expect("a head")
}

#[test]
fn a_client_sees_the_display_and_changes_the_scale() {
    let server = common::spawn_server("twl-om", (1280, 720), false);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<i32>::new()));
    let s2 = seen.clone();
    server.inspect(move |s| s.scale_out = Some(std::sync::Arc::new(move |v| s2.lock().unwrap().push(v))));
    let mut c = common::Client::connect(&server, false);
    let mgr = c.om_mgr.clone().expect("output manager");
    c.wait("the head", |a| a.has("om.name Android-1") && a.has("om.mode 1280 720") && a.has("om.refresh 60000") && a.has("om.scale 1") && a.has("om.enabled 1") && a.has("om.done"));
    let serial = c.app.om_serial;

    // scale 2: applied, reported to Android, announced again with a new serial
    let cfg = mgr.create_configuration(serial, &c.qh(), ());
    let h = cfg.enable_head(&head(&c), &c.qh(), ());
    h.set_scale(2.0);
    cfg.apply();
    c.wait("succeeded", |a| a.has("cfg.succeeded"));
    assert_eq!(*seen.lock().unwrap(), [240]);
    c.wait("new state", |a| a.has("om.scale 2") && a.log.iter().filter(|l| *l == "om.done").count() >= 2);
    assert_ne!(c.app.om_serial, serial);
    assert_eq!(server.inspect(|s| s.output_scale120), 240);

    // the old serial is stale now
    let stale = mgr.create_configuration(serial, &c.qh(), ());
    let h2 = stale.enable_head(&head(&c), &c.qh(), ());
    h2.set_scale(1.0);
    stale.apply();
    c.wait("cancelled", |a| a.has("cfg.cancelled"));
    assert_eq!(server.inspect(|s| s.output_scale120), 240);
    server.alive();
}

#[test]
fn other_changes_are_refused() {
    let server = common::spawn_server("twl-om-refuse", (1280, 720), false);
    let mut c = common::Client::connect(&server, false);
    let mgr = c.om_mgr.clone().unwrap();
    c.wait("head", |a| a.has("om.done"));
    let serial = c.app.om_serial;
    // a rotation
    let cfg = mgr.create_configuration(serial, &c.qh(), ());
    let h = cfg.enable_head(&head(&c), &c.qh(), ());
    h.set_transform(Transform::_90);
    cfg.apply();
    c.wait("rotation refused", |a| a.has("cfg.failed"));
    // switching the display off
    c.app.log.retain(|l| !l.starts_with("cfg."));
    let off = mgr.create_configuration(serial, &c.qh(), ());
    off.disable_head(&head(&c));
    off.apply();
    c.wait("disable refused", |a| a.has("cfg.failed"));
    // a test run of a valid scale changes nothing
    c.app.log.retain(|l| !l.starts_with("cfg."));
    let t = mgr.create_configuration(serial, &c.qh(), ());
    let th = t.enable_head(&head(&c), &c.qh(), ());
    th.set_scale(3.0);
    t.test();
    c.wait("test succeeds", |a| a.has("cfg.succeeded"));
    assert_eq!(server.inspect(|s| s.output_scale120), 120);
    let _ = head(&c).id();
    server.alive();
}

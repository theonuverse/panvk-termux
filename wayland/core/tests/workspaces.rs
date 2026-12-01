//! ext_workspace_manager_v1: a pager sees four workspaces and follows / drives the active one.
mod common;
use twl_core::Input;
use wayland_client::Proxy;

type Ws = wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::ExtWorkspaceHandleV1;

#[test]
fn a_pager_sees_four_workspaces_follows_switches_and_switches_itself() {
    let server = common::spawn_server("twl-ws", (400, 300), false);
    let mut p = common::Client::connect(&server, false);
    let mgr = p.ws_mgr.clone().expect("ext workspace manager");
    p.wait("announced", |a| a.count("ws.enter") == 4 && a.has("ws.done"));
    for n in 1..=4 {
        assert!(p.app.has(&format!("ws.name {n} ")), "workspace {n} missing: {:?}", p.app.log);
    }
    // workspace 1 is active at first
    assert!(p.app.log.iter().any(|l| l.starts_with("ws.state") && l.contains("(Active)")), "{:?}", p.app.log);
    let handles: Vec<Ws> = p.app.tl_handles.iter().filter_map(|h| h.downcast_ref::<Ws>().cloned()).collect();
    assert_eq!(handles.len(), 4);

    // the window manager switches (Super+2): the pager hears it
    p.app.log.clear();
    server.tx.send(Input::Wm("workspace:2".into())).unwrap();
    p.wait("workspace 2 becomes active", |a| a.log.iter().any(|l| l.starts_with("ws.state") && l.contains("(Active)")) && a.has("ws.done"));

    // the pager asks for workspace 4: nothing happens before commit
    handles[3].activate();
    p.pump();
    assert_eq!(server.inspect(|s| s.wm.workspace), 1, "not before commit");
    mgr.commit();
    p.pump();
    p.pump();
    assert_eq!(server.inspect(|s| s.wm.workspace), 3);
    let _ = handles[0].id();
    server.alive();
}

/// libxfce4windowing (xfdesktop, the panel) binds its own wl_output and matches the group's monitors against it: the group has to enter every
/// wl_output object the client holds, and the ones bound later, or xfdesktop has no active workspace and paints a black desktop.
#[test]
fn the_workspace_group_enters_every_output_object_of_the_client() {
    let server = common::spawn_server("twl-ws-outputs", (400, 300), false);
    let mut p = common::Client::connect(&server, false);
    p.wait("announced", |a| a.has("ws.done"));
    assert_eq!(p.app.log.iter().filter(|l| l.starts_with("ws.output_enter")).count(), 2, "both wl_output objects: {:?}", p.app.log);
    p.bind_another_output();
    p.wait("the third", |a| a.log.iter().filter(|l| l.starts_with("ws.output_enter")).count() == 3);
    server.alive();
}

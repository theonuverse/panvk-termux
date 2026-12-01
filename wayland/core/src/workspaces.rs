//! ext_workspace_manager_v1: the four workspaces of the window manager (`windows::WORKSPACES`) for a panel's pager. One group
//! (the output) holds them; the active one follows `Wm::workspace`. A client activates a workspace with `activate` + `manager.commit`.
//! Creating, removing, deactivating and assigning workspaces are not offered (no capability bit is set for them).

use crate::state::State;
use wayland_protocols::ext::workspace::v1::server::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ExtWorkspaceManagerV1, ()>(1, ());
}

pub struct Bound {
    mgr: ExtWorkspaceManagerV1,
    group: ExtWorkspaceGroupHandleV1,
    handles: Vec<ExtWorkspaceHandleV1>,
    /// the workspace last announced as active
    active: u8,
}

#[derive(Default)]
pub struct Workspaces {
    bound: Vec<Bound>,
    /// activate requests since the last commit
    pending: Option<u8>,
}

/// A client bound another wl_output after it got its workspace group: the group enters that output too.
pub fn output_bound(state: &mut State, o: &wayland_server::protocol::wl_output::WlOutput) {
    for b in state.ws.bound.iter().filter(|b| b.mgr.is_alive() && b.group.is_alive() && crate::seat::same_client(&b.mgr, o)) {
        b.group.output_enter(o);
        b.mgr.done();
    }
}

impl GlobalDispatch<ExtWorkspaceManagerV1, ()> for State {
    fn bind(state: &mut Self, dh: &DisplayHandle, client: &Client, res: New<ExtWorkspaceManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let mgr = init.init(res, ());
        let Ok(group) = client.create_resource::<ExtWorkspaceGroupHandleV1, (), State>(dh, mgr.version(), ()) else { return };
        mgr.workspace_group(&group);
        group.capabilities(ext_workspace_group_handle_v1::GroupCapabilities::empty());
        // every wl_output object the client holds: a client (libxfce4windowing, behind xfdesktop and the panel) binds its own wl_output apart
        // from the toolkit's and matches the group's monitors against that one; telling only the first leaves it with a group without monitors
        for o in state.outputs.iter().filter(|o| o.is_alive() && crate::seat::same_client(*o, &mgr)) {
            group.output_enter(o);
        }
        let active = state.wm.workspace;
        let mut handles = Vec::new();
        for n in 0..crate::windows::WORKSPACES {
            let Ok(h) = client.create_resource::<ExtWorkspaceHandleV1, u8, State>(dh, mgr.version(), n) else { continue };
            mgr.workspace(&h);
            h.id(format!("ws{}", n + 1));
            h.name(format!("{}", n + 1));
            h.coordinates((n as u32).to_ne_bytes().to_vec());
            h.state(if n == active { ext_workspace_handle_v1::State::Active } else { ext_workspace_handle_v1::State::empty() });
            h.capabilities(ext_workspace_handle_v1::WorkspaceCapabilities::Activate);
            group.workspace_enter(&h);
            handles.push(h);
        }
        mgr.done();
        state.ws.bound.push(Bound { mgr, group, handles, active });
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &ExtWorkspaceManagerV1, req: ext_workspace_manager_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            ext_workspace_manager_v1::Request::Commit => {
                if let Some(n) = state.ws.pending.take() {
                    state.switch_workspace(n);
                }
            }
            ext_workspace_manager_v1::Request::Stop => {
                state.ws.bound.retain(|b| b.mgr.id() != mgr.id());
                mgr.finished();
            }
            _ => {}
        }
    }
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, mgr: &ExtWorkspaceManagerV1, _: &()) {
        state.ws.bound.retain(|b| b.mgr.id() != mgr.id());
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtWorkspaceGroupHandleV1, _: ext_workspace_group_handle_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<ExtWorkspaceHandleV1, u8> for State {
    fn request(state: &mut Self, _: &Client, _: &ExtWorkspaceHandleV1, req: ext_workspace_handle_v1::Request, n: &u8, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let ext_workspace_handle_v1::Request::Activate = req {
            state.ws.pending = Some(*n);
        }
    }
}

impl State {
    /// Called after every event loop pass: a workspace switch (shortcut, button, protocol) is announced to the pagers.
    pub fn sync_workspaces(&mut self) {
        if self.ws.bound.is_empty() {
            return;
        }
        let now = self.wm.workspace;
        self.ws.bound.retain(|b| b.mgr.is_alive());
        for b in &mut self.ws.bound {
            if b.active == now {
                continue;
            }
            if let Some(h) = b.handles.get(b.active as usize) {
                h.state(ext_workspace_handle_v1::State::empty());
            }
            if let Some(h) = b.handles.get(now as usize) {
                h.state(ext_workspace_handle_v1::State::Active);
            }
            b.active = now;
            b.mgr.done();
        }
    }
}

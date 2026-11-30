//! zwlr_output_manager_v1 (v4): `wlr-randr` and display settings tools. One head, the Android display: its size and refresh rate are
//! the only mode (the window decides them), position (0, 0), no rotation. The one thing a client may change is the scale (`set_scale`):
//! it is applied and reported to Android (`State::scale_out`) so that it survives a restart.
//! A configuration that asks for anything else (another mode, a position, a transform, disabling the head) fails.

use crate::state::State;
use std::sync::{Arc, Mutex};
use wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::ZwlrOutputModeV1,
};
use wayland_server::protocol::wl_output::Transform;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwlrOutputManagerV1, ()>(4, ());
}

struct Bound {
    mgr: ZwlrOutputManagerV1,
    head: ZwlrOutputHeadV1,
    mode: ZwlrOutputModeV1,
}

#[derive(Default)]
pub struct OutputMgmt {
    bound: Vec<Bound>,
    /// serial of the state the managers were last told
    serial: u32,
    /// what that state was: size, refresh, scale in 120ths
    sent: Option<((i32, i32), i32, i32)>,
}

/// What a configuration asks for (user data of the configuration object).
pub struct ConfigData {
    serial: u32,
    shared: Arc<Shared>,
    used: Mutex<bool>,
}

/// What the heads of a configuration collected.
#[derive(Default)]
pub struct Shared {
    scale: Mutex<Option<f64>>,
    unsupported: Mutex<bool>,
}

fn current(state: &State) -> ((i32, i32), i32, i32) {
    (state.output_size, state.output_refresh_mhz, state.output_scale120)
}

impl State {
    fn send_head(&self, b: &Bound) {
        let (size, mhz, scale120) = current(self);
        b.head.name("Android-1".into());
        b.head.description("Android display".into());
        b.head.physical_size(0, 0);
        // the mode object is announced first, then described
        b.head.mode(&b.mode);
        b.mode.size(size.0, size.1);
        b.mode.refresh(mhz);
        b.mode.preferred();
        b.head.enabled(1);
        b.head.current_mode(&b.mode);
        b.head.position(0, 0);
        b.head.transform(Transform::Normal);
        b.head.scale(scale120 as f64 / 120.0);
        if b.head.version() >= 2 {
            b.head.make("Android".into());
            b.head.model("display".into());
        }
    }

    /// Called after every event loop pass: a change of size, refresh rate or scale (rotation, a keyboard, `set_scale`, the user's
    /// settings) is announced as a new state with a new serial. Outstanding configurations are cancelled by the serial check.
    pub fn sync_output_mgmt(&mut self) {
        self.om.bound.retain(|b| b.mgr.is_alive());
        if self.om.bound.is_empty() {
            return;
        }
        let now = current(self);
        if self.om.sent == Some(now) {
            return;
        }
        self.om.sent = Some(now);
        self.om.serial = self.next_serial();
        for b in &self.om.bound {
            // the old mode object goes away, a fresh one describes the new size
            b.mode.finished();
        }
        let old = std::mem::take(&mut self.om.bound);
        let mut fresh = Vec::new();
        for b in old {
            let Some(client) = b.mgr.client() else { continue };
            let Ok(mode) = client.create_resource::<ZwlrOutputModeV1, (), State>(&self.dh, b.head.version(), ()) else { continue };
            let nb = Bound { mgr: b.mgr, head: b.head, mode };
            self.send_head(&nb);
            nb.mgr.done(self.om.serial);
            fresh.push(nb);
        }
        self.om.bound = fresh;
    }
}

impl GlobalDispatch<ZwlrOutputManagerV1, ()> for State {
    fn bind(state: &mut Self, dh: &DisplayHandle, client: &Client, res: New<ZwlrOutputManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let mgr = init.init(res, ());
        let Ok(head) = client.create_resource::<ZwlrOutputHeadV1, (), State>(dh, mgr.version(), ()) else { return };
        let Ok(mode) = client.create_resource::<ZwlrOutputModeV1, (), State>(dh, mgr.version(), ()) else { return };
        mgr.head(&head);
        let b = Bound { mgr, head, mode };
        state.send_head(&b);
        if state.om.sent.is_none() {
            state.om.sent = Some(current(state));
            state.om.serial = state.next_serial();
        }
        b.mgr.done(state.om.serial);
        state.om.bound.push(b);
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &ZwlrOutputManagerV1, req: zwlr_output_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                init.init(id, ConfigData { serial, shared: Arc::default(), used: Mutex::new(false) });
            }
            zwlr_output_manager_v1::Request::Stop => {
                state.om.bound.retain(|b| b.mgr.id() != mgr.id());
                mgr.finished();
            }
            _ => {}
        }
    }
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, mgr: &ZwlrOutputManagerV1, _: &()) {
        state.om.bound.retain(|b| b.mgr.id() != mgr.id());
    }
}

impl Dispatch<ZwlrOutputHeadV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwlrOutputHeadV1, _: zwlr_output_head_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<ZwlrOutputModeV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwlrOutputModeV1, _: wayland_protocols_wlr::output_management::v1::server::zwlr_output_mode_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<ZwlrOutputConfigurationV1, ConfigData> for State {
    fn request(state: &mut Self, _: &Client, cfg: &ZwlrOutputConfigurationV1, req: zwlr_output_configuration_v1::Request, data: &ConfigData, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        use zwlr_output_configuration_v1::Request as R;
        match req {
            R::EnableHead { id, .. } => {
                init.init(id, ConfigHeadData { shared: data.shared.clone() });
            }
            R::DisableHead { .. } => *data.shared.unsupported.lock().unwrap() = true, // the only head cannot be switched off
            R::Apply | R::Test => {
                let apply = matches!(req, R::Apply);
                if std::mem::replace(&mut *data.used.lock().unwrap(), true) {
                    return cfg.post_error(zwlr_output_configuration_v1::Error::AlreadyUsed, "the configuration was already applied or tested");
                }
                if data.serial != state.om.serial {
                    return cfg.cancelled();
                }
                if *data.shared.unsupported.lock().unwrap() {
                    return cfg.failed();
                }
                let scale = *data.shared.scale.lock().unwrap();
                if let Some(s) = scale {
                    if !(0.5..=4.0).contains(&s) {
                        return cfg.failed();
                    }
                    if apply {
                        let s120 = ((s * 120.0).round() as i32).clamp(120, 480);
                        state.set_scale_requested(s120);
                    }
                }
                cfg.succeeded();
            }
            _ => {}
        }
    }
}

/// The per-head part of a configuration: it records what the client wants for the head.
pub struct ConfigHeadData {
    shared: Arc<Shared>,
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ConfigHeadData> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwlrOutputConfigurationHeadV1, req: zwlr_output_configuration_head_v1::Request, data: &ConfigHeadData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwlr_output_configuration_head_v1::Request as R;
        let cfg = &data.shared;
        match req {
            R::SetScale { scale } => *cfg.scale.lock().unwrap() = Some(scale),
            R::SetMode { .. } | R::SetCustomMode { .. } | R::SetPosition { .. } | R::SetTransform { .. } => {
                // asking for what is already the case is fine; anything else is refused when the configuration is applied
                match req {
                    R::SetPosition { x: 0, y: 0 } => {}
                    R::SetTransform { transform } if transform.into_result().is_ok_and(|t| t == Transform::Normal) => {}
                    R::SetCustomMode { width, height, .. } if (width, height) == state.output_size => {}
                    R::SetMode { .. } => {}
                    _ => *cfg.unsupported.lock().unwrap() = true,
                }
            }
            _ => {}
        }
    }
}

impl State {
    /// A client asked for another output scale: it is applied now and Android remembers it.
    pub fn set_scale_requested(&mut self, scale120: i32) {
        let (w, h) = self.output_size;
        self.set_output(w, h, scale120);
        if let Some(out) = self.scale_out.clone() {
            out(self.output_scale120);
        }
    }
}

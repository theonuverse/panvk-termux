//! zwp_idle_inhibit_manager_v1 and ext_idle_notifier_v1. An inhibitor keeps the screen on while its surface shows content (Android:
//! `FLAG_KEEP_SCREEN_ON`, through `idle_inhibit_out`); idle notifications tell clients (screen lockers, dimmers) about missing input.

use crate::compositor::SurfaceData;
use crate::state::State;
use std::time::{Duration, Instant};
use wayland_protocols::ext::idle_notify::v1::server::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::{self, ExtIdleNotifierV1},
};
use wayland_protocols::wp::idle_inhibit::zv1::server::{
    zwp_idle_inhibit_manager_v1::{self, ZwpIdleInhibitManagerV1},
    zwp_idle_inhibitor_v1::{self, ZwpIdleInhibitorV1},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpIdleInhibitManagerV1, ()>(1, ());
    dh.create_global::<State, ExtIdleNotifierV1, ()>(2, ());
}

pub struct Notification {
    obj: ExtIdleNotificationV1,
    timeout: Duration,
    /// ext_idle_notifier_v1.get_input_idle_notification: inhibitors do not delay it
    input_only: bool,
    idled: bool,
}

macro_rules! simple_global {
    ($iface:ty) => {
        impl GlobalDispatch<$iface, ()> for State {
            fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<$iface>, _: &(), init: &mut DataInit<'_, Self>) {
                init.init(res, ());
            }
        }
    };
}
simple_global!(ZwpIdleInhibitManagerV1);
simple_global!(ExtIdleNotifierV1);

impl Dispatch<ZwpIdleInhibitManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpIdleInhibitManagerV1, req: zwp_idle_inhibit_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_idle_inhibit_manager_v1::Request::CreateInhibitor { id, surface } = req {
            let inh = init.init(id, ());
            state.idle_inhibitors.push((inh, surface));
            state.update_idle_inhibit();
        }
    }
}

impl Dispatch<ZwpIdleInhibitorV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpIdleInhibitorV1, _: zwp_idle_inhibitor_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, inh: &ZwpIdleInhibitorV1, _: &()) {
        state.idle_inhibitors.retain(|(i, _)| i.id() != inh.id());
        state.update_idle_inhibit();
    }
}

impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ExtIdleNotifierV1, req: ext_idle_notifier_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        let (id, timeout, input_only) = match req {
            ext_idle_notifier_v1::Request::GetIdleNotification { id, timeout, .. } => (id, timeout, false),
            ext_idle_notifier_v1::Request::GetInputIdleNotification { id, timeout, .. } => (id, timeout, true),
            _ => return,
        };
        let obj = init.init(id, ());
        state.idle_notifications.push(Notification { obj, timeout: Duration::from_millis(timeout as u64), input_only, idled: false });
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtIdleNotificationV1, _: ext_idle_notification_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, n: &ExtIdleNotificationV1, _: &()) {
        state.idle_notifications.retain(|x| x.obj.id() != n.id());
    }
}

impl State {
    /// Is any inhibitor's surface showing content?
    fn idle_inhibited(&self) -> bool {
        self.idle_inhibitors.iter().any(|(i, s)| i.is_alive() && s.data::<SurfaceData>().is_some_and(|d| d.0.lock().unwrap().size.0 > 0))
    }

    /// Tells Android when "the screen must stay on" changes.
    pub fn update_idle_inhibit(&mut self) {
        self.idle_inhibitors.retain(|(i, _)| i.is_alive());
        let on = self.idle_inhibited();
        if on != self.last_idle_inhibited {
            self.last_idle_inhibited = on;
            if let Some(out) = &self.idle_inhibit_out {
                out(on);
            }
        }
    }

    /// Input arrived: idle notifications that fired are resumed, all timers restart.
    pub fn note_activity(&mut self) {
        self.last_activity = Instant::now();
        for n in &mut self.idle_notifications {
            if n.idled && n.obj.is_alive() {
                n.idled = false;
                n.obj.resumed();
            }
        }
    }

    /// Fires the notifications whose time has come.
    pub fn idle_tick(&mut self) {
        self.update_idle_inhibit();
        if self.idle_notifications.is_empty() {
            return;
        }
        let inhibited = self.last_idle_inhibited;
        let since = self.last_activity.elapsed();
        self.idle_notifications.retain(|n| n.obj.is_alive());
        for n in &mut self.idle_notifications {
            if !n.idled && since >= n.timeout && (n.input_only || !inhibited) {
                n.idled = true;
                n.obj.idled();
            }
        }
    }

    /// How long until the next idle notification is due (the event loop wakes up for it).
    pub fn idle_deadline(&self) -> Option<Duration> {
        let since = self.last_activity.elapsed();
        self.idle_notifications.iter().filter(|n| !n.idled && (n.input_only || !self.last_idle_inhibited)).map(|n| n.timeout.saturating_sub(since)).min()
    }
}

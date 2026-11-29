//! zwp_keyboard_shortcuts_inhibit_manager_v1: a client (a remote desktop, a VM, a game) asks to receive the keys that would be
//! compositor shortcuts. The inhibitor is active while its surface has the keyboard focus; Android is told so that its key
//! capture lets everything through.

use crate::state::State;
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::server::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::{self, ZwpKeyboardShortcutsInhibitManagerV1},
    zwp_keyboard_shortcuts_inhibitor_v1::{self, ZwpKeyboardShortcutsInhibitorV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpKeyboardShortcutsInhibitManagerV1, ()>(1, ());
}

impl GlobalDispatch<ZwpKeyboardShortcutsInhibitManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpKeyboardShortcutsInhibitManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpKeyboardShortcutsInhibitManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &ZwpKeyboardShortcutsInhibitManagerV1, req: zwp_keyboard_shortcuts_inhibit_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_keyboard_shortcuts_inhibit_manager_v1::Request::InhibitShortcuts { id, surface, .. } = req {
            state.shortcut_inhibitors.retain(|(i, _, _)| i.is_alive());
            if state.shortcut_inhibitors.iter().any(|(_, s, _)| *s == surface) {
                return mgr.post_error(zwp_keyboard_shortcuts_inhibit_manager_v1::Error::AlreadyInhibited, "the surface already has an inhibitor");
            }
            let inh = init.init(id, ());
            state.shortcut_inhibitors.push((inh, surface, false));
            state.update_shortcut_inhibitors();
        }
    }
}

impl Dispatch<ZwpKeyboardShortcutsInhibitorV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpKeyboardShortcutsInhibitorV1, _: zwp_keyboard_shortcuts_inhibitor_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, inh: &ZwpKeyboardShortcutsInhibitorV1, _: &()) {
        state.shortcut_inhibitors.retain(|(i, _, _)| i.id() != inh.id());
        state.update_shortcut_inhibitors();
    }
}

impl State {
    /// Activates the inhibitor of the focused surface and deactivates the others; tells Android when "any active" changes.
    pub fn update_shortcut_inhibitors(&mut self) {
        let focus: Option<WlSurface> = self.seat.keyboard_focus().cloned();
        for (inh, surface, active) in &mut self.shortcut_inhibitors {
            if !inh.is_alive() {
                continue;
            }
            let want = focus.as_ref() == Some(surface);
            if want != *active {
                *active = want;
                if want { inh.active() } else { inh.inactive() }
            }
        }
        self.shortcut_inhibitors.retain(|(i, _, _)| i.is_alive());
        let on = self.shortcut_inhibitors.iter().any(|(_, _, a)| *a);
        if on != self.last_shortcuts_inhibited {
            self.last_shortcuts_inhibited = on;
            if let Some(out) = &self.shortcuts_out {
                out(on);
            }
        }
    }
}

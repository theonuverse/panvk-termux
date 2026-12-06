//! zwp_text_input_manager_v3 / zwp_text_input_v3: input method support for clients (composition, surrounding text,
//! content type). The input method is Android's: its events arrive as `Input::Ime*` and leave as text_input events
//! (`preedit_string`, `commit_string`, `delete_surrounding_text`, then `done(serial)`); the state of the active text
//! input goes to Android through `State::ime_out` so it can show/hide the soft keyboard and answer `getTextBeforeCursor`.
//! Clients without a text input get the same text as ordinary key events instead (see `ime.rs`).

use crate::state::State;
use std::sync::Mutex;
use wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self, ZwpTextInputV3},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpTextInputManagerV3, ()>(1, ());
}

/// What Android needs to know about the active text input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImeState {
    pub enabled: bool,
    pub hint: u32,
    pub purpose: u32,
    pub text: String,
    pub cursor: i32,
    pub anchor: i32,
}

#[derive(Default, Clone)]
struct Fields {
    surrounding: (String, i32, i32),
    hint: u32,
    purpose: u32,
}

#[derive(Default)]
pub struct Ti {
    /// state sent by the client, applied by `commit`
    pending: Fields,
    pending_enabled: bool,
    current: Fields,
    enabled: bool,
    /// number of `commit` requests received: the serial of `done`
    serial: u32,
    /// the surface this text input is entered on (keyboard focus of its client)
    entered: Option<WlSurface>,
    /// text of the current preedit, so finishing the composition can commit it
    preedit: String,
}

pub struct TiData(Mutex<Ti>);

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpTextInputManagerV3>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpTextInputManagerV3, req: zwp_text_input_manager_v3::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = req {
            let ti = init.init(id, TiData(Mutex::new(Ti::default())));
            // a text input created while its client already has the keyboard focus is entered at once
            if let Some(f) = state.seat.keyboard_focus().cloned().filter(|f| f.client().map(|c| c.id()) == ti.client().map(|c| c.id())) {
                ti.enter(&f);
                ti.data::<TiData>().unwrap().0.lock().unwrap().entered = Some(f);
            }
            state.text_inputs.push(ti);
        }
    }
}

fn enum_u32<T: Into<u32>>(v: WEnum<T>) -> u32 {
    match v {
        WEnum::Value(v) => v.into(),
        WEnum::Unknown(u) => u,
    }
}

impl Dispatch<ZwpTextInputV3, TiData> for State {
    fn request(state: &mut Self, _: &Client, ti: &ZwpTextInputV3, req: zwp_text_input_v3::Request, data: &TiData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwp_text_input_v3::Request as R;
        let mut t = data.0.lock().unwrap();
        match req {
            R::Enable => t.pending_enabled = true,
            R::Disable => t.pending_enabled = false,
            R::SetSurroundingText { text, cursor, anchor } => t.pending.surrounding = (text, cursor, anchor),
            R::SetContentType { hint, purpose } => {
                t.pending.hint = enum_u32(hint);
                t.pending.purpose = enum_u32(purpose);
            }
            R::Commit => {
                t.serial = t.serial.wrapping_add(1);
                t.current = t.pending.clone();
                t.enabled = t.pending_enabled && t.entered.is_some();
                if !t.enabled {
                    t.preedit.clear();
                }
                drop(t);
                state.emit_ime_state();
            }
            // text change cause and cursor rectangle are accepted and not used yet
            _ => {}
        }
        let _ = ti;
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, ti: &ZwpTextInputV3, _: &TiData) {
        state.text_inputs.retain(|t| t.id() != ti.id());
        state.emit_ime_state();
    }
}

fn data(ti: &ZwpTextInputV3) -> std::sync::MutexGuard<'_, Ti> {
    ti.data::<TiData>().expect("text input data").0.lock().unwrap()
}

impl State {
    /// The keyboard focus moved: text inputs of the old focus leave (and are disabled), those of the new focus enter.
    pub fn text_input_focus_changed(&mut self, old: Option<&WlSurface>, new: Option<&WlSurface>) {
        self.text_inputs.retain(|t| t.is_alive());
        self.ime_composed = 0;
        for ti in &self.text_inputs {
            let mut t = data(ti);
            if let Some(s) = t.entered.take().filter(|s| Some(s) == old) {
                ti.leave(&s);
                t.enabled = false;
                t.pending_enabled = false;
                t.preedit.clear();
            }
            if let Some(n) = new.filter(|n| n.client().map(|c| c.id()) == ti.client().map(|c| c.id())) {
                ti.enter(n);
                t.entered = Some(n.clone());
            }
        }
        self.emit_ime_state();
    }

    /// The text input that currently receives input method events: enabled, on the focused surface (the newest wins).
    pub fn active_text_input(&self) -> Option<ZwpTextInputV3> {
        self.text_inputs.iter().rev().find(|t| t.is_alive() && data(t).enabled).cloned()
    }

    /// Tells Android what the active text input wants (or that none is active), when that changed.
    pub fn emit_ime_state(&mut self) {
        let st = match self.active_text_input() {
            Some(ti) => {
                let t = data(&ti);
                ImeState { enabled: true, hint: t.current.hint, purpose: t.current.purpose, text: t.current.surrounding.0.clone(), cursor: t.current.surrounding.1, anchor: t.current.surrounding.2 }
            }
            None if self.ime_hint => ImeState { enabled: true, ..ImeState::default() },
            None => ImeState::default(),
        };
        if self.last_ime.as_ref() != Some(&st) {
            self.last_ime = Some(st.clone());
            if let Some(out) = &self.ime_out {
                out(st);
            }
        }
    }

    /// Android committed text: the active text input gets `commit_string`, any other client gets key events.
    pub fn ime_commit(&mut self, text: String) {
        match self.active_text_input() {
            Some(ti) => {
                let mut t = data(&ti);
                t.preedit.clear();
                let serial = t.serial;
                drop(t);
                ti.preedit_string(None, 0, 0);
                ti.commit_string(Some(text));
                ti.done(serial);
            }
            None => self.ime_commit_as_keys(&text),
        }
    }

    /// Android is composing: the active text input gets `preedit_string`.
    pub fn ime_preedit(&mut self, text: String, cursor_begin: i32, cursor_end: i32) {
        match self.active_text_input() {
            Some(ti) => {
                let mut t = data(&ti);
                t.preedit = text.clone();
                let serial = t.serial;
                drop(t);
                ti.preedit_string(if text.is_empty() { None } else { Some(text) }, cursor_begin, cursor_end);
                ti.done(serial);
            }
            None => self.ime_preedit_as_keys(&text),
        }
    }

    /// Android deleted text around the cursor.
    pub fn ime_delete(&mut self, before: u32, after: u32) {
        // a client that reports no surrounding text (a terminal such as foot) cannot apply a deletion: it gets backspace keys
        match self.active_text_input().filter(|ti| !data(ti).current.surrounding.0.is_empty()) {
            Some(ti) => {
                let serial = data(&ti).serial;
                ti.delete_surrounding_text(before, after);
                ti.done(serial);
            }
            None => self.ime_delete_as_keys(before, after),
        }
    }

    /// Android ended the composition: what is composed stays as ordinary text.
    pub fn ime_finish(&mut self) {
        match self.active_text_input() {
            Some(ti) => {
                let mut t = data(&ti);
                let text = std::mem::take(&mut t.preedit);
                let serial = t.serial;
                drop(t);
                if !text.is_empty() {
                    ti.preedit_string(None, 0, 0);
                    ti.commit_string(Some(text));
                    ti.done(serial);
                }
            }
            None => self.ime_finish_as_keys(),
        }
    }
}

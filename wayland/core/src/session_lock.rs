//! ext_session_lock_v1: a screen locker takes over the output. While the session is locked only the lock surface is drawn (over
//! black), only it gets pointer and keyboard input and no compositor shortcut runs. `locked` is sent when the lock surface shows
//! its first frame; `unlock_and_destroy` (after `locked`) ends it. A locker that dies without unlocking leaves the session locked
//! (as the protocol demands) until a new locker takes over; `Input::Wm("session:unlock")` is the emergency way out.

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use wayland_protocols::ext::session_lock::v1::server::{
    ext_session_lock_manager_v1::{self, ExtSessionLockManagerV1},
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ExtSessionLockManagerV1, ()>(1, ());
}

/// The lock surface's state inside `Surf`.
pub struct LockSurf {
    pub res: ExtSessionLockSurfaceV1,
    serial: u32,
    size: (i32, i32),
    acked: bool,
    committed: bool,
}

/// The session is locked (or being locked).
pub struct SessionLock {
    /// the locker's object; None after it was destroyed without unlocking
    pub lock: Option<ExtSessionLockV1>,
    pub surface: Option<WlSurface>,
    /// `locked` was sent
    pub confirmed: bool,
}

impl GlobalDispatch<ExtSessionLockManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ExtSessionLockManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ExtSessionLockManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ExtSessionLockManagerV1, req: ext_session_lock_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let ext_session_lock_manager_v1::Request::Lock { id } = req {
            let lock = init.init(id, ());
            // a running locker keeps the session; a dead one (or none) is replaced
            if state.slock.as_ref().is_some_and(|l| l.lock.as_ref().is_some_and(|o| o.is_alive())) {
                return lock.finished();
            }
            state.slock = Some(SessionLock { lock: Some(lock), surface: None, confirmed: false });
            state.dirty = true;
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for State {
    fn request(state: &mut Self, _: &Client, lock: &ExtSessionLockV1, req: ext_session_lock_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            ext_session_lock_v1::Request::GetLockSurface { id, surface, .. } => {
                let mine = state.slock.as_ref().is_some_and(|l| l.lock.as_ref().is_some_and(|o| o.id() == lock.id()));
                if !mine {
                    init.init(id, ());
                    return;
                }
                {
                    let s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
                    if s.layer.is_some() || s.lock.is_some() || !matches!(s.xdg.role, crate::xdg::Role::None) {
                        return lock.post_error(ext_session_lock_v1::Error::Role, "the surface already has a role");
                    }
                    if s.size.0 > 0 {
                        return lock.post_error(ext_session_lock_v1::Error::AlreadyConstructed, "the surface already has a buffer");
                    }
                }
                if state.slock.as_ref().is_some_and(|l| l.surface.as_ref().is_some_and(|s| s.is_alive())) {
                    return lock.post_error(ext_session_lock_v1::Error::DuplicateOutput, "the output already has a lock surface");
                }
                let res = init.init(id, ());
                let (w, h) = state.logical_output();
                let serial = state.next_serial();
                res.configure(serial, w as u32, h as u32);
                surface.data::<SurfaceData>().unwrap().0.lock().unwrap().lock = Some(LockSurf { res, serial, size: (w, h), acked: false, committed: false });
                if let Some(l) = state.slock.as_mut() {
                    l.surface = Some(surface);
                }
            }
            ext_session_lock_v1::Request::UnlockAndDestroy => {
                if !state.slock.as_ref().is_some_and(|l| l.confirmed) {
                    return lock.post_error(ext_session_lock_v1::Error::InvalidUnlock, "unlock before the session was locked");
                }
                state.unlock_session();
            }
            ext_session_lock_v1::Request::Destroy => {
                if state.slock.as_ref().is_some_and(|l| l.confirmed && l.lock.as_ref().is_some_and(|o| o.id() == lock.id())) {
                    lock.post_error(ext_session_lock_v1::Error::InvalidDestroy, "destroyed a locked session without unlocking it");
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, lock: &ExtSessionLockV1, _: &()) {
        // the locker is gone: still locked, but nobody owns the lock
        if let Some(l) = state.slock.as_mut() {
            if l.lock.as_ref().is_some_and(|o| o.id() == lock.id()) {
                l.lock = None;
                if !l.confirmed {
                    // it never got as far as showing the lock: no lock
                    state.slock = None;
                    state.dirty = true;
                }
            }
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ()> for State {
    fn request(state: &mut Self, _: &Client, res: &ExtSessionLockSurfaceV1, req: ext_session_lock_surface_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let ext_session_lock_surface_v1::Request::AckConfigure { serial } = req {
            let Some(surface) = state.slock.as_ref().and_then(|l| l.surface.clone()) else { return };
            let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            let Some(ls) = s.lock.as_mut() else { return };
            if ls.res.id() != res.id() {
                return;
            }
            if serial != ls.serial {
                return res.post_error(ext_session_lock_surface_v1::Error::InvalidSerial, "unknown configure serial");
            }
            ls.acked = true;
        }
    }
}

/// Called for every commit of a surface (`compositor::commit`): the lock surface shows its first frame.
pub fn on_commit(state: &mut State, s: &mut Surf, surface: &WlSurface) {
    let has_buffer = s.size.0 > 0;
    let logical = s.logical_size();
    let raw = s.size;
    let Some(ls) = s.lock.as_mut() else { return };
    if !ls.acked {
        return ls.res.post_error(ext_session_lock_surface_v1::Error::CommitBeforeFirstAck, "commit before the first ack_configure");
    }
    if !has_buffer {
        return ls.res.post_error(ext_session_lock_surface_v1::Error::NullBuffer, "a lock surface needs a buffer");
    }
    if raw != ls.size && !ls.committed {
        // the buffer must cover the output; a scaled buffer is judged by its logical size
        if logical != ls.size {
            return ls.res.post_error(ext_session_lock_surface_v1::Error::DimensionsMismatch, "the buffer does not match the output");
        }
    }
    ls.committed = true;
    state.dirty = true;
    let confirm = state.slock.as_mut().filter(|l| !l.confirmed && l.surface.as_ref() == Some(surface)).map(|l| {
        l.confirmed = true;
        l.lock.clone()
    });
    if let Some(Some(lock)) = confirm {
        lock.locked();
        // the lock surface gets the keyboard from now on
        state.pending_lock_focus = Some(surface.clone());
    }
}

impl State {
    pub fn session_locked(&self) -> bool {
        self.slock.is_some()
    }

    /// The lock surface that is shown, if the session is locked and the locker has put one up.
    pub fn lock_surface(&self) -> Option<WlSurface> {
        self.slock.as_ref().and_then(|l| l.surface.clone()).filter(|s| s.is_alive())
    }

    pub fn unlock_session(&mut self) {
        if let Some(l) = self.slock.take() {
            if let Some(s) = l.surface.as_ref().filter(|s| s.is_alive()) {
                if let Some(sd) = s.data::<SurfaceData>() {
                    sd.0.lock().unwrap().lock = None;
                }
            }
        }
        self.pending_lock_focus = None;
        let w = self.focused_window();
        crate::seat::set_keyboard_focus(self, w);
        self.configure_all();
        self.dirty = true;
    }

    /// After a commit that confirmed the lock: the keyboard goes to the lock surface.
    pub fn apply_lock_focus(&mut self) {
        if let Some(s) = self.pending_lock_focus.take() {
            crate::seat::set_keyboard_focus(self, Some(s));
        }
    }
}

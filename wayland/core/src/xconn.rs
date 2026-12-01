//! The real X11 connection of the window manager (x11rb): implements `xwm::XConn`, turns protocol events into `xwm::XEvent`, and runs the
//! event loop on its own thread. Not testable without an X server (there is none on the dev host): the logic it feeds is in `xwm.rs`.

use crate::xwm::{FromComp, Rect, ToComp, WinInfo, Wm, WmState, XConn, XEvent, XId};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, InputFocus, PropMode, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::{DefaultStream, RustConnection};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::CURRENT_TIME;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        WM_PROTOCOLS, WM_DELETE_WINDOW, WM_NAME, WM_CLASS, WM_TRANSIENT_FOR, UTF8_STRING,
        _NET_WM_NAME, _NET_WM_STATE, _NET_WM_STATE_FULLSCREEN, _NET_WM_STATE_MAXIMIZED_VERT, _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_ACTIVE_WINDOW, _NET_SUPPORTED, _NET_SUPPORTING_WM_CHECK,
        WL_SURFACE_SERIAL,
    }
}

pub struct RealConn {
    conn: Arc<RustConnection>,
    root: Window,
    atoms: Atoms,
}

impl RealConn {
    /// Connects to the X server socket and becomes the window manager (substructure redirect on the root window).
    /// Fails when another window manager runs or the socket is not there (yet).
    pub fn connect(socket: &std::path::Path) -> Result<RealConn, String> {
        let stream = UnixStream::connect(socket).map_err(|e| format!("{}: {e}", socket.display()))?;
        let (stream, _) = DefaultStream::from_unix_stream(stream).map_err(|e| e.to_string())?;
        let conn = RustConnection::connect_to_stream(stream, 0).map_err(|e| e.to_string())?;
        let root = conn.setup().roots[0].root;
        let atoms = Atoms::new(&conn).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE;
        conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(mask))
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| format!("another window manager is running ({e})"))?;
        // rootless Xwayland creates a wl_surface only for windows that are redirected (manual: we do not composite, the compositor draws the surface)
        {
            use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
            let _ = conn.composite_query_version(0, 4).map_err(|e| e.to_string())?.reply().map_err(|e| format!("no Composite extension ({e})"))?;
            conn.composite_redirect_subwindows(root, Redirect::MANUAL).map_err(|e| e.to_string())?.check().map_err(|e| format!("redirect: {e}"))?;
        }
        // EWMH: say who we are and what we understand
        let check = conn.generate_id().map_err(|e| e.to_string())?;
        let _ = conn.create_window(0, check, root, -1, -1, 1, 1, 0, xproto::WindowClass::INPUT_ONLY, 0, &Default::default());
        let _ = conn.change_property32(PropMode::REPLACE, root, atoms._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW, &[check]);
        let _ = conn.change_property32(PropMode::REPLACE, check, atoms._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW, &[check]);
        let _ = conn.change_property8(PropMode::REPLACE, check, atoms._NET_WM_NAME, atoms.UTF8_STRING, b"termux-wayland");
        let supported = [atoms._NET_WM_STATE, atoms._NET_WM_STATE_FULLSCREEN, atoms._NET_WM_STATE_MAXIMIZED_VERT, atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_ACTIVE_WINDOW, atoms._NET_SUPPORTING_WM_CHECK, atoms._NET_WM_NAME];
        let _ = conn.change_property32(PropMode::REPLACE, root, atoms._NET_SUPPORTED, AtomEnum::ATOM, &supported);
        let _ = conn.flush();
        Ok(RealConn { conn: Arc::new(conn), root, atoms })
    }

    fn text(&self, w: Window, prop: u32, ty: u32) -> Option<Vec<u8>> {
        let r = self.conn.get_property(false, w, prop, ty, 0, 1024).ok()?.reply().ok()?;
        if r.value.is_empty() { None } else { Some(r.value) }
    }

    fn geometry(&self, w: Window) -> Rect {
        self.conn.get_geometry(w).ok().and_then(|c| c.reply().ok()).map(|g| Rect { x: g.x as i32, y: g.y as i32, w: g.width as u32, h: g.height as u32 }).unwrap_or_default()
    }

    /// Decodes one protocol event (None: not one the window manager cares about).
    pub fn decode(&self, ev: Event) -> Option<XEvent> {
        Some(match ev {
            Event::MapRequest(e) => XEvent::MapRequest { w: e.window },
            Event::ConfigureRequest(e) => XEvent::ConfigureRequest {
                w: e.window,
                rect: Rect { x: e.x as i32, y: e.y as i32, w: e.width as u32, h: e.height as u32 },
                mask: u16::from(e.value_mask),
            },
            Event::MapNotify(e) if e.override_redirect => XEvent::OverrideMapped { w: e.window, rect: self.geometry(e.window) },
            Event::UnmapNotify(e) => XEvent::Unmapped { w: e.window },
            Event::DestroyNotify(e) => XEvent::Destroyed { w: e.window },
            Event::PropertyNotify(e) if e.atom == self.atoms._NET_WM_NAME || e.atom == self.atoms.WM_NAME => XEvent::TitleChanged { w: e.window },
            Event::ClientMessage(e) => {
                let d = e.data.as_data32();
                if e.type_ == self.atoms.WL_SURFACE_SERIAL {
                    XEvent::SerialMessage { w: e.window, serial: ((d[1] as u64) << 32) | d[0] as u64 }
                } else if e.type_ == self.atoms._NET_ACTIVE_WINDOW {
                    XEvent::ActivateRequest { w: e.window }
                } else if e.type_ == self.atoms._NET_WM_STATE {
                    let state = |a: u32| if a == self.atoms._NET_WM_STATE_FULLSCREEN { Some(WmState::Fullscreen) } else if a == self.atoms._NET_WM_STATE_MAXIMIZED_VERT || a == self.atoms._NET_WM_STATE_MAXIMIZED_HORZ { Some(WmState::MaximizedBoth) } else { None };
                    let s = state(d[1]).or_else(|| state(d[2]))?;
                    XEvent::WantsState { w: e.window, state: s, action: d[0] }
                } else {
                    return None;
                }
            }
            _ => return None,
        })
    }
}

impl XConn for RealConn {
    fn window_info(&mut self, w: XId) -> WinInfo {
        let title = self.text(w, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).or_else(|| self.text(w, self.atoms.WM_NAME, AtomEnum::STRING.into()))
            .map(|v| String::from_utf8_lossy(&v).into_owned()).unwrap_or_default();
        // WM_CLASS is "instance\0class\0"
        let class = self.text(w, self.atoms.WM_CLASS, AtomEnum::STRING.into()).map(|v| v.split(|b| *b == 0).nth(1).map(|c| String::from_utf8_lossy(c).into_owned()).unwrap_or_default()).unwrap_or_default();
        let transient_for = self.conn.get_property(false, w, self.atoms.WM_TRANSIENT_FOR, AtomEnum::WINDOW, 0, 1).ok().and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut v| v.next())).filter(|p| *p != 0);
        let delete = self.conn.get_property(false, w, self.atoms.WM_PROTOCOLS, AtomEnum::ATOM, 0, 32).ok().and_then(|c| c.reply().ok())
            .map(|r| r.value32().map(|mut v| v.any(|a| a == self.atoms.WM_DELETE_WINDOW)).unwrap_or(false)).unwrap_or(false);
        WinInfo { title, class, transient_for, rect: self.geometry(w), delete }
    }

    fn map_window(&mut self, w: XId) {
        let _ = self.conn.map_window(w);
        let _ = self.conn.flush();
    }

    fn configure(&mut self, w: XId, r: Rect) {
        let aux = ConfigureWindowAux::new().x(r.x).y(r.y).width(r.w).height(r.h);
        let _ = self.conn.configure_window(w, &aux);
        let _ = self.conn.flush();
    }

    fn set_input_focus(&mut self, w: XId) {
        let _ = self.conn.set_input_focus(InputFocus::POINTER_ROOT, w, CURRENT_TIME);
        let _ = self.conn.flush();
    }

    fn send_delete(&mut self, w: XId) {
        let ev = ClientMessageEvent::new(32, w, self.atoms.WM_PROTOCOLS, [self.atoms.WM_DELETE_WINDOW, CURRENT_TIME, 0, 0, 0]);
        let _ = self.conn.send_event(false, w, EventMask::NO_EVENT, ev);
        let _ = self.conn.flush();
    }

    fn kill_client(&mut self, w: XId) {
        let _ = self.conn.kill_client(w);
        let _ = self.conn.flush();
    }

    fn set_active_window(&mut self, w: XId) {
        let _ = self.conn.change_property32(PropMode::REPLACE, self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, &[w]);
        let _ = self.conn.flush();
    }
}

/// A running window manager: its event thread reports `ToComp` messages through `on_out`; the compositor sends `FromComp` through `send`.
pub struct XwmHandle {
    wm: Arc<Mutex<Wm<RealConn>>>,
}

impl XwmHandle {
    /// Connects to `socket` once and starts the event thread. The receiver gets a message when the X connection has ended (Xwayland exited).
    pub fn start(socket: &std::path::Path, on_out: impl Fn(Vec<ToComp>) + Send + 'static) -> Result<(XwmHandle, std::sync::mpsc::Receiver<()>), String> {
        let conn = RealConn::connect(socket)?;
        let reader = conn.conn.clone();
        let wm = Arc::new(Mutex::new(Wm::new(conn)));
        let wm2 = wm.clone();
        let (ended_tx, ended_rx) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("twl-xwm".into()).spawn(move || {
            while let Ok(ev) = reader.wait_for_event() {
                let mut wm = wm2.lock().unwrap();
                if let Some(x) = wm.conn.decode(ev) {
                    log::info!("x11: {x:?}");
                    wm.event(x);
                    let out = wm.drain();
                    drop(wm);
                    if !out.is_empty() {
                        on_out(out);
                    }
                }
            }
            log::info!("x11 connection closed");
            let _ = ended_tx.send(());
        }).map_err(|e| e.to_string())?;
        Ok((XwmHandle { wm }, ended_rx))
    }

    pub fn send(&self, cmd: FromComp) {
        self.wm.lock().unwrap().command(cmd);
    }
}

/// Keeps a window manager attached to the X server at `socket` for as long as the compositor runs: tries once a second (Xwayland is started
/// by the user, later), hands the compositor the way to X while connected and forgets the X windows when the connection ends.
pub fn supervise(socket: std::path::PathBuf, tx: crate::Sender<crate::Input>) {
    let _ = std::thread::Builder::new().name("twl-xwm-supervisor".into()).spawn(move || loop {
        // the compositor ended (its channel is closed): so does this thread
        if tx.send(crate::Input::Inspect(crate::seat::Inspector::new(|_| ()))).is_err() {
            break;
        }
        if !socket.exists() {
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        let tx2 = tx.clone();
        let started = XwmHandle::start(&socket, move |out| {
            for m in out {
                let _ = tx2.send(crate::Input::Xwm(m));
            }
        });
        match started {
            Ok((handle, ended)) => {
                log::info!("x11 window manager attached to {}", socket.display());
                let handle = Arc::new(handle);
                let h = handle.clone();
                let _ = tx.send(crate::Input::Inspect(crate::seat::Inspector::new(move |s| s.xwm.out = Some(Arc::new(move |c| h.send(c))))));
                let _ = ended.recv();
                let _ = tx.send(crate::Input::Inspect(crate::seat::Inspector::new(|s| s.xwm_disconnected())));
            }
            Err(e) => {
                log::debug!("x11 window manager: {e}");
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        }
    });
}

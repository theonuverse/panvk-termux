//! The control socket (`termux-wayland.ctl` next to the Wayland socket): one JSON object per line in, one JSON object per line out.
//! The `termux-wayland` command and its text UI use it. Requests: {"cmd":"ping"}, {"cmd":"status"}, {"cmd":"wm","arg":"workspace:2"}.
//! Everything runs on the compositor's thread through `Input::Inspect`; this thread only does the socket I/O.

use crate::seat::Inspector;
use crate::state::State;
use crate::{Input, Sender};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::Resource;

/// Starts the control socket at `path` (a stale file is replaced). The socket is bound again when its file is deleted (Termux clears its `tmp`
/// directory when it starts), noticed through an inotify watch on the directory, without polling.
pub fn serve(path: PathBuf, tx: Sender<Input>) {
    let _ = std::fs::remove_file(&path);
    let bind = |p: &PathBuf| UnixListener::bind(p).map_err(|e| log::warn!("control socket {}: {e}", p.display())).ok();
    let Some(mut listener) = bind(&path) else { return };
    let _ = std::thread::Builder::new().name("twl-ctl".into()).spawn(move || {
        use std::os::fd::AsRawFd;
        let ino = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        let watching = ino >= 0
            && path.parent().and_then(|d| std::ffi::CString::new(d.as_os_str().as_encoded_bytes()).ok()).is_some_and(|d| unsafe { libc::inotify_add_watch(ino, d.as_ptr(), libc::IN_DELETE | libc::IN_MOVED_FROM) } >= 0);
        loop {
            let mut fds = [libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: if watching { ino } else { -1 }, events: libc::POLLIN, revents: 0 }];
            // a timeout also ends the thread once the compositor is gone (its channel closed)
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, 5000) };
            if n < 0 {
                continue;
            }
            if fds[0].revents & libc::POLLIN != 0 {
                if let Ok((stream, _)) = listener.accept() {
                    let tx = tx.clone();
                    let _ = std::thread::Builder::new().name("twl-ctl-conn".into()).spawn(move || connection(stream, tx));
                }
            }
            if watching && fds[1].revents & libc::POLLIN != 0 {
                let mut buf = [0u8; 4096];
                while unsafe { libc::read(ino, buf.as_mut_ptr() as *mut _, buf.len()) } > 0 {}
            }
            if !path.exists() {
                if let Some(l) = bind(&path) {
                    log::info!("the control socket was deleted: bound again");
                    listener = l;
                }
            }
            if n == 0 && tx.send(Input::Inspect(Inspector::new(|_| ()))).is_err() {
                break;
            }
        }
    });
}

fn connection(stream: UnixStream, tx: Sender<Input>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let mut out = match stream.try_clone() {
        Ok(o) => o,
        Err(_) => return,
    };
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        let reply = handle(&line, &tx);
        if writeln!(out, "{reply}").is_err() {
            return;
        }
    }
}

fn handle(line: &str, tx: &Sender<Input>) -> Value {
    let Ok(req) = serde_json::from_str::<Value>(line) else { return json!({"ok": false, "error": "not json"}) };
    match req["cmd"].as_str().unwrap_or("") {
        "ping" => json!({"ok": true}),
        "status" => {
            let (rtx, rrx) = mpsc::channel();
            if tx.send(Input::Inspect(Inspector::new(move |s| { let _ = rtx.send(s.ctl_status()); }))).is_err() {
                return json!({"ok": false, "error": "compositor is gone"});
            }
            rrx.recv_timeout(Duration::from_secs(2)).unwrap_or_else(|_| json!({"ok": false, "error": "no answer"}))
        }
        "wm" => match req["arg"].as_str() {
            Some(a) if tx.send(Input::Wm(a.to_string())).is_ok() => json!({"ok": true}),
            _ => json!({"ok": false, "error": "wm needs an arg"}),
        },
        // a nested compositor (KWin) reports that a text field in one of its windows has the focus; see `termux-wayland ime-bridge`
        "ime" => {
            let on = req["on"].as_bool().unwrap_or(false);
            if tx.send(Input::Inspect(Inspector::new(move |s| { s.ime_hint = on; s.emit_ime_state(); }))).is_ok() { json!({"ok": true}) } else { json!({"ok": false, "error": "compositor is gone"}) }
        }
        other => json!({"ok": false, "error": format!("unknown command {other:?}")}),
    }
}

impl State {
    fn window_json(&self, s: &WlSurface) -> Value {
        let g = s.data::<crate::compositor::SurfaceData>().unwrap().0.lock().unwrap();
        let (w, h) = g.logical_size();
        json!({
            "title": g.xdg.title,
            "app_id": g.xdg.app_id,
            "focused": self.seat.keyboard_focus() == Some(s),
            "minimized": g.xdg.win.minimized,
            "maximized": g.xdg.win.maximized,
            "fullscreen": g.xdg.fullscreen,
            "workspace": g.xdg.win.workspace,
            "width": w,
            "height": h,
            "x11": g.xwl.is_some(),
            "dmabuf": g.dmabuf_content,
        })
    }

    /// What `termux-wayland status` shows.
    pub fn ctl_status(&self) -> Value {
        let windows: Vec<Value> = self.toplevels.iter().map(|s| self.window_json(s)).collect();
        json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_s": self.started.elapsed().as_secs(),
            "output": {"width": self.output_size.0, "height": self.output_size.1, "scale": self.output_scale120 as f64 / 120.0, "refresh_hz": self.output_refresh_mhz as f64 / 1000.0},
            "gpu": self.renderer.as_ref().map(|r| r.device_name.clone()).unwrap_or_default(),
            "vulkan": self.renderer.as_ref().map(|r| r.vulkan.clone()).unwrap_or_default(),
            "fps": self.fps,
            "workspace": self.wm.workspace as i64 + 1,
            "clients": crate::state::CLIENTS.load(std::sync::atomic::Ordering::Relaxed),
            "x11_windows": self.xwm.wins.len(),
            "locked": self.session_locked(),
            "windows": windows,
        })
    }
}

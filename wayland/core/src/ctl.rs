//! The control socket (`termux-wayland.ctl` next to the Wayland socket): one JSON object per line in, one JSON object per line out.
//! The `termux-wayland` command and its text UI use it. Requests: {"cmd":"ping"}, {"cmd":"status"}, {"cmd":"wm","arg":"mode:floating"}.
//! Everything runs on the compositor's thread through `Input::Inspect`; this thread only does the socket I/O.

use crate::seat::Inspector;
use crate::state::State;
use crate::windows::Mode;
use crate::{Input, Sender};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::Resource;

/// Starts the control socket at `path` (a stale file is replaced). The thread ends with the compositor (when its channel is closed).
pub fn serve(path: PathBuf, tx: Sender<Input>) {
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => return log::warn!("control socket {}: {e}", path.display()),
    };
    let _ = std::thread::Builder::new().name("twl-ctl".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            let _ = std::thread::Builder::new().name("twl-ctl-conn".into()).spawn(move || connection(stream, tx));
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
        let mode = match self.wm.mode {
            Mode::Full => "full",
            Mode::Floating => "floating",
            Mode::Tiling => "tiling",
        };
        json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_s": self.started.elapsed().as_secs(),
            "output": {"width": self.output_size.0, "height": self.output_size.1, "scale": self.output_scale120 as f64 / 120.0, "refresh_hz": self.output_refresh_mhz as f64 / 1000.0},
            "gpu": self.renderer.as_ref().map(|r| r.device_name.clone()).unwrap_or_default(),
            "fps": self.fps,
            "mode": mode,
            "workspace": self.wm.workspace as i64 + 1,
            "clients": crate::state::CLIENTS.load(std::sync::atomic::Ordering::Relaxed),
            "x11_windows": self.xwm.wins.len(),
            "locked": self.session_locked(),
            "windows": windows,
        })
    }
}

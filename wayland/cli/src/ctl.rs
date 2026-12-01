//! Client of the compositor's control socket (`core/src/ctl.rs`): one JSON line out, one JSON line back.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub fn request(socket: &Path, req: &Value) -> Result<Value, String> {
    let mut s = UnixStream::connect(socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    s.set_write_timeout(Some(Duration::from_secs(3))).ok();
    writeln!(s, "{req}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| format!("bad reply: {e}"))
}

/// What the compositor reports (all fields have a harmless default when the socket is not there).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub running: bool,
    pub version: String,
    pub uptime_s: u64,
    pub width: i64,
    pub height: i64,
    pub scale: f64,
    pub refresh_hz: f64,
    pub gpu: String,
    /// the Vulkan version of the driver ("1.4")
    pub vulkan: String,
    pub fps: u32,
    pub mode: String,
    pub workspace: i64,
    pub clients: i64,
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub title: String,
    pub app_id: String,
    pub focused: bool,
    pub minimized: bool,
    pub workspace: i64,
    pub width: i64,
    pub height: i64,
    pub x11: bool,
    /// the client hands over GPU-rendered pictures (dma-buf); false = it draws on the CPU into shared memory
    pub dmabuf: bool,
}

impl Status {
    pub fn from_json(v: &Value) -> Status {
        if v["ok"] != true {
            return Status::default();
        }
        let windows = v["windows"].as_array().map(|a| a.iter().map(|w| Window {
            title: w["title"].as_str().unwrap_or("").into(),
            app_id: w["app_id"].as_str().unwrap_or("").into(),
            focused: w["focused"].as_bool().unwrap_or(false),
            minimized: w["minimized"].as_bool().unwrap_or(false),
            workspace: w["workspace"].as_i64().unwrap_or(1),
            width: w["width"].as_i64().unwrap_or(0),
            height: w["height"].as_i64().unwrap_or(0),
            x11: w["x11"].as_bool().unwrap_or(false),
            dmabuf: w["dmabuf"].as_bool().unwrap_or(false),
        }).collect()).unwrap_or_default();
        Status {
            running: true,
            version: v["version"].as_str().unwrap_or("").into(),
            uptime_s: v["uptime_s"].as_u64().unwrap_or(0),
            width: v["output"]["width"].as_i64().unwrap_or(0),
            height: v["output"]["height"].as_i64().unwrap_or(0),
            scale: v["output"]["scale"].as_f64().unwrap_or(1.0),
            refresh_hz: v["output"]["refresh_hz"].as_f64().unwrap_or(0.0),
            gpu: v["gpu"].as_str().unwrap_or("").into(),
            vulkan: v["vulkan"].as_str().unwrap_or("").into(),
            fps: v["fps"].as_u64().unwrap_or(0) as u32,
            mode: v["mode"].as_str().unwrap_or("").into(),
            workspace: v["workspace"].as_i64().unwrap_or(1),
            clients: v["clients"].as_i64().unwrap_or(0),
            windows,
        }
    }

    /// Asks the compositor; a missing socket or a dead compositor gives `running: false`.
    pub fn fetch(socket: &Path) -> Status {
        request(socket, &json!({"cmd": "status"})).map(|v| Status::from_json(&v)).unwrap_or_default()
    }
}

pub fn wm(socket: &Path, arg: &str) -> Result<(), String> {
    let r = request(socket, &json!({"cmd": "wm", "arg": arg}))?;
    if r["ok"] == true { Ok(()) } else { Err(r["error"].as_str().unwrap_or("refused").into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_parses_the_compositor_reply() {
        let v = json!({"ok": true, "version": "0.1", "uptime_s": 61, "output": {"width": 1280, "height": 2772, "scale": 2.0, "refresh_hz": 120.0},
            "gpu": "Mali-G1", "fps": 118, "mode": "floating", "workspace": 2, "clients": 3,
            "windows": [{"title": "foot", "app_id": "foot", "focused": true, "minimized": false, "workspace": 2, "width": 640, "height": 1386, "x11": false}]});
        let s = Status::from_json(&v);
        assert!(s.running);
        assert_eq!((s.width, s.height, s.fps, s.clients), (1280, 2772, 118, 3));
        assert_eq!(s.windows.len(), 1);
        assert!(s.windows[0].focused && !s.windows[0].x11);
    }

    #[test]
    fn a_failed_reply_means_not_running() {
        assert!(!Status::from_json(&json!({"ok": false})).running);
        assert!(!Status::fetch(Path::new("/nonexistent/socket")).running);
    }
}

//! The X11 server for programs that cannot do Wayland: Xwayland, rootless (X programs as ordinary windows, display :8, managed by the
//! compositor's window manager) or rootful (one window holding a whole X screen, display :7).

use crate::config::Config;
use crate::env::{client_env, helper_dirs};
use crate::paths::Paths;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

fn display(window: bool) -> u8 {
    if window { 7 } else { 8 }
}

fn server_args(window: bool) -> Vec<String> {
    let d = format!(":{}", display(window));
    if window {
        vec![d, "-geometry".into(), std::env::var("TWL_X11_GEOMETRY").unwrap_or_else(|_| "1000x1500".into())]
    } else {
        vec![d, "-rootless".into(), "-noreset".into()]
    }
}

/// Starts the server unless its socket is already there. Returns the display name.
pub fn start(paths: &Paths, cfg: &Config, window: bool) -> Result<String, String> {
    let n = display(window);
    let name = format!(":{n}");
    let dir = paths.runtime.join(".X11-unix");
    let socket = dir.join(format!("X{n}"));
    if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
        return Ok(name);
    }
    if crate::session::which("Xwayland").is_none() {
        return Err("Xwayland is not installed (pkg install xwayland)".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&socket); // left by a server that was killed
    std::fs::create_dir_all(&paths.state).map_err(|e| e.to_string())?;
    let log_path = paths.state.join("x11.log");
    let log = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let mut c = Command::new("Xwayland");
    c.args(server_args(window)).stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    client_env(paths, cfg, &helper_dirs(), None).apply(&mut c);
    c.env_remove("DISPLAY").process_group(0);
    c.spawn().map_err(|e| format!("cannot start Xwayland: {e}"))?;
    for _ in 0..200 {
        if socket.exists() {
            return Ok(name);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("the X server did not start (see {})", log_path.display()))
}

/// Ends every Xwayland of this user. Returns whether one was running.
pub fn stop() -> bool {
    Command::new("pkill").args(["-x", "Xwayland"]).status().is_ok_and(|s| s.success())
}

/// `exec` an X program on the display.
pub fn run(paths: &Paths, cfg: &Config, name: &str, argv: &[String]) -> std::io::Error {
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]);
    client_env(paths, cfg, &helper_dirs(), Some(&argv[0])).apply(&mut c);
    c.env("DISPLAY", name);
    c.exec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rootless_is_display_8_and_a_window_is_display_7() {
        assert_eq!(server_args(false), [":8", "-rootless", "-noreset"]);
        let w = server_args(true);
        assert_eq!((w[0].as_str(), w[1].as_str()), (":7", "-geometry"));
    }
}

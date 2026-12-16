//! Where things live. `native` is Termux itself, `guest` a Linux distribution inside it (proot-distro); elsewhere (tests, a plain
//! Linux) the Android app cannot be started.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const TERMUX_PREFIX: &str = "/data/data/com.termux/files/usr";

#[derive(Clone, Debug)]
pub struct Paths {
    /// true in Termux itself (the Android app can be started from here), false elsewhere
    pub native: bool,
    /// true in a distribution inside Termux, which sees Termux's `$PREFIX`: the app can be started from there too
    pub guest: bool,
    /// directory with the Wayland socket and the control socket
    pub runtime: PathBuf,
    /// our own files: session state, logs
    pub state: PathBuf,
}

impl Paths {
    pub fn detect() -> Paths {
        let native = Path::new(TERMUX_PREFIX).join("bin/sh").exists() && std::env::var("PREFIX").map(|p| p == TERMUX_PREFIX).unwrap_or(false);
        let runtime = Self::find_runtime(native);
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let state = std::env::var("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(&home).join(".local/state")).join("termux-wayland");
        let am = std::fs::metadata(format!("{TERMUX_PREFIX}/bin/am")).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        Paths { native, guest: !native && am, runtime, state }
    }

    fn find_runtime(native: bool) -> PathBuf {
        if let Ok(d) = std::env::var("TWL_RUNTIME_DIR") {
            return d.into();
        }
        let mut cands: Vec<PathBuf> = vec![];
        if let Ok(d) = std::env::var("XDG_RUNTIME_DIR") {
            cands.push(d.into());
        }
        cands.push(format!("{TERMUX_PREFIX}/tmp").into());
        cands.push("/run/termux-wayland".into());
        cands.push("/tmp".into());
        // the first directory that really has the compositor's socket; else Termux's own (native) or the first guess
        cands.iter().find(|d| d.join("wayland-0").exists()).cloned().unwrap_or_else(|| if native { format!("{TERMUX_PREFIX}/tmp").into() } else { cands.remove(0) })
    }

    /// Whether the Pave app can be started and stopped from here.
    pub fn starts_app(&self) -> bool {
        self.native || self.guest
    }

    pub fn wayland_socket(&self) -> PathBuf {
        self.runtime.join("wayland-0")
    }
    pub fn ctl_socket(&self) -> PathBuf {
        self.runtime.join("termux-wayland.ctl")
    }
    pub fn session_state(&self) -> PathBuf {
        self.state.join("session")
    }
    pub fn session_log(&self) -> PathBuf {
        self.state.join("session.log")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_names_follow_the_runtime_dir() {
        let p = Paths { native: false, guest: false, runtime: "/x".into(), state: "/s".into() };
        assert_eq!(p.wayland_socket(), Path::new("/x/wayland-0"));
        assert_eq!(p.ctl_socket(), Path::new("/x/termux-wayland.ctl"));
        assert_eq!(p.session_log(), Path::new("/s/session.log"));
    }
}

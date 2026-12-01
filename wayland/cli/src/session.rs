//! Desktop sessions. A session is a command (or a few) that runs against the compositor; the compositor itself is the window manager, so a session
//! only brings up what lives around the windows (panel, settings daemon, wallpaper). Which sessions are offered depends on what is installed,
//! in Termux or in whatever distribution the guest is.

use crate::config::Config;
use crate::env::{browser_args, client_env, helper_dirs};
use crate::paths::Paths;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug)]
pub struct Desktop {
    pub name: &'static str,
    pub title: &'static str,
    /// every one of these programs must be installed
    pub needs: &'static [&'static str],
    /// the shell command that runs the session (it stays in the foreground; stopping kills its process group)
    pub command: &'static str,
    /// what to install when it is missing (Termux package names; other distributions name them alike or similarly)
    pub install_hint: &'static str,
}

pub const DESKTOPS: &[Desktop] = &[
    Desktop {
        name: "xfce",
        title: "XFCE panel and settings (the compositor is the window manager)",
        needs: &["xfce4-panel", "xfsettingsd", "dbus-run-session"],
        // xfconf-query first: it activates xfconfd and waits, the others fail when they race it. xfdesktop (wallpaper and icons) is left out: on
        // this compositor it paints an opaque black layer and never its image or colour, which would hide the compositor's own wallpaper.
        // TWL_XFDESKTOP=1 starts it anyway (desktop icons).
        command: "exec dbus-run-session -- sh -c 'xfconf-query -c xsettings -l >/dev/null 2>&1; xfsettingsd & xfce4-panel & \\
                  [ \"$TWL_XFDESKTOP\" = 1 ] && command -v xfdesktop >/dev/null && xfdesktop & wait'",
        install_hint: "xfce4-panel xfce4-settings dbus",
    },
    Desktop {
        name: "plasma",
        title: "KDE Plasma (kwin_wayland nested in the compositor; needs a distribution that ships it)",
        needs: &["startplasma-wayland", "kwin_wayland"],
        command: "exec dbus-run-session -- startplasma-wayland",
        install_hint: "plasma-desktop (a glibc guest: Fedora, Arch, Debian, ...)",
    },
    Desktop {
        name: "sway",
        title: "sway (nested)",
        needs: &["sway"],
        command: "exec sway",
        install_hint: "sway",
    },
    Desktop {
        name: "lxqt",
        title: "LXQt panel (layer-shell)",
        needs: &["lxqt-panel"],
        command: "exec dbus-run-session -- lxqt-panel",
        install_hint: "lxqt-panel",
    },
];

pub fn which_in(path: &str, bin: &str) -> Option<std::path::PathBuf> {
    path.split(':').map(|d| Path::new(d).join(bin)).find(|p| p.is_file())
}

pub fn which(bin: &str) -> Option<std::path::PathBuf> {
    which_in(&std::env::var("PATH").ok()?, bin)
}

pub fn available(d: &Desktop) -> bool {
    d.needs.iter().all(|n| which(n).is_some())
}

pub fn find(name: &str) -> Option<&'static Desktop> {
    DESKTOPS.iter().find(|d| d.name == name)
}

/// The sessions that can be started here, in the order of DESKTOPS.
pub fn installed() -> Vec<&'static Desktop> {
    DESKTOPS.iter().filter(|d| available(d)).collect()
}

/// What `start` runs for a session name: a table entry or `custom:<command>`. Err says what is missing.
pub fn command_for(name: &str) -> Result<(String, Option<&'static Desktop>), String> {
    command_for_in(&std::env::var("PATH").unwrap_or_default(), name)
}

pub fn command_for_in(path: &str, name: &str) -> Result<(String, Option<&'static Desktop>), String> {
    if let Some(c) = name.strip_prefix("custom:") {
        return Ok((format!("exec {c}"), None));
    }
    let d = find(name).ok_or_else(|| format!("unknown session {name:?} (known: {})", DESKTOPS.iter().map(|d| d.name).collect::<Vec<_>>().join(", ")))?;
    if let Some(missing) = d.needs.iter().find(|n| which_in(path, n).is_none()) {
        return Err(format!("{} is not installed here ({missing} not found); install: {}", d.name, d.install_hint));
    }
    Ok((d.command.to_string(), Some(d)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub pid: i32,
    pub name: String,
}

fn pid_alive(pid: i32) -> bool {
    pid > 1 && unsafe { libc::kill(pid, 0) } == 0
}

pub fn read_state(paths: &Paths) -> Option<State> {
    let t = fs::read_to_string(paths.session_state()).ok()?;
    let (pid, name) = t.trim().split_once(' ')?;
    Some(State { pid: pid.parse().ok()?, name: name.into() })
}

/// The running session, if its process is still there.
pub fn running(paths: &Paths) -> Option<State> {
    read_state(paths).filter(|s| pid_alive(s.pid))
}

pub fn start(paths: &Paths, cfg: &Config, name: &str) -> Result<State, String> {
    if let Some(s) = running(paths) {
        return Err(format!("session {} is already running (pid {})", s.name, s.pid));
    }
    let (cmd, _) = command_for(name)?;
    fs::create_dir_all(&paths.state).map_err(|e| e.to_string())?;
    let log = fs::File::create(paths.session_log()).map_err(|e| e.to_string())?;
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd).stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    client_env(paths, cfg, &helper_dirs()).apply(&mut c);
    // its own session and process group: stopping it kills everything it started
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let child = c.spawn().map_err(|e| format!("cannot start {name}: {e}"))?;
    let st = State { pid: child.id() as i32, name: name.into() };
    fs::write(paths.session_state(), format!("{} {}\n", st.pid, st.name)).map_err(|e| e.to_string())?;
    std::mem::forget(child);
    Ok(st)
}

/// Stops the session: SIGTERM to its process group, SIGKILL after three seconds. Returns whether one was running.
pub fn stop(paths: &Paths) -> bool {
    let Some(s) = running(paths) else {
        let _ = fs::remove_file(paths.session_state());
        return false;
    };
    unsafe { libc::kill(-s.pid, libc::SIGTERM) };
    for _ in 0..30 {
        if !pid_alive(s.pid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if pid_alive(s.pid) {
        unsafe { libc::kill(-s.pid, libc::SIGKILL) };
    }
    let _ = fs::remove_file(paths.session_state());
    true
}

/// `exec` a program with the client environment (and the browser flags when it is one).
pub fn run_program(paths: &Paths, cfg: &Config, argv: &[String]) -> std::io::Error {
    let mut c = Command::new(&argv[0]);
    c.args(browser_args(&argv[0], cfg)).args(&argv[1..]);
    client_env(paths, cfg, &helper_dirs()).apply(&mut c);
    c.exec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_uninstalled_sessions_say_what_to_do() {
        assert!(command_for_in("/x", "nope").unwrap_err().contains("known:"));
        let e = command_for_in("/nonexistent", "plasma").unwrap_err();
        assert!(e.contains("not installed") && e.contains("install:"), "{e}");
    }

    #[test]
    fn custom_sessions_are_always_allowed() {
        let (cmd, d) = command_for("custom:foot -e htop").unwrap();
        assert_eq!(cmd, "exec foot -e htop");
        assert!(d.is_none());
    }

    #[test]
    fn a_session_starts_is_found_and_stops_with_its_children() {
        let dir = std::env::temp_dir().join(format!("twl-sess-test-{}", std::process::id()));
        let paths = Paths { native: false, runtime: dir.clone(), state: dir.join("state") };
        let st = start(&paths, &Config::default(), "custom:sh -c 'sleep 30 & wait'").unwrap();
        assert!(running(&paths).is_some());
        assert!(start(&paths, &Config::default(), "custom:sleep 1").unwrap_err().contains("already running"));
        assert_eq!(read_state(&paths).unwrap(), st);
        assert!(stop(&paths));
        assert!(running(&paths).is_none());
        assert!(!stop(&paths), "nothing left to stop");
        std::fs::remove_dir_all(dir).ok();
    }
}

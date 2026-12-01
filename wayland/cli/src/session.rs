//! Desktop sessions. A session is a command (or a few) that runs against the compositor; the compositor itself is the window manager, so a session
//! only brings up what lives around the windows (panel, settings daemon, desktop). Which sessions are offered depends on what is installed,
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
        // xfconf-query first: it activates xfconfd and waits, the others fail when they race it. xfdesktop is the real desktop: the wallpaper
        // (a layer-shell background), the icons and the right-click menu are all its own.
        command: "exec dbus-run-session -- sh -c 'xfconf-query -c xsettings -l >/dev/null 2>&1; xfsettingsd & xfce4-panel & \\
                  command -v xfdesktop >/dev/null && xfdesktop & wait'",
        install_hint: "xfce4-panel xfce4-settings xfdesktop dbus",
    },
    Desktop {
        name: "plasma",
        title: "KDE Plasma (kwin_wayland nested in the compositor; needs a distribution that ships it)",
        needs: &["startplasma-wayland", "kwin_wayland"],
        // the guest installer puts plasma-session.sh next to the shim: it runs kwin nested (startplasma-wayland does not) and tunes Plasma for a phone
        command: "exec dbus-run-session -- sh -c 'if [ -f /usr/local/lib/termux-wayland/plasma-session.sh ]; then exec sh /usr/local/lib/termux-wayland/plasma-session.sh; else exec startplasma-wayland; fi'",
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

/// Where a proot-distro guest's root file system is (Termux side).
fn guest_root(distro: &str) -> Option<std::path::PathBuf> {
    let prefix = std::env::var("PREFIX").ok()?;
    let d = Path::new(&prefix).join("var/lib/proot-distro/installed-rootfs").join(distro);
    d.is_dir().then_some(d)
}

/// `guest:<distro>[:<session>]` (for example `guest:fedora`): the desktop of a proot-distro guest, started from Termux. The guest runs its own
/// build of this command (`termux-wayland run-session`), so its programs get the guest's glibc shim and driver, exactly like native ones.
pub fn guest_command(path: &str, spec: &str) -> Result<String, String> {
    let (distro, inner) = spec.split_once(':').unwrap_or((spec, "xfce"));
    if distro.is_empty() || !distro.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || inner.is_empty() || inner.contains(char::is_whitespace) {
        return Err(format!("guest sessions are written guest:<distro> or guest:<distro>:<session>, not guest:{spec}"));
    }
    if which_in(path, "proot-distro").is_none() {
        return Err("guest sessions need proot-distro (pkg install proot-distro)".into());
    }
    if let Some(root) = guest_root(distro) {
        if !root.join("usr/local/bin/termux-wayland").exists() {
            return Err(format!("{distro} has no termux-wayland yet: install the guest build (scripts/guest/install.sh) into it"));
        }
    }
    Ok(format!("exec proot-distro login {distro} --shared-tmp -- termux-wayland run-session {inner}"))
}

pub fn command_for_in(path: &str, name: &str) -> Result<(String, Option<&'static Desktop>), String> {
    if let Some(c) = name.strip_prefix("custom:") {
        return Ok((format!("exec {c}"), None));
    }
    if let Some(g) = name.strip_prefix("guest:") {
        return guest_command(path, g).map(|c| (c, None));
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

/// `exec` a session's command here, in the foreground, with the client environment: what a guest runs for `guest:<distro>`.
pub fn exec_here(paths: &Paths, cfg: &Config, name: &str) -> std::io::Error {
    let cmd = match command_for(name) {
        Ok((c, _)) => c,
        Err(e) => return std::io::Error::other(e),
    };
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd);
    client_env(paths, cfg, &helper_dirs()).apply(&mut c);
    c.exec()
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
    fn guest_sessions_name_a_distribution_and_say_what_is_missing() {
        assert!(guest_command("/nonexistent", "fedora").unwrap_err().contains("proot-distro"));
        assert!(guest_command("/nonexistent", "").unwrap_err().contains("guest:<distro>"));
        assert!(guest_command("/nonexistent", "fed ora").unwrap_err().contains("guest:<distro>"));
        let dir = std::env::temp_dir().join(format!("twl-guest-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("proot-distro"), b"").unwrap();
        let p = dir.to_str().unwrap();
        assert_eq!(guest_command(p, "fedora").unwrap(), "exec proot-distro login fedora --shared-tmp -- termux-wayland run-session xfce");
        assert_eq!(guest_command(p, "debian:plasma").unwrap(), "exec proot-distro login debian --shared-tmp -- termux-wayland run-session plasma");
        std::fs::remove_dir_all(dir).ok();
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

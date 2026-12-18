//! Desktop sessions. A session is a command (or a few) that runs against the compositor; the compositor itself is the window manager, so a session
//! only brings up what lives around the windows (panel, settings daemon, desktop). Which sessions are offered depends on what is installed,
//! in Termux.

use crate::config::Config;
use crate::env::{browser_args, client_env, guest_env, helper_dirs};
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
    /// the programs that must outlast the others when the session stops: the compositor, its wrapper and the session bus. The clients
    /// are asked first (see `stop.rs`)
    pub stop_last: &'static [&'static str],
    /// the programs asked to end before all others (see `stop.rs`)
    pub stop_first: &'static [&'static str],
}

/// Plasma's compositor (KWin), the wrapper that restarts it, and the session bus (`dbus-run-session` runs it).
const PLASMA_LAST: &[&str] = &["kwin_wayland", "kwin_wayland_wrapper", "dbus-daemon", "dbus-run-session"];

/// The shell and its keyboard: they hang when the services they talk to end at the same moment, so they go first.
const PLASMA_FIRST: &[&str] = &["plasmashell", "plasma-keyboard"];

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
        stop_last: &[],
        stop_first: &[],
    },
    Desktop {
        name: "plasma",
        title: "KDE Plasma (KWin runs nested in the display)",
        needs: &["kwin_wayland", "plasmashell", "dbus-run-session"],
        // KWin is a Wayland client of our compositor and the window manager of Plasma; plasma_env (below) sets the GPU shim it needs.
        // plasmashell is started again when it exits while KWin runs (real Plasma does the same: systemd Restart=on-failure)
        command: "exec dbus-run-session -- sh -c 'kwin_wayland --socket wayland-k $TWL_KWIN_ARGS & K=$!; \\
                  i=0; while [ ! -S \"$XDG_RUNTIME_DIR/wayland-k\" ] && [ $i -lt 100 ]; do sleep 0.2; i=$((i+1)); done; sleep 2; \\
                  export WAYLAND_DISPLAY=wayland-k QT_QPA_PLATFORM=wayland XDG_CURRENT_DESKTOP=KDE KDE_FULL_SESSION=true KDE_SESSION_VERSION=6; \\
                  while kill -0 $K 2>/dev/null; do plasmashell; sleep 1; done'",
        install_hint: "pave install plasma",
        stop_last: PLASMA_LAST,
        stop_first: PLASMA_FIRST,
    },
    Desktop {
        name: "sway",
        title: "sway (nested)",
        needs: &["sway"],
        command: "exec sway",
        install_hint: "sway",
        stop_last: &["sway"],
        stop_first: &[],
    },
    Desktop {
        name: "lxqt",
        title: "LXQt panel (layer-shell)",
        needs: &["lxqt-panel"],
        command: "exec dbus-run-session -- lxqt-panel",
        install_hint: "lxqt-panel",
        stop_last: &[],
        stop_first: &[],
    },
];

/// The real Plasma session, where `startplasma-wayland` exists (a distribution; Termux has none): nothing is replaced or preloaded.
/// KWin runs nested in Pave, which keeps its window fullscreen.
const PLASMA_SESSION: Desktop = Desktop {
    name: "plasma",
    title: "KDE Plasma",
    needs: &["startplasma-wayland", "dbus-run-session", "kwin_wayland"],
    command: "exec dbus-run-session -- startplasma-wayland",
    install_hint: "dnf install plasma-workspace dbus-daemon",
    stop_last: PLASMA_LAST,
    stop_first: PLASMA_FIRST,
};

/// The entry that stands for `d` on a search path: the real Plasma where it can be started.
fn here(path: &str, d: &'static Desktop) -> &'static Desktop {
    static REAL: Desktop = PLASMA_SESSION;
    if d.name == "plasma" && which_in(path, "startplasma-wayland").is_some() { &REAL } else { d }
}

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

/// Every session this system knows, installed or not.
pub fn offered() -> Vec<&'static Desktop> {
    let path = std::env::var("PATH").unwrap_or_default();
    DESKTOPS.iter().map(|d| here(&path, d)).collect()
}

/// The sessions that can be started here, in the order of DESKTOPS.
pub fn installed() -> Vec<&'static Desktop> {
    offered().into_iter().filter(|d| available(d)).collect()
}

/// What `start` runs for a session name: a table entry or `custom:<command>`. Err says what is missing.
pub fn command_for(name: &str) -> Result<(String, Option<&'static Desktop>), String> {
    command_for_in(&std::env::var("PATH").unwrap_or_default(), name)
}

pub fn command_for_in(path: &str, name: &str) -> Result<(String, Option<&'static Desktop>), String> {
    if let Some(c) = name.strip_prefix("custom:") {
        return Ok((format!("exec {c}"), None));
    }
    let d = find(name).map(|d| here(path, d)).ok_or_else(|| format!("unknown session {name:?} (known: {})", DESKTOPS.iter().map(|d| d.name).collect::<Vec<_>>().join(", ")))?;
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
    // a desktop needs the display; it is never opened from here (that is the user's explicit start, see `compositor::start_display`)
    if !crate::compositor::alive(paths) {
        return Err("the display is not running: start it first (`pave start --no-session`, or Start display in the menu)".into());
    }
    let (cmd, _) = command_for(name)?;
    fs::create_dir_all(&paths.state).map_err(|e| e.to_string())?;
    let log = fs::File::create(paths.session_log()).map_err(|e| e.to_string())?;
    let mut cmd = cmd;
    if paths.guest && name == "plasma" {
        // plan 9.1: the real system bus and the PipeWire services, before the session; 9.2: default settings, only where missing
        let mut notes = vec![];
        notes.extend(crate::services::ensure_system_bus());
        if let Some(dir) = crate::services::config_home() {
            if let Err(e) = crate::services::write_plasma_defaults(&dir) {
                notes.push(format!("Plasma defaults not written: {e}"));
            }
        }
        cmd = format!("{}{cmd}", crate::services::pipewire_prelude(&crate::env::guest_runtime_dir(), |b| which(b).is_some()));
        for n in notes {
            eprintln!("pave: {n}");
        }
    }
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd).stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    if paths.guest && name == "plasma" {
        guest_env(paths, cfg).apply(&mut c);
        // Qt logs to the journal when stderr is no terminal, and there is no journal here: keep the messages in session.log
        c.env("QT_FORCE_STDERR_LOGGING", "1");
        crate::ctl::wm(&paths.ctl_socket(), "session-window:kwin_wayland")?;
    } else {
        client_env(paths, cfg, &helper_dirs(), None).apply(&mut c);
    }
    if name == "plasma" && !paths.guest {
        let st = crate::ctl::Status::fetch(&paths.ctl_socket());
        for (k, v) in plasma_env(&helper_dirs(), &paths.state, &st) {
            c.env(k, v);
        }
    }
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
    if name == "plasma" {
        watch_session_window(paths, st.pid);
    }
    Ok(st)
}

/// Tells the compositor which process is the session's window manager. Android hides other users' /proc from the compositor app, so it
/// cannot read the program name of the client behind a window; this watcher (its own session, so the shell that ran `pave start` cannot
/// take it down) finds KWin here and sends its pid. It keeps watching while the session's process group has members, and sends the pid
/// again whenever it changes: `kwin_wayland_wrapper` starts a new KWin after a crash, and the new window must be fullscreen too.
/// In debug mode (`debug.rs`) what it sends is kept in `watch.log` next to the session log.
fn watch_session_window(paths: &Paths, group: i32) {
    let Ok(me) = std::env::current_exe() else { return };
    let script = format!(
        "last=; while pgrep -g {group} >/dev/null 2>&1; do \
         p=$(pgrep -x -g {group} kwin_wayland | tail -n 1); [ -n \"$p\" ] || p=$(pgrep -x kwin_wayland | tail -n 1); \
         if [ -n \"$p\" ] && [ \"$p\" != \"$last\" ]; then echo pid=$p; '{}' wm session-pid:$p && last=$p; fi; sleep 0.5; done",
        me.display());
    let log = crate::debug::on(paths).then(|| fs::File::create(paths.state.join("watch.log")).ok()).flatten();
    let mut c = Command::new("sh");
    c.arg("-c").arg(script).stdin(Stdio::null());
    match log.and_then(|l| l.try_clone().ok().map(|l2| (l, l2))) {
        Some((a, b)) => { c.stdout(a).stderr(b); }
        None => { c.stdout(Stdio::null()).stderr(Stdio::null()); }
    }
    unsafe {
        c.pre_exec(move || {
            libc::setsid();
            Ok(())
        });
    }
    let _ = c.spawn().map(std::mem::forget);
}

/// What KWin needs on top of the client environment: our libgbm, the render-node and udev stubs and the EGL vendor wrapper (wayland/shim),
/// and a fullscreen window at the display scale. Empty when the shim is not installed.
pub fn plasma_env(helper: &[std::path::PathBuf], state: &Path, st: &crate::ctl::Status) -> Vec<(String, String)> {
    let mut v = vec![];
    let find = |f: &str| helper.iter().map(|d| d.join(f)).find(|p| p.exists());
    let (Some(gbm), Some(drm), Some(udev), Some(egl)) = (find("libgbm.so.1"), find("libtwl-drm.so"), find("libtwl-udev.so"), find("libEGL_twl.so")) else {
        return v;
    };
    // the vendor file names the wrapper by absolute path, so it is written here
    let json = state.join("egl_twl.json");
    let _ = fs::write(&json, format!("{{\"file_format_version\":\"1.0.0\",\"ICD\":{{\"library_path\":\"{}\"}}}}\n", egl.display()));
    let pre = [gbm, drm, udev].iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(":");
    let preload = match std::env::var("LD_PRELOAD").ok().filter(|p| !p.is_empty()) { Some(p) => format!("{pre}:{p}"), None => pre };
    v.push(("LD_PRELOAD".into(), preload));
    v.push(("LD_LIBRARY_PATH".into(), egl.parent().unwrap().display().to_string()));
    v.push(("__EGL_VENDOR_LIBRARY_FILENAMES".into(), json.display().to_string()));
    v.push(("KWIN_RENDER_NODES".into(), "/dev/dri/renderD128".into()));
    v.push(("TWL_DRM_APPS".into(), "kwin_wayland".into()));
    v.push(("TWL_DRM_PRIME_BOTH".into(), "1".into()));
    // the kernel driver has no implicit dma-buf sync, so a frame must be finished on the GPU before KWin commits it (else black dashes)
    v.push(("ZINK_DEBUG".into(), "flushsync".into()));
    v.push(("TWL_GL_FLUSH_SYNC".into(), "1".into()));
    if st.running && st.width > 0 && st.height > 0 {
        let mut args = format!("--fullscreen --scale {}", st.scale.max(1.0));
        // the soft keyboard: KWin starts this program as its input method and it reports focused text fields (see ime_bridge.rs)
        if let Ok(me) = std::env::current_exe() {
            let sh = state.join("ime-bridge.sh");
            if fs::write(&sh, format!("#!/bin/sh\nexec '{}' ime-bridge\n", me.display())).is_ok() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&sh, fs::Permissions::from_mode(0o755));
                args.push_str(&format!(" --inputmethod {}", sh.display()));
            }
        }
        v.push(("TWL_KWIN_ARGS".into(), args));
    }
    v
}

/// Stops the running session in two waves (`stop.rs`); `force` kills the group at once. None when no session was running. Under
/// `PAVE_DEBUG` (see `debug.rs`) the times of every process go to `stop.log`.
pub fn stop(paths: &Paths, force: bool, tick: &mut dyn FnMut(&crate::stop::Progress)) -> Option<crate::stop::Report> {
    let state = read_state(paths)?;
    let _ = fs::remove_file(paths.session_state());
    let (first, last) = find(&state.name).map(|d| (d.stop_first, d.stop_last)).unwrap_or((&[], &[]));
    // the leader may be gone while others of the group live on: the group counts, not the leader
    if crate::stop::members(state.pid).is_empty() {
        return None;
    }
    let report = crate::stop::stop_group(state.pid, first, last, &crate::stop::Opts { force, ..Default::default() }, tick);
    if crate::debug::on(paths) {
        crate::debug::write(paths, "stop.log", &crate::stop::debug_lines(&report));
    }
    Some(report)
}

/// `exec` a program with the client environment (and the browser flags when it is one).
pub fn run_program(paths: &Paths, cfg: &Config, argv: &[String]) -> std::io::Error {
    let mut c = Command::new(&argv[0]);
    c.args(browser_args(&argv[0], cfg)).args(&argv[1..]);
    client_env(paths, cfg, &helper_dirs(), Some(&argv[0])).apply(&mut c);
    c.exec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_uninstalled_sessions_say_what_to_do() {
        assert!(command_for_in("/x", "nope").unwrap_err().contains("known:"));
        let e = command_for_in("/nonexistent", "sway").unwrap_err();
        assert!(e.contains("not installed") && e.contains("install:"), "{e}");
    }

    #[test]
    fn plasma_needs_the_shim_and_sizes_the_output() {
        assert!(plasma_env(&[], Path::new("/x"), &crate::ctl::Status::default()).is_empty());
        let d = std::env::temp_dir().join(format!("twl-plasma-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["libgbm.so.1", "libtwl-drm.so", "libtwl-udev.so", "libEGL_twl.so"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let st = crate::ctl::Status { running: true, width: 1280, height: 2772, scale: 2.0, ..Default::default() };
        let e: std::collections::HashMap<_, _> = plasma_env(&[d.clone()], &d, &st).into_iter().collect();
        assert!(e["LD_PRELOAD"].contains("libgbm.so.1") && e["LD_PRELOAD"].contains("libtwl-udev.so"));
        assert_eq!(e["ZINK_DEBUG"], "flushsync");
        assert_eq!(e["TWL_GL_FLUSH_SYNC"], "1");
        assert!(e["TWL_KWIN_ARGS"].starts_with("--fullscreen --scale 2 --inputmethod "), "{}", e["TWL_KWIN_ARGS"]);
        assert!(std::fs::read_to_string(&e["__EGL_VENDOR_LIBRARY_FILENAMES"]).unwrap().contains("libEGL_twl.so"));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn where_plasmas_own_start_script_exists_it_is_the_session() {
        let d = std::env::temp_dir().join(format!("twl-startplasma-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["startplasma-wayland", "dbus-run-session", "kwin_wayland"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let (cmd, _) = command_for_in(d.to_str().unwrap(), "plasma").unwrap();
        assert_eq!(cmd, "exec dbus-run-session -- startplasma-wayland");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn custom_sessions_are_always_allowed() {
        let (cmd, d) = command_for("custom:foot -e htop").unwrap();
        assert_eq!(cmd, "exec foot -e htop");
        assert!(d.is_none());
    }

    /// A control socket that answers `status` as a running display does.
    fn fake_display(paths: &Paths) {
        std::fs::create_dir_all(&paths.runtime).unwrap();
        let l = std::os::unix::net::UnixListener::bind(paths.ctl_socket()).unwrap();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                use std::io::{BufRead, Write};
                let mut line = String::new();
                let _ = std::io::BufReader::new(&c).read_line(&mut line);
                let _ = writeln!(&c, r#"{{"ok":true,"version":"t","uptime_s":1,"width":1,"height":1,"scale":1.0,"refresh_hz":60.0,"gpu":"","fps":0,"workspace":1,"clients":0,"windows":[]}}"#);
            }
        });
    }

    #[test]
    fn a_desktop_needs_the_display_and_never_opens_it() {
        let dir = std::env::temp_dir().join(format!("twl-sess-nodisp-{}", std::process::id()));
        let paths = Paths { native: false, guest: false, runtime: dir.clone(), state: dir.join("state") };
        let e = start(&paths, &Config::default(), "custom:sleep 1").unwrap_err();
        assert!(e.contains("display is not running"), "{e}");
        assert!(running(&paths).is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_session_starts_is_found_and_stops_with_its_children() {
        let dir = std::env::temp_dir().join(format!("twl-sess-test-{}", std::process::id()));
        let paths = Paths { native: false, guest: false, runtime: dir.clone(), state: dir.join("state") };
        fake_display(&paths);
        let st = start(&paths, &Config::default(), "custom:sh -c 'sleep 30 & wait'").unwrap();
        assert!(running(&paths).is_some());
        assert!(start(&paths, &Config::default(), "custom:sleep 1").unwrap_err().contains("already running"));
        assert_eq!(read_state(&paths).unwrap(), st);
        let r = stop(&paths, false, &mut |_| {}).expect("a session was running");
        assert!(r.killed.is_empty(), "{r:?}");
        assert!(running(&paths).is_none());
        assert!(stop(&paths, false, &mut |_| {}).is_none(), "nothing left to stop");
        std::fs::remove_dir_all(dir).ok();
    }
}

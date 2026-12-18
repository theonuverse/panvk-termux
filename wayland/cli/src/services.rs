//! What a guest's Plasma session needs around it (plan 9.1 and 9.2): the real system D-Bus, the real PipeWire services, and Plasma's
//! default settings. Nothing here is faked: a service that cannot run in the guest (logind, NetworkManager, udisks2) stays absent.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};

/// The system bus socket, as `dbus-daemon --system` makes it.
const SYSTEM_BUS: &str = "/run/dbus/system_bus_socket";

fn connectable(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

/// Starts `dbus-daemon --system --fork` when none answers (plan 9.1). The guest has no init, so `/run/dbus` is made here.
/// Returns a note when it could not be started: Plasma then runs with a noisier log, which is no reason to stop.
pub fn ensure_system_bus() -> Option<String> {
    if connectable(Path::new(SYSTEM_BUS)) {
        return None;
    }
    if let Err(e) = std::fs::create_dir_all("/run/dbus") {
        return Some(format!("system D-Bus not started: cannot create /run/dbus: {e}"));
    }
    // a stale socket and pid file from a guest that was killed would make the daemon refuse to start
    let _ = std::fs::remove_file(SYSTEM_BUS);
    let _ = std::fs::remove_file("/run/dbus/pid");
    match Command::new("dbus-daemon").args(["--system", "--fork"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if s.success() => None,
        Ok(s) => Some(format!("system D-Bus not started: dbus-daemon exited with {s}")),
        Err(e) => Some(format!("system D-Bus not started: {e}")),
    }
}

/// A shell prelude that starts PipeWire, WirePlumber and pipewire-pulse in the session's own process group, so `pave stop` takes them
/// down with it (plan 9.1; there is no systemd user manager). A program is left out when it is not installed, or when its socket
/// answers already (the user started it). Audio has no output device in proot (plan §15 R-8): the services run, the sink list is empty.
pub fn pipewire_prelude(run: &Path, installed: impl Fn(&str) -> bool) -> String {
    let mut s = String::new();
    if installed("pipewire") && !connectable(&run.join("pipewire-0")) {
        s.push_str("pipewire & ");
        if installed("wireplumber") {
            s.push_str("wireplumber & ");
        }
    }
    if installed("pipewire-pulse") && !connectable(&run.join("pulse/native")) {
        s.push_str("pipewire-pulse & ");
    }
    s
}

/// The default settings of plan 9.2: (file under `~/.config`, contents). Written only where the file does not exist, so the owner's
/// own choices are never touched.
pub const PLASMA_DEFAULTS: &[(&str, &str)] = &[
    // no logind means no locking; Android locks the phone anyway
    ("kscreenlockerrc", "[Daemon]\nAutolock=false\nLockOnResume=false\n"),
    // there is no systemd: avoids the probe delay
    ("startplasmarc", "[General]\nsystemdBoot=false\n"),
    // indexing under proot costs a lot of syscalls
    ("baloofilerc", "[Basic Settings]\nIndexing-Enabled=false\n"),
    // fewer GPU passes on a mobile GPU
    ("kwinrc", "[Compositing]\nLatencyPolicy=Low\n\n[Plugins]\nblurEnabled=false\ncontrastEnabled=false\n"),
    ("kdeglobals", "[KDE]\nAnimationDurationFactor=0.5\n"),
];

/// Writes the defaults that are missing into `config_dir`; returns the file names it wrote.
pub fn write_plasma_defaults(config_dir: &Path) -> std::io::Result<Vec<&'static str>> {
    std::fs::create_dir_all(config_dir)?;
    let mut written = vec![];
    for (name, body) in PLASMA_DEFAULTS {
        let path = config_dir.join(name);
        // create_new: never overwrite, even when the file appears between a check and the write
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, body.as_bytes())?;
                written.push(*name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(written)
}

/// `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn config_home() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(Into::into)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("pave-svc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn defaults_are_written_once_and_never_over_the_owners_files() {
        let d = tmp("cfg");
        std::fs::write(d.join("kwinrc"), "[Mine]\nx=1\n").unwrap();
        let w = write_plasma_defaults(&d).unwrap();
        assert_eq!(w.len(), PLASMA_DEFAULTS.len() - 1);
        assert!(!w.contains(&"kwinrc"));
        assert_eq!(std::fs::read_to_string(d.join("kwinrc")).unwrap(), "[Mine]\nx=1\n");
        assert!(std::fs::read_to_string(d.join("kscreenlockerrc")).unwrap().contains("Autolock=false"));
        assert!(write_plasma_defaults(&d).unwrap().is_empty(), "second start writes nothing");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn pipewire_starts_what_is_installed_and_not_yet_running() {
        let d = tmp("pw");
        assert_eq!(pipewire_prelude(&d, |_| true), "pipewire & wireplumber & pipewire-pulse & ");
        assert_eq!(pipewire_prelude(&d, |_| false), "");
        assert_eq!(pipewire_prelude(&d, |p| p == "pipewire-pulse"), "pipewire-pulse & ");
        let _sock = std::os::unix::net::UnixListener::bind(d.join("pipewire-0")).unwrap();
        assert_eq!(pipewire_prelude(&d, |_| true), "pipewire-pulse & ", "a running PipeWire is left alone");
        std::fs::remove_dir_all(d).ok();
    }
}

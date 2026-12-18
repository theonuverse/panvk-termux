//! The compositor is the Pave Android app. It is started and stopped with Termux's `am`, from Termux or from a distribution in it.

use crate::ctl::Status;
use crate::paths::{Paths, TERMUX_PREFIX};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ACTIVITY: &str = "com.termux.pave/.MainActivity";
const SERVICE: &str = "com.termux.pave/.CompositorService";

pub fn alive(paths: &Paths) -> bool {
    Status::fetch(&paths.ctl_socket()).running
}

/// What Android's runtime needs from the environment `proot-distro` gives a guest: without these `am` does nothing.
const ANDROID_PASS: &[&str] = &["ANDROID_ART_ROOT", "ANDROID_I18N_ROOT", "ANDROID_TZDATA_ROOT", "BOOTCLASSPATH", "DEX2OATBOOTCLASSPATH"];

/// An Android program run from a guest: with a clean environment, so that nothing of the glibc world reaches a bionic program.
pub fn android_command(program: &str) -> Command {
    let mut c = Command::new(program);
    c.env_clear()
        .env("PATH", format!("{TERMUX_PREFIX}/bin:/system/bin"))
        .env("PREFIX", TERMUX_PREFIX)
        .env("HOME", "/data/data/com.termux/files/home")
        .env("TMPDIR", format!("{TERMUX_PREFIX}/tmp"))
        .env("ANDROID_DATA", "/data")
        .env("ANDROID_ROOT", "/system");
    c.envs(ANDROID_PASS.iter().filter_map(|k| std::env::var_os(k).map(|v| (k, v))));
    c
}

fn am(paths: &Paths, verb: &str, args: &[&str]) -> bool {
    let mut c = if paths.guest { android_command(&format!("{TERMUX_PREFIX}/bin/am")) } else { Command::new("am") };
    c.arg(verb);
    if paths.guest {
        // proot reports uid 0: without this Android refuses the "current user"
        c.args(["--user", "0"]);
    }
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Brings the app to the front. In a guest `am` says nothing about success: `ensure` waits for the socket.
pub fn front(paths: &Paths) -> Result<(), String> {
    if !paths.starts_app() {
        return Err("only Termux can bring the app forward; open Pave by hand".into());
    }
    if am(paths, "start", &["-n", ACTIVITY]) { Ok(()) } else { Err("could not start com.termux.pave (is the Pave app installed?)".into()) }
}

/// Waits until the compositor answers on its control socket; `tick` gets the time waited, about every 50 ms. False on timeout.
pub fn wait_alive(paths: &Paths, timeout: Duration, tick: &mut dyn FnMut(Duration)) -> bool {
    let t0 = Instant::now();
    loop {
        if alive(paths) {
            return true;
        }
        if t0.elapsed() >= timeout {
            return false;
        }
        tick(t0.elapsed());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Starts the display (the Pave app) when it is not running, and waits for its control socket. This is only for an explicit request:
/// opening `pave`, asking for the status or flipping a setting never calls it. Android starts the app only while Termux or Pave is in
/// front, so a launch that did not work is reported after `timeout`, in words, not left to hang.
pub fn start_display(paths: &Paths, timeout: Duration, tick: &mut dyn FnMut(Duration)) -> Result<(), String> {
    if alive(paths) {
        return Ok(());
    }
    if !paths.starts_app() {
        return Err(format!("no display at {}: open the Pave app", paths.runtime.display()));
    }
    front(paths)?;
    if wait_alive(paths, timeout, tick) { Ok(()) } else { Err(crate::ui::display_hint(paths)) }
}

/// How the display was stopped.
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped {
    NotRunning,
    /// through the control socket (`quit`): no JVM start
    Socket,
    /// through Termux's `am`, because the socket did not answer
    Am,
}

/// Stops the display app. `quit` on the control socket does it without starting Android's `am` tool (about a second); when the socket
/// does not answer, `am` is the fallback. Returns when the sockets are gone, so the next start finds nothing left behind.
pub fn stop(paths: &Paths) -> Result<Stopped, String> {
    if !alive(paths) {
        return Ok(Stopped::NotRunning);
    }
    let via = if crate::ctl::request(&paths.ctl_socket(), &serde_json::json!({"cmd": "quit"})).is_ok_and(|r| r["ok"] == true) {
        Stopped::Socket
    } else {
        if !paths.starts_app() {
            return Err("only Termux can stop the app".into());
        }
        if !am(paths, "startservice", &["-n", SERVICE, "-a", "com.termux.pave.STOP"]) {
            return Err("could not send Stop to the app".into());
        }
        Stopped::Am
    };
    let t0 = Instant::now();
    while alive(paths) || paths.wayland_socket().exists() {
        if t0.elapsed() > Duration::from_secs(5) {
            return Err("the app did not stop: use the Stop button of its notification".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(via)
}

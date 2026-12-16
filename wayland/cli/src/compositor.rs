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

/// Makes sure the compositor runs: starts the app when needed and waits for its control socket.
pub fn ensure(paths: &Paths, timeout: Duration) -> Result<(), String> {
    if alive(paths) {
        return Ok(());
    }
    if !paths.starts_app() {
        return Err(format!("no compositor at {}: open the Pave app", paths.runtime.display()));
    }
    front(paths)?;
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        if alive(paths) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("the Pave app did not come up (Android starts it only while Termux or Pave is in front): open it by hand".into())
}

/// Stops the compositor (the notification's Stop button does the same).
pub fn stop(paths: &Paths) -> Result<(), String> {
    if !paths.starts_app() {
        return Err("only Termux can stop the app".into());
    }
    if !am(paths, "startservice", &["-n", SERVICE, "-a", "com.termux.pave.STOP"]) {
        return Err("could not send Stop to the app".into());
    }
    if paths.guest {
        let t0 = Instant::now();
        while alive(paths) {
            if t0.elapsed() > Duration::from_secs(5) {
                return Err("the app did not stop: use the Stop button of its notification".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

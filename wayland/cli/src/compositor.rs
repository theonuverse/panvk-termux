//! The compositor is the Termux:Wayland Android app. From Termux it can be started and stopped with `am`; from a guest it cannot (a guest cannot
//! start Android apps), so there it is only looked for.

use crate::ctl::Status;
use crate::paths::Paths;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ACTIVITY: &str = "com.termux.wayland/.MainActivity";
const SERVICE: &str = "com.termux.wayland/.CompositorService";

pub fn alive(paths: &Paths) -> bool {
    Status::fetch(&paths.ctl_socket()).running
}

fn am(args: &[&str]) -> bool {
    Command::new("am").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Brings the app to the front (native only).
pub fn front(paths: &Paths) -> Result<(), String> {
    if !paths.native {
        return Err("only Termux itself can bring the app forward; open Termux:Wayland by hand".into());
    }
    if am(&["start", "-n", ACTIVITY]) { Ok(()) } else { Err("could not start com.termux.wayland (is the Termux:Wayland app installed?)".into()) }
}

/// Makes sure the compositor runs: starts the app when needed (native) and waits for its control socket.
pub fn ensure(paths: &Paths, timeout: Duration) -> Result<(), String> {
    if alive(paths) {
        return Ok(());
    }
    if !paths.native {
        return Err(format!("no compositor at {}: open the Termux:Wayland app (a guest cannot start it)", paths.runtime.display()));
    }
    front(paths)?;
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        if alive(paths) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("the Termux:Wayland app started but its control socket did not appear".into())
}

/// Stops the compositor (the notification's Stop button does the same).
pub fn stop(paths: &Paths) -> Result<(), String> {
    if !paths.native {
        return Err("only Termux itself can stop the app".into());
    }
    if am(&["startservice", "-n", SERVICE, "-a", "com.termux.wayland.STOP"]) { Ok(()) } else { Err("could not send Stop to the app".into()) }
}

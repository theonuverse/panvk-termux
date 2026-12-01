//! `termux-wayland doctor`: what works, what is missing, and what to do about it.

use crate::compositor;
use crate::config::Config;
use crate::env::{helper_dirs, rootless_display};
use crate::paths::Paths;
use crate::session::{installed, which, DESKTOPS};

pub struct Check {
    pub ok: bool,
    /// a failed optional check is only a warning
    pub optional: bool,
    pub what: String,
    pub detail: String,
}

fn c(ok: bool, optional: bool, what: &str, detail: impl Into<String>) -> Check {
    Check { ok, optional, what: what.into(), detail: detail.into() }
}

pub fn run(paths: &Paths, cfg: &Config) -> Vec<Check> {
    let mut v = vec![];
    v.push(c(true, true, "environment", if paths.native { "Termux (native)".to_string() } else { format!("guest or plain Linux, runtime dir {}", paths.runtime.display()) }));
    let up = compositor::alive(paths);
    v.push(c(up, false, "compositor", if up { "running".to_string() } else if paths.native { "not running: `termux-wayland start` (or open the Termux:Wayland app)".to_string() } else { format!("not found at {}: open the Termux:Wayland app and make sure its runtime directory is visible here", paths.runtime.display()) }));
    v.push(c(paths.wayland_socket().exists(), false, "wayland socket", paths.wayland_socket().display().to_string()));
    let helper = helper_dirs();
    let shim = helper.iter().map(|d| d.join("libtwl-drm.so")).find(|p| p.exists());
    v.push(c(shim.is_some() || !cfg.gpu, !cfg.gpu, "GPU render-node shim", shim.map(|p| p.display().to_string()).unwrap_or_else(|| "not installed: programs fall back to software OpenGL (see the installer)".into())));
    let wl_icd = std::env::var("PREFIX").ok().map(|p| std::path::Path::new(&p).join("share/vulkan/wl_icd.json")).filter(|p| p.exists());
    let icd = helper.iter().map(|d| d.join("icd.json")).find(|p| p.exists()).or(wl_icd);
    v.push(c(icd.is_some() || !cfg.gpu, !cfg.gpu, "Wayland GPU driver", icd.map(|p| p.display().to_string()).unwrap_or_else(|| "its Vulkan manifest (icd.json / wl_icd.json) is not installed: programs cannot use the GPU on Wayland (see the installer)".into())));
    let vk = which("vulkaninfo").is_some();
    v.push(c(vk, true, "vulkaninfo", if vk { "found (run `vulkaninfo --summary` to see the GPU)" } else { "not installed (optional, for checking the driver)" }));
    v.push(c(true, true, "X11 fallback", match rootless_display(paths) { Some(d) => format!("rootless Xwayland running as {d}"), None => "not running (start it with an X program; needs the xwayland package)".into() }));
    v.push(c(which("Xwayland").is_some(), true, "Xwayland", if which("Xwayland").is_some() { "installed" } else { "not installed: X11-only programs cannot run" }));
    let sessions = installed();
    v.push(c(!sessions.is_empty(), true, "desktop sessions", if sessions.is_empty() { format!("none installed (e.g. {})", DESKTOPS[0].install_hint) } else { sessions.iter().map(|d| d.name).collect::<Vec<_>>().join(", ") }));
    v.push(c(true, true, "config", format!("{} (session {}, autostart {}, gpu {})", Config::path().display(), cfg.session, if cfg.autostart { "on" } else { "off" }, if cfg.gpu { "on" } else { "off" })));
    v
}

/// Prints the report; returns true when nothing required is missing.
pub fn print(checks: &[Check]) -> bool {
    let mut all = true;
    for k in checks {
        let mark = if k.ok { "ok  " } else if k.optional { "warn" } else { "FAIL" };
        all &= k.ok || k.optional;
        println!("  {mark}  {:<22} {}", k.what, k.detail);
    }
    all
}

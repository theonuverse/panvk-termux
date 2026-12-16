//! `pave doctor`: what works, what is missing, and what to do about it.

use crate::compositor;
use crate::config::Config;
use crate::env::{guest_env, guest_runtime_dir, helper_dirs, rootless_display, ClientEnv};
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
    if paths.guest {
        return guest(paths, cfg);
    }
    let mut v = vec![];
    v.push(c(true, true, "environment", if paths.native { "Termux (native)".to_string() } else { format!("not Termux, runtime dir {}", paths.runtime.display()) }));
    let up = compositor::alive(paths);
    v.push(c(up, false, "compositor", if up { "running".to_string() } else if paths.native { "not running: `pave start` (or open the Pave app)".to_string() } else { format!("not found at {}: open the Pave app and make sure its runtime directory is visible here", paths.runtime.display()) }));
    v.push(c(paths.wayland_socket().exists(), false, "wayland socket", paths.wayland_socket().display().to_string()));
    let helper = helper_dirs();
    let shim = helper.iter().map(|d| d.join("libtwl-drm.so")).find(|p| p.exists());
    v.push(c(shim.is_some() || !cfg.gpu, !cfg.gpu, "GPU render-node shim", shim.map(|p| p.display().to_string()).unwrap_or_else(|| "not installed: browsers and Electron apps get no zero-copy GPU path (see the installer)".into())));
    let icd = helper.iter().map(|d| d.join("icd.json")).find(|p| p.exists()).or_else(|| std::env::var("PREFIX").ok().and_then(|p| crate::env::termux_icd(std::path::Path::new(&p))));
    v.push(c(icd.is_some() || !cfg.gpu, !cfg.gpu, "Wayland GPU driver", icd.map(|p| p.display().to_string()).unwrap_or_else(|| "its Vulkan manifest is not installed (pkg install the zenithblue-vulkan-icd-panfrost .deb): programs cannot use the GPU on Wayland (see the installer)".into())));
    let vk = which("vulkaninfo").is_some();
    v.push(c(vk, true, "vulkaninfo", if vk { "found (run `vulkaninfo --summary` to see the GPU)" } else { "not installed (optional, for checking the driver)" }));
    v.push(c(true, true, "X11 fallback", match rootless_display(paths) { Some(d) => format!("rootless Xwayland running as {d}"), None => "not running (start it with an X program; needs the xwayland package)".into() }));
    v.push(c(which("Xwayland").is_some(), true, "Xwayland", if which("Xwayland").is_some() { "installed" } else { "not installed: X11-only programs cannot run" }));
    let sessions = installed();
    v.push(c(!sessions.is_empty(), true, "desktop sessions", if sessions.is_empty() { format!("none installed (e.g. {})", DESKTOPS[0].install_hint) } else { sessions.iter().map(|d| d.name).collect::<Vec<_>>().join(", ") }));
    v.push(c(true, true, "config", format!("{} (session {}, autostart {}, gpu {})", Config::path().display(), cfg.session, if cfg.autostart { "on" } else { "off" }, if cfg.gpu { "on" } else { "off" })));
    v
}

/// `dma_heap_allocation_data` and `DMA_HEAP_IOCTL_ALLOC` of the kernel's `dma-heap.h`.
#[repr(C)]
struct HeapAlloc {
    len: u64,
    fd: u32,
    fd_flags: u32,
    heap_flags: u64,
}
const DMA_HEAP_IOCTL_ALLOC: u32 = 0xC018_4800;

fn heap_allocates() -> std::io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let heap = std::fs::File::open("/dev/dma_heap/system")?;
    let mut a = HeapAlloc { len: 4096, fd: 0, fd_flags: (libc::O_RDWR | libc::O_CLOEXEC) as u32, heap_flags: 0 };
    if unsafe { libc::ioctl(heap.as_raw_fd(), DMA_HEAP_IOCTL_ALLOC as _, &mut a) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    drop(unsafe { OwnedFd::from_raw_fd(a.fd as i32) });
    Ok(())
}

/// What a program prints when run with the session's environment; None when it is not installed.
fn printed(env: &ClientEnv, program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(program);
    env.apply(&mut cmd);
    let out = cmd.args(args).stdin(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The same, only when the program succeeded.
fn output(env: &ClientEnv, program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(program);
    env.apply(&mut cmd);
    let out = cmd.args(args).stdin(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Whether the platform's part of `eglinfo -B` (up to the next platform) names zink on a Mali.
fn zink_on(text: &str, platform: &str) -> bool {
    text.lines().skip_while(|l| l.trim() != platform).skip(1)
        .take_while(|l| !l.ends_with(" platform:") || l.starts_with("Platform "))
        .any(|l| l.contains("renderer: zink Vulkan") && l.contains("Mali"))
}

/// The value of the first `name = value` line.
fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == name).map(|(_, v)| v.trim())
}

/// The checks of a distribution inside Termux (plan 7.10).
fn guest(paths: &Paths, cfg: &Config) -> Vec<Check> {
    use std::os::unix::fs::PermissionsExt;
    let env = guest_env(paths, cfg);
    let mut v = vec![];
    let mut check = |ok: bool, optional: bool, what: &str, good: String, fix: &str| v.push(c(ok, optional, what, if ok { good } else { fix.to_string() }));

    let mali = std::fs::OpenOptions::new().read(true).write(true).open("/dev/mali0").is_ok();
    check(mali, false, "/dev/mali0", "opens".into(), "cannot be opened: enter the guest with `proot-distro login`, not --isolated");
    check(heap_allocates().is_ok(), false, "dma-buf heap", "/dev/dma_heap/system allocates".into(), "/dev/dma_heap/system does not allocate: the phone's kernel or SELinux refuses it");
    let sockets = compositor::alive(paths) && std::os::unix::net::UnixStream::connect(paths.wayland_socket()).is_ok();
    check(sockets, false, "Pave sockets", format!("reachable in {}", paths.runtime.display()), "not reachable: `pave start --no-session`, or open the Pave app");

    let vk = output(&env, "vulkaninfo", &["--summary"]).unwrap_or_default();
    let device = field(&vk, "deviceName").unwrap_or("");
    check(env.get("VK_DRIVER_FILES").is_some() && device.contains("Mali"), false, "Vulkan driver", device.to_string(),
        "vulkaninfo finds no Mali: dnf install vulkan-tools and Pave's driver package");
    let api = field(&vk, "apiVersion").unwrap_or("");
    check(api.starts_with("1.4"), false, "Vulkan version", api.to_string(), "the driver does not report Vulkan 1.4: update Pave's driver package");
    // eglinfo fails as a whole when one platform cannot start (GBM and X11 here): its text is what counts
    let egl = printed(&env, "eglinfo", &["-B"]).unwrap_or_default();
    let zink = zink_on(&egl, "Wayland platform:") && zink_on(&egl, "Device platform:");
    check(zink, egl.is_empty(), "OpenGL (Zink)", "zink on PanVK, for programs and the software device".into(),
        if egl.is_empty() { "eglinfo is not installed: dnf install egl-utils" } else { "not zink on PanVK (see `eglinfo -B`): check MESA_LOADER_DRIVER_OVERRIDE, GALLIUM_DRIVER and the driver" });

    let kwin = output(&env, "rpm", &["-q", "kwin"]).unwrap_or_default();
    check(kwin.contains(".pave"), false, "KWin", kwin.clone(), "not Pave's rebuild (it cannot allocate buffers here): install the kwin packages of Pave's release");
    let driver = output(&env, "rpm", &["-q", "pave-mesa-vulkan-panvk"]);
    check(driver.is_some(), true, "driver package", driver.clone().unwrap_or_default(), "not installed from a package (a development build?): install pave-mesa-vulkan-panvk");
    check(env.get("TZ").is_some(), true, "time zone", env.get("TZ").unwrap_or("").to_string(), "Android's time zone cannot be read: set TZ yourself");
    let run = guest_runtime_dir();
    let mode = std::fs::metadata(&run).map(|m| m.permissions().mode() & 0o777).ok();
    check(mode == Some(0o700), false, "XDG_RUNTIME_DIR", format!("{} (0700)", run.display()), &format!("{} must exist with mode 0700: chmod 700 {}", run.display(), run.display()));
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

#[cfg(test)]
mod tests {
    use super::zink_on;

    #[test]
    fn each_platform_of_eglinfo_is_judged_by_its_own_lines() {
        let t = "Wayland platform:\nOpenGL core profile renderer: llvmpipe\nDevice platform:\nPlatform Device platform:\nOpenGL ES profile renderer: zink Vulkan 1.4(Mali-G1 (MESA_PANVK))\n";
        assert!(!zink_on(t, "Wayland platform:"));
        assert!(zink_on(t, "Device platform:"));
        assert!(!zink_on(t, "X11 platform:"));
    }
}

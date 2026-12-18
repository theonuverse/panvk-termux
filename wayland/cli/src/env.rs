//! The environment programs get: Wayland first, X11 as the fallback, the GPU path when the driver pieces are there. Distro independent: it
//! only looks for files and environment variables.

use crate::config::Config;
use crate::paths::Paths;
use std::path::{Path, PathBuf};

/// Variables to set and to remove for a client program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ClientEnv {
    pub set: Vec<(String, String)>,
    pub unset: Vec<String>,
}

/// Variables that change how every program starts (a library preloaded into it) or what OpenGL it uses: never put into a login shell.
/// (The Vulkan driver manifest is fine there: it is what makes vkmark and other Vulkan programs find the GPU out of the box.)
const GPU_VARS: &[&str] = &["LD_PRELOAD", "LD_LIBRARY_PATH", "TWL_DRM", "TWL_CPU_NAME", "TWL_GL_RENDERER", "LIBGL_ALWAYS_SOFTWARE", "MESA_LOADER_DRIVER_OVERRIDE", "GALLIUM_DRIVER", "PANVK_KBASE_DRI3"];

impl ClientEnv {
    /// The same environment without the GPU variables (for `pave env`, which shell profiles evaluate).
    pub fn without_gpu(mut self) -> ClientEnv {
        self.set.retain(|(k, _)| !GPU_VARS.contains(&k.as_str()));
        self.unset.retain(|k| !GPU_VARS.contains(&k.as_str()));
        self
    }

    fn put(&mut self, k: &str, v: impl Into<String>) {
        self.set.retain(|(a, _)| a != k);
        self.set.push((k.into(), v.into()));
    }
    #[allow(dead_code)]
    pub fn get(&self, k: &str) -> Option<&str> {
        self.set.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    pub fn apply(&self, cmd: &mut std::process::Command) {
        for k in &self.unset {
            cmd.env_remove(k);
        }
        for (k, v) in &self.set {
            cmd.env(k, v);
        }
    }
}

/// Where our GPU helper files are looked for (the render-node shim, the driver's ICD manifest).
pub fn helper_dirs() -> Vec<PathBuf> {
    let mut d: Vec<PathBuf> = vec![];
    if let Ok(x) = std::env::var("TWL_SHIM_DIR") {
        d.push(x.into());
    }
    if let Ok(p) = std::env::var("PREFIX") {
        d.push(Path::new(&p).join("lib/twl"));
    }
    d.push("/usr/local/lib/termux-wayland".into());
    if let Ok(h) = std::env::var("HOME") {
        d.push(Path::new(&h).join(".local/lib/termux-wayland"));
    }
    d
}

fn find_in(dirs: &[PathBuf], file: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(file)).find(|p| p.exists())
}

/// The X server the compositor's window manager manages (rootless Xwayland, display :8), when it is running.
pub fn rootless_display(paths: &Paths) -> Option<&'static str> {
    paths.runtime.join(".X11-unix/X8").exists().then_some(":8")
}

/// Programs that refuse zero-copy dma-bufs without a DRM render node: the same names the shim acts in (wayland/shim/drm.c).
fn needs_shim(program: &str) -> bool {
    const NAME_PARTS: &[&str] = &["chrom", "firefox", "plugin-container", "electron", "brave", "vivaldi", "opera", "msedge", "vesktop"];
    const NAMES: &[&str] = &["code", "code-oss", "codium", "discord", "slack", "obsidian", "element-desktop", "signal-desktop", "teams-for-linux", "spotify", "notion-app", "figma-linux", "postman", "insomnia"];
    let base = Path::new(program).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    NAME_PARTS.iter().any(|p| base.contains(p))
        || NAMES.contains(&base.as_str())
        || std::env::var("TWL_DRM_APPS").is_ok_and(|v| v.split(':').any(|a| a == base))
        || std::env::var_os("TWL_DRM_FORCE").is_some()
}

/// `program` is the one program being run, None for a session or a shell.
pub fn client_env(paths: &Paths, cfg: &Config, helper: &[PathBuf], program: Option<&str>) -> ClientEnv {
    if paths.guest {
        let mut e = guest_env(paths, cfg);
        toolkit_env(paths, &mut e);
        return e;
    }
    let mut e = ClientEnv::default();
    e.put("XDG_RUNTIME_DIR", paths.runtime.to_string_lossy());
    e.put("WAYLAND_DISPLAY", "wayland-0");
    toolkit_env(paths, &mut e);
    e.unset.push("MESA_VK_WSI_PRESENT_MODE".into());
    if cfg.gpu {
        // point the Vulkan loader at the installed driver, not at the software one that is listed beside it
        if let Some(icd) = find_in(helper, "icd.json").or_else(|| std::env::var("PREFIX").ok().and_then(|p| termux_icd(Path::new(&p)))) {
            e.put("VK_DRIVER_FILES", icd.display().to_string());
            e.put("VK_ICD_FILENAMES", icd.display().to_string());
            // OpenGL through Zink on PanVK (the driver uses dma-bufs by itself)
            e.put("LIBGL_ALWAYS_SOFTWARE", "1");
            e.put("MESA_LOADER_DRIVER_OVERRIDE", "zink");
            // a shell profile's old library path (an X11 setup) would shadow the Wayland driver's libraries
            e.unset.push("LD_LIBRARY_PATH".into());
        }
        // the render-node shim only for the programs that need it (see wayland/shim)
        if let Some(shim) = program.filter(|p| needs_shim(p)).and_then(|_| find_in(helper, "libtwl-drm.so")) {
            let preload = std::env::var("LD_PRELOAD").ok().filter(|v| !v.is_empty());
            e.put("TWL_DRM", "1");
            e.put("LD_PRELOAD", match preload { Some(p) => format!("{}:{p}", shim.display()), None => shim.display().to_string() });
            // only our directory, for the shim's libgbm
            e.unset.retain(|k| k != "LD_LIBRARY_PATH");
            e.put("LD_LIBRARY_PATH", shim.parent().unwrap().to_string_lossy().into_owned());
            // hardware names the shim shows: the SoC in /proc/cpuinfo, the GPU as OpenGL's renderer
            if let Some(n) = crate::identity::cpu_name() {
                e.put("TWL_CPU_NAME", n);
            }
            let st = crate::ctl::Status::fetch(&paths.ctl_socket());
            if let Some(r) = crate::identity::gl_renderer(&st.gpu, &st.vulkan) {
                e.put("TWL_GL_RENDERER", r);
            }
        }
    }
    e
}

/// Wayland first, X11 only for programs that cannot do Wayland.
fn toolkit_env(paths: &Paths, e: &mut ClientEnv) {
    e.put("GDK_BACKEND", "wayland,x11");
    e.put("QT_QPA_PLATFORM", "wayland;xcb");
    e.put("SDL_VIDEODRIVER", "wayland,x11");
    e.put("CLUTTER_BACKEND", "wayland");
    e.put("MOZ_ENABLE_WAYLAND", "1");
    e.put("ELECTRON_OZONE_PLATFORM_HINT", "auto");
    e.put("XDG_SESSION_TYPE", "wayland");
    // the soft keyboard: GTK and Qt only talk to the compositor's text-input protocol when asked to; without this tapping a text field
    // would not bring the keyboard up
    e.put("GTK_IM_MODULE", "wayland");
    e.put("QT_IM_MODULE", "wayland");
    match rootless_display(paths) {
        Some(d) => e.put("DISPLAY", d),
        None => e.unset.push("DISPLAY".into()),
    }
}

/// Our driver's manifest in a guest: the package's, else a hand-installed development build's.
pub const GUEST_ICDS: &[&str] = &["/usr/share/vulkan/icd.d/pave_panvk.aarch64.json", "/etc/vulkan/icd.d/pave_dev_icd.json"];

/// The private runtime directory of a guest's session.
pub fn guest_runtime_dir() -> PathBuf {
    format!("/tmp/pave-runtime-{}", unsafe { libc::getuid() }).into()
}

/// Pave's socket as a guest names it: the short `/tmp` path when `/tmp` is Termux's (`--shared-tmp`).
fn guest_wayland_display(paths: &Paths) -> PathBuf {
    use std::os::unix::fs::MetadataExt;
    let real = paths.wayland_socket();
    let short = PathBuf::from("/tmp/wayland-0");
    match (std::fs::metadata(&short), std::fs::metadata(&real)) {
        (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()) => short,
        _ => real,
    }
}

/// The directory KWin's Xwayland sockets live in. Fedora's `tmpfiles.d/x11.conf` makes it (`D /tmp/.X11-unix 1777 root root`) at boot,
/// but the guest has no systemd and `/tmp` is Termux's, which Termux empties on start. KWin only accepts a sticky directory owned by
/// root or by the user (`checkSocketsDirectory()`), so the same rule, owned by us, is what a guest session can have (plan 9.4).
fn ensure_x11_socket_dir() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Path::new("/tmp/.X11-unix");
    if std::fs::create_dir(dir).is_ok() {
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o1777));
    }
}

/// What a guest's desktop session gets (plan §9.3): the real programs, told where the display and our driver are. No preloads.
pub fn guest_env(paths: &Paths, cfg: &Config) -> ClientEnv {
    use std::os::unix::fs::PermissionsExt;
    let mut e = ClientEnv::default();
    let run = guest_runtime_dir();
    if std::fs::create_dir_all(&run).is_ok() {
        let _ = std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700));
    }
    ensure_x11_socket_dir();
    e.put("XDG_RUNTIME_DIR", run.to_string_lossy());
    e.put("WAYLAND_DISPLAY", guest_wayland_display(paths).to_string_lossy());
    e.put("XDG_SESSION_TYPE", "wayland");
    if cfg.gpu {
        if let Some(icd) = GUEST_ICDS.iter().find(|p| Path::new(p).exists()) {
            e.put("VK_DRIVER_FILES", *icd);
            e.put("MESA_LOADER_DRIVER_OVERRIDE", "zink");
            // without this only the device platform is zink: Wayland programs get llvmpipe (measured with eglinfo, plan 9.3)
            e.put("GALLIUM_DRIVER", "zink");
        }
    }
    if let Some(tz) = android_timezone() {
        e.put("TZ", tz);
    }
    e
}

pub fn android_timezone() -> Option<String> {
    let out = crate::compositor::android_command("/system/bin/getprop").arg("persist.sys.timezone").output().ok()?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string()).filter(|s| !s.is_empty())
}

/// The Vulkan manifest of the Wayland-capable driver installed in the Termux prefix: the `zenithblue-vulkan-icd-panfrost` package
/// (one build for Wayland and X11), else the hand-installed Wayland build's own `wl_icd.json`.
pub fn termux_icd(prefix: &Path) -> Option<std::path::PathBuf> {
    let packaged = prefix.join("share/vulkan/icd.d/panfrost_icd.aarch64.json");
    let package_installed = prefix.join("share/doc/zenithblue-vulkan-icd-panfrost").is_dir();
    Some(packaged).filter(|p| package_installed && p.exists()).or_else(|| Some(prefix.join("share/vulkan/wl_icd.json")).filter(|p| p.exists()))
}

/// Chromium-family programs: Wayland flags, software rendering unless GPU for browsers is opted in (the GPU path stalls in about 1 run of 5).
pub fn browser_args(program: &str, cfg: &Config) -> Vec<String> {
    const BROWSERS: &[&str] = &["chromium", "chromium-browser", "chrome", "google-chrome", "brave", "vivaldi", "opera", "msedge", "code", "code-oss", "codium", "electron", "discord", "slack", "obsidian", "signal-desktop", "vesktop", "element-desktop"];
    let base = Path::new(program).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let is = BROWSERS.iter().any(|b| base == *b || base.starts_with(&format!("{b}-")));
    if !is {
        return vec![];
    }
    let mut a = vec!["--ozone-platform=wayland".to_string(), "--no-sandbox".into(), "--enable-wayland-ime".into()];
    let gpu_browsers = cfg.gpu && std::env::var("TWL_BROWSER_GPU").map(|v| v == "1").unwrap_or(false);
    if !gpu_browsers {
        a.push("--disable-gpu".into());
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packaged_driver_wins_over_a_hand_installed_one() {
        let p = std::env::temp_dir().join(format!("twl-icd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("share/vulkan/icd.d")).unwrap();
        assert_eq!(termux_icd(&p), None);
        std::fs::write(p.join("share/vulkan/icd.d/panfrost_icd.aarch64.json"), "{}").unwrap();
        std::fs::write(p.join("share/vulkan/wl_icd.json"), "{}").unwrap();
        assert!(termux_icd(&p).unwrap().ends_with("wl_icd.json"), "a manifest not owned by the package may point at an X11-only build");
        std::fs::create_dir_all(p.join("share/doc/zenithblue-vulkan-icd-panfrost")).unwrap();
        assert!(termux_icd(&p).unwrap().ends_with("panfrost_icd.aarch64.json"));
        std::fs::remove_dir_all(&p).unwrap();
    }

    fn paths() -> Paths {
        Paths { native: false, guest: false, runtime: "/nonexistent-rt".into(), state: "/s".into() }
    }

    #[test]
    fn wayland_first_x11_fallback() {
        let e = client_env(&paths(), &Config::default(), &[], None);
        assert_eq!(e.get("WAYLAND_DISPLAY"), Some("wayland-0"));
        assert_eq!(e.get("GDK_BACKEND"), Some("wayland,x11"));
        assert_eq!(e.get("QT_QPA_PLATFORM"), Some("wayland;xcb"));
        assert_eq!(e.get("GTK_IM_MODULE"), Some("wayland"), "the soft keyboard follows text fields");
        assert!(e.unset.contains(&"DISPLAY".to_string()), "no X server running: DISPLAY is removed");
    }

    fn helpers(tag: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("twl-env-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), b"{}").unwrap();
        }
        dir
    }

    #[test]
    fn the_gpu_environment_needs_the_driver_not_the_shim() {
        let dir = helpers("driver", &["icd.json"]);
        let on = client_env(&paths(), &Config::default(), &[dir.clone()], None);
        assert_eq!(on.get("MESA_LOADER_DRIVER_OVERRIDE"), Some("zink"));
        assert_eq!(on.get("PANVK_KBASE_DRI3"), None, "the driver's default (patch 0189)");
        assert!(on.get("VK_DRIVER_FILES").unwrap().ends_with("icd.json"));
        assert!(on.unset.contains(&"LD_LIBRARY_PATH".to_string()));
        let mut cfg = Config::default();
        cfg.gpu = false;
        assert_eq!(client_env(&paths(), &cfg, &[dir.clone()], None).get("MESA_LOADER_DRIVER_OVERRIDE"), None);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn only_programs_that_need_the_render_node_get_the_shim() {
        let dir = helpers("shim", &["icd.json", "libtwl-drm.so"]);
        let env = |p| client_env(&paths(), &Config::default(), &[dir.clone()], p);
        for p in [None, Some("foot"), Some("/usr/bin/vkmark"), Some("codeblocks")] {
            assert_eq!(env(p).get("LD_PRELOAD"), None, "{p:?}");
        }
        for p in ["chromium-browser", "/usr/bin/firefox", "code-oss"] {
            let e = env(Some(p));
            assert!(e.get("LD_PRELOAD").unwrap().contains("libtwl-drm.so"), "{p}");
            assert!(e.get("LD_LIBRARY_PATH").is_some() && !e.unset.contains(&"LD_LIBRARY_PATH".to_string()), "{p}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_shell_environment_never_preloads_a_library() {
        let dir = helpers("safe", &["icd.json", "libtwl-drm.so"]);
        let full = client_env(&paths(), &Config::default(), &[dir.clone()], Some("firefox"));
        assert!(full.get("LD_PRELOAD").is_some());
        let safe = full.without_gpu();
        assert!(safe.get("LD_PRELOAD").is_none() && safe.get("LD_LIBRARY_PATH").is_none() && safe.get("TWL_DRM").is_none(), "a login shell does not");
        assert_eq!(safe.get("WAYLAND_DISPLAY"), Some("wayland-0"), "the Wayland basics stay");
        assert!(safe.get("VK_DRIVER_FILES").is_some(), "Vulkan programs find the driver from any shell");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_guest_gets_its_own_runtime_dir_and_nothing_preloaded() {
        let p = Paths { native: false, guest: true, runtime: "/nonexistent-rt".into(), state: "/s".into() };
        let e = client_env(&p, &Config::default(), &[], Some("firefox"));
        assert_eq!(e.get("WAYLAND_DISPLAY"), Some("/nonexistent-rt/wayland-0"), "an absolute path: the runtime dir is another");
        assert!(e.get("XDG_RUNTIME_DIR").unwrap().starts_with("/tmp/pave-runtime-"));
        assert!(e.set.iter().all(|(k, _)| k != "LD_PRELOAD" && !k.starts_with("TWL_")), "{e:?}");
    }

    #[test]
    fn browsers_get_wayland_flags_and_software_rendering() {
        let cfg = Config::default();
        let a = browser_args("/usr/bin/chromium", &cfg);
        assert!(a.contains(&"--ozone-platform=wayland".to_string()) && a.contains(&"--disable-gpu".to_string()));
        assert!(browser_args("code", &cfg).contains(&"--no-sandbox".to_string()));
        assert!(browser_args("foot", &cfg).is_empty());
    }
}

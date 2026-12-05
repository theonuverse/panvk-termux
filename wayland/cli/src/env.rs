//! The environment programs get: Wayland first, X11 as the fallback, the GPU path when the driver pieces are there. Distro independent: nothing
//! here names a distribution; it only looks for files and environment variables.

use crate::config::Config;
use crate::paths::Paths;
use std::path::{Path, PathBuf};

/// Variables to set and to remove for a client program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ClientEnv {
    pub set: Vec<(String, String)>,
    pub unset: Vec<String>,
}

/// Variables that change how every program starts (a library preloaded into it) or what GL/Vulkan it uses: never put into a login shell.
const GPU_VARS: &[&str] = &["KWIN_RENDER_NODES", "TWL_DRM_APPS", "LD_PRELOAD", "LD_LIBRARY_PATH", "TWL_DRM", "TWL_CPU_NAME", "TWL_GL_RENDERER", "LIBGL_ALWAYS_SOFTWARE", "MESA_LOADER_DRIVER_OVERRIDE", "PANVK_KBASE_DRI3", "VK_DRIVER_FILES", "VK_ICD_FILENAMES"];

impl ClientEnv {
    /// The same environment without the GPU variables (for `termux-wayland env`, which shell profiles evaluate).
    pub fn without_gpu(mut self) -> ClientEnv {
        self.set.retain(|(k, _)| !GPU_VARS.contains(&k.as_str()));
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

pub fn client_env(paths: &Paths, cfg: &Config, helper: &[PathBuf]) -> ClientEnv {
    let mut e = ClientEnv::default();
    e.put("XDG_RUNTIME_DIR", paths.runtime.to_string_lossy());
    e.put("WAYLAND_DISPLAY", "wayland-0");
    // Wayland first; X11 only for programs that cannot do Wayland
    e.put("GDK_BACKEND", "wayland,x11");
    e.put("QT_QPA_PLATFORM", "wayland;xcb");
    e.put("SDL_VIDEODRIVER", "wayland,x11");
    e.put("CLUTTER_BACKEND", "wayland");
    e.put("MOZ_ENABLE_WAYLAND", "1");
    e.put("ELECTRON_OZONE_PLATFORM_HINT", "auto");
    e.put("XDG_SESSION_TYPE", "wayland");
    // glibc stats /etc/localtime again on every time formatting while TZ is unset; in a proot guest each of those is a trapped system call
    // (hundreds per click in a Plasma panel clock). An explicit TZ is read once.
    if !paths.native && std::env::var_os("TZ").is_none() && Path::new("/etc/localtime").exists() {
        e.put("TZ", ":/etc/localtime");
    }
    // hardware names: the shim shows this SoC name in /proc/cpuinfo (about dialogs); Mesa's renderer string is set in ~/.config/drirc.d
    if let Some(n) = crate::identity::cpu_name() {
        e.put("TWL_CPU_NAME", n);
    }
    let st = crate::ctl::Status::fetch(&paths.ctl_socket());
    if let Some(r) = crate::identity::gl_renderer(&st.gpu, &st.vulkan) {
        e.put("TWL_GL_RENDERER", r);
    }
    // the soft keyboard: GTK and Qt only talk to the compositor's text-input protocol when asked to; without this tapping a text field
    // would not bring the keyboard up
    e.put("GTK_IM_MODULE", "wayland");
    e.put("QT_IM_MODULE", "wayland");
    match rootless_display(paths) {
        Some(d) => e.put("DISPLAY", d),
        None => e.unset.push("DISPLAY".into()),
    }
    e.unset.push("MESA_VK_WSI_PRESENT_MODE".into());
    if cfg.gpu {
        // OpenGL through Zink on PanVK and dma-buf zero copy need the render-node shim (see wayland/shim)
        if let Some(shim) = find_in(helper, "libtwl-drm.so") {
            let dir = shim.parent().unwrap().to_string_lossy().into_owned();
            let preload = std::env::var("LD_PRELOAD").ok().filter(|v| !v.is_empty());
            e.put("TWL_DRM", "1");
            // programs besides the browsers that need a render node: KWin's nested Wayland backend (Plasma) opens it, allocates its buffers
            // through GBM and creates an EGL display on it (the shim maps that to Mesa's surfaceless platform)
            if std::env::var("TWL_DRM_APPS").map(|v| v.is_empty()).unwrap_or(true) {
                e.put("TWL_DRM_APPS", "kwin_wayland:kwin_wayland_wrapper");
            }
            // KWin finds render nodes through udev, which sees none here: name the (shim faked) node, the compositor offers it as its device
            e.put("KWIN_RENDER_NODES", "/dev/dri/renderD128");
            e.put("LD_PRELOAD", match preload { Some(p) => format!("{}:{p}", shim.display()), None => shim.display().to_string() });
            // only our directory: a shell profile's old library path (an X11 setup) would shadow the Wayland driver's libraries
            e.put("LD_LIBRARY_PATH", dir);
            e.put("LIBGL_ALWAYS_SOFTWARE", "1");
            e.put("MESA_LOADER_DRIVER_OVERRIDE", "zink");
            e.put("PANVK_KBASE_DRI3", "1");
        }
        // a guest has no system ICD manifest for our driver: point the Vulkan loader at the one we installed
        if let Some(icd) = find_in(helper, "icd.json").or_else(|| std::env::var("PREFIX").ok().and_then(|p| termux_icd(Path::new(&p)))) {
            e.put("VK_DRIVER_FILES", icd.display().to_string());
            e.put("VK_ICD_FILENAMES", icd.display().to_string());
        }
    }
    e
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
        Paths { native: false, runtime: "/nonexistent-rt".into(), state: "/s".into() }
    }

    #[test]
    fn wayland_first_x11_fallback() {
        let e = client_env(&paths(), &Config::default(), &[]);
        assert_eq!(e.get("WAYLAND_DISPLAY"), Some("wayland-0"));
        assert_eq!(e.get("GDK_BACKEND"), Some("wayland,x11"));
        assert_eq!(e.get("QT_QPA_PLATFORM"), Some("wayland;xcb"));
        assert_eq!(e.get("GTK_IM_MODULE"), Some("wayland"), "the soft keyboard follows text fields");
        assert!(e.unset.contains(&"DISPLAY".to_string()), "no X server running: DISPLAY is removed");
    }

    #[test]
    fn gpu_env_appears_only_with_the_shim_and_the_gpu_option() {
        let dir = std::env::temp_dir().join(format!("twl-env-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("libtwl-drm.so"), b"").unwrap();
        std::fs::write(dir.join("icd.json"), b"{}").unwrap();
        let helper = vec![dir.clone()];
        let on = client_env(&paths(), &Config::default(), &helper);
        assert_eq!(on.get("MESA_LOADER_DRIVER_OVERRIDE"), Some("zink"));
        assert!(on.get("TWL_DRM_APPS").unwrap().contains("kwin_wayland"), "Plasma's compositor gets the render node");
        assert_eq!(on.get("KWIN_RENDER_NODES"), Some("/dev/dri/renderD128"), "and is told to use it (udev finds none)");
        assert!(on.get("LD_PRELOAD").unwrap().ends_with("libtwl-drm.so") || on.get("LD_PRELOAD").unwrap().contains("libtwl-drm.so"));
        assert!(on.get("VK_DRIVER_FILES").unwrap().ends_with("icd.json"));
        let mut cfg = Config::default();
        cfg.gpu = false;
        let off = client_env(&paths(), &cfg, &helper);
        assert_eq!(off.get("MESA_LOADER_DRIVER_OVERRIDE"), None);
        assert_eq!(client_env(&paths(), &Config::default(), &[]).get("LD_PRELOAD"), None, "no shim, no preload");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_shell_environment_never_preloads_a_library() {
        let dir = std::env::temp_dir().join(format!("twl-env-safe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("libtwl-drm.so"), b"").unwrap();
        let full = client_env(&paths(), &Config::default(), &[dir.clone()]);
        assert!(full.get("LD_PRELOAD").is_some(), "programs get the preload");
        let safe = full.without_gpu();
        assert!(safe.get("LD_PRELOAD").is_none() && safe.get("LD_LIBRARY_PATH").is_none() && safe.get("TWL_DRM").is_none(), "a login shell does not");
        assert_eq!(safe.get("WAYLAND_DISPLAY"), Some("wayland-0"), "the Wayland basics stay");
        std::fs::remove_dir_all(dir).ok();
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

# The product: install once, `termux-wayland`, everything works (plan of 2026-12-01)

> 2026-12-05: proot guest support is paused (see ROADMAP.md). The guest parts of this plan are not current.

## The vision (the owner's words, short)
- Install **easily**, once: one command in Termux, then nothing to configure.
- Termux gets a command (`termux-wayland`, aliases like `startxfce`) and a **text UI** (like nvidia-smi / htop: what runs, GPU, fps, clients) where the few options live (desktop, autostart, ...).
- Open the Termux:Wayland app: the desktop is **already there**, GPU accelerated and smooth, touchpad or mouse, programs behave like on real Linux.
- Works with **Termux native (bionic)** and **proot-distro guests (glibc)**.

## What exists (this repo) and what is missing
| Piece | State |
|---|---|
| Compositor (Rust) + app (Kotlin/Compose), windows, input, clipboard, X11 rootless, XFCE panel | done, verified on the phone |
| `twl` shell scripts (start/stop/run/desktop/doctor) | done, a thin version of the command |
| Render-node shim (bionic + glibc builds), PanVK driver build scripts (bionic; glibc via the archive's Debian/Fedora scripts) | exist; glibc driver + guest flow not integrated |
| `termux-wayland` CLI with ratatui TUI, desktop table (xfce/plasma/lxqt/mate), proot `nokompat` trick, system-bus shims (UPower, logind, ...) | **in the archive** (`~/panvk-termux-archive/termux-wayland/cli`, `scripts/fedora`): port and adapt |
| One-command installer, release assets (APK, driver, shim, CLI) | missing |
| Autostart (opening the app starts the desktop) | missing: needs a way for the app to start things in Termux |
| Status/control channel from the compositor to Termux (clients, fps, scale, mode) | missing: today only logcat and debug broadcasts |
| Defaults that need no tuning (scale, touch mode, layout, session) | partly (auto scale + layout); touch default and session default to decide |
| GPU acceleration "for everything" | GL apps via Zink: yes. Browsers: software stable, GPU flaky; X11 apps: software only (DRI3 stall) |

## Compatibility strategy (decided 2026-12-01)
Termux packages are sometimes missing or modified, and many Termux graphical programs are X11 builds from `x11-repo`. The answer is two tiers, not rebuilding the world:
1. **Termux native (bionic):** XFCE panel + Wayland-capable apps (GTK3/4, foot, Qt with the wayland plugin, Chromium/Electron via ozone) + **X11-only apps as windows through the rootless Xwayland and the built-in X11 window manager** (works, verified with xeyes and xterm). Fastest, lightest, full GPU.
2. **glibc guest (proot-distro, Fedora first, Debian optional):** unmodified distro packages for everything Termux lacks: KDE Plasma (`kwin_wayland` runs nested as a client of our compositor; inside it kwin's own Xwayland serves X11 apps), GNOME apps, Firefox, Steam-style stacks. Needs the glibc driver + shim, the proot launch with `nokompat` (stock proot is far too slow in syscalls), and the compositor socket + `/dev/mali0` bound in.
Not planned: compiling KDE/Plasma for bionic (no `kwin_wayland` in Termux; hundreds of packages to maintain). We only build our own parts: driver, shim, compositor, CLI.
To check on the phone: which Termux Qt/GTK/Electron packages have a Wayland backend (decides what runs native vs through Xwayland), which guests exist.

## Architecture
1. **`termux-wayland` (Rust crate `wayland/cli`, built for bionic and glibc).** Subcommands: `start`, `stop`, `status`, `run <cmd>`, `desktop <name>`, `doctor`, `config`, `install-desktop`; no arguments = the TUI. Aliases installed as symlinks: `startxfce` (and `startplasma` when available). Ported from the archive CLI, using this repo's `twl*` scripts as the reference for env/GPU flags.
2. **Control socket in the compositor** (`$PREFIX/tmp/termux-wayland.ctl`, one JSON object per line): `status` (output size/scale/refresh, mode, window list with titles, client count, fps, frame times, GPU/driver name), `wm <cmd>`, `set <key> <value>`, `reload`. The TUI and CLI use it; the debug broadcasts stay for the test runner.
3. **One config file** `~/.config/termux-wayland/config` (key=value): `session=xfce|plasma|none`, `autostart=on|off`, `gpu=on`, `scale=auto`, `touch=trackpad|direct|auto`, `keep_screen_on=on`. The CLI writes it, the app (same uid) reads it at start and on `reload`. Defaults mean no setup: autostart on, session xfce, scale and layout automatic.
4. **Autostart.** Opening the app must start the session on the Termux side. First choice: the app calls Termux's `RUN_COMMAND` service (`com.termux.RUN_COMMAND`) to run `termux-wayland session-start`; this needs `allow-external-apps=true` in `~/.termux/termux.properties` (the installer sets it) and is to be tested (same-uid may make the permission automatic). Fallback: a small supervisor started from the shell profile / Termux:Boot that waits for the socket.
5. **Guests (glibc / proot-distro).** The guest gets the glibc `termux-wayland`, the glibc PanVK driver and glibc shim from the release (installer `--guest`), plus the archive's proot launch (binds `$PREFIX/tmp` as the runtime dir, `/dev/mali0`, `/dev/dma_heap`; `proot-nokompat.sh` because the stock proot's kompat mode makes syscalls very slow). Desktops inside the guest (Plasma, GNOME, ...) draw to the same compositor socket.
6. **Installer.** `curl -fsSL <release>/install.sh | sh` in Termux: enables `x11-repo`, installs packages (vulkan-loader-generic, xwayland, foot, xfce4 + panel, xterm...), downloads the release assets (checksummed), installs the driver and ICD manifest, the shim, the CLI and aliases, sets `allow-external-apps`, writes the default config, then opens the APK with the system installer (`termux-open`) and tells the user the one remaining step (enable key capture). `install.sh --guest` for a proot-distro guest.

## Progress (2026-12-01)
Done and verified on the phone: the control socket (`core/src/ctl.rs`, `status`/`wm` JSON), the `termux-wayland` command (`wayland/cli`: start, stop, status, run, doctor, config, sessions, env, TUI; bionic build for Termux and a static musl build for any distribution), the text UI (responsive, phone-sized; `s` starts the XFCE session and the desktop appears in the app), the shared config file (`~/.config/termux-wayland/config`, read by the CLI, the TUI and the app), first-run hint in the app.
Written, not yet enabled: autostart from the app (`TermuxBridge.kt` asks Termux's RunCommandService to run `termux-wayland autostart`). Termux accepts the call (same user id) but refuses to run it until `allow-external-apps=true` is set in `~/.termux/termux.properties`: that is a Termux security setting, so it needs the owner's explicit yes (the installer would set it).

## Findings from the first real use (2026-12-01)
- **GPU on Wayland needs three files the installer must put in place:** the *Wayland* build of the PanVK driver (`libvulkan_panfrost_wl.so`), its Vulkan manifest (`share/vulkan/wl_icd.json`, or `icd.json` in `$PREFIX/lib/twl`), and the render-node shim (`libtwl-drm.so`, `libgbm.so.1` in `$PREFIX/lib/twl`). Without them GL programs silently fall back to CPU. With them es2gears hands over dma-bufs (`dmabuf: true` in `termux-wayland status`). The text UI now marks each window GPU / cpu. GTK3 programs (XFCE panel, xfce4-terminal) draw with cairo on the CPU by toolkit design; the compositing and every GL/Vulkan client is on the GPU.
- **Touch** now moves and resizes windows (title bar, borders, and a GTK window's own header: `xdg_toplevel.move` with a finger down); windows that draw their own frame get no compositor border any more.
- **Wallpaper (fixed 2026-12-01):** xfdesktop's black layer was not a compositor drawing bug: libxfce4windowing matches the workspace group's monitors against *its own* `wl_output` object, and our group only announced the client's first one, so xfdesktop had no active workspace and painted black. The compositor now announces every `wl_output` the client holds; xfdesktop is started by the session and paints its own wallpaper. The compositor draws no wallpaper of its own.
- **Autostart works** once `allow-external-apps=true` is set in Termux (the owner enabled it).

## Steps (in this order; each ends with a device test and a commit)
1. **Spikes on the phone (half a day):** (a) `RUN_COMMAND` from the app into Termux works? (b) `termux-open apk` flow; (c) proot-distro guests available (which distro, Vulkan inside) and a glibc client reaching the socket; (d) PanVK glibc build present.
2. **Control socket** in the core + host tests; `Native`/app reads config; `status` JSON.
3. **CLI crate**: config, session manager (start/stop xfce via `twl-xfce` logic, rootless X, custom commands), doctor, `run`, `env`; then the **TUI**.
4. **Autostart** (RUN_COMMAND or supervisor) + defaults (touch mode, session) + the app's settings screen shows/edits the same config.
5. **Installer + release assets** (APK, driver bionic, shim, CLI) and a clean-phone install test (fresh Termux).
6. **Guest support** (glibc CLI, driver, shim, proot launch) + a guest desktop test.
7. **Smoothness/GPU for the long tail:** Chromium GPU stall, Firefox/Electron flags auto-applied by `termux-wayland run`, X11 GPU (DRI3 stall) or a clear fallback; measure frame times in the TUI.
8. **1 h soak, docs, release candidate** (see `docs/RELEASE-PLAN.md`).

## Decisions taken (change if wrong)
- Default session: **XFCE** (works today with the panel); Plasma only through a Fedora guest (no kwin_wayland in Termux). Other desktops as "experimental".
- Default input: **trackpad mode** in desktop sessions (visible pointer; a mouse works as a mouse; four-finger tap switches), direct touch for single-app use.
- Config lives in Termux's home (not only in Android preferences) so one place serves the CLI, the TUI and the app.
- The CLI is Rust (as in the archive; your rule: Rust > Kotlin > C, no Java).

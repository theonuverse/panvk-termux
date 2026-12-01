# Status and handoff (2026-12-01)

**Fedora 45 guest: same setup as native, done 2026-12-01 (see `docs/USER-GUIDE.md`, "A proot-distro guest").** `wayland/build.sh` now also builds `termux-wayland-glibc`; `scripts/pack-driver-source.sh` + `scripts/guest/build-driver.sh` compile the Wayland-capable PanVK driver for glibc inside the guest (about 25 minutes on the phone, Mesa 26.3.0-devel from the patched tree, `-j4` because the phone has little free RAM); `scripts/guest/install.sh` installs the CLI and shim into `/usr/local/{bin,lib/termux-wayland}`. In Termux, `termux-wayland config set session guest:fedora` starts the guest's XFCE through `proot-distro login fedora --shared-tmp -- termux-wayland run-session xfce`; inside the guest `termux-wayland doctor` is all ok and `termux-wayland run vkcube --wsi wayland` renders on the Mali-G1 Ultra as a zero-copy dma-buf at 120 fps. Bug found on the way and fixed at the root: the glibc shim crashed `dbus-daemon` (a library initialised before the shim, libselinux, called the hooked `fopen`/`opendir` before the shim's constructor had resolved the real functions); the hooks now resolve lazily, with a regression test in `scripts/test.sh` (`wayland/shim/test_early.c`). Still missing in the guest: Fedora's `xfdesktop` has no Wayland support (no wallpaper/icons); the owner's default session stays the native `xfce`. The first by-hand notes follow.

**Fedora 45 in proot-distro (first look, by hand).** The `fedora` guest on the phone is Fedora 45 aarch64 with XFCE 4.20 (panel, xfsettingsd, Thunar, xfce4-terminal, Mousepad, Xwayland, gtk-layer-shell, vulkan-tools, mesa-demos). Run inside it with `proot-distro login fedora --shared-tmp -- ...` and `XDG_RUNTIME_DIR=/data/data/com.termux/files/usr/tmp WAYLAND_DISPLAY=wayland-0 GDK_BACKEND=wayland` (the guest sees Termux's tmp, so the compositor socket is reachable as is). Verified: the guest's `xfce4-panel` (taskbar, pager, clock, "Super User") and `xfce4-terminal` run on our compositor; `vulkaninfo` in the guest reports the Mali-G1-Ultra MC12 (PanVK, `/usr/share/vulkan/icd.d/panvk_wl_icd.json` -> `/opt/twl-portable/libvulkan_panfrost.so`) when the **glibc** shim is preloaded (`wayland/out/shim/glibc/libtwl-drm.so`, copied to `~/twl-shim-glibc`; `~/twl-shim` is the bionic one and cannot be preloaded into glibc programs); `vkcube --wsi wayland` renders on the GPU in a window. Gap: **Fedora's `xfdesktop` is built without Wayland support** ("xfdesktop was not built with Wayland support"), so the guest session has no wallpaper or icons; Termux's own xfdesktop (Wayland capable) works. Options: rebuild xfdesktop 4.20.2 in the guest with `--enable-wayland` (needs the -devel packages and the source tarball), or run Termux's xfdesktop beside the guest panel. Not done: the CLI session type for guests, a guest desktop device case, `fuse` for the document portal (harmless warning).

**2026-12-01 evening, direction set by the owner: behave like real XFCE on a real Wayland desktop, nothing invented.** Removed: the compositor wallpaper, the app's right-click menu, the full / tiling modes, the Windowed toggle. Fixed at the root: xfdesktop's black background (workspace group must enter every `wl_output` of the client), touch input (focus, raise, popup-grab dismissal), pointer focus when a surface appears under a stationary pointer, output model = connector name (so the Desktop Settings dialog changes the wallpaper xfdesktop actually shows), maximized windows restore when dragged. The floating button now shows only the entries chosen in Settings (Keyboard, Touch/trackpad mode, Extra keys; Settings and Close are always there). Verified on the phone from a cold start: stock XFCE desktop, xfdesktop's own right-click menu, Desktop Settings changing the wallpaper live, panel menus by finger. Open: the device smoke runner needs `vkmark` in Termux (preflight), so the 38 device cases were not re-run after this change; run them after installing it. See `docs/XFCE-PARITY.md`.

Read this first in a new session. **`docs/RELEASE-PLAN.md` says how far the project is and what is left to a 1.0** (public release chosen on 2026-12-01); `docs/USER-GUIDE.md` is the user-facing doc. Details per feature: `docs/ROADMAP.md` (milestones M0-M9, with status notes), `wayland/README.md` (protocol matrix,
what each part does), `docs/LESSONS.md` (device facts, traps), `docs/EVALUATION.md` (the 2026-11-29 rating, written before M3-M7 work).

## Goal
A modern Wayland compositor for Termux (Android app `wayland/app`, Rust core `wayland/core`) so Linux programs render with the GPU (PanVK, zero-copy
dma-bufs) on the phone, usable as a desktop (XFCE panel, windows, input modes, clipboard, capture).

## The plan that was followed (steps 1-10 of the plan agreed on 2026-11-30)
| # | Step | State |
|---|---|---|
| 1 | M3a hardware keys + extra-keys bar | done; key capture verified with a real keyboard on 2026-12-01 (Super+T, Super+D, Alt+Tab reach `twl-keys`) |
| 2 | M3b virtual pointer / keyboard, pointer gestures, mouse back/forward | done (device case `virtual-input`) |
| 3 | M3c stylus as `zwp_tablet_manager_v2` (+ mouse fallback) | done (device case `stylus`, `adb input stylus`) |
| 4 | M5a clipboard: DnD, wlr/ext data-control, html/png bridge | done (device cases `dnd` and `clipboard-bridge` incl. png both ways) |
| 5 | M4b foreign-toplevel (wlr + ext list), ext-workspace, session-lock, window titles (font), tiling swap | done except `xdg-toplevel-drag` |
| 6 | M5b screencopy (wlr + ext_image_copy_capture), wlr-output-management | done (device case `screencopy`) |
| 6b | real XFCE panel session | done (`scripts/twl/twl-xfce`, case `xfce-panel-native`) |
| 7 | M7 Xwayland | **rootless works** (`twl desktop x11-rootless`, `docs/XWM.md`, case `xwayland-rootless`: xeyes as a window with title bar, focus, close); input, menus, clipboard and scale of X windows are not verified yet. Earlier spike notes: the accelerated (glamor/DRI3) stall is inside the X server (12 s gaps), not the compositor; software rootful works (`scripts/twl/twl-x11`, case `xwayland-xeyes`). Rootless + built-in X11 WM (x11rb) not started |
| 8 | GPU apps: Chromium GPU stall (~1 pass in 5), Firefox WebRender, Electron | not started |
| 9 | M8 product polish: settings UI, `twl` CLI (`doctor`, `desktop`), external display | settings UI done (`SettingsActivity`, Compose Material 3 Expressive, app icon from the archive); `twl` script done (`scripts/twl/twl`: start, stop, status, env, run, desktop, doctor; checked on the phone); external display not started |
| 10 | M9 release: explicit sync, wp_fifo/commit_timing, more dmabuf formats, damage tracking, CI, signed release | not started |

## Rating
See the table in `docs/RELEASE-PLAN.md` (it replaces the older per-axis estimates).

## Lessons from the first real use (2026-12-01)
- Termux clears its `tmp` directory (where the Wayland socket lives) when it starts: the compositor now re-binds its sockets when they are deleted (inotify), which fixed "only works if Termux was started first".
- Never overwrite a file in place that programs may have loaded (the shim): copy to `.new` and rename. `termux-wayland env` (evaluated by shell profiles, `/usr/etc/profile.d/termux-wayland.sh` on this phone) must not print LD_PRELOAD or GPU variables; `env --gpu` does.
- The test runner runs the app in a test mode (`settings put global twl_test_until <ms>`) that overlays safe config values and never writes the owner's config; the floating menu and wallpaper are off in it (pixel checks).
- Open: the GPU name in GTK's About dialog (Mesa/zink wording) cannot be changed without patching Termux's Mesa; a mouse drag of GTK windows works in tests but one user report is unreproduced.

## Open items (most useful first; the full plan is `docs/RELEASE-PLAN.md`)
1. Release engineering: CI and release workflows exist (`.github/workflows/`) but have never run (not pushed); the release one needs secrets `TWL_KEYSTORE_B64`, `TWL_KS_PASS`.
2. Verify in real use: an hour-long XFCE session, X menus (override-redirect) and clipboard X <-> Wayland, several X windows, X scale (X windows are 1 X pixel = 1 logical unit, drawn upscaled).
3. GPU apps: Chromium GPU stall (~1 in 5 runs), Firefox WebRender, Electron: not started. Software mode is the supported one.
4. Not done: `xdg-toplevel-drag`, window/dma-buf capture, Android-side DnD (`text/uri-list`), primary selection in data-control, external display, explicit sync, damage tracking (idle CPU is already 0.03 %).
5. Known quirks: the soft keyboard pops up on the first key typed into a terminal (text-input enabled) and can reorder the first keys; a session lock whose locker died stays locked (`session:unlock` WM command is the way out).
6. Verified so far on one phone only (Xiaomi 17T Pro, HyperOS, Android 16).

## How to work (tests, build, phone)
- Host: `scripts/test.sh` (full) or `--quick` (skips tests named `gpu_`; those need lavapipe). Runs Rust tests (~220), Kotlin logic tests (`app/test/`, pure Kotlin,
  no Android types), Android cross-check (must be warning free), shim, smoke-runner self tests, clippy (informational).
- Build the APK: `cd wayland && KEY=testkey.jks TWL_KS_PASS=<password> ./build.sh` (the password of Termux's public test key is in termux-app's `app/build.gradle`
  (also in `~/panvk-termux-archive/ref/termux-x11/lorie-app/build.gradle`); never commit it). Output `wayland/out/`.
- Phone: adb is Windows-side (see the memory `phone-test-workflow`); set `ADB`, `SMOKE_STAGE_WIN=C:\Users\<you>\x`, `SMOKE_STAGE_WSL=/mnt/c/Users/<you>/x`.
  `python3 wayland/smoke/run.py [--cases glob] [--experimental]` (full run ~25 min, 33+ cases green; see `smoke-out/` reports). Turn Do Not Disturb on for full runs
  (`adb shell cmd notification set_dnd priority`, off again afterwards): a notification banner fails pixel checks. Do not leave test clients running in Termux
  (kill `foot`) or the next case sees their exit. The runner resets persisted UI prefs (extra-keys bar, trackpad mode, layout) at its start.
- Debug broadcasts (`am broadcast -a com.termux.wayland.<X> -p com.termux.wayland`): CLIP_SET/CLIP_SET_HTML/CLIP_GET, WM (`--es cmd mode:floating`), LAYOUT,
  KEYBOARD_TOGGLE, IME_*, TOUCH_MODE (`--es mode trackpad|direct`), EXTRA_KEYS (`--ez on true`), SCALE (`--ei scale120 240`, 0 = automatic).
- Conventions: one module per protocol group in `wayland/core/src`, a global in `EXPECTED_GLOBALS` (`tests/common/mod.rs`) + a behaviour test per protocol, README
  matrix row, ROADMAP note, one commit per sub-step (attribution line `Co-Authored-By: Claude Sonnet 5.5`). `Draw.uv` is `u0, v0, du, dv` (not corners).
- The app is built with Gradle (`wayland/app/build.gradle.kts`, Compose Material 3 Expressive settings screen); `build.sh` runs the Rust build, then Gradle (needs Gradle 9.3, JDK 17 with javac, Android platform 37; see `build.sh` header). R8 keeps `com.termux.wayland.**` because the Rust core calls into it by name.
- Repo scripts for users: `scripts/twl/twl` (entry point), `scripts/twl/twl-run` (run a program with the Wayland env, `TWL_GPU=1` for the shim + Zink), `twl-xfce`, `twl-x11`.

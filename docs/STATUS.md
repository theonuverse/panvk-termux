# Status and handoff (2026-12-01, HEAD 22c8a16)

Read this first in a new session. Details per feature: `docs/ROADMAP.md` (milestones M0-M9, with status notes), `wayland/README.md` (protocol matrix,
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

## Rating (estimates, not re-measured; axes from EVALUATION.md)
Core protocol 8 -> 8 | desktop protocol breadth 3 -> ~8 | window management 1 -> ~8 | input 6 -> ~9 | clipboard/DnD 3 -> ~7 | rendering 9 | GPU GL/browsers 2 -> ~5 |
X11 0 -> ~4 | Android integration 6 -> ~7 | tests 9. Update EVALUATION.md after a full re-run when convenient.

## Open items (most useful first)
1. (done) Hardware-key capture was checked on 2026-12-01: with the accessibility service enabled, `adb logcat -s twl-keys` logs Super+T/D and Alt+Tab. Reinstalling the APK turns the service off again.
2. Device cases added on 2026-12-01 and green: `stylus`, `dnd` (touch drag inside one client, `input_client dnd`), png clipboard both ways, ext capture (`capture_client ext`),
   `multitouch` (a uinput touch screen, `smoke/device/uimt.c`; it switches HyperOS's own three-finger gesture off for one step and back). The multitouch case found and fixed a bug:
   the three-finger swipe sent its begin event but never any updates. Still missing: Android-side DnD, window/dma-buf capture, hardware keys (needs a person).
3. Not done: `xdg-toplevel-drag`, window/dma-buf capture sources, `text/uri-list` + Android DnD, primary selection in data-control.
4. M7 rootless Xwayland + built-in X11 WM; the DRI3 stall needs driver-side digging (kbase job/fence state while stuck).
5. (settings screen is done, see step 9; the list below is what it covers) scale (`scale120` pref; wlr-randr also sets it), trackpad speed (`trackpad_speed`), extra-keys pin (`extra_keys`), touch mode (`touch_mode`),
   layout, wm mode (`wm_mode`), all in SharedPreferences "settings"; today only reachable through debug broadcasts (see `DebugReceiver.kt`).
6. Known quirks: the soft keyboard pops up on the first key typed into a terminal (text-input enabled) and can reorder the first keys; a session lock whose
   locker died stays locked (`Input::Wm("session:unlock")` / debug WM command `session:unlock` is the way out).

## How to work (tests, build, phone)
- Host: `scripts/test.sh` (full) or `--quick` (skips tests named `gpu_`; those need lavapipe). Runs Rust tests (~226), Kotlin logic tests (`app/test/`, pure Kotlin,
  no Android types), Android cross-check (must be warning free), shim, smoke-runner self tests, clippy (informational).
- Build the APK: `cd wayland && KEY=testkey.jks TWL_KS_PASS=<password> ./build.sh` (the password of Termux's public test key is in termux-app's `app/build.gradle`
  (also in `~/panvk-termux-archive/ref/termux-x11/lorie-app/build.gradle`); never commit it). Output `wayland/out/`.
- Phone: adb is Windows-side (see the memory `phone-test-workflow`); set `ADB`, `SMOKE_STAGE_WIN=C:\Users\<you>\x`, `SMOKE_STAGE_WSL=/mnt/c/Users/<you>/x`.
  `python3 wayland/smoke/run.py [--cases glob] [--experimental]` (full run ~17 min, 29 cases green at c572ec7). Turn Do Not Disturb on for full runs
  (`adb shell cmd notification set_dnd priority`, off again afterwards): a notification banner fails pixel checks. Do not leave test clients running in Termux
  (kill `foot`) or the next case sees their exit. The runner resets persisted UI prefs (extra-keys bar, trackpad mode, layout) at its start.
- Debug broadcasts (`am broadcast -a com.termux.wayland.<X> -p com.termux.wayland`): CLIP_SET/CLIP_SET_HTML/CLIP_GET, WM (`--es cmd mode:floating`), LAYOUT,
  KEYBOARD_TOGGLE, IME_*, TOUCH_MODE (`--es mode trackpad|direct`), EXTRA_KEYS (`--ez on true`), SCALE (`--ei scale120 240`, 0 = automatic).
- Conventions: one module per protocol group in `wayland/core/src`, a global in `EXPECTED_GLOBALS` (`tests/common/mod.rs`) + a behaviour test per protocol, README
  matrix row, ROADMAP note, one commit per sub-step (attribution line `Co-Authored-By: Claude Sonnet 5.5`). `Draw.uv` is `u0, v0, du, dv` (not corners).
- The app is built with Gradle (`wayland/app/build.gradle.kts`, Compose Material 3 Expressive settings screen); `build.sh` runs the Rust build, then Gradle (needs Gradle 9.3, JDK 17 with javac, Android platform 37; see `build.sh` header). R8 keeps `com.termux.wayland.**` because the Rust core calls into it by name.
- Repo scripts for users: `scripts/twl/twl` (entry point), `scripts/twl/twl-run` (run a program with the Wayland env, `TWL_GPU=1` for the shim + Zink), `twl-xfce`, `twl-x11`.

# How far is it, and what is left (assessment of 2026-12-01)

Honest estimate from what is verified on the one test phone (Xiaomi 17T Pro, Mali-G1, HyperOS, Android 16), 220 host tests, 33 device cases.

## Where it stands
| Area | Ready | Notes |
|---|---|---|
| Wayland protocols, compositor core | 85 % | broad, tested; gaps are exotic (xdg-toplevel-drag, window capture, explicit sync) |
| Rendering, zero-copy, speed | 85 % | 120 fps, dma-buf zero copy. No damage tracking (redraws whole frame: battery), no explicit sync |
| Input (touch, trackpad, keyboard, stylus, hw keys, gestures) | 85 % | all verified on the device; soft keyboard pops up on the first key in a terminal (known quirk) |
| Window management, panels | 75 % | works (floating/tiling/full, XFCE panel). Touch usability of title bars, resize by finger, snapping is only lightly tried |
| Clipboard, drag and drop, capture | 80 % | text/html/png both ways, DnD, screencopy verified. Android-side DnD, window capture missing |
| X11 (rootless Xwayland + built-in window manager) | 55 % | window, focus, close, pointer verified with xeyes. Keyboard input, menus, clipboard, scale of X windows, several windows unverified |
| GPU apps (Chromium, Firefox, Electron) | 35 % | Chromium GPU stalls in ~1 of 5 runs, software mode is stable; Firefox untested |
| App / user experience | 45 % | settings screen done. No first-run guidance, no in-app status or "what is missing" messages, no desktop session launcher |
| Distribution | 15 % | no CI, no release build, README is for developers, installing needs the driver + a custom build + Termux signed with the public test key |
| Long-run robustness | unknown | longest soak is 120 s; no multi-hour session, no kill/restart recovery test, no low-memory test, one device only |

**Overall:** technically a late alpha / early beta for its author's phone: roughly 60 % of the way to something other people can install and use. The engine is the strong part; what is left is verification in real use, battery/robustness, a handful of X11 and GPU-app gaps, and packaging.

## Progress since the assessment (same day)
Done: xterm installed, X keyboard input verified (`xwayland-keyboard`); robustness cases `stress-cycles` (app kill + restart, 8 background cycles, 6 rotations) and `idle-power` (0.03 % CPU idle) pass; user guide, `install-termux.sh`, CI + release workflows (untested), first-run hint in the app. Damage tracking is now low priority (idle cost is already negligible).

## Plan to finish ("1.0")
### Phase 1: use it for real, find what breaks (verification, ~1 week of sessions)
1. Dogfood: an XFCE session on the phone for an hour or more with foot, mousepad, a browser (software), gtk4 apps; write down every problem (`docs/DOGFOOD.md`).
2. Install `xterm` (ask first) and verify X keyboard input, menus (override-redirect), clipboard X <-> Wayland, several X windows, a transient dialog; add device cases.
3. Robustness cases: app swiped away and restarted (stale socket, service restart), rotation x20, background/foreground x20, notification Stop then Start, a client crashing mid-frame, 1 hour idle (wakeups, battery) and a 1 hour render soak.
4. Fix what 1-3 find (budget: most of the time).

### Phase 2: efficiency (the reason it is not "done" for daily use)
5. Damage tracking / skip redraw when nothing changed (battery), verify idle = no wakeups in the soak.
6. X windows at the right size: Xft.dpi / scale handling for Xwayland (today 1 X pixel = 1 logical unit).
7. `wp_fifo` / `wp_commit_timing` only if a real client needs them; explicit sync only after a spike shows a benefit.

### Phase 3: GPU apps
8. Chromium GPU stall (about 1 in 5): trace with the GPU process log and fence state; decide fix or document "software mode is the supported one".
9. Firefox WebRender, Electron: try, record the support matrix in the README (works / works with flags / does not).

### Phase 4: product (what makes it usable by someone else)
10. First-run flow in the app: check Termux + driver + shim present, ask for notification permission, point to the key-capture setting, show clear errors (no Termux, wrong signature, no driver).
11. `install.sh` for the Termux side (copies `twl*` scripts to `$PREFIX/bin`, checks the driver, prints next steps) and `twl doctor` inside the app's settings.
12. A user README (install, first session, tips, troubleshooting, supported phones/Android versions), changelog, versioning.
13. Signing/distribution decision: the app uses `sharedUserId com.termux`, so it only installs next to a Termux signed with the same key (the GitHub builds use the public test key; verify F-Droid builds). Document it and make the failure message friendly.

### Phase 5: release engineering
14. CI: GitHub Actions running `scripts/test.sh --quick`, the Android cross-check and clippy; build the APK on tags; checksums.
15. Release candidate: full device suite green on the test phone, a second device tried by someone else if possible (different Mali / Android version), then tag 1.0.

## Definition of done for 1.0
- Full device suite green, plus the new robustness cases; a 1 h XFCE session without a crash or a stuck frame.
- Idle battery use measured and acceptable (no wakeups while nothing changes).
- X11 apps usable (keyboard, menus, clipboard, sane size).
- README + `install.sh` let a stranger get from zero to a desktop; failure messages say what to do.
- CI green on every commit; signed APK attached to a release.

## Not in 1.0 (decided out of scope)
HDR/colour management, DRM lease, gamma control, multi-seat, audio, VNC/RDP (see ROADMAP). External display and Android-side drag and drop are nice-to-have after 1.0.

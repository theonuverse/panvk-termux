# On-device smoke runner

Drives the real phone over adb and checks the compositor, the PanVK driver and real toolkits together. Host protocol tests live in
`core/tests/` (`scripts/test.sh`); this is the part that needs a Mali phone.

```sh
export ADB=/path/to/adb                       # default: adb from PATH
# WSL with a Windows adb.exe: a folder both sides can see, used to push files
export SMOKE_STAGE_WIN='C:\Users\you\smoke' SMOKE_STAGE_WSL=/mnt/c/Users/you/smoke
python3 wayland/smoke/run.py --list
python3 wayland/smoke/run.py                          # all cases (about 10 minutes)
python3 wayland/smoke/run.py --cases 'vkmark-*,foot'  # names or globs
python3 wayland/smoke/run.py --soak                   # adds the 120 s soak case
python3 wayland/smoke/run.py --baseline old/report.json   # fps trend against an earlier run (informational)
```

Needs: phone connected, unlocked, screen on; Termux:Wayland installed (`wayland/build.sh`, signed with Termux's key); the driver package
`zenithblue-vulkan-icd-panfrost` installed in Termux (the suite tests that package and copies no driver of its own); in Termux: `vkmark` (and optionally `vkcube`, `foot`,
`xfce4-terminal`, `mousepad`; cases for missing tools are skipped). The runner builds `device/uihold` with the NDK (`ANDROID_NDK_ROOT`) and
pushes `phone_client` and `clip_client` from `wayland/out/`. The runner grants the app's notification permission with `pm grant`. The runner takes the phone over for a few minutes (types into Termux, rotates the screen) and restores the
rotation settings at the end.

## What is checked

| Case | Checks |
|---|---|
| `vkmark-{mailbox,immediate}-{8,def}`, `vkmark-fifo-8` | clean exit, no error lines, window rendered + centred + animated + no stray pixels (cache streaks), compositor stats: frames about the display rate and at most 1.2 imports per drawn frame; fps floors (mailbox/immediate 8 images >= 2000, default images >= 1000, fifo 70..130) |
| `vkmark-fifo-x3` | FIFO three times in a row finishes (regression for driver patch 0186) |
| `vkcube` | 600 frames finish, a textured frame is on screen |
| `phone-client-{shm,dmabuf}` | the six colour bars are shown, frame callbacks keep coming, the picture moves |
| `key-order` | a line typed into a fresh session (three times) arrives in the terminal unchanged |
| `foot` | prompt, typed text, a **held key** repeats (real `/dev/uinput` key, 20..60 repeats in 2 s), landscape upright and back |
| `xfce4-terminal`, `mousepad` | window fills the screen, typing changes it, landscape follows the new size |
| `service-foreground` | the compositor service is a foreground service (specialUse) with a notification (Windows, Keyboard and Stop buttons), survives HOME, the swapchain is recreated on return, Stop ends it and removes the notification |
| `background-vkmark-fifo` | vkmark (FIFO needs frame callbacks) survives HOME and returning: it keeps committing frames while the app is in the background (timer callbacks, nothing drawn), the window is back, centred and animated afterwards |
| `background-foot` | foot keeps its content over a HOME round trip and typing still reaches it |
| `clipboard-bridge` | a client's copy reaches Android's clipboard and an Android copy is offered to the focused client (via `clip_client` and the app's `DebugReceiver`), no echo |
| `ime-foot`, `ime-mousepad` | text committed through the app's `InputConnection` (`IME_COMMIT`, a composition replaced and finished, `IME_DELETE`, characters outside the keymap) shows up in the client; the keyboard toggle (the code path of the notification button) shows and hides the soft keyboard |
| `pointer-capture` | a client (`lock_client`) locks the pointer, the app captures it (`wantCapture`/`hasPointerCapture`), a virtual mouse (`uimouse`, /dev/uinput) moves nearly five screen widths and the client's relative total exceeds the screen; capture is released when the client exits |
| `rotation-fps` | landscape fps >= 50 % of portrait (hard), >= 80 % (warning) |
| every case | logcat has no `FATAL EXCEPTION`, native crash, `twl` error line, driver error; hangs are caught (duration + 25 s), the threads are saved and the compositor app is restarted so the next case starts clean |

GTK apps run with `CLEAN_XDG=1` (fresh config/cache/data dirs, in-memory GSettings: no dconf warnings, no session-restore dialog) and are ended with
SIGKILL, because Termux's mousepad segfaults in libgio when it handles SIGTERM (an app bug, reproduced with the compositor idle).

Screenshot checks test plausibility (a window exists, is centred, has text), not pixel exactness. fps depends on thermals (about +-10 %), so
only loose floors fail; use `--baseline` for trends.

## Output

`wayland/smoke-out/<timestamp>/` (git-ignored): `report.json` (device, driver hash, git revision, per case status, metrics, checks, evidence),
`summary.txt`, per-case screenshots, `logcat.txt`, `hang-threads.txt` when a client hung. Exit code 1 if any case failed or errored.

## Layout

The app's `DebugReceiver` (protected by the DUMP permission) lets the runner set/read Android's clipboard and stop the service: `am broadcast -a com.termux.wayland.CLIP_SET|CLIP_GET|STOP_SERVICE -p com.termux.wayland`.

`run.py` runner and report, `adb.py` adb and Termux typing, `shots.py` screenshot analysis, `logs.py` logcat rules and compositor stats,
`cases.py` the case table, `device/` the scripts that run inside Termux (results come back through logcat tag `smoke`),
`test_smoke_lib.py` self-tests of the analysis code (`python3 -m unittest discover wayland/smoke`).

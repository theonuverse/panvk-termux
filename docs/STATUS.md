# Status and handoff

Session notes are in [HISTORY.md](HISTORY.md), the plan in [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). Keep this file to the current state.

## Next session: start here (written 2026-12-17)
**Where we are:** Phase 4b (plan 7.9 and section 9). The patched KWin (8.1, 8.2) and the rebuilt Fedora `mesa` are installed in the guest. Plasma is usable inside Pave: wallpaper, panel, Welcome Center and apps draw on the GPU through Zink, and Xwayland now has its socket (9.4). Open: plasmashell does not restart after a KWin crash (the owner decides), 9.1 services, 9.2 configuration, 9.3 environment, gate G4.

**Next, one at a time** (plan "Order of work" in section 9):
1. ~~7.9a fullscreen~~ done 2026-12-17: Android mounts `/proc` with `hidepid=invisible`, so Pave could not read KWin's `comm`. `pave start` now runs a watcher that sends `wm session-pid:<pid>`; Pave also checks at map time (the window is not in `toplevels` before it maps). Tested in `core/tests/ctl.rs`, seen on the phone. The window is still black inside: that is 7.9c.
2. ~~7.9b and 7.9c~~ done 2026-12-18: Fedora's `mesa` rebuilt in CI with patch 0037 (`mesa-26.3.2-2.fc45.pave1`, `mesa/`, `.github/workflows/mesa-rpm.yml`), installed in the guest, `mesa*` excluded from updates, stopgap `zz-dbg.sh` gone. On the phone: wallpaper and panel and the Welcome Center draw on the GPU through Zink; KWin keeps `zwp_linux_dmabuf_v1` on the 26.3.2 EGL. Details under plan 7.9c.
3. ~~The 7.9a watcher follows a KWin restart~~ done 2026-12-18, and `pave stop` leaves nothing behind (plan 7.9c, "KWin restart"). Open: plasmashell is not restarted after a KWin crash (no systemd in the guest): the owner decides.
4. ~~`pave` menu, quick stop and socket `quit`~~ done 2026-12-18 (owner's request, not a plan step): bare `pave` is a borderless text UI (display, desktop, settings, health; async, no auto-launch of the app; a status overview when there is no terminal), `pave stop` takes 0.5 to 0.7 s instead of 4 s, `pave stop -f`, `quit` on the control socket. Measurements and root cause in LESSONS ("Stopping a Plasma session fast"). Not pushed yet. Guest `pave` was replaced on the phone; the old one is still at `/usr/local/sbin/pave.before-restart-watch`.
5. ~~9.4 Xwayland~~ done 2026-12-19: the guest's `pave` creates `/tmp/.X11-unix` (mode 1777) when a Plasma session starts; KWin made `X0` and `X1`, started Xwayland on the first client, and `xdpyinfo` and `xmessage` (plain 2D) worked, the window shown in Plasma with a title bar and a task-manager entry. X11 GL and Vulkan through Zink wait for D-0030. Details in LESSONS ("Xwayland socket directory").

6. 9.1, 9.2, 9.3 done 2026-12-19, run on the phone: `wayland/cli/src/services.rs` starts the real system bus (`/run/dbus`, `dbus-daemon --system --fork`), puts PipeWire, WirePlumber and pipewire-pulse into the session's process group (only what is installed and not running), and writes the 9.2 defaults only where the files are missing. `KWIN_DISABLE_VULKAN` is no longer set (`GALLIUM_DRIVER=zink` stays). CLI tests: 54 pass. Seen: `pave start` from Termux over ssh brought up Plasma without `KWIN_DISABLE_VULKAN` (shell up after 20 s, no lavapipe or crash lines in session.log); `dbus-daemon --system`, pipewire, wireplumber and pipewire-pulse running; `pave stop` 0.7 s and it ended PipeWire too (the system bus stays, like a system daemon). Only 3 of the 5 config files were new (the guest had `kwinrc` and `kdeglobals` already, left alone). P0.2 and P0.3 checked: Termux `pave status` works, user `pave`, sudo, runtime dir 0700, TZ from Android, `LANG=en_US.UTF-8`. Old guest binary: `/usr/local/sbin/pave.before-services`.

7. Baselines and G4 spot checks, 2026-12-19 (phone, `pave start` from Termux over ssh, then `pave stop` 0.7 s): `free -m` used 5737 MB before, 6813 MB with Plasma (+1.1 GB; 11234 total). `plasmashell` was running 3 s after the poll began (poll started right after the ssh launch; the moment the panel is drawn was not timed, G4's 30 s limit is met by a wide margin). Proot cost: 1000 `stat /` forks 8.1 s in the guest and 8.3 s in Termux (fork cost, no proot penalty seen); `ls -R /usr/share/icons` 1.9 s in the guest. 7.9: `environ` of `kwin_wayland` has 0 lines matching `PRELOAD|TWL_`. E6: KWin 6.8.4, Operation Mode Wayland, `WaylandBackend`, OpenGL ES, renderer `zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))`, Mesa 26.3.2. `dolphin`, `konsole` and `kate` each stayed up 8 s. Not done: glmark2, 30-minute runs, so **9.5 (G4) stays open** with issue #1. Use `qdbus-qt6` in the guest (there is no `qdbus6`); `DBUS_SESSION_BUS_ADDRESS` must be taken from KWin's environ.

8. Firefox smoke test, 2026-12-19 (guest `firefox-162.0-1.fc45`, started over ssh from Termux with `MOZ_ENABLE_WAYLAND=1 firefox about:support` and `plasmashell`'s environment, `WAYLAND_DISPLAY=wayland-1`): **partial pass, software rendering.** The window opens in Plasma and is drawn and legible (`adb exec-out screencap`: tab bar, toolbar, task-manager entry), no crash, no GL/WebGL/Vulkan error in the output (only the pixbuf icon warning and `Sandbox: Couldn't list /dev`). Two findings: the window showed a blank **New Tab, not `about:support`** (the URL argument did not take; cause not looked at), and the parent process has **no `libEGL`, `zink` or `vulkan` in `/proc/<pid>/maps`** (no firefox process has), so WebRender ran in software, not on the GPU through Zink; `about:support` was never read, so the reason is unknown. Content processes were not checked individually beyond the same grep. SystemUI after the run: 365 MB PSS (healthy). `MTK_ERROR_BARRIER_DEBUG` in logcat: 0 lines. Firefox killed by pid name, `pave stop` 0.8 s, nothing left. Next if wanted: load `about:support` (or `about:config` `gfx.webrender.software`) to see why the GPU path was not taken.

In parallel, and before G4: issue #1 (plan §6.11), the reboot under Zink load. Ask the owner before replying on GitHub and before any stress run.

After gate G4: D-0027a (can kbase do incremental rendering?), then Phase 5. **Before D-0027a read the unverified external leads and the checklist under plan D-0027a** (uAPI 1.38 sources; zenithblue Issue #46: 16-byte USER_IO stride, single group, Tiler-OOM handler). They may explain the "one queue per kernel group" finding in LESSONS. Verify them against source and the live Mali-G1-Ultra kernel first.

Notes for this work are under plan 7.9 and 7.10. The install flow the owner wants is in plan §10.2.

**D-0027a, read-only check of our code (2026-12-19, driver/patches 0010 and 0015, no phone):** every queue is a kbase group of its own (`kbase_kgroup_create` per queue, `cs_min = 1`, `CS_QUEUE_BIND` with `csi_index = 0`; `cs_max` is not set), so each queue's IO pages are mapped on its own and the Issue #46 stride never comes up. We read and write at offset 0 only: input page `insert` at 0 and `extract_init` at 8, output page `extract` at 0 and `active` at 8 (`pan_kmod_csf_ring_input/output`), which is what #46 gives for CS 0 (16*0 and 16*0+8). `queue_group_create` goes through the zeroed `req` of the 1.19+, 1.18 or 1.6 layout by driver version, so `csi_handlers` is 0 (comment: "Tiler OOM stays with the kernel": no handler is registered); sync between queues uses system scope, not CSG. So the single-group layout with the stride (and `csi_handlers = 1`) is untried by us, apart from the earlier attempt in LESSONS that wrote at offset 0.

## Phase state
| Phase | State |
|---|---|
| 0 | Done except P0.5. P0.5 needs Plasma. |
| 1 | Coded through D-0014. Open: D-0009 per-entry profiling timestamps; series reorder (§16.2 item 5); gate G1 check. |
| 2 | Done, G2 met. `release.yml` with the RPM has not run (the owner wants no tag before Phases 3 and 4 are done). |
| 3 | Done except 7.9. |
| 4 | 8.1, 8.2 done. Section 9 open. |
| 5–9 | Not started. |

## Open bugs
| Bug | State |
|---|---|
| No incremental rendering on kbase: a render pass larger than the tiler heap is fatal | Plan D-0027 |
| `vkCmdWaitEvents` with only `HOST` in `srcStageMask` does not wait | Not investigated; probably `cmd_wait_event` |
| Fatal queue fault 0x88 with a slow full-screen client on a Pave build without fence waiting | 4 of 4 then, not reproduced since; cause unknown |
| 17 `query_pool.occlusion_query.copy_reset_results_*size_64*with_availability*` failures | Predate D-0014 |
| **Issue #1: reboot or kernel panic on a Mali-G615 tablet under sustained Zink load (glmark2, xfwm4); last log `kbase: received CSF CPU queue dump notification`** | Plan §6.11, I-1 to I-4. Settle before G4. Opus xhigh. Not reproduced by us yet |
| Android SystemUI grew to 8.5 GB after GPU test runs (2026-12-16) | Not reproduced; cause unknown |
| Android logs `BLASTBufferQueue ... Can't acquire next buffer` while vkcube runs | Not investigated |

## Working on the phone
- `PW_SSH=<ask the owner> scripts/phone/guest.sh '<cmd>'` (`-d` for long jobs). Never write the password anywhere. No AI co-author on commits; Mesa patches end with `Generated-by: LLM`. Ask before installing packages. Stop only processes you started.
- KWin rebuild: `scripts/guest/kwin-rebuild.sh --install`, between `scripts/phone/farm.sh start` and `stop` (about an hour, 40 minutes with the compiler cache). The owner does not want more long builds on the phone; `scripts/pc/kwin-rebuild.sh` exists but is slower. A new build of the same version needs `dnf reinstall` (`--install-built`). The guest's `dnf.conf` excludes `kwin*`.
- The phone's screen is drawn by the same GPU. Run load tests only when the owner asks, at medium priority. After GPU work check `adb shell dumpsys meminfo com.android.systemui` (healthy: a few hundred MB).
- Plain Vulkan programs in the guest use the dev driver (`/etc/vulkan/icd.d/pave_dev_icd.json`; delete it to go back to llvmpipe). The RPM is not installed. The phone runs the APK with 7.10's code (not a release). `tools/fence-check/` holds 7.2's device checks.

Build trees in the guest: `~/build/mesa-dev` (`panthor,kbase`, the one to install), `~/build/mesa-panthor` (`panthor` only) and `~/build/mesa-kbase` (`kbase` only, made for D-0006). After `phone-sync.sh`, `ninja -C` each one that the change touches (about 5 minutes each when a meson file changed).

Throwaway programs in `build/handoff/`: `kbase_probe.c` (D-0004's test), `sync_probe.c` (D-0005's test), `csf_probe.c` (D-0008's test; `fault` adds the fault test, `qtest` the IO-page experiments), `ring_probe.c` (D-0009's rungs 2–4 with cs_builder; env `MATRIX=1` for the coherency matrix, `BATCH=n NOWAIT=1 MARGIN=bytes` for the back-to-back and full-ring tests), `kbase_raw.c` and `kcpu_raw.c` (raw ioctls), `enum_probe.c` (D-0010's test; a Vulkan program, built in the guest with `cc enum_probe.c -lvulkan` in `~/handoff`, run with the dev ICD), `budget_probe.c` (D-0013's test, built and run the same way), `fault_probe.c` with `fault_probe.comp` (D-0014's test; `PW_SSH=... build/handoff/fault_probe.sh good fence idle status sem query submit wfs` copies, compiles the shader with `glslangValidator`, builds and runs each mode). To run one on the phone: `scripts/driver/phone-sync.sh`, then `PW_SSH=... build/handoff/probe.sh <name>` (copies it, adds the target, builds, runs). By hand: copy the `.c` to the guest's `src/panfrost/lib/kmod/`, append `build/handoff/probe.meson` (rename the target for `kbase_raw`) to `src/panfrost/lib/meson.build`, then `ninja -C ~/build/mesa-dev src/panfrost/lib/kbase_probe`. Run it with `stdbuf -o0` so output survives a crash. Never commit either. phone-sync resets the guest tree, so copy them again after each sync.


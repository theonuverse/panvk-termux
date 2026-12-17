# Status and handoff

Session notes are in [HISTORY.md](HISTORY.md), the plan in [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). Keep this file to the current state.

## Next session: start here (written 2026-12-17)
**Where we are:** Phase 4b (plan 7.9 and section 9). The patched KWin (8.1, 8.2) is installed in the guest and composites with Zink on PanVK inside Pave. **Plasma is not usable yet:** the Welcome Center is black inside, no panel or wallpaper is visible, KWin's window is not fullscreen, there is no Xwayland. Causes not confirmed.

**Next, one at a time** (plan "Order of work" in section 9):
1. ~~7.9a fullscreen~~ done 2026-12-17: Android mounts `/proc` with `hidepid=invisible`, so Pave could not read KWin's `comm`. `pave start` now runs a watcher that sends `wm session-pid:<pid>`; Pave also checks at map time (the window is not in `toplevels` before it maps). Tested in `core/tests/ctl.rs`, seen on the phone. The window is still black inside: that is 7.9c.
2. 7.9b and 7.9c: **cause found and fixed in Mesa's EGL** (driver patch 0037, plan 7.9c), tested on the phone with a separate Zink+EGL build: plasmashell draws on the GPU. **Not shipped:** clients still load Fedora's EGL, so the guest keeps the stopgap `~/.config/plasma-workspace/env/zz-dbg.sh` (`QT_QUICK_BACKEND=software`). **Route 1 chosen 2026-12-18:** Fedora's `mesa` rebuilt in CI with 0037 (`mesa/`, `scripts/ci/mesa-rebuild.sh`, `.github/workflows/mesa-rpm.yml`; 0037 applies to 26.3.2 with offsets only). Written, committed locally, **CI not run yet** (waits for the owner's yes to push). Then on the phone, after the owner's yes: `scripts/guest/mesa-install.sh`, check `zwp_linux_dmabuf_v1` on 26.3.2's EGL, delete `zz-dbg.sh`, check 7.9b/7.9c, remove `watch.log`, check the 7.9a watcher after a KWin restart.
3. Welcome Center check (7.9c's named test) once the fix is in the session: Sonnet medium.
4. 9.4 Xwayland (the guest has no `/tmp/.X11-unix`).

In parallel, and before G4: issue #1 (plan §6.11), the reboot under Zink load. Ask the owner before replying on GitHub and before any stress run.

After gate G4: D-0027a (can kbase do incremental rendering?), then Phase 5.

Notes for this work are under plan 7.9 and 7.10. The install flow the owner wants is in plan §10.2.

## Phase state
| Phase | State |
|---|---|
| 0 | Done except P0.2, P0.3, P0.5. P0.2 and P0.3 waited for the CLI, which exists now (7.8): check them on the phone and tick. P0.5 needs Plasma. |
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


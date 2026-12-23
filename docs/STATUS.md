# Status and handoff

Only the current state, written 2026-12-23. The plan is [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). How each step went, with all measurements, is in git: `git show ca5d9e7:docs/STATUS.md`.

## Next session: start here
**Task: finish the driver.** [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md) has the order, the rules and the traps: incremental rendering (D-0027b), tessellation (D-0022), stores in vertex shaders (D-0024), depth bounds (D-0023), X11 without DRI3 (D-0030), then Phase 6 with the full CTS.

## Where it stands
| Phase | State |
|---|---|
| 0 to 3 (phone, driver core, packaging, Pave) | Done |
| 4 (KWin, Plasma) | Plasma runs on the GPU, nested in Pave. Gate G4 (plan §9.5) waits for D-0030, KWin's Overview (12 to 29 fps, Phase 7) and Firefox on the GPU |
| 5 (driver features) | D-0015 to D-0021 done: BC textures, geometry shaders, transform feedback, polygon modes, cull distance, 16 viewports. Open: D-0022, D-0023, D-0024, D-0030 |
| Incremental rendering | Works on kbase (D-0027a). Whether the pictures are right in every case is not tested: D-0027b |
| 6 (conformance) | Every 16th CTS case: 0 failures. The full list was never run |
| 7, 8, 9 (speed, games, Termux on the new series) | Not started. Our own D3D8 to D3D12 cubes run through DXVK and vkd3d; no game yet |

## What is on the phone
- **Driver package `1.pave5`** (`driver/patches` 0001 to 0106, Mesa branch `pave/bcn-2x`), installed 2026-12-23. Checked on the phone: the first picture of a pipeline is right, exact BC textures have no wrong pixel, 50,203 CTS cases (every 64th) and all 6,389 BC cases without a failure, Plasma, vkmark (1198 inside Plasma) and our D3D8 to D3D12 cubes run.
- Fedora's `mesa` 26.3.2 with patch 0037 and `kwin` 6.8.4 with our two patches; `mesa*` and `kwin*` are excluded from updates in the guest's `dnf.conf`.
- The Pave app and the `pave` command from this repository, neither released. No release has the Fedora packages yet: [RELEASE-NOTES-DRAFT.md](RELEASE-NOTES-DRAFT.md).
- The installed driver is used by default. The dev driver only with `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json` (release options: `icd-rel.json`).
- GitHub's `main` holds everything (pushed 2026-12-23). Its commits from 2026-12-13 on got new numbers that day: numbers noted before no longer match. The local branches `spike/bc1-speed` and `backup/*` still have the old ones: never push them.

## The owner decides
1. **BC textures:** the open points under "State" in [BCN-2X.md](BCN-2X.md), above all whether the packed exact mode becomes the default.
2. **Firefox on the GPU:** its probe exits inside libpci, because Android's SELinux hides `/proc/bus/pci/devices`. A fix or a report upstream; no shim.
3. **`plasmashell` after a KWin crash:** nothing restarts it; on a real system systemd does.
4. **A release** with the Fedora packages.

## Open bugs
| Bug | State |
|---|---|
| CTS `pipeline.fast_linked_library.empty_fs.primitive_discard` fails | Also with older drivers; not looked at |
| CTS `memory.dma_heap_memory.shader_access` and `shader_access_offset` fail | The GPU or the CPU reads old data ("input = 42, output = 24"): check cache maintenance of dma-heap memory first |
| CTS `spirv_assembly.*constant_data*`: at least 9 cases run into the GPU watchdog | Not looked at. Left out of the samples (1,600 cases); every run of them loses a device |
| `vkCmdWaitEvents` with only `HOST` in `srcStageMask` does not wait | Not investigated; probably `cmd_wait_event` |
| KWin composites about 44 % slower on OpenGL ES 3.1 | Worked around: drirc keeps `kwin_wayland` on ES 2.0 (patch 0066). Cause unknown. Phase 7 |
| Fatal queue fault 0x88 with a slow full-screen client on a Pave build without fence waiting | 4 of 4 then, not reproduced since; cause unknown |
| **Issue #1: reboot or kernel panic on a Mali-G615 tablet under long Zink load** | Plan §6.11. Not reproduced here in two 30-minute runs; questions asked 2026-12-18, waiting for the reporter |
| Android's SystemUI grew to 8.5 GB after GPU test runs (2026-12-16) | Not reproduced; cause unknown. Check it after every GPU run |
| Android logs `BLASTBufferQueue ... Can't acquire next buffer` while vkcube runs | Not investigated |

## Working on the phone
- `PW_SSH=<ask the owner> scripts/phone/guest.sh '<cmd>'` (`-d` for long jobs). Never write the password anywhere. If the connection breaks, ask the owner before going on.
- **No private data in the repository:** no IMEI, serial number, address or account, no raw `getprop`, `dumpsys` or bug report output. The phone's address and the path to adb are in `scripts/phone/phone.local`, which git ignores.
- No AI co-author on commits; Mesa patches end with `Generated-by: LLM`. Ask before installing packages, pushing, and running tests that provoke GPU faults. Stop only processes you started.
- The phone's screen is drawn by the same GPU: load tests at medium priority, check battery and temperature before long runs, and `adb shell dumpsys meminfo com.android.systemui` after them (healthy: a few hundred MB).
- Start Plasma from Termux (`ssh ... pave start`, it holds the login), not with `guest.sh -d`.
- The owner does not want long builds on the phone beyond the driver: the driver package takes about 13 minutes, KWin about an hour (`scripts/phone/farm.sh start`, `scripts/guest/kwin-rebuild.sh --install`, `farm.sh stop`).

**Build trees in the guest:** `~/src/mesa` (source), `~/build/mesa-dev` (asserts), `~/build/mesa-rel` (the package's options, needs `~/build/reltools` first in PATH), `~/build/mesa-panthor` and `mesa-kbase` (one back-end each), `~/pave-rpm` (the package; older ones in `old/`). `~/cts` is the CTS, `~/dxcube` the DirectX tests, `~/bcn-test` the BC tests.

**Throwaway probes on the PC** (`build/handoff/`, not in git): `kbase_probe.c` (memory), `sync_probe.c`, `csf_probe.c` (queues; `fault` provokes a fault), `ring_probe.c`, `kbase_raw.c`, `kcpu_raw.c`, `enum_probe.c`, `budget_probe.c`, `fault_probe.c`. `PW_SSH=... build/handoff/probe.sh <name>` copies, builds and runs one. Never commit them; `phone-sync.sh` resets the guest's tree.

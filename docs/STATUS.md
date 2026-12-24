# Status and handoff

Only the current state, written 2026-12-24. The plan is [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). How each step went, with all measurements, is in git: `git show ca5d9e7:docs/STATUS.md`.

## Next session: start here
**The driver can do what was planned for it and is installed as `1.pave6`.** Next is the owner's choice: the full CTS overnight (put off on 2026-12-24, ask before running it), a release, Phase 7 (speed) or Phase 8 (games). For games there is a driver package for DroidDeck (Steam on Android): Steam's menu, Half-Life and Half-Life 2 run well with it: [`driver/README.md`](../driver/README.md#droiddeck-steam-on-android).

Documents were cleaned up on 2026-12-24. The ones that are gone are in git: `git show 56ab472:docs/<name>` with `FINISH-DRIVER.md` (goals, proofs, errors found), `BCN-2X.md` (every BC measurement), `CTS.md`, `RELEASE-NOTES-DRAFT.md`, `XWM.md`, `PROMPT-FINISH-DRIVER.md`.

## Where it stands
| Phase | State |
|---|---|
| 0 to 3 (phone, driver core, packaging, Pave) | Done |
| 4 (KWin, Plasma) | Plasma runs on the GPU, nested in Pave. Gate G4 (plan §9.5) waits for KWin's Overview (12 to 29 fps, Phase 7) and Firefox on the GPU |
| 5 (driver features) | Done, D-0015 to D-0024 and D-0030. All of it is in the installed package |
| Incremental rendering | Done: every sample compared (D-0027b) |
| 6 (conformance) | Every 16th CTS case: 0 failures. The full list was never run; the owner put it off |
| 7, 8, 9 (speed, games, Termux on the new series) | Not started. Our own D3D8 to D3D12 cubes run through DXVK and vkd3d; no game yet |

## What is on the phone
- **Driver package `1.pave6`** (`driver/patches` 0001 to 0136; 0137 is EGL and not part of it; 0138 to 0145, mostly for DroidDeck, are newer and not installed; Mesa branch `pave/finish`), since the afternoon of 2026-12-24 the file CI built (SHA-256 `b68e500b26f30abec02b9136916e9f737abc6f51817489258f66ddc0b96409b9`). It passes the same 56,525 CTS cases as the one built on the phone, is as fast and offers the same features. It links three libraries less (libdisplay-info, libudev, xcb-keysyms: Mesa takes them when they are there, and the phone does not need them). Tested: Plasma, X11 programs, our Direct3D 8 to 12 programs, vkmark, glmark2, CTS sample and all BC cases ([results](../tools/cts/README.md)). Speed as before: vkmark 1202 (1179 with `1.pave5`), glmark2 735 (735). The phone-built `1.pave6` and `1.pave5` are kept in the guest's `~/pave-rpm/old`. Our Direct3D programs ran on the phone-built one only.
- Fedora's `mesa` 26.3.2 with patches 0037 and 0137 (CI's build of 2026-12-24; X11 programs with EGL show their picture in Plasma since then: `es2gears_x11`, `glmark2-es2` on the GPU), `kwin` 6.8.4 with our two patches, and Xwayland 24.1.15 with our DRI3 patch (installed 2026-12-24); all three are excluded from updates in the guest's `dnf.conf`.
- The Pave app and the `pave` command from this repository, neither released.
- The installed driver is used by default. The dev driver only with `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json` (release options: `icd-rel.json`).
- GitHub's `main` has everything up to the document cleanup (`3717b8e`, pushed 2026-12-24, CI green); commits after it are local until the owner says push. The commits from 2026-12-13 on got new numbers on 2026-12-23: numbers noted before no longer match. The local branches `spike/bc1-speed` and `backup/*` still have the old ones: never push them.

## The owner decides
1. **BC textures:** the four points in [tools/bcn-test](../tools/bcn-test/README.md), above all whether the packed exact mode becomes the default.
2. **Firefox on the GPU:** its probe exits inside libpci, because Android's SELinux hides `/proc/bus/pci/devices`. A fix or a report upstream; no shim.
3. **`plasmashell` after a KWin crash:** nothing restarts it; on a real system systemd does.
4. **A release** with the Fedora packages. None has them yet; the Termux release (`0.1.7`) stays as it is until the cut-over. For the notes:
   - Use CI's files (`driver-rpm.yml`, `mesa-rpm.yml`) and record their SHA-256, not those built on the phone. The RPMs are unsigned. KWin and Xwayland have no CI build yet.
   - Say plainly: not certified (conformance version 0.0.0.0), only every 16th CTS case was run, tested on one phone, three games so far (in DroidDeck), issue #1 is open, and the limits below.
   - Plasma needs our KWin, Xwayland and Fedora's `mesa` with patches 0037 and 0137; the driver package alone does not have them.

## Known limits of the driver
- Overlapping viewports in one render pass: the order of the primitives is wrong (LESSONS).
- A single patch, or a draw with a geometry shader, that needs more than its heap (64 MiB, 128 MiB) draws nothing.
- Kernels with a kbase uAPI below 1.35 lose the device when the geometry of a render pass does not fit in 1 GiB.
- Off, because nobody wrote them: `multiviewTessellationShader`, `multiviewGeometryShader`, `primitiveTopologyPatchListRestart`, `pipelineStatisticsQuery`, `shaderOutputViewportIndex`, subgroup operations outside of fragment and compute shaders.

## Open bugs
| Bug | State |
|---|---|
| A render pass with overlapping viewports draws their primitives in the wrong order | LESSONS; no program known that does it |
| More than 512 MiB of geometry in one render pass, while other programs start on the GPU: rarely a lost device | LESSONS; behind the firmware's interface |
| KWin composites about 44 % slower on OpenGL ES 3.1 | Worked around: drirc keeps `kwin_wayland` on ES 2.0 (patch 0066). Cause unknown. Phase 7 |
| Fatal queue fault 0x88 with a slow full-screen client on a Pave build without fence waiting | 4 of 4 then, not reproduced since; cause unknown |
| **Issue #1: reboot or kernel panic on a Mali-G615 tablet under long Zink load** | Plan §6.11. Not reproduced here in two 30-minute runs; questions asked 2026-12-18, waiting for the reporter |
| Android's SystemUI grew to 8.5 GB after GPU test runs (2026-12-16) | Not reproduced; cause unknown. Check it after every GPU run |
| Android logs `BLASTBufferQueue ... Can't acquire next buffer` while vkcube runs | Not investigated |

## Working on the phone
- `PW_SSH=<ask the owner> scripts/phone/guest.sh '<cmd>'` (`-d` for long jobs). Never write the password anywhere. If the connection breaks, ask the owner before going on.
- **No private data in the repository:** no IMEI, serial number, address or account, no raw `getprop`, `dumpsys` or bug report output. The phone's address and the path to adb are in `scripts/phone/phone.local`, which git ignores.
- No AI co-author on commits; Mesa patches end with `Generated-by: LLM`. Ask before installing packages, pushing, and running tests that provoke GPU faults. Stop only processes you started.
- **CTS: at most two test programs at once, always with `tools/cts/memlog.sh`** (LESSONS, "Test runs"): a filled memory makes Android end Termux.
- The phone's screen is drawn by the same GPU: load tests at medium priority, check battery and temperature before long runs, and `adb shell dumpsys meminfo com.android.systemui` after them (healthy: a few hundred MB).
- Start Plasma from Termux (`ssh ... pave start`, it holds the login), not with `guest.sh -d`.
- The owner does not want long builds on the phone beyond the driver: the driver package takes about 13 minutes, KWin about an hour (`scripts/phone/farm.sh start`, `scripts/guest/fedora-rebuild.sh kwin --install`, `farm.sh stop`).

**Build trees in the guest:** `~/src/mesa` (source), `~/build/mesa-dev` (asserts), `~/build/mesa-rel` (the package's options, needs `~/build/reltools` first in PATH), `~/build/mesa-panthor` and `mesa-kbase` (one back-end each), `~/pave-rpm` (the package; older ones in `old/`). `~/cts` is the CTS, `~/dxcube` the DirectX tests, `~/bcn-test` the BC tests.

**Throwaway probes on the PC** (`build/handoff/`, not in git): `kbase_probe.c` (memory), `sync_probe.c`, `csf_probe.c` (queues; `fault` provokes a fault), `ring_probe.c`, `kbase_raw.c`, `kcpu_raw.c`, `enum_probe.c`, `budget_probe.c`, `fault_probe.c`. `PW_SSH=... build/handoff/probe.sh <name>` copies, builds and runs one. Never commit them; `phone-sync.sh` resets the guest's tree.

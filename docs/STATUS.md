# Status and handoff

Only the current state, written 2026-12-24. The plan is [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). How each step went, with all measurements, is in git: `git show ca5d9e7:docs/STATUS.md`.

## Next session: start here
**The driver is finished as [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md) asked, and installed as `1.pave6`.** Left of it is the full CTS list: the owner put it off on 2026-12-24, ask before running it. State and proof of every goal: [FINISH-DRIVER.md](FINISH-DRIVER.md). Next is the owner's choice: a push (CI then builds Fedora's `mesa` with patch 0137, to be installed after it), the full CTS overnight, a release, Phase 7 (speed) or Phase 8 (games).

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
- **Driver package `1.pave6`** (`driver/patches` 0001 to 0136; 0137 is EGL and not part of it; Mesa branch `pave/finish`), installed 2026-12-24. Tested as installed: Plasma, X11 programs, our Direct3D 8 to 12 programs, vkmark, glmark2, CTS sample and all BC cases (numbers in FINISH-DRIVER.md). `1.pave5` is kept in the guest's `~/pave-rpm/old`.
- Fedora's `mesa` 26.3.2 with patch 0037, `kwin` 6.8.4 with our two patches, and Xwayland 24.1.15 with our DRI3 patch (installed 2026-12-24); all three are excluded from updates in the guest's `dnf.conf`.
- The Pave app and the `pave` command from this repository, neither released. No release has the Fedora packages yet: [RELEASE-NOTES-DRAFT.md](RELEASE-NOTES-DRAFT.md).
- The installed driver is used by default. The dev driver only with `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json` (release options: `icd-rel.json`).
- GitHub's `main` has everything up to `1.pave5` (pushed 2026-12-23); the commits after it are local until the owner says push. Its commits from 2026-12-13 on got new numbers that day: numbers noted before no longer match. The local branches `spike/bc1-speed` and `backup/*` still have the old ones: never push them.

## The owner decides
1. **BC textures:** the open points under "State" in [BCN-2X.md](BCN-2X.md), above all whether the packed exact mode becomes the default.
2. **Firefox on the GPU:** its probe exits inside libpci, because Android's SELinux hides `/proc/bus/pci/devices`. A fix or a report upstream; no shim.
3. **`plasmashell` after a KWin crash:** nothing restarts it; on a real system systemd does.
4. **A release** with the Fedora packages.

## Open bugs
| Bug | State |
|---|---|
| X11 programs that use EGL (not GLX) show an empty window in Plasma | Fixed by patch 0137, tested; not installed, because Fedora's `mesa` package has to be built again by CI. Until then such a program draws on the CPU with `env -u GALLIUM_DRIVER -u MESA_LOADER_DRIVER_OVERRIDE` before its name |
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

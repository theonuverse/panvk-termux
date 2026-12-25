# Status and handoff

Only the current state, written 2026-12-25. The project is PanVKbase; its Android app and command are called Pave, and the packages have `pave` in their names. The plan is [PLAN-FEDORA-PANVK.md](PLAN-FEDORA-PANVK.md). How each step went, with all measurements, is in git: `git show ca5d9e7:docs/STATUS.md`.

## Next session: start here
**The driver can do what was planned for it and is installed as `1.pave7`. Phase 8 (games) is done** (see "Games" below). Recommended order, one session each:

1. Done 2026-12-25: the depth bias bug is fixed (patch 0148) and the package `1.pave7` is installed.
2. Done 2026-12-25: the [pre-release `driver-1.pave7`](https://github.com/theonuverse/panvkbase/releases/tag/driver-1.pave7), made by hand: one archive for Fedora (the driver RPM and all `mesa` packages with our two patches) with a setup that downloads and installs it (`scripts/driver/bundle.sh`, `scripts/guest/setup.sh`), and the DroidDeck zip `ed5a6540`. For the next one: **no `v` tag** (`release.yml` would publish the old Termux driver), mark it as a pre-release (the installer downloads from the latest release, `v0.1.7`), and give `gh release create --target` the full commit number.
3. Phase 7, KWin first (Opus, high).
4. Phase 9 (Sonnet, medium).
5. The real release, with the full CTS once more right before it if the driver has changed (one night, 4 hours with `tools/cts/full.sh`; ask first). It passed with `1.pave7` on 2026-12-25; that result only counts for this driver. Every step that changes the driver runs the groups it touches and one sixteenth ([tools/cts](../tools/cts/README.md)).

Documents were cleaned up on 2026-12-24. The ones that are gone are in git: `git show 56ab472:docs/<name>` with `FINISH-DRIVER.md` (goals, proofs, errors found), `BCN-2X.md` (every BC measurement), `CTS.md`, `RELEASE-NOTES-DRAFT.md`, `XWM.md`, `PROMPT-FINISH-DRIVER.md`.

## Where it stands
| Phase | State |
|---|---|
| 0 to 3 (phone, driver core, packaging, Pave) | Done |
| 4 (KWin, Plasma) | Plasma runs on the GPU, nested in Pave. Gate G4 (plan §9.5) waits for KWin's Overview (12 to 29 fps, Phase 7) and Firefox on the GPU |
| 5 (driver features) | Done, D-0015 to D-0024 and D-0030. All of it is in the installed package |
| Incremental rendering | Done: every sample compared (D-0027b) |
| 6 (conformance) | **Done 2026-12-25** (E9): the full CTS with `1.pave7`, 3,214,535 cases: 99.9997 % of those that ran pass, 3 fail, no crash ([which](../tools/cts/README.md)) |
| 7 (speed) | Not started |
| 8 (games) | **Done 2026-12-24** (E10), in DroidDeck: Steam, and one title each with OpenGL, Direct3D 9, 11 and 12 |
| 9 (Termux on the new series) | Not started, but the series builds for Termux (vkmark runs on Pave with it) |

## Games (Phase 8, E10)
Not with our own Wine in Fedora as the plan had it, but in DroidDeck 0.8.0085 (Steam's arm64 client, Proton with FEX) with our driver package `005fc7c5`, patches 0001 to 0147 (the first four rows were measured with `f80a5b32`, up to 0145). Details, settings and known faults: [`driver/README.md`](../driver/README.md#droiddeck-steam-on-android).

| What | Goes through | Result, 2026-12-24 |
|---|---|---|
| Steam's client | zink | logs in, starts games; menu 80 to 130 fps |
| Half-Life | OpenGL, zink | 124 fps on average |
| Half-Life 2 (32-bit) | Direct3D 9, DXVK | 81 fps on average, about 42 in heavy scenes |
| How to Fish | Direct3D 11, DXVK | 51 to 69 fps |
| Wicked Engine (free, a 3D editor with its engine; needs Direct3D 12) | Direct3D 12, vkd3d-proton | right pictures. Its scene Sponza with the default effects at 2772x1280: 16 fps, even; a burning figure of particles: 80 fps; the empty scene: 106 to 140 fps |

Steam, How to Fish and Half-Life 2 ran again with `005fc7c5`: 95 to 130 fps in Steam, 68 to 69 in the menu of How to Fish, 44 in the menu of Half-Life 2 with a hot phone. Half-Life was not started again.

Wicked Engine is an editor, not a game. No commercial game with Direct3D 12 has been tried; what limits Sponza to 16 fps was not measured (Phase 7).

## What is on the phone
- **Driver package `1.pave7`** (`driver/patches` 0001 to 0148; 0037 and 0137 are EGL and not part of it; Mesa branch `pave/finish`), installed 2026-12-25, the file CI built (run 51686431330, SHA-256 `cb34a5560cb48126dc82b0c9192bfa5c2df642239820502dc14146899f5457f4`). Not to be confused with the `1.pave7` CI built the day before, which ends at patch 0147. Tested: Plasma, X11 programs (`vkcube --wsi xcb`, `glxgears`), our Direct3D 11 and 12 programs, the full CTS with 3 known failures ([results](../tools/cts/README.md)). As fast as `1.pave6`: +1.7 % ± 1.9 in vkmark's cube, +1.1 % ± 3.9 in its desktop scene. To go back: `1.pave6` is in the guest's `~/pave-rpm/ci` (CI's file) and `old`.
- Fedora's `mesa` 26.3.2 with patches 0037 and 0137 (CI's build of 2026-12-24; X11 programs with EGL show their picture in Plasma since then: `es2gears_x11`, `glmark2-es2` on the GPU), `kwin` 6.8.4 with our two patches, and Xwayland 24.1.15 with our DRI3 patch (installed 2026-12-24); all three are excluded from updates in the guest's `dnf.conf`.
- The Pave app and the `pave` command from this repository, neither released.
- The installed driver is used by default. The dev driver only with `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json` (release options: `icd-rel.json`).
- GitHub's `main` has everything up to patch 0148 (pushed 2026-12-25); commits after it are local until the owner says push. The commits from 2026-12-13 on got new numbers on 2026-12-23: numbers noted before no longer match. The local branches `spike/bc1-speed` and `backup/*` still have the old ones: never push them.

## The owner decides
1. **BC textures:** the four points in [tools/bcn-test](../tools/bcn-test/README.md), above all whether the packed exact mode becomes the default.
2. **Firefox on the GPU:** its probe exits inside libpci, because Android's SELinux hides `/proc/bus/pci/devices`. A fix or a report upstream; no shim.
3. **`plasmashell` after a KWin crash:** nothing restarts it; on a real system systemd does.
4. **The real release** with the Fedora packages (only the pre-release `driver-1.pave7` has them, without KWin and Xwayland); the Termux release (`0.1.7`) stays as it is until the cut-over. For the notes:
   - Use CI's files (`driver-rpm.yml`, `mesa-rpm.yml`) and record their SHA-256, not those built on the phone. The RPMs are unsigned. KWin and Xwayland have no CI build yet.
   - Say plainly: not certified (conformance version 0.0.0.0), the full CTS ran with `1.pave7` (3 of 1,036,545 cases fail; say which), tested on one phone, three games and one 3D editor so far (in DroidDeck), issue #1 is open, and the limits below.
   - Plasma needs our KWin, Xwayland and Fedora's `mesa` with patches 0037 and 0137; the driver package alone does not have them.

## Known limits of the driver
- Overlapping viewports in one render pass: the order of the primitives is wrong (LESSONS). And a primitive whose vertices name different viewports is not drawn at all.
- Triangles drawn as lines or points (`VK_POLYGON_MODE_LINE`, `POINT`) come out filled if the program has a geometry shader of its own, or while transform feedback is active (tested 2026-12-25). Our own polygon mode shader takes the place of the geometry shader, and there is only one.
- A single patch, or a draw with a geometry shader, that needs more than its heap (64 MiB, 128 MiB) draws nothing.
- Kernels with a kbase uAPI below 1.35 lose the device when the geometry of a render pass does not fit in 1 GiB.
- Off, because nobody wrote them: `multiviewTessellationShader`, `multiviewGeometryShader`, `primitiveTopologyPatchListRestart`, `pipelineStatisticsQuery`, subgroup operations outside of fragment and compute shaders.

## Open bugs
| Bug | State |
|---|---|
| A render pass with overlapping viewports draws their primitives in the wrong order | LESSONS; no program known that does it |
| More than 512 MiB of geometry in one render pass, while other programs start on the GPU: rarely a lost device | LESSONS; behind the firmware's interface |
| KWin composites about 44 % slower on OpenGL ES 3.1 | Worked around: drirc keeps `kwin_wayland` on ES 2.0 (patch 0066). Cause unknown. Phase 7 |
| Fatal queue fault 0x88 with a slow full-screen client on a Pave build without fence waiting | 4 of 4 then, not reproduced since; cause unknown |
| **Issue #1: reboot or kernel panic on a Mali-G615 tablet under long Zink load** | Plan §6.11. Not reproduced here in two 30-minute runs; questions asked 2026-12-18, waiting for the reporter |
| Android's SystemUI grew to 8.5 GB after GPU test runs (2026-12-16) | Not reproduced; cause unknown. Before and after the full CTS (2026-12-25): 472 and 598 MB, no such growth. Check it after every GPU run |
| Steam's menu took up to 3.6 GB of graphics memory while it drew without a pause, right after Half-Life 2 (2026-12-24, 20:55) | Not reproduced the same evening in about 25 minutes: home, library and game page, by touch and by buttons, after Half-Life 2 at 47 C and after How to Fish. It stayed under 0.65 GB. All of it was freed when the picture stood still. Cause unknown, ours or zink's |
| Flat values are wrong on triangles drawn as lines or points (`VK_POLYGON_MODE_LINE`, `POINT`): every edge and point takes the value of its own vertex, Vulkan wants the one of the triangle's first vertex | Found 2026-12-25 with a throwaway test, right on lavapipe. No case of our CTS samples fails because of it. Our polygon mode shader (`build_polygon_mode_gs()`) copies each vertex as it is; it would have to take flat values from the provoking vertex |
| How to Fish stood still right after its first picture (2026-12-24, 23:15, the first start after a driver import) | Once in 14 starts; 7 with a warm and 6 without a shader cache ran. All threads waited, no GPU fault. In the good runs gamescope's layer next says "Swapchain received new refresh cycle"; here that never came, so it hung while handing pictures to gamescope. Whose fault is open |
| Steam's browser processes ended twice within 4 s and came back by themselves (DroidDeck, 2026-12-24, 18:22, package `33196391`) | Not reproduced. Very probably a crash in Chromium's GPU thread, where ANGLE, zink and our driver run: the second one died 90 ms after linking a row of shader programs. No backtrace, no memory shortage, no kill by Android |
| vkmark's cube in Termux itself: 1,620 fps in Pave's window, 5,600 without a window (2026-12-24) | Not a fault, a lead for Phase 7. The window size hardly matters, so handing pictures to Pave is the limit. The old driver reached 4,500 to 5,000 with 8 images and a present thread, which the new series does not have |
| Steam's store page showed black bars left and right for about 15 s after a dialog closed (evening of 2026-12-24) | Seen once; cause unknown |
| zink keeps finished batches after one stall: 38 instead of 5, until something waits | A flaw in upstream's `post_submit()` (it asks for `last_finished + 1` only), shown with a small GL program on the PC. Holds some 38 frames of memory, so it does not explain the 3.6 GB above |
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

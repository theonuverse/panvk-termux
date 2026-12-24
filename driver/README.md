# PanVK on kbase: the patch series

Patches on upstream Mesa that make PanVK run on Arm's kbase kernel driver (CSF GPUs),
for the Fedora guest. Plan and design: `docs/PLAN-FEDORA-PANVK.md`. The older series for
the Termux package (`patches/mesa`) is separate.

- `mesa.lock`: the upstream commit the series applies to, and why that one.
- `patches/`: `git format-patch` output, one logical change per patch. Written by `export.sh`; do not edit by hand.

## Work on it
```
scripts/driver/fetch.sh     # clone Mesa into build/mesa at mesa.lock, branch pave/<date>
scripts/driver/apply.sh     # apply the series, one commit per patch
# edit and commit in build/mesa (commit message format: plan §6.3)
scripts/driver/export.sh    # write the commits back to patches/ and the table below
PW_SSH=... scripts/driver/phone-sync.sh   # copy the tree's state to the phone
```

> **Patches 0037 (`egl/wayland`) and 0137 (`egl/x11`) are not in the Vulkan driver package.** `pave-mesa-vulkan-panvk` is built with
> `-Dgallium-drivers= -Degl=disabled`, so it has no EGL code. They fix Fedora's own `libEGL` and ship in the
> rebuilt Fedora `mesa*` packages instead: see [`mesa/`](../mesa/README.md). They stay in this series because they are
> written against, and applied to, the same Mesa tree.

## Package
`pave-mesa-vulkan-panvk` (`rpm/`) is this driver for Fedora aarch64. It installs
`/usr/lib64/pave-mesa/libvulkan_panfrost.so` and its ICD file
`/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`, and leaves Fedora's Mesa alone.
CI builds it (`.github/workflows/driver-rpm.yml`); release tags attach it to the release.
```
scripts/driver/rpm.sh                             # on aarch64 Fedora, after fetch.sh and apply.sh
dnf install ./pave-mesa-vulkan-panvk-*.rpm        # in the guest
dnf remove pave-mesa-vulkan-panvk
```
`rpm.sh` needs the spec's build dependencies (`dnf builddep rpm/pave-mesa-vulkan-panvk.spec`) and
network. After changing the patches without moving `mesa.lock`, raise `release` in `mesa.lock`.

## DroidDeck (Steam on Android)
[DroidDeck](https://github.com/Droid-Deck/DroidDeck) runs Steam, Proton and the games in an Ubuntu 26.04 inside the app, so the
glibc half does the work. The bionic half draws the app's own screen: DroidDeck 0.8.0085 uses it after an import. Later versions
keep the phone's driver there on a Mali (their change f65910f0).
```
scripts/driver/droiddeck.sh             # on the PC: build/droiddeck/PanVK-Pave-<version>.zip, both halves
scripts/driver/droiddeck.sh haltest     # a small test program for the bionic half
```
In the app (read in the source of 0.8.0085): import the zip under Components, GPU drivers. Then turn **"Mali bridge" and "Mali
(Venus)" off** in Settings. The bridge is on by default on a Mali, it wins over an imported driver, and the import leaves it on.

DroidDeck puts `/dev/mali0` at a `/dev/dri/renderD*` path and says so in `DD_DRM_STANDIN`. Only then the driver names that
device in `VK_EXT_physical_device_drm` (patch 0138, the owner's decision of 2026-12-24): without it gamescope takes no GPU
buffers from games, and their windows stay black.

Checked on 2026-12-24 (Mali-G1-Ultra, from a test folder, nothing installed): the glibc half reports the same as the installed
`1.pave6` and passes a sample of 3,534 CTS cases without a failure (1,266 pass, the others are not supported); in gamescope
3.16.31, with DroidDeck's device path rebuilt, `vkcube` runs on Wayland and on X11 through gamescope's WSI layer. The bionic
half loads through Android's HAL entry and the GPU writes correctly.

The first package crashed DroidDeck as soon as Steam was opened: the bionic half could not read the layout of Android's screen
buffers. Patches 0139 and 0140 fix that, and `haltest` now goes through the swapchain steps too (six buffers in three formats,
all pixels right; the old package crashes there as the app did). The second package did not crash but
showed nothing: since Android 16 the loader asks for the buffer usage through `vkGetPhysicalDeviceImageFormatProperties2` first.
The third one also shows 60 right frames through Android's own loader and a real window. Games in DroidDeck itself: see Half-Life below.

DroidDeck draws Steam's menu on the CPU when the driver is an open one on a Mali. With drawing on the GPU switched on, the phone
ran out of memory within seconds: the driver gave every texture that a browser may draw to with several samples 27 to 30 times
its memory. Patch 0141 fixes that (20 test textures: 621 MB before, 21 MB after). In
Steam the browser process stayed under 0.8 GB in a run of 40 s (3.7 GB after 4 s before).

On a Mali, DroidDeck starts Steam with `--disable-gpu-compositing`, also with this driver. The line `DD_STEAM_SOFT_COMPOSITING=0` in the file
`Android/data/<app>/files/droiddeck-env` turns the GPU on again: Steam's menu went from 8 to 19 fps to 120 to 132 while scrolling
(Mali-G1-Ultra, 144 Hz, 2026-12-24).

**Half-Life** (Windows build, DroidDeck-Proton, OpenGL through Zink; same day): 270 s of a new single-player game ran at 124 fps on average, 110 to
142 per 10 s, and 99.6 % of the frames came one or two refreshes after the one before. The game stayed at 720 to 751 MB, and
the battery went from 36.0 to 39.4 C. "Create server" ended the game once with glibc's `realloc(): invalid old size`. With the same
driver, and Steam networking chosen, a server runs. So it is probably not the driver: single-player maps load too, and this driver with
Zink shows no memory error under ASan in a similar test program (on a PC, without the kbase back end).

**32-bit DirectX games** need `VK_EXT_map_memory_placed`: Wine must get graphics memory below 4 GB, and without the extension it
answers DXVK with an error. Patches 0143 to 0145 add it on Mali's kernel driver.

**Half-Life 2** (32-bit, Direct3D 9 through DXVK, same day) closed 0.3 s after its window opened with the driver before these
patches, and runs with them. Ten minutes: 81 fps on average (63 to 103) with the battery at 43 to 45 C, about 42 fps in heavy scenes, where one
CPU core does nothing but run the game's main thread. At 48.5 C it is 54 fps: the phone then lets that thread run at 2.1 GHz on
average instead of 4.0. The game takes 1.6 GB, all GPU memory together was at most 2.2 GB.

**How to Fish** (64-bit, Unity, Direct3D 11 through DXVK, same day) runs at 61 to 69 fps in its menu, battery 42 to 43 C. Its start option
`-force-d3d12` does nothing: DXVK still draws it, so it is no test for Direct3D 12.

After every import DroidDeck translates the shaders of the installed games again in the background, with four processes at full load: the
battery went past 46 C on the home screen. It stops when the app is ended; whether it ends by itself was not waited for.

**Direct3D 12** (vkd3d-proton) needed two features that the driver could do but did not have. `robustImageAccess2` was only not
switched on (patch 0146): without it vkd3d-proton refuses the device, and the program says it found no graphics card. And a vertex
shader that writes the layer needs `shaderOutputViewportIndex` as well, or the pipeline is refused with 0x80070057 (patch 0147).
**Wicked Engine** (Steam app 1967460, free, 591 MB, needs Direct3D 12; same day) runs with them and refuses no pipeline: its scene Sponza is
drawn right at 16 fps (2772x1280, default effects, battery 38 to 43 C in two minutes), a burning figure at 80 fps. All its graphics memory was
at most 1.5 GB and did not grow; 2.1 GB stayed free. In its window the red book opens the log: red lines are errors.

**Seen once: Steam closes itself about two seconds after its start** (DroidDeck 0.8.0085, 2026-12-24, 21:29 to 21:37: 6 of 6 starts, with the driver that had
worked before). gamescope ended without an error while Steam's start script still ran. The next start had `DD_SPAWN_DAEMONS=0` in `droiddeck-env`, which keeps
DroidDeck from giving programs an Android process of their own, and Steam ran. Since then it starts without that line too (4 of 4). So the cause is not known; the session
before the failures had been killed. If it comes back: that line for one start, then take it out again, because Android may end Steam for having too many processes.

Known: a screenshot in plain gamescope crashes it. It asks for memory that is both coherent and cached, which this GPU does not
have, and uses the missing type unchecked. DroidDeck's own gamescope checks it, so there only the screenshot should fail.

## Patches
<!-- patches -->
| Patch | Subject |
|---|---|
| [0001](patches/0001-meson-add-the-panfrost-kmds-option.patch) | meson: add the panfrost-kmds option |
| [0002](patches/0002-panfrost-kmod-add-the-kbase-uAPI-headers.patch) | panfrost/kmod: add the kbase uAPI headers |
| [0003](patches/0003-panfrost-kmod-add-the-kbase-back-end-part-1-the-devi.patch) | panfrost/kmod: add the kbase back-end, part 1: the device |
| [0004](patches/0004-panfrost-kmod-let-back-ends-unmap-BOs.patch) | panfrost/kmod: let back-ends unmap BOs |
| [0005](patches/0005-panfrost-kmod-add-the-kbase-back-end-part-2-memory.patch) | panfrost/kmod: add the kbase back-end, part 2: memory |
| [0006](patches/0006-panfrost-kmod-add-the-kbase-sync-provider.patch) | panfrost/kmod: add the kbase sync provider |
| [0007](patches/0007-panfrost-kmod-add-generic-CSF-primitives-implemented.patch) | panfrost/kmod: add generic CSF primitives, implemented by panthor |
| [0008](patches/0008-panvk-csf-move-kernel-ring-submission-into-its-own-f.patch) | panvk/csf: move kernel-ring submission into its own file |
| [0009](patches/0009-panfrost-kmod-kbase-sync-read-the-clock-once-for-a-p.patch) | panfrost/kmod: kbase sync: read the clock once for a poll timeout |
| [0010](patches/0010-panfrost-kmod-add-the-kbase-CSF-primitives.patch) | panfrost/kmod: add the kbase CSF primitives |
| [0011](patches/0011-panfrost-kmod-kbase-ACE-Lite-is-not-coherent-for-GPU.patch) | panfrost/kmod: kbase: ACE-Lite is not coherent for GPU writes |
| [0012](patches/0012-panfrost-kmod-let-user-ring-command-streams-reach-sy.patch) | panfrost/kmod: let user-ring command streams reach sync objects |
| [0013](patches/0013-panvk-csf-share-submission-planning-between-the-subm.patch) | panvk/csf: share submission planning between the submit models |
| [0014](patches/0014-panvk-csf-system-scope-for-shared-syncs-on-user-ring.patch) | panvk/csf: system scope for shared syncs on user-ring back-ends |
| [0015](patches/0015-panvk-csf-add-the-user-ring-submission-back-end.patch) | panvk/csf: add the user-ring submission back-end |
| [0016](patches/0016-panvk-enumerate-kbase-devices-physical-devices-witho.patch) | panvk: enumerate kbase devices, physical devices without DRM |
| [0017](patches/0017-panfrost-kmod-add-repeated-mappings-and-has_explicit.patch) | panfrost/kmod: add repeated mappings and has_explicit_va |
| [0018](patches/0018-panvk-kernel-assigned-GPU-VAs-on-v10-when-the-kmod-r.patch) | panvk: kernel-assigned GPU VAs on v10+ when the kmod requires them |
| [0019](patches/0019-panvk-enumerate-v14-without-PAN_I_WANT_A_BROKEN_VULK.patch) | panvk: enumerate v14 without PAN_I_WANT_A_BROKEN_VULKAN_DRIVER |
| [0020](patches/0020-panfrost-kmod-add-sync-object-memory-and-CPU-sync-up.patch) | panfrost/kmod: add sync object memory and CPU sync updates for kbase |
| [0021](patches/0021-panvk-csf-keep-the-sync-objects-streams-wait-on-in-C.patch) | panvk/csf: keep the sync objects streams wait on in CS_SYNC memory |
| [0022](patches/0022-panvk-csf-only-the-vertex-tiler-group-uses-the-tiler.patch) | panvk/csf: only the vertex/tiler group uses the tiler heap on kbase |
| [0023](patches/0023-vulkan-no-opaque-fds-for-sync-providers-that-cannot-.patch) | vulkan: no opaque fds for sync providers that cannot make them |
| [0024](patches/0024-panfrost-kmod-let-user-ring-submitters-hold-sync-obj.patch) | panfrost/kmod: let user-ring submitters hold sync objects |
| [0025](patches/0025-panvk-csf-hold-the-sync-objects-of-ring-entries-unti.patch) | panvk/csf: hold the sync objects of ring entries until they retire |
| [0026](patches/0026-panvk-csf-count-ring-room-from-the-start-of-the-line.patch) | panvk/csf: count ring room from the start of the line at CS_EXTRACT |
| [0027](patches/0027-panvk-csf-move-48-bit-and-larger-sync-values-into-ri.patch) | panvk/csf: move 48-bit and larger sync values into ring registers |
| [0028](patches/0028-panfrost-kmod-tell-whether-BOs-can-be-exported.patch) | panfrost/kmod: tell whether BOs can be exported |
| [0029](patches/0029-panvk-only-report-fd-memory-handle-types-the-kmod-ca.patch) | panvk: only report fd memory handle types the kmod can export |
| [0030](patches/0030-panvk-only-LINEAR-for-images-shared-through-DRM-form.patch) | panvk: only LINEAR for images shared through DRM format modifiers on kbase |
| [0031](patches/0031-panfrost-kmod-report-the-process-s-memory-usage-on-k.patch) | panfrost/kmod: report the process's memory usage on kbase |
| [0032](patches/0032-panvk-bound-the-heap-by-the-VA-range-and-budget-from.patch) | panvk: bound the heap by the VA range and budget from kbase's usage |
| [0033](patches/0033-panfrost-kmod-kbase-sync-fail-waits-and-queries-on-a.patch) | panfrost/kmod: kbase sync: fail waits and queries on a dead group |
| [0034](patches/0034-vulkan-device-loss-when-a-sync-provider-fails-with-E.patch) | vulkan: device loss when a sync provider fails with EIO |
| [0035](patches/0035-panvk-csf-check-the-group-state-before-a-ring-submit.patch) | panvk/csf: check the group state before a ring submit |
| [0036](patches/0036-panvk-check-the-device-status-when-a-query-result-is.patch) | panvk: check the device status when a query result is not available |
| [0037](patches/0037-egl-wayland-keep-Zink-when-the-compositor-names-no-u.patch) | egl/wayland: keep Zink when the compositor names no usable render node |
| [0038](patches/0038-panfrost-kmod-kbase-queue-groups-are-one-kernel-grou.patch) | panfrost/kmod: kbase queue groups are one kernel group on uAPI 1.35 and later |
| [0039](patches/0039-panvk-csf-add-PANVK_HANG_WATCH-and-say-which-kbase-e.patch) | panvk/csf: add PANVK_HANG_WATCH and say which kbase error a group died of |
| [0040](patches/0040-panvk-csf-PANVK_HANG_WATCH-prints-the-OOM-counter-of.patch) | panvk/csf: PANVK_HANG_WATCH prints the OOM counter of every subqueue |
| [0041](patches/0041-panvk-csf-refuse-PANVK_TILER_MAX_CHUNKS-below-2-repo.patch) | panvk/csf: refuse PANVK_TILER_MAX_CHUNKS below 2, report tiler heap peak |
| [0042](patches/0042-vulkan-runtime-add-vk_texcompress_bcn-a-compute-deco.patch) | vulkan/runtime: add vk_texcompress_bcn, a compute decoder for BC1-BC7 |
| [0043](patches/0043-panvk-emulate-the-BC-formats-with-a-hidden-decoded-p.patch) | panvk: emulate the BC formats with a hidden decoded plane |
| [0044](patches/0044-panvk-keep-emulated-BC1-as-ASTC-4x4-with-panvk_bcn_l.patch) | panvk: keep emulated BC1 as ASTC 4x4 with panvk_bcn_lowmem |
| [0045](patches/0045-vulkan-runtime-BC1-to-ASTC-transcoder-the-search-by-.patch) | vulkan/runtime: BC1 to ASTC transcoder, the search by subgroups and pruned |
| [0046](patches/0046-panvk-keep-emulated-BC4-BC5-as-R8-RG8-with-panvk_bcn.patch) | panvk: keep emulated BC4/BC5 as R8/RG8 with panvk_bcn_lowmem |
| [0047](patches/0047-vulkan-runtime-BC1-to-ASTC-transcoder-without-shared.patch) | vulkan/runtime: BC1 to ASTC transcoder without shared memory or barriers |
| [0048](patches/0048-panfrost-the-AFRC-row-stride-covers-a-partial-last-p.patch) | panfrost: the AFRC row stride covers a partial last paging tile |
| [0049](patches/0049-panvk-PANVK_AFRC_RATE-AFRC-for-render-targets-as-a-t.patch) | panvk: PANVK_AFRC_RATE, AFRC for render targets as a test knob |
| [0050](patches/0050-vulkan-runtime-BCn-fragment-decoders-vk_texcompress_.patch) | vulkan/runtime: BCn fragment decoders, vk_texcompress_bcn_render() |
| [0051](patches/0051-panvk-BC2-BC3-BC7-in-AFRC-with-panvk_bcn_lowmem-drir.patch) | panvk: BC2/BC3/BC7 in AFRC with panvk_bcn_lowmem, drirc panvk_bcn_afrc_bpp |
| [0052](patches/0052-panvk-PANVK_DEBUG-bcn-the-emulated-BC-images-memory-.patch) | panvk: PANVK_DEBUG=bcn, the emulated BC images' memory by path |
| [0053](patches/0053-panvk-emulated-BC-blocks-in-a-linear-plane-not-64K-i.patch) | panvk: emulated BC blocks in a linear plane, not 64K interleaved |
| [0054](patches/0054-panfrost-kmod-kbase-sync-a-timeline-wait-on-point-0-.patch) | panfrost/kmod: kbase sync, a timeline wait on point 0 is a binary wait |
| [0055](patches/0055-panvk-keep-the-XFB-layout-of-VS-and-GS-shaders-in-pa.patch) | panvk: keep the XFB layout of VS and GS shaders in panvk_shader |
| [0056](patches/0056-panvk-passthrough-GS-for-a-VS-with-transform-feedbac.patch) | panvk: passthrough GS for a VS with transform feedback |
| [0057](patches/0057-panvk-PANVK_XFB_WIP-exposes-VK_EXT_transform_feedbac.patch) | panvk: PANVK_XFB_WIP exposes VK_EXT_transform_feedback for compile tests |
| [0058](patches/0058-panvk-csf-run-transform-feedback-on-the-GS-path-coun.patch) | panvk/csf: run transform feedback on the GS path: count, prefix sum, pre-GS |
| [0059](patches/0059-panvk-csf-transform-feedback-counter-buffers-and-vkC.patch) | panvk/csf: transform feedback counter buffers and vkCmdDrawIndirectByteCount |
| [0060](patches/0060-panvk-csf-transform-feedback-and-primitives-generate.patch) | panvk/csf: transform feedback and primitives generated queries |
| [0061](patches/0061-panvk-expose-VK_EXT_transform_feedback-and-primitive.patch) | panvk: expose VK_EXT_transform_feedback and primitives generated query |
| [0062](patches/0062-panvk-geometry-shaders-and-transform-feedback-on-by-.patch) | panvk: geometry shaders and transform feedback on by default for v10+ |
| [0063](patches/0063-panvk-csf-zero-the-transform-feedback-offsets-on-the.patch) | panvk/csf: zero the transform feedback offsets on the GPU, refresh all query reports |
| [0064](patches/0064-poly-panvk-csf-dedicated-primitives-generated-query-.patch) | poly, panvk/csf: dedicated primitives generated query counter |
| [0065](patches/0065-panvk-csf-first-vertex-and-first-instance-of-indirec.patch) | panvk/csf: first vertex and first instance of indirect draws on the GS path |
| [0066](patches/0066-panvk-keep-KWin-on-OpenGL-ES-2.0-through-drirc.patch) | panvk: keep KWin on OpenGL ES 2.0 through drirc |
| [0067](patches/0067-panvk-clip-cull-distances-polygon-modes-and-multiple.patch) | panvk: clip/cull distances, polygon modes and multiple viewports |
| [0068](patches/0068-panvk-load-cube-attachments-as-2D-arrays.patch) | panvk: load cube attachments as 2D arrays |
| [0069](patches/0069-pan-kmod-panvk-zeroed-memory-from-kbase-unless-nobod.patch) | pan/kmod, panvk: zeroed memory from kbase unless nobody needs it |
| [0070](patches/0070-pan-kmod-panvk-csf-the-poly-heap-takes-memory-when-i.patch) | pan/kmod, panvk/csf: the poly heap takes memory when it is used |
| [0071](patches/0071-panvk-decode-zero-initialized-BC-images.patch) | panvk: decode zero-initialized BC images |
| [0072](patches/0072-panvk-transform-feedback-of-adjacency-draws-without-.patch) | panvk: transform feedback of adjacency draws without a geometry shader |
| [0073](patches/0073-panvk-csf-a-short-setup-kernel-for-indirect-geometry.patch) | panvk/csf: a short setup kernel for indirect geometry shader draws |
| [0074](patches/0074-panvk-csf-poly-heap-per-queue-and-for-large-direct-d.patch) | panvk/csf: poly heap per queue, and for large direct draws |
| [0075](patches/0075-panvk-csf-barriers-for-the-transform-feedback-stage.patch) | panvk/csf: barriers for the transform feedback stage |
| [0076](patches/0076-panvk-csf-geometry-path-kernels-for-16-wide-warps.patch) | panvk/csf: geometry path kernels for 16-wide warps |
| [0077](patches/0077-poly-the-dummy-primitive-stays-out-of-transform-feed.patch) | poly: the dummy primitive stays out of transform feedback |
| [0078](patches/0078-panvk-csf-cull-by-the-primitive-that-is-rasterized.patch) | panvk/csf: cull by the primitive that is rasterized |
| [0079](patches/0079-panvk-the-polygon-mode-belongs-in-the-shader-cache-k.patch) | panvk: the polygon mode belongs in the shader cache key |
| [0080](patches/0080-panvk-the-vertex-shader-s-viewport-index-takes-effec.patch) | panvk: the vertex shader's viewport index takes effect |
| [0081](patches/0081-panvk-decode-BC-uploads-straight-from-memory-drop-un.patch) | panvk: decode BC uploads straight from memory, drop unread blocks |
| [0082](patches/0082-panvk-emulated-BC4-BC5-UNORM-in-AFRC-at-panvk_bcn_af.patch) | panvk: emulated BC4/BC5 UNORM in AFRC at panvk_bcn_afrc_bpp=8 |
| [0083](patches/0083-panvk-emulated-BC6H-UFLOAT-in-RGB9E5-with-panvk_bcn_.patch) | panvk: emulated BC6H UFLOAT in RGB9E5 with panvk_bcn_lowmem |
| [0084](patches/0084-panvk-panvk_bcn_lowmem-BC1-images-no-longer-keep-the.patch) | panvk: panvk_bcn_lowmem BC1 images no longer keep their blocks |
| [0085](patches/0085-panvk-vulkan-runtime-name-the-targets-of-the-BC-tran.patch) | panvk, vulkan/runtime: name the targets of the BC transcodes |
| [0086](patches/0086-panvk-panvk_bcn_lowmem-BC4-UNORM-in-ASTC-that-holds-.patch) | panvk: panvk_bcn_lowmem BC4 UNORM in ASTC that holds the blocks |
| [0087](patches/0087-panvk-panvk_bcn_lowmem-BC5-and-BC4-SNORM-in-EAC-next.patch) | panvk: panvk_bcn_lowmem BC5 and BC4 SNORM in EAC next to the blocks |
| [0088](patches/0088-panvk-panvk_bcn_lowmem-BC6H-UFLOAT-in-ASTC-HDR.patch) | panvk: panvk_bcn_lowmem BC6H UFLOAT in ASTC HDR |
| [0089](patches/0089-panvk-panvk_bcn_lowmem-BC2-and-BC3-in-ASTC-next-to-t.patch) | panvk: panvk_bcn_lowmem BC2 and BC3 in ASTC next to the blocks |
| [0090](patches/0090-panvk-panvk_bcn_lowmem-BC7-in-ASTC-next-to-the-block.patch) | panvk: panvk_bcn_lowmem BC7 in ASTC next to the blocks |
| [0091](patches/0091-panvk-AFRC-at-16-bits-per-texel-by-default-with-panv.patch) | panvk: AFRC at 16 bits per texel by default with panvk_bcn_lowmem |
| [0092](patches/0092-panvk-vulkan-runtime-the-BC-decode-writes-the-blocks.patch) | panvk, vulkan/runtime: the BC decode writes the blocks an image keeps |
| [0093](patches/0093-panvk-emulated-BC-images-without-page-rounding.patch) | panvk: emulated BC images without page rounding |
| [0094](patches/0094-panvk-panvk_bcn_lowmem-takes-AFRC-only-where-it-fits.patch) | panvk: panvk_bcn_lowmem takes AFRC only where it fits |
| [0095](patches/0095-panvk-PANVK_DEBUG-bcn_measure_native_wrong_colours.patch) | panvk: PANVK_DEBUG=bcn_measure_native_wrong_colours |
| [0096](patches/0096-pan-kmod-kbase-memory-whose-size-changes-behind-a-fi.patch) | pan/kmod: kbase, memory whose size changes behind a fixed address |
| [0097](patches/0097-vulkan-runtime-draw-decoded-BC-texels-into-an-attach.patch) | vulkan/runtime: draw decoded BC texels into an attachment |
| [0098](patches/0098-panvk-panvk_bcn_pack-the-exact-decode-of-BC-images-i.patch) | panvk: panvk_bcn_pack, the exact decode of BC images in packed AFBC |
| [0099](patches/0099-vulkan-runtime-BC4-and-BC5-values-with-fewer-steps.patch) | vulkan/runtime: BC4 and BC5 values with fewer steps |
| [0100](patches/0100-vulkan-runtime-panvk-the-BC-decode-writes-whole-bloc.patch) | vulkan/runtime, panvk: the BC decode writes whole blocks to memory |
| [0101](patches/0101-panvk-missing-channels-of-emulated-BC-images-outside.patch) | panvk: missing channels of emulated BC images outside of the image |
| [0102](patches/0102-vulkan-runtime-panvk-exact-BC1_RGB-and-BC6H-without-.patch) | vulkan/runtime, panvk: exact BC1_RGB and BC6H without an alpha channel |
| [0103](patches/0103-panvk-colour-transform-for-packed-BC6H-images-too.patch) | panvk: colour transform for packed BC6H images too |
| [0104](patches/0104-panvk-a-fair-native-reference-for-scenes-with-cut-ou.patch) | panvk: a fair native reference for scenes with cut-outs |
| [0105](patches/0105-panvk-place-the-dummy-sampler-where-linked-pipelines.patch) | panvk: place the dummy sampler where linked pipelines read it |
| [0106](patches/0106-vulkan-runtime-bcn-BC6H-to-ASTC-HDR-without-wrong-co.patch) | vulkan/runtime/bcn: BC6H to ASTC HDR without wrong colours |
| [0107](patches/0107-panvk-csf-count-the-runs-of-the-tiler-out-of-memory-.patch) | panvk/csf: count the runs of the tiler out-of-memory handler |
| [0108](patches/0108-panvk-csf-draw-suspended-render-passes-in-parts-too.patch) | panvk/csf: draw suspended render passes in parts too |
| [0109](patches/0109-panvk-csf-fill-the-spill-image-of-multisampled-to-si.patch) | panvk/csf: fill the spill image of multisampled to single-sampled passes |
| [0110](patches/0110-panvk-csf-draw-in-parts-from-512-MiB-of-geometry-on-.patch) | panvk/csf: draw in parts from 512 MiB of geometry on, not from 128 MiB |
| [0111](patches/0111-panvk-csf-a-vertex-shader-with-a-loop-must-not-read-.patch) | panvk/csf: a vertex shader with a loop must not read a missing index buffer |
| [0112](patches/0112-panvk-csf-one-thread-local-storage-for-the-device.patch) | panvk/csf: one thread local storage for the device |
| [0113](patches/0113-panfrost-clc-64-bit-pointers-in-the-kernels-until-th.patch) | panfrost/clc: 64-bit pointers in the kernels until they are lowered |
| [0114](patches/0114-poly-let-a-driver-tessellate-a-draw-in-parts.patch) | poly: let a driver tessellate a draw in parts |
| [0115](patches/0115-libpan-share-the-heap-and-vertex-fetch-code-of-the-g.patch) | libpan: share the heap and vertex fetch code of the geometry kernels |
| [0116](patches/0116-panvk-csf-tessellation-shaders.patch) | panvk/csf: tessellation shaders |
| [0117](patches/0117-poly-panvk-csf-run-geometry-shaders-that-write-memor.patch) | poly, panvk/csf: run geometry shaders that write memory once |
| [0118](patches/0118-panvk-csf-run-vertex-and-evaluation-shaders-that-wri.patch) | panvk/csf: run vertex and evaluation shaders that write memory once |
| [0119](patches/0119-panvk-csf-advertise-tessellationShader.patch) | panvk/csf: advertise tessellationShader |
| [0120](patches/0120-panvk-csf-vertexPipelineStoresAndAtomics-without-an-.patch) | panvk/csf: vertexPipelineStoresAndAtomics without an option |
| [0121](patches/0121-panvk-free-the-shaders-made-on-first-use-with-their-.patch) | panvk: free the shaders made on first use with their own allocator |
| [0122](patches/0122-panvk-csf-early-fragment-tests-keep-a-fragment-from-.patch) | panvk/csf: early fragment tests keep a fragment from writing memory |
| [0123](patches/0123-panvk-put-the-last-part-of-a-fragment-shader-s-compi.patch) | panvk: put the last part of a fragment shader's compile in a function |
| [0124](patches/0124-panvk-csf-depth-bounds-test-in-the-fragment-shader.patch) | panvk/csf: depth bounds test in the fragment shader |
| [0125](patches/0125-panvk-csf-advertise-depthBounds.patch) | panvk/csf: advertise depthBounds |
| [0126](patches/0126-panvk-csf-test-clip-and-cull-distances-without-a-fra.patch) | panvk/csf: test clip and cull distances without a fragment shader |
| [0127](patches/0127-panvk-csf-early-fragment-tests-after-clip-and-cull-d.patch) | panvk/csf: early fragment tests after clip and cull distances |
| [0128](patches/0128-pan-kmod-kbase-imported-memory-is-coherent-between-t.patch) | pan/kmod/kbase: imported memory is coherent between the shader cores |
| [0129](patches/0129-panvk-csf-vkCmdWaitEvents-waits-for-events-that-the-.patch) | panvk/csf: vkCmdWaitEvents waits for events that the host sets |
| [0130](patches/0130-pan-kmod-kbase-copies-of-a-payload-signal-with-their.patch) | pan/kmod/kbase: copies of a payload signal with their original |
| [0131](patches/0131-vulkan-wsi-x11-wait-for-the-GPU-when-the-X-server-ha.patch) | vulkan/wsi/x11: wait for the GPU when the X server has no device |
| [0132](patches/0132-util-u_queue-double-a-full-list-instead-of-adding-8-.patch) | util/u_queue: double a full list instead of adding 8 slots |
| [0133](patches/0133-panvk-csf-shaders-that-write-memory-run-without-a-po.patch) | panvk/csf: shaders that write memory run without a position, and per view |
| [0134](patches/0134-nir-three-passes-that-take-minutes-for-thousands-of-.patch) | nir: three passes that take minutes for thousands of stores |
| [0135](patches/0135-kraid-schedule-keep-the-dependencies-in-lists-not-in.patch) | kraid/schedule: keep the dependencies in lists, not in bitsets |
| [0136](patches/0136-nir-opt_gcm-do-not-move-a-load-above-the-condition-t.patch) | nir/opt_gcm: do not move a load above the condition that guards it |
| [0137](patches/0137-egl-x11-keep-Zink-when-the-X-server-names-no-device.patch) | egl/x11: keep Zink when the X server names no device |
| [0138](patches/0138-panvk-name-the-DRM-node-that-DroidDeck-stands-in-for.patch) | panvk: name the DRM node that DroidDeck stands in for kbase |
| [0139](patches/0139-vulkan-android-find-the-dma-buf-in-a-gralloc-handle.patch) | vulkan/android: find the dma-buf in a gralloc handle |
| [0140](patches/0140-panvk-android-linear-swapchain-buffers-when-gralloc-.patch) | panvk/android: linear swapchain buffers when gralloc tells no layout |
| [0141](patches/0141-panvk-allocate-the-images-of-multisampled-to-single-.patch) | panvk: allocate the images of multisampled to single-sampled passes when used |
| [0142](patches/0142-panfrost-kmod-kbase-read-PANVK_KBASE_SPLIT-once-per-.patch) | panfrost/kmod: kbase: read PANVK_KBASE_SPLIT once per device |
| [0143](patches/0143-panfrost-kmod-kbase-memory-for-CPU-mappings-at-a-giv.patch) | panfrost/kmod: kbase: memory for CPU mappings at a given address |
| [0144](patches/0144-panvk-make-shareable-memory-as-coherent-as-its-memor.patch) | panvk: make shareable memory as coherent as its memory type says |
| [0145](patches/0145-panvk-VK_EXT_map_memory_placed-on-kbase.patch) | panvk: VK_EXT_map_memory_placed on kbase |
| [0146](patches/0146-panvk-advertise-robustImageAccess2-on-v11-and-later.patch) | panvk: advertise robustImageAccess2 on v11 and later |
| [0147](patches/0147-panvk-gl_ViewportIndex-and-gl_Layer-from-vertex-and-.patch) | panvk: gl_ViewportIndex and gl_Layer from vertex and tessellation shaders |
| [0148](patches/0148-panvk-depth-bias-on-triangles-drawn-as-lines-or-poin.patch) | panvk: depth bias on triangles drawn as lines or points |
<!-- /patches -->

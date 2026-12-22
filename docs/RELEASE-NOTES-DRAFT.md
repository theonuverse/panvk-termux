# Release notes (DRAFT, not published; no tag yet)

The old `0.1.7` release stays as it is until the cut-over. Written 2026-12-19, updated 2026-12-22 for the `1.pave4` package.

## pave-mesa-vulkan-panvk (Fedora 45, aarch64)
- File: `pave-mesa-vulkan-panvk-27.0.0~git20261212.e925789d72d-1.pave4.fc45.aarch64.rpm`
- SHA-256 of the phone-built package that was tested below: `1ec4ae1b226597171feb021c439debcc46872792285ce0dbb278262ca7abcb43`. CI (`driver-rpm.yml`) builds the same sources on push; for the release, use the CI file and record its hash here (the 2026-12-19 comparison found CI and phone builds differ only by code generation in `libvulkan_panfrost.so`).
- Vulkan 1.4.370, Mesa 27.0.0-devel on upstream `e925789d72d`, patches 0001 to 0080 (`driver/patches`).
- Target: Mali-G1-Ultra MC12 (Dimensity 9500, arch v14) on the vendor kbase kernel driver.
- Installs `/usr/lib64/pave-mesa/libvulkan_panfrost.so`, `pave_panvk.aarch64.json` and Mesa's drirc defaults in `/usr/share/pave-mesa/drirc.d`; Fedora's Mesa is left alone.

## What is new since `1.pave2` (patches 0067 to 0080)
- **Line and point polygon modes, clip and cull distances, 16 viewports**: DXVK accepts the GPU now.
- **Geometry shaders and transform feedback take a fraction of the memory**: 18 instead of 294 MB in a frame of 64 draws with 4096 triangles, in half the time; many small indirect draws are 4 to 14 % faster (measured against `1.pave3`).
- **Lost devices fixed**: transform feedback of geometry shaders with many primitives, draws without primitives, indirect draws larger than the driver's buffer (these are not drawn now).
- **Wrong results fixed**: captures of geometry shaders that emit nothing for some primitives, and of adjacency draws without a geometry shader; barriers that name only the transform feedback stage; cube attachments that are loaded; memory and BC images that should start as zero.

## What is new since `1.pave1` (patches 0042 to 0066)
- **BC1 to BC7 textures** (`textureCompressionBC`): decoded exactly on the GPU into a hidden plane. A lower-memory path (BC1 to ASTC, BC4/BC5 to R8/RG8) is opt-in with `panvk_bcn_lowmem=true`.
- **Geometry shaders, transform feedback and primitives generated queries** on by default (v10+). Zink now offers OpenGL 3.3 and OpenGL ES 3.1 to programs (was 2.1 / 2.0). `panvk_enable_gs_xfb=false` turns them off.
- **KWin stays on OpenGL ES 2.0**: with ES 3.1 it composites about 44 % slower (cause unknown), so a drirc entry turns the features off for `kwin_wayland` only.
- **Mesa's drirc files are now installed.** The driver reads them from its own data directory, which the first package left out, so no per-program default applied before.
- A kbase sync fix: a binary wait on point 0 is no longer read as reached (a queue-idle hang).

## From `1.pave1` (still true)
- One kernel group per queue group on kbase uAPI 1.35 and later (16-byte USER_IO stride, tiler OOM handler per group). `PANVK_KBASE_SPLIT=1` brings the old split layout back; kernels older than 1.35 use it.
- Incremental rendering works: a render pass larger than the tiler heap no longer kills the device. Heaps need at least 2 chunks (`PANVK_TILER_MAX_CHUNKS` below 2 is raised to 2).
- Debug aids: `PANVK_HANG_WATCH=<s>`, `PANVK_HEAP_STATS=1` (heap size and peak through the uAPI 1.34 ioctl).

## Tested on this package (2026-12-22, Xiaomi 17T Pro, Fedora 45 guest, no `VK_*` overrides)
- CTS 1.4.7.2: half of `transform_feedback` 34,362 pass, 0 fail; all BC cases 4,675 / 0; `geometry` 189 / 0; `query_pool` 473 / 0; zero-initialized memory 472 / 0; `memory` 5,471 / 2 (`dma_heap_memory.shader_access*`, old).
- Another 1/16 sample of all groups on the dev build of the same sources: 53,027 pass, 32 fail, 9 stopped by the GPU watchdog; all 41 fail with `1.pave3` too (multisampled rendering, 16 samples, `descriptor_limits`, `spirv_assembly.constant_data`).
- `tools/gs-test`: 3,040 draws and 2,376 images, 0 wrong.
- To do before a release: Plasma, glmark2, vkmark and the DirectX cubes on this package.

## Tested with `1.pave2` (2026-12-20, the same phone and guest)
- Plasma 6 nested in Pave (2456x1280): KWin on Zink, OpenGL ES 2.0; wallpaper, panel and windows draw.
- glmark2 (Zink, ES 3.1) inside Plasma, 7 scenes: score 239 (`1.pave1`: 256 in the same session). vkmark inside Plasma: 661.
- CTS 1.4.7.2, 1/16 sample: 196 groups, pass 68,761, fail 0, crashed 0, not supported 154,863, warn 0 (21 minutes; the `1.pave1` package: pass 62,988, not supported 160,636, so about 5,800 more cases now run, all passing; results in the guest at `~/cts/out`, the dev runs of this session moved to `~/cts/out.dev-1220`).
- CTS groups for the new features (dev build of the same sources): transform-feedback 1/40 sample 1582 pass, 0 fail; query-pool 33/0; geometry 123 pass, 2 fail (old ones); `transform_feedback.simple.*` 2049 pass, 30 fail (adjacency primitives, below).
- Logcat 0 lines for `MTK_ERROR_BARRIER`, queue dump, `TILER_HEAP_OOM`, device lost; SystemUI 438 MB.

## Caveats
- The RPM is **unsigned** (`dnf` skips the OpenPGP check).
- **Conformance version is 0.0.0.0**: this is not a conformant implementation.
- **Issue #1** (reboot or kernel panic on a Mali-G615 tablet under sustained Zink load) is not settled.
- A geometry shader draw that needs more than 128 MiB between its kernels is not drawn if it is indirect or uses primitive restart.
- `vkCmdWaitEvents` with only `HOST` in `srcStageMask` does not wait.
- 17 `query_pool.occlusion_query.copy_reset_results_*size_64*with_availability*` CTS failures predate this series (not in the 1/16 sample).
- **Patch 0037 (`egl/wayland`) is not in this RPM.** It ships in the rebuilt Fedora `mesa*` packages (`mesa/`, `mesa-26.3.2-2.fc45.pave1`).
- Only 1/16 CTS samples were run, not the full list. Of DirectX only our own test cubes (`tools/dxcube`, DXVK and vkd3d) have run, no game.

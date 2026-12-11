# Vulkan CTS on the phone (state 2026-12-11)

Goal: PanVK on the Dimensity 9500 (Mali-G1-Ultra, arch v14, kbase) passes the Vulkan 1.4 CTS and runs DXVK / VKD3D-Proton. Certification is not a goal.

## How to run it
- Build: `tools/cts/build.sh` (CTS 1.4.7.2 in `~/vk-cts/src`, sources fetched with `external/fetch_sources.py`; NDK r30, headless Vulkan target with the Linux platform sources, API 30, `bionic_assert.h`, empty libpthread/librt stubs). Output `~/vk-cts/build/external/vulkancts/modules/vulkan/deqp-vk`; strip it and stage it with `vulkan/`, `vk-default.txt`, `vk-default/`, `vk-fraction-mandatory-tests.txt` into `~/cts` in Termux (push through `/data/local/tmp`, Termux copies it).
- Run in Termux: `tools/cts/run_all.sh [group ...]`, resumable, one deqp process per group, a dying case is recorded in `out/<group>/crashes.txt`. `CTS_FRACTION=0,16` is a 1/16 sample (about 25 minutes for all 196 groups; the full list is 1.69 M cases, about 3-4 hours). `CTS_ICD=<json>` picks another driver library. Termux's loader reads `VK_DRIVER_FILES`, not only `VK_ICD_FILENAMES`.
- Test a new driver build next to the package: copy the library to `~/cts/libpanvk_x.so` plus an ICD json with its path; do not overwrite the installed library.
- Driver: `scripts/prepare-tree.sh` then `scripts/build-driver.sh`. Check the exit status of prepare-tree (it stops on patch offsets, "PATCH-DRIFT"); generate new patches on a tree that has only the patches sorting before them.

## Patches made from CTS results (patches/mesa)
0191 BC emulation exact by default (lossy modes opt-in), 0192 memory budget is per process, 0193 no `bufferDeviceAddressCaptureReplay` on kbase.

## Results
- Full `api` group (267 k cases) on the 0191 build: 1 failure, `api.driver_properties.conformance_version` (conformance version stays 0.0.0.0; left failing on purpose).
- 1/16 sample over all 196 groups on the 0193 build: pass 77,763, fail 339, not supported 146,187, crashed 1. No GPU hang or DeviceLost in any run.

## Open failures (sample counts)
1. `synchronization` + `synchronization2`, 276: all are `*_read_image_geometry` (a geometry shader doing `imageLoad` of a storage image). Not a sync bug: every sync primitive fails the same way; vertex/fragment reads and geometry stores pass. Geometry shaders run as a lowered compute job (`panvk_nir_lower_gs.c`, `gpu_prerast`); cause not found. Repro: `dEQP-VK.synchronization.op.single_queue.barrier.write_copy_buffer_to_image_read_image_geometry.image_128x128_r8_unorm`. Low impact for games.
2. `pipeline/fast-linked-library` 51 (multisample wrong in fast-linked graphics pipeline libraries) and `pipeline/pipeline-library` 9 (interface matching, float16, independent sets). DXVK uses `VK_EXT_graphics_pipeline_library`; if no fix, stop advertising it (costs compile stutter only).
3. `renderpasses` 3 (`renderpass1.suballocation.multisample_resolve`), `wsi` 1 crash (`wsi.headless.maintenance1.deferred_alloc.mailbox.bind_image`).

## Not supported on purpose (optional features)
Sparse residency, dedicated transfer/compute queues, `VK_EXT_filter_cubic`, ASTC 3D, `indirectMemoryToImageCopy`, some format combinations. For DX: no `fragmentShaderInterlock`, `sampleLocations`, `KHR_fragment_shading_rate`, `shaderFloat64`; no ray tracing (the G1-Ultra has the hardware unit, Mesa has no support for it), no mesh shaders. Goal order: DX11 (DXVK), DX12 12.0/12.1 (VKD3D-Proton), then Ultimate. Nothing of DXVK/VKD3D-Proton has been run yet (needs Wine plus an x86 layer in the Fedora guest).

## Next
Fix 2 and 3 first, re-run the sample (`CTS_FRACTION=0,16`), then the full run overnight; measure vkmark before/after (not done since the patches); `scripts/build-package.sh` to ship 0191-0193 (they are only beside the package in `~/cts` now).

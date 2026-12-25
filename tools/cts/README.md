# Vulkan CTS on the phone

Goal: at least 99.5 % of the Vulkan 1.4 cases that run pass on the Mali-G1-Ultra, with no crash and no lost device (plan §6.9, E9). Certification is not a goal.

## Results
**The installed driver package `1.pave6`, 2026-12-24:** every 64th case and all 6,389 BC cases, 56,525 together: 20,010 pass, **0 fail**, 36,515 not supported, no crash. The same with the package built on the phone and with CI's. (The cases of `wsi.wayland` need a running Pave or Plasma, else they count as not supported.)

**CI's package `1.pave7` (patches 0001 to 0148), 2026-12-25, unpacked beside the installed one:** the same 56,525 cases, with Plasma open: 20,057 pass, **0 fail**, 36,468 not supported. Case by case the same as `1.pave6`, but 53 that were skipped before now pass (mostly the layer written by a vertex shader, some `wayland` cases because a display was there). A new sixteenth, 200,909 cases that no sample had before: 67,573 pass, **1 fail**, 133,335 not supported, no crash. The one is `api.driver_properties.conformance_version` and stays: it wants the number of an official certification, and the driver says 0.0.0.0 because it has none. `dxbc11 first`, `dxbc11 check`, `dxbc12` and `dxfeat11`: 0 wrong.

**The DroidDeck package `f80a5b32` (patches 0001 to 0145, glibc half), 2026-12-24:** the same 56,525 cases, each with the same result as `1.pave6` from CI: 20,004 pass, **0 fail**, 36,521 not supported. All 6,736 cases about memory (mapping, `map2`, placed maps, external memory): 5,625 pass, **0 fail**. `tools/ir-test/run.sh ms2ss`: 96 of 96 right.

**Its successor `005fc7c5` (patches 0001 to 0147, glibc half), 2026-12-24**, only what the two new patches touch: all 96,080 cases about robustness: 39,856 pass, **0 fail** (every twelfth ran with patch 0146 alone). All cases about viewport index and layer plus every 14th about draws, tessellation, geometry, transform feedback, multiview and dynamic state, 13,533 together: 5,884 pass, **1 fail**, 7,648 not supported. The one that fails did so before: `draw.renderpass.depth_bias.depth_bias_triangle_list_line` (and `_point`, which was not in the sample); they are outside of the 1/64 and 1/16 samples. Our own tests: `tools/gfx-test/run.sh vport` 30, `view` 720 and `gs` 1,008 right, 0 wrong.

**Patch 0148 (depth bias on triangles drawn as lines or points), 2026-12-25**, a bionic build over adb, not the package: all 8,569 cases with `depth_bias` in their name: 2,995 pass, **0 fail**. 29,798 more about depth range, depth clamp, polygon modes, draws, rasterization, geometry, tessellation, transform feedback and multiview: 7,032 pass, **0 fail**. So the failure above is gone (four cases had it: triangles and patches, as lines and as points). Our own tests: `tools/gfx-test bias` 2,600 (`-n 6`), `gs` 1,008, `view` 720 and `vport` 30 right, 0 wrong. `tess` has the same 0 wrong in the 711 cases that ran; the whole test takes more than two minutes.

**The development build of the same sources, 2026-12-23 and 24:**

| What | Pass | Fail | Not supported |
|---|---|---|---|
| Every 16th case of all groups: 200,809 cases, before the last commits (the groups they touch ran again) | 61,402 | **0** | 139,407 |
| All 1,602 `spirv_assembly.*constant_data*` cases | 1,602 | **0** | 0 |
| Synchronization, events, external memory, fences: 37,539 cases | 17,681 | **0** | 19,858 |
| Stores in vertex shaders, robustness, subgroups, multiview: 31,250 cases | 22,098 | **0** | 9,152 |
| Depth bounds, early tests, clip and cull distances: 33,701 cases | 12,396 | **0** | 21,305 |
| `wsi.xcb` in Plasma (our Xwayland) / on Termux:X11: 4,029 cases each | 280 / 296 | **0** | 3,749 / 3,733 |
| Another 64th and more of robustness, `ssbo`, compute, tessellation, with patch 0136: 59,523 cases | 18,824 | **0** | 40,699 |

- **Which sixteenths are done:** the guest's `~/cts/dev/lists/vkuniq` holds every case once; `awk 'NR%16==5'` ran on 2026-12-23, `==6` on 2026-12-25 with `1.pave7`. Take `==7` next.
- **The full list (3,212,943 cases) has never been run.** The owner put it off on 2026-12-24: ask first. About 3.5 to 5 hours with two programs at once, estimated from the sample. `run_all.sh` skips groups that have a `DONE` in `~/cts/out`: rename an old `out` before.
- **Eight cases fail because of errors in the test itself:** `renderpasses.dynamic_rendering.*.local_read.max_remapped_attachments_with_gap_write_*` read cached memory without invalidating it. Leave them out (they can take 4 GB of memory), or run them with `PANVK_DEBUG=no_wb_mmap`: they pass then.
- With `panvk_bcn_lowmem` 511 BC cases fail: that mode changes colours and the CTS compares exactly. It is off by default.
- **Not supported on purpose:** sparse resources, separate transfer and compute queue families, `VK_EXT_filter_cubic`, 3D ASTC, ray tracing, mesh shaders, `shaderFloat64` (D-0025, optional).
- The CTS draws little. Errors with many primitives are found by `tools/gs-test/run.sh check` and `raster` and by `tools/gfx-test`, errors in a pipeline's first picture by `dxbc11 first` (`tools/dxcube`).

## How to run it
In the Fedora guest, CTS 1.4.7.2 in `~/cts` (built by `build-guest.sh`):
- **A list of cases:** `~/cts/one.sh <name> <list>` (`one.sh`), results in `~/cts/dev/<name>`. `MESA_SHADER_CACHE_DISABLE=true` saves memory and disk.
- **At most two test programs at once, always with the memory watcher** (`memlog.sh <log>`): one bad case can fill the memory, and Android then ends Termux with everything in it.
- **Which driver:** the dev driver, or the installed one with `CTS_ICD=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`. An empty `CTS_ICD=` means the dev driver.
- **Whole groups:** `sh run_all.sh --guest [group ...]`, resumable, one process per group; a case that dies is written to `out/<group>/crashes.txt`. `CTS_FRACTION=0,16` takes every 16th case.
- **The BC formats:** `tools/bcn-test/cts.sh <name>`.

In Termux (the old series): `build.sh`, then `run_all.sh`.

**Over adb, without the guest and its password:** a bionic `deqp-vk` lies in `/data/local/tmp/cts` on the phone. It needs a bionic build of the driver with the usual ICD entry points (not the Android HAL one) and Termux's Vulkan loader with its libraries in one folder: `LD_LIBRARY_PATH=<folder> VK_DRIVER_FILES=<icd.json> ./deqp-vk --deqp-vk-library-path=<folder>/libvulkan.so.1 --deqp-caselist-file=<list> ...`. Make the lists on the PC, the phone's `grep` takes minutes for them.

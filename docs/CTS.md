# Vulkan CTS on the phone (state 2026-12-24)

Goal: the Vulkan 1.4 CTS passes on the Mali-G1-Ultra (arch v14, kbase): at least 99.5 % of the cases that run, no crash, no lost device (plan §6.9, E9). Certification is not a goal.

## How to run it
In the Fedora guest, CTS 1.4.7.2 in `~/cts` (built by `tools/cts/build-guest.sh`):
- **A list of cases on the dev driver:** `~/cts/one.sh <name> <list>` (`tools/cts/one.sh`); results in `~/cts/dev/<name>`. Two at the same time, with the memory watcher (`tools/cts/memlog.sh <log>`): without it, one bad case can fill the memory, and Android then ends Termux with everything in it. `MESA_SHADER_CACHE_DISABLE=true` saves memory and disk.
- **The installed driver:** `CTS_ICD=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`. An empty `CTS_ICD=` means the dev driver and gives a wrong comparison.
- **Whole groups:** `sh run_all.sh --guest [group ...]`, resumable, one process per group; a case that dies is written to `out/<group>/crashes.txt`. `CTS_FRACTION=0,16` takes every 16th case.
- **The BC formats:** `tools/bcn-test/cts.sh <name>`.
- Several cases need more than 20 s. The full list has 3,212,943 cases; at the sample's speed that is about 1 h 50 min in four parts.

In Termux (the old series): `tools/cts/build.sh`, then `tools/cts/run_all.sh`.

## Results
**The development build of `1.pave6` (Mesa branch `pave/finish`), 2026-12-23 and 24:**

| What | Pass | Fail | Not supported |
|---|---|---|---|
| Every 16th case of all groups: 200,809 cases, the same list as below | 61,402 | **0** | 139,407 |
| All 1,602 `spirv_assembly.*constant_data*` cases, never run to the end before | 1,602 | **0** | 0 |
| Synchronization, events, external memory and fences: 37,539 cases | 17,681 | **0** | 19,858 |
| All BC formats, `tessellation`, `pipeline_barrier.graphics`, `empty_fs`, 1/16 of the pipeline cache and libraries: 25,408 cases | 16,665 | **0** (2, fixed since) | 8,741 |
| Stores in vertex shaders, robustness, subgroups, multiview, draws without a position: 31,250 cases | 22,098 | **0** | 9,152 |
| Depth bounds, early tests, clip and cull distances: 33,701 cases | 12,396 | **0** | 21,305 |
| `wsi.xcb` under Plasma's Xwayland with our patch: 4,029 cases | 280 | **0** | 3,749 |
| `wsi.xcb` on Termux:X11: 4,029 cases | 296 | **0** | 3,733 |
| Every 64th case, on the last commit but one: 50,203 cases | 15,383 | 1 (an error in the test, below) | 34,819 |
| Another 64th, and more of robustness, `ssbo`, compute and tessellation, with patch 0136: 59,523 cases | 18,824 | **0** | 40,699 |

No crash and no lost device in any of them. The new driver runs 8,252 cases of the sample that `1.pave5` could not.

**The installed package `1.pave6`, 2026-12-24:** every 64th case and all 6,389 BC cases, 56,525 cases together: 20,010 pass, **0** fail, 36,515 not supported, no crash.

**Before:**

| What | Driver | Pass | Fail | Not supported |
|---|---|---|---|---|
| Every 16th case of all groups, from the 5th on: 200,809 cases | dev build of 0001 to 0106 | 53,150 | **0** | 147,659 |
| All 6,389 cases with a BC format, exact and packed | the same | 4,675 | **0** | 1,714 |
| 9,913 cases with linked pipelines | the same | | 1 (`empty_fs.primitive_discard`) | |
| Polygon modes, cull distance, viewports: 256 cases | 0001 to 0080 | 189 | **0** | 67 |
| `geometry` | 0001 to 0080 | 189 | **0** | 11 |
| Half of `transform_feedback` | 0001 to 0080 | 34,362 | **0** | 32,497 |
| `query_pool` | 0001 to 0080 | 473 | **0** | 18,803 |
| `memory` | 0001 to 0080 | 5,471 | 2 (`dma_heap_memory.shader_access*`) | 891 |
| Every 64th case: 50,203 cases | **installed `1.pave5`** | 13,273 | **0** | 36,930 |
| All 6,389 cases with a BC format | installed `1.pave5` | 4,675 | **0** | 1,714 |
| Cases that failed before: 43 of the sample, 26 occlusion queries (`copy_reset_results_*size_64*with_availability*`), and all 104 of `memory.pipeline_barrier.graphics` | installed `1.pave5` | 171 | **0** | 2 |

- **Leave out `renderpasses.dynamic_rendering.*.local_read.max_remapped_attachments_with_gap_write_*`** and run them with `PANVK_DEBUG=no_wb_mmap`: the test forgets to invalidate cached memory, fails now and then because of it, and can then take 4 GB per text it prints (LESSONS, "Test runs").
- **`spirv_assembly.*constant_data*`** (1,602 cases) was left out of the samples: "GPU watchdog". It was the compiler, on the CPU (LESSONS, "Shader cache and compile times"). On `1.pave5` they still take minutes and gigabytes: do not run them there.
- With `panvk_bcn_lowmem`, 511 BC cases fail: that mode changes colours, and the CTS compares exactly. It is off by default.
- "Not supported" is mostly formats and optional features.
- The CTS draws little. Errors with many primitives are found by `tools/gs-test/run.sh check` (3,040 draws of up to 60,000 indices against a CPU reference) and `raster` (2,376 images); errors in the first picture of a pipeline by `~/dxcube/dxbc11 first`.

## Open failures
None in the driver that we know of (`1.pave6`). The full list has not been run: the owner put it off on 2026-12-24.

Eight cases fail because of errors in the test itself: `renderpasses.dynamic_rendering.*.local_read.max_remapped_attachments_with_gap_write_*`. They read cached memory without invalidating it. With `PANVK_DEBUG=no_wb_mmap` all of them pass, 40 times out of 40 (LESSONS, "Test runs").

## Not supported on purpose
Sparse resources, separate transfer and compute queue families, `VK_EXT_filter_cubic`, 3D ASTC, ray tracing, mesh shaders, `shaderFloat64` (D-0025, optional).

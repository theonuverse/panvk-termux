# Vulkan CTS on the phone (state 2026-12-23)

Goal: the Vulkan 1.4 CTS passes on the Mali-G1-Ultra (arch v14, kbase): at least 99.5 % of the cases that run, no crash, no lost device (plan §6.9, E9). Certification is not a goal.

## How to run it
In the Fedora guest, CTS 1.4.7.2 in `~/cts` (built by `tools/cts/build-guest.sh`):
- **A list of cases on the dev driver:** `~/cts/one.sh <name> <list>` (`tools/cts/one.sh`); results in `~/cts/dev/<name>`. Four at the same time work and are nearly four times as fast.
- **The installed driver:** `CTS_ICD=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`. An empty `CTS_ICD=` means the dev driver and gives a wrong comparison.
- **Whole groups:** `sh run_all.sh --guest [group ...]`, resumable, one process per group; a case that dies is written to `out/<group>/crashes.txt`. `CTS_FRACTION=0,16` takes every 16th case.
- **The BC formats:** `tools/bcn-test/cts.sh <name>`.
- Several cases need more than 20 s. The full list has 3,212,943 cases; at the sample's speed that is about 1 h 50 min in four parts.

In Termux (the old series): `tools/cts/build.sh`, then `tools/cts/run_all.sh`.

## Results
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

- **Left out of the sample:** the 1,600 `spirv_assembly.*constant_data*` cases, some of which run into the GPU watchdog and lose the device.
- With `panvk_bcn_lowmem`, 511 BC cases fail: that mode changes colours, and the CTS compares exactly. It is off by default.
- "Not supported" is mostly formats and optional features. Tessellation, depth bounds and stores in vertex shaders are among them until D-0022 to D-0024 are in: **run the sample again after each of them.**
- The CTS draws little. Errors with many primitives are found by `tools/gs-test/run.sh check` (3,040 draws of up to 60,000 indices against a CPU reference) and `raster` (2,376 images); errors in the first picture of a pipeline by `~/dxcube/dxbc11 first`.

## Open failures
See "Open bugs" in [STATUS.md](STATUS.md).

## Not supported on purpose
Sparse resources, separate transfer and compute queue families, `VK_EXT_filter_cubic`, 3D ASTC, ray tracing, mesh shaders, `shaderFloat64` (D-0025, optional).

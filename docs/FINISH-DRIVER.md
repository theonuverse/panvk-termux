# Finishing the driver: work log

Started 2026-12-23. The task, its order and its rules: [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md). This file says where the work stands, so that a new session can go on without loss. Update it after every step.

**Mesa branch:** `pave/finish` in `build/mesa`, from `pave/bcn-2x` (106 patches on `e925789d72d`): 14 commits so far, each builds alone with kbase and with panthor.

## Goals
| Goal | State | Proof |
|---|---|---|
| A. Incremental rendering (D-0027b) | code done | `tools/ir-test`: 570 right, 2 wrong (overlapping viewports, with every heap size), every overflow counted by the driver. Open: glmark2 and `memory.pipeline_barrier.graphics` on the new driver |
| B. Tessellation (D-0022) | code done | `dEQP-VK.tessellation.*`: 847 pass, 0 fail. `tools/gfx-test tess`: 1,008 cases with up to 524,176 patches, 0 wrong. Open: the long list, DXVK's feature level |
| C. Stores in vertex shaders (D-0024) | code done, on by default | `tools/gfx-test vs` 1,995 and `gs` 1,008 cases, 0 wrong. Open: the long list |
| D. Depth bounds (D-0023) | in work | |
| E. Vulkan and OpenGL for X11 programs (D-0030) | open | |
| F. Phase 6: the full CTS | open | |
| G. Package | open, needs the owner's yes | |

## Baseline (installed `1.pave5`, 2026-12-23)
`gs-test check` 3,040 cases and `raster` 2,376, 0 wrong; 6,389 BC cases, 0 failed; glmark2 649 (`pave run glmark2-es2-wayland -b :duration=1.5`, 800x600), vkmark 1212 (`pave run vkmark -b :duration=2`).

## Known limits, to be named in the end
- Overlapping viewports: the order of the primitives is wrong (LESSONS.md).
- The tiler can lose a chunk when a render pass with more than 512 MiB of geometry is drawn while other programs create GPU contexts (LESSONS.md). Rare, a lost device; the cause is behind the firmware's interface.
- A single patch or a draw with a geometry shader that needs more than its heap (64 MiB, 128 MiB) draws nothing.
- Stay off, because they are not there: `multiviewTessellationShader`, `primitiveTopologyPatchListRestart`, `pipelineStatisticsQuery`, `shaderOutputViewportIndex`, subgroup operations outside of fragment and compute shaders.

## Next step
The rest of steps 1 to 3 on the new driver (long list, BC cases, glmark2 and vkmark, both release builds), then step 4: `tools/gfx-test depth`, then the CTS list `~/cts/dev/lists/dbounds`.

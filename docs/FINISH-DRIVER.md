# Finishing the driver: work log

Started 2026-12-23. The task, its order and its rules: [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md). This file says where the work stands, so that a new session can go on without loss. Update it after every step.

**Mesa branch:** `pave/finish` in `build/mesa`, on top of the 106 patches of `1.pave5`: @N@ commits, each builds alone with kbase and with panthor. Not exported to `driver/patches` yet.

## Goals
| Goal | State | Proof |
|---|---|---|
| A. Incremental rendering (D-0027b) | reached | `tools/ir-test`: 570 right, 2 wrong (overlapping viewports, with every heap size), every overflow counted by the driver. `memory.pipeline_barrier.graphics`: 0 fail. Open: glmark2 against the old release |
| B. Tessellation (D-0022) | reached | `dEQP-VK.tessellation.*`: 847 pass, 0 fail. `tools/gfx-test tess`: 1,008 cases with up to 524,176 patches, 0 wrong. DXVK: feature level 11_1 (before 10_1), `dxfeat11` 0 pixels wrong |
| C. Stores in vertex shaders (D-0024) | reached | on by default. `tools/gfx-test vs` 1,995, `gs` 1,008 and `view` 720 cases, 0 wrong. 31,250 CTS cases with stores, multiview and polygon modes: 0 fail |
| D. Depth bounds (D-0023) | reached | `tools/gfx-test depth`: 0 wrong in D16, D24S8, D32 and D32S8. 33,701 CTS cases: 0 fail |
| E. X11 programs (D-0030) | reached, as pure DRI3 | `vkcube --wsi xcb` and `glxgears` on the GPU on Termux:X11 and in Plasma. `wsi.xcb`: 4,029 cases, 0 fail. Pixel test 21 of 21 on both. Plasma needs the patched Xwayland (`xwayland/`), which is not installed |
| F. Phase 6: the full CTS | open, needs the owner's yes | every 16th case: 61,402 pass, 0 fail (before: 53,150 pass) |
| G. Package | open, needs the owner's yes | |

## Errors that the CTS or our tests found, all fixed
| Error | Cause |
|---|---|
| `empty_fs.primitive_discard` | without a fragment shader nothing tested the clip distances |
| `dma_heap_memory.shader_access*` | imported memory was not coherent between the shader cores |
| `vkCmdWaitEvents` with only `HOST` did not wait | the driver waited per queue, and the CPU is no queue |
| `constant_data`: "GPU watchdog" | not the GPU: compiler passes whose time or memory grows with the square of the number of stores |
| Draws without a position lost their stores; polygon modes with multiview drew view 0 | see LESSONS, "Vertex shaders that write memory" |
| Early fragment tests did not stop stores | the GPU shades whole quads |
| Memory growth up to 3.7 GB in long runs | Mesa's queue for the shader cache grew by 8 slots at a time |
| Copied fences signalled late and in the wrong order | the CPU now looks at the original |

## Baseline (installed `1.pave5`, 2026-12-23)
`gs-test check` 3,040 cases and `raster` 2,376, 0 wrong; 6,389 BC cases, 0 failed; glmark2 649 (`pave run glmark2-es2-wayland -b :duration=1.5`, 800x600), vkmark 1212 (`pave run vkmark -b :duration=2`).

## Known limits, to be named in the end
- Overlapping viewports: the order of the primitives is wrong (LESSONS.md).
- The tiler can lose a chunk when a render pass with more than 512 MiB of geometry is drawn while other programs create GPU contexts (LESSONS.md). Rare, a lost device; the cause is behind the firmware's interface.
- A single patch or a draw with a geometry shader that needs more than its heap (64 MiB, 128 MiB) draws nothing.
- Stay off, because they are not there: `multiviewTessellationShader`, `multiviewGeometryShader`, `primitiveTopologyPatchListRestart`, `pipelineStatisticsQuery`, `shaderOutputViewportIndex`, subgroup operations outside of fragment and compute shaders.

## Next step
@NEXT@

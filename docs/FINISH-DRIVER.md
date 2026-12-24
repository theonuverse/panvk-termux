# Finishing the driver: work log

Started 2026-12-23. The task, its order and its rules: [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md). Done 2026-12-24, but for the full CTS list (goal F), which the owner put off.

**Mesa branch:** `pave/finish` in `build/mesa`, on top of the 106 patches of `1.pave5`: 31 commits, each builds alone with kbase and with panthor. Exported as patches 0107 to 0137 of `driver/patches`; 0107 to 0136 are in the installed `1.pave6`, 0137 is not part of the driver (EGL).

## Goals
| Goal | State | Proof |
|---|---|---|
| A. Incremental rendering (D-0027b) | reached | `tools/ir-test`: 570 right, 2 wrong (overlapping viewports, with every heap size), every overflow counted by the driver. `memory.pipeline_barrier.graphics`: 0 fail. glmark2 is as fast as before (below) |
| B. Tessellation (D-0022) | reached | `dEQP-VK.tessellation.*`: 847 pass, 0 fail. `tools/gfx-test tess`: 1,008 cases with up to 524,176 patches, 0 wrong. DXVK: feature level 11_1 (before 10_1), `dxfeat11` 0 pixels wrong |
| C. Stores in vertex shaders (D-0024) | reached | on by default. `tools/gfx-test vs` 1,995, `gs` 1,008 and `view` 720 cases, 0 wrong. 31,250 CTS cases with stores, multiview and polygon modes: 0 fail |
| D. Depth bounds (D-0023) | reached | `tools/gfx-test depth`: 0 wrong in D16, D24S8, D32 and D32S8. 33,701 CTS cases: 0 fail |
| E. X11 programs (D-0030) | reached, as pure DRI3 | `vkcube --wsi xcb` and `glxgears` on the GPU on Termux:X11 and in Plasma. `wsi.xcb`: 4,029 cases, 0 fail. Pixel test 21 of 21 on both. Plasma has the patched Xwayland (`xwayland/`) installed |
| F. Phase 6: the full CTS | open: the owner put it off on 2026-12-24 | every 16th case: 61,402 pass, 0 fail (before: 53,150 pass) |
| G. Package | reached | `1.pave6` and Xwayland `24.1.15-1.fc45.pave1` installed on 2026-12-24 and tested as installed (below) |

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
| A load ran although the shader's own check said no (lost device) | a compiler pass of Mesa moved it out of the `if`; found by reading, proven by unit tests, patch 0136 |

## Baseline (installed `1.pave5`, 2026-12-23)
`gs-test check` 3,040 cases and `raster` 2,376, 0 wrong; 6,389 BC cases, 0 failed; glmark2 649 (`pave run glmark2-es2-wayland -b :duration=1.5`, 800x600), vkmark 1212 (`pave run vkmark -b :duration=2`).

## The installed packages (2026-12-24)
| What | Result |
|---|---|
| CTS: every 64th case and all BC formats, 56,525 cases | 20,010 pass, **0 fail**, 36,515 not supported, no crash |
| X11 in Plasma | `vkcube --wsi xcb` and `glxgears` on the GPU, OpenGL 4.6 and OpenGL ES 3.2 through Zink, pixel test 21 of 21. Windows of X11 programs that use **EGL** instead of GLX stay empty: patch 0137 fixes it and is tested in a development build, but it belongs in Fedora's `mesa` package (`mesa/`), which CI has to build again |
| DirectX | the cubes for Direct3D 8 to 12 run; `dxbc11 first`, `dxbc11 check` and `dxbc12`: 0 wrong blocks; `dxfeat11`: level 11_1, 0 pixels wrong |
| Speed, old and new package in turns, the first run of each left out | vkmark 1179 before, 1202 now; glmark2 735 before and now. The cubes: 540 to 700 fps, between 5 % slower and 8 % faster, as much as two runs of the same driver differ |

## Known limits
- Overlapping viewports: the order of the primitives is wrong (LESSONS.md).
- The tiler can lose a chunk when a render pass with more than 512 MiB of geometry is drawn while other programs create GPU contexts (LESSONS.md). Rare, a lost device; the cause is behind the firmware's interface.
- A single patch or a draw with a geometry shader that needs more than its heap (64 MiB, 128 MiB) draws nothing.
- Stay off, because they are not there: `multiviewTessellationShader`, `multiviewGeometryShader`, `primitiveTopologyPatchListRestart`, `pipelineStatisticsQuery`, `shaderOutputViewportIndex`, subgroup operations outside of fragment and compute shaders.

## Next step
The driver can do what the prompt asked for. Open: a push, after which CI builds Fedora's `mesa` with patch 0137; the full CTS list (goal F, one night on the phone); then a release, Phase 7 (speed) and Phase 8 (games).

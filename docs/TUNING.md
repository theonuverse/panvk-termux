# Tuning and measurements (Mali-G1-Ultra, Dimensity 9500)

Which patches make PanVK kbase fast under Termux:X11, and how to measure it. Setup is in the [README](../README.md); the patches are in [`patches/`](../patches/mesa).
Everything here was measured on one phone: Xiaomi 17T Pro, Mali-G1-Ultra MC12 (arch v14), vkmark 2026-11-18.
Figures are single runs with about ±10 % thermal noise, so treat small differences as noise.

## What was slow, and the fixes

| Patch | Problem | Effect (vkmark cube) |
|---|---|---|
| `0180` | WSI exported the image's dma-buf fences as a `sync_file` at acquire. kbase cannot wait on it on the GPU, so every `vkQueueSubmit` polled it on the CPU (150-280 us per frame). On kbase the acquire semaphore/fence is now signalled at once. | headless 2936 to 5271 fps, submit time 110 to 4 us |
| `0178` | The seqno wait went straight to `ppoll`. It now spins up to 500 us first (`PANVK_KBASE_WAIT_SPIN_US`, 0 = off, max 5000). | X11 immediate 2780 (spin 0) to 3733 (500) |
| `0181` | X11 IMMEDIATE/MAILBOX waited on the server returning images. Raw DRI3 on kbase now uses at least 8 images there (`PANVK_KBASE_X11_NONFIFO_IMAGES=N`, 0 = off). FIFO is unchanged. | 3 images 2090, 8 images 3665 |
| `0182` | MAILBOX queued every frame at the X server, which processed each one (server thread about 60 % CPU). The present thread now keeps 1 present in flight and drops superseded frames (`PANVK_KBASE_X11_MAILBOX_INFLIGHT=N`, 0 = off). | 4645 to 5399, server thread 60 % to 4 % |
| `0183` | Ring entries that wait on other GPU work forced a full L2 clean+invalidate (`csf-v11/059` in the main repo). They now flush only the LSC (`PANVK_KBASE_RING_FLUSH=full` restores the old flush). Needs PanProbe and game validation. | headless about +9 % |
| `234` | Every presented frame leaked one `sync_file` fd; at about 3500 fps `RLIMIT_NOFILE` (4096) ran out in about 1 s and acquire returned `VK_ERROR_OUT_OF_HOST_MEMORY`. | no more EMFILE |
| `017` | `vk_android_import_anb_memory()` used `handle->data[0]` as the dma-buf; gralloc4 handles do not always put it there. It now picks the first fd that has a size and passes `GetMemoryFdPropertiesKHR`. | swapchain import no longer fails with -1000072003 |

Full vkmark with 0180 + 0181 against both off: 3066 / 3000 vs 2271 / 2187.

## GPU queue priority: usable before fast

`PANVK_KBASE_GROUP_PRIORITY` (`0177`, default changed by `0184`):

| Value | Level | Cube fps | Phone |
|---|---|---|---|
| 0 | HIGH | 5717 | UI badly laggy while vkmark runs (the compositor and X server wait behind our GPU work) |
| 1 | MEDIUM | 4152 | responsive |
| 2 | LOW | n/a | n/a |

Because of that, `0184` makes **MEDIUM the default on v12+** (what the vendor driver gives apps). v9-v11 (Pixel 6-9) keep HIGH
because of the Pixel off-slot heap-reclaim shrinker. For a benchmark run use `PANVK_KBASE_GROUP_PRIORITY=0`.
Realtime (3) gave nothing over 0.

A medium-priority run on a cooled-down phone reached 6332 fps once; do not rely on that figure.

## Present modes

Without a pacing limit, IMMEDIATE and MAILBOX present 2000-5000 frames per second, the X server cannot take that many and
the phone drops to about 1 fps. `MESA_VK_X11_MAX_PRESENT_HZ=<1..100000>` (`0176`) sleeps the present thread to a
per-swapchain deadline in any present mode, which also throttles the application. Example:

```sh
MESA_VK_WSI_PRESENT_MODE=mailbox MESA_VK_X11_MAX_PRESENT_HZ=240 vkmark   # about 240 fps, no UI lag
```

## Measuring

- `PANVK_KBASE_FRAME_STATS=1` (`0179`): once a second on stderr (Termux cannot read logcat): submits/s, mean submit time
  split into CPU semaphore wait / cache flush / ring emit / publish / tiler heap tail, doorbell vs queue-kick publishes,
  seqno waits done at entry / in the spin / after sleeping, and CPU semaphore waits by cause. This is how the `0180` stall was found.
- `PANVK_GPU_STATS=<file>`: GPU load and VRAM (`load=`, `vram=`), rewritten at most every 500 ms.
- Compare only interleaved A/B runs. `vkmark --winsys headless` isolates the GPU from the X server.
- `simpleperf` is blocked on the device (`security.perf_harden=1`); `strace` works and found the fd leak.
- UI responsiveness cannot be measured over SSH; use the phone while the benchmark runs.

## Results and limits

- After these fixes the GPU is the limit (about 85 % load). Pinning WSI threads to the big cores (C1-Ultra cpu7,
  C1-Premium cpu4-6, C1-Pro cpu0-3) did not help; linear vs tiled WSI images made no difference.
- Only tested on this one phone. `0183` still needs PanProbe (41 tests) and game validation for GPU-to-GPU visibility.
- Knobs: `PANVK_KBASE_DRI3`, `PANVK_KBASE_GROUP_PRIORITY`, `PANVK_KBASE_WAIT_SPIN_US`, `PANVK_KBASE_WSI_ACQUIRE_WAIT=1`
  (restores the dma-buf wait), `PANVK_KBASE_X11_NONFIFO_IMAGES`, `PANVK_KBASE_X11_MAILBOX_INFLIGHT`,
  `PANVK_KBASE_RING_FLUSH=full`, `MESA_VK_X11_MAX_PRESENT_HZ`, `PANVK_KBASE_FRAME_STATS`, `PANVK_GPU_STATS`.

## Wayland (compositor + PanVK WSI), measured 2026-11-29

See [wayland/README.md](../wayland/README.md#performance-notes-mali-g1-ultra-vkmark-cube-800x600-window-20-s-one-run-each-thermal-noise-about--10-).
Two driver-side findings: `MESA_VK_WSI_PRESENT_MODE=immediate` (set for X11 in `~/.bashrc`) is rejected by the Wayland WSI unless the compositor offers
`wp_tearing_control_v1` (the "Unsupported MESA_VK_WSI_PRESENT_MODE value!" warning), and `0186` fixes a hang of FIFO clients (vkmark `-p fifo`, vkcube).

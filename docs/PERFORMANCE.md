# Performance findings (vkmark on Mali-G1-Ultra MC12, 2026-12-06)

Question: why does vkmark score about 5500 and not 10000? Measured on the phone (Xiaomi 17T Pro), v0.1.5.

| Test | FPS |
|---|---|
| vkmark `vertex`, `--winsys headless` (no compositor, no window system at all) | 5300 |
| the same, in a Pave window (mailbox) | 5500 (background) / 3700 (Pave in front) |
| `cube`, `desktop`, `clear` (headless) | 6500, 6100, 3600 |
| `vertex` at 200x150 versus 1280x1000 | 6200 versus 4000 |
| `shading` fullscreen 1280x2772 (GPU bound) | about 1900 |
| `-p fifo`, Pave in front | 121 (the display rate) |
| `-p fifo`, Pave in the background | about 55-64 (timer driven frame callbacks) |
| `taskset` to a big, middle or little cores | no gain |

What this says:

- The score is not limited by Pave: headless vkmark, which never touches the compositor, gives the same numbers.
- The scenes are tiny, so the frame time (0.15-0.2 ms) is almost all fixed cost, not drawing: even the `clear` scene needs 0.28 ms.
  The scale barely depends on the window size, and CPU affinity changes nothing.
- A sample of the main thread (gdb, 12 samples) sits in a tight polling loop inside `libvulkan_panfrost.so` (it reads the GPU's fence
  and calls `clock_gettime`). That is the CPU waiting for the GPU to finish the frame: a round trip of submit, firmware scheduling,
  job start, completion. `time` agrees (user time is about 80% of the wall time, sys time is small).
- GPU bound work is fine: a fullscreen 3.5 megapixel shading scene runs at about 1900 FPS.
- The per-frame round trip is decided by the kernel driver and the GPU firmware (power state, clock, scheduling), which the app cannot
  change without root (`/sys/class/devfreq`, `/proc/gpufreqv2` and the mali sysfs are not readable here).

So a score of 10000 is not within reach of user space on this stack; 5000-6000 is the latency floor of one submit and wait per frame.
FIFO presents (what real applications use) already run at the full display rate when Pave is in the front.

Open ideas: root-only tuning (GPU governor and idle hysteresis), a profiling build of the driver (symbols) to see whether the polling
loop or the submit path can be shortened, and a compositor that waits for the display instead of polling while a client floods commits.

## Driver experiments (same day)

`vkmark --winsys headless -b cube`, one run each (about +-10 % noise): default 6900, `PANVK_KBASE_GROUP_PRIORITY=0` 6300,
`=1` 6400, `PANVK_KBASE_WAIT_SPIN_US=0` **2400**, `=2000` 6400, `=5000` 5700, `PANVK_KBASE_RING_FLUSH=full` 7200.
`PANVK_KBASE_FRAME_STATS=1`: 2 submits and 3 seqno waits per frame, submit 2.8 us, doorbell publish 1 us, waits 60 us each
(2 of the 3 are not done at entry, they finish in the spin). The CPU side of a frame costs a few microseconds; the rest is the GPU
and firmware executing the frame chain (docs/TUNING.md measured about 85 % GPU load at these rates). The spin before the wait
(patch 0178, default 500 us) is already what keeps it from being 2400. No further driver change was found that moves the score
beyond the noise, so no new driver build was made. A lower per-frame cost would need work inside the command streams (fewer
cache operations or jobs per render pass), validated with PanProbe.

## Second round (same day): where the rest goes, and what did not work

Headless is not what you see in a window. `vkmark -b cube` in a Pave window with Pave in front: about 3000 (headless 6700,
Pave in the background 6500). So the window path of the driver is not the cost (Pave in the background answers frame callbacks
from a timer and draws nothing); the cost is the compositor drawing at 120 Hz while the client floods it. The client's seqno
waits grow from 60 us to 105 us on average (`PANVK_KBASE_FRAME_STATS=1`), the GPU is shared.

Tests, all one-offs on the phone (cube, headless unless said otherwise):

| Change | Result |
|---|---|
| `PANVK_X_RING` (patch 0190, diagnostic switches): skip the LSC flush / the CPU-stream flush / the wait for it / the wait-all before the sync add, each alone and together | all within noise (6200-7200 against 6700): the cache flushes of a ring entry are not the cost. Skipping `heap_set` hangs the GPU (13 fps), as expected |
| 15 existing knobs (`COHERENT_POOLS`, `UNCACHED_HEAP`, `EVICTABLE`, `POOL_FLUSH_FULL`, `CS_FLUSH_USED`, `CMD_SLAB_CACHE`, `USER_CACHE_SYNC`, `KCPU_SYNC`, `EVENT_BATCH`, `ZERO_ALL`, `HEAP_CHUNKS`, `NO_SMC`, `FORCE_EARLYZS`, `DVFS=max`) | all within noise |
| CPU affinity of the benchmark | no gain (window: cpu7 only 2300 against 2950) |
| `PANVK_KBASE_GROUP_PRIORITY=0` (HIGH) in a Pave window | cube 3300 to 4100, but the compositor drops to 1-6 frames per second while it runs: the benchmark starves the display. Not a real gain; MEDIUM stays the default |
| Compositor: keep the dma-buf import of a client buffer instead of importing every displayed frame (`imports 120/s, avg 300 us` to `3 us`) | cube in the window 3000 to 4500-5100 (+50-70 %), **but** the picture shows rows of stale pixels (horizontal streaks), also with a global memory barrier added. The compositor's Vulkan driver does not invalidate its texture caches for a re-sampled foreign image, which is exactly why `render.rs` imports fresh on purpose. Reverted |

What is left, in the order of expected gain:
1. The compositor's per-frame dma-buf import and free is the biggest single cost for a client that floods it (+50-70 % when it is gone).
   Needs a safe way to make the GPU re-read a reused import (a different VA per use, or an explicit cache invalidate that the
   compositor's driver honours), then the reuse can come back.
2. Direct scanout of one fullscreen client (hand its buffer to Android's compositor as a surface layer instead of drawing it),
   which also removes the compositor GPU frame completely.
3. The per-frame floor of the driver itself (about 150 us: two ring entries, a fragment job that waits for the vertex-tiler job).

## Third round: why the import cache shows streaks, and what the phases cost

Phases of one dma-buf import in the compositor (800x600 client, avg of 925): create image 15 us, memory properties 22, **memory import
206 us**, bind 10, view 10, descriptor 7; the free of the previous import another **112 us** (kernel work, grows with the buffer size: a
fullscreen buffer is about 7x as many pages). A cache of imports removes all of it (+50-70 % for a flooding client in a window).

The stale rows (short horizontal dashes at the edge of the cube, one 64-byte cache line wide, old frame content) were examined:
- they show at FIFO 120 Hz as well, so it is not a race with a fast client;
- `QUEUE_FAMILY_EXTERNAL` instead of `FOREIGN_EXT`, a global memory barrier, and a barrier that claims a host write: no change;
- with the client's driver cleaning the GPU L2 into memory before it publishes a frame (`PANVK_X_RING=32`, patch 0190; costs 5-8 % of the
  headless score) the streaks get much rarer but do not vanish. So two things are stale: part of it is the client's dirty L2 (the
  seqno is published without a clean), the rest is the compositor GPU's own copy of the lines from the last time it sampled this
  address. The second one needs a cache invalidate on the compositor's side that its Vulkan driver (the phone's own) does not do for
  a re-sampled foreign image. A fresh import gets a new GPU address, so it never sees old lines.

So reuse stays off. What would make it safe: (a) a way to make the vendor driver invalidate (not found yet), or (b) not sampling at
all: hand the client's buffer to Android's own compositor as a layer (`ASurfaceTransaction` with an `AHardwareBuffer` made from the
dma-buf), which also removes the compositor's GPU frame. (b) is the real fix and a larger piece of work.

## Fourth round: GPU utilisation and clock while the benchmark runs

Question: is the GPU really busy, and at what clock? `/sys` has no readable load node for the shell user (GED, `mali0/device/*`, devfreq are all root-only), but
Perfetto works from `adb shell` and the kernel traces `power/gpu_frequency` and `power/gpu_work_period` (per-app GPU active time).
`tools/gpu-util.perfetto.cfg` is the config (copy it to `/data/misc/perfetto-configs/`, run `perfetto -c ... --txt -o ...`), `tools/gpu-util.py` reads the trace.

| run (cube, 12 s) | FPS | GPU clock average | time at max (676 MHz) | gpu_work_period |
|---|---|---|---|---|
| headless, no compositor | 6300 | 675 MHz | 99 % | many short slices, about 60 % active |
| vkmark in the Pave window | 4100–4400 | 500–550 MHz | 31–48 % | 99.6 % active in steady state |

What follows from it:

- In the window the system counts the GPU as fully busy (`dumpsys performance_hint`: GPU headroom 0.0), yet the clock wanders between 260 and 676 MHz.
  "Active" only means a job is queued; most of it is the fixed per-frame latency, not shader work, so 100 % does not mean the cores are saturated.
- Headless holds the maximum clock; in the window the frame-based governor of the SoC (MTK GED, see the `GPU_DVFS__EBRB_*` trace events) sees only the
  compositor's cheap 120 Hz frames and lets the clock sag. That is about 20 % of the 6300 → 4300 gap; the rest is the compositor sharing the GPU and the import churn.
- Not temperature: GPU 56 °C, thermal status 0.
- Tried and no effect on clock or FPS: an ADPF hint session for the render thread (`APerformanceHint_*` incl. `reportActualWorkDuration2` with GPU duration, targets
  0.5 and 2 ms, power efficiency off; the session shows up in `dumpsys performance_hint`), and `cmd power set-fixed-performance-mode-enabled true`.
  `cmd game mode` is refused because the app is not categorised as a game. The code was reverted.
- Pinning the clock needs the root-only knobs already listed above (`dvfs_period`, `power_policy`, ...) and is not possible on this locked phone.

## Fifth round: direct scanout prototype (abandoned, crashed SurfaceFlinger)

Idea: the client renders into gralloc buffers (`AHardwareBuffer`, GPU usage only gives a LINEAR layout, stride aligned to 128 pixels, dma-buf fd inside the
native handle), the compositor shows them as an `ASurfaceControl` child layer of its window, so its GPU never touches the client's pixels.
Built as a prototype: Mesa WSI backed its images with gralloc (wide image to match the stride, dma-buf imported as memory, the AHardwareBuffer sent over
`<wayland socket>.ahb`), the compositor matched the buffer by dma-buf inode and called `ASurfaceTransaction_setBuffer`.

Result: the first layer made **SurfaceFlinger abort** (`RenderEngine: Unable to generate SkImage … dataspace:142671872`, buffer 896x600), which restarts the
Android UI. Not pursued further; the code was removed. If it is ever retried: allocate with `COMPOSER_OVERLAY`, set a dataspace, and first show a
CPU-filled buffer without any client attached. Do not test it on a phone in daily use.
The one number from that run (5813 vs 4636 FPS) is only the "compositor draws nothing" bound, because SurfaceFlinger was down.

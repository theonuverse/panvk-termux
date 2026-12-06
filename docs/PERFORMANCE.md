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

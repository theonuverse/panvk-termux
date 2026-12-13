# Lessons from the first Wayland attempt

Distilled from the archived prototype (Rust compositor + Kotlin app, not in this repo). Do not re-learn these.

## Device
- Mali-G1-Ultra MC12 (Dimensity 9500), Android 16. `/dev/mali0` and `/dev/dma_heap/system` are usable; `/dev/dri` is empty (no render node, no GBM).
- Android's EGL cannot import dma-buf; the system Vulkan can (`VK_EXT_external_memory_dma_buf` + `VK_EXT_image_drm_format_modifier`, LINEAR works).
- Termux, Termux:X11 and any companion app must share a uid (`sharedUserId com.termux`) to reach each other's sockets.

## Wayland compositor
- Zero-copy import of client dma-bufs works, but the system Mali driver keeps stale cache lines for a re-sampled buffer. Fix: fresh import each time a buffer is drawn, destroy the old one after its frame. Stronger barriers and L2 flushes did not help.
- Throughput went from 181 to about 4800 fps by never blocking in the compositor: non-blocking acquire, release buffers as soon as the GPU frame that sampled them is done, client-side present thread, 8 images in non-FIFO modes.
- Honour `wl_surface.set_input_region` (Firefox) and refresh the whole buffer on damage through a viewport (Chromium).
- A native Wayland XFCE needs wlr-layer-shell, wlr-foreign-toplevel and ext-workspace. Termux has no `kwin_wayland`; Plasma only ran as an X11 session in Xwayland or in a proot distro.
- GL on the GPU through Zink needs PanVK to report a CPU device type for the Zink/kopper path when there is no render node.
- Chromium needs `--no-sandbox`; Firefox needs `MOZ_ENABLE_WAYLAND=1`.

## Process
- Thermal noise is about ±25 %: always A/B back to back.
- Keep `PANVK_KBASE_DRI3=raw` for X11; it overrides the Wayland env if exported in `~/.bashrc`.
- Never store credentials in the repo (the old notes held a keystore password, LAN IP and username).

## Where the old work is
`~/panvk-termux-archive/` (outside the repo): `termux-wayland/` (compositor, app, CLI, docs), `panvk-kbase-android/` and `jimvulkan-mali-panvk/` (upstream driver clones), `wl-src/`, `ref/`.

## Xwayland (2026-12-01)
- When an accelerated X client stalls, trace Xwayland with `WAYLAND_DEBUG=1` *with the compositor window in the foreground* (in the background no frame callbacks are answered, which looks like a stall too). The compositor logs `stall:` warnings when a loop phase takes 100 ms or more; none appear, so the 12 s gaps are inside Xwayland.

## Fedora guest (2026-12-13, proot-distro 5.11, Android 16)
- kbase: CSF uAPI 1.38, GPU id 0xe8800010 (arch 14), 12 shader cores (shader_present 0x3300ff), RAW_COHERENCY_MODE 0, MMU features 0x2830.
- `/dev/dma_heap/system` (248:0) and `system-uncached` (248:1) both allocate and mmap; `DMA_BUF_IOCTL_EXPORT_SYNC_FILE` and `IMPORT_SYNC_FILE` work on both.
- A static glibc binary dies with SIGSYS (signal 31) in native Termux (Android seccomp) and runs under proot. Do not use one as a native Termux tool.
- `am` from the guest needs `--user 0` and ANDROID_ART_ROOT, ANDROID_I18N_ROOT, ANDROID_TZDATA_ROOT, BOOTCLASSPATH, DEX2OATBOOTCLASSPATH; without them it exits 0 and does nothing.
- proot-distro: `--shared-tmp` is needed to share /tmp; `--no-kill-on-exit` blocks the login until all processes exit (use `--detach` for long jobs); `--user` adds no supplementary groups.
- The guest PATH ends with `$PREFIX/bin`: a missing guest tool silently resolves to Termux's bionic one (`gcc` did). Check `command -v` gives /usr/bin before trusting a build.

## Mesa's AI policy covers our driver directory (found 2026-12-13)

- Mesa's `AGENTS.md` (`CLAUDE.md` links to it) says AI tools must not change `src/panfrost`, `src/poly` or `src/gallium/drivers/panfrost`, and must refer the user to `docs/drivers/panfrost.rst`. That page asks developers to write the code themselves; analysis, log review and patch checking by AI are fine.
- Elsewhere in Mesa, AI-written commits need the trailer `Generated-by: LLM` (`Assisted-by: LLM` when a person wrote it with help).
- The plan did not account for this. Its driver phases assume an AI implementer writes the panfrost patches.
- Decision (owner, 2026-12-13): the patches are written by AI anyway. They live in this repository only and are never submitted to Mesa; each is labelled `Generated-by: LLM`.

## The kbase timestamp frequency cannot be measured in 5 ms (2026-12-13)

- The plan's check (two `GET_CPU_GPU_TIMEINFO` samples 5 ms apart) reported 940 MHz on a 1 GHz counter: the ioctl takes 40 to 1300 us, so the sample time is unknown to that extent. A 1 s window gives 1000.6 MHz. The back-end uses `CNTFRQ_EL0` and does not measure.

## Carried over from the earlier Termux-native work (2026-12-01 to 12-06)

For the driver:
- Nested KWin with our old driver could die with a CSF group fatal error (status `0x044e0488`, `0x008f0488`) and DEVICE_LOST, intermittently, often on the first GPU run after a session start. The fault can freeze other GPU users too (SurfaceFlinger, the app). Relevant to D-0014 and to any such error in the new driver.
- Passing `--fullscreen` together with `--width/--height` to nested KWin killed the GPU context (status `0x88`).

For Fedora in proot:
- A trapped path syscall costs about 190 us under proot (about 40x native), and every guest process queues behind the one tracer.
- With `TZ` unset, glibc stats `/etc/localtime` on every time formatting; `TZ=:/etc/localtime` stops that.
- One launcher tap in Plasma made about 2,200 path lookups, half of them icon-theme probes.
- Cores sat at 300-1400 MHz when sampled idle; frequency ramp-up after input may be a large part of the latency (untested).
- A session started in the background lands on the little cores (cpuset). Check `grep cpuset /proc/self/cgroup` before benchmarking.

For Plasma:
- KWin offers OpenGL only when a render device matches the compositor's linux-dmabuf `main_device`.
- `startplasma-wayland` starts KWin without `--wayland-display`, so it never nests: start the parts with our own script.
- KWin has no text-input relay to the outer compositor: the soft keyboard needed an input method inside KWin (`ime-bridge`).
- Settings that helped: animations x0.3, no blur or contrast, no screen locker, no baloo, no GNOME indexer.

For Pave:
- Termux clears its `tmp` directory on start, where the Wayland socket lives: the compositor binds the socket again (inotify).
- Never overwrite in place a library that programs may have loaded: copy to a new name and rename.

## A kbase buffer has one mapping, and PanVK assumes it can do more
Found 2026-12-13 while writing D-0004. These matter before `vkCreateDevice` can work:
- Unmapping a region's mapping frees its GPU memory, so PanVK unmaps through `pan_kmod_bo_munmap()`.
- `init_render_desc_ringbuf()` maps one BO twice, back to back, at an address PanVK picks. kbase cannot; it needs `KBASE_IOCTL_MEM_ALIAS`. The `TRACE` buffers pick their address too.
- `VK_EXT_map_memory_placed` (and unmap with reserve) cannot work on private kbase memory: allocate such memory from the dma-heap, or do not expose the extension.

## kbase memory on the Xiaomi 17T Pro (D-0004, 2026-12-13)
- `RAW_COHERENCY_MODE 0` is `COHERENCY_ACE_LITE`: the kernel accepts `COHERENT_SYSTEM` and `COHERENT_SYSTEM_REQUIRED`. It refuses `COHERENT_SYSTEM | COHERENT_LOCAL` with ENOMEM (`MEM_ALLOC` turns every bad-flags error into ENOMEM). zenithblue always adds `COHERENT_LOCAL`, which is probably why it treats the device as non-coherent. GPU-side coherency is still unproven until a job runs (D-0009; `PANVK_DEBUG=no_wb_mmap` is the check).
- `MEM_IMPORT` answers ENOTTY to Arm's 24-byte request: MediaTek's kbase (`CONFIG_MALI_MTK_SLC_DYNAMIC_POLICY_V2`) takes 40 bytes (PBHA hint fields after both halves; zeroed means no hint). Same ioctl number. Found in zenithblue's `csf-v11/186`, confirmed here. `MEM_ALLOC_EX` has a larger MediaTek layout too (72 bytes); D-0004 does not use it.
- Imports come back `NEED_MMAP` (not `SAME_VA`). The mmap through the mali fd at the cookie gives the GPU VA, but touching it raises SIGBUS: the CPU maps the dma-buf fd itself.
- kbase mappings are not inherited by `fork()` (child gets SIGSEGV): probe with a signal handler, not a child process.
- The "GPU_UNCACHED reads back wrong" failure of the first D-0004 run was a probe bug (a 32-bit word compared with a 64-bit product), not the driver.

## KCPU queues and CQS objects on the Xiaomi 17T Pro (D-0005, 2026-12-13)
- `KCPU_QUEUE_ENQUEUE` takes exactly one command: `nr_commands = 2` gives EINVAL. Every command is its own ioctl.
- A CPU store to a CQS object wakes nobody. A store followed by `KBASE_IOCTL_CS_EVENT_SIGNAL` wakes a KCPU `CQS_WAIT_OPERATION` in about 0.3 ms.
- A 64-bit CQS object is 16 bytes (value, then error word), 16-byte aligned (`BASEP_EVENT64_*`). At most 32 objects per CQS command.
- `MEM_ALLOC` with `CSF_EVENT` gets `COHERENT_SYSTEM` and `CACHED_CPU` from the kernel by itself (out flags 0x8340f). With `COHERENT_LOCAL` it fails.
- Deleting a KCPU queue that is blocked returns at once and signals its pending fences as success (status 1), not as an error. So only delete queues whose fences nobody else holds.
- 256 KCPU queues per context. `FENCE_WAIT` keeps its own reference: the caller can close the sync_file right after enqueueing.
- Costs measured through proot: host signal 48 µs, export of a signalled object 38 µs, a full export/import/write/wait round 0.25 ms.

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
- **"The Pave app did not come up" after `pave stop` (2026-12-17, cause 2026-12-18):** Android starts the app from `pave start` only while Termux or Pave is in the foreground (the CLI's own message says so); with another app in front, `am start` does nothing. Not a stale socket by itself: `am force-stop com.termux.pave` followed by `am start -n com.termux.pave/.MainActivity` (over adb, or with Termux in front) brings it up and clears the stale socket from the first attempt. `pave stop` also stops the app (`compositor: not running` afterwards), which is why the next `pave start` hits this.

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

## CSF queues on the Xiaomi 17T Pro (D-0008, 2026-12-13)
- **One queue per kernel group.** With several queues bound to one kbase group, the CPU mappings of their input and output pages all show the pages of the queue mapped last (two queues: write 0x1111 to queue 0's `CS_INSERT`, read 0x1111 through queue 1's mapping). Distinct cookies, distinct VMAs and file offsets (`/mali csf db`), and bind order do not change it; queues in separate groups are fine. So queues 1 and 2 of a 3-queue group never started (or showed queue 0's extract). Arm's r52 source maps per-queue pages, so this is MediaTek's kernel (uAPI 1.38). The back-end makes one kernel group per queue, as zenithblue does; sync between the queues of a pan_kmod group needs system scope. **Unverified lead (2026-12-19):** zenithblue Issue #46 says the pages are shared on purpose, with CS n at a 16-byte stride; see plan D-0027a before treating this as a MediaTek bug.
  **Resolved 2026-12-19 (D-0027a a and b): not a MediaTek bug.** Since uAPI 1.35 (changelog: "Move CS_USER IO allocation from CS binding to CSG creation") a kbase group has ONE pair of USER_IO pages, and queue n sits in it at `csi_index * CS_USER_INPUT_BLOCK_SIZE`, which is 0x10 (`csf/mali_kbase_csf_registers.h`; `mali_kbase_csf_mcu_shared_reg.c` sets `queue->user_io_gpu_va = group->user_io_gpu_va + csi_index * 0x10`). Source read: Xiaomi MT6993 tree, `MiCode/MTK_kernel_modules` branch `bsp-warhol-w-oss`, commit 7c4db91 (2026-07-03), `BASE_UK_VERSION_MINOR 38`, so it is the same uAPI as our live kernel. Our `VERSION_CHECK` with 0.0 gets the kernel's 1.38 recorded as the context's api_version (default branch of `kbase_api_handshake`), so the group-level path is on. That is why every queue's mapping showed "the pages of the queue mapped last": they are the same pages, and we wrote offset 0 for all. **On the phone (Mali-G1-Ultra, `csf_probe stride`, a non-fault test):** one group, `cs_min` 3, three queues bound at csi_index 0, 1, 2, each cookie mmapped (the mmap completes the bind; a queue whose cookie is never mapped does not run: that is what my first probe did, only q0 ran). The three mappings are the same physical page (write through map 0, read through maps 1 and 2). With CS_INSERT at 16*n (input page) and CS_EXTRACT/CS_ACTIVE at 16*n and 16*n+8 (output page), a SYNC_ADD64 entry ran on **3 of 3 queues** in about 3 ms, `CS_EXTRACT` 64 and `CS_ACTIVE` 1 on each, with `csi_handlers` 0 and with 1. **Tiler OOM:** `csi_handlers` is a per-group flag (`BASE_CSF_TILER_OOM_EXCEPTION_FLAG`); the kernel handles the OOM per queue (`queue->oom_track`) and, if the queue's group has the flag and `pending_frag_cnt == 0`, answers with a NULL chunk and the firmware enters incremental rendering; without the flag it answers `-EBUSY` with a NULL chunk (wait for fragment jobs) or terminates the group. So Issue #46's "handler only for a single-group layout" is not what the source says: nothing ties the flag to a layout. What the firmware's incremental-render path then needs from the command stream (the handler code) is not read yet (D-0027a c).
- **A ring entry must start on a 64-byte line the firmware has not fetched yet.** Two entries at 0..23 and 24..47: the firmware consumed the second (extract 48) but ran stale NOPs, nothing happened. Padding each entry to 64 bytes with NOPs works (panthor aligns its ring entries the same way). D-0009 must pad every entry.
- A hand-written entry (MOVE48, MOVE48, `SYNC_ADD64` system scope) runs in 0.6 to 2.9 ms through the kick ioctl, 0.35 to 1 ms through the doorbell when `CS_ACTIVE` is set. The kernel scheduler keeps the group on its slot (`CS_ACTIVE` 1) after the entry.
- A `SYNC_ADD64` to an unmapped address: `GPU_QUEUE_GROUP_ERROR` notification with exception 0xc1 (translation fault) and the fault address in the sideband, reported twice, within 20 ms; the group is dead, a new one works.
- CSF `read()` on the mali fd never blocks: with nothing pending it returns an empty `EVENT` notification. Drain with `poll(fd, 0)` before each `read()`. An `EVENT` pending hides errors behind it: one notification per `read()`.
- `CONTEXT_PRIORITY_CHECK` returns every priority unchanged (no priority control manager): HIGH and REALTIME groups are allowed.
- A failed `mmap` of the IO-page cookie (wrong size) unbinds the queue in the kernel.
- `MAX2(deadline - os_time_get_nano(), 0)` reads the clock twice and can give a negative timeout; `ppoll` then fails with EINVAL. It made timed-out waits in the D-0005 sync provider fail with EINVAL instead of ETIME, rarely, and often once waits woke for CSF notifications.
- Not checked yet: whether tiler heap chunks are recycled on kbase (needs a draw; the plan's D-0008 asks for it with a long `vkcube`, which needs D-0009 and D-0010).

## User-ring submission on the Xiaomi 17T Pro (D-0009, 2026-12-13)
- **ACE-Lite is not coherent for GPU writes.** `RAW_COHERENCY_MODE` is 0 (ACE-Lite). A command stream stores a word into a BO allocated with no flags, cleans the GPU caches (`FLUSH_CACHE2` clean+invalidate), and then signals a CQS object. The CPU reads 0 every time, even from a fresh BO it never wrote. After `dc civac` on the line it reads the value. A second stream that loads the word sees it, and with `GPU_UNCACHED` it works. So the data is in memory, and the CPU keeps a stale line of a mapping kbase made cached (`COHERENT_SYSTEM`). Since D-0004, the kbase back-end has treated ACE-Lite as coherent; now only full ACE counts. CQS objects in CSF event memory were always fine.
- **A completely full ring faults.** Publishing so that `insert - extract == ring size` gives `CS_CONFIG_FAULT` (exception 0x40) and kills the group. Keep at least one 64-byte line free; 64 or 4096 bytes of margin both work. The firmware counts from the start of the line that holds `CS_EXTRACT` (found under D-0012, below).
- Back to back, with no CPU wait between entries, 10 000 entries of about 64 bytes (ten trips around a 64 KiB ring) run in 50 to 60 ms, about 6 µs each, with no fault. One at a time with a CPU wait for each, an entry takes 1 to 2 ms.
- `CALL` from a ring entry into a stream in a normal BO works with no special setup. Stream address and size go in the top four registers, which the firmware does not preserve.
- A system-scope `SYNC_SET64` from a queue in one kernel group wakes a `SYNC_WAIT64` of a queue in another group in about 2.5 ms. A wait on a CQS value the CPU sets later stays blocked (50 ms checked) and runs about 2 ms after the CPU write.
- A binary sync object signalled a second time needs a new payload. Otherwise waits on it pass at once, on the old value.

## External sync and a full ring on the Xiaomi 17T Pro (D-0012, 2026-12-14)
- **A GPU wait can outlive the sync object it waits on.** The Vulkan runtime destroys a temporary semaphore payload (an imported sync_file) right after the submit that waits on it (`vk_queue_submit_cleanup()`). The kbase provider then gave the slot to the next object created, which `create` resets to 0, and the `SYNC_WAIT64` still queued in the ring now waited for that object, which the same queue was to signal later: a deadlock. 12 of 14 `api.external.semaphore.sync_fd.*` cases hung; with gdb, the provider calls showed handle 7 destroyed and created again between the submit and `vkQueueWaitIdle`. KCPU commands were already counted per object; GPU streams are now held by the submitter until the entry's progress seqno (`sync_hold`, patches 0024 and 0025).
- **`vk_drm_syncobj` assumed opaque fds.** It set `import_opaque_fd` and `export_opaque_fd` for every provider, so with the kbase provider (no `handle_to_fd`) semaphores and fences advertised `OPAQUE_FD`, and exporting one jumped to NULL (`api.external.semaphore.opaque_fd.dup2_permanent` crashed). Patch 0023.
- **`CS_EXTRACT` points at the instruction being run, and the firmware counts the ring by lines.** `binary_semaphore.chain` (a submit per semaphore, 32768 of them, no work) lost the subqueue that signals with `CS_CONFIG_FAULT` every run, always with about 341 entries of 192 bytes in flight. At the last publish extract was 4296 and insert 69824: 8 bytes short of a full 64 KiB ring counted from extract, exactly full counted from extract's line (4288). Rounding extract down to 64 bytes fixed it (5/5, about 3100 publishes per run at a nearly full ring). The probe of D-0009 never saw it because its stream never stopped mid-line.
- **After a fatal error the ring's IO pages are no record.** `CS_INSERT` and `CS_EXTRACT` both read 65600 in every failing run, whatever was published. The progress object (entries done against entries written) told the real state; log published values from the submit side when chasing ring faults.
- **`cs_move64_to()` cannot load ring registers with values of 2^48 or more.** It splits them into two `MOVE32` and gets the halves from `cs_extract32()`, which asserts that the register is not one the builder keeps for the kernel: the top four, the ones ring entries use. Timeline points that large come from `timeline_semaphore.*.max_difference_value`. Patch 0027.
- Zink on the EGL software device runs on PanVK: Fedora's Mesa 26.2.8 with `MESA_LOADER_DRIVER_OVERRIDE=zink` gives `GL_RENDERER` `zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))` and reports `EGL_EXT_image_dma_buf_import`, `EGL_EXT_image_dma_buf_import_modifiers` and `EGL_MESA_image_dma_buf_export`. Checked with a throwaway program making the calls of `eglinfo -p device`; `egl-utils` is not installed.
- `api.external.{fence,semaphore}.sync_fd.export_multiple_times_temporary` take about 34 s each: the CTS tunes a compute job to run long enough for 1024 exports while it is pending. Give single-case runs more than 20 s.

## Enumeration on kbase (D-0010, 2026-12-13)
- `vulkaninfo`, also with `--summary`, creates a `VkDevice` and prints nothing when that fails. To check enumeration alone, use a program that stops at `vkEnumeratePhysicalDevices`.
- Upstream PanVK does not reopen the DRM node for a `VkDevice`, it duplicates the fd. kbase needs a new `open()`: a dup is the same context.
- The Vulkan loader returns `VK_ERROR_INITIALIZATION_FAILED` (-3) when no driver finds a device. On this phone that is also what the v14 gate looks like from an application.

## Kernel-assigned VAs on kbase (D-0011, 2026-12-13)
- `KBASE_IOCTL_MEM_ALIAS` maps one region back to back and the `mmap()` of its cookie picks the address. Both copies work from the GPU. **The CPU cannot read an alias region:** a load raises `SIGBUS`.
- A mapping that crosses 4 GiB must be held while asking for the next one, or the kernel picks the same address again.
- `tools/cts/build-guest.sh` linked a fraction mandatory list that does not exist, so every sampled run (`CTS_FRACTION`) in the guest died with `SIGKILL` before the first case. Fixed.

## Heavy frames lost the device: one tiler heap, one group (found and fixed 2026-12-13)
- Symptom: `dEQP-VK.memory.pipeline_barrier.graphics.*` with large buffers ended in `VK_ERROR_DEVICE_LOST` ("ran out of tiler heap memory", sometimes translation faults inside the heap), or in a wait that never returned. `transfer_dst_uniform_buffer.1048576` failed 6 of 8 runs.
- **The firmware keeps its own copy of a tiler heap context for each group that uses it** (`HEAP_SET`), and writes it back over the other group's. With PanVK's split layout (D-0008: one kernel group per subqueue) the vertex/tiler and fragment groups both used the queue's heap, so its counters and free chunk list went wrong, and kbase terminates a group whose heap statistics look impossible at an out-of-memory event (`kbase_csf_cs_get_pending_oom()`: `frag_end > vt_end` or `vt_end >= vt_start`; `validate_allocation_request()`: no pass in flight). Seen directly: kbase lets user space `mmap` the kernel's heap context region by GPU VA (pgoff = VA >> 12). Read when the heap is destroyed, words 4, 5 and 7 count started, tiled and fragment-finished passes; words 0–1 are the free list head (chunk address | size >> 12). With both groups on the heap the counts differed from run to run for the same test (3, 8, 9, 11, 18); with only the vertex/tiler group they were 28–30, consistent, every run. While groups run, the memory reads all zeros: the live copy is elsewhere.
- What did not fix it (stop-rule count: attempts 1 and 2, the third worked): counting fragment completions on the vertex/tiler stream while the fragment stream still released chunks (9/20 failed); the same with the counter in GPU-uncached memory (2/16). Ruled out: heap size (`max_chunks` 1024: 6/12 failed).
- Fix (patch 0022): only the vertex/tiler group uses the heap. The fragment stream copies each finished pass's chunk range into a FIFO; the vertex/tiler stream releases them (`FINISH_FRAGMENT`) and counts the passes (`FRAGMENT_COMPLETED`) at its next render pass. 20/20, `pipeline_barrier.graphics` 104/104, `memory` (1/4) without a device loss.
- Limits that remain: no incremental rendering on this layout (the OOM handler would have to run in the vertex/tiler group), so a render pass that does not fit in the heap is fatal; the heap may grow to 512 chunks (1 GiB) there. Chunks of a finished pass come back one render pass late.
- **A suspended group waiting on ordinary memory never resumes.** kbase suspends idle groups, and `evaluate_sync_update()` reads a waited-on sync object through the kernel's own mapping, which only CSF event memory has (`BASE_MEM_CSF_EVENT`). So every object a PanVK stream waits on must be event memory (patch 0021: queue sync objects, the descriptor ring's, VkEvents), and a CPU write to one needs `KBASE_IOCTL_CS_EVENT_SIGNAL` (patch 0020). Before: about one run in ten hung with every stream idle inside a `CALL`.
- One group with three streams was checked again (throwaway `build/handoff/iopage_probe.c`): each `QUEUE_BIND` returned the cookie 0x30000, every mapping showed the same pages, and only the first queue ran, whatever offset (64 to 2048 bytes) the other queues' inserts were written at. The split layout stays.
- **Superseded 2026-12-19 (patch 0038): the split layout is gone on uAPI 1.35 and later.** One kernel group of N streams works with the 16-byte stride (see "One queue per kernel group"), and one group means one firmware copy of the heap context, which was the reason for patch 0022's FIFO. The driver now creates one kernel group with `csi_handlers` = tiler OOM, every queue maps its own cookie, `panvk_subqueues_share_group()` is true (CSG-scope syncs, the fragment queue on the heap, upstream's incremental rendering). `PANVK_KBASE_SPLIT=1` brings the old layout back; kernels older than 1.35 use it. **Phone, default heap:** glmark2 (Zink) full run score 488 (was 207), no error, SystemUI flat at 425 MB, logcat clean; vkmark cube 803 FPS. **Incremental rendering (D-0027a c), forced with `PANVK_TILER_MAX_CHUNKS=1`:** glmark2 `terrain` finishes in 8 of 10 runs (68 FPS once, then 33 to 34); in 2 of 10 the group dies: `kbase: group 0 queue 0 fatal error: exception 0xc0 (status 0x008602c0), sideband 0x0000424244421000`, then zink DEVICE LOST (or the client hangs until killed). Queue 0 is the vertex/tiler stream, the address is not one we map (it looks like text, not a pointer). The split layout with the same one-chunk heap hung in its only run. Cause of the 2 in 10 not found: not yet known whether it is our handler state (`tiler_oom_ctx`, scratch FBDs, the kernel's OOM answer) or firmware. **Chased 2026-12-19 (patch 0039, `PANVK_HANG_WATCH=<s>`): cause not found, three suspects ruled out.** (1) The "queue 0" in the first fault report was only the default for a group-wide error; the kmod now names the type. The kernel-side failure is `type 3 TILER_HEAP_OOM` (kbase terminated the group: stats failed `kbase_csf_cs_get_pending_oom()`'s `frag_end > vt_end || vt_end >= vt_start` check, or the chunk request returned `-EINVAL`) and, more often, a **hang**. (2) Hang state, seen 5 times (1 chunk, run 1 to 7 each time): group flags 0, nothing faulted, all three subqueues at a `CALL` (opcode 0x20) inside their command-buffer functions, 2 entries short of done, and the kernel heap context (words 4, 5, 7 = passes started, tiled, fragment-finished) at `N+1, N, N`: exactly one pass in VT, all earlier ones finished, nothing pending. That is the textbook incremental-render request (`pending_frag_cnt` 0, heap at max), so the kernel answers with a null chunk and the firmware has to run a handler; it does not. The handler has run tens of thousands of times in the same process before (`tiler_oom_ctx.counter` 42173). (3) Not handler memory: `tiler_oom_ctx` (counter, FBD pointers, `ir_descs`) was intact in every dump. **Ruled out by experiment (each ran until its first failure; the unmodified driver fails within 1 to 7 runs):** CSG-scope syncs (a debug switch forcing system scope: failed on run 1); `HEAP_SET` re-emitted at every ring entry instead of once per stream as the kernel-ring path does (failed on run 5); KWin as the contending GPU client (run on Pave directly, still failed on run 7; Pave's watcher restarts KWin, so that test was not compositor-free, only KWin-light). **Still open, in order of what I would test next:** which CS the firmware raises the OOM on (our handler is registered only by the fragment stream: if the firmware raises it on the vertex/tiler CS there is nobody to call, which would also explain the hang and the invalid-stats kills as one cause; read the CS_FATAL/CS_FAULT and OOM state of each CSI from a kernel with debugfs, or set a handler on the vertex/tiler stream too); whether a kbase group that is suspended with an OOM pending is ever resumed for it (`kbase_queue_oom_event` exits with `goto unlock` when the group has no slot); and the same test on the Pixel/Tensor kernel or with a kernel that logs (we have no `dmesg` and no pstore without root, so the kernel's "Invalid Heap statistics" and "couldn't handle the OoM event" lines are invisible to us). Not a blocker to ship: a heap that overflows is fatal on the old layout every time; on this layout it works about 8 times in 10 even with a 1-chunk heap, and the normal heap (64 chunks) never overflowed in glmark2.

## Device loss on kbase reaches only those who wait (D-0014, 2026-12-15)

- kbase reports a GPU fault only as a notification on the device fd; nothing signals. A blocking wait that polls the fd learns of it, but anything that only reads (fence status, a semaphore's value, query availability) or waits on the host for a submit never does, unless it reads the notifications itself. Each of those now asks the device (one `poll()` when nothing is pending).
- A compute shader reading 0x10000 faults all three subqueues' kernel groups (exception 0xc1, status 0x001002c1, sideband = the address), not only the compute one: they share the context's address space.
- The fault does not disturb other processes: `vkcube` on Pave kept drawing through five faulting runs, and SurfaceFlinger logged nothing new (only the known `BLASTBufferQueue ... Can't acquire next buffer` while vkcube runs).

## Rebuilding Fedora's mesa in CI (2026-12-18)
- Patch 0037 (written against Mesa main) applies to Fedora 45's `mesa` 26.3.2 with offsets only. The SRPM's spec keeps `Release: %autorelease`; appending `.pave1` expands to `2.fc45.pave1` and sorts after `2.fc45` and before `3.fc45`.
- `rpmbuild -bp --nodeps` fails in `%cargo_prep`: the spec needs Rust's packaging macros, so run `dnf builddep` first. The spec also asks for Rust crates only when built (`%generate_buildrequires`: `paste`, `syn`, `rustc-hash`): `rpmbuild -br`, then `dnf builddep` on the `buildreqs.nosrc.rpm`. A `fedora:45` container on the PC reproduces both in minutes (x86 is enough for `-bp` and `-br`).
- The `mesa` SRPM makes 13 binary packages that require each other at the exact release. Install every one that is installed, but not `mesa-demos` or `mesa-libGLU` (other sources): `mesa-install.sh` picks by source package. `excludepkgs=mesa*` also holds those two back.
- `rpm -q 'mesa*'` does not expand globs; use `rpm -qa`.
- **KWin restart (found and fixed 2026-12-18):** the watcher sent one pid and exited, so after `kill -ABRT` on KWin the new KWin was not matched. `pave stop` then left that KWin and `plasma-keyboard` running: it escalated to SIGKILL only when the group *leader* was still alive after 3 s, but the leader (`dbus-run-session`) had exited and the wrapper's orphan was still in the group. Check the group (`kill(-pgid, 0)`), not the leader. The watcher now runs while the group has members; `watch.log` only with `PAVE_DEBUG=1`.
- **plasmashell does not come back after a KWin crash:** it exits (`Could not create a shell surface object`, `QRhiGles2: Context is lost`) and nothing restarts it: with no systemd in the guest, `startplasma-wayland` fails to reach `org.freedesktop.systemd1` and starts it itself; on a real system `plasma-plasmashell.service` has `Restart=on-failure`. Not worked around (R1); the owner decides.
- The Pave app is not started by `pave start` when the phone has another app in front ("did not come up"): `am force-stop com.termux.pave` and `am start -n com.termux.pave/.MainActivity` over adb, as in the `pave stop` note above.
- **Leftover to clean up later:** `/usr/local/sbin/pave.before-restart-watch` in the guest is the `pave` binary from before the watcher and `stop` fix (2026-12-18). Delete it once the new one has had a few sessions.

## Stopping a Plasma session fast (2026-12-18)
Measured on the phone (Plasma, 23 processes), before and after:

| | before (SIGTERM to the group, 3 s, then SIGKILL; `am` for the app) | now |
|---|---|---|
| `pave stop --session-only`, healthy | 3.07 s | 0.65 s (0.5 s shell, 0.2 s clients, no SIGKILL) |
| `pave stop`, healthy, display and desktop | about 4.1 s (3.07 + 1.07) | 0.5 to 0.7 s |
| display stop alone | 1.07 s (`am` starts a JVM: 1.03 s of it) | 0.1 s through `quit` on the control socket |
| `pave stop` after `kill -ABRT` on KWin | 4.08 s | 0.5 s (0.35 s for the session, 0.1 s for the display) |
| `pave stop -f` | | 0.2 s, everything SIGKILLed |

- **Why the group hung (root cause, measured):** `kwin_wayland`, `plasma-keyboard` and `plasmashell` all catch SIGTERM, but when the whole group is signalled at once these three stay for more than 10 s. Asked *alone*, with everything else up, `plasma-keyboard` ends in 0.2 s and `plasmashell` in 0.6 s, and together in 0.5 s (`shellpair` run). So they hang when the services they talk to (`kded6`, `ksmserver`, `kactivitymanagerd`, the portals) die at the same moment, and KWin hangs while its clients still run. Not the GPU and not Pave: `konsole`, `es2gears_wayland` and `vkcube` end within 0.1 s.
- **Two waves were not enough (attempt 1):** TERM to everything except KWin, its wrapper and the session bus, then the rest, still left `plasmashell`, `plasma-keyboard` and `kwin_wayland` for the 1.5 s cap and SIGKILL (2.67 s in all). **Three tiers work (attempt 2):** the shell (`plasmashell`, `plasma-keyboard`) first, then the other clients, then KWin, `kwin_wayland_wrapper` and the bus (`dbus-daemon`, `dbus-run-session`). The wrapper is in the last tier so that it cannot start a new KWin while the session ends. Nothing needed SIGKILL in five runs. The tiers live in `Desktop.stop_first` and `Desktop.stop_last` (`session.rs`); `stop.rs` does the waiting. Hypothesis, not confirmed (gdb cannot attach under proot): the shell blocks on D-Bus calls to services that are already gone.
- `pave stop` never signals the group before the first status line (`stopping plasma`), and prints the time of each tier. With `PAVE_DEBUG=1` (or the Debug logging switch in `pave`) `stop.log` holds when every process ended and which, if any, needed SIGKILL.
- **Socket `quit`:** the display stops itself when asked on its control socket, so `pave stop` does not start Android's `am` (about 1 s). `am` stays the fallback when the socket does not answer. Two traps found on the way: (1) the Pave screen in front starts the compositor again when only the service is stopped, so the service now closes the screen too (`finishAndRemoveTask`); (2) Android may freeze the process right after `stopSelf`, before the compositor thread has dropped its socket, so the quit thread waits for the compositor and removes `wayland-0` and its lock itself; the control socket removes only the file it bound (inode), because a start that follows must not lose its own.
- **No implicit app launch:** only `pave start`, and Start display in the menu, open the Pave app, and only while Termux or Pave is in front (otherwise Android refuses: the message says so after 5 s; a normal start takes 0.6 to 1.3 s). `pave run`, `pave x11`, `pave status`, `pave doctor` and the menu never do. Opening the app does `pave autostart` (the Autostart setting), which is the app's own doing.
- Reinstalling the APK over the running one makes Android restart its service, and with Autostart on the desktop starts on its own a few seconds later.
- The terminal font is the terminal's business (Termux, Konsole, an SSH client): `pave` chooses colours and symbols only, and falls back to ASCII symbols outside a UTF-8 locale.

## Xwayland socket directory (2026-12-19)
- KWin's `checkSocketsDirectory()` (`xwaylandsocket.cpp`) refuses to make Xwayland sockets unless `/tmp/.X11-unix` exists, is a directory with the sticky bit, and is owned by root or by the user. Fedora's `tmpfiles.d/x11.conf` (`D /tmp/.X11-unix 1777 root root`) makes it at boot; the guest has no systemd, and `/tmp` is Termux's `tmp`, which Termux empties on start. The guest user cannot own it as root, but KWin accepts its own uid, so `guest_env()` (`env.rs`) creates it with mode 1777 when a Plasma session starts. No shim: the same rule, applied by the session starter.
- KWin binds `X0` and `X1` and starts Xwayland on the first client. A client needs KWin's cookie: `XAUTHORITY=$XDG_RUNTIME_DIR/xauth_*` (newest), `DISPLAY=:0`, `XDG_RUNTIME_DIR=/tmp/pave-runtime-<uid>`. Without it: "Authorization required".
- **Starting a session from `proot-distro login --detach` (`guest.sh -d 'pave start'`) kills it** a few seconds later, with nothing in `session.log` (status "plasma stopped"). Start from Termux: `ssh ... pave start` (it blocks the login: run it in the background and read `pave status` from another connection).
- xmessage's text is blank: the guest has no fonts for it (`Missing charsets in String to FontSet conversion`). Not an Xwayland problem.


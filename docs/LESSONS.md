# Lessons: what we learned the hard way

What is true about this phone, its GPU, kbase, proot and our tools, so that nobody finds it out twice. Shortened 2026-12-23: what was superseded is gone (the full text is in git: `git show ca5d9e7:docs/LESSONS.md`).

## Device
- Xiaomi 17T Pro, Mali-G1-Ultra MC12 (Dimensity 9500), Android 17 since 2026-12-16. `/dev/mali0` and `/dev/dma_heap/system` are usable; there is no render node and no GBM.
- Android's EGL cannot import dma-bufs; its Vulkan can (`VK_EXT_external_memory_dma_buf`, `VK_EXT_image_drm_format_modifier`, LINEAR).
- Termux, Termux:X11 and any companion app must share a uid (`sharedUserId com.termux`) to reach each other's sockets.
- No `dmesg`, no pstore and no debugfs without root: the kernel's own messages are invisible.

## Wayland compositor (Pave)
- Zero-copy import of client dma-bufs works, but the system Mali driver keeps stale cache lines for a buffer that is sampled again: import it anew each time it is drawn, destroy the old import after its frame.
- Never block in the compositor: non-blocking acquire, release buffers as soon as the GPU frame that sampled them is done.
- Honour `wl_surface.set_input_region` (Firefox) and refresh the whole buffer on damage through a viewport (Chromium).
- Termux clears its `tmp` directory on start, where the Wayland socket lives: the compositor binds the socket again (inotify).
- Never overwrite a library in place that programs may have loaded: copy to a new name and rename.
- Trace Xwayland stalls with `WAYLAND_DEBUG=1` *with Pave in front*: in the background no frame callbacks are answered, which looks like a stall too.

## Process
- Thermal noise is about ±25 %: always A/B in turns.
- Never store credentials in the repo.
- **"The Pave app did not come up" after `pave stop`:** Android starts the app from `pave start` only while Termux or Pave is in front. `am force-stop com.termux.pave`, then `am start -n com.termux.pave/.MainActivity` over adb brings it up.

## Fedora guest (proot-distro 5.11)
- kbase: CSF uAPI 1.38, GPU id 0xe8800010 (arch 14), 12 shader cores (shader_present 0x3300ff), RAW_COHERENCY_MODE 0, MMU features 0x2830.
- `/dev/dma_heap/system` (248:0) and `system-uncached` (248:1) both allocate and mmap; `DMA_BUF_IOCTL_EXPORT_SYNC_FILE` and `IMPORT_SYNC_FILE` work on both.
- A static glibc binary dies with SIGSYS (signal 31) in native Termux (Android seccomp) and runs under proot. Do not use one as a native Termux tool.
- `am` from the guest needs `--user 0` and ANDROID_ART_ROOT, ANDROID_I18N_ROOT, ANDROID_TZDATA_ROOT, BOOTCLASSPATH, DEX2OATBOOTCLASSPATH; without them it exits 0 and does nothing.
- proot-distro: `--shared-tmp` is needed to share /tmp; `--no-kill-on-exit` blocks the login until all processes exit (use `--detach` for long jobs); `--user` adds no supplementary groups.
- The guest PATH ends with `$PREFIX/bin`: a missing guest tool silently resolves to Termux's bionic one (`gcc` did). Check `command -v` gives /usr/bin before trusting a build.
- A path syscall costs about 190 us under proot (about 40 times native), and every guest process queues behind the one tracer. ioctl, read and write cost little. `scripts/guest/farm.sh` compiles in one login per core for that reason.
- With `TZ` unset, glibc stats `/etc/localtime` on every time formatting.
- Under proot `strace <program>` and `gdb --args <program>` work; attaching either to a running process does not. `/proc/uptime` is fixed: check for reboots through adb.
- A session started in the background lands on the little cores (cpuset): `grep cpuset /proc/self/cgroup` before benchmarking.

## Mesa's AI policy
Mesa asks that AI tools do not change `src/panfrost`, `src/poly` or `src/gallium/drivers/panfrost`. The owner decided on 2026-12-13 that our patches are written by AI anyway: they live in this repository only, are never submitted to Mesa, and each carries `Generated-by: LLM`.

## kbase memory
- A buffer has one mapping. SAME_VA: the CPU's address is the GPU's, and unmapping frees the GPU memory. `KBASE_IOCTL_MEM_ALIAS` maps one region several times back to back for the GPU; the CPU gets `SIGBUS` there. A mapping that crosses 4 GiB must be held while asking for the next one, or the kernel picks the same address again.
- `VK_EXT_map_memory_placed` cannot work on private kbase memory.
- `RAW_COHERENCY_MODE` is 0 (ACE-Lite), which is **not** coherent for GPU writes: the CPU keeps reading a stale line until `dc civac`, or the memory is `GPU_UNCACHED`. Objects in CSF event memory are always fine.
- `MEM_ALLOC` turns every bad-flags error into ENOMEM. `COHERENT_SYSTEM | COHERENT_LOCAL` is refused.
- A gralloc handle on this phone holds three files: one that is no dma-buf (importing it fails with ENOMEM), the pixels, metadata. With only GPU usage the pixels are AFBC, with any CPU usage linear. An NDK build of Mesa cannot ask which it is.
- Test a bionic driver with buffers from gralloc, not only with its own: "loads and draws" said nothing about Android's swapchain, and the app crashed on the first one.
- Android 16 and later take a swapchain's gralloc usage from `vkGetPhysicalDeviceImageFormatProperties2` (AHardwareBuffer usage), and call `vkGetSwapchainGrallocUsage2ANDROID` only when that fails. A test that imitates the loader misses this: use the real one (adrenotools with an AImageReader window works in Termux).
- `MEM_IMPORT` answers ENOTTY to Arm's 24-byte request: MediaTek's kbase takes 40 bytes (zeroed hint fields). `MEM_ALLOC_EX` has a larger MediaTek layout too (72 bytes).
- Imports come back `NEED_MMAP`: the mmap through the mali fd gives the GPU address, the CPU maps the dma-buf fd itself. kbase mappings are not inherited by `fork()`.
- kbase does not zero recycled pages (Panthor's GEM does).
- The timestamp runs at `CNTFRQ_EL0` (1 GHz). Do not measure it: the ioctl takes 40 to 1300 us.

## KCPU queues and CQS objects
- `KCPU_QUEUE_ENQUEUE` takes exactly one command: `nr_commands = 2` gives EINVAL.
- A CPU store to a CQS object wakes nobody. A store followed by `KBASE_IOCTL_CS_EVENT_SIGNAL` wakes a waiter in about 0.3 ms.
- A 64-bit CQS object is 16 bytes (value, then error word), 16-byte aligned. At most 32 objects per command.
- Deleting a blocked KCPU queue signals its pending fences as **success**: only delete queues whose fences nobody else holds.
- 256 KCPU queues per context. `FENCE_WAIT` keeps its own reference to the sync_file.
- A binary sync object signalled a second time needs a new payload, or waits on it pass at once on the old value.
- A suspended group that waits on ordinary memory never resumes: every object a stream waits on must be CSF event memory (patch 0021).
- A GPU wait can outlive the sync object it waits on (the Vulkan runtime destroys temporary payloads right after the submit): the submitter holds them until the entry is done (patches 0024, 0025).

## CSF queues and rings
- **One queue per kernel group is wrong since uAPI 1.35.** A group has one pair of USER_IO pages, and queue n sits at `n * 0x10` in it; every queue's cookie must be mapped once or it does not run. We first took the shared pages for a MediaTek bug. Kernels older than 1.35 need one group per queue (`PANVK_KBASE_SPLIT=1`).
- **Older kernels could draw in parts too, but nobody here can test it.** On uAPI 1.12 to 1.34 each queue of a group has its own USER_IO pages (they were made at `CS_QUEUE_BIND`; 1.35 moved them to the group), and the flag for the out-of-memory handler exists since 1.12. So one group for all queues should work there with `io_block_offset = 0` and `csi_handlers` also set in the 1.18 request, about ten lines in `kbase_kmod.c`. Read in the interface header only, never run: this phone has a newer kernel, and `PANVK_KBASE_SPLIT=1` does not imitate an old one. Until somebody with such a kernel tests it, the driver keeps one group per queue there, with 1 GiB of geometry per render pass and a lost device beyond.
- A ring entry must start on a 64-byte line the firmware has not fetched yet: pad every entry to 64 bytes.
- **A completely full ring faults** (`CS_CONFIG_FAULT`, 0x40). `CS_EXTRACT` points at the instruction being run, and the firmware counts by lines: round it down to 64 bytes and keep one line free (patch 0026).
- After a fatal error `CS_INSERT` and `CS_EXTRACT` are no record of what happened. The progress objects are.
- `cs_move64_to()` cannot load ring registers with values of 2^48 or more (patch 0027).
- An entry takes about 6 us back to back, 1 to 2 ms with a CPU wait for each.
- A GPU access to an unmapped address: `GPU_QUEUE_GROUP_ERROR`, exception 0xc1, the address in the sideband, within 20 ms. The group is dead, a new one works.
- `read()` on the mali fd never blocks: `poll(fd, 0)` before each. One notification per read; an `EVENT` hides errors behind it.
- HIGH and REALTIME group priorities are allowed on this phone.
- `MAX2(deadline - os_time_get_nano(), 0)` reads the clock twice and can give a negative timeout.

## Testing Vulkan on kbase
- `vulkaninfo` creates a `VkDevice` and prints nothing when that fails: to check enumeration alone, use a program that stops at `vkEnumeratePhysicalDevices`.
- Every `VkDevice` needs its own `open()` of `/dev/mali0`: a dup is the same context.
- `api.external.{fence,semaphore}.sync_fd.export_multiple_times_temporary` take about 34 s each. Give single-case runs more than 20 s.

## Heavy frames lost the device: the tiler heap and incremental rendering
- **The firmware keeps its own copy of a tiler heap context for each group that uses it** and writes it back over the other group's. With one kernel group per subqueue, the vertex/tiler and the fragment group both used the heap, its counters went wrong, and kbase terminated the group at the next out-of-memory event. Patch 0022 works around it for old kernels (only the vertex/tiler group uses the heap, chunks come back one pass late, an overflow is fatal, 512 chunks). Patch 0038 removes the cause: one kernel group.
- **What the kernel does when the heap is full:** `kbase_csf_cs_get_pending_oom()`. If the group was created with the tiler OOM flag (`csi_handlers`) and no fragment job is pending, it answers with a NULL chunk and the firmware calls the group's exception handler: that is incremental rendering. Without the flag the group dies.
- **The firmware keeps one OOM handler per kernel group**, and it runs on the fragment stream. A second `SET_EXCEPTION_HANDLER` on the vertex/tiler stream makes the first one fault (`CS_INVALID_INSTRUCTION`, 0x49).
- **A heap of one chunk cannot make progress:** the handler ran 48,659 times inside one render pass until the kernel gave up. That looked like a rare hang (2 runs of 10) and cost a day. From 2 chunks on it works: glmark2 terrain 15 of 15 runs each with 2 and 3 chunks (peak = cap, so they did overflow), 69 to 72 FPS against 71.
- `tiler_oom_ctx.counter` counts the handler's runs and starts at 0 in every render pass. `PANVK_HEAP_STATS=1` logs the heap's size and peak, `PANVK_HANG_WATCH=<s>` the rings, the heap context and the counters of a stuck wait. The heap context can be read by mapping its GPU address through the mali fd (words 4, 5, 7: passes started, tiled, finished).

### Drawing in parts, checked pixel by pixel (2026-12-23, `tools/ir-test`, patches 0107 to 0110)
- **Three errors were in the driver, not in the hardware:** a pass suspended in one command buffer and resumed in another gave the handler the address 0 (lost device); multisampled-to-single-sampled passes that load kept garbage in tiles without geometry; both are fixed.
- **A tile without geometry in one part is neither loaded nor stored.** That is right as long as the spill image *is* the attachment. When it is another image (ms2ss), the first part needs `always` on its store.
- **A test of drawing in parts must prove that the heap overflowed**: the driver counts the handler's runs (`PANVK_HEAP_STATS=1`). And it must be seen to fail: with a last part that loads the wrong thing 433 of 578 cases were wrong, with middle parts that store nothing 554; the other 24 write or keep nothing.
- **Open, not solvable from outside: the tiler can lose a chunk when the handler gives the chunks back while other programs create and destroy GPU contexts.**
  - Seen as: a shader core reads garbage (exception 0xc0 to 0xc2) while a part is drawn, or the handler runs for ever without anything completed. Never with one program on the GPU (2,368 passes, and 30 cases 90 times each). With three neighbours that only make devices: 5 to 8 lost devices per 1,000 passes that overflow a heap of 2 or 3 chunks. With the old real limit of 64 chunks: 4 in about 2,100 with neighbours of high priority, 0 in about 2,100 with neighbours of medium priority.
  - A trace from the handler shows it: a healthy run gets both chunks in the completed list, alternating. The failing one gets a list with one chunk; after the last release the tiler went on in the second chunk and the first was gone. The kernel's count of chunks is unchanged, the private word that counts out-of-memory events goes on normally.
  - Tried without effect: zeroing the tiler contexts before the release; the release as the last instruction; pauses before (worse: up to 47 per 1,000) and after it; `FINISH_FRAGMENT` deferred, with a wait; drawing and releasing in two runs of the handler. Not allowed in the handler: `REQ_RESOURCE` (0x49), `PROT_REGION`; releasing chunk by chunk faults, because a chunk's header is not a plain pointer to the next.
  - What we did instead: the limit is 256 chunks (512 MiB) since patch 0110, so that a real program hardly ever needs the handler. That is not slower.
- **`PANVK_TILER_MAX_CHUNKS=2` tests must have the GPU for themselves.** `ir_test` takes a lock for its GPU part, so its four parts still share the CPU work.
- **Overlapping viewports: the order of the primitives is wrong, with every heap size** (2 of 572 cases of `ir-test`). A draw that writes `gl_ViewportIndex` is rasterized once for each viewport, so in a pixel that belongs to two viewports the later viewport wins, not the later primitive. That is a limit of D-0021, since patch 0147 for vertex and tessellation shaders too; programs rarely let viewports overlap.

### Shaders that write memory, and tessellation (2026-12-23, `tools/gfx-test`)
- **v14 runs the vertex shader of a visible vertex twice** (position, then varyings), and may start a run over while other programs use the GPU. So a counter in a vertex shader ended at twice the number, and even stores that only the position run may do happened twice now and then (6 processes at once show it). Such a shader has to run as a compute shader.
- **A geometry shader ran once per emitted vertex** (and once more to count): with stores it now runs once per primitive and keeps its outputs.
- **`nir_opt_gcm()` moved a load out of a loop, and out of the `if` in front of it.** `if (pointer != 0) x = *pointer` then reads address 0 although the shader asks first, and the device is lost. The pass asked only whether a load may be reordered, not whether it may run for nothing. It was seen with the driver's own index buffer pointer (`robustness2...vertex_attribute_fetch...dontunroll`) and first worked around there; patch 0136 fixes the pass. A driver has its own names for such loads (`load_global_pan`): a fix that only knows Mesa's common ones passes its unit tests and changes nothing in the driver.
- **Compute kernels have 32-bit pointers in NIR** (`nir_get_ptr_bitsize()`), libpan's have 64-bit ones: stay `MESA_SHADER_KERNEL` until the last lowering, or a new deref cuts the address in half.
- **Scratch memory is as large as the GPU has threads:** 2 KiB per thread are 44 MiB. One per command buffer took 774 MiB in one CTS case; now the device has one for each size.
- **Sync objects start at 1, and a wait is "greater than":** the next sync point is `progress_seqno + relative_sync_point + 1`. A large add must not overtake older pending ones, or it releases their waiters too early. A loop on the GPU therefore must take the same number of sync points however often it runs.
- The barriers have to know the tessellation stages, and that a compute shader can run for a vertex shader.
- **The reference tessellator computes in 16.16 fixed point:** edges deviate by about 2e-4 from the exact ones, and odd spacing with an inner level of 1 crowds quads. Not driver errors: a test needs tolerances with a reason.
- To read what the GPU wrote into a pool from the CPU, invalidate the cache first; else a dump shows old zeros.
- The heap for geometry is one allocation with 128 MiB per queue. The kernel commits from its start on, so using the second queue's part takes the first one's memory too.

### Depth bounds, early tests, clip distances (2026-12-23, `tools/gfx-test depth`)
- **Early fragment tests do not stop a shader from running:** the GPU shades whole quads, so a covered pixel's neighbour runs too, and its stores happened. Such a shader now asks the depth unit itself first (ATEST at its start) and ends the thread if it fails.
- **With clip or cull distances in the fragment shader, "early" must come after them:** a pixel that is clipped may neither store nor count nor write depth. So the depth test moves into the shader in that case.
- **A draw without a fragment shader was not clipped at all:** nothing asked the distances. It gets a small shader of the driver's own; so do depth bounds without a fragment shader.
- Depth bounds do not exist in the GPU. The shader reads the stored depth from the tile and drops the samples outside. Only pipelines that use them get this second shader, made on first use.

### Direct3D 12 through vkd3d-proton (2026-12-24, patches 0146 and 0147)
- **A feature bit alone can keep a whole API out.** The driver did robust image reads right all along, but said no to `robustImageAccess2`. Compare the bits with the hard requirements of DXVK and vkd3d-proton (`device.c`) after each driver change, not once.
- **vkd3d-proton refuses single pipelines too** (`d3d12_device_validate_shader_meta()`, error 0x80070057): a shader that writes the layer *or* the viewport index needs both features. The program starts, but parts of the picture are missing: read its log before believing a picture.
- **On this hardware `gl_ViewportIndex` has no place of its own among the varyings**: Mesa's table gives it the byte of `gl_Layer`. The driver draws once for each viewport, so the fragment shader takes the index from there.
- **CTS has no case with several viewports and an indirect draw.** Drawing a second time needs the tables of the first time back, because an indirect draw moves on through them, and primitives must be counted once. `tools/gfx-test vport` checks both; it fails with 932 wrong pixels, or four times the primitives, when either is taken out of the driver.
- vkd3d-proton's own messages cannot be seen in DroidDeck 0.8.0085: it sets `VKD3D_LOG_FILE` to a Linux path, which a Windows program cannot open.

### Depth bias (2026-12-25, `tools/gfx-test bias`, patch 0148)
- **Mali biases triangles only.** Real lines and points stay as they are, as Vulkan wants it. But a triangle that the driver itself turns into lines or points has to get its bias in the shader. For filled triangles the hardware follows Vulkan's formula exactly, clips against the depth range before the bias and clamps after it.
- **Values for a draw do not belong into `cmdbuf->state.gfx.poly`:** `panvk_cmd_draw_inner()` clears it for each draw. The shader then read address 0 and the device was lost (exception 0xc1).
- **The hardware rounds vertices to 1/256 pixel.** On steep triangles that alone moves the depth by up to 1.6 steps of slope/256, so a test needs a tolerance for it on edges that were cut.
- lavapipe is no reference for biased lines and points, nor for D32 with cut triangles. It is one for flat values and polygon modes.

### Vertex shaders that write memory: two cases the first version forgot (2026-12-24, `tools/gfx-test view`)
- **A draw that produces no position was skipped as a whole,** and with it the stores of its vertex shader. Skipping is only right if no stage writes memory.
- **Multiview did not reach the driver's own geometry shaders** (polygon modes, vertex shaders with stores): they drew the first view into all of them. Such a draw now runs once per view.

### Memory and events shared with the CPU (2026-12-23)
- **Imported memory needs `BASE_MEM_COHERENT_LOCAL`:** without it one shader core does not see what another wrote. It failed `memory.dma_heap_memory.shader_access*`.
- **`vkCmdWaitEvents` with only `HOST`:** the driver waits per queue for the stages that set the event, and the CPU is no queue. Now each event has an entry for the CPU.
- **A copied fence is late:** a payload copied to another fence is written by a KCPU queue, and copies on two queues can arrive in the wrong order. The present fences of a swapchain are such copies. The CPU now looks at the original (`tools/gfx-test fence`).

### Shader cache and compile times (2026-12-24)
- **A list that grows by 8 slots at a time ate 3.7 GB:** Mesa's queue for writing the shader cache runs at the lowest priority, and proot makes files slow. 1.7 million old slots stayed in the allocator's holes. It doubles now. Found by looking at what the grown memory contained: always the same two function pointers.
- **"The GPU hangs" can be the compiler.** `spirv_assembly.constant_data` writes an array of up to 262,128 elements at once, so the shader has one store per element. Three passes of Mesa compared every store with every other (minutes), and the scheduler of the Mali compiler kept a bitset of n bits for instruction n (more than 4 GB: Android killed the program). CTS calls that a watchdog timeout, and our list of open bugs blamed the GPU's watchdog. It is the CTS's own, on the CPU.
- **How it was found:** a library in `LD_PRELOAD` that takes the call stack of the main thread every 20 ms from a second thread, and counts the functions. `ITIMER_PROF` does not fire under proot. Watch `RssAnon` next to it.
- CTS runs do not need the cache: `MESA_SHADER_CACHE_DISABLE=true` saves memory and disk (it had reached 1.1 GB).

## X11 through DRI3 without a DRM device (2026-12-23)
- **A failing `DRI3Open` is no obstacle:** Mesa then takes the X server's GPU to be the same and sends linear dma-bufs. Do not go back to MIT-SHM: the owner's decision.
- **Such an X server reads with the CPU and knows no fences of a dma-buf.** So the driver waits for the image and cleans the caches before it presents. Without that, FIFO and IMMEDIATE showed unfinished images (11 of 21 cases wrong), MAILBOX not, because Mesa waits there anyway.
- **An X server without glamor needs `miSyncShmScreenInit()`.** Glamor calls it otherwise. Without it `FenceFromFD` fails without a word, and no image ever appears.
- In Xwayland, ask for the `wl_buffer` with `create`, not `create_immed`: if the compositor refuses the image, `create_immed` ends the connection, and the whole X server with it. Until the answer comes, the image is copied.
- **Termux:X11 resets itself when its last program goes.** One that connects at that moment is told "does not support presentation" (3 % of short CTS cases). Keep another program connected while testing.
- KWin without a screen (`--virtual`, `KWIN_COMPOSE=Q`) takes no dma-bufs and answers frame callbacks about twice a second: good for comparing pixels, not for speed. A second KWin on the GPU inside Plasma hangs at start, also with the older driver; not looked at.
- **"zink" and a high frame rate do not prove a picture.** `es2gears_x11` said zink and 462 fps, and its window was empty: EGL had no way to present on X11 (patch 0137). Look at the screen, with the environment of the real session (`/proc/$(pgrep -x plasmashell)/environ`): a plain login lacks `GALLIUM_DRIVER=zink`, and there the same program drew on the CPU, visibly.
- To try another Xwayland: put its directory first in `PATH` when the session starts. Start the session through Termux's `proot-distro login ... --no-kill-on-exit`: a login over SSH ends its children when it ends.

### Test runs
- **At most two CTS processes at once.** Eleven at the same time filled the memory, and Android ended Termux with everything in it (`LOW_MEMORY`, 2026-12-23). The phone went on.
- **Eight CTS cases can take the phone's whole memory:** `renderpasses.dynamic_rendering.*.local_read.max_remapped_attachments_with_gap_write_*` (CTS 1.4.7.2, `vktDynamicRenderingLocalReadTests.cpp`). Two errors in the test, none in the driver:
  - It reads its image buffers from `HOST_CACHED` memory that is not coherent, without `vkInvalidateMappedMemoryRanges` (it invalidates only the other buffers). So it sometimes sees old lines of the CPU's cache: whole rows of 64 bytes. Four of the eight fail almost every time when they run together, one of them about 1 of 15 times in a longer list; `1.pave5` the same.
  - When it prints the difference, the padding of the last row is computed from the rows before it. If the last row is the longest, the number wraps, and it builds a text of 4 GB. Android ended Termux twice on 2026-12-24.
  - Proof: with `PANVK_DEBUG=no_wb_mmap` the driver offers no cached memory, and all 8 pass, 40 times out of 40. Run them only so, and leave them out of other lists.
- **A loop over test cases needs the memory watcher too,** not only the large runs.
- **Big cases one at a time:** three programs that each need gigabytes for one shader leave Android without memory. Run a watcher that ends the largest one below 1 GB of free memory: it was needed.
- A new clone does not have this repository's `user.email`: set the noreply address before the first commit there.
- Mesa's own list has cases twice. `sort -u` first, or two of the parts run the same case.
- A CTS case that ends with "touch interval" is often only slow: run it alone before looking for a bug.

## Device loss
- kbase reports a GPU fault only as a notification on the device fd; nothing signals. Everything that only reads (fence status, a semaphore's value, query results) must ask the device itself (patches 0034 to 0036).
- A fault in one subqueue kills the groups of all three: they share the address space. Other processes go on: `vkcube` kept drawing through five faulting runs.

## Rebuilding Fedora's mesa in CI (2026-12-18)
- Patch 0037 (written against Mesa main) applies to Fedora 45's `mesa` 26.3.2 with offsets only. The SRPM's spec keeps `Release: %autorelease`; appending `.pave1` expands to `2.fc45.pave1` and sorts after `2.fc45` and before `3.fc45`.
- `rpmbuild -bp --nodeps` fails in `%cargo_prep`: the spec needs Rust's packaging macros, so run `dnf builddep` first. The spec also asks for Rust crates only when built (`%generate_buildrequires`: `paste`, `syn`, `rustc-hash`): `rpmbuild -br`, then `dnf builddep` on the `buildreqs.nosrc.rpm`. A `fedora:45` container on the PC reproduces both in minutes (x86 is enough for `-bp` and `-br`).
- The `mesa` SRPM makes 13 binary packages that require each other at the exact release. Install every one that is installed, but not `mesa-demos` or `mesa-libGLU` (other sources): `scripts/guest/setup.sh` leaves those out, because the archive does not have them. `excludepkgs=mesa*` also holds those two back.
- `rpm -q 'mesa*'` does not expand globs; use `rpm -qa`.
- **KWin restart (found and fixed 2026-12-18):** the watcher sent one pid and exited, so after `kill -ABRT` on KWin the new KWin was not matched. `pave stop` then left that KWin and `plasma-keyboard` running: it escalated to SIGKILL only when the group *leader* was still alive after 3 s, but the leader (`dbus-run-session`) had exited and the wrapper's orphan was still in the group. Check the group (`kill(-pgid, 0)`), not the leader. The watcher now runs while the group has members; `watch.log` only with `PAVE_DEBUG=1`.
- **plasmashell does not come back after a KWin crash:** it exits (`Could not create a shell surface object`, `QRhiGles2: Context is lost`) and nothing restarts it: with no systemd in the guest, `startplasma-wayland` fails to reach `org.freedesktop.systemd1` and starts it itself; on a real system `plasma-plasmashell.service` has `Restart=on-failure`. Not worked around (R1); the owner decides.
- The Pave app is not started by `pave start` when the phone has another app in front ("did not come up"): `am force-stop com.termux.pave` and `am start -n com.termux.pave/.MainActivity` over adb, as in the `pave stop` note above.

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

## Issue #1: what "received CSF CPU queue dump notification" means (2026-12-19, source reading only)
- The line is printed by the **user-space driver**, not the kernel: the old Termux series' `kbase_kmod.c` (`kbase_log_csf_notification()`, `mesa_logw`) logs it when it reads a `BASE_CSF_NOTIFICATION_CPU_QUEUE_DUMP` event from the device fd. Our series reads the same event and ignores it (patch 0010).
- kbase (r52 tree in `~/research/kbase-r52`, `csf/mali_kbase_csf_cpu_queue.c`) raises that event from `kbasep_csf_cpu_queue_dump_print()`, which has two callers: a read of the `cpu_queue` debugfs file (root only, so not on the reporter's tablet), and `kcpu_fence_timeout_dump()` (`mali_kbase_csf_kcpu.c`), run when a KCPU `FENCE_SIGNAL` command has waited longer than `KCPU_FENCE_SIGNAL_TIMEOUT` and `fence_signal_timeout_enabled` is set. That dump also prints the active CSGs, the GPU and KCPU sync state to the kernel log as `dev_warn`, then waits up to 3 s for user space to hand back its CPU queue table (`KBASE_IOCTL_CS_CPU_QUEUE_DUMP`); neither series answers, so the kernel logs "Dump error! (time out)". The default of `fence_signal_timeout_enabled` and the timeout value are not in our partial tree.
- The old series makes a KCPU queue `CQS_WAIT` (syncobj > target) followed by `FENCE_SIGNAL` for every blocking wait, and keeps it pending when the caller's own timeout ends first. So the reporter's last line says: **a wait on GPU progress went unanswered for longer than the kernel's fence-signal timeout**, i.e. the GPU stopped making progress (a hang or a queue stuck behind a wait), or a pending KCPU wait whose target never came. It is a symptom of a stall before the crash, not a fault report: there was no `GPU_QUEUE_GROUP_ERROR` line before it.
- What this changes for §6.11: hypothesis (a), a render pass larger than the tiler heap, ends in a group error, not a stall, on the old layout; a stall fits (c) a missing or wrong wait better, or a hang. The kernel's own lines (the `dev_warn` dump, the reset that should follow a hang) are what the reporter's `dmesg` or `console-ramoops` would show, which is what I-1 asked for. The reporter's tablet (uAPI 1.21) uses the split layout in our series too (1.35 is needed for one kernel group).

## KWin's frozen frame-callback clock, and Firefox inside KWin (2026-12-19)
- **Cause of the blank Firefox (fixed): Pave discarded presentation feedback for commits without a new buffer.** KWin's nested Wayland output (`src/backends/wayland/wayland_output.cpp`) attaches a single-pixel buffer once, then every frame commits only its subsurfaces and asks `wp_presentation_feedback` on the main surface; `framePresented()` is the only place its `RenderLoop` learns a presentation time, and `WorkspaceScene::frame()` gives clients `lastPresentationTimestamp()` as their frame-callback time. With every feedback discarded, the time never moved: `es2gears_wayland` on KWin's socket got 641 callbacks in 6 s, all `76682025`; on Pave directly the times advanced by 8 ms. presentation-time says one feedback per `wl_surface.commit`, discarded only when superseded or destroyed, so a commit without a buffer is still a content update. Fixed in `wayland/core` (commit d90a5d4, test `feedback_is_presented_for_every_drawn_commit`): 597 callbacks, 460 distinct times. Firefox 162 with `MOZ_ENABLE_WAYLAND=1` under KWin now draws its first-run page, takes taps and keys, and loads `about:support` typed into the address bar.
- **Firefox still renders in software, three reasons, in order.** (1) Its GPU probe (`/usr/lib64/firefox/gfxtest glx -w`, with `MOZ_GFX_DEBUG=1` it logs) exits with status 1 inside libpci before testing EGL: `/sys/bus/pci` exists, so Firefox calls `pci_init()` without an error handler (gecko `glxtest.cpp`), libpci's proc method finds `/proc/bus/pci` but cannot open `devices` (Android's SELinux), and libpci's default handler calls `exit(1)`. about:support then says WebRender `blocklisted` by `env`, WebGL "Exhausted GL driver options". In a one-off guest login with an empty file bound over `/proc/bus/pci/devices` (diagnosis only, not kept) the probe passes: EGL, `zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))`. (2) The same probe reports `MESA_ACCELERATED FALSE` (Zink on the no-render-node path of patch 0037). (3) OpenGL ES 2.0 was too little for hardware WebRender; since patch 0062 programs get ES 3.1. Fixing (1) is upstream Firefox (an error handler, or not exiting the probe) or an owner decision; no shim.
- **KWin's Overview is slow and KWin is not CPU bound.** With animations slowed 8x (`AnimationDurationFactor`, restored afterwards) Pave received 26 to 29 frames a second from KWin during Overview (12 to 17 in a second run); KWin's main thread used about 0.14 s of CPU in a 2 s window; blur was not loaded. A simple client inside KWin (`es2gears_wayland`) runs at 103 to 105 fps, so KWin's frame pacing is not the limit; the effect's GPU work through Zink is the suspect (Phase 7, P-6). Not looked into further.

## KWin stalls under an unthrottled GPU client (Issue #1 I-2, 2026-12-19)
- In 30 minutes of `glmark2-es2-wayland --run-forever` inside Plasma, KWin twice sent Pave nothing for 24 s and about 30 s while glmark2 rendered on at 540 to 690 FPS (its other passes: about 210). Pave's per-second stats line is written whenever anything happens (a commit, a frame, a busy or skipped frame), so silence means KWin made no commit. The Android composer's frame rate fell to 0.3 at the same time only because the screen did not change.
- Ruled out: Plasma's idle handling (`kscreenlockerrc` `Autolock=false`, powerdevil not running in the guest) and Android's cached-app freezer (Pave and Termux share uid u0a448, `UidRecord ... TOP`; `isFrozen=false`). Not tied to one scene: it hit one pass of three, in different scenes.
- The same 30 minutes straight on Pave (no KWin) had no gap in the 25 minutes the logcat buffer covered, score 340. So the stall needs KWin in the path.
- **Owner's observation (2026-12-19): the benchmark also got dimmer during the stall**, so it was Plasma's idle dimming/blanking path (a KDE behaviour), not GPU starvation; my GPU-starvation guess is withdrawn. Which component dims without powerdevil running was not looked into; the owner chose to skip it.

## The driver package left out Mesa's drirc files, and KWin got slower on ES 3.1 (2026-12-20)
- The spec deleted all of `%{_datadir}/pave-mesa`, which also held `drirc.d`. The driver is built with `--datadir=share/pave-mesa`, so it looks for its per-program defaults in `/usr/share/pave-mesa/drirc.d` (its DATADIR), never in Fedora's `/usr/share/drirc.d`. With the directory gone, no drirc entry applied, silently. Check with `strings libvulkan_panfrost.so | grep drirc` and `rpm -ql`. The spec now keeps the directory and fails the build if the files are missing.
- Turning on geometry shaders and transform feedback lifted Zink to OpenGL ES 3.1, and KWin, which picks its paths from the GL version, composited much slower: glmark2 inside Plasma 144 against 256 to 261. A client-only A/B (same KWin, `VK_DRIVER_FILES` pointing at the unpacked old RPM, no install) showed the driver itself was faster (159 against 128), and restarting Plasma with `panvk_enable_gs_xfb=false` in KWin's environment brought 261 back. So: when a feature changes what the compositor sees, A/B the compositor separately from the client, at the same output size (Pave's output changed from 1280x1496 to 2456x1280 between runs, which moves every score).
- **Compare two drivers in many short pairs, not in a few long runs** (2026-12-25): whole vkmark runs differ by up to 20 % with the same driver, and three rounds made a new driver look 7 % slower. 16 pairs of 0.8 s for one scene without a window (`vkmark --winsys headless -b cube:duration=0.8`), the order changed each time, gave +1.7 % ± 1.9.
- Benchmarks inside nested KWin are bound by presenting, not by the GPU, when every scene shows about the same FPS (vkmark 329 to 380 in every scene with KWin on ES 3.1, 661 with KWin on ES 2.0).

## Geometry path: bugs that CTS does not see (2026-12-22)
- `panlib_1d(n)` counts **workgroups**, not threads. The prefix sum of the transform feedback counts was started with 1024 per counter: they raced and wrote past the buffer. It took a draw with many primitives and a run-time number of vertices to lose the device; every CTS case passed.
- `src/poly`'s scans assume 32 lanes per subgroup, Mali has 16. Our kernels in `libpan/geometry.cl` use blocks of 16 x 16.
- `info.writes_memory` is also true for a shader with transform feedback. Code that asks "does this shader have side effects?" must look at the instructions.
- A barrier that names only the transform feedback stage did nothing, because no subqueue claimed the stage. That was the "tiny kernel flakes" pattern: random, about one run in five for one case, but every run of ten for a list of 30. When a flake looks like a timing problem, check first which stages map to which subqueue.
- kbase does not zero recycled pages (Panthor's GEM does). Anything that counts on zeros must say so; `PAN_KMOD_BO_FLAG_UNINITIALIZED` is for what does not. Forgetting it for the command buffer pools doubled the recording time of a heavy frame.
- Memory that a draw takes from its command buffer stays there until the reset, times the frames in flight. For anything larger than a few KiB use memory that starts over.
- Test the installed driver with its real ICD path (`CTS_ICD=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`). An empty `CTS_ICD=` means the dev driver, and gave a wrong comparison.
- **Time a release build against the release package.** The dev build has asserts and less optimization; comparing it with the installed package made the new driver look 12 % slower. `~/build/mesa-rel` in the guest has the package's options, its ICD is `~/.local/share/pave-dev/icd-rel.json`.
- A single-thread setup kernel in front of every draw runs with cold caches behind a barrier: its code size and its number of memory accesses are the cost, not its arithmetic. 160 instructions instead of 339 and one allocation instead of three saved 5 ms in a frame of 256 draws. `KRAID_DEBUG=print src/panfrost/clc/panfrost_compile ...` (the line ninja runs) prints the machine code.
- What decides which variants of a shader are compiled must be in `panvk_hash_state()`. The disk cache makes a missing key look like a random failure that depends on what ran before.
- `info.outputs_written` is empty until the I/O is lowered.
- A NaN in `gl_Position.w` alone does not drop a vertex: the lowered viewport transform clamps 1/w to a number. Make x, y and z NaN too.
- Culling, line modes and the like depend on the primitive that is rasterized, not on the input topology, once there is a geometry shader.
- After `phone-sync.sh` everything patched is rebuilt (6 minutes), because it resets the tree. Copying single files into the guest's `~/src/mesa` rebuilds only what they touch (7 s for one file of `src/poly`).

## BCn emulation: what an hour of measuring showed (2026-12-22)
- Whether an emulated texture needs its original blocks depends on one usage bit, TRANSFER_SRC. DXVK and vkd3d-proton always set it. A saving that depends on its absence does not reach DirectX games.
- AFRC at 4 bits per component looks harmless on colours and costs 20 dB on normal maps. Measure each kind of content, not only photos.
- A fragment shader that fetches the same block for each of its 16 texels is faster through the texture unit than through a buffer address (BC7 2.86 against 3.04 ms). A compute shader that fetches it once does not care.
- The upload bench swings by about 10 % from run to run and more next to a build. Compare in turns (old, new, old, new), at least three times, with nothing else running.
- 0 A.D. limits itself to 60 fps (`adaptivefps.session`), whatever vsync says. Lift it before comparing drivers.
- Wait for ninja's link step before copying a driver out of the build tree, and check with `cmp` that the copy differs from the last one. Once the old driver was measured as the new one.
- `~/build/mesa-rel` needs `~/build/reltools` first in PATH (`mesa_clc not found` otherwise). With the compile helpers (`farm.sh start`, `~/kwin/farm/bin` in PATH) a full build takes under 4 minutes; copying one changed file into `~/src/mesa` instead of `phone-sync.sh` takes 15 seconds.

## BCn at 2x, and an exact mode that is packed (2026-12-23)
Results: [tools/bcn-test](../tools/bcn-test/README.md). What to remember for the next time:

**Measuring**
- **A native reference with wrong colours can be another scene.** Raw BC3 blocks read as ASTC are opaque magenta: trees became solid quads, 0 A.D. 10 % faster. Look at the reference's picture, above all at its alpha, before comparing with it.
- **Check in the driver's log which way really ran.** A lost quote dropped a switch in three comparisons, and once the "native" driver was an old build that did not know the switch. Two ways that give the same numbers in every row are a warning, not a result.
- **Check that the build worked before measuring.** Twice a build had failed or was cut off by a time limit, and the old binary was measured as the new one.
- A gain must come back on a quiet phone. Writing blocks by address was 26 % faster four times in a row and 0 % seven times later. The sign: the untouched driver had changed too.
- The phone has two states, cool and hot, 20 % apart in games. Only runs in turns can be compared; turn the order around once.
- GPU clock and busy time without root: `tools/bcn-test/gpu_clock.py` (perfetto, `power/gpu_frequency` and `power/gpu_work_period`). GPU timestamps around an upload mean nothing while another program uses the GPU.

**Mali-G1**
- The texture unit ignores the unused bits of an ASTC block. A transcode can hide there what it needs to give the original block back.
- ASTC in the 8-bit decode mode filters at full rate, in the FP16 mode at half. sRGB is always 8 bits. EAC has only one mode.
- Writing whole 4x4 blocks to the U-interleaved layout by address is 20 to 50 % faster than an image store per texel, and it also reaches formats without storage support (R8G8B8, R16G16B16_SFLOAT).
- AFBC that is packed to the byte costs nothing to unpack. Only the bytes read limit the speed. A superblock of one colour is its header only.
- Which formats the GPU samples: ask ARM's own driver on the phone (`cmd gpu vkjson`).
- A faster shader can make an overlapped pipeline slower: when all steps wait for memory, it takes the memory from the others.

**Kraid (Mali's shader compiler in Mesa)**
- Real loops with arrays in them cost dozens of spills and several times the run time. Unroll, or pack the array into a few integers.
- 16-bit floats overflow silently at 65504: sums of squares of 8-bit values do.
- An array indexed by the loop's variable goes to memory in a real loop. Turn the words in place instead (`v = v.yzwx`) and use the first.
- Spills outside of loops cost little, spills inside cost everything. Kraid moves values out that a loop does not use. Count registers per block of the dump, not only the number of spills.
- Bytes to 16-bit floats and back is the dear part, not the arithmetic. `(v & 0x00ff00ff) * k` handles two texels in one multiplication, also with k below 0 as long as each sum is not.
- Written-out loops turn table lookups into constants (fast), but the scheduler starts on all rounds at once (registers). Measure both.
- The same shader takes 6 or 7 ms from one start to the next and always the same within one: where its memory lands decides. Compare several starts.

**Pipelines linked from libraries (DXVK's first picture)**
- DXVK draws the first pictures of a new pipeline with one that is linked from libraries, and swaps in the optimised one later. A driver error that only those have shows as a flash, or not at all in a benchmark. `dxbc11 first` looks at the first picture; `DXVK_CONFIG="dxvk.enableGraphicsPipelineLibrary = False"` tells whether they are to blame.
- What is baked into a shader must be known before it is compiled. The place of PanVK's dummy sampler depended on a count that was set after the compile, so reads without a sampler gave 0.
- A comparison of two drivers hides an error both have: picture 0 was black in all three modes and counted as equal. Check one picture against its known contents.

**Texture encoders**
- **An error weight of nearly 0 is a licence for any colour.** Weights by "how much a screen shows" made black channels the mean of the others: green and yellow spots. Limit the darkest value instead, and never let a weight come near 0.
- **No weights at all is wrong too:** in a nearly pure colour the bright channel then pays for the two dark ones, and that is the one a screen shows. A mild weight for a channel that is dark in the whole block solves both.
- Test textures must contain pure colours (coloured light, neon), not only photos and grey. Mine did not, the CTS found it. Do not tune on the CTS's blocks then, make a texture that has the property.
- A mean of decibels hides wrong colours. Look for the largest error per block, and look at that place enlarged.
- Compare the loss with what the source format lost itself. That tells whether more work is worth it.
- When rounding, choose by the number before it was rounded, or ties always go the same way and a whole area gets a tint.

**Vulkan and tests**
- The border colour is used in the channels the *BC format* has. When BC1_RGB is kept as RGBA8, the view's swizzle must put 1 into alpha. CTS did not notice; `tools/bcn-test/bcn_border.c` does.
- vkd3d-proton does not clear new memory. A test that expects zeros finds "errors" of its own.
- A test copy whose result nobody reads is not a test.

## Steam and games in DroidDeck (2026-12-24)
- **A still menu sends no frames.** A low number in the app's `[stats]` lines means slow only while something moves.
- **8 fps in Steam's menu was software compositing**, not the driver: one thread (`VizCompositorTh`) took 120 ms per frame. `DD_STEAM_SOFT_COMPOSITING=0` gave 100 and more.
- **The phone caps the CPU clock by the name of the app in front:** 1.85 of 4.21 GHz for DroidDeck and Termux, all of it for benchmark names (the same busy loop from adb). The variant `com.ludashi.benchmark` therefore runs faster and gets hot: 45 C after a few minutes.
- **ANGLE's Vulkan back end cannot draw Steam's windows on X11:** it offers only the visual of the root window (depth 24), Chromium's windows have depth 32, and Chromium goes back to the CPU without a word (`EGL_BAD_CONFIG` in its log). Seen with lavapipe on the PC too, so no driver can fix it. ANGLE on OpenGL through zink is the way that works.
- **Memory for something that may be used is not free.** Every image with the flag of `VK_EXT_multisampled_render_to_single_sampled` got hidden 2x to 16x images: 27 to 30 times its size, and the phone froze (patch 0141).
- **32-bit programs under Wine need graphics memory below 4 GB.** kbase refuses `MAP_FIXED` and `mremap()` of its own mappings; dma-bufs can be mapped anywhere (patches 0143 to 0145).
- Read an app's source at the tag that is installed, not at `main`: they differed twice.
- simpleperf and `run-as` are refused for the app. What works from adb: `atrace` (sched, freq, sync), `dumpsys gpu --gpumem` (graphics memory of each program), `/proc/meminfo`, `logcat`.
- After an app was left hot, look at what still runs before blaming the last test: here it was the app's own shader translation in the background.

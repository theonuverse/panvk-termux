# Mesa patches for Termux

Applied by `scripts/prepare-tree.sh` on top of pinned Mesa 5a07217f plus the driver repo's full series (p0175). Order = file name sort.
Verified to apply with no offset or fuzz. Not carried over from the old tree: Xwayland `-shm` MIT-SHM probe,
Valhall FAU pairing (these two live in `~/panvk-termux-archive/panvk-kbase-android/patches/wayland/`; the ring guard came back as 0188).

| Patch | What |
|---|---|
| 017 | android: ANB import finds the dma-buf fd |
| 0176-0184, 234 | X11 tuning, see docs/TUNING.md |
| 0186 | Wayland WSI: fixes a lost wakeup between the present thread (0185) and AcquireNextImage. FIFO (vkmark `-p fifo`, vkcube) hung after a few frames because the frame callback / buffer release was dispatched by the other thread; both waits now re-check every 4 ms. |
| 0185 | Wayland WSI: present thread (kbase cannot export dma-buf fences) and 8 images in non-FIFO modes. Needs a build with `-Dplatforms=android,x11,wayland` |
| 0187 | Zink: PanVK reports `VK_PHYSICAL_DEVICE_TYPE_CPU` only when `LIBGL_ALWAYS_SOFTWARE=1` and `MESA_LOADER_DRIVER_OVERRIDE=zink` are both set. Mesa's EGL on Wayland then takes the Zink (kopper) path without a DRM render node: OpenGL/GLES programs (GTK4, Chromium's ANGLE, Firefox WebRender, eglgears) run on the GPU through PanVK and the Wayland WSI. |
| 0188 | kbase CSF: the ring-space check no longer trusts a `CS_EXTRACT` read outside [last seen, `CS_INSERT`]. The output page was seen to hold a constant garbage value after about 60 jobs, which made the ring look full and ended in `VK_ERROR_DEVICE_LOST` (Zink in Chromium's GPU process, Xwayland/glamor). Re-implemented from the description of the archive's lost patch 0005. |
| 0190 | Diagnostic only: `PANVK_X_RING=<mask>` skips parts of the kbase ring-entry sequence (1 LSC flush, 2 CPU-stream flush, 4 its wait, 8 heap_set (hangs the GPU), 16 wait-all before the sync add) to measure what a frame costs. Default 0 = no change. See docs/PERFORMANCE.md. |
| 0189 | Dma-bufs are the default (`PANVK_KBASE_DRI3=0` turns them off); X11 without the variable keeps the CPU path. Logs once when there is no dma-buf allocator. A Wayland compositor must offer linux-dmabuf. |
| 0191 | BC emulation is exact by default, so BC1-BC7 pass the Vulkan CTS copy/blit tests (4168 failures with the lossy defaults). The AFRC-compressed shadows (`PANVK_BC_AFRC=1`, or 16/24/32 bytes per coding unit) and the ETC2 transcode (`PANVK_BC_MODE=lowmem`) are opt-in now: lossy, smaller memory. |
| 0192 | VK_EXT_memory_budget: `heapUsage` is one counter for the whole process, not per VkPhysicalDevice, so a second VkInstance sees allocations made through the first (`dEQP-VK.info.device_memory_budget_multi_instance`). |
| 0193 | `bufferDeviceAddressCaptureReplay` is not advertised on kbase (the kernel chooses GPU addresses, so replay could not restore the captured address; CTS `buffer_device_address.*.replay` failed with "address mismatch"). Only capture tools use it. |

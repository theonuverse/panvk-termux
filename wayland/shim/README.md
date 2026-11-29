# Render-node shim for Chromium, Electron, Firefox and Xwayland

The phone has no DRM render node (`/dev/dri` is empty), but programs such as Chromium/Electron (GPU process, zero-copy dma-buf), Firefox WebRender and Xwayland's
glamor refuse the dma-buf path without `/dev/dri/renderD128` and a GBM device. The compositor announces the device `226:128` in its linux-dmabuf feedback; this
directory provides what the clients then look for:

| File | What |
|---|---|
| `drm.c` -> `libtwl-drm.so` | `LD_PRELOAD` hooks (raw syscalls, no `dlsym` before the constructors): a fake `/dev/dri/renderD128` (226:128, the node is `/dev/null`), `/sys/dev/char/226:128/device/{subsystem,uevent,drm}` as a platform device, `DRM_IOCTL_VERSION` / `GET_CAP` on the node. Libdrm inside Chromium is linked statically, so the hooks are on the libc calls it makes (open, stat, readlink, fopen, opendir/readdir, ioctl). |
| `gbm.c` -> `libgbm.so.1` | a GBM replacement: buffers come from `/dev/dma_heap/system` as LINEAR dma-bufs (what the compositor imports without a copy and PanVK imports as well), 64-byte aligned rows, map/unmap with `DMA_BUF_IOCTL_SYNC`, import by fd. No `gbm_surface` (callers fall back to plain buffer objects). |
| `test.c`, `test_host.c` | `shimtest` runs on the phone (needs dma-heap), `shimhost` on any PC (the fake node only); `scripts/test.sh` runs the latter. |

Which programs see the node: LD_PRELOAD is inherited by everything a browser starts, so `libtwl-drm.so` only acts inside programs whose executable name marks them
(chrom*, firefox, plugin-container, electron, brave, vivaldi, opera, msedge, code, discord, slack, obsidian, ...). Extend the list with `TWL_DRM_APPS=name1:name2`, force it with
`TWL_DRM_FORCE=1`, switch it off with `TWL_DRM=0`, trace it with `TWL_DRM_DEBUG=1`.

```sh
scripts/build-shim.sh bionic   # Termux  -> wayland/out/shim/bionic   (NDK)
scripts/build-shim.sh glibc    # proot-distro guests (glibc >= 2.34: Debian 12, Ubuntu 22.04, Fedora 35) -> wayland/out/shim/glibc
scripts/build-shim.sh host     # this PC, for the host test
# use (Termux):
LD_PRELOAD=$DIR/libtwl-drm.so LD_LIBRARY_PATH=$DIR chromium --ozone-platform=wayland ...
```

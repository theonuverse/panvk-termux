# panvk-termux

PanVK (Mesa Vulkan) on Android Termux without root, via the phone's own `mali_kbase` kernel driver, with Wayland and X11 WSI support.

Goal: run a Termux desktop on the phone's GPU, Wayland first, X11 second. X11 (Termux:X11, raw DRI3) works today; the Wayland compositor is a Rust + Kotlin app in `wayland/` (user guide: docs/USER-GUIDE.md) (see [docs/LESSONS.md](docs/LESSONS.md) for what the first attempt taught).

The driver is built from [panvk-kbase-android](https://github.com/zenithblue-oss/panvk-kbase-android), which carries the full patch series. This repo has the Termux setup, the Termux-specific tuning patches and the measurements.

**Using it:** the Wayland desktop app and its tools are described in the [user guide](docs/USER-GUIDE.md); this README covers the driver.

**Status:** tested on one phone only: Xiaomi 17T Pro, Mali-G1-Ultra MC12 (arch v14, Dimensity 9500), native Termux (not PRoot) with Termux:X11, vkmark. Other Mali GPUs should work through the same driver but are not tested with this setup. Zink and PRoot are not covered here yet.

## Install the desktop (Termux)

Run this in Termux (what the phone needs first, and the steps after, are in the [user guide](docs/USER-GUIDE.md)). It downloads the driver package, the app, the `termux-wayland` command and the shim, checks every file against the release's checksums and installs them:

```sh
curl -fLO https://github.com/theonuverse/panvk-termux/releases/latest/download/install.sh && sh install.sh
```

To build the files yourself instead: `wayland/README.md` and `scripts/build-package.sh`, then `scripts/install.sh <folder>`.

## Install as a package (Wayland and X11)

`scripts/build-package.sh` builds `zenithblue-vulkan-icd-panfrost_*.deb` with the official termux-packages Docker builder (recipe from [termux-packages PR 33780](https://github.com/termux/termux-packages/pull/33780), plus the patches here). Copy it to the phone and run `apt install ./zenithblue-vulkan-icd-panfrost_*.deb`; it installs `$PREFIX/lib/libvulkan_panfrost.so` and its ICD manifest. Wayland programs use dma-bufs without any variable; for Termux:X11 set `PANVK_KBASE_DRI3=raw`, without it X11 frames are copied by the CPU. With this package the manual steps below are not needed.

## Setup (by hand)

1. **Get the driver.** Build it in the main repo with `scripts/build-termux.sh` (a copy is in [`scripts/`](scripts); it needs the main repo's `build/android-bionic` tree and the Android NDK r30). The output is `libvulkan_panfrost-android-aarch64.so`.
2. **Install it.** Copy it to `$PREFIX/lib/libvulkan_panfrost-android-aarch64.so`. Keep this exact name: the ICD manifest `$PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json` points at it, and a file with another name is never loaded. Keep a backup of the previous driver.
3. **Check which driver loads:**
   ```sh
   cat $PREFIX/share/vulkan/icd.d/*.json
   VK_LOADER_DEBUG=driver vkmark -b cube 2>&1 | grep -i panfrost
   sha256sum $PREFIX/lib/libvulkan_panfrost-android-aarch64.so
   ```
4. **Environment** (`~/.bashrc`):
   ```sh
   export DISPLAY=:0
   export PANVK_KBASE_DRI3=raw                  # raw dma-buf DRI3 to Termux:X11 (default is MIT-SHM)
   export MESA_VK_WSI_PRESENT_MODE=immediate    # optional
   ```
5. Start Termux:X11, then run `vkmark`.

## Defaults and knobs

The defaults keep the phone responsive. Faster settings are opt-in.

| Variable | Default | Meaning |
|---|---|---|
| `PANVK_KBASE_GROUP_PRIORITY` | 1 (MEDIUM) on v12+ | 0 = HIGH is about 25 % faster in vkmark but makes the phone UI lag |
| `PANVK_KBASE_WAIT_SPIN_US` | 500 | spin before sleeping in the GPU wait; 0 = off, max 5000 |
| `PANVK_KBASE_X11_NONFIFO_IMAGES` | 8 | swapchain images for IMMEDIATE/MAILBOX; 0 = off |
| `PANVK_KBASE_X11_MAILBOX_INFLIGHT` | 1 | presents in flight in MAILBOX; 0 = off |
| `MESA_VK_X11_MAX_PRESENT_HZ` | unset | cap the present rate (1-100000) |
| `PANVK_KBASE_RING_FLUSH` | LSC flush | `full` restores the full L2 flush |
| `PANVK_KBASE_WSI_ACQUIRE_WAIT` | 0 | 1 restores the CPU wait on the dma-buf sync_file |
| `PANVK_KBASE_FRAME_STATS` | off | 1 = per-second submit and wait stats on stderr |
| `PANVK_GPU_STATS` | off | file path; GPU load and VRAM |

## More

- [`docs/TUNING.md`](docs/TUNING.md): what was slow, the fixes with measured fps, the priority trade-off, how to measure.
- [`patches/mesa/`](patches/mesa): the Termux-related patches (0176-0184, 234, android 017), with their original numbers from the main repo. Apply them in order to the Mesa commit named in each header.

## License

See [LICENSE](LICENSE). The patches apply to Mesa and carry Mesa's licenses.

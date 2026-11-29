# wayland/

Wayland compositor for panvk-termux. `core/` is Rust (wayland-server + a Vulkan renderer, JNI for Android); `app/` is the Kotlin shell
(one SurfaceView, input forwarding); no Gradle, no Compose.

| Protocol | Status |
|---|---|
| wl_display, wl_registry, wl_compositor, wl_surface, wl_region, wl_callback | done (no subsurfaces yet) |
| wl_shm, wl_shm_pool, wl_buffer | done |
| wl_output | one output, follows the Android window size |
| wl_seat: wl_pointer, wl_keyboard, wl_touch | done; touch falls back to pointer emulation for clients without wl_touch |
| xdg-shell: wm_base, positioner, surface, toplevel, popup (with grab) | done; newest toplevel fills the output |
| xdg-decoration | always server-side (no frame drawn yet) |
| linux-dmabuf v3 | single-plane LINEAR ARGB/XRGB/ABGR/XBGR8888; advertised only when the device can import dma-bufs |
| wp_tearing_control_v1 | accepted and ignored; it is what makes the Vulkan WSI offer `IMMEDIATE` on Wayland |
| viewporter, presentation-time, wl_data_device_manager, relative-pointer, pointer-constraints | not yet (steps 5-6) |

Keyboard: the keymap is embedded (`core/data/us.xkb`, fully expanded, no `include`) and sent through a sealed memfd; nothing is read from
/usr/share/X11/xkb. Input reaches the compositor as `Input` messages on a calloop channel (`twl_core::channel()`).

## Build the APK and test on the phone

```sh
./setup.sh                          # once: Android SDK + Kotlin into $HOME (accepts the SDK licenses)
KEY=testkey.jks TWL_KS_PASS=<password> ./build.sh   # -> out/termux-wayland.apk, out/phone_client
```

The signing key is Termux's public test key: download `app/testkey_untrusted.jks` from github.com/termux/termux-app
(its password is in that repo's `app/build.gradle`, `signingConfigs`) and save it as `wayland/testkey.jks` (git-ignored).
The APK is signed with the same key as Termux and shares its uid (`sharedUserId com.termux`), so it can create the socket in
`$PREFIX/tmp`. Install it (`adb install -r out/termux-wayland.apk`), copy `out/phone_client` into Termux, then:

```sh
# 1. open the Termux:Wayland app (black screen = compositor running, socket $PREFIX/tmp/wayland-0)
# 2. in Termux:
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
./phone_client shm        # CPU-drawn colour bars through wl_shm; prints fps
./phone_client dmabuf     # same through /dev/dma_heap/system + linux-dmabuf (zero-copy import)
```

`logcat -s twl` shows the compositor log.

Notes from the first phone run (Mali-G1-Ultra, Android 16): the window's swapchain format is R8G8B8A8_UNORM/sRGB (the renderer picks it
at runtime); `/dev/dma_heap/system` is 0444, so clients must open it read-only (the alloc ioctl works on a read-only fd); Termux has no
access to /sdcard unless `termux-setup-storage` was run, `/data/local/tmp` works for pushing files with adb.
Measured with `phone_client` at 1280x2772 (CPU-bound painting): shm ~120 fps, dmabuf ~180 fps. If `phone_client dmabuf` says there is no linux-dmabuf global, the device cannot import
dma-bufs with DRM modifiers (see `Renderer::dmabuf_supported`).

## Tests

`cd core && cargo test` (host, lavapipe for the render test). Cross-check: `cargo check --target aarch64-linux-android`.
The Vulkan dma-buf import and the Android swapchain have no host test: they only run on the phone.

## Performance notes (Mali-G1-Ultra, vkmark cube, 800x600 window, 20 s, one run each, thermal noise about +-10 %)

Driver env `PANVK_KBASE_WL_NONFIFO_IMAGES=8` (8 images in non-FIFO modes) matters; run with a clean environment (no `MESA_VK_WSI_PRESENT_MODE`).

| Present mode | 8 images | default images |
|---|---|---|
| mailbox | 4580-4850 fps | 3166 |
| immediate | 4633 | 3090 |
| fifo | 114 (paced by the 120 Hz compositor frame callbacks, as FIFO should be) | |

What got it there (compositor side): dma-bufs are imported lazily, only for frames that are drawn, and only after the swapchain image is
acquired; the compositor draws once per display refresh (FIFO swapchain; `TWL_PRESENT=mailbox` in the app environment restores mailbox);
buffer releases are flushed before any rendering work. The compositor logs per-second counters to `logcat -s twl`
(commits, frames, imports, releases). `phone/` holds the scripts used to drive these tests from the PC (see `phone/run_vk.sh`).

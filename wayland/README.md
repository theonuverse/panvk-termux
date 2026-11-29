# wayland/

Wayland compositor for panvk-termux. `core/` is Rust (wayland-server + a Vulkan renderer, JNI for Android); `app/` is the Kotlin shell
(one SurfaceView, input forwarding); no Gradle, no Compose.

| Protocol | Status |
|---|---|
| wl_display, wl_registry, wl_compositor, wl_surface, wl_region, wl_callback | done |
| wl_subcompositor | done; `set_position` and commits apply immediately, sync mode is treated as desync |
| wl_shm, wl_shm_pool, wl_buffer | done |
| wl_output | one output, follows the Android window size and its real refresh rate (also reported in presentation feedback); scale = display density / 1.5 in steps of 1/8 (`wl_output.scale` is its ceiling), windows smaller than the output are centred |
| wp_fractional_scale_v1 | `preferred_scale` in 120ths on creation and on every change; clients render at the exact scale and show it through wp_viewport |
| wl_seat: wl_pointer, wl_keyboard, wl_touch | done; touch falls back to pointer emulation for clients without wl_touch |
| xdg-shell: wm_base, positioner, surface, toplevel, popup (with grab) | done; newest toplevel fills the output |
| xdg-decoration | always server-side (no frame drawn yet) |
| linux-dmabuf v4 | single-plane LINEAR ARGB/XRGB/ABGR/XBGR8888; feedback with a format table and main device 226:128 (the render node the shim provides); advertised only when the device can import dma-bufs |
| wp_tearing_control_v1 | accepted and ignored; it is what makes the Vulkan WSI offer `IMMEDIATE` on Wayland |
| wp_viewporter | done (crop + scale, validated at commit) |
| wp_presentation | presented / discarded feedback; the timestamp is the submit time, refresh is reported as unknown |
| wl_data_device_manager | clipboard selection between clients, bridged to Android's clipboard as text (no drag and drop) |
| zwp_relative_pointer, zwp_pointer_constraints (lock, confine) | done; while a constraint is active the app captures Android's pointer (`View.requestPointerCapture`) and its unbounded deltas become relative motion; without capture (touch, or capture refused) deltas of the absolute position are used |
| zwp_text_input_v3 | done: enter/leave with the keyboard focus, double-buffered state, content type, surrounding text, preedit/commit/delete with the commit serial; wired to Android's input method (below) |
| zxdg_output_manager_v1 (v3) | logical position and size, follows output size and scale |
| xdg_activation_v1 | single-use tokens (10 s), `activate` raises the toplevel and gives it the keyboard focus |
| wp_cursor_shape_v1, wl_pointer.set_cursor | the focused client's cursor (surface, hidden or named shape) is stored and reset on focus change; drawing it comes with the cursor work |
| wp_content_type_v1, xdg_dialog_v1, xdg_toplevel_icon_v1, xdg_system_bell_v1 | hints stored per surface (the bell is a callback for Android) |
| zwp_keyboard_shortcuts_inhibit_v1 | active while the surface has the keyboard focus; Android is told through a callback |
| zwp_idle_inhibit_v1, ext_idle_notifier_v1 (v2) | an inhibitor on a surface that shows content keeps Android's screen on; idled/resumed notifications with an event-loop timer (no polling) |
| zwp_primary_selection_v1 | select-to-copy selection between clients, follows the keyboard focus (no Android counterpart) |
| wp_single_pixel_buffer_v1, wp_alpha_modifier_v1 | 1x1 colour buffers (premultiplied) and surface opacity (applied at commit, drawn through a push constant) |
| layer-shell, foreign-toplevel | not yet |

Every event newer than version 1 is sent only to clients that bound a version that has it (toolkits abort on unknown opcodes);
`tests/` checks wl_output and wl_seat.

Keyboard: the keymap is embedded (`core/data/us.xkb`, fully expanded, no `include`) and sent through a sealed memfd; nothing is read from
/usr/share/X11/xkb. Input reaches the compositor as `Input` messages on a calloop channel (`twl_core::channel()`).

## Android lifecycle and clipboard

- **Foreground service.** The compositor runs in `CompositorService` (a `specialUse` foreground service with an ongoing notification and a Stop action), so Android does not
  kill it in the background. The activity only attaches its window (`surfaceChanged`) and detaches it (`surfaceDestroyed`, which blocks until the swapchain is gone). The first
  launch asks for the notification permission (without it the service still runs, but its notification is hidden).
- **Background frame pacing.** With no window the compositor has nothing to draw, but clients still wait for frame callbacks. A timer (about 60 Hz) answers them, presentation
  feedback is discarded, and replaced dma-bufs are still released, so a FIFO client such as vkmark or vkcube keeps running. When the window returns the swapchain is created again and
  the last committed content is drawn.
- **Clipboard bridge (text only).** A Wayland client's selection (any of `text/plain;charset=utf-8`, `UTF8_STRING`, `text/plain`, `TEXT`, `STRING`) is read by the compositor
  and put into Android's `ClipboardManager`. Android's clipboard text becomes the Wayland selection, offered as `text/plain;charset=utf-8` and `text/plain`. Limits: 1 MiB, UTF-8 text,
  no images or rich text. Android 10+ lets only the focused app read the clipboard, so the app pushes Android's clipboard when its window gets focus (and on every change while focused).
  Text that came from Wayland does not echo back.
- **Soft keyboard and input method.** The window is an editor as far as Android is concerned (`ImeSurfaceView`, `CompositorInputConnection`): committed text, composing text
  and deletions go to the compositor. A client with an enabled `zwp_text_input_v3` gets `preedit_string` / `commit_string` / `delete_surrounding_text` + `done`, and its content
  type picks the keyboard's input type; the keyboard appears when a text input is enabled and goes away when it is disabled. **Clients without a text input** (and text inputs that report no
  surrounding text, like foot) get ordinary `wl_keyboard` events: US-layout characters (with Shift), Enter, Tab, backspace/Delete, a composition emulated by retyping it, and any other
  character through a one-key keymap swap (`<I255>` is bound to the character, tapped, the original keymap is sent again). Toggle the keyboard yourself with a **three-finger tap** or the
  notification's **Keyboard** button; the window shrinks above the keyboard so apps reflow.
- **Pointer capture.** While a client's lock or confine is active the compositor asks the app to capture the pointer (`ImeBridge.onCapture` -> `requestPointerCapture`; re-requested when the window regains focus). Captured events carry deltas (batched: the history samples are summed), which become `zwp_relative_pointer_v1` motion divided by the output scale; a lock never moves the pointer, a confine moves it inside its region. Capture ends with the constraint, with the pointer focus, and with the client.
- `DebugReceiver` (permission `android.permission.DUMP`, i.e. adb shell only) has test hooks: `CLIP_SET`, `CLIP_GET`, `STOP_SERVICE`, `KEYBOARD_TOGGLE`, `IME_STATE`,
  `IME_COMMIT` / `IME_COMPOSE` / `IME_DELETE` / `IME_FINISH` (through the same `InputConnection` a keyboard uses; see `smoke/README.md`).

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

```sh
scripts/test.sh            # host protocol tests (lavapipe) + Android cross-check (must be warning free)
scripts/test.sh --quick    # skips the tests that need the Vulkan renderer (gpu_*)
scripts/test.sh --device   # also runs the on-device smoke runner (see smoke/README.md)
```

Host tests (`core/tests/`, one file per area): `background` (frame pacing without a window), `clipboard_bridge`, `versions` (exact global table, every version binds, events per version), `xdg_input` /
`xdg_states` (configure/ack/map order, unmap and remap, fullscreen/maximize, stacking and focus, geometry, resize), `popups`, `subsurface`,
`viewporter`, `multiclient` (clipboard and input with several clients), `disconnects` (client death at every step of a session), `dmabuf`,
`presentation`, `pointer`, `data`, `render`. The on-device runner is in [smoke/](smoke/README.md).

Known gaps, written as ignored tests (`cargo test -- --ignored` shows them):
- a buffer attached before the first configure is tolerated instead of being an `unconfigured_buffer` error;
- sync subsurfaces are treated as desync (not cached until the parent commits).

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

## Real-app check on the phone (foot, Mali-G1-Ultra, 2026-11-29)

- foot (native Wayland terminal) runs fullscreen at the output scale, text is crisp; typing through Android key events works.
- Key repeat: holding a key for 2 s gave about 38 repeats (foot repeats on its own from `repeat_info` 25/s after 600 ms; the core ignores Android's repeated downs).
- Resize: rotating to landscape and back re-configures the window (2772x1280 / 1280x2772), foot reflows and keeps its content. The swapchain is created with the
  IDENTITY transform (claiming the display's rotation made the picture come out rotated by 90 degrees) and SUBOPTIMAL is ignored.
- vkmark mailbox (8 images): portrait 5044 fps, landscape 4965 fps (98 %); compositor frames stay at 120 per second in both.
- Not checked: pointer constraints / relative pointer with a real game, the clipboard with real toolkits, GTK/Qt apps (`xfce4-terminal` and `mousepad` are installed in Termux).

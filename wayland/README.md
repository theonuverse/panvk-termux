# wayland/

Pave, the Wayland compositor and Android app of PanVKbase. `core/` is Rust (wayland-server + a Vulkan renderer, JNI for Android); `app/` is the Kotlin shell
(one SurfaceView, input forwarding, a Jetpack Compose Material 3 Expressive settings screen), built with Gradle by `build.sh`.

| Protocol | Status |
|---|---|
| wl_display, wl_registry, wl_compositor, wl_surface, wl_region, wl_callback | done |
| wl_subcompositor | done; order and position change with the parent's commit; a synchronised subsurface caches its commits until then and is applied with the parent, after the GPU work on every buffer involved |
| wl_shm, wl_shm_pool, wl_buffer | done |
| wl_output | one output, follows the Android window size and its real refresh rate (also reported in presentation feedback); scale = display density / 1.5 in steps of 1/8 (`wl_output.scale` is its ceiling), windows smaller than the output are centred |
| wp_fractional_scale_v1 | `preferred_scale` in 120ths on creation and on every change; clients render at the exact scale and show it through wp_viewport |
| wl_seat: wl_pointer, wl_keyboard, wl_touch | done; touch falls back to pointer emulation for clients without wl_touch |
| xdg-shell: wm_base, positioner, surface, toplevel, popup (with grab) | done; newest toplevel fills the output |
| xdg-decoration | always server-side: the compositor draws the title bar and the border |
| linux-dmabuf v4 | single-plane LINEAR ARGB/XRGB/ABGR/XBGR8888, plus 2101010 and ABGR16161616F where the device can import them; a commit waits for the GPU work on its buffer (implicit fence); feedback with a format table and main device = `/dev/dma_heap/system`, where shareable buffers come from; advertised only when the device can import dma-bufs |
| wp_tearing_control_v1 | accepted and ignored; it is what makes the Vulkan WSI offer `IMMEDIATE` on Wayland |
| wp_viewporter | done (crop + scale, validated at commit) |
| wp_presentation | presented / discarded feedback; the timestamp is the submit time, refresh is reported as unknown |
| wl_data_device_manager | clipboard selection between clients, bridged to Android's clipboard as text, HTML and images (PNG both ways, other Android image types are converted; images travel as a content URI through `ClipProvider`; text and HTML up to 4 MiB, images up to 32 MiB); drag and drop between clients (pointer or touch drags, icon surface drawn at the pointer, copy/move/ask negotiation, drop / finish / cancel); no Android drag and drop yet |
| zwlr_data_control_manager_v1 (v2), ext_data_control_v1 | clipboard managers and `wl-copy`/`wl-paste` without focus: every selection change is reported to every device, a device can set the selection; the primary selection is reported empty |
| zwp_relative_pointer, zwp_pointer_constraints (lock, confine) | done; while a constraint is active the app captures Android's pointer (`View.requestPointerCapture`) and its unbounded deltas become relative motion; without capture (touch, or capture refused) deltas of the absolute position are used |
| zwp_text_input_v3 | done: enter/leave with the keyboard focus, double-buffered state, content type, surrounding text, preedit/commit/delete with the commit serial; wired to Android's input method (below) |
| zxdg_output_manager_v1 (v3) | logical position and size, follows output size and scale |
| xdg_activation_v1 | single-use tokens (10 s), `activate` raises the toplevel and gives it the keyboard focus |
| wp_cursor_shape_v1, wl_pointer.set_cursor | the focused client's cursor (surface, hidden or named shape) is stored and reset on focus change; drawing it comes with the cursor work |
| wp_content_type_v1, xdg_dialog_v1, xdg_toplevel_icon_v1, xdg_system_bell_v1 | hints stored per surface (the bell is a callback for Android) |
| zwp_keyboard_shortcuts_inhibit_v1 | active while the surface has the keyboard focus; Android is told through a callback |
| zwp_idle_inhibit_v1, ext_idle_notifier_v1 (v2) | an inhibitor on a surface that shows content keeps Android's screen on; idled/resumed notifications with an event-loop timer (no polling) |
| zwp_primary_selection_v1 | select-to-copy selection between clients, follows the keyboard focus (no Android counterpart) |
| xwayland_shell_v1 | the X11 window role and its serial (`set_serial`), looked up by the built-in X11 window manager (below); any client may bind it |
| wp_single_pixel_buffer_v1, wp_alpha_modifier_v1 | 1x1 colour buffers (premultiplied) and surface opacity (applied at commit, drawn through a push constant) |
| zwlr_layer_shell_v1 (v5) | all four layers (background, bottom, windows, top, overlay order), anchors, margins, stretch, exclusive zones (the windows' usable area shrinks, `-1` ignores other panels), keyboard interactivity (exclusive takes the keyboard, on-demand on click), popups through `get_popup` |
| zwlr_virtual_pointer_v1 (v2), zwp_virtual_keyboard_v1 | wtype / ydotool-style input: motion (relative, absolute), buttons, scrolling with frame; a virtual keyboard's own keymap is given to the focused client while it types and the seat's keymap comes back afterwards (no shortcuts, no seat modifier tracking) |
| zwp_pointer_gestures_v1 (v3) | swipe, pinch (scale, rotation) and hold, to the client under the pointer when the gesture begins; the app sends them from trackpad mode (two-finger pinch, three-finger swipe) |
| zwp_tablet_manager_v2 (v2) | the stylus as a tablet (one tablet, a pen and an eraser tool): proximity, down/up, motion, pressure, tilt, the two barrel buttons; a client without a tablet seat gets a mouse instead (hover moves, touch = left button, first barrel button = right button) |
| zwlr_foreign_toplevel_manager_v1 (v3), ext_foreign_toplevel_list_v1 | taskbars (xfce4-panel, waybar): every window with title, app id, state (maximized / minimized / activated / fullscreen) and a stable identifier, kept up to date after each event loop pass; activate, close, minimize, maximize and fullscreen requests are honoured |
| ext_workspace_manager_v1 | pagers: one group with the four workspaces, the active one follows Super+1..4 / the window manager, `activate` + `commit` switches |
| ext_session_lock_v1 | screen lockers (swaylock, gtklock): while locked only the lock surface is drawn (over black) and gets input, no shortcut runs; `locked` after its first frame; a locker that dies leaves the screen locked until a new one takes over (`Input::Wm("session:unlock")` is the emergency exit) |
| zwlr_screencopy_manager_v1 (v3), ext_image_copy_capture_v1 + ext_image_capture_source_v1 (output sources) | screenshots and screen recording (grim, wf-recorder, OBS): the scene is rendered once more into a separate image (`Renderer::capture`, works while the window is in the background), whole output or a region, optional cursor, shm buffers (XRGB / ARGB8888) only; no dma-buf, window or cursor sources |
| zwlr_output_manager_v1 (v4) | `wlr-randr`: the Android display as one head (its size and refresh rate are the only mode); the scale can be changed (kept by the app), rotation / other modes / disabling are refused |


Every event newer than version 1 is sent only to clients that bound a version that has it (toolkits abort on unknown opcodes);
`tests/` checks wl_output and wl_seat.

Keyboard: 12 layouts are embedded (`core/data/layouts/*.xkb`, generated by `scripts/gen-keymaps.py`: us, us-intl, dvorak, gb, de, fr, es, it, tr, br, se, pl; fully expanded, no `include`) and sent through a sealed memfd; nothing is read from
/usr/share/X11/xkb. The app picks the layout from the hardware keyboard's language (or the phone's, or a saved choice; `LAYOUT` debug action). Each layout has a character table, so text from the input method is typed with the right keys (AltGr included) in any layout. Input reaches the compositor as `Input` messages on a calloop channel (`twl_core::channel()`).

## X11 programs

`pave x11 <client>` runs a rootless Xwayland on display :8 and the compositor's built-in X11 window manager makes X programs ordinary windows. (Inside Plasma, KWin runs its own Xwayland.) `pave x11 --window <client>` runs a software-rendered rootful Xwayland (the X screen is one window of the compositor) and an X client in it (`pave x11 --stop` ends it). The rootful server has no window manager of its own, and X clients have no GPU acceleration yet (the accelerated server stalls inside Xwayland; for the Fedora guest see plan D-0030).

How the window manager works:
- An Android app may not `exec` programs from the Termux prefix, so the `pave` command starts `Xwayland :8 -rootless -noreset`, and the compositor connects to it as an X11 client (`$PREFIX/tmp/.X11-unix/X8`). Any X client can be the window manager: it takes SubstructureRedirect on the root window.
- Rootless Xwayland makes a surface only for windows that Composite redirects, so the window manager calls `composite_redirect_subwindows(root, Manual)`. Without it no surface ever appears.
- `xwayland_shell_v1` tells which X window belongs to which `wl_surface`: both sides get the same 64-bit serial (`WL_SURFACE_SERIAL`, `State::xwayland_surface_for_serial`).
- `core/src/xwm.rs` holds the logic behind `trait XConn` (tested with a mock), `xconn.rs` implements it with `x11rb`, `xwayland_wm.rs` ties it to the compositor's windows. Menus and tooltips are drawn where X says and are not managed.
- Not checked on the phone: input into X windows, menus, the clipboard between X and Wayland programs, scaling. `zwp_xwayland_keyboard_grab_v1` is not implemented.

## XFCE session

`pave start xfce` starts `xfsettingsd`, `xfce4-panel` and `xfdesktop` (the real desktop: wallpaper, icons and its own right-click menu) in one D-Bus session on the compositor; `pave stop --session-only` ends it. There is no window manager to start: the compositor is the window manager (floating windows). The panel's window buttons come from `zwlr_foreign_toplevel_manager_v1` (click = minimize / restore, menu popups work through layer-shell popups). Device case: `xfce-panel-native`. Needs `pkg install xfce4-panel xfce4-settings dbus` in Termux.

## Window management

A plain floating (stacking) window manager, like xfwm4, mutter or labwc; there are no layouts or modes. Windows live on 4 workspaces. A new window is centred in the usable area (the output minus panels), further ones cascade; every window has its own rectangle, stacked in focus order. Windows that negotiated server-side decorations (xdg-decoration) get a border (accent colour on the focused one) and a title bar with minimize / maximize / close; a client that asks for client-side decorations (GTK, Qt) keeps its own frame, with invisible resize zones around it. Move by title bar, resize by the 6 px zone around a window, `Super`+left drag moves, `Super`+right drag resizes, double click on the bar maximizes; dragging a maximized window by its title restores and moves it. A click or a touch focuses and raises a window, and ends a popup grab outside the popup (xdg-shell).

The desktop itself is XFCE's own: `xfdesktop` paints the wallpaper on a layer-shell background surface and owns the icons and the right-click menu, `xfce4-panel` the panel, `xfce4-settings` the settings. The compositor draws no wallpaper and has no menus of its own. For `xfdesktop` and the panel to find their monitor, the compositor sends every `wl_output` object a client holds into the workspace group (libxfce4windowing binds its own `wl_output`) and names the output `TWL-1` in both the connector name and the model (xfdesktop keys its settings by the connector, the settings dialog by the model).

Shortcuts (compositor-side; keys are not passed to the client): `Alt+Tab` / `Super+Tab` switcher with window thumbnails (release to switch, `Esc` cancels, `Shift` goes backwards), `Super+Q` close, `Super+F` fullscreen, `Super+Up` maximize / restore, `Super+Down` minimize, `Super+Left/Right` snap half, `Super+Shift+arrows` move, `Super+Ctrl+arrows` resize, `Super+1..4` workspace, `Super+Shift+1..4` send the window there. Clicking a window raises and focuses it. Server-side title bars show the window title (embedded DejaVu Sans atlas, cut with an ellipsis before the buttons). `xdg_toplevel.move/resize/set_maximized/set_minimized` are honoured.

Panels: `zwlr_layer_shell_v1` surfaces (bars, wallpapers, launchers, lock screens) shrink the usable area by their exclusive zones.

## Android lifecycle and clipboard

- **Foreground service.** The compositor runs in `CompositorService` (a `specialUse` foreground service with an ongoing notification and a Stop action), so Android does not
  kill it in the background. The activity only attaches its window (`surfaceChanged`) and detaches it (`surfaceDestroyed`, which blocks until the swapchain is gone). The first
  launch asks for the notification permission (without it the service still runs, but its notification is hidden).
- **Background frame pacing.** With no window the compositor has nothing to draw, but clients still wait for frame callbacks. A timer (about 60 Hz) answers them, presentation
  feedback is discarded, and replaced dma-bufs are still released, so a FIFO client such as vkmark or vkcube keeps running. When the window returns the swapchain is created again and
  the last committed content is drawn.
- **Clipboard bridge.** A Wayland client's selection (text, HTML or an image, see the table above) is read by the compositor and put into Android's `ClipboardManager`, and Android's
  clipboard becomes the Wayland selection. Android 10+ lets only the focused app read the clipboard, so the app pushes Android's clipboard when its window gets focus (and on every
  change while focused). What came from Wayland does not echo back.
- **Soft keyboard and input method.** The window is an editor as far as Android is concerned (`ImeSurfaceView`, `CompositorInputConnection`): committed text, composing text
  and deletions go to the compositor. A client with an enabled `zwp_text_input_v3` gets `preedit_string` / `commit_string` / `delete_surrounding_text` + `done`, and its content
  type picks the keyboard's input type; the keyboard appears when a text input is enabled and goes away when it is disabled. **Clients without a text input** (and text inputs that report no
  surrounding text, like foot) get ordinary `wl_keyboard` events: US-layout characters (with Shift), Enter, Tab, backspace/Delete, a composition emulated by retyping it, and any other
  character through a one-key keymap swap (`<I255>` is bound to the character, tapped, the original keymap is sent again). Toggle the keyboard yourself with a **three-finger tap** or the
  notification's **Keyboard** button; the window shrinks above the keyboard so apps reflow.
- **Trackpad mode.** A **four-finger tap** switches finger input between direct touch and a trackpad (remembered; mouse and stylus stay direct). In trackpad mode one finger moves the drawn pointer (no acceleration; the speed setting scales it), a tap clicks, tap then touch-and-move drags with the left button held, a still two-finger tap is a right click, two fingers moving together scroll (content follows the fingers, with fling), spreading or pinching two fingers is a pinch gesture and three fingers moving are a swipe gesture. Mouse back/forward buttons are `BTN_SIDE`/`BTN_EXTRA`. The gesture logic is `app/src/.../TouchInput.kt` (no Android types) with host tests in `app/test/TrackpadTest.kt`, run by `scripts/test.sh`.
- **Extra keys and key capture.** A second floating button (`DisplayKeys.kt`, ported from kvmdroid; the Keys tile, `EXTRA_KEYS` debug action or `extra_keys` pref) opens a grid with three pages to swipe: Esc, Tab, Del, Ins, sticky Ctrl/Alt/Shift/Super (tap = next key only, second tap = locked, third = off), Home/End/PgUp/PgDn and arrows; F1-F12, PrtSc, Caps, Menu, Pause; symbols. The floating button (`DisplayControls.kt`, ported from kvmdroid) switches touch/mouse and opens the keyboard, this panel, Settings and Termux. Ctrl or Alt armed in the bar also turns a letter typed on the soft keyboard into a key press (Ctrl+C), and hardware keys use up an armed modifier. Logic: `StickyKeys.kt` (host tests in `app/test/StickyKeysTest.kt`). **Key capture:** enable *Pave key capture* in Android's accessibility settings (a key filter only; it never reads the screen) so Super, Alt+Tab and Esc from a hardware keyboard reach the compositor instead of Android (`adb logcat -s twl-keys` shows the keys it passes on). `adb input` events do not go through that filter, so it needs a real keyboard to try.
- **Pointer capture.** While a client's lock or confine is active the compositor asks the app to capture the pointer (`ImeBridge.onCapture` -> `requestPointerCapture`; re-requested when the window regains focus). Captured events carry deltas (batched: the history samples are summed), which become `zwp_relative_pointer_v1` motion divided by the output scale; a lock never moves the pointer, a confine moves it inside its region. Capture ends with the constraint, with the pointer focus, and with the client.
- `DebugReceiver` (permission `android.permission.DUMP`, i.e. adb shell only) has test hooks: `CLIP_SET`, `CLIP_GET`, `STOP_SERVICE`, `KEYBOARD_TOGGLE`, `IME_STATE`,
  `IME_COMMIT` / `IME_COMPOSE` / `IME_DELETE` / `IME_FINISH` (through the same `InputConnection` a keyboard uses; see `smoke/README.md`).

## Build the APK and test on the phone

```sh
./setup.sh                          # once: JDK, Gradle, Android SDK and Kotlin into ~/android (accepts the SDK licenses)
# the Gradle build also needs Gradle 9.3 (GRADLE=...), a JDK 17 with javac (JAVA_HOME) and Android platform 37 in ANDROID_SDK (default ~/android/android-sdk)
KEY=testkey.jks TWL_KS_PASS=<password> ./build.sh   # -> out/pave.apk, out/phone_client
```

The signing key is Termux's public test key: download `app/testkey_untrusted.jks` from github.com/termux/termux-app
(its password is in that repo's `app/build.gradle`, `signingConfigs`) and save it as `wayland/testkey.jks` (git-ignored).
The APK is signed with the same key as Termux and shares its uid (`sharedUserId com.termux`), so it can create the socket in
`$PREFIX/tmp`. Install it (`adb install -r out/pave.apk`), copy `out/phone_client` into Termux, then:

```sh
# 1. open the Pave app (black screen = compositor running, socket $PREFIX/tmp/wayland-0)
# 2. in Termux:
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
./phone_client shm        # CPU-drawn colour bars through wl_shm; prints fps
./phone_client dmabuf     # same through /dev/dma_heap/system + linux-dmabuf (zero-copy import)
```

`logcat -s twl` shows the compositor log.

Notes from the first phone run (Mali-G1-Ultra): the window's swapchain format is R8G8B8A8_UNORM/sRGB (the renderer picks it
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
- a buffer attached before the first configure is tolerated instead of being an `unconfigured_buffer` error.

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

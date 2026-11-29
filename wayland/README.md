# wayland/

Wayland compositor for panvk-termux. `core/` is Rust (wayland-server + a Vulkan renderer); `app/` (Kotlin) comes later.

| Protocol | Status |
|---|---|
| wl_display, wl_registry, wl_compositor, wl_surface, wl_region, wl_callback | done (no subsurfaces yet) |
| wl_shm, wl_shm_pool, wl_buffer | done |
| wl_output | one fixed output |
| wl_seat: wl_pointer, wl_keyboard, wl_touch | done; touch falls back to pointer emulation for clients without wl_touch |
| xdg-shell: wm_base, positioner, surface, toplevel, popup (with grab) | done; newest toplevel fills the output |
| xdg-decoration | always server-side (no frame drawn yet) |
| linux-dmabuf, viewporter, presentation-time, wl_data_device_manager, relative-pointer, pointer-constraints | not yet (steps 4-6) |

Keyboard: the keymap is embedded (`core/data/us.xkb`, fully expanded, no `include`) and sent through a sealed memfd, so nothing
is read from /usr/share/X11/xkb. Regenerate with `xkbcomp -w 0 -xkb in.xkb us.xkb` from `pc+us`.

Input reaches the compositor as `Input` messages on a calloop channel (`twl_core::channel()`), so the Android side only needs a `Sender`.
`keymap::android_to_evdev` maps Android key codes to evdev.

Tests (host, lavapipe for the render test): `cd core && cargo test`. Cross-check: `cargo check --target aarch64-linux-android`.
Manual: `cargo run --example headless` serves /tmp/twl-test; `cargo run --example shm_client` shows a window.

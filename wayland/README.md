# wayland/

Wayland compositor for panvk-termux. Plan: `core/` (Rust, wayland-server + Vulkan renderer), `app/` (Kotlin, later).

Implemented: `wl_display`, `wl_registry`, `wl_compositor`, `wl_surface` (attach, frame, commit, buffer scale, input region), `wl_region`,
`wl_shm` (+pool, buffer), `wl_output`, `wl_seat` (capabilities only).
Renderer (`render.rs`): Vulkan, never blocks (one frame in flight, acquire timeout 0, shm copied to a staging buffer at commit).
Targets: offscreen image (host tests on lavapipe) or an Android swapchain (compiled for aarch64-linux-android, not run yet).

Test on the host: `cd core && cargo test` (includes an shm client rendering through lavapipe and checking pixels).
Manual: `XDG_RUNTIME_DIR=/tmp cargo run --example headless`, then `WAYLAND_DISPLAY=twl-test cargo run --example shm_client`.

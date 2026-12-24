# X11 programs as ordinary windows: the built-in X11 window manager

X11 programs appear as windows of the compositor (title bars, move and resize, taskbar entries, clipboard), without an X desktop inside a window. `pave x11 <client>` starts it. This is Pave's own path, used in Termux; inside Plasma, KWin runs its own Xwayland.

## How it works
- **Who starts what.** The compositor lives in an Android app (targetSdk 34), which may not `exec` programs from the Termux prefix. So the `pave` command starts `Xwayland :8 -rootless -noreset`, and the compositor connects to it as an X11 client over the socket `$PREFIX/tmp/.X11-unix/X8`.
- **Any X client can be the window manager:** it takes SubstructureRedirect on the root window. Xwayland's `-wm <fd>` is not needed.
- **Which X window belongs to which `wl_surface`:** `xwayland_shell_v1` (`core/src/xwayland_shell.rs`). Xwayland gives each X window's surface a 64-bit serial and sends the same serial to the window manager as a `WL_SURFACE_SERIAL` client message. `State::xwayland_surface_for_serial` finds the surface.
- **Rootless Xwayland creates a surface only for windows that are redirected by Composite,** so the window manager must call `composite_redirect_subwindows(root, Manual)`. Without it no surface ever appears.
- `core/src/xwm.rs` holds the logic behind `trait XConn` (tested with a recording mock), `xconn.rs` implements it with `x11rb`, `xwayland_wm.rs` ties it to the compositor's windows. Menus and tooltips (override-redirect) are placed where X says, unmanaged and on top.

## Tests
`core/tests/xwayland_shell.rs`, `core/tests/xwayland_wm.rs`, mock tests in `xwm.rs`; on the phone the case `xwayland-rootless` (xeyes with title bar, focus border and close). Termux's Xwayland is 24.1.15.

## Not checked, or missing
- Keyboard and pointer input into X windows, menus, the clipboard between X and Wayland programs, and scaling (one X pixel is one logical unit) were not checked on the phone.
- No GPU acceleration for X clients: Termux's Xwayland stalls with glamor, and without it offers no DRI3. The patch in [`xwayland/`](../xwayland/) solves that for Fedora's Xwayland under KWin (plan, D-0030); a Termux package with it does not exist yet. Termux:X11 has DRI3 and needs nothing.
- `zwp_xwayland_keyboard_grab_v1` is not implemented.

# Rootless Xwayland with a built-in X11 window manager (M7 phase 2): design

Goal: X11 programs appear as ordinary windows of the compositor (title bars, move/resize, taskbar entries, clipboard), no X desktop inside a window.

## Constraints found (2026-12-01)
- **The app cannot start Xwayland.** The compositor lives in an Android app (targetSdk 34): `exec` of binaries from the Termux prefix is blocked for it.
  So Xwayland is started on the Termux side (a `twl` script) and the compositor connects to it as an X11 client over the X socket
  (`$PREFIX/tmp/.X11-unix/X<n>`; creating sockets in `$PREFIX/tmp` already works, the Wayland socket is there).
- **Any X client can be the window manager** (SubstructureRedirect on the root window). Xwayland's `-wm <fd>` is not needed: the compositor
  connects like any client and selects substructure redirect.
- **Surface <-> window association** uses `xwayland_shell_v1` (done: `core/src/xwayland_shell.rs`): Xwayland gives each X window's wl_surface a 64-bit serial and
  sends the same serial to the window manager as a `WL_SURFACE_SERIAL` client message (data: low, high 32 bits) on the X window. `State::xwayland_surface_for_serial` finds the surface.
- `x11rb` (pure Rust, `x11rb` 0.14 from crates.io) is the X11 client library. No Xwayland on the dev host, so the X side is tested against a mock behind a trait.

## Stages
Status (2026-12-01): works on the phone (device case `xwayland-rootless`, xeyes as a compositor window with title bar, focus border, close from the compositor). Host tests: `tests/xwayland_shell.rs`, `tests/xwayland_wm.rs`, mock tests in `xwm.rs`.

Found on the device: rootless Xwayland creates a wl_surface only for windows that are Composite-redirected, so the window manager must call `composite_redirect_subwindows(root, Manual)` (done in `xconn.rs`); without it no `xwayland_surface` is ever created. Termux's Xwayland is 24.1.15 and supports `xwayland_shell_v1`.
Not verified yet: keyboard and pointer input into X windows, menus (override-redirect), clipboard X <-> Wayland, scale (X windows are drawn at 1 X pixel = 1 logical unit).

1. **done** `xwayland_shell_v1` global, serial store, host tests (`tests/xwayland_shell.rs`).
2. **X11 WM thread** (`core/src/xwm.rs`): connect to `$XDG_RUNTIME_DIR/.X11-unix/X<n>` (retry while Xwayland starts), take SubstructureRedirect on root, set EWMH
   (`_NET_SUPPORTED`, `_NET_SUPPORTING_WM_CHECK`), handle MapRequest / ConfigureRequest / UnmapNotify / DestroyNotify / ClientMessage (`WL_SURFACE_SERIAL`,
   `_NET_WM_STATE`, `_NET_ACTIVE_WINDOW`) / PropertyNotify (`_NET_WM_NAME`, `WM_NAME`, `WM_CLASS`, `WM_TRANSIENT_FOR`, `WM_NORMAL_HINTS`, `WM_PROTOCOLS`).
   The logic sits behind `trait XConn` (requests the WM needs) so it is unit-tested with a recording mock; `x11rb` implements it for the real connection.
   It talks to the compositor thread with a channel pair: events up (new window, title, class, transient parent, wants fullscreen / maximize, destroyed), commands down
   (configure to x y w h, focus, close via `WM_DELETE_WINDOW`, state).
3. **Window integration**: the window manager code (`windows.rs`) is written around xdg toplevels (`Role::Toplevel(XdgToplevel)`, 30 uses of `Role::`). X11 windows get
   `Role::X11(XWin { id, serial, override_redirect, parent })`, and the places that need a toplevel (`visible_windows`, `layout_rects`, focus, close, maximize, title bars,
   foreign-toplevel handles) get a small enum-free accessor (`Surf::is_window()`, `emit_configure(...)` that sends an X `ConfigureWindow` instead of an xdg configure).
   Override-redirect windows (menus, tooltips) are placed where X says, unmanaged, on top, no focus steal.
4. **Launcher + device case**: `termux-wayland x11` starts `Xwayland :N -rootless -noreset -listenfd ...` with `WAYLAND_DISPLAY` set; `xwayland-rootless` case: xeyes + xterm windows
   get title bars, move, close; clipboard between an X client and foot; a menu popup (xterm Ctrl+right-click). Scale: `Xft.dpi` from the output scale.
5. Later: `zwp_xwayland_keyboard_grab_v1`, X11 clipboard bridge details (Xwayland already bridges the Wayland selection), `_NET_WM_STATE` details, accelerated path once the DRI3 stall is solved.

## Open questions
- Does the Termux `xwayland` package support `xwayland_shell_v1` (Xwayland >= 23.1)? Check on the phone (`Xwayland -version`) before stage 2.
- Xwayland and the compositor must agree on `WAYLAND_DISPLAY`; the Xwayland process inherits it from the `twl` script, which also sets `DISPLAY` for X clients.

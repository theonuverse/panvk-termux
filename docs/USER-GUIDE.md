# Termux:Wayland: user guide

A Wayland desktop on your phone: Linux programs from Termux drawn by the GPU (PanVK, zero-copy), with windows, a panel, clipboard, keyboard, mouse and touch.

## What you need
- A phone with an ARM **Mali** GPU and the `mali_kbase` kernel driver (tested: Xiaomi 17T Pro, Mali-G1, Android 16). No root needed.
- **Termux** installed from GitHub (the APK signed with Termux's public test key). The Termux:Wayland app shares Termux's user id (`sharedUserId com.termux`), so it only installs next to a Termux with the same signature. F-Droid and Play builds of Termux are not compatible.
- The **PanVK driver** for Termux (see the root [README](../README.md): build it, copy `libvulkan_panfrost-android-aarch64.so` to `$PREFIX/lib`).
- A few Termux packages: `pkg install foot` (a terminal to start with); optional: `xfce4-panel xfce4-settings dbus` (panel), `xwayland xterm` (X11 programs), `wlr-randr`.

## Install
1. Install `termux-wayland.apk` (from the release). Allow notifications when asked.
2. In Termux: run `./install-termux.sh` from the release folder. It copies the `twl*` scripts to `$PREFIX/bin` and checks the setup (`twl doctor`).
3. Optional, for the GPU path of browsers/Electron apps: the render-node shim (`libtwl-drm.so`, `libgbm.so.1` into `$PREFIX/lib/twl`).

## First session
1. `twl start` (or open the Termux:Wayland app). The compositor runs in a foreground service with a notification (Keyboard, Settings, Stop).
2. In Termux: `twl run foot`. Switch to the Termux:Wayland app: the terminal is there. Use the **Keyboard** button, or a three-finger tap, for the soft keyboard.
3. Settings (notification button or the app's second launcher icon): display (scale, fullscreen, orientation, cut-out, refresh rate, keep screen on, picture-in-picture), touch mode and trackpad speed, scrolling direction, optional on-screen mouse buttons, which entries the floating button shows, keyboard layout, extra-keys bar, clipboard sync.
4. For hardware keyboards enable *Termux:Wayland key capture* in Android's Accessibility settings, so Super and Alt+Tab reach the desktop (a key filter only; it never reads the screen). Reinstalling the app turns it off again.

## Desktop sessions
- `twl desktop` : XFCE: panel with taskbar and pager, the desktop with its wallpaper, icons and right-click menu (all XFCE's own; change the wallpaper in *Desktop Settings*). Needs the xfce packages above. There is no window manager to start: the compositor is the window manager.
- `twl run <program>` : any Wayland program. `TWL_GPU=1 twl run chromium` uses the GPU path (experimental).
- `twl desktop x11-rootless xterm` : X11 programs as ordinary windows (needs `xwayland`). `twl desktop x11 xterm` runs an X server in one window instead.

## A proot-distro guest (Fedora, Debian, ...) instead of Termux's own packages
The same desktop runs from a glibc guest, with the GPU. One-time setup for a guest (Fedora 45 tested):
1. On the PC: `wayland/build.sh` builds `termux-wayland-glibc` (needs glibc 2.39 or newer in the guest: Fedora 40+, Debian 13, Ubuntu 24.04; older ones take the static `termux-wayland-static`), `scripts/build-shim.sh glibc` builds the guest's render-node shim, and `scripts/pack-driver-source.sh` packs the patched Mesa tree for the driver.
2. Copy `termux-wayland-glibc`, `libtwl-drm.so`, `libgbm.so.1` and `scripts/guest/install.sh` into `~/twl-guest` in Termux, and the packed `mesa-src.tar.gz` and `scripts/guest/build-driver.sh` into Termux's home.
3. In the guest (`proot-distro login fedora --shared-tmp`): install the build packages listed in `scripts/guest/deps-fedora.txt`, run `sh ~/twl-guest/install.sh` (puts `termux-wayland`, the shim in `/usr/local/lib/termux-wayland`), then `sh build-driver.sh` (compiles the Wayland-capable PanVK driver for glibc, about half an hour, and writes `icd.json` next to it).
4. In Termux: `termux-wayland config set session guest:fedora`. From then on the app starts that desktop by itself, like the native one. `termux-wayland run-session xfce` inside the guest does the same by hand; `termux-wayland doctor` inside the guest says what is missing.
For KDE Plasma instead of XFCE use `guest:fedora:plasma` (needs `plasma-desktop` in the guest; `kwin` runs nested, fullscreen). The first start writes a light profile (short animations, no blur, no indexing, no screen locker, windows start maximized; `TWL_PLASMA_TUNE=0` keeps Plasma's defaults). Plasma is heavier than XFCE: expect smooth use but a slow first start (about a minute), and close other big apps on the phone to leave RAM for it.
Note: Fedora's own `xfdesktop` is built without Wayland support, so the guest desktop has no wallpaper or icons until a Wayland build of it is installed there.

## Windows and keys
Windows float like on any desktop: a title bar to move (also by finger), the border to resize, buttons to minimize / maximize / close, a click or tap to focus and raise.

| Keys | Action |
|---|---|
| Alt+Tab / Super+Tab | window switcher (Shift = backwards, Esc = cancel) |
| Super+Q / Super+F | close / fullscreen |
| Super+Up / Down | maximize / minimize |
| Super+Left / Right | snap to the left / right half |
| Super+Shift+arrows, Super+Ctrl+arrows | move, resize |
| Super+1..4, Super+Shift+1..4 | workspace, send window there |

## Touch, mouse, stylus
- **Direct touch** (default): your finger is the pointer. **Four-finger tap** switches to **trackpad mode**: one finger moves a pointer, tap = click, tap then drag = drag, two-finger tap = right click, two fingers = scroll, pinch = pinch gesture, three fingers = swipe.
- **Three-finger tap** toggles the soft keyboard. The extra-keys bar (Esc, Tab, sticky Ctrl/Alt/Shift/Super, arrows, F-keys) sits above it.
- A USB/Bluetooth mouse and a stylus (pressure, tilt, eraser) work as such.

## Clipboard, screenshots
Copy and paste (text, HTML, images) work both ways between Android and Wayland programs. Screenshots/recording: any `wlr-screencopy` or `ext-image-copy-capture` tool.

## Troubleshooting
Run `twl doctor` first. Common problems:
- *"no compositor at .../wayland-0"*: start the app (`twl start`); on some phones aggressive battery management stops the service: allow the app to run in the background.
- *The app does not install*: Termux must be the GitHub build (same signature) and installed first.
- *Black window / nothing drawn*: the Termux:Wayland app only draws while it is in front. Bring it to the foreground.
- *X11 program does not appear*: `twl desktop x11-rootless <program>` needs the app in front and `xwayland` installed.
- *Browser is slow or stalls*: use the default software mode; `TWL_GPU=1` is experimental.

## Known limits
Tested on one phone. GPU acceleration for X11 programs and browsers is experimental; HDR/colour management, audio, VNC/RDP are not part of this project.

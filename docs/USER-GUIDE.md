# panvk-termux: user guide

A Wayland desktop on your phone: Linux programs from Termux drawn by the GPU (PanVK, zero-copy), with windows, a panel, clipboard, keyboard, mouse and touch.

## What you need
- A phone with an ARM **Mali** GPU and the `mali_kbase` kernel driver (tested: Xiaomi 17T Pro, Mali-G1, Android 16). No root needed.
- **Termux** installed from GitHub (the APK signed with Termux's public test key). The Pave app shares Termux's user id (`sharedUserId com.termux`), so it only installs next to a Termux with the same signature. F-Droid and Play builds of Termux are not compatible.
- A few Termux packages: first `pkg install x11-repo` (the desktop programs live there), then `pkg install foot` (a terminal to start with); optional: `xfce4-panel xfce4-settings xfdesktop dbus` (desktop), `xwayland xterm` (X11 programs), `wlr-randr`.

## Install
In Termux:

```sh
pkg install x11-repo
curl -fsSL theonuverse.github.io/panvk-termux/setup | bash
```

It downloads the latest release, checks the SHA-256 sums and installs the PanVK driver package, the `pave` command and the
render-node shim (used for browsers and Electron apps). It does not install the app: Android asks you to confirm that yourself, so
download `pave.apk` from the [latest release](https://github.com/theonuverse/panvk-termux/releases/latest) and open it.
Allow notifications when the app asks.

Then let the app start your desktop: it runs `pave` through Termux, which Termux only allows after you add this line yourself
(it lets apps that hold Termux's *run command* permission execute commands in Termux):

```sh
echo "allow-external-apps=true" >> ~/.termux/termux.properties && termux-reload-settings
```

## First session
1. `pave start` (or open the Pave app). The compositor runs in a foreground service with a notification (Keyboard, Settings, Stop).
2. In Termux: `pave run <program>` (any Wayland program, for example `foot` from `pkg install foot`), or pick a desktop in the `pave` menu. Switch to the Pave app: it is there. Use the **Keyboard** button, or a three-finger tap, for the soft keyboard.
3. Settings (notification button or the app's second launcher icon): display (scale, fullscreen, orientation, cut-out, refresh rate, keep screen on, picture-in-picture), touch mode and trackpad speed, scrolling direction, optional on-screen mouse buttons, which entries the floating button shows, keyboard layout, extra-keys bar, clipboard sync.
4. For hardware keyboards enable *Pave key capture* in Android's Accessibility settings, so Super and Alt+Tab reach the desktop (a key filter only; it never reads the screen). Reinstalling the app turns it off again.

## Desktop sessions
- `pave start xfce` : XFCE: panel with taskbar and pager, the desktop with its wallpaper, icons and right-click menu (all XFCE's own; change the wallpaper in *Desktop Settings*). Needs the xfce packages above. There is no window manager to start: the compositor is the window manager.
- `pave start plasma` : KDE Plasma 6 (experimental). KWin runs fullscreen as one window of the display, on the phone GPU, and Plasma on top of it; the soft keyboard comes up when you tap a text field. Install it once with `pave install plasma`: that downloads KWin with its Wayland session (Termux only has the X11 one; built from KDE's source by this project's CI, see docs/PLASMA-PLAN.md) from the same release as `pave`, checks the checksums and installs it with Plasma's other packages from Termux (a large download). For taps to land where you press, set the touch mode to direct in the Pave settings.
- `pave run <program>` : any Wayland program. `TWL_BROWSER_GPU=1 pave run chromium-browser` uses the browser GPU path (experimental).
- `pave x11 xterm` : X11 programs as ordinary windows (needs `xwayland`). `pave x11 --window xterm` runs an X server in one window instead; `pave x11 --stop` ends it.


## Windows and keys
Windows float like on any desktop: a title bar to move (also by finger), the border to resize, buttons to minimize / maximize / close, a click or tap to focus and raise. A program that draws no frame of its own (vkmark, vkcube) gets the title bar from the compositor.

In trackpad mode, drag a window by tapping its title bar and then, at once, putting the finger down again and moving it.

Screen settings: *Fullscreen* hides Android's status and navigation bars (off shows them and the desktop makes room); *Avoid the camera cut-out* leaves a black strip at the camera instead of drawing around it.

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
- **Three-finger tap** toggles the soft keyboard. The extra-keys bar (Esc, Tab, sticky Ctrl/Alt/Shift/Super, arrows) sits above it. The round floating button opens an icon menu: keyboard, touch or trackpad, extra-keys bar, F1-F12, settings.
- A USB/Bluetooth mouse and a stylus (pressure, tilt, eraser) work as such.

## Clipboard, screenshots
Copy and paste (text, HTML, images) work both ways between Android and Wayland programs. Screenshots/recording: any `wlr-screencopy` or `ext-image-copy-capture` tool.

## Troubleshooting
Run `pave doctor` first. `pave` alone opens the menu. Common problems:
- *"no compositor at .../wayland-0"*: start the app (`pave start`); on some phones aggressive battery management stops the service: allow the app to run in the background.
- *The app does not install*: Termux must be the GitHub build (same signature) and installed first.
- *Black window / nothing drawn*: the Pave app only draws while it is in front. Bring it to the foreground.
- *X11 program does not appear*: `pave x11 <program>` needs the app in front and `xwayland` installed.
- *GTK 4 programs are slow* (`GSK_DEBUG=renderer` says `GskCairoRenderer`, "No EGL configuration available"): Termux builds Mesa 26.3
  without OpenGL ES 1, which GTK 4 asks for. The release carries Termux's Mesa rebuilt with it and the install script puts it in (it never
  replaces a newer Mesa). A later Mesa update from Termux replaces it: run the install script again once a newer release is out.
  `pkg reinstall mesa` goes back; to build it yourself: `scripts/build-mesa-gles1.sh` (PC with Docker).
- *Browser is slow or stalls*: use the default software mode; `TWL_BROWSER_GPU=1` is experimental.

## Known limits
Tested on one phone. GPU acceleration for X11 programs and browsers is experimental; HDR/colour management, audio, VNC/RDP are not part of this project.

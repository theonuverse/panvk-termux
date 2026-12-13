# Pave: using the app

Pave is the Wayland compositor on the phone: the windows, keyboard, mouse and touch of the desktop. Start it with `pave start` or by opening the app.

## Start
- The compositor runs in a foreground service with a notification (Keyboard, Settings, Stop). The app draws only while it is in front.
- **Settings** (notification button or the app's second launcher icon): display (scale, fullscreen, orientation, cut-out, refresh rate, keep screen on, picture-in-picture), touch mode and trackpad speed, scrolling direction, optional on-screen mouse buttons, which entries the floating button shows, keyboard layout, extra-keys bar, clipboard sync.
- For hardware keyboards enable *Pave key capture* in Android's Accessibility settings, so Super and Alt+Tab reach the desktop (a key filter only; it never reads the screen). Reinstalling the app turns it off again.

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
Copy and paste (text, HTML, images) work both ways between Android and Wayland programs. Screenshots and recording: any `wlr-screencopy` or `ext-image-copy-capture` tool.

## Troubleshooting
- *"no compositor at .../wayland-0"*: start the app (`pave start`). On some phones aggressive battery management stops the service: allow the app to run in the background.
- *The app does not install*: Termux must be the GitHub build (Pave is signed with Termux's public test key and shares its user id) and installed first.
- *Black window, nothing drawn*: bring the app to the front.

## Known limits
Tested on one phone (Xiaomi 17T Pro, Mali-G1-Ultra, Android 16). HDR, colour management, audio and VNC/RDP are not part of this project.

# Evaluation (2026-11-29, commit bad80cd)

Honest assessment of the Wayland implementation in `wayland/` against what a user expects from a PC Wayland desktop and from Termux:X11.

| Axis | Now | Evidence / what is missing |
|---|---|---|
| Core protocol correctness (wl_*, xdg-shell, popups, subsurfaces, viewporter, version guards) | **8/10** | 119 host tests + mutation checks; gaps: subsurface sync mode treated as desync, `buffer_transform` ignored, wl_shm formats minimal |
| Desktop protocol breadth vs sway (~45 globals) / GNOME (~40) | **3/10** | 17 globals. Missing: xdg-output, cursor-shape, primary selection, data-control, layer-shell, foreign-toplevel, ext-workspace, idle-notify/inhibit, activation, screencopy, session-lock, output-management, virtual keyboard/pointer, pointer-gestures, tablet, dmabuf feedback v4, single-pixel-buffer, content-type, fifo/commit-timing, xwayland-shell ... |
| Window management | **1/10** | newest toplevel fills the output; no move/resize/stack/min/max, no drawn decorations (xdg-decoration says server-side but nothing is drawn) |
| Input | **6/10** | pointer/keyboard/touch, key repeat, IME, captured pointer. Missing: cursor image (`set_cursor` ignored), US layout only (no AltGr/other layouts), trackpad mode/gestures, stylus/tablet, hardware shortcut capture |
| Clipboard / DnD | **3/10** | UTF-8 text only, 1 MiB cap; no primary selection, data-control, drag-and-drop, images/files/html |
| Rendering and pacing | **9/10** (for what exists) | 120 Hz FIFO, zero-copy LINEAR dma-buf, mailbox/immediate, tearing, presentation-time; gaps: 4 dmabuf formats / LINEAR only, no damage tracking, refresh rate reported as 60 Hz, no HDR |
| GPU GL, browsers, Electron | **2/10** | no render node, no GBM; Chromium/Electron fall back to shm; GL only via Zink (driver patch not carried over yet) |
| X11 compatibility | **0/10** here (archive ~60%) | no Xwayland at all in the rewrite |
| Android integration | **6/10** | foreground service, clipboard, soft keyboard, rotation, notification actions, pointer capture. Missing vs Termux:X11: touch/trackpad modes, extra-keys bar, settings UI, stylus, DeX/desktop windowing, external display |
| Test and engineering quality | **9/10** | best part: protocol tests per area, device smoke suite, JSON reports |

**Verdict.** Today: a solid, fast Wayland kiosk compositor, about **30 % of a PC Wayland compositor** and about **20 % of Termux:X11's daily usability**, but
already **ahead of Termux:X11 on graphics** (zero-copy PanVK WSI at 120 Hz). The remaining distance is breadth (shell protocols, window management, clipboard/DnD),
compatibility (Xwayland, GL, browsers/Electron) and product polish (input modes, settings). Nothing needs a redesign; the scene/input code needs one refactor (multi-window).


## Phone inventory (Termux packages found by `smoke/device/check.sh`)
Installed: vkmark, vkcube, foot, xfce4-terminal, mousepad, chromium-browser and firefox (old `termux-wayland` wrapper scripts), gtk4-demo, gtk4-widget-factory, gtk3-demo,
Xwayland, xeyes, glxgears, eglgears_wayland, es2gears_wayland, xfce4-panel, proot-distro, dbus-launch.
Missing (cases that need them skip, or install them first): electron / code-oss, grim, slurp, wtype, ydotool, waybar, wofi, fcitx5, wl-clipboard, wayland-info, wlr-randr, glmark2, xterm.

<p align="center">
  <img src="docs/images/banner.svg" width="100%" alt="panvk-termux: a Linux desktop on your phone's GPU. No root.">
</p>

<p align="center">
  <a href="https://github.com/theonuverse/panvk-termux/releases/latest"><img src="https://img.shields.io/github/v/release/theonuverse/panvk-termux?color=0d9488&label=release" alt="Latest release"></a>
  <a href="https://github.com/theonuverse/panvk-termux/actions/workflows/ci.yml"><img src="https://github.com/theonuverse/panvk-termux/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Android-10%2B-4338ca" alt="Android 10 or newer">
  <img src="https://img.shields.io/badge/GPU-Mali%20(kbase)-0d9488" alt="Mali GPUs">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/theonuverse/panvk-termux?color=4338ca" alt="License"></a>
</p>

Run Linux desktop programs on a phone, inside Termux, drawn by the phone's own GPU. A Wayland compositor with windows, a panel, a
keyboard, touch and clipboard, plus a Vulkan driver (PanVK) for Mali GPUs. No root, no virtual machine, no proot.

## Quick start

In Termux:

```sh
curl -fsSL theonuverse.github.io/panvk-termux/setup | bash
```

The script enables Termux's x11 repository, installs the driver and the `termux-wayland` command, and allows external apps. Then install the
Pave app (the Wayland compositor), a file of the [latest release](https://github.com/theonuverse/panvk-termux/releases/latest) (`pave.apk`;
Android asks you to confirm). Run `termux-wayland` for a small menu: `d` picks an installed desktop, `s` starts it. `termux-wayland start xfce`
starts a whole XFCE desktop (`pkg install xfce4` first); `termux-wayland run <program>` runs any Wayland program. The [user guide](docs/USER-GUIDE.md) walks through everything, including what to do when something goes wrong.

## What you get

| | |
|---|---|
| **Windows** | Floating windows like on any desktop: title bars, resize, minimize, maximize, four workspaces, Alt+Tab. |
| **XFCE** | The real XFCE panel, taskbar, desktop and settings; nothing of its own on top. |
| **GPU** | Programs draw with PanVK (Vulkan) or Zink (OpenGL) on the Mali GPU and hand their frames over as dma-bufs, without a copy. |
| **Input** | Touch as a finger or as a trackpad, mouse, stylus with pressure, hardware keyboards, the Android keyboard with an F-key menu. |
| **Clipboard** | Text, HTML and images, both ways between Android and Linux programs. |
| **X11 programs** | Through Xwayland, as ordinary windows. |
| **Tools** | `termux-wayland` for sessions, a text menu, `doctor` for checking the setup, screenshots and recording with the usual Wayland tools. |

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
    <img src="docs/images/architecture-light.svg" width="100%" alt="Programs talk Wayland to the termux-wayland compositor and Vulkan or OpenGL to the PanVK driver. Buffers pass between them as dma-bufs. The compositor shows its frames in the Android app, which sends touch, keys and clipboard back.">
  </picture>
</p>

- The **compositor** (`wayland/core`, Rust) is the Wayland server and the window manager. It renders with Vulkan and shows its picture in
  one Android window.
- The **Android app** (`wayland/app`, Kotlin) owns that window and forwards touch, keys, the on-screen keyboard and the clipboard.
- The **driver** (`patches/`, `scripts/build-package.sh`) is PanVK talking to `mali_kbase` directly, packaged for Termux. Its Wayland
  support passes buffers to the compositor as dma-bufs.
- The **`termux-wayland` command** (`wayland/cli`) starts and stops sessions and sets the environment for graphical programs.

## What a phone needs

- A 64-bit ARM phone with a **Mali** GPU and the `mali_kbase` kernel driver, Android 10 or newer. Tested on one phone only: Xiaomi 17T Pro
  (Mali-G1-Ultra, Android 16).
- **Termux from GitHub** (or F-Droid builds with the same signature). The app shares Termux's user id, so it installs only next to a
  Termux signed with the same key. The Google Play build does not work.
- A few Termux packages; the guide lists them.

## Status

The desktop is usable and covered by a suite of 40 tests that run on a real phone: Vulkan and OpenGL programs, GTK 4, Chromium,
XFCE, X11 programs, input, clipboard, rotation, background and foreground cycles. It is a first release: expect rough edges, and
please report them. What is known to be missing is in the [user guide](docs/USER-GUIDE.md#known-limits).

## Documentation

| | |
|---|---|
| [User guide](docs/USER-GUIDE.md) | Install, sessions, keys, touch, troubleshooting |
| [Driver](docs/DRIVER.md) | The PanVK package, its settings, tuning |
| [Compositor](wayland/README.md) | Supported protocols, window management, how the parts talk |
| [Status](docs/STATUS.md), [roadmap](docs/ROADMAP.md) | Where the project stands |
| [Lessons](docs/LESSONS.md) | What went wrong on the way and why |

## Building

Releases are built by GitHub Actions ([`release.yml`](.github/workflows/release.yml)); a push builds and tests nothing you have to run
yourself. To build locally, see [`wayland/README.md`](wayland/README.md) (app, compositor, command) and [`docs/DRIVER.md`](docs/DRIVER.md)
(driver package, needs Docker). `scripts/test.sh` runs every test that needs no phone.

## License

[MIT](LICENSE). The Mesa patches in `patches/` carry Mesa's licenses.

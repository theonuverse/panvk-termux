<p align="center">
  <img src="docs/images/banner.svg" width="100%" alt="panvk-termux: a Linux desktop on your phone's GPU. No root.">
</p>

<p align="center">
  <a href="https://github.com/theonuverse/panvk-termux/releases/latest"><img src="https://img.shields.io/github/v/release/theonuverse/panvk-termux?color=212121&label=release" alt="Latest release"></a>
  <a href="https://github.com/theonuverse/panvk-termux/actions/workflows/ci.yml"><img src="https://github.com/theonuverse/panvk-termux/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Android-10%2B-212121" alt="Android 10 or newer">
  <img src="https://img.shields.io/badge/GPU-Mali%20(kbase)-424242" alt="Mali GPUs">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/theonuverse/panvk-termux?color=424242" alt="License"></a>
</p>

Run Linux desktop programs on a phone, drawn by the phone's own GPU. A Wayland compositor (Pave) with windows, a panel, a
keyboard, touch and clipboard, plus a Vulkan driver (PanVK) for Mali GPUs that talks to the phone's own `mali_kbase` kernel driver.
No root and no virtual machine.

There are two ways to use it:

- **In Termux** (released): XFCE and Wayland programs run straight in Termux, no proot. This is what the quick start installs.
- **KDE Plasma in a Fedora guest** (in development, not released yet): a Fedora 45 `proot-distro` container runs Plasma 6, with
  KWin nested in Pave, OpenGL through Zink and our driver as a Fedora RPM. See [Status](#status).

## Quick start

In Termux:

```sh
curl -fsSL theonuverse.github.io/panvk-termux/setup | bash
```

The script enables Termux's x11 repository, installs the driver and the `pave` command, and allows external apps. Then install the
Pave app (the Wayland compositor), a file of the [latest release](https://github.com/theonuverse/panvk-termux/releases/latest) (`pave.apk`;
Android asks you to confirm). Run `pave` for a small menu: `d` picks an installed desktop, `s` starts it. `pave start xfce`
starts a whole XFCE desktop (`pkg install xfce4` first); `pave run <program>` runs any Wayland program. The [user guide](docs/USER-GUIDE.md) covers the app: windows, keys, touch and what to do when something goes wrong.

## What you get

| | |
|---|---|
| **Windows** | Floating windows like on any desktop: title bars, resize, minimize, maximize, four workspaces, Alt+Tab. |
| **XFCE** | The real XFCE panel, taskbar, desktop and settings; nothing of its own on top. |
| **GPU** | Programs draw with PanVK (Vulkan) or Zink (OpenGL) on the Mali GPU and hand their frames over as dma-bufs, without a copy. |
| **Input** | Touch as a finger or as a trackpad, mouse, stylus with pressure, hardware keyboards, the Android keyboard, and a panel of extra keys (modifiers, arrows, F1-F12, symbols). |
| **Clipboard** | Text, HTML and images, both ways between Android and Linux programs. |
| **X11 programs** | Through Xwayland, as ordinary windows. |
| **Tools** | `pave` for sessions, a text menu, `doctor` for checking the setup, screenshots and recording with the usual Wayland tools. |

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
    <img src="docs/images/architecture-light.svg" width="100%" alt="Programs talk Wayland to the Pave compositor and Vulkan or OpenGL to the PanVK driver. Buffers pass between them as dma-bufs. The compositor shows its frames in the Android app, which sends touch, keys and clipboard back.">
  </picture>
</p>

- The **compositor** (`wayland/core`, Rust) is the Wayland server and the window manager. It renders with Vulkan and shows its picture in
  one Android window.
- The **Android app** (`wayland/app`, Kotlin) owns that window and forwards touch, keys, the on-screen keyboard and the clipboard.
- The **driver** is PanVK talking to `mali_kbase` directly. For Termux: `patches/` and `scripts/build-package.sh`. For the Fedora
  guest: a new patch series on upstream Mesa in [`driver/`](driver/README.md), packaged as an RPM. Its Wayland support passes
  buffers to the compositor as dma-bufs.
- The **`pave` command** (`wayland/cli`) starts and stops sessions and sets the environment for graphical programs.

## What a phone needs

- A 64-bit ARM phone with a **Mali** GPU and the `mali_kbase` kernel driver, Android 10 or newer. Tested on one phone only: Xiaomi 17T Pro
  (Mali-G1-Ultra, Android 17; Android 16 before).
- **Termux from GitHub** (or F-Droid builds with the same signature). The app shares Termux's user id, so it installs only next to a
  Termux signed with the same key. The Google Play build does not work.
- A few Termux packages; the guide lists them.

## Status

Tested on one phone: Xiaomi 17T Pro (Mali-G1-Ultra MC12, Android 17). Last updated 2026-12-24.

**Works and is tested**

| Area | State |
|---|---|
| Termux desktop | XFCE, GTK 4, Chromium, X11 programs, input, clipboard, rotation, background and foreground cycles: a suite of 40 tests on a real phone. |
| Driver (Fedora series, `driver/`) | PanVK on `mali_kbase` (CSF): Vulkan 1.4, not certified. Every 16th case of the Vulkan CTS (200,809 cases): 61,402 pass, 0 fail, the rest not supported. The full list has not been run. |
| Driver features (Fedora series) | BC1 to BC7 textures (the GPU has none: decoded exactly; two opt-in modes save memory), tessellation and geometry shaders, stores in vertex shaders, transform feedback, depth bounds, line and point polygon modes, clip and cull distances, 16 viewports. |
| DirectX | DXVK reports Direct3D 11 feature level 11_1, vkd3d Direct3D 12 level 11_0. Our own Direct3D 8 to 12 test cubes run (`tools/dxcube`). No game yet. |
| OpenGL | Zink on our driver: OpenGL 4.6 and OpenGL ES 3.2 for programs. |
| KDE Plasma 6 | Runs nested in Pave on the GPU: wallpaper, panel, windows, X11 programs with Vulkan and OpenGL through GLX (with our [build of Xwayland](xwayland/README.md)), Firefox (software-rendered). 30 minutes of glmark2 inside Plasma with no crash. glmark2 and vkmark run inside Plasma. |
| Packaging | The driver as an RPM (`pave-mesa-vulkan-panvk`) built by CI and on the phone; installs beside Fedora's Mesa without touching it. |

**Known problems**

| Problem | State |
|---|---|
| KWin composites about 44 % slower on OpenGL ES 3.1 | KWin is kept on ES 2.0 by a driver setting; cause unknown |
| KWin's Overview runs at 12 to 29 fps, not the display rate | Performance work (plan Phase 7) |
| X11 programs that use EGL show an empty window in Plasma | Fixed (patch 0137), waits for a new build of Fedora's Mesa package |
| Firefox does not use the GPU | Its GPU probe fails under Android's SELinux |
| Reboots on a Mali-G615 tablet under long Zink load (Issue #1) | Waiting for the reporter; not reproduced on our phone |

**Coming next** (from the [plan](docs/PLAN-FEDORA-PANVK.md))

1. Conformance: the full Vulkan CTS at 99.5 % or better. Then a release of the Fedora/Plasma path.
2. Performance (Plasma effects at the display rate), then games: Steam, Proton, FEX, DXVK and vkd3d-proton.
3. The Termux path brought in line with the new driver.

What is known to be missing from the Termux desktop is in the [user guide](docs/USER-GUIDE.md#known-limits).

## Documentation

| | |
|---|---|
| [User guide](docs/USER-GUIDE.md) | Windows, keys, touch, troubleshooting |
| [Compositor](wayland/README.md) | Supported protocols, window management, how the parts talk |
| [Status](docs/STATUS.md), [plan](docs/PLAN-FEDORA-PANVK.md) | Where the project stands and what comes next |
| [Driver patches](driver/README.md), [CTS](tools/cts/README.md) | The Fedora driver series, its package, and conformance results |
| [BC textures](tools/bcn-test/README.md) | How DirectX's texture formats work on a GPU without them, what they cost |
| [Lessons](docs/LESSONS.md) | What went wrong on the way and why |

## Building

Releases are built by GitHub Actions ([`release.yml`](.github/workflows/release.yml)); a push builds and tests nothing you have to run
yourself. To build locally, see [`wayland/README.md`](wayland/README.md) (app, compositor, command); the driver package is built by
`scripts/build-package.sh` (needs Docker). The Fedora driver RPM is built by CI (`driver-rpm.yml`) or with
`scripts/driver/rpm.sh` on aarch64 Fedora. `scripts/test.sh` runs every test that needs no phone.

## License

[MIT](LICENSE). The Mesa patches in `patches/` and `driver/patches/` carry Mesa's licenses.

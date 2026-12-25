<p align="center">
  <img src="docs/images/banner.svg" width="100%" alt="PanVKbase: Vulkan and a Linux desktop on Mali phones. No root.">
</p>

<p align="center">
  <a href="https://github.com/theonuverse/panvkbase/releases/latest"><img src="https://img.shields.io/github/v/release/theonuverse/panvkbase?color=212121&label=release" alt="Latest release"></a>
  <a href="https://github.com/theonuverse/panvkbase/actions/workflows/ci.yml"><img src="https://github.com/theonuverse/panvkbase/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Android-10%2B-212121" alt="Android 10 or newer">
  <img src="https://img.shields.io/badge/GPU-Mali%20(kbase)-424242" alt="Mali GPUs">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/theonuverse/panvkbase?color=424242" alt="License"></a>
</p>

**PanVKbase** (PanVK + kbase) is Vulkan for Android phones with a Mali GPU: Mesa's PanVK driver, running on `mali_kbase`, the
kernel driver these phones already have. No root, no other kernel, no virtual machine. With it comes **Pave**, an Android app that shows a whole Linux
desktop drawn by that driver: windows, a panel, a keyboard, touch and clipboard.

It runs in three places:

| Where | What you get | State |
|---|---|---|
| **Termux** | XFCE and Wayland programs straight in Termux, no proot | Released, for now with a temporary driver (see below) |
| **Fedora 45 in `proot-distro`** | KDE Plasma 6 in Pave, OpenGL through Zink, the driver as an RPM | Driver: [pre-release](https://github.com/theonuverse/panvkbase/releases/tag/driver-1.pave7). The Plasma desktop: in development |
| **[DroidDeck](driver/README.md#droiddeck-steam-on-android)** | Steam and Windows games with DXVK and vkd3d-proton; the driver as a zip to import | Driver: [pre-release](https://github.com/theonuverse/panvkbase/releases/tag/driver-1.pave7) |

Fedora and DroidDeck use this project's own driver, a patch series on upstream Mesa ([`driver/`](driver/README.md)).

> **The driver in the Termux release is temporary.** It is a quick solution to have something that works: zenithblue's
> [panvk-kbase-android](https://github.com/zenithblue-oss/panvk-kbase-android) with our patches on top ([`patches/`](patches/mesa)).
> It will not stay. The goal is to port our own driver to Termux properly and replace it; the new driver already builds there.

PanVKbase is not made by zenithblue, Mesa or Arm: please report problems with it here.

## Quick start (Termux)

In Termux:

```sh
curl -fsSL theonuverse.github.io/panvkbase/setup | bash
```

The script enables Termux's x11 repository, installs the driver and the `pave` command, and allows external apps. Then install the
Pave app (the Wayland compositor), a file of the [latest release](https://github.com/theonuverse/panvkbase/releases/latest) (`pave.apk`;
Android asks you to confirm). Run `pave` for a small menu: `d` picks an installed desktop, `s` starts it. `pave start xfce`
starts a whole XFCE desktop (`pkg install xfce4` first); `pave run <program>` runs any Wayland program. The [user guide](docs/USER-GUIDE.md) covers the app: windows, keys, touch and what to do when something goes wrong.

## Quick start (Fedora)

For the new driver, in a Fedora 45 guest (in Termux: `proot-distro login fedora`). This is a pre-release:

```sh
curl -fsSL https://github.com/theonuverse/panvkbase/releases/download/driver-1.pave7/fedora-setup.sh | sh
```

It downloads one archive with the driver and Fedora's Mesa with our [two patches](mesa/README.md), checks it and installs what
the guest needs for Vulkan and OpenGL. The KDE Plasma desktop needs more than that and is not released yet.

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
- For the new driver (Fedora, DroidDeck): a Mali with a command stream frontend (CSF), the generation of the Mali-G710 or newer.
- **Termux from GitHub** (or F-Droid builds with the same signature). The app shares Termux's user id, so it installs only next to a
  Termux signed with the same key. The Google Play build does not work.
- A few Termux packages; the guide lists them.

## Status

Tested on one phone: Xiaomi 17T Pro (Mali-G1-Ultra MC12, Android 17). Last updated 2026-12-25.

**Works and is tested**

| Area | State |
|---|---|
| Termux desktop | XFCE, GTK 4, Chromium, X11 programs, input, clipboard, rotation, background and foreground cycles: a suite of 40 tests on a real phone. |
| Driver (Fedora series, `driver/`) | PanVK on `mali_kbase` (CSF): Vulkan 1.4, not certified. The full Vulkan CTS ran with package `1.pave7`: 3,214,535 cases, 1,036,540 pass, [3 fail](tools/cts/README.md), the rest not supported, no crash. |
| Driver features (Fedora series) | BC1 to BC7 textures (the GPU has none: decoded exactly; two opt-in modes save memory), tessellation and geometry shaders, stores in vertex shaders, transform feedback, depth bounds, line and point polygon modes, clip and cull distances, 16 viewports. |
| DirectX | DXVK reports Direct3D 11 feature level 11_1, vkd3d Direct3D 12 level 11_0. Our own Direct3D 8 to 12 test programs run (`tools/dxcube`). |
| Games | In DroidDeck: Steam, Half-Life, Half-Life 2, How to Fish, and the 3D editor Wicked Engine (Direct3D 12). [Frame rates](docs/STATUS.md#games-phase-8-e10). |
| OpenGL | Zink on our driver: OpenGL 4.6 and OpenGL ES 3.2 for programs. |
| KDE Plasma 6 | Runs nested in Pave on the GPU: wallpaper, panel, windows, X11 programs with Vulkan and OpenGL (with our builds of [Xwayland](xwayland/README.md) and [Mesa](mesa/README.md)), Firefox (software-rendered). 30 minutes of glmark2 inside Plasma with no crash. glmark2 and vkmark run inside Plasma. |
| Packaging | The driver as an RPM (`pave-mesa-vulkan-panvk`) built by CI and on the phone; installs beside Fedora's Mesa without touching it. |

**Known problems**

| Problem | State |
|---|---|
| KWin composites about 44 % slower on OpenGL ES 3.1 | KWin is kept on ES 2.0 by a driver setting; cause unknown |
| KWin's Overview runs at 12 to 29 fps, not the display rate | Performance work (plan Phase 7) |
| Firefox does not use the GPU | Its GPU probe fails under Android's SELinux |
| Reboots on a Mali-G615 tablet under long Zink load (Issue #1) | Waiting for the reporter; not reproduced on our phone |

**Coming next** (from the [plan](docs/PLAN-FEDORA-PANVK.md))

1. Performance: Plasma's effects at the display rate, then games.
2. Our own driver in Termux too, in place of the temporary one.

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
`scripts/driver/rpm.sh` on aarch64 Fedora; `scripts/driver/bundle.sh` packs the archive of a release. `scripts/test.sh` runs every test that needs no phone.

## License

[MIT](LICENSE). The Mesa patches in `patches/` and `driver/patches/` carry Mesa's licenses.

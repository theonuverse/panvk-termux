# Plasma without third-party packages: plan (2026-12-06)

Goal: `pave start plasma` works after the normal setup, with packages that this repository builds in CI from upstream KDE sources.
Project-Chameleon's debs (GPL) were only a reference for what is needed; nothing of theirs is used.

## What Termux already has (x11-repo, version 6.7.5 of Plasma, KF6 6.32, Qt 6.12.1)
plasma-workspace, plasma-desktop, libplasma, layer-shell-qt, kwayland, kdecoration, breeze, kscreen, powerdevil, libkscreen, plasma-activities, kglobalacceld,
knighttime, aurorae, libdisplay-info, libxcvt, libei, libevdev, mtdev, xwayland, littlecms, libseat, qt6-qtwayland ...
So the whole desktop except the compositor is one `apt install` away.

## What is missing (built by us, recipes in `packages/`)
| Package | Why | Notes |
|---|---|---|
| `kwin` 6.7.5 | Termux only has `kwin-x11` (X11 session, compositor off). `plasma-workspace` depends on `kwin-x11`, so `kwin` conflicts with, replaces and provides it. | same version as the rest of Termux's Plasma; built from the unmodified upstream tarball; screen locker off (kscreenlocker is not packaged) |
| `libinput` 1.32 | `kwin_wayland` links it (also when nested) | libwacom off |
| `libudev-zero` 1.0.5 | `kwin_wayland` links libudev; Android has none. The shim `libtwl-udev.so` (wayland/shim) wraps it for the netlink monitor | provides `libudev` |

Why 6.7.5 and not 6.8: apt's libplasma, plasma-workspace and KDecoration are 6.7.5; a KWin 6.8 would need all of them rebuilt, which is a much larger
set (and Termux upgrades on its own). 6.7 keeps Wayland and X11 in one KWin. If Termux moves to 6.8 the recipe is a version bump
(6.8 splits X11 out, which suits us).
Qt Quick 3D / Qt Graphs (which Chameleon lists) are needed by Plasma 6.8 pieces only; not needed with 6.7.

## Steps
1. Recipes + `scripts/build-plasma.sh` (termux-packages docker builder, `-I` downloads dependencies from apt). Done when the three debs build locally.
2. CI job `plasma` in `.github/workflows/release.yml`: builds them, adds them to the release (`plasma-*.deb`, listed in SHA256SUMS).
3. `pave install plasma`: downloads the debs of the installed release and runs `apt install` for them + `plasma-workspace plasma-desktop dbus kscreen breeze ...`; `scripts/install.sh` does not install them by default (big download); `session.rs` install_hint names the command.
4. Docs (USER-GUIDE, STATUS). Phone test: install the CI debs on a reset Termux, `pave start plasma`.

#!/bin/sh
# Rebuilds Termux's own mesa package with OpenGL ES 1 enabled.
# Why: GTK 4 asks EGL for a config without naming an API, which means ES 1. Mesa 26.3 stopped reporting ES 1 when it is built without it
# (Termux builds with -Dgles1=disabled), so GTK 4 finds no config and draws in software. Drop this once Termux enables gles1.
# Usage: scripts/build-mesa-gles1.sh [termux-packages-checkout]   (default ~/termux-packages, as scripts/build-package.sh uses it)
# Output: <checkout>/output/mesa_*.deb with a higher revision than Termux's; on the phone: apt install ./that.deb
set -eu
TP="${1:-$HOME/termux-packages}"
[ -d "$TP/.git" ] || git clone --depth 1 https://github.com/termux/termux-packages "$TP"
f="$TP/packages/mesa/build.sh"
grep -q -- '-Dgles1=disabled' "$f" || { echo "the recipe no longer disables gles1: this rebuild is not needed"; exit 0; }
rm -f "$TP"/output/mesa_*.deb
cp "$f" "$f.orig"
trap 'mv "$f.orig" "$f"' EXIT
sed -i 's/-Dgles1=disabled/-Dgles1=enabled/' "$f"
rev=$(sed -n 's/^TERMUX_PKG_REVISION=//p' "$f")
sed -i '/^TERMUX_PKG_REVISION=/d' "$f"
sed -i "s/^TERMUX_PKG_VERSION=.*/&\nTERMUX_PKG_REVISION=$((${rev:-0} + 1))/" "$f"
cd "$TP"
./scripts/run-docker.sh ./build-package.sh -a aarch64 -I -f mesa
ls -l "$TP"/output/mesa_*.deb

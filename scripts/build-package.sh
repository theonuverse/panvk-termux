#!/bin/sh
# Builds the Termux package of the driver (Wayland + X11 in one) with the official termux-packages Docker builder.
# Recipe: packages/zenithblue-vulkan-icd-panfrost (from termux/termux-packages PR 33780) plus our patches/mesa series.
# Usage: scripts/build-package.sh [termux-packages-checkout]   (default ~/termux-packages, cloned if missing)
# Output: <checkout>/output/zenithblue-vulkan-icd-panfrost_*_aarch64.deb; on the phone: apt install ./that.deb
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TP="${1:-$HOME/termux-packages}"
NAME=zenithblue-vulkan-icd-panfrost
[ -d "$TP/.git" ] || git clone --depth 1 https://github.com/termux/termux-packages "$TP"
rm -rf "$TP/packages/$NAME"
mkdir -p "$TP/packages/$NAME"
cp "$ROOT/packages/$NAME"/* "$ROOT"/patches/mesa/*.patch "$TP/packages/$NAME/"
cd "$TP"
./scripts/run-docker.sh ./build-package.sh -a aarch64 -I "$NAME"
ls -l "$TP/output/$NAME"_*.deb

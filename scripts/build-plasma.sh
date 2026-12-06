#!/bin/sh
# Builds the Termux packages Plasma needs on top of Termux's own (libudev-zero, libinput, kwin with kwin_wayland) with the official
# termux-packages Docker builder. Recipes: packages/<name>. Dependencies that Termux ships (qt6, kf6-*, libplasma ...) are downloaded, not built.
# Usage: scripts/build-plasma.sh [termux-packages-checkout]   (default ~/termux-packages, cloned if missing)
# Output: <checkout>/output/<name>_*_aarch64.deb ; on the phone: pave install plasma
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TP="${1:-$HOME/termux-packages}"
PKGS="${PKGS:-libudev-zero libinput kwin}"
[ -d "$TP/.git" ] || git clone --depth 1 https://github.com/termux/termux-packages "$TP"
for n in $PKGS; do
  rm -rf "$TP/x11-packages/$n"
  mkdir -p "$TP/x11-packages/$n"
  cp "$ROOT/packages/$n"/* "$TP/x11-packages/$n/"
done
cd "$TP"
for n in $PKGS; do
  ./scripts/run-docker.sh ./build-package.sh -a aarch64 -I "$n"
done
ls -l $(for n in $PKGS; do echo "$TP/output/${n}_"*_aarch64.deb; done)

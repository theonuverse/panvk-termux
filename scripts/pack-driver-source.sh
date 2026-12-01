#!/bin/sh
# Host side of the glibc driver build: packs the patched Mesa tree (scripts/prepare-tree.sh made it) and pushes it to the phone with adb, where
# Termux (and so a proot-distro guest) can read it. Then, in Termux:
#   cp /data/local/tmp/mesa-src.tar.gz ~/ && proot-distro login fedora --shared-tmp -- sh <repo>/scripts/guest/build-driver.sh
# (or copy scripts/guest/build-driver.sh next to it). Usage: scripts/pack-driver-source.sh [driver-repo]
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DRV="$(cd "${1:-$ROOT/../panvk-kbase-android}" && pwd)"
MESA="$DRV/work/mesa"
[ -d "$MESA/.git" ] || { echo "run scripts/prepare-tree.sh first ($MESA)" >&2; exit 1; }
OUT="${OUT:-$ROOT/wayland/out}"
mkdir -p "$OUT"
echo "mesa $(git -C "$MESA" rev-parse --short HEAD) -> $OUT/mesa-src.tar.gz"
tar --exclude=.git --exclude=build --exclude='*.o' -C "$MESA" -czf "$OUT/mesa-src.tar.gz" .
ls -la "$OUT/mesa-src.tar.gz" | awk '{print $5, $9}'
if command -v adb >/dev/null 2>&1 || [ -n "${ADB:-}" ]; then
  "${ADB:-adb}" push "$OUT/mesa-src.tar.gz" /data/local/tmp/mesa-src.tar.gz
fi

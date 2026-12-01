#!/bin/sh
# Runs INSIDE a glibc proot-distro guest (aarch64): installs the glibc termux-wayland command and the glibc render-node shim. The driver is
# installed by build-driver.sh. Artifacts (from wayland/build.sh and scripts/build-shim.sh glibc) are looked for in the directory given or in
# ~/twl-guest: termux-wayland-glibc, libtwl-drm.so, libgbm.so.1 (and plasma-session.sh).
set -eu
SRC=${1:-${TWL_ARTIFACTS:-/data/data/com.termux/files/home/twl-guest}}
LIB=${TWL_GUEST_LIB:-/usr/local/lib/termux-wayland}
BIN=${TWL_GUEST_BIN:-/usr/local/bin}
for f in termux-wayland-glibc libtwl-drm.so libgbm.so.1; do [ -f "$SRC/$f" ] || { echo "missing $SRC/$f" >&2; exit 1; }; done
mkdir -p "$BIN" "$LIB"
# by rename: a program that has the old file loaded keeps it (copying over a preloaded library bricked every shell once)
inst() { cp "$1" "$2.new" && chmod 755 "$2.new" && mv "$2.new" "$2"; }
inst "$SRC/termux-wayland-glibc" "$BIN/termux-wayland"
inst "$SRC/libtwl-drm.so" "$LIB/libtwl-drm.so"
inst "$SRC/libgbm.so.1" "$LIB/libgbm.so.1"
[ -f "$SRC/plasma-session.sh" ] && inst "$SRC/plasma-session.sh" "$LIB/plasma-session.sh"
# an older install in a directory that comes first in PATH would hide this one
for old in /usr/local/sbin/termux-wayland /usr/sbin/termux-wayland; do
  # (on merged-bin distributions /usr/local/sbin and /usr/sbin are the same directories as the bin ones: never move the file just installed)
  [ -f "$old" ] && ! [ "$old" -ef "$BIN/termux-wayland" ] && mv "$old" "$old.replaced-by-$(date +%Y%m%d)" && echo "moved the older $old aside"
done
"$BIN/termux-wayland" --version 2>/dev/null || true
echo "installed in $BIN and $LIB; the driver comes from build-driver.sh"

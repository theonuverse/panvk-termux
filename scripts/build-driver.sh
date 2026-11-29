#!/bin/sh
# Builds the Termux driver with the Wayland WSI enabled: libvulkan_panfrost.so for aarch64 Android.
# Runs after scripts/prepare-tree.sh. The driver repo's build-android.sh hardcodes -Dplatforms=android,x11, so this
# runs a patched copy of it (platforms + the libwayland pkg-config dirs added to the meson cross file).
#
# Needs: NDK r30 (ANDROID_NDK_ROOT, default /opt/android-sdk/ndk/android-ndk-r30), a host LLVM for the codegen tools,
#        wayland-scanner (host), and a libwayland-client/wayland-protocols prefix for Android (WL_PREFIX,
#        default <driver>/work/wl-prefix; static libwayland-client.a + libffi.a + share/wayland-protocols).
# Usage: scripts/build-driver.sh [driver-repo]
# Output: <driver-repo>/dist/termux-wl/libvulkan_panfrost_wl.so
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DRV="$(cd "${1:-$ROOT/../panvk-kbase-android}" && pwd)"
WL="${WL_PREFIX:-$DRV/work/wl-prefix}"
[ -f "$WL/lib/pkgconfig/wayland-client.pc" ] || { echo "no libwayland for Android in $WL (set WL_PREFIX)" >&2; exit 1; }
[ -d "$DRV/work/mesa/.git" ] || { echo "run scripts/prepare-tree.sh first" >&2; exit 1; }
command -v wayland-scanner >/dev/null || { echo "install wayland-scanner (libwayland-bin)" >&2; exit 1; }
export WL
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-/opt/android-sdk/ndk/android-ndk-r30}"

TMP="$DRV/scripts/.build-android-wayland.sh"
sed -e 's/-Dplatforms=android,x11 /-Dplatforms=android,x11,wayland /' \
    -e "s#^line = f\"pkg_config_libdir = \['{d}', '{x}'\]\\\\n\"#line = f\"pkg_config_libdir = ['{d}', '{x}', '{os.environ['WL']}/lib/pkgconfig', '{os.environ['WL']}/share/pkgconfig']\\\\n\"#" \
    -e 's#^import sys$#import sys, os#' \
    "$DRV/scripts/build-android.sh" > "$TMP"
grep -q 'android,x11,wayland' "$TMP" || { echo "patching build-android.sh failed (platforms)" >&2; exit 1; }
grep -q "os.environ\['WL'\]" "$TMP" || { echo "patching build-android.sh failed (cross file)" >&2; exit 1; }

sh "$TMP" --profile g615-v11-csf
OUT="$DRV/dist/termux-wl"
mkdir -p "$OUT"
cp "$DRV/dist/android-g615-v11-csf/libvulkan_panfrost.so" "$OUT/libvulkan_panfrost_wl.so"
sha256sum "$OUT/libvulkan_panfrost_wl.so"

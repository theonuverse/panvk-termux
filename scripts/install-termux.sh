#!/data/data/com.termux/files/usr/bin/sh
# Installs the Termux side of Termux:Wayland: the twl scripts go to $PREFIX/bin, then `twl doctor` says what is missing.
# Run it from the release folder (or a checkout): ./install-termux.sh
set -eu
PREFIX=${PREFIX:-/data/data/com.termux/files/usr}
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=$HERE/twl; [ -d "$SRC" ] || SRC=$HERE/twl-scripts; [ -d "$SRC" ] || SRC=$HERE/scripts/twl
[ -f "$SRC/twl" ] || { echo "install: the twl scripts were not found next to this script" >&2; exit 1; }
for f in twl twl-run twl-xfce twl-x11; do
  [ -f "$SRC/$f" ] || { echo "install: $SRC/$f is missing" >&2; exit 1; }
  cp "$SRC/$f" "$PREFIX/bin/$f" && chmod 755 "$PREFIX/bin/$f"
done
echo "installed twl, twl-run, twl-xfce, twl-x11 in $PREFIX/bin"
# optional GPU shim
if [ -f "$HERE/shim/libtwl-drm.so" ] && [ -f "$HERE/shim/libgbm.so.1" ]; then
  mkdir -p "$PREFIX/lib/twl" && cp "$HERE/shim/libtwl-drm.so" "$HERE/shim/libgbm.so.1" "$PREFIX/lib/twl/"
  echo "installed the render-node shim in $PREFIX/lib/twl"
fi
command -v foot >/dev/null || echo "tip: pkg install foot   (a terminal to start with)"
echo
"$PREFIX/bin/twl" doctor || true
echo
echo "Next: install and open the Termux:Wayland app (or run: twl start), then: twl run foot"

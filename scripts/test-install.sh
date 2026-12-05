#!/bin/sh
# Host test of scripts/install.sh with a fake Termux prefix and a fake release folder.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
mkdir -p "$t/prefix/bin" "$t/home" "$t/rel" "$t/path"
printf '#!/bin/sh\necho "$@" >>%s/apt.log\n' "$t" >"$t/path/apt"
printf '#!/bin/sh\necho aarch64\n' >"$t/path/uname"
chmod +x "$t/path/apt" "$t/path/uname"
for f in panvk.deb termux-wayland.apk libtwl-drm.so libgbm.so.1; do echo "$f" >"$t/rel/$f"; done
printf '#!/bin/sh\nexit 0\n' >"$t/rel/termux-wayland"
(cd "$t/rel" && sha256sum panvk.deb termux-wayland termux-wayland.apk libtwl-drm.so libgbm.so.1 >SHA256SUMS)

run() { PATH="$t/path:$PATH" PREFIX="$t/prefix" HOME="$t/home" TWL_RELEASE_URL="$1" sh "$root/scripts/install.sh" >"$t/out" 2>&1; }
fail() { echo "install test: $1"; cat "$t/out"; exit 1; }

run "file://$t/rel" || fail "a good release does not install"
[ -x "$t/prefix/bin/termux-wayland" ] && [ -f "$t/prefix/lib/twl/libtwl-drm.so" ] && [ -f "$t/home/termux-wayland.apk" ] || fail "files are missing"
grep -q "install -y .*panvk.deb" "$t/apt.log" || fail "the driver was not installed"

rm -rf "$t/prefix/lib" "$t/prefix/bin/termux-wayland" "$t/apt.log"
echo tampered >>"$t/rel/panvk.deb"
if run "file://$t/rel"; then fail "a wrong checksum is accepted"; fi
[ ! -e "$t/apt.log" ] && [ ! -e "$t/prefix/bin/termux-wayland" ] || fail "something was installed despite a wrong checksum"
echo "install test: ok"

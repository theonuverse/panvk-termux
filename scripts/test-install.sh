#!/bin/sh
# Host test of scripts/install.sh with a fake Termux prefix and a fake release folder.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
mkdir -p "$t/prefix/bin" "$t/home" "$t/rel" "$t/path"
printf '#!/bin/sh\necho "$@" >>%s/apt.log\n' "$t" >"$t/path/apt"
printf '#!/bin/sh\necho aarch64\n' >"$t/path/uname"
# fake mesa package: "dpkg-deb -f" gives its version, "dpkg-query" what is installed; --compare-versions uses version sort
printf '#!/bin/sh\ncat "$2"\n' >"$t/path/dpkg-deb"
printf '#!/bin/sh\ncat %s/mesa-installed\n' "$t" >"$t/path/dpkg-query"
printf '#!/bin/sh\n[ "$2" != "$4" ] && [ "$(printf "%%s\\n%%s\\n" "$2" "$4" | sort -V | tail -1)" = "$2" ]\n' >"$t/path/dpkg"
chmod +x "$t/path/apt" "$t/path/uname" "$t/path/dpkg-deb" "$t/path/dpkg-query" "$t/path/dpkg"
for f in panvk.deb termux-wayland.apk libtwl-drm.so libgbm.so.1 libtwl-udev.so libEGL_twl.so; do echo "$f" >"$t/rel/$f"; done
printf '#!/bin/sh\nexit 0\n' >"$t/rel/termux-wayland"
(cd "$t/rel" && sha256sum panvk.deb termux-wayland termux-wayland.apk libtwl-drm.so libgbm.so.1 libtwl-udev.so libEGL_twl.so >SHA256SUMS)

run() { PATH="$t/path:$PATH" PREFIX="$t/prefix" HOME="$t/home" TWL_RELEASE_URL="$1" ${TEST_SHELL:-sh} "$root/scripts/install.sh" >"$t/out" 2>&1; }
fail() { echo "install test: $1"; cat "$t/out"; exit 1; }

run "file://$t/rel" || fail "a good release does not install"
[ -x "$t/prefix/bin/termux-wayland" ] && [ -f "$t/prefix/lib/twl/libtwl-drm.so" ] && [ ! -e "$t/home/termux-wayland.apk" ] || fail "files are missing"
grep -q "install -y .*panvk.deb" "$t/apt.log" || fail "the driver was not installed"
grep -q "install -y x11-repo" "$t/apt.log" || fail "the x11 repository was not enabled"
grep -q "^allow-external-apps = true" "$t/home/.termux/termux.properties" || fail "external apps were not allowed"
grep -q "termux-wayland.apk" "$t/out" || fail "the output does not say where the app is"

grep -q mesa "$t/apt.log" && fail "mesa was touched although the release has none"

# a release with the rebuilt mesa: installed over an older one, never over a newer one
echo 26.3.1-1 >"$t/rel/mesa.deb"
(cd "$t/rel" && sha256sum mesa.deb >>SHA256SUMS)
echo 26.3.1 >"$t/mesa-installed"
rm "$t/apt.log"
run "file://$t/rel" || fail "a release with mesa does not install"
grep -q "install -y .*mesa.deb" "$t/apt.log" || fail "mesa was not installed over Termux's"
echo 26.3.2 >"$t/mesa-installed"
rm "$t/apt.log"
run "file://$t/rel" || fail "a newer installed mesa breaks the install"
grep -q mesa.deb "$t/apt.log" && fail "a newer mesa was downgraded"

rm -rf "$t/prefix/lib" "$t/prefix/bin/termux-wayland" "$t/apt.log"
echo tampered >>"$t/rel/panvk.deb"
if run "file://$t/rel"; then fail "a wrong checksum is accepted"; fi
[ ! -e "$t/apt.log" ] && [ ! -e "$t/prefix/bin/termux-wayland" ] || fail "something was installed despite a wrong checksum"
echo "install test: ok"

#!/bin/sh
# Pack the Fedora files of a release: one archive with all packages and the setup script that installs it.
#
# Usage: bundle.sh <folder with the RPMs CI built>    (the driver, and all mesa packages; mesa/README.md)
# Result in build/release/<tag>/: panvkbase-fedora45.tar and fedora-setup.sh (scripts/guest/setup.sh).
# Add the DroidDeck zip there and write the release's SHA256SUMS over everything.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
rpms=$(cd "${1:?usage: bundle.sh <folder with the RPMs>}" && pwd)
setup=$root/scripts/guest/setup.sh
n=$(sed -n 's/^# release: *//p' "$root/driver/mesa.lock")
tag=$(sed -n 's/^release=//p' "$setup")
[ "$tag" = "driver-1.pave$n" ] || { echo "bundle.sh: setup.sh is for $tag, the driver is 1.pave$n" >&2; exit 1; }
out=$root/build/release/$tag
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
mkdir -p "$out"
cp "$rpms"/pave-mesa-vulkan-panvk-*-1.pave"$n".*.rpm "$rpms"/mesa-*.pave1.*.rpm "$t/"
cp "$setup" "$root/LICENSE" "$t/"
(cd "$t" && sha256sum ./*.rpm | sed 's|\./||' >SHA256SUMS)
# no names or times of this PC in the archive
(cd "$t" && tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='2026-01-01 UTC' --mode='u=rwX,go=rX' \
    -cf "$out/$(sed -n 's/^archive=//p' "$setup")" ./*)
cp "$setup" "$out/fedora-setup.sh"
ls -l "$out"

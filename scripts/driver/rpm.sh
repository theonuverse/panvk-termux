#!/bin/sh
# Build the driver RPM from a Mesa tree that holds the patch series (fetch.sh, apply.sh).
# The sources are the tree's index, so staged but uncommitted patches (phone-sync.sh) count too.
# Needs the spec's BuildRequires and network (meson fetches Mesa's Rust crates).
# The package and SHA256SUMS end up in build/rpm/out.
#   MESA  the patched tree (default build/mesa)
#   JOBS  compile jobs (default: one per 1.5 GB of free RAM, at most nproc)
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
mesa=${MESA:-$root/build/mesa}
top="$root/build/rpm"
lock=$(grep -v '^#' "$root/driver/mesa.lock")
release=$(sed -n 's/^# release: *//p' "$root/driver/mesa.lock")

git -C "$mesa" diff --quiet || { echo "rpm.sh: $mesa has unstaged changes" >&2; exit 1; }
ver=$(sed 's/-devel$//; s/-rc/~rc/' "$mesa/VERSION")
date=$(git -C "$mesa" log -1 --format=%cd --date=format:%Y%m%d "$lock")
short=$(git -C "$mesa" rev-parse --short=11 "$lock")
if [ -z "${JOBS:-}" ]; then
    JOBS=$(awk -v n="$(nproc)" '/^MemAvailable:/ { j = int($2 / 1572864); print (j < 1 ? 1 : (j > n ? n : j)) }' /proc/meminfo)
fi

rm -rf "$top"
mkdir -p "$top/SOURCES" "$top/out"
git -C "$mesa" archive --format=tar --prefix=mesa-pave/ "$(git -C "$mesa" write-tree)" |
    xz -T0 -1 >"$top/SOURCES/mesa-pave.tar.xz"
cp "$root/driver/README.md" "$top/SOURCES/"
{
    echo "Patches on Mesa $lock:"
    for p in "$root"/driver/patches/*.patch; do
        n=$(basename "$p")
        echo "${n%%-*} $(git mailinfo /dev/null /dev/null <"$p" | sed -n 's/^Subject: //p')"
    done
} >"$top/SOURCES/patches.txt"

rpmbuild -bb "$root/driver/rpm/pave-mesa-vulkan-panvk.spec" \
    --define "_topdir $top" \
    --define "pave_version $ver~git$date.$short" \
    --define "pave_release $release" \
    --define "_smp_build_ncpus $JOBS"

cp "$top"/RPMS/*/*.rpm "$top/out/"
(cd "$top/out" && sha256sum ./*.rpm | sed 's|\./||' >SHA256SUMS && cat SHA256SUMS)

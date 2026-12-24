#!/bin/sh
# Rebuild Fedora's `mesa` from its source package with Pave's EGL patches (mesa/), in a
# Fedora 45 container on an arm64 machine (CI: .github/workflows/mesa-rpm.yml), as root.
# Needs: dnf-command(builddep), rpm-build, network (Mesa's Meson fetches its Rust crates).
#
# Usage: mesa-rebuild.sh [--prep]
#   (nothing)  build the RPMs into $OUT (default build/mesa-rpm/out), with SHA256SUMS
#   --prep     stop once the patches are applied to the sources
# The patches (mesa/0*.patch, in order) are copies of those in driver/patches: the check
# below fails when the two drift apart (`scripts/driver/export.sh` rewrites the latter).
# The release gets `.pave1`, like KWin (scripts/guest/fedora-rebuild.sh); no debuginfo.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
top=${MESA_TOP:-$root/build/mesa-rpm/rpmbuild}
out=${OUT:-$root/build/mesa-rpm/out}
mode=${1:-build}

die() {
    echo "mesa-rebuild: $*" >&2
    exit 1
}

ls "$root"/mesa/0*.patch >/dev/null 2>&1 || die "no patch found in mesa/"
for p in "$root"/mesa/0*.patch; do
    cmp -s "$p" "$root/driver/patches/$(basename "$p")" ||
        die "$(basename "$p") differs from driver/patches/: copy it again"
done

rm -rf "$top" "$out"
mkdir -p "$top/SRPMS" "$out"
dnf download --source --enable-repo=fedora-source --enable-repo=updates-source \
    --destdir "$top/SRPMS" mesa
srpm=$(ls "$top"/SRPMS/mesa-*.src.rpm)
rpm -D "_topdir $top" -i "$srpm"

spec=$top/SPECS/mesa.spec
lines=
number=100
for p in "$root"/mesa/0*.patch; do
    cp "$p" "$top/SOURCES/"
    lines="$lines${lines:+\\n}Patch$number: $(basename "$p")"
    number=$((number + 1))
done
sed -i -e "/^Patch0:/a $lines" -e 's/^Release:.*/&.pave1/' "$spec"
[ "$(grep -c '^Patch1[0-9][0-9]:' "$spec")" = $((number - 100)) ] || die "could not add the patches to the spec"
grep -q '^Release:.*\.pave1$' "$spec" || die "could not mark the release"
grep -q '^%autosetup.*-p1' "$spec" || die "the spec no longer applies patches with %autosetup -p1"

build() {
    rpmbuild -D "_topdir $top" -D 'debug_package %{nil}' "$@" "$spec"
}

# the build dependencies first: %prep uses macros of Rust's packaging (%cargo_prep)
dnf builddep -y --define "_topdir $top" "$spec"
build -bp >"$top/prep.log" 2>&1 || {
    tail -n 30 "$top/prep.log" >&2
    die "%prep failed (a patch that does not apply, or a macro): see $top/prep.log"
}
echo "patches applied to $(basename "$srpm" .src.rpm)"
[ "$mode" != --prep ] || exit 0

# the spec asks for Rust crates only when it is built (%generate_buildrequires): rpm writes
# them into a buildreqs package, which builddep reads (rpmbuild -br exits 11 until they are in)
build -br >"$top/buildreqs.log" 2>&1 || true
for r in "$top"/SRPMS/*.buildreqs.nosrc.rpm; do
    [ ! -e "$r" ] || dnf builddep -y "$r"
done
build -bb >"$top/build.log" 2>&1 || {
    tail -n 40 "$top/build.log" >&2
    die "the build failed: see $top/build.log"
}
cp "$top"/RPMS/*/*.pave1.*.rpm "$out/"
(cd "$out" && sha256sum ./*.rpm >SHA256SUMS)
ls "$out"

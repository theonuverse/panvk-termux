#!/bin/sh
# Rebuild Fedora's KWin from its source package with Pave's patch (kwin/), inside the
# Fedora guest, as the guest user. Run it again when Fedora updates KWin.
#
# Usage: kwin-rebuild.sh [--prep | --install]
#   (nothing)  build the RPMs and say how to install them
#   --prep     stop once the patch is applied to the sources
#   --install  build, install over Fedora's KWin and exclude kwin* from updates
# The patch is taken from ../../kwin/ or from beside this script.
# Build packages are not installed by the script: it names the command and stops.
# JOBS=<n> limits the compile jobs; KWIN_TOP=<dir> moves the build tree.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
top=${KWIN_TOP:-$HOME/kwin/rpmbuild}
# once kwin* is excluded from updates, dnf only sees it with the exclusion lifted
lift='--setopt=disable_excludes=*'
mode=${1:-build}

die() {
    echo "kwin-rebuild: $*" >&2
    exit 1
}

patch=
for p in "$here"/../../kwin/0001-*.patch "$here"/0001-*.patch; do
    if [ -f "$p" ]; then
        patch=$p
        break
    fi
done
[ -n "$patch" ] || die "no patch found"

# the newest KWin of the release and its updates, not of updates-testing
rm -rf "$top/SRPMS" "$top/SPECS" "$top/SOURCES" "$top/BUILD" "$top/RPMS"
mkdir -p "$top/SRPMS"
dnf download --source --enable-repo=fedora-source --enable-repo=updates-source "$lift" \
    --destdir "$top/SRPMS" kwin
srpm=$(ls "$top"/SRPMS/kwin-*.src.rpm)
rpm -D "_topdir $top" -i "$srpm"

spec=$top/SPECS/kwin.spec
cp "$patch" "$top/SOURCES/"
sed -i -e "/^Version:/a Patch100: $(basename "$patch")" -e 's/^Release:.*/&.pave1/' "$spec"
grep -q '^Patch100:' "$spec" || die "could not add the patch to the spec"
grep -q '^Release:.*\.pave1$' "$spec" || die "could not mark the release"
grep -q '^%autosetup.*-p1' "$spec" || die "the spec no longer applies patches with %autosetup -p1"

# no link-time optimisation and no debuginfo: both cost hours and gigabytes on a phone
build() {
    nice -n 10 rpmbuild -D "_topdir $top" -D '_lto_cflags %{nil}' -D 'debug_package %{nil}' \
        -D "_smp_build_ncpus ${JOBS:-$(nproc)}" "$@" "$spec"
}

build -bp --nodeps >"$top/prep.log" 2>&1 || die "the patch does not apply: see $top/prep.log"
echo "patch applied to $(basename "$srpm" .src.rpm)"
[ "$mode" != --prep ] || exit 0

build -bp >"$top/prep.log" 2>&1 || die "build packages are missing; install them with: sudo dnf builddep $spec"
echo "building (log: $top/build.log)"
build -bb >"$top/build.log" 2>&1 || die "the build failed: see $top/build.log"

# only the packages of KWin that are installed already
files=
for name in $(rpm -qa 'kwin*' --qf '%{name}\n'); do
    f=$(ls "$top"/RPMS/*/"$name"-[0-9]*.pave1.*.rpm) || die "no new package for $name"
    files="$files $f"
done

if [ "$mode" != --install ]; then
    echo "built. Install with:"
    echo "  sudo dnf install '$lift' $files"
    exit 0
fi

# shellcheck disable=SC2086  # a list of paths without spaces
sudo dnf install -y "$lift" $files
conf=/etc/dnf/dnf.conf
if ! grep -q '^excludepkgs=.*kwin' "$conf"; then
    if grep -q '^excludepkgs=' "$conf"; then
        sudo sed -i 's/^excludepkgs=.*/&,kwin*/' "$conf"
    else
        printf '%s\n%s\n%s\n' \
            "# Pave rebuilds KWin with a dma-heap allocator (scripts/guest/kwin-rebuild.sh)." \
            "# A Fedora update would replace it: run that script instead." \
            'excludepkgs=kwin*' | sudo tee -a "$conf" >/dev/null
    fi
fi
rpm -q kwin kwin-libs

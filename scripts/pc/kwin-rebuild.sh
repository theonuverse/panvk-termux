#!/bin/sh
# Build Pave's KWin RPMs on a PC instead of the phone: the same steps
# (scripts/guest/fedora-rebuild.sh kwin) in Fedora 45 for arm64, which Docker runs on an x86_64
# PC under qemu emulation. Slow: one Qt source file took 174 s on a 16-thread PC
# (2026-12-17), so expect hours for KWin, longer than on the phone. It frees the phone.
# Not yet run from start to end.
#
# Usage: scripts/pc/kwin-rebuild.sh [--install]
#   (nothing)  build; the RPMs land in build/kwin-pc/rpmbuild/RPMS
#   --install  build, copy the RPMs into the phone's Fedora and install them there
#              (needs PW_SSH, see scripts/phone/guest.sh, and ~/kwin/pave in the guest)
# Once per boot of the PC, the emulator has to be registered:
#   docker run --rm --privileged multiarch/qemu-user-static --reset -p yes
# The first run also makes the image with KWin's build packages; `docker rmi pave-kwin-build`
# makes the next run fetch them anew, for example when Fedora updates KWin.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$root/build/kwin-pc

docker run --rm --platform linux/arm64 fedora:45 true 2>/dev/null || {
    echo "Docker can't run arm64 programs; register the emulator (see the top of this script)" >&2
    exit 1
}
if ! docker image inspect pave-kwin-build >/dev/null 2>&1; then
    docker build --platform linux/arm64 -t pave-kwin-build - <<'EOF'
FROM fedora:45
RUN dnf -y install rpm-build ccache 'dnf5-command(builddep)' 'dnf5-command(download)' \
 && cd /tmp \
 && dnf download --source --enable-repo=fedora-source --enable-repo=updates-source kwin \
 && dnf -y builddep kwin-*.src.rpm \
 && rm kwin-*.src.rpm && dnf clean packages
EOF
fi

mkdir -p "$out"
docker run --rm --platform linux/arm64 --user "$(id -u):$(id -g)" \
    -v "$root:/repo:ro" -v "$out:/work" \
    -e HOME=/work -e TOP=/work/rpmbuild -e CCACHE_DIR=/work/ccache -e "JOBS=${JOBS:-$(nproc)}" \
    pave-kwin-build bash -lc "/repo/scripts/guest/fedora-rebuild.sh kwin"

[ "${1:-}" = --install ] || exit 0
tar -C "$out/rpmbuild" -cf - RPMS | "$root/scripts/phone/guest.sh" \
    'mkdir -p ~/kwin/rpmbuild && rm -rf ~/kwin/rpmbuild/RPMS && tar -C ~/kwin/rpmbuild -xf -'
"$root/scripts/phone/guest.sh" '~/kwin/pave/scripts/guest/fedora-rebuild.sh kwin --install-built'

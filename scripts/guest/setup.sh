#!/bin/sh
# Sets up PanVKbase in a Fedora 45 guest (proot-distro): the PanVK driver, and Fedora's Mesa with our two
# EGL patches (mesa/README.md). One archive of the release has all packages.
#   curl -fsSL https://github.com/theonuverse/panvkbase/releases/download/driver-1.pave7/fedora-setup.sh | sh
#   sh setup.sh <folder>    from a folder that already holds the packages (the unpacked archive)
# PAVE_RELEASE_URL: another place to download from. Running it again only installs what has changed.
# Everything runs inside main so that a cut-off download of this script does nothing.
set -eu

release=driver-1.pave7
archive=panvkbase-fedora45.tar
# needed for Vulkan and OpenGL; the archive's other packages only replace installed ones (they must all have one version)
base=" pave-mesa-vulkan-panvk mesa-filesystem mesa-dri-drivers mesa-libEGL mesa-libGL mesa-libgbm mesa-vulkan-drivers "

main() {
  url=${PAVE_RELEASE_URL:-https://github.com/theonuverse/panvkbase/releases/download/$release}
  # shellcheck source=/dev/null
  [ -r /etc/os-release ] && [ "$(. /etc/os-release && echo "$ID $VERSION_ID")" = "fedora 45" ] ||
    die "this is not Fedora 45; enter the guest first: proot-distro login fedora"
  [ "$(uname -m)" = aarch64 ] || die "only 64-bit ARM is supported"
  sudo=
  if [ "$(id -u)" != 0 ]; then
    command -v sudo >/dev/null || die "run this as root, or install sudo"
    sudo=sudo
  fi

  if [ $# -ge 1 ]; then
    dir=$(cd "$1" && pwd) || die "no such folder: $1"
  else
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    echo "downloading $archive"
    curl -fL --progress-bar --retry 3 -o "$dir/$archive" "$url/$archive" || die "cannot download $url/$archive"
    command -v tar >/dev/null || $sudo dnf install -y tar
    tar -C "$dir" --no-same-owner -xf "$dir/$archive" || die "the archive is damaged: download again"
    rm "$dir/$archive"
  fi

  # every package must be listed and match: nothing is installed otherwise
  [ -f "$dir/SHA256SUMS" ] || die "SHA256SUMS is missing in $dir"
  for f in "$dir"/*.rpm; do
    [ -f "$f" ] || die "no packages in $dir"
    grep -q "  $(basename "$f")\$" "$dir/SHA256SUMS" || die "$(basename "$f") has no checksum in SHA256SUMS"
  done
  (cd "$dir" && sha256sum -c --quiet SHA256SUMS) || die "a checksum does not match: download again"

  new='' again=''
  for f in "$dir"/*.rpm; do
    name=$(rpm -qp --qf '%{name}' "$f")
    have=$(rpm -q --qf '%{nevra} %{sha256header}' "$name" 2>/dev/null) || have=
    case $base in *" $name "*) ;; *) [ -n "$have" ] || continue ;; esac
    file=$(rpm -qp --qf '%{nevra} %{sha256header}' "$f")
    if [ "$have" = "$file" ]; then
      continue
    elif [ "${have% *}" = "${file% *}" ]; then
      again="$again $f"   # the same version from another build
    else
      new="$new $f"
    fi
  done

  # once mesa* is excluded from updates (below), dnf sees these packages only with the exclusion lifted
  # shellcheck disable=SC2086  # lists of paths without spaces
  {
    [ -z "$new" ] || $sudo dnf install -y --setopt='disable_excludes=*' $new || die "dnf could not install the packages"
    [ -z "$again" ] || $sudo dnf reinstall -y --setopt='disable_excludes=*' $again || die "dnf could not install the packages"
  }
  [ -n "$new$again" ] || echo "everything is installed already"
  keep_mesa

  echo
  rpm -q pave-mesa-vulkan-panvk mesa-libEGL
  [ -e /dev/mali0 ] || echo "warning: there is no /dev/mali0 here; the driver needs a phone with a Mali GPU"
  echo "Done. To see the GPU: dnf install vulkan-tools, then vulkaninfo --summary"
}

# A Fedora update would replace our Mesa: keep updates away from it, like from KWin and Xwayland (fedora-rebuild.sh).
keep_mesa() {
  conf=/etc/dnf/dnf.conf
  if grep -q '^excludepkgs=.*mesa' "$conf" 2>/dev/null; then
    return 0
  elif grep -q '^excludepkgs=' "$conf" 2>/dev/null; then
    $sudo sed -i 's/^excludepkgs=.*/&,mesa*/' "$conf"
  else
    grep -q '^\[main\]' "$conf" 2>/dev/null || echo '[main]' | $sudo tee -a "$conf" >/dev/null
    printf '%s\n' "# PanVKbase's build of mesa: a Fedora update would replace it. Run its setup again for a new one." \
      'excludepkgs=mesa*' | $sudo tee -a "$conf" >/dev/null
  fi
}

die() {
  echo "setup: $*" >&2
  exit 1
}

main "$@"

#!/data/data/com.termux/files/usr/bin/sh
# Installs the Termux side of Pave from the latest release: the PanVK driver package, the pave command and the
# render-node shim. The Android app is not installed by this script: it is a file of the same release that you install yourself.
#   curl -fsSL theonuverse.github.io/panvk-termux/setup | bash
#   bash install.sh <folder>    from a folder that already holds the release files
# TWL_RELEASE_URL: another place to download from (a tag's download URL, a mirror).
# Everything runs inside main so that a cut-off download of this script does nothing.
set -eu

main() {
  url=${TWL_RELEASE_URL:-https://github.com/theonuverse/panvk-termux/releases/latest/download}
  files="panvk.deb pave libtwl-drm.so libgbm.so.1 libtwl-udev.so libEGL_twl.so"
  [ -n "${PREFIX:-}" ] && [ -d "$PREFIX/bin" ] || die "this is not Termux (PREFIX is not set)"
  [ "$(uname -m)" = aarch64 ] || die "only 64-bit ARM phones are supported"

  if [ $# -ge 1 ]; then
    dir=$(cd "$1" && pwd) || die "no such folder: $1"
  else
    command -v curl >/dev/null || die "curl is missing: pkg install curl"
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    for f in $files SHA256SUMS; do
      echo "downloading $f"
      curl -fsSL --retry 3 -o "$dir/$f" "$url/$f" || die "cannot download $url/$f"
    done
    if grep -q '  mesa.deb$' "$dir/SHA256SUMS"; then
      echo "downloading mesa.deb"
      curl -fsSL --retry 3 -o "$dir/mesa.deb" "$url/mesa.deb" || die "cannot download $url/mesa.deb"
    fi
  fi

  # mesa.deb is only in a release while Termux's own mesa leaves GTK 4 without the GPU
  if grep -q '  mesa.deb$' "$dir/SHA256SUMS" 2>/dev/null; then files="$files mesa.deb"; fi

  # every file must be listed and match: nothing is installed otherwise
  for f in $files; do
    [ -f "$dir/$f" ] || die "$f is missing"
    grep -q "  $f\$" "$dir/SHA256SUMS" || die "$f has no checksum in SHA256SUMS"
  done
  # only the files used here are checked (SHA256SUMS also lists the app, which this script does not download)
  (cd "$dir" && for f in $files; do grep "  $f\$" SHA256SUMS; done | sha256sum -c >/dev/null) || die "a checksum does not match: download again"

  # the repository of the graphical packages (xfce, xwayland, kwin ...): Termux keeps them out of the main one
  # a fresh Termux has no package lists yet
  echo "updating the package lists"
  apt update >/dev/null 2>&1 || echo "warning: apt update failed (no network?); packages may not be found"
  echo "enabling Termux's x11 repository"
  apt install -y x11-repo || echo "warning: the x11 repository was not enabled; desktop packages will not be found (try: pkg update, then run this again)"
  apt update >/dev/null 2>&1 || true
  # a fresh Termux image is older than its repository: programs built against the newer libc++ (vkmark ...) would not even start
  echo "upgrading the installed packages"
  DEBIAN_FRONTEND=noninteractive apt upgrade -y -o Dpkg::Options::=--force-confold >/dev/null 2>&1 || echo "warning: apt upgrade failed; run: pkg upgrade"

  echo "installing the PanVK driver package"
  apt install -y "$dir/panvk.deb" || die "apt could not install the driver (try: pkg update, then run this again)"

  # replace by rename: a file that is running or preloaded must not be truncated in place
  put() { cp "$1" "$2.new" && chmod "$3" "$2.new" && mv -f "$2.new" "$2"; }
  put "$dir/pave" "$PREFIX/bin/pave" 755
  # the command used to be called termux-wayland: keep that name working
  ln -sf pave "$PREFIX/bin/termux-wayland"
  mkdir -p "$PREFIX/lib/twl"
  put "$dir/libtwl-drm.so" "$PREFIX/lib/twl/libtwl-drm.so" 644
  put "$dir/libgbm.so.1" "$PREFIX/lib/twl/libgbm.so.1" 644
  put "$dir/libtwl-udev.so" "$PREFIX/lib/twl/libtwl-udev.so" 644
  put "$dir/libEGL_twl.so" "$PREFIX/lib/twl/libEGL_twl.so" 644

  case " $files " in *" mesa.deb "*) install_mesa "$dir/mesa.deb" ;; esac

  allow_external_apps

  # every Termux shell points graphical programs at Pave (Wayland socket, Vulkan driver): vkmark and friends work without `pave run`
  mkdir -p "$PREFIX/etc/profile.d"
  printf '%s\n' 'command -v pave >/dev/null 2>&1 && eval "$(pave env 2>/dev/null)"' > "$PREFIX/etc/profile.d/pave.sh"

  echo
  echo "Done. One step is left, yours: install the app (Android asks for your confirmation): $url/pave.apk"
  echo
  "$PREFIX/bin/pave" doctor || true
  for old in twl twl-run twl-xfce twl-x11; do
    [ -e "$PREFIX/bin/$old" ] && echo "note: $PREFIX/bin/$old is from an older version and no longer used; you can delete it"
  done
  echo "Next: run pave (the menu): d picks a desktop, s starts it. Any Wayland program works too: pave run <program>"
}

# Lets the app start your desktop: Termux only accepts its commands when termux.properties says so.
allow_external_apps() {
  props="${HOME:-.}/.termux/termux.properties"
  mkdir -p "$(dirname "$props")"
  if grep -q '^allow-external-apps *= *true' "$props" 2>/dev/null; then
    return 0
  fi
  # a commented or false line is replaced, else the line is added
  if grep -q '^#* *allow-external-apps' "$props" 2>/dev/null; then
    sed 's/^#* *allow-external-apps.*/allow-external-apps = true/' "$props" >"$props.new" && mv -f "$props.new" "$props"
  else
    echo "allow-external-apps = true" >>"$props"
  fi
  echo "allowed external apps in $props"
  command -v termux-reload-settings >/dev/null && termux-reload-settings || true
}

# Termux's mesa rebuilt with OpenGL ES 1, so that GTK 4 uses the GPU (scripts/build-mesa-gles1.sh). Never replaces a newer mesa.
install_mesa() {
  new=$(dpkg-deb -f "$1" Version) || die "mesa.deb is not a package"
  have=$(dpkg-query -W -f='${Version}' mesa 2>/dev/null) || have=
  if [ -n "$have" ] && ! dpkg --compare-versions "$new" gt "$have"; then
    echo "mesa $have is installed: keeping it (this release carries $new)"
    return 0
  fi
  echo "replacing Termux's mesa with $new (same sources, OpenGL ES 1 on, so GTK 4 uses the GPU; back: pkg reinstall mesa)"
  apt install -y "$1" || echo "warning: mesa was not replaced; GTK 4 programs will draw in software (try: pkg upgrade, then run this again)"
}

die() {
  echo "install: $*" >&2
  exit 1
}

main "$@"

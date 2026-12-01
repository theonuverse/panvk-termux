#!/bin/sh
# Runs INSIDE the Fedora guest: builds a Wayland-capable xfdesktop 4.20.2 (Fedora's own package is built without Wayland support, so the guest's XFCE
# desktop has no wallpaper or icons) and installs it in /usr/local/bin, which comes before /usr/bin in PATH. It installs the -devel packages it needs
# with dnf and downloads the source from archive.xfce.org, so run it yourself:
#   proot-distro login fedora --shared-tmp -- sh /path/to/build-xfdesktop-wayland.sh
set -eu
dnf -y --setopt=install_weak_deps=False install gtk3-devel libxfce4ui-devel libxfce4util-devel libxfce4windowing-devel xfconf-devel garcon-devel exo-devel Thunar-devel libnotify-devel gtk-layer-shell-devel libwnck3-devel glib2-devel cairo-devel intltool xfce4-dev-tools automake autoconf libtool
W=/data/data/com.termux/files/home/xfd-build
mkdir -p $W && cd $W
[ -f xfdesktop-4.20.2.tar.xz ] || curl -fsSL -o xfdesktop-4.20.2.tar.xz https://archive.xfce.org/src/xfce/xfdesktop/4.20/xfdesktop-4.20.2.tar.xz
rm -rf xfdesktop-4.20.2 && tar xf xfdesktop-4.20.2.tar.xz && cd xfdesktop-4.20.2
./configure --prefix=/usr/local --enable-wayland --enable-notifications 2>&1 | tail -12
make -j4 2>&1 | tail -5
make install 2>&1 | tail -3
/usr/local/bin/xfdesktop --version | head -2
echo XFDESKTOP-BUILD-DONE

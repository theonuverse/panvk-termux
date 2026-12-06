TERMUX_PKG_HOMEPAGE=https://www.freedesktop.org/wiki/Software/libinput/
TERMUX_PKG_DESCRIPTION="Library to handle input devices in Wayland compositors"
TERMUX_PKG_LICENSE="MIT"
TERMUX_PKG_MAINTAINER="@theonuverse"
TERMUX_PKG_VERSION="1.32.0"
TERMUX_PKG_SRCURL=https://gitlab.freedesktop.org/libinput/libinput/-/archive/${TERMUX_PKG_VERSION}/libinput-${TERMUX_PKG_VERSION}.tar.gz
TERMUX_PKG_SHA256=7dd6c1ca964c86eb6810ccd6639cda634e68bdca43bf3afec39e94e942fac8d4
TERMUX_PKG_DEPENDS="libevdev, libudev-zero, mtdev"
TERMUX_PKG_EXTRA_CONFIGURE_ARGS="
-Dlibwacom=false
-Ddebug-gui=false
-Dtests=false
-Ddocumentation=false
"

termux_step_pre_configure() {
	# bionic declares index/rindex in <strings.h> only
	CFLAGS+=" -include strings.h"
}

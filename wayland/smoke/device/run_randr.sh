# usage: sh run_randr.sh [wlr-randr args]   -- runs wlr-randr once; every output line goes to logcat (tag smoke, prefix "randr:")
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
env -u DISPLAY -u LD_LIBRARY_PATH wlr-randr "$@" 2>&1 | while read l; do /system/bin/log -t smoke "randr: $l"; done
/system/bin/log -t smoke "randr: end"

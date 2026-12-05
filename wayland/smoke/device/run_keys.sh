# usage: sh run_keys.sh <label>  -- a foot window that logs the first line typed into it as "<label>: got <line>"
label=$1
pkill foot 2>/dev/null; sleep 1
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u LD_LIBRARY_PATH timeout 40 foot sh -c 'IFS= read -r l && /system/bin/log -t smoke "$1: got $l"' sh "$label" >/dev/null 2>&1 ) &
/system/bin/log -t smoke "$label: started"

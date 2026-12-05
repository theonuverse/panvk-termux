# usage: [GSK_RENDERER=..] sh run_gl.sh <label> <seconds> <command...>
# Runs an OpenGL/GLES Wayland program through Zink on PanVK (driver patch 0187) for <seconds> and logs, tag smoke:
# "<label>: started", the program's FPS lines / errors, "<label>: exit <rc>" (a program that ends by itself) or "<label>: stopped".
label=$1; secs=$2; shift 2
. /data/local/tmp/driver_env.sh
pkill "$(basename "$1")" 2>/dev/null; sleep 1
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
export LIBGL_ALWAYS_SOFTWARE=1 MESA_LOADER_DRIVER_OVERRIDE=zink
(
  env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u LD_LIBRARY_PATH "$@" > $HOME/gl.log 2>&1 &
  pid=$!
  sleep $secs
  if kill -0 $pid 2>/dev/null; then
    kill $pid; sleep 2; kill -9 $pid 2>/dev/null
    /system/bin/log -t smoke "$label: stopped"
  else
    wait $pid; /system/bin/log -t smoke "$label: exit $?"
  fi
  grep -iE "FPS|error|fail|warn|zink|egl|lost" $HOME/gl.log | grep -v "not a conformant" | head -12 | cut -c1-200 | while read l; do /system/bin/log -t smoke "$label: $l"; done
  /system/bin/log -t smoke "$label: logdone"
) &
/system/bin/log -t smoke "$label: started"

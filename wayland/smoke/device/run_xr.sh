# usage: sh run_xr.sh <seconds>   -- a rootless Xwayland on :8 (the compositor's built-in X11 window manager attaches to it), then xterm (red) and xeyes in it.
# Logs (tag smoke) "xr: ..." lines: "xr: xserver socket after Ns", "xr: xterm up|gone" (when it changes), "xr: logdone".
secs=$1
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
pkill Xwayland 2>/dev/null; pkill xterm 2>/dev/null; pkill xeyes 2>/dev/null; sleep 1
rm -f $PREFIX/tmp/.X11-unix/X8 2>/dev/null
mkdir -p $PREFIX/tmp/.X11-unix
(
  env -u DISPLAY Xwayland :8 -rootless -noreset > $HOME/xwayland-rootless.log 2>&1 &
  xpid=$!
  n=0; while [ $n -lt 20 ] && [ ! -S $PREFIX/tmp/.X11-unix/X8 ]; do sleep 1; n=$((n+1)); done
  /system/bin/log -t smoke "xr: xserver socket after ${n}s"
  sleep 4   # the compositor's window manager attaches within a couple of seconds
  ( DISPLAY=:8 xterm -bg '#ff0000' -fg white -geometry 30x8+40+80 -T xr-red > $HOME/xr-xterm.log 2>&1 & )
  ( DISPLAY=:8 xeyes -geometry 160x120+300+300 > $HOME/xr-xeyes.log 2>&1 & )
  state=""; i=0
  while [ $i -lt $secs ]; do
    if pgrep -x xterm >/dev/null; then now=up; else now=gone; fi
    [ "$now" != "$state" ] && /system/bin/log -t smoke "xr: xterm $now"
    state=$now; sleep 1; i=$((i+1))
  done
  grep -iE "error|fail|shell" $HOME/xwayland-rootless.log | head -6 | cut -c1-200 | while read l; do /system/bin/log -t smoke "xr: xw: $l"; done
  pkill xterm 2>/dev/null; pkill xeyes 2>/dev/null; kill $xpid 2>/dev/null
  /system/bin/log -t smoke "xr: logdone"
) &
/system/bin/log -t smoke "xr: started"

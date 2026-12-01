# usage: [XR_CLIENT=xeyes|xterm] sh run_xr.sh <seconds> | stop   -- a rootless Xwayland on :8 (the compositor's built-in X11 window manager attaches to it), then xeyes in it.
# Logs (tag smoke) "xr: ..." lines: "xr: xserver socket after Ns", "xr: xeyes up|gone" (when it changes), "xr: logdone".
secs=$1
if [ "$1" = stop ]; then echo stop > $HOME/xr.gen; pkill Xwayland 2>/dev/null; pkill xeyes 2>/dev/null; pkill xterm 2>/dev/null; exit 0; fi
# a run token: the background loop of an older run must not kill what a newer run started
gen=$$; echo $gen > $HOME/xr.gen
mine() { [ "$(cat $HOME/xr.gen 2>/dev/null)" = "$gen" ]; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
pkill Xwayland 2>/dev/null; pkill xeyes 2>/dev/null; pkill xterm 2>/dev/null; sleep 1
rm -f $PREFIX/tmp/.X11-unix/X8 2>/dev/null
mkdir -p $PREFIX/tmp/.X11-unix
(
  env -u DISPLAY Xwayland :8 -rootless -noreset > $HOME/xwayland-rootless.log 2>&1 &
  xpid=$!
  n=0; while [ $n -lt 20 ] && [ ! -S $PREFIX/tmp/.X11-unix/X8 ]; do sleep 1; n=$((n+1)); done
  /system/bin/log -t smoke "xr: xserver socket after ${n}s"
  sleep 4   # the compositor's window manager attaches within a couple of seconds
  c=${XR_CLIENT:-xeyes}
  if [ "$c" = xterm ]; then
    ( DISPLAY=:8 xterm -geometry 40x12+40+80 -T xr-term > $HOME/xr-xterm.log 2>&1 & )
  else
    ( DISPLAY=:8 xeyes -geometry 300x300+40+80 > $HOME/xr-xeyes.log 2>&1 & )
  fi
  state=""; i=0
  while [ $i -lt $secs ] && mine; do
    if pgrep -f "${XR_CLIENT:-xeyes} -geometry" >/dev/null 2>&1; then now=up; else now=gone; fi
    if [ "$now" != "$state" ]; then
      /system/bin/log -t smoke "xr: ${XR_CLIENT:-xeyes} $now"
      [ "$now" = gone ] && ps -A -o PID,ARGS 2>/dev/null | grep -i "[t]erm" | head -4 | cut -c1-140 | while read l; do /system/bin/log -t smoke "xr: ps: $l"; done
      [ "$now" = gone ] && head -4 $HOME/xr-${XR_CLIENT:-xeyes}.log 2>/dev/null | cut -c1-160 | while read l; do /system/bin/log -t smoke "xr: client: $l"; done
    fi
    state=$now; sleep 1; i=$((i+1))
  done
  mine || exit 0
  grep -iE "error|fail|shell" $HOME/xwayland-rootless.log | head -6 | cut -c1-200 | while read l; do /system/bin/log -t smoke "xr: xw: $l"; done
  pkill xeyes 2>/dev/null; pkill xterm 2>/dev/null; kill $xpid 2>/dev/null
  /system/bin/log -t smoke "xr: logdone"
) &
/system/bin/log -t smoke "xr: started"

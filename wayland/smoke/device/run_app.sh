# usage: [CLEAN_XDG=1] [ENV=..] sh run_app.sh <label> <command...>  -- starts a Wayland client in the background with a clean environment.
# Logs "<label>: started" and, when it exits, "<label>: exit <rc>" (plus its last output lines on failure) to logcat (tag smoke).
label=$1; shift
# CLEAN_XDG=1: fresh config/cache/data directories and an in-memory GSettings backend (no dconf, no session-restore dialogs,
# no state left over from earlier runs): GTK apps must behave the same on every run
if [ -n "$CLEAN_XDG" ]; then
  d=$(mktemp -d)
  mkdir -p $d/cache $d/config $d/data
  export XDG_CACHE_HOME=$d/cache XDG_CONFIG_HOME=$d/config XDG_DATA_HOME=$d/data GSETTINGS_BACKEND=memory
fi
pkill "$(basename "$1")" 2>/dev/null; sleep 1
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
(
  env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH -u PANVK_KBASE_DRI3 "$@" > $HOME/app.log 2>&1
  rc=$?
  /system/bin/log -t smoke "$label: exit $rc"
  [ $rc -ne 0 ] && tail -n 8 $HOME/app.log | while read l; do /system/bin/log -t smoke "$label: out: $l"; done
) &
/system/bin/log -t smoke "$label: started"

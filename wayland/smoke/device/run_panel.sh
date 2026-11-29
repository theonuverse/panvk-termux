# usage: sh run_panel.sh [top|bottom] [height]   -- starts panel_client (a layer-shell bar); its output goes to logcat (tag smoke, prefix "panel:")
pkill panel_client 2>/dev/null; sleep 1
cp /data/local/tmp/panel_client $HOME/panel_client && chmod +x $HOME/panel_client || { /system/bin/log -t smoke "panel: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u LD_LIBRARY_PATH $HOME/panel_client "$@" 2>&1 | while read l; do /system/bin/log -t smoke "$l"; done ) &
/system/bin/log -t smoke "panel: started"

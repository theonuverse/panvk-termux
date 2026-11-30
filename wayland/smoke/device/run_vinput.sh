# usage: sh run_vinput.sh type <text...> | point   -- runs vinput_client once; its output goes to logcat (tag smoke, prefix "vinput:")
cp /data/local/tmp/vinput_client $HOME/vinput_client && chmod +x $HOME/vinput_client || { /system/bin/log -t smoke "vinput: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
env -u DISPLAY -u LD_LIBRARY_PATH $HOME/vinput_client "$@" 2>&1 | while read l; do /system/bin/log -t smoke "$l"; done

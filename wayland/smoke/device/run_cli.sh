# usage: sh run_cli.sh <termux-wayland arguments>  -- the command under test (pushed by run.py), output in the smoke log
c=$HOME/twl-cli
cp /data/local/tmp/termux-wayland $c && chmod 755 $c || { /system/bin/log -t smoke "cli: cp failed"; exit 1; }
$c "$@" 2>&1 | while read l; do /system/bin/log -t smoke "cli: $l"; done

# usage: sh run_cli.sh <pave arguments>  -- the command under test (pushed by run.py), output in the smoke log
c=$HOME/twl-cli
cp /data/local/tmp/pave $c && chmod 755 $c || { /system/bin/log -t smoke "cli: cp failed"; exit 1; }
$c "$@" 2>&1 | while read l; do /system/bin/log -t smoke "cli: $l"; done

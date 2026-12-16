#!/bin/sh
# Start or stop the compile helpers in the Fedora guest (scripts/guest/farm.sh) from the PC:
# one login per core 1-7, core 0 is left to the phone. The guest needs a copy of
# scripts/guest in ~/kwin/pave (see kwin/README.md).
# Usage: PW_SSH=<from the owner> scripts/phone/farm.sh start|stop
set -eu
here=$(cd "$(dirname "$0")" && pwd)
farm='~/kwin/pave/scripts/guest/farm.sh'
case ${1:-} in
start)
    "$here/guest.sh" "$farm setup"
    for cpu in 1 2 3 4 5 6 7; do
        "$here/guest.sh" -d "$farm worker $cpu $cpu >~/kwin/farm/worker.$cpu.log 2>&1"
    done
    ;;
stop) "$here/guest.sh" "$farm stop" ;;
*)
    echo "usage: $0 start|stop" >&2
    exit 1
    ;;
esac

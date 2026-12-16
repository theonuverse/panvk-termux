#!/bin/bash
# Compile in several proot sessions at once. proot traces every file access of a session
# from one thread, which is what a build in the guest waits for; each extra login has its
# own tracer, and a program on the same core as its tracer runs about 2.5 times faster.
#
#   farm.sh worker <n> <cpu>   one per login: compile what clients send, pinned to <cpu>
#   farm.sh setup              make the gcc/g++ stand-ins in $FARM/bin
#   farm.sh stop               end the workers
#   farm.sh pin <cpu> <pid>    put a process of this login, and the login's proot, on one core
# Then build with PATH=$FARM/bin:$PATH: compiles (-c) go to a free worker, everything
# else runs where it is. Without workers (no $FARM/bin) nothing changes.
set -u
FARM=${FARM:-$HOME/kwin/farm}
self=$(readlink -f "$0")

# The login's proot is an ancestor: put it on the same core as the process, whose
# children inherit that.
pin() {
    p=$PPID
    while [ "$p" -gt 1 ] && [ "$(cat /proc/$p/comm)" != proot ]; do
        p=$(awk '/^PPid/{print $2}' /proc/$p/status)
    done
    taskset -pc "$1" "$p" >/dev/null && taskset -pc "$1" "$2" >/dev/null
}

case ${1:-} in
pin)
    pin "$2" "$3"
    exit
    ;;
setup)
    mkdir -p "$FARM/bin"
    for tool in gcc g++ cc c++; do
        ln -sf "$self" "$FARM/bin/$tool"
    done
    exit 0
    ;;
stop)
    for ready in "$FARM"/ready.*; do
        [ -e "$ready" ] || continue
        # a worker that is gone leaves nobody to read the pipe
        timeout 10 sh -c "echo quit >'$FARM/req.${ready##*.}'" || rm -f "$ready"
    done
    exit 0
    ;;
worker)
    n=$2 cpu=$3
    for f in req res; do
        rm -f "$FARM/$f.$n"
        mkfifo "$FARM/$f.$n"
    done
    pin "$cpu" $$ || exit 1
    # the compilers inherit this; the phone's own work goes first
    renice -n 10 -p $$ >/dev/null
    touch "$FARM/ready.$n"
    while read -r word <"$FARM/req.$n"; do
        [ "$word" = go ] || break
        (. "$FARM/job.$n") >"$FARM/out.$n" 2>"$FARM/err.$n" </dev/null
        echo $? >"$FARM/res.$n"
    done
    rm -f "$FARM/ready.$n"
    exit 0
    ;;
esac

# from here on this runs as gcc or g++
tool=${0##*/}
# ccache looks for the compiler in PATH and must not find this script again
PATH=${PATH//"$FARM/bin:"/}
export PATH
real=/usr/lib64/ccache/$tool
[ -x "$real" ] || real=/usr/bin/$tool
compile=
for a in "$@"; do
    case $a in
    -c) compile=1 ;;
    -) exec "$real" "$@" ;;
    esac
done
[ -n "$compile" ] && ls "$FARM"/ready.* >/dev/null 2>&1 || exec "$real" "$@"
while :; do
    for ready in "$FARM"/ready.*; do
        n=${ready##*.}
        exec {lock}>"$FARM/lock.$n"
        if flock -n "$lock"; then
            {
                printf 'cd %q\n' "$PWD"
                export -p
                printf 'exec '
                printf '%q ' "$real" "$@"
                echo
            } >"$FARM/job.$n"
            echo go >"$FARM/req.$n"
            read -r rc <"$FARM/res.$n"
            cat "$FARM/out.$n"
            cat "$FARM/err.$n" >&2
            exit "$rc"
        fi
        exec {lock}>&-
    done
    sleep 0.2
done

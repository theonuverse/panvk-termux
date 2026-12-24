#!/bin/bash
# In the guest, beside every CTS run: memlog.sh <log>
# Writes down the smallest amount of free memory, and stops the newest deqp-vk below 1 GB,
# so that Android does not end Termux. End it with Ctrl-C or kill.
min=99999999
while sleep 2; do
    m=$(awk '/MemAvailable/{print $2}' /proc/meminfo)
    [ "$m" -lt $min ] && min=$m && echo "$(date +%T) $((m / 1024)) MB" >>"$1"
    [ "$m" -lt 1000000 ] || continue
    p=$(pgrep -n -x deqp-vk) && kill "$p" && echo "$(date +%T) stopped $p at $((m / 1024)) MB" >>"$1"
done

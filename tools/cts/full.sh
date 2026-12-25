#!/bin/bash
# In the guest: full.sh <name> [part ...]: the whole CTS in 16 parts, two programs at once.
# Part p is awk 'NR%16==p' of dev/lists/vkuniq (every case once). Default: all parts.
# CTS_ICD=<icd.json> as for one.sh, CTS_LIST=<file>: another list. Results in ~/cts/dev/<name>/<part>-<0|1>. Started again, it goes on
# with the first part that is not done. Cases that failed or died run once more, each on its own,
# at the end: dev/<name>/again.txt. While the file dev/<name>/PAUSE exists, the tests stand still.
cd ~/cts || exit 1
name=$1; shift
parts=${*:-0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15}
list=${CTS_LIST:-dev/lists/vkuniq}
d=dev/$name; mkdir -p "$d"; rm -f "$d/DONE"
export CTS_ICD=${CTS_ICD:-/usr/share/vulkan/icd.d/pave_panvk.aarch64.json} MESA_SHADER_CACHE_DISABLE=true
say() { echo "$(date +%T) $*" >>"$d/progress.txt"; }

# memlog.sh looks every 2 seconds. That is too slow for a case that takes 1 GB per second.
guard() {
    while sleep 0.4; do
        if [ -e "$d/PAUSE" ]; then
            say paused
            while [ -e "$d/PAUSE" ]; do pkill -STOP -x deqp-vk; sleep 2; done
            pkill -CONT -x deqp-vk; say continued
        fi
        m=$(awk '/MemAvailable/{print $2}' /proc/meminfo)
        [ "$m" -lt 1200000 ] || continue
        p=$(ps -C deqp-vk -o pid=,rss= --sort=-rss | awk 'NR==1{print $1}')
        [ -n "$p" ] && kill "$p" && say "stopped $p at $((m / 1024)) MB" && sleep 1
    done
}
./memlog.sh "$d/mem.txt" & w1=$!
guard & w2=$!
trap 'kill $w1 $w2 2>/dev/null' EXIT

for p in $parts; do
    [ -f "$d/$p.done" ] && continue
    rm -f "$d/list$p".?
    # The eight broken cases can take 4 GB (README.md)
    awk -v p="$p" -v o="$d/list$p." 'NR%16==p && !/max_remapped_attachments_with_gap_write_/{print >(o (n++ % 2))}' "$list"
    bash ./one.sh "$name/$p-0" "$d/list$p.0" >/dev/null 2>&1 & a=$!
    bash ./one.sh "$name/$p-1" "$d/list$p.1" >/dev/null 2>&1 & b=$!
    wait $a $b
    rm -f "$d/list$p".?
    # Without a summary the part was stopped, not finished
    [ -s "$d/$p-0/SUMMARY" ] && [ -s "$d/$p-1/SUMMARY" ] || { say "part $p broke off"; exit 1; }
    touch "$d/$p.done"; say "$(cat "$d/$p-0/SUMMARY")"; say "$(cat "$d/$p-1/SUMMARY")"
done

cat "$d"/*-?/fails.txt "$d"/*-?/crashes.txt 2>/dev/null | grep '^dEQP' | sort -u >"$d/bad.txt"
say "$(wc -l <"$d/bad.txt") cases once more"
: >"$d/again.txt"
head -n 400 "$d/bad.txt" | while read -r c; do
    echo "$c" >"$d/one.txt"
    bash ./one.sh "$name/again" "$d/one.txt" >/dev/null 2>&1 </dev/null
    echo "$c $(cat "$d"/again/part*.qpa | grep -aoE 'StatusCode="[A-Za-z]+' | tail -n 1 | cut -d'"' -f2)" >>"$d/again.txt"
done
say finished; touch "$d/DONE"

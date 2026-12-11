#!/data/data/com.termux/files/usr/bin/sh
# Full Vulkan CTS mustpass (vk-default) in Termux, one group file at a time, resumable.
# A crash / device loss ends only the current deqp-vk process: the case that was running is recorded
# as CRASH in out/<group>/crashes.txt and the run continues with the remaining cases of that group.
# Progress: logcat tag cts, and ~/cts/out/progress.txt. Finished groups get out/<group>/DONE.
# CTS_FRACTION=I,N runs 1/N of the cases (deqp --deqp-fraction, mandatory list always included): a quick triage run.
# Usage: sh run_all.sh [group ...]   (default: all groups of vk-default.txt)
cd "$HOME/cts"
unset LD_PRELOAD
export PANVK_KBASE_DRI3=1
# Termux's loader reads VK_DRIVER_FILES; CTS_ICD picks another ICD json (default: the installed package).
ICD="${CTS_ICD:-$PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json}"
export VK_ICD_FILENAMES="$ICD" VK_DRIVER_FILES="$ICD"
command -v termux-wake-lock >/dev/null && termux-wake-lock
if [ $# -gt 0 ]; then groups="$*"; else groups=$(sed 's|vk-default/||;s|\.txt$||' vk-default.txt); fi
P=out/progress.txt; mkdir -p out
say() { echo "$(date +%H:%M:%S) $*" >> $P; /system/bin/log -t cts "$*"; }
for g in $groups; do
  d=out/$g; [ -f $d/DONE ] && continue
  mkdir -p $d; cp vk-default/$g.txt $d/remaining.txt; n=0
  say "group $g: $(wc -l < $d/remaining.txt) cases"
  while [ -s $d/remaining.txt ]; do
    n=$((n+1))
    ./deqp-vk --deqp-archive-dir=. --deqp-vk-library-path="$PREFIX/lib/libvulkan.so.1" \
      --deqp-caselist-file=$d/remaining.txt --deqp-log-filename=$d/part$n.qpa \
      ${CTS_FRACTION:+--deqp-fraction=$CTS_FRACTION --deqp-fraction-mandatory-caselist-file=vk-fraction-mandatory-tests.txt} \
      --deqp-log-images=disable --deqp-log-shader-sources=disable --deqp-shadercache=disable \
      > $d/part$n.log 2>&1
    started=$(grep -a '^#beginTestCaseResult ' $d/part$n.qpa | sed 's/^#beginTestCaseResult //')
    nb=$(grep -ac '^#beginTestCaseResult ' $d/part$n.qpa); ne=$(grep -ac '^#endTestCaseResult' $d/part$n.qpa)
    # deqp-vk also exits "cleanly" (DONE!) after VK_ERROR_DEVICE_LOST, so only the cases that ran count.
    if [ "$nb" -gt "$ne" ]; then
      last=$(echo "$started" | tail -1)
      say "group $g: case died in part $n: $last"
      echo "$last" >> $d/crashes.txt
    fi
    if [ -z "$started" ]; then [ -z "$CTS_FRACTION" ] && echo "no progress, giving up on $g" >> $d/crashes.txt; break; fi
    # Sampled run: one pass covers the whole fraction, so only go on after a death or a device loss
    # (a new pass would otherwise draw a fresh fraction of the leftovers and walk through every case).
    if [ -n "$CTS_FRACTION" ] && [ "$nb" -eq "$ne" ] && ! grep -aq 'DEVICE_LOST' $d/part$n.qpa; then : > $d/remaining.txt; fi
    echo "$started" > $d/started.txt
    grep -vxFf $d/started.txt $d/remaining.txt > $d/remaining.new; mv $d/remaining.new $d/remaining.txt
  done
  pass=$(cat $d/part*.qpa 2>/dev/null | grep -ac 'StatusCode="Pass"')
  fail=$(cat $d/part*.qpa 2>/dev/null | grep -ac 'StatusCode="Fail"')
  ns=$(cat $d/part*.qpa 2>/dev/null | grep -ac 'StatusCode="NotSupported"')
  warn=$(cat $d/part*.qpa 2>/dev/null | grep -acE 'StatusCode="(QualityWarning|CompatibilityWarning)"')
  other=$(cat $d/part*.qpa 2>/dev/null | grep -acE 'StatusCode="(InternalError|Crash|Timeout|ResourceError)"')
  crash=$(wc -l < $d/crashes.txt 2>/dev/null || echo 0)
  echo "$g pass=$pass fail=$fail notsupported=$ns warn=$warn other=$other crashed=$crash" > $d/DONE
  say "group $g done: $(cat $d/DONE)"
done
say "ALL DONE"

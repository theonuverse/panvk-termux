#!/bin/bash
# one.sh <out dir name> <caselist file> [extra deqp args]: one deqp-vk pass on the dev driver, summary at the end.
# Resumes after a death, like run_all.sh, but keeps its results in ~/cts/dev/<name>.
cd ~/cts
name=$1 list=$2; shift 2
ICD=${CTS_ICD:-$HOME/.local/share/pave-dev/icd.json}
export VK_DRIVER_FILES=$ICD VK_ICD_FILENAMES=$ICD
d=dev/$name; rm -rf $d; mkdir -p $d; cp "$list" $d/remaining.txt; n=0
s=$(date +%s)
while [ -s $d/remaining.txt ]; do
  n=$((n+1))
  ./deqp-vk --deqp-archive-dir=. --deqp-vk-library-path=/usr/lib64/libvulkan.so.1 --deqp-watchdog=enable \
    --deqp-caselist-file=$d/remaining.txt --deqp-log-filename=$d/part$n.qpa \
    --deqp-log-images=${IMAGES:-disable} --deqp-log-shader-sources=disable --deqp-shadercache=disable "$@" > $d/part$n.log 2>&1
  grep -a '^#beginTestCaseResult ' $d/part$n.qpa | sed 's/^#beginTestCaseResult //' > $d/started.txt
  nb=$(wc -l < $d/started.txt); ne=$(grep -ac '^#endTestCaseResult' $d/part$n.qpa)
  [ "$nb" -gt "$ne" ] && tail -1 $d/started.txt >> $d/crashes.txt
  [ "$nb" -eq 0 ] && { echo "no progress" >> $d/crashes.txt; break; }
  grep -vxFf $d/started.txt $d/remaining.txt > $d/remaining.new; mv $d/remaining.new $d/remaining.txt
  [ $n -ge 30 ] && break
done
c() { cat $d/part*.qpa | grep -acE "StatusCode=\"($1)\""; }
echo "$name pass=$(c Pass) fail=$(c Fail) ns=$(c NotSupported) warn=$(c 'QualityWarning|CompatibilityWarning') other=$(c 'InternalError|Crash|Timeout|ResourceError') died=$(cat $d/crashes.txt 2>/dev/null | wc -l) left=$(wc -l < $d/remaining.txt) $(( $(date +%s) - s ))s" | tee $d/SUMMARY
cat $d/part*.qpa | awk '/^#beginTestCaseResult/{t=$2} /StatusCode="(Fail|InternalError|Crash|Timeout|ResourceError)"/{print t}' > $d/fails.txt

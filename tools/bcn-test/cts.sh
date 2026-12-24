#!/bin/sh
# Every CTS case with a BC format (vk-default/d0016.txt) on the dev driver in the guest, four parts at
# a time: what each patch of the BC emulation must pass in exact mode.
# Usage: PW_SSH=<from the owner> tools/bcn-test/cts.sh <name> [VAR=value ...]
#   e.g. cts.sh bc-exact; cts.sh bc-lowmem panvk_bcn_lowmem=true
#   FILTER=<regexp> only these cases; ICD=<file> another driver
# Results stay in ~/cts/dev/<name>.<part>; the failed cases are printed.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
n=$1
shift
"$here/../../scripts/phone/guest.sh" "
cd ~/cts || exit 1
grep -h -E '${FILTER:-.}' ${LIST:-vk-default/d0016.txt} > dev/$n.txt
rm -f dev/$n.part.*
awk '{print > \"dev/$n.part.\" (NR % 4)}' dev/$n.txt
for p in 0 1 2 3; do env $* CTS_ICD=${ICD:-\$HOME/.local/share/pave-dev/icd.json} ./one.sh $n.\$p dev/$n.part.\$p & done
wait
cat dev/$n.[0-3]/fails.txt dev/$n.[0-3]/crashes.txt 2>/dev/null | sort > dev/$n.fails
echo \"cases \$(wc -l < dev/$n.txt), failed \$(wc -l < dev/$n.fails)\"
sed 's/\\.[^.]*\$//' dev/$n.fails | sort | uniq -c | sort -rn | head -${SHOW:-25}
" 2>&1 | grep -v no-kill

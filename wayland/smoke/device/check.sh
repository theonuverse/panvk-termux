# logs which tools exist in Termux (tag smoke): "tool <name>: <path>|no"
for b in vkmark vkcube foot xfce4-terminal mousepad pkill; do
  p=$(command -v $b 2>/dev/null); /system/bin/log -t smoke "tool $b: ${p:-no}"
done
/system/bin/log -t smoke "tool done"

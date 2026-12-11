#!/data/data/com.termux/files/usr/bin/sh
# Runs the Vulkan CTS in Termux against the installed PanVK ICD. Usage: run.sh [group-or-case-pattern|mustpass]
# Layout: ~/cts/{deqp-vk,vulkan/,vk-default.txt,vk-default/}. Results: ~/cts/out/<name>/TestResults.qpa (+ summary).
set -eu
cd "$HOME/cts"
unset LD_PRELOAD
export PANVK_KBASE_DRI3=1            # driver quirk noted in docs/STATUS.md
ICD="${CTS_ICD:-$PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json}"
export VK_ICD_FILENAMES="$ICD" VK_DRIVER_FILES="$ICD"
what="${1:-info}"
mkdir -p out/"$what"
case "$what" in
  mustpass) args="--deqp-caselist-file=vk-default.txt"; ;;
  *)        args="--deqp-case=dEQP-VK.$what.*" ;;
esac
exec ./deqp-vk --deqp-archive-dir=. --deqp-vk-library-path="$PREFIX/lib/libvulkan.so.1" --deqp-log-images=disable --deqp-log-shader-sources=disable \
  --deqp-log-filename=out/"$what"/TestResults.qpa --deqp-shadercache=disable $args

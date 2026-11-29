# usage: sh run_shim.sh   -- runs shimtest (fake render node + dma-heap libgbm) in a clean environment; lines go to logcat (tag smoke, prefix "shim:")
d=$HOME/twl-shim
rm -rf $d; mkdir -p $d
for f in libgbm.so.1 libtwl-drm.so shimtest; do
  cp /data/local/tmp/$f $d/$f || { /system/bin/log -t smoke "shim: cp $f failed"; /system/bin/log -t smoke "shim: done"; exit 1; }
done
chmod +x $d/shimtest $d/libtwl-drm.so $d/libgbm.so.1
ln -sf libgbm.so.1 $d/libgbm.so
cd $d
out=$(env -u LD_LIBRARY_PATH -u LD_PRELOAD TWL_DRM_FORCE=1 LD_PRELOAD=$d/libtwl-drm.so LD_LIBRARY_PATH=$d ./shimtest 2>&1)
echo "$out" | while read l; do /system/bin/log -t smoke "shim: $l"; done
/system/bin/log -t smoke "shim: done"

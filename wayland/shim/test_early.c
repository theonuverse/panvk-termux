// Regression test: a library that is initialised BEFORE the preloaded shim and calls fopen/opendir/readdir/closedir in its constructor
// (libselinux in dbus-daemon does) used to crash the process, because the shim's own constructor had not resolved the real functions yet.
// Usage: cc -shared -fPIC -o liblate.so test_early.c -DLATE  &&  cc -o early test_early.c -L. -llate -Wl,-rpath,.   then run with LD_PRELOAD=libtwl-drm.so
#include <dirent.h>
#include <stdio.h>
#ifdef LATE
__attribute__((constructor)) static void late_init(void) {
    FILE *f = fopen("/proc/self/stat", "r");
    if (f) fclose(f);
    DIR *d = opendir("/proc/self");
    if (d) { (void)readdir(d); closedir(d); }
}
int late_loaded(void) { return 1; }
#else
extern int late_loaded(void);
int main(void) { puts(late_loaded() ? "early-ok" : "no"); return 0; }
#endif

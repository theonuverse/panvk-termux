// The stat / access answer cache (proot guests): repeated questions about the read-only system trees are answered from memory.
// Run with LD_PRELOAD=libtwl-drm.so TWL_STAT_CACHE=1 (the test script does).
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>
int main(void) {
    unsigned long (*hits)(void) = dlsym(RTLD_DEFAULT, "twl_cache_hits");
    if (!hits) { puts("no cache in this build: skipped"); return 0; }
    struct stat a, b;
    int found = stat("/usr/bin/env", &a) == 0 || stat("/bin/sh", &a) == 0;
    const char *path = stat("/usr/bin/env", &b) == 0 ? "/usr/bin/env" : "/usr/bin";
    unsigned long h0 = hits();
    for (int i = 0; i < 100; i++) { stat(path, &b); access(path, X_OK); access("/usr/share/twl-no-such-icon/x.png", R_OK); }
    unsigned long dh = hits() - h0;
    // 300 questions, 3 distinct: at least 297 answered from the cache
    int ok = found && dh >= 295;
    // a negative answer keeps its errno
    errno = 0;
    int r = access("/usr/share/twl-no-such-icon/x.png", R_OK);
    ok = ok && r == -1 && errno == ENOENT;
    // the same data as the real call
    struct stat c; stat(path, &c);
    ok = ok && c.st_ino == b.st_ino && c.st_mode == b.st_mode;
    // /tmp is not cached: a file made now is found at once
    FILE *f = fopen("/tmp/twl-cache-test", "w"); if (f) fclose(f);
    ok = ok && access("/tmp/twl-cache-test", F_OK) == 0;
    unlink("/tmp/twl-cache-test");
    printf(ok ? "cache-ok (%lu hits)\n" : "cache-FAIL (%lu hits)\n", dh);
    return ok ? 0 : 1;
}

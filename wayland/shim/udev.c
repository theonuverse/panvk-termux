// LD_PRELOAD stub for programs that watch udev (KWin's GPU manager): on Android a netlink socket for device events cannot be opened, so
// udev_monitor_new_from_netlink fails and the program dereferences the null monitor.  When the real call fails this answers with a monitor that
// never reports an event: a descriptor that stays quiet, an empty receive.  Real monitors are passed through untouched.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdlib.h>
#include <unistd.h>

#define EXPORT __attribute__((visibility("default")))
struct fake_monitor { int rd, wr; };
static struct fake_monitor fake = { -1, -1 };

static void *next(const char *name) { return dlsym(RTLD_NEXT, name); }
static int is_fake(const void *m) { return m == (const void *)&fake; }

EXPORT void *udev_monitor_new_from_netlink(void *udev, const char *name) {
    void *(*real)(void *, const char *) = next("udev_monitor_new_from_netlink");
    void *m = real ? real(udev, name) : NULL;
    if (m) return m;
    if (fake.rd < 0) {
        int p[2];
        if (pipe2(p, O_CLOEXEC | O_NONBLOCK) < 0) return NULL;
        fake.rd = p[0];
        fake.wr = p[1];
    }
    return &fake;
}
EXPORT int udev_monitor_get_fd(void *m) {
    if (is_fake(m)) return fake.rd;
    int (*real)(void *) = next("udev_monitor_get_fd");
    return real(m);
}
EXPORT int udev_monitor_enable_receiving(void *m) {
    if (is_fake(m)) return 0;
    int (*real)(void *) = next("udev_monitor_enable_receiving");
    return real(m);
}
EXPORT int udev_monitor_filter_add_match_subsystem_devtype(void *m, const char *sub, const char *type) {
    if (is_fake(m)) return 0;
    int (*real)(void *, const char *, const char *) = next("udev_monitor_filter_add_match_subsystem_devtype");
    return real(m, sub, type);
}
EXPORT int udev_monitor_filter_update(void *m) {
    if (is_fake(m)) return 0;
    int (*real)(void *) = next("udev_monitor_filter_update");
    return real(m);
}
EXPORT void *udev_monitor_receive_device(void *m) {
    if (is_fake(m)) return NULL;
    void *(*real)(void *) = next("udev_monitor_receive_device");
    return real(m);
}
EXPORT void *udev_monitor_unref(void *m) {
    if (is_fake(m)) return NULL;
    void *(*real)(void *) = next("udev_monitor_unref");
    return real(m);
}

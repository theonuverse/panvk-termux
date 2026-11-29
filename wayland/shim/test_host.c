// Host test of the parts of libtwl-drm.so that need no dma-heap: the fake render node as libdrm sees it.
//   LD_PRELOAD=libtwl-drm.so TWL_DRM_FORCE=1 ./shimhost active      (also: TWL_DRM_APPS=shimhost)
//   LD_PRELOAD=libtwl-drm.so ./shimhost inactive                    (also: TWL_DRM=0 with TWL_DRM_FORCE=1)
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

static int fails;
#define CHECK(c) do { if (!(c)) { printf("FAIL %s:%d  %s\n", __FILE__, __LINE__, #c); fails++; } } while (0)

struct drm_version_t { int major, minor, patchlevel; size_t name_len; char *name; size_t date_len; char *date; size_t desc_len; char *desc; };
struct drm_get_cap_t { unsigned long long capability, value; };
#define IOCTL_VERSION 0xC0406400u
#define IOCTL_GET_CAP 0xC010640Cu

// the node as our fake: DRM_IOCTL_VERSION says "mali" (no real driver in the world answers that way on a PC)
static int node_is_fake(void) {
    int fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (fd < 0) return 0;
    char name[32] = "";
    struct drm_version_t v = {.name_len = sizeof name - 1, .name = name};
    int r = ioctl(fd, IOCTL_VERSION, &v);
    close(fd);
    return r == 0 && strcmp(name, "mali") == 0;
}

int main(int argc, char **argv) {
    int want = argc > 1 && strcmp(argv[1], "active") == 0;
    CHECK(node_is_fake() == want);
    if (!want) { printf(fails ? "%d FAILED\n" : "all ok\n", fails); return fails != 0; }

    int listed = 0;
    DIR *d = opendir("/dev/dri");
    CHECK(d != NULL);
    for (struct dirent *e; d && (e = readdir(d));) listed += !strcmp(e->d_name, "renderD128");
    if (d) closedir(d);
    CHECK(listed >= 1);
    d = opendir("/dev/dri/");
    int again = 0;
    for (struct dirent *e; d && (e = readdir(d));) again += !strcmp(e->d_name, "renderD128");
    if (d) closedir(d);
    CHECK(again == listed); // a second stream sees it too, and each stream lists it once (the real node may add its own)

    struct stat st;
    CHECK(stat("/dev/dri/renderD128", &st) == 0 && S_ISCHR(st.st_mode) && major(st.st_rdev) == 226 && minor(st.st_rdev) == 128);
    CHECK(stat("/sys/dev/char/226:128/device/drm", &st) == 0 && S_ISDIR(st.st_mode));
    CHECK(access("/dev/dri/renderD128", R_OK | W_OK) == 0);
    char link[128] = "";
    ssize_t n = readlink("/sys/dev/char/226:128/device/subsystem", link, sizeof link - 1);
    CHECK(n > 0 && strstr(link, "bus/platform"));
    FILE *f = fopen("/sys/dev/char/226:128/device/uevent", "r");
    CHECK(f != NULL);
    char line[256];
    int driver = 0, compat = 0;
    while (f && fgets(line, sizeof line, f)) { driver |= !strncmp(line, "DRIVER=mali", 11); compat |= !strncmp(line, "OF_COMPATIBLE_0=", 16); }
    if (f) fclose(f);
    CHECK(driver && compat);
    CHECK(fopen("/sys/dev/char/226:128/device/uevent", "w") == NULL);

    int fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    CHECK(fd >= 0 && fstat(fd, &st) == 0 && S_ISCHR(st.st_mode) && major(st.st_rdev) == 226);
    struct drm_get_cap_t cap = {.capability = 5};
    CHECK(ioctl(fd, IOCTL_GET_CAP, &cap) == 0 && cap.value == 1); // DRM_CAP_PRIME
    cap.capability = 1; // DRM_CAP_DUMB_BUFFER: not supported
    CHECK(ioctl(fd, IOCTL_GET_CAP, &cap) == 0 && cap.value == 0);
    CHECK(ioctl(fd, 0x6400 + 0x1234, NULL) == -1 && errno == ENOTTY);
    close(fd);
    // the number is reused by a real file: it must not look like the node
    int real = open("/dev/null", O_RDONLY);
    CHECK(real == fd && fstat(real, &st) == 0 && major(st.st_rdev) == 1 && minor(st.st_rdev) == 3);
    close(real);

    // other files are untouched
    CHECK(stat("/etc/passwd", &st) == 0 && S_ISREG(st.st_mode));
    CHECK(open("/definitely/not/here", O_RDONLY) == -1 && errno == ENOENT);
    printf(fails ? "%d FAILED\n" : "all ok\n", fails);
    return fails != 0;
}

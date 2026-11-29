// Run on the phone:  TWL_DRM_FORCE=1 LD_PRELOAD=$PREFIX/lib/termux-wayland/libtwl-drm.so LD_LIBRARY_PATH=$PREFIX/lib/termux-wayland ./shimtest
#define _GNU_SOURCE
#include <dirent.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

struct gbm_device; struct gbm_bo;
struct gbm_device *gbm_create_device(int fd);
void gbm_device_destroy(struct gbm_device *);
struct gbm_bo *gbm_bo_create(struct gbm_device *, uint32_t w, uint32_t h, uint32_t format, uint32_t flags);
struct gbm_bo *gbm_bo_create_with_modifiers(struct gbm_device *, uint32_t, uint32_t, uint32_t, const uint64_t *, unsigned);
struct gbm_bo *gbm_bo_import(struct gbm_device *, uint32_t type, void *buffer, uint32_t flags);
void gbm_bo_destroy(struct gbm_bo *);
uint32_t gbm_bo_get_stride(struct gbm_bo *);
int gbm_bo_get_fd(struct gbm_bo *);
void *gbm_bo_map(struct gbm_bo *, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t *, void **);
void gbm_bo_unmap(struct gbm_bo *, void *);
struct import_fd { int fd; uint32_t width, height, stride, format; };

static int fails;
#define CHECK(c) do { if (!(c)) { printf("FAIL %s:%d  %s\n", __FILE__, __LINE__, #c); fails++; } } while (0)

int main(void) {
    // fake render node as libdrm sees it
    DIR *d = opendir("/dev/dri");
    int found = 0;
    for (struct dirent *e; d && (e = readdir(d));) found |= !strcmp(e->d_name, "renderD128");
    if (d) closedir(d);
    CHECK(found);
    struct stat st;
    CHECK(stat("/dev/dri/renderD128", &st) == 0 && S_ISCHR(st.st_mode) && major(st.st_rdev) == 226 && minor(st.st_rdev) == 128);
    char link[64] = "";
    ssize_t n = readlink("/sys/dev/char/226:128/device/subsystem", link, sizeof link - 1);
    CHECK(n > 0 && strstr(link, "platform"));
    FILE *f = fopen("/sys/dev/char/226:128/device/uevent", "r");
    char line[256] = "";
    int compat = 0;
    while (f && fgets(line, sizeof line, f)) compat |= !strncmp(line, "OF_COMPATIBLE_0=", 16);
    CHECK(compat);
    if (f) fclose(f);

    int fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    CHECK(fd >= 0);
    CHECK(fstat(fd, &st) == 0 && major(st.st_rdev) == 226);
    close(fd);
    CHECK(open("/dev/null", O_RDONLY) >= 0); // a real fd reusing the number must not look fake
    int real = open("/dev/null", O_RDONLY);
    CHECK(fstat(real, &st) == 0 && major(st.st_rdev) == 1);
    close(real);

    // GBM: allocate, map, write, import through a dup'd fd, reject what we cannot do
    struct gbm_device *dev = gbm_create_device(-1);
    struct gbm_bo *bo = gbm_bo_create(dev, 100, 50, 0x34324241 /* AB24 */, 0);
    CHECK(bo != NULL);
    uint32_t stride = bo ? gbm_bo_get_stride(bo) : 0;
    CHECK(stride >= 400 && stride % 64 == 0);
    uint32_t mstride;
    void *md;
    char *p = bo ? gbm_bo_map(bo, 0, 0, 100, 50, 3, &mstride, &md) : NULL;
    CHECK(p != NULL && mstride == stride);
    if (p) { p[0] = 42; p[stride * 49 + 399] = 7; gbm_bo_unmap(bo, md); }
    struct import_fd imp = {bo ? gbm_bo_get_fd(bo) : -1, 100, 50, stride, 0x34324241};
    struct gbm_bo *bo2 = gbm_bo_import(dev, 0x5503, &imp, 0);
    CHECK(bo2 != NULL);
    char *q = bo2 ? gbm_bo_map(bo2, 0, 0, 100, 50, 1, &mstride, &md) : NULL;
    CHECK(q && q[0] == 42 && q[stride * 49 + 399] == 7);
    if (q) gbm_bo_unmap(bo2, md);
    struct import_fd big = {imp.fd, 100, 5000, stride, 0x34324241}; // bigger than the dma-buf
    CHECK(gbm_bo_import(dev, 0x5503, &big, 0) == NULL);
    uint64_t afbc = 0x0800000000000001ULL;
    CHECK(gbm_bo_create_with_modifiers(dev, 64, 64, 0x34324241, &afbc, 1) == NULL);
    CHECK(gbm_bo_create(dev, 0xffffffffu, 0xffffffffu, 0x34324241, 0) == NULL);
    if (bo2) gbm_bo_destroy(bo2);
    if (bo) gbm_bo_destroy(bo);
    if (imp.fd >= 0) close(imp.fd);
    gbm_device_destroy(dev);
    printf(fails ? "%d FAILED\n" : "all ok\n", fails);
    return fails != 0;
}

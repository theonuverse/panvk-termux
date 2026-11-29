// libgbm replacement for Termux:Wayland.  The phone has no DRM render node, so Mesa's GBM (which needs one) cannot run.
// Buffers come from /dev/dma_heap/system as LINEAR dma-bufs: exactly what the compositor imports without a copy and
// what PanVK/Zink import into EGL/Vulkan.  Implements the subset Chromium and Firefox use (no gbm_surface).
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>
#include <linux/dma-buf.h>
#include <linux/dma-heap.h>

#define EXPORT __attribute__((visibility("default")))
#define fourcc(a, b, c, d) ((uint32_t)(a) | ((uint32_t)(b) << 8) | ((uint32_t)(c) << 16) | ((uint32_t)(d) << 24))
#define MOD_LINEAR 0ULL
#define MOD_INVALID 0x00ffffffffffffffULL
#define IMPORT_FD 0x5503
#define IMPORT_FD_MODIFIER 0x5504

struct gbm_device {
    int fd;
};
struct gbm_bo {
    struct gbm_device *dev;
    uint32_t w, h, format, stride;
    uint64_t modifier;
    int fd;
    size_t size;
    void *user_data;
    void (*destroy)(struct gbm_bo *, void *);
};
struct map_data {
    void *base;
    size_t len;
    int fd;
    uint32_t flags;
};
union gbm_bo_handle {
    void *ptr;
    int32_t s32;
    uint32_t u32;
    int64_t s64;
    uint64_t u64;
};
struct gbm_import_fd_data {
    int fd;
    uint32_t width, height, stride, format;
};
struct gbm_import_fd_modifier_data {
    uint32_t width, height, format, num_fds;
    int fds[4];
    int strides[4];
    int offsets[4];
    uint64_t modifier;
};
struct gbm_format_name_desc {
    char name[5];
};

static int bpp_of(uint32_t f) {
    switch (f) {
    case fourcc('A', 'R', '2', '4'): case fourcc('X', 'R', '2', '4'): case fourcc('A', 'B', '2', '4'): case fourcc('X', 'B', '2', '4'):
    case fourcc('A', 'R', '3', '0'): case fourcc('X', 'R', '3', '0'): case fourcc('A', 'B', '3', '0'): case fourcc('X', 'B', '3', '0'):
        return 32;
    case fourcc('R', 'G', '1', '6'): case fourcc('G', 'R', '8', '8'): case fourcc('B', 'G', '1', '6'):
        return 16;
    case fourcc('A', 'B', '4', '8'): case fourcc('X', 'B', '4', '8'): case fourcc('A', 'R', '4', '8'): case fourcc('X', 'R', '4', '8'):
    case fourcc('A', 'B', '1', '6'): case fourcc('X', 'B', '1', '6'):
        return 64;
    case fourcc('R', '8', ' ', ' '):
        return 8;
    default:
        return 0;
    }
}

static int heap_fd = -1;
static pthread_mutex_t heap_lock = PTHREAD_MUTEX_INITIALIZER;

static int alloc_dmabuf(size_t len) {
    pthread_mutex_lock(&heap_lock);
    // heap nodes are 0444; the alloc ioctl works on a read-only fd
    if (heap_fd < 0) heap_fd = open("/dev/dma_heap/system", O_RDONLY | O_CLOEXEC);
    pthread_mutex_unlock(&heap_lock);
    if (heap_fd < 0) return -1;
    struct dma_heap_allocation_data a = {.len = len, .fd_flags = O_RDWR | O_CLOEXEC};
    if (ioctl(heap_fd, DMA_HEAP_IOCTL_ALLOC, &a) < 0) return -1;
    return (int)a.fd;
}

EXPORT struct gbm_device *gbm_create_device(int fd) {
    struct gbm_device *d = calloc(1, sizeof *d);
    if (d) d->fd = fd;
    return d;
}
EXPORT void gbm_device_destroy(struct gbm_device *d) { free(d); }
EXPORT int gbm_device_get_fd(struct gbm_device *d) { return d->fd; }
EXPORT const char *gbm_device_get_backend_name(struct gbm_device *d) { (void)d; return "termux-wayland"; }
EXPORT int gbm_device_is_format_supported(struct gbm_device *d, uint32_t format, uint32_t flags) {
    (void)d; (void)flags;
    return bpp_of(format) != 0;
}
EXPORT int gbm_device_get_format_modifier_plane_count(struct gbm_device *d, uint32_t format, uint64_t modifier) {
    (void)d;
    return (bpp_of(format) && modifier == MOD_LINEAR) ? 1 : -1;
}

static void dbg(const char *what, uint32_t w, uint32_t h, uint32_t format, unsigned n, const uint64_t *mods, int err) {
    if (!getenv("TWL_DRM_DEBUG")) return;
    dprintf(2, "twl-gbm: %s %ux%u fmt=%.4s mods=%u first=%llx err=%d\n", what, w, h, (const char *)&format, n, n ? (unsigned long long)mods[0] : 0ULL, err);
}
static struct gbm_bo *bo_create(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t format, const uint64_t *mods, unsigned n) {
    int bpp = bpp_of(format);
    int ok = (n == 0);
    for (unsigned i = 0; i < n; i++) ok |= (mods[i] == MOD_LINEAR || mods[i] == MOD_INVALID);
    if (!bpp || !ok || !w || !h) {
        dbg("create rejected", w, h, format, n, mods, EINVAL);
        errno = EINVAL; // AFBC and friends are not allocated here
        return NULL;
    }
    struct gbm_bo *bo = calloc(1, sizeof *bo);
    if (!bo) return NULL;
    bo->dev = d; bo->w = w; bo->h = h; bo->format = format; bo->modifier = MOD_LINEAR;
    uint64_t stride = (((uint64_t)w * (bpp / 8)) + 63) & ~63ULL; // Mali wants 64-byte aligned rows
    uint64_t size = (stride * h + 4095) & ~4095ULL;
    if (stride > UINT32_MAX || size > (1ULL << 30)) { // 1 GiB: far above any window, guards against wrap-around
        free(bo);
        errno = EINVAL;
        return NULL;
    }
    bo->stride = (uint32_t)stride;
    bo->size = (size_t)size;
    bo->fd = alloc_dmabuf(bo->size);
    if (bo->fd < 0) {
        dbg("dma-heap alloc failed", w, h, format, n, mods, errno);
        free(bo);
        errno = ENOMEM;
        return NULL;
    }
    return bo;
}
EXPORT struct gbm_bo *gbm_bo_create(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t format, uint32_t flags) {
    (void)flags;
    return bo_create(d, w, h, format, NULL, 0);
}
EXPORT struct gbm_bo *gbm_bo_create_with_modifiers(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t format, const uint64_t *m, unsigned n) {
    return bo_create(d, w, h, format, m, n);
}
EXPORT struct gbm_bo *gbm_bo_create_with_modifiers2(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t format, const uint64_t *m, unsigned n, uint32_t flags) {
    (void)flags;
    return bo_create(d, w, h, format, m, n);
}

EXPORT struct gbm_bo *gbm_bo_import(struct gbm_device *d, uint32_t type, void *buffer, uint32_t flags) {
    (void)flags;
    struct gbm_bo *bo = calloc(1, sizeof *bo);
    if (!bo) return NULL;
    bo->dev = d;
    if (type == IMPORT_FD) {
        struct gbm_import_fd_data *i = buffer;
        bo->w = i->width; bo->h = i->height; bo->stride = i->stride; bo->format = i->format;
        bo->modifier = MOD_LINEAR;
        bo->fd = fcntl(i->fd, F_DUPFD_CLOEXEC, 3);
    } else if (type == IMPORT_FD_MODIFIER) {
        struct gbm_import_fd_modifier_data *i = buffer;
        if (i->num_fds != 1 || i->offsets[0] != 0 || (i->modifier != MOD_LINEAR && i->modifier != MOD_INVALID)) {
            free(bo);
            errno = EINVAL;
            return NULL;
        }
        bo->w = i->width; bo->h = i->height; bo->stride = i->strides[0]; bo->format = i->format;
        bo->modifier = MOD_LINEAR;
        bo->fd = fcntl(i->fds[0], F_DUPFD_CLOEXEC, 3);
    } else {
        free(bo);
        errno = EINVAL;
        return NULL;
    }
    if (bo->fd < 0) {
        free(bo);
        return NULL;
    }
    bo->size = (size_t)bo->stride * bo->h;
    off_t real = lseek(bo->fd, 0, SEEK_END); // dma-bufs report their size; a smaller one would SIGBUS on map
    if (real >= 0 && (size_t)real < bo->size) {
        close(bo->fd);
        free(bo);
        errno = EINVAL;
        return NULL;
    }
    return bo;
}

EXPORT void gbm_bo_destroy(struct gbm_bo *bo) {
    if (!bo) return;
    if (bo->destroy) bo->destroy(bo, bo->user_data);
    close(bo->fd);
    free(bo);
}
EXPORT uint32_t gbm_bo_get_width(struct gbm_bo *bo) { return bo->w; }
EXPORT uint32_t gbm_bo_get_height(struct gbm_bo *bo) { return bo->h; }
EXPORT uint32_t gbm_bo_get_stride(struct gbm_bo *bo) { return bo->stride; }
EXPORT uint32_t gbm_bo_get_stride_for_plane(struct gbm_bo *bo, int p) { return p == 0 ? bo->stride : 0; }
EXPORT uint32_t gbm_bo_get_format(struct gbm_bo *bo) { return bo->format; }
EXPORT uint32_t gbm_bo_get_bpp(struct gbm_bo *bo) { return bpp_of(bo->format); }
EXPORT uint32_t gbm_bo_get_offset(struct gbm_bo *bo, int p) { (void)bo; (void)p; return 0; }
EXPORT uint64_t gbm_bo_get_modifier(struct gbm_bo *bo) { return bo->modifier; }
EXPORT int gbm_bo_get_plane_count(struct gbm_bo *bo) { (void)bo; return 1; }
EXPORT struct gbm_device *gbm_bo_get_device(struct gbm_bo *bo) { return bo->dev; }
EXPORT int gbm_bo_get_fd(struct gbm_bo *bo) { return fcntl(bo->fd, F_DUPFD_CLOEXEC, 3); }
EXPORT int gbm_bo_get_fd_for_plane(struct gbm_bo *bo, int p) { return p == 0 ? fcntl(bo->fd, F_DUPFD_CLOEXEC, 3) : -1; }
// There are no GEM handles; the dma-buf fd number stands in (stable for the bo's lifetime).
EXPORT union gbm_bo_handle gbm_bo_get_handle(struct gbm_bo *bo) { union gbm_bo_handle h = {.u64 = 0}; h.s32 = bo->fd; return h; }
EXPORT union gbm_bo_handle gbm_bo_get_handle_for_plane(struct gbm_bo *bo, int p) {
    union gbm_bo_handle h = {.s64 = -1};
    if (p == 0) h.s32 = bo->fd;
    return h;
}
EXPORT void gbm_bo_set_user_data(struct gbm_bo *bo, void *data, void (*destroy)(struct gbm_bo *, void *)) {
    bo->user_data = data;
    bo->destroy = destroy;
}
EXPORT void *gbm_bo_get_user_data(struct gbm_bo *bo) { return bo->user_data; }

static void sync_fd(int fd, uint64_t flags) {
    struct dma_buf_sync s = {.flags = flags};
    ioctl(fd, DMA_BUF_IOCTL_SYNC, &s);
}
EXPORT void *gbm_bo_map(struct gbm_bo *bo, uint32_t x, uint32_t y, uint32_t w, uint32_t h, uint32_t flags, uint32_t *stride, void **map_data) {
    (void)w; (void)h;
    int prot = PROT_READ | ((flags & 2) ? PROT_WRITE : 0); // GBM_BO_TRANSFER_WRITE = 2
    void *base = mmap(NULL, bo->size, prot | PROT_WRITE, MAP_SHARED, bo->fd, 0);
    if (base == MAP_FAILED) return NULL;
    struct map_data *m = malloc(sizeof *m);
    m->base = base; m->len = bo->size; m->fd = bo->fd; m->flags = flags;
    sync_fd(bo->fd, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ | ((flags & 2) ? DMA_BUF_SYNC_WRITE : 0));
    *map_data = m;
    *stride = bo->stride;
    return (char *)base + (size_t)y * bo->stride + (size_t)x * (bpp_of(bo->format) / 8);
}
EXPORT void gbm_bo_unmap(struct gbm_bo *bo, void *map_data) {
    struct map_data *m = map_data;
    if (!m) return;
    sync_fd(bo->fd, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ | ((m->flags & 2) ? DMA_BUF_SYNC_WRITE : 0));
    munmap(m->base, m->len);
    free(m);
}
EXPORT int gbm_bo_write(struct gbm_bo *bo, const void *buf, size_t count) {
    if (count > bo->size) return -1;
    void *base = mmap(NULL, bo->size, PROT_READ | PROT_WRITE, MAP_SHARED, bo->fd, 0);
    if (base == MAP_FAILED) return -1;
    sync_fd(bo->fd, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE);
    memcpy(base, buf, count);
    sync_fd(bo->fd, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE);
    munmap(base, bo->size);
    return 0;
}

// window-system surfaces are not supported: callers fall back to plain buffer objects
EXPORT void *gbm_surface_create(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t f, uint32_t fl) { (void)d; (void)w; (void)h; (void)f; (void)fl; errno = ENOSYS; return NULL; }
EXPORT void *gbm_surface_create_with_modifiers(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t f, const uint64_t *m, unsigned n) { (void)d; (void)w; (void)h; (void)f; (void)m; (void)n; errno = ENOSYS; return NULL; }
EXPORT void *gbm_surface_create_with_modifiers2(struct gbm_device *d, uint32_t w, uint32_t h, uint32_t f, const uint64_t *m, unsigned n, uint32_t fl) { (void)d; (void)w; (void)h; (void)f; (void)m; (void)n; (void)fl; errno = ENOSYS; return NULL; }
EXPORT void gbm_surface_destroy(void *s) { (void)s; }
EXPORT int gbm_surface_has_free_buffers(void *s) { (void)s; return 0; }
EXPORT struct gbm_bo *gbm_surface_lock_front_buffer(void *s) { (void)s; return NULL; }
EXPORT void gbm_surface_release_buffer(void *s, struct gbm_bo *b) { (void)s; (void)b; }

EXPORT const char *gbm_format_get_name(uint32_t format, struct gbm_format_name_desc *desc) {
    for (int i = 0; i < 4; i++) desc->name[i] = (char)((format >> (8 * i)) & 0xff);
    desc->name[4] = 0;
    return desc->name;
}

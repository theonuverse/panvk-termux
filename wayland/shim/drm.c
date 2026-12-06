// LD_PRELOAD shim: a fake DRM render node /dev/dri/renderD128 (226:128) for programs that refuse zero-copy dma-buf paths
// without one (Chromium, Electron, Firefox, Xwayland's glamor ...).  Their libdrm (often statically linked, so it cannot be
// interposed) enumerates devices with plain libc calls, so we answer exactly those: opendir/readdir on /dev/dri, stat,
// readlink and fopen of the sysfs files, open of the node.  The node itself is /dev/null: the replacement libgbm never
// talks to it.  The compositor announces the same device (226:128) in its linux-dmabuf feedback.
//
// Which processes see the node: LD_PRELOAD is inherited by everything a browser starts, so the shim only acts inside programs
// that need it: an executable name that looks like a Chromium/Firefox/Electron based program (list below, extend it with
// TWL_DRM_APPS=name1:name2), or any program when TWL_DRM_FORCE=1; TWL_DRM=0 turns it off everywhere.
// Built for bionic (Termux) and, for the host tests, glibc; see scripts/build-shim.sh and wayland/shim/README.md.
#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

#define EXPORT __attribute__((visibility("default")))
#define NODE "/dev/dri/renderD128"
#define SYS "/sys/dev/char/226:128/device"
#define MAXFD 4096
static int active; // set once in init(): is this process a browser?

static const char uevent[] =
    "DRIVER=mali\nOF_NAME=mali\nOF_FULLNAME=/soc/mali\nOF_COMPATIBLE_0=arm,mali-valhall-csf\nOF_COMPATIBLE_N=1\n"
    "MODALIAS=of:NmaliT(null)Carm,mali-valhall-csf\n";

static unsigned char fake_fd[MAXFD / 8];
// atomic: browser threads open and close fds concurrently, a lost clear would make a real file look like the fake node
static void mark(int fd) { if (fd >= 0 && fd < MAXFD) __atomic_fetch_or(&fake_fd[fd / 8], 1 << (fd % 8), __ATOMIC_RELAXED); }
static void unmark(int fd) { if (fd >= 0 && fd < MAXFD) __atomic_fetch_and(&fake_fd[fd / 8], ~(1 << (fd % 8)), __ATOMIC_RELAXED); }
static int is_fake_fd(int fd) { return fd >= 0 && fd < MAXFD && (__atomic_load_n(&fake_fd[fd / 8], __ATOMIC_RELAXED) >> (fd % 8)) & 1; }

// dlsym inside a hook can run before malloc/the linker are ready (it hung every process at startup), so the plain
// system calls below use raw syscalls and the few library-level functions are resolved once in a constructor.
#include <sys/syscall.h>
static FILE *(*real_fopen)(const char *, const char *);
static DIR *(*real_opendir)(const char *);
static struct dirent *(*real_readdir)(DIR *);
static int (*real_closedir)(DIR *);
// A library that is initialised before this one (libselinux, a dependency of dbus-daemon, reads /proc/mounts in its constructor) can call the hooked
// functions before init() has resolved the real ones: the pointers are then still NULL. Every hook resolves its function on first use instead.
static void *lazy(void **slot, const char *name) {
    if (!*slot) *slot = dlsym(RTLD_NEXT, name);
    return *slot;
}
#define REAL_FOPEN ((FILE *(*)(const char *, const char *))lazy((void **)&real_fopen, "fopen"))
#define REAL_OPENDIR ((DIR *(*)(const char *))lazy((void **)&real_opendir, "opendir"))
#define REAL_READDIR ((struct dirent *(*)(DIR *))lazy((void **)&real_readdir, "readdir"))
#define REAL_CLOSEDIR ((int (*)(DIR *))lazy((void **)&real_closedir, "closedir"))
// substrings of an executable name that mark a Chromium / Firefox / Electron based program
static const char *const NAME_PARTS[] = {"chrom", "firefox", "plugin-container", "electron", "brave", "vivaldi", "opera", "msedge", "vesktop", NULL};
// exact names of Electron apps (their executable carries the app's name)
static const char *const NAMES[] = {"code", "code-oss", "codium", "discord", "slack", "obsidian", "element-desktop", "signal-desktop", "teams-for-linux", "spotify", "notion-app", "figma-linux", "postman", "insomnia", NULL};
static int in_list(const char *list, const char *base) { // "a:b:c"
    size_t n = strlen(base);
    for (const char *p = list; p && *p;) {
        const char *e = strchr(p, ':');
        size_t l = e ? (size_t)(e - p) : strlen(p);
        if (l == n && strncmp(p, base, n) == 0) return 1;
        p = e ? e + 1 : p + l;
    }
    return 0;
}
static int app_needs_node(void) {
    char exe[256];
    ssize_t n = syscall(SYS_readlinkat, AT_FDCWD, "/proc/self/exe", exe, sizeof exe - 1);
    if (n <= 0) return 0;
    exe[n] = 0;
    const char *base = strrchr(exe, '/');
    base = base ? base + 1 : exe;
    for (int i = 0; NAME_PARTS[i]; i++) if (strstr(base, NAME_PARTS[i])) return 1;
    for (int i = 0; NAMES[i]; i++) if (strcmp(base, NAMES[i]) == 0) return 1;
    return in_list(getenv("TWL_DRM_APPS"), base);
}
__attribute__((constructor)) static void init(void) {
    const char *off = getenv("TWL_DRM");
    active = !(off && off[0] == '0') && (getenv("TWL_DRM_FORCE") != NULL || app_needs_node());
    real_fopen = dlsym(RTLD_NEXT, "fopen");
    real_opendir = dlsym(RTLD_NEXT, "opendir");
    real_readdir = dlsym(RTLD_NEXT, "readdir");
    real_closedir = dlsym(RTLD_NEXT, "closedir");
    if (getenv("TWL_DRM_DEBUG")) {
        char exe[256] = "?";
        ssize_t n = readlink("/proc/self/exe", exe, sizeof exe - 1);
        if (n > 0) exe[n] = 0;
        dprintf(2, "twl-drm: loaded in %s, render node %s\n", exe, active ? "faked" : "not faked");
    }
}

static int is_node(const char *p) { return active && p && strcmp(p, NODE) == 0; }
static int debug(void);

static void fake_stat(struct stat *st) {
    if (debug()) dprintf(2, "twl-drm: fake stat\n");
    memset(st, 0, sizeof *st);
    st->st_mode = S_IFCHR | 0666;
    st->st_rdev = makedev(226, 128);
    st->st_nlink = 1;
}

// ---- /proc/cpuinfo: Android's has no marketing name (about dialogs show "Mt6993"). With TWL_CPU_NAME set, the file a program reads names the SoC
// ("MediaTek Dimensity 9500"): `model name` after every processor line and `Hardware`, the rest unchanged. Works for every program that runs
// with the preload, GPU shim active or not.
static int cpuinfo_fd(void) {
    const char *name = getenv("TWL_CPU_NAME");
    if (!name || !*name) return -1;
    int rfd = (int)syscall(SYS_openat, AT_FDCWD, "/proc/cpuinfo", O_RDONLY, 0);
    if (rfd < 0) return -1;
    const size_t cap = 1 << 16;
    char *in = malloc(cap);
    if (!in) { syscall(SYS_close, rfd); return -1; }
    ssize_t n = 0, r;
    while (n < (ssize_t)cap - 1 && (r = read(rfd, in + n, cap - 1 - n)) > 0) n += r;
    syscall(SYS_close, rfd);
    in[n > 0 ? n : 0] = 0;
    int mfd = (int)syscall(SYS_memfd_create, "cpuinfo", 0);
    if (mfd < 0) { free(in); return -1; }
    char line[512];
    for (char *p = in; *p;) {
        char *e = strchr(p, '\n');
        size_t len = e ? (size_t)(e - p) : strlen(p);
        if (len >= sizeof line - 1) len = sizeof line - 2;
        memcpy(line, p, len);
        line[len] = 0;
        p += len + (e ? 1 : 0);
        if (strncmp(line, "Hardware", 8) == 0 || strncmp(line, "model name", 10) == 0) continue;   // replaced below
        dprintf(mfd, "%s\n", line);
        if (strncmp(line, "processor", 9) == 0) dprintf(mfd, "model name\t: %s\n", name);
    }
    dprintf(mfd, "Hardware\t: %s\n", name);
    free(in);
    lseek(mfd, 0, SEEK_SET);
    return mfd;
}
static int is_cpuinfo(const char *p) { return p && strcmp(p, "/proc/cpuinfo") == 0; }

// ---- OpenGL's renderer string: with TWL_GL_RENDERER set, glGetString(GL_RENDERER) reports it ("Mali G1 Ultra MC12 (zink Vulkan 1.4, Mesa PanVK-KBase-Mali)")
// instead of Mesa's own wording. Only programs that call glGetString through the dynamic linker see it (not those that look the function up in a handle).
EXPORT const unsigned char *glGetString(unsigned int name) {
    static const unsigned char *(*real)(unsigned int);
    if (!real) real = dlsym(RTLD_NEXT, "glGetString");
    const char *over = getenv("TWL_GL_RENDERER");
    if (name == 0x1F01 && over && *over) return (const unsigned char *)over;   // GL_RENDERER
    return real ? real(name) : NULL;
}

// ---- open: the node is /dev/null
static int trace_path(const char *p) { return p && (strncmp(p, "/dev/dri", 8) == 0 || strncmp(p, "/sys/dev/char", 13) == 0 || strncmp(p, "/sys/class/drm", 14) == 0 || strncmp(p, "/dev/dma_heap", 13) == 0); }
static int do_openat(int dfd, const char *p, int flags, mode_t mode) {
    if (debug() && trace_path(p)) dprintf(2, "twl-drm: open %s\n", p);
    if (is_cpuinfo(p)) {
        int f = cpuinfo_fd();
        if (f >= 0) return f;
    }
    if (is_node(p)) {
        int fd = (int)syscall(SYS_openat, AT_FDCWD, "/dev/null", flags, mode);
        mark(fd);
        return fd;
    }
    return (int)syscall(SYS_openat, dfd, p, flags, mode);
}
EXPORT int open(const char *p, int flags, ...) {
    mode_t m = 0;
    if (flags & (O_CREAT | O_TMPFILE)) { va_list a; va_start(a, flags); m = va_arg(a, mode_t); va_end(a); }
    return do_openat(AT_FDCWD, p, flags, m);
}
EXPORT int open64(const char *p, int flags, ...) {
    mode_t m = 0;
    if (flags & (O_CREAT | O_TMPFILE)) { va_list a; va_start(a, flags); m = va_arg(a, mode_t); va_end(a); }
    return do_openat(AT_FDCWD, p, flags, m);
}
EXPORT int __open_2(const char *p, int flags) { return do_openat(AT_FDCWD, p, flags, 0); }
EXPORT int openat(int dfd, const char *p, int flags, ...) {
    mode_t m = 0;
    if (flags & (O_CREAT | O_TMPFILE)) { va_list a; va_start(a, flags); m = va_arg(a, mode_t); va_end(a); }
    return do_openat(dfd, p, flags, m);
}
EXPORT int openat64(int dfd, const char *p, int flags, ...) {
    mode_t m = 0;
    if (flags & (O_CREAT | O_TMPFILE)) { va_list a; va_start(a, flags); m = va_arg(a, mode_t); va_end(a); }
    return openat(dfd, p, flags, m);
}
EXPORT int __openat_2(int dfd, const char *p, int flags) { return do_openat(dfd, p, flags, 0); }
EXPORT int close(int fd) {
    unmark(fd);
    return (int)syscall(SYS_close, fd);
}

// ---- stat family
EXPORT int fstatat(int dfd, const char *p, struct stat *st, int flags) {
    if (debug() && trace_path(p)) dprintf(2, "twl-drm: stat %s\n", p);
    if (is_node(p)) { fake_stat(st); return 0; }
    if (active && p && (strcmp(p, SYS "/drm") == 0 || strcmp(p, SYS) == 0)) { // libdrm's drmNodeIsDRM() looks for <device>/drm
        memset(st, 0, sizeof *st);
        st->st_mode = S_IFDIR | 0755;
        st->st_nlink = 2;
        return 0;
    }
    if (p && !*p && (flags & AT_EMPTY_PATH)) {
        if (is_fake_fd(dfd)) { fake_stat(st); return 0; }
    }
    return (int)syscall(SYS_newfstatat, dfd, p, st, flags);
}
EXPORT int stat(const char *p, struct stat *st) { return fstatat(AT_FDCWD, p, st, 0); }
EXPORT int lstat(const char *p, struct stat *st) { return fstatat(AT_FDCWD, p, st, AT_SYMLINK_NOFOLLOW); }
#ifdef __GLIBC__
// the *64 names glibc programs built with _FILE_OFFSET_BITS=64 call (the same functions on 64-bit systems)
EXPORT int fstatat64(int dfd, const char *p, struct stat64 *st, int flags) { return fstatat(dfd, p, (struct stat *)st, flags); }
EXPORT int stat64(const char *p, struct stat64 *st) { return fstatat(AT_FDCWD, p, (struct stat *)st, 0); }
EXPORT int lstat64(const char *p, struct stat64 *st) { return fstatat(AT_FDCWD, p, (struct stat *)st, AT_SYMLINK_NOFOLLOW); }
#endif
EXPORT int fstat(int fd, struct stat *st) {
    if (is_fake_fd(fd)) { fake_stat(st); return 0; }
    return (int)syscall(SYS_fstat, fd, st);
}
#ifdef __GLIBC__
EXPORT int fstat64(int fd, struct stat64 *st) { return fstat(fd, (struct stat *)st); }
#endif
EXPORT int faccessat(int dfd, const char *p, int mode, int flags) {
    (void)flags;
    if (is_node(p)) return 0;
    return (int)syscall(SYS_faccessat, dfd, p, mode);
}
EXPORT int access(const char *p, int mode) { return faccessat(AT_FDCWD, p, mode, 0); }

// ---- sysfs: the device is a platform device
static int debug(void) {
    static int d = -1;
    if (d < 0) d = getenv("TWL_DRM_DEBUG") != NULL;
    return d;
}
EXPORT ssize_t readlink(const char *p, char *buf, size_t n) {
    if (debug() && p && strncmp(p, "/sys/dev/char", 13) == 0) dprintf(2, "twl-drm: readlink %s\n", p);
    if (active && p && strcmp(p, SYS "/subsystem") == 0) {
        const char *t = "../../../../bus/platform";
        size_t l = strlen(t) < n ? strlen(t) : n;
        memcpy(buf, t, l);
        return (ssize_t)l;
    }
    return syscall(SYS_readlinkat, AT_FDCWD, p, buf, n);
}
EXPORT ssize_t __readlink_chk(const char *p, char *buf, size_t n, size_t bufsize) {
    (void)bufsize;
    return readlink(p, buf, n);
}
EXPORT ssize_t readlinkat(int dfd, const char *p, char *buf, size_t n) {
    if (p && p[0] == '/') return readlink(p, buf, n);
    return syscall(SYS_readlinkat, dfd, p, buf, n);
}
EXPORT ssize_t __readlinkat_chk(int dfd, const char *p, char *buf, size_t n, size_t bufsize) {
    (void)bufsize;
    return readlinkat(dfd, p, buf, n);
}
static FILE *fake_uevent(const char *mode) {
    if (mode[0] != 'r') return NULL;
    return fmemopen((void *)uevent, sizeof uevent - 1, "r");
}
EXPORT FILE *fopen(const char *p, const char *mode) {
    if (is_cpuinfo(p) && mode && mode[0] == 'r') {
        int f = cpuinfo_fd();
        if (f >= 0) return fdopen(f, "r");
    }
    if (debug() && p && strncmp(p, "/sys/dev/char", 13) == 0) dprintf(2, "twl-drm: fopen %s\n", p);
    if (active && p && strcmp(p, SYS "/uevent") == 0) return fake_uevent(mode);
    return REAL_FOPEN(p, mode);
}
EXPORT FILE *fopen64(const char *p, const char *mode) { return fopen(p, mode); }

// ---- /dev/dri listing: add renderD128 once per directory stream
#define MAXDIR 64
static pthread_mutex_t dir_lock = PTHREAD_MUTEX_INITIALIZER;
static DIR *dirs[MAXDIR];
static char injected[MAXDIR];
static char stand_in[MAXDIR]; // /dev/dri does not exist here: a directory stream of "/" stands in, without its entries
static int dir_slot(DIR *d) {
    int r = -1;
    pthread_mutex_lock(&dir_lock);
    for (int i = 0; i < MAXDIR; i++) if (dirs[i] == d) { r = i; break; }
    pthread_mutex_unlock(&dir_lock);
    return r;
}

EXPORT DIR *opendir(const char *p) {
    int is_dri = active && p && (strcmp(p, "/dev/dri") == 0 || strcmp(p, "/dev/dri/") == 0);
    DIR *d = REAL_OPENDIR(p);
    int missing = 0;
    if (!d && is_dri) { d = REAL_OPENDIR("/"); missing = 1; }
    if (debug() && p && strncmp(p, "/dev/dri", 8) == 0) dprintf(2, "twl-drm: opendir %s -> %p%s\n", p, (void *)d, missing ? " (stand-in)" : "");
    if (is_dri && d) {
        pthread_mutex_lock(&dir_lock);
        for (int i = 0; i < MAXDIR; i++) if (!dirs[i]) { dirs[i] = d; injected[i] = 0; stand_in[i] = (char)missing; break; }
        pthread_mutex_unlock(&dir_lock);
    }
    return d;
}
EXPORT struct dirent *readdir(DIR *d) {
    int s = dir_slot(d);
    if (s < 0) return REAL_READDIR(d);
    struct dirent *e = stand_in[s] ? NULL : REAL_READDIR(d);
    if (e) return e;
    if (injected[s]) return NULL;
    injected[s] = 1;
    if (debug()) dprintf(2, "twl-drm: injecting renderD128\n");
    static struct dirent fake;
    memset(&fake, 0, sizeof fake);
    fake.d_type = DT_CHR;
    strcpy(fake.d_name, "renderD128");
    return &fake;
}
EXPORT struct dirent64 *readdir64(DIR *d) { return (struct dirent64 *)readdir(d); }
EXPORT int closedir(DIR *d) {
    int s = dir_slot(d);
    if (s >= 0) {
        pthread_mutex_lock(&dir_lock);
        dirs[s] = NULL;
        pthread_mutex_unlock(&dir_lock);
    }
    return REAL_CLOSEDIR(d);
}

// ---- the few DRM ioctls callers make on the node (drmGetVersion, drmGetCap)
struct drm_version_t {
    int major, minor, patchlevel;
    size_t name_len; char *name;
    size_t date_len; char *date;
    size_t desc_len; char *desc;
};
struct drm_get_cap_t { unsigned long long capability, value; };
#define IOCTL_VERSION 0xC0406400u   // DRM_IOWR(0x00, struct drm_version)
#define IOCTL_GET_CAP 0xC010640Cu   // DRM_IOWR(0x0c, struct drm_get_cap)

#ifdef __BIONIC__
typedef int ioctl_req_t;
#else
typedef unsigned long ioctl_req_t; // glibc
#endif
static int drm_ioctl(int fd, unsigned long req, void *arg);
EXPORT int ioctl(int fd, ioctl_req_t req, ...) {
    va_list a;
    va_start(a, req);
    void *arg = va_arg(a, void *);
    va_end(a);
    if (is_fake_fd(fd)) return drm_ioctl(fd, (unsigned long)(unsigned)req, arg);
    return (int)syscall(SYS_ioctl, fd, req, arg);
}

// ---- ioctls on the fake node: what a compositor that renders through it (KWin) asks libdrm for.  The node is /dev/null, so these answer in
// software: the driver name, a few capabilities, and PRIME handles (a "GEM handle" is an index into a table of dma-buf fds).
// Everything else fails with ENOTTY as before. TWL_DRM_DEBUG=1 prints every request number.
#include <linux/ioctl.h>
#include <sys/syscall.h>
#define DRM_NR_VERSION 0x00
#define DRM_NR_GEM_CLOSE 0x09
#define DRM_NR_GET_CAP 0x0c
#define DRM_NR_SET_CLIENT_CAP 0x0d
#define DRM_NR_PRIME_HANDLE_TO_FD 0x2d
#define DRM_NR_PRIME_FD_TO_HANDLE 0x2e
#define MAXHANDLE 4096
static int handles[MAXHANDLE];   // fd + 1, 0 = free
static pthread_mutex_t handles_lock = PTHREAD_MUTEX_INITIALIZER;

struct drm_version_s { int major, minor, patch; size_t name_len; char *name; size_t date_len; char *date; size_t desc_len; char *desc; };
struct drm_get_cap_s { uint64_t capability, value; };
struct drm_gem_close_s { uint32_t handle, pad; };
struct drm_prime_handle_s { uint32_t handle, flags; int32_t fd; };

static void put_string(char *dst, size_t *len, const char *s) {
    size_t n = strlen(s);
    if (dst && *len) memcpy(dst, s, n < *len ? n : *len);
    *len = n;
}

static int drm_ioctl(int fd, unsigned long req, void *arg) {
    (void)fd;
    if (_IOC_TYPE(req) != 'd') { errno = ENOTTY; return -1; }
    unsigned nr = _IOC_NR(req);
    if (debug()) dprintf(2, "twl-drm: ioctl nr 0x%x\n", nr);
    switch (nr) {
    case DRM_NR_VERSION: {
        struct drm_version_s *v = arg;
        v->major = 1; v->minor = 0; v->patch = 0;
        put_string(v->name, &v->name_len, "mali");
        put_string(v->date, &v->date_len, "20240101");
        put_string(v->desc, &v->desc_len, "Mali kbase (Pave render node)");
        return 0;
    }
    case DRM_NR_GET_CAP: {
        struct drm_get_cap_s *c = arg;
        switch (c->capability) {
        case 0x5: c->value = getenv("TWL_DRM_PRIME_BOTH") ? 3 : 1; break;   // DRM_CAP_PRIME: import (1), export (2); a renderer such as KWin needs both
        case 0x6: c->value = 1; break;      // DRM_CAP_TIMESTAMP_MONOTONIC
        case 0x10: c->value = 1; break;     // DRM_CAP_ADDFB2_MODIFIERS
        default: c->value = 0;              // no dumb buffers, no syncobj (so no timeline), nothing else
        }
        return 0;
    }
    case DRM_NR_SET_CLIENT_CAP:
        return 0;
    case DRM_NR_PRIME_FD_TO_HANDLE: {
        struct drm_prime_handle_s *p = arg;
        int dup_fd = (int)syscall(SYS_fcntl, p->fd, F_DUPFD_CLOEXEC, 3);
        if (dup_fd < 0) return -1;
        pthread_mutex_lock(&handles_lock);
        for (int i = 0; i < MAXHANDLE; i++) {
            if (!handles[i]) { handles[i] = dup_fd + 1; p->handle = (uint32_t)i + 1; pthread_mutex_unlock(&handles_lock); return 0; }
        }
        pthread_mutex_unlock(&handles_lock);
        syscall(SYS_close, dup_fd);
        errno = ENOMEM;
        return -1;
    }
    case DRM_NR_PRIME_HANDLE_TO_FD: {
        struct drm_prime_handle_s *p = arg;
        int src = -1;
        pthread_mutex_lock(&handles_lock);
        if (p->handle >= 1 && p->handle <= MAXHANDLE) src = handles[p->handle - 1] - 1;
        pthread_mutex_unlock(&handles_lock);
        if (src < 0) { errno = ENOENT; return -1; }
        int f = (int)syscall(SYS_fcntl, src, F_DUPFD_CLOEXEC, 3);
        if (f < 0) return -1;
        p->fd = f;
        return 0;
    }
    case DRM_NR_GEM_CLOSE: {
        struct drm_gem_close_s *g = arg;
        pthread_mutex_lock(&handles_lock);
        if (g->handle >= 1 && g->handle <= MAXHANDLE && handles[g->handle - 1]) {
            syscall(SYS_close, handles[g->handle - 1] - 1);
            handles[g->handle - 1] = 0;
        }
        pthread_mutex_unlock(&handles_lock);
        return 0;
    }
    default:
        errno = ENOTTY;
        return -1;
    }
}

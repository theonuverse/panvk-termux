// LD_PRELOAD shim: a fake DRM render node /dev/dri/renderD128 (226:128) for programs that refuse zero-copy dma-buf paths
// without one (Chromium, Electron, Firefox, Xwayland's glamor ...).  Their libdrm (often statically linked, so it cannot be
// interposed) enumerates devices with plain libc calls, so we answer exactly those: opendir/readdir on /dev/dri, stat,
// readlink and fopen of the sysfs files, open of the node.  The node itself is /dev/null: the replacement libgbm never
// talks to it.  The compositor announces the same device (226:128) in its linux-dmabuf feedback.
//
// Which processes see the node: LD_PRELOAD is inherited by everything a browser starts, so the shim only acts inside programs
// that need it: an executable name that looks like a Chromium/Firefox/Electron based program (list below, extend it with
// TWL_DRM_APPS=name1:name2), or any program when TWL_DRM_FORCE=1; TWL_DRM=0 turns it off everywhere.
// Builds for bionic (Termux) and glibc (proot-distro guests); see scripts/build-shim.sh and wayland/shim/README.md.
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
static void sc_init(void);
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
    sc_init();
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
static int trace_paths(void) {
    static int t = -1;
    if (t < 0) t = getenv("TWL_TRACE_PATHS") != NULL;
    return t;
}
#include <time.h>
static void tp(const char *what, const char *p) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    dprintf(2, "twl-path %ld.%06ld %d %s %s\n", (long)ts.tv_sec % 100000, ts.tv_nsec / 1000, (int)getpid(), what, p ? p : "(null)");
}
static int trace_path(const char *p) { return p && (strncmp(p, "/dev/dri", 8) == 0 || strncmp(p, "/sys/dev/char", 13) == 0 || strncmp(p, "/sys/class/drm", 14) == 0 || strncmp(p, "/dev/dma_heap", 13) == 0); }
static int do_openat(int dfd, const char *p, int flags, mode_t mode) {
    if (trace_paths()) tp("open", p);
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
// ---- an answer cache for stat / access of the read-only system trees, for proot guests
// proot traps every path system call and translates the path (~40x slower than native, one single tracer thread for the whole guest). A desktop
// asks the same questions all the time: KDE's icon loader probes hundreds of files per click, glibc stats /etc/localtime on every time
// formatting. The answers (found / not found, and the stat data) about /usr, /etc and /lib* do not change while the session runs, so they are
// remembered for 30 s per process. Only active under a tracer (proot) or with TWL_STAT_CACHE=1; TWL_STAT_CACHE=0 turns it off.
#ifndef __BIONIC__
#include <time.h>
#define SC_N 4096
#define SC_TTL 30
struct sc_ent { uint32_t h; int kind; int rc; int err; time_t t; struct stat st; char path[192]; };
static struct sc_ent sc_tab[SC_N];
static pthread_mutex_t sc_lock[16] = { [0 ... 15] = PTHREAD_MUTEX_INITIALIZER };
static int sc_on;
static unsigned long sc_hits, sc_misses;
EXPORT unsigned long twl_cache_hits(void) { return sc_hits; }
EXPORT unsigned long twl_cache_misses(void) { return sc_misses; }
static int sc_cacheable(const char *p) {
    if (!sc_on || !p || p[0] != '/' || strlen(p) >= sizeof(((struct sc_ent *)0)->path)) return 0;
    return strncmp(p, "/usr/", 5) == 0 || strncmp(p, "/etc/", 5) == 0 || strncmp(p, "/lib/", 5) == 0 || strncmp(p, "/lib64/", 7) == 0 || strncmp(p, "/opt/", 5) == 0;
}
static uint32_t sc_hash(const char *p, int kind) {
    uint32_t h = 2166136261u ^ (uint32_t)kind;
    for (; *p; p++) h = (h ^ (unsigned char)*p) * 16777619u;
    return h;
}
// returns 1 and fills rc / errno / st on a hit
static int sc_get(const char *p, int kind, int *rc, struct stat *st) {
    uint32_t h = sc_hash(p, kind);
    struct sc_ent *e = &sc_tab[h % SC_N];
    pthread_mutex_t *l = &sc_lock[h & 15];
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC_COARSE, &now);
    int hit = 0;
    pthread_mutex_lock(l);
    if (e->h == h && e->kind == kind && now.tv_sec - e->t < SC_TTL && strcmp(e->path, p) == 0) {
        *rc = e->rc;
        if (e->rc == 0 && st) *st = e->st;
        if (e->rc != 0) errno = e->err;
        hit = 1;
    }
    pthread_mutex_unlock(l);
    __atomic_fetch_add(hit ? &sc_hits : &sc_misses, 1, __ATOMIC_RELAXED);
    return hit;
}
static void sc_put(const char *p, int kind, int rc, int err, const struct stat *st) {
    if (rc != 0 && err != ENOENT && err != ENOTDIR) return; // only definite answers
    uint32_t h = sc_hash(p, kind);
    struct sc_ent *e = &sc_tab[h % SC_N];
    pthread_mutex_t *l = &sc_lock[h & 15];
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC_COARSE, &now);
    pthread_mutex_lock(l);
    e->h = h; e->kind = kind; e->rc = rc; e->err = err; e->t = now.tv_sec;
    if (rc == 0 && st) e->st = *st;
    strcpy(e->path, p);
    pthread_mutex_unlock(l);
}
static void sc_init(void) {
    const char *v = getenv("TWL_STAT_CACHE");
    if (v) { sc_on = v[0] == '1'; return; }
    // under a tracer (proot) the cache pays; natively the system calls are cheap
    FILE *f = fopen("/proc/self/status", "r");
    if (!f) return;
    char line[128];
    while (fgets(line, sizeof line, f)) if (strncmp(line, "TracerPid:", 10) == 0) { const char *q = line + 10; while (*q == ' ' || *q == '\t') q++; sc_on = (*q >= '1' && *q <= '9'); break; }
    fclose(f);
}
#else
#define sc_cacheable(p) 0
#define sc_get(p, k, r, s) 0
#define sc_put(p, k, r, e, s) ((void)0)
static void sc_init(void) {}
#endif

EXPORT int fstatat(int dfd, const char *p, struct stat *st, int flags) {
    if (trace_paths() && p && *p) tp("stat", p);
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
        // stat of an open file: proot (proot-distro guests) traps every path syscall, newfstatat included, and graphics code asks for it all the
        // time (glibc >= 2.33 even makes fstat() one); the plain fstat syscall has no path and is not trapped
        if (dfd >= 0) return (int)syscall(SYS_fstat, dfd, st);
    }
    if ((flags & ~AT_SYMLINK_NOFOLLOW) == 0 && sc_cacheable(p)) {
        int kind = (flags & AT_SYMLINK_NOFOLLOW) ? 1 : 0, rc;
        if (sc_get(p, kind, &rc, st)) return rc;
        rc = (int)syscall(SYS_newfstatat, dfd, p, st, flags);
        sc_put(p, kind, rc, errno, st);
        return rc;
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
    if (trace_paths()) tp("access", p);
    if (is_node(p)) return 0;
    if (sc_cacheable(p)) {
        int rc;
        if (sc_get(p, 2 + mode, &rc, NULL)) return rc;
        rc = (int)syscall(SYS_faccessat, dfd, p, mode);
        sc_put(p, 2 + mode, rc, errno, NULL);
        return rc;
    }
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

// ---- EGL on the GBM platform (KWin's nested Wayland backend, wlroots, ...)
// They open the render node, make a GBM device and ask EGL for a display "on" it. Mesa only accepts its own GBM device there; ours (gbm.c) is a
// dma-heap based stand-in and EGL would fail with EGL_NOT_INITIALIZED. For our device the request is answered with Mesa's surfaceless platform
// instead: zink on PanVK, contexts without a window surface, dma-bufs in and out, which is everything such a compositor does with the display.
#define TWL_EGL_PLATFORM_GBM 0x31D7
#define TWL_EGL_PLATFORM_SURFACELESS 0x31DD
static int is_our_gbm(void *dev) {
    typedef const char *(*name_fn)(void *);
    name_fn f = (name_fn)dlsym(RTLD_DEFAULT, "gbm_device_get_backend_name");
    return dev && f && strcmp(f(dev), "termux-wayland") == 0;
}
// libglvnd (Fedora, Debian, ...) exports eglGetPlatformDisplay but not the EXT one: the real functions come from the real eglGetProcAddress
static void (*(*real_gpa)(const char *))(void);
static void *egl_lib_handle(void) {
    static void *h;
    if (!h) h = dlopen("libEGL.so.1", RTLD_LAZY | RTLD_NOLOAD);
    return h;
}
static void *real_proc(const char *name) {
    if (!real_gpa) real_gpa = (void (*(*)(const char *))(void))dlsym(RTLD_NEXT, "eglGetProcAddress");
    if (!real_gpa && egl_lib_handle()) real_gpa = (void (*(*)(const char *))(void))dlsym(egl_lib_handle(), "eglGetProcAddress");
    void *f = real_gpa ? (void *)real_gpa(name) : NULL;
    if (!f) f = dlsym(RTLD_NEXT, name);
    return f;
}
EXPORT void *eglGetPlatformDisplayEXT(unsigned platform, void *native, const int *attribs) {
    static void *(*real)(unsigned, void *, const int *);
    if (!real) real = (void *(*)(unsigned, void *, const int *))real_proc("eglGetPlatformDisplayEXT");
    if (debug()) dprintf(2, "twl-drm: eglGetPlatformDisplayEXT(0x%x, %p)%s\n", platform, native, platform == TWL_EGL_PLATFORM_GBM && is_our_gbm(native) ? " -> surfaceless" : "");
    if (!real) return NULL;
    if (platform == TWL_EGL_PLATFORM_GBM && is_our_gbm(native)) return real(TWL_EGL_PLATFORM_SURFACELESS, NULL, NULL);
    return real(platform, native, attribs);
}
EXPORT void *eglGetPlatformDisplay(unsigned platform, void *native, const long *attribs) {
    static void *(*real)(unsigned, void *, const long *);
    if (!real) real = (void *(*)(unsigned, void *, const long *))real_proc("eglGetPlatformDisplay");
    if (debug()) dprintf(2, "twl-drm: eglGetPlatformDisplay(0x%x, %p)\n", platform, native);
    if (!real) return NULL;
    if (platform == TWL_EGL_PLATFORM_GBM && is_our_gbm(native)) return real(TWL_EGL_PLATFORM_SURFACELESS, NULL, NULL);
    return real(platform, native, attribs);
}
// KWin matches the EGL device against its GBM device through the DRM node the device reports. With Zink selected by LIBGL_ALWAYS_SOFTWARE
// Mesa calls the device a software one and reports no node; the node this shim fakes is the one to name.
#define TWL_EGL_DRM_DEVICE_FILE 0x3233
#define TWL_EGL_DRM_RENDER_NODE_FILE 0x3377
#define TWL_EGL_EXTENSIONS 0x3055
EXPORT const char *eglQueryDeviceStringEXT(void *device, int name) {
    static const char *(*real)(void *, int);
    if (!real) real = (const char *(*)(void *, int))real_proc("eglQueryDeviceStringEXT");
    if (!real) return NULL;
    const char *r = real(device, name);
    if (debug()) dprintf(2, "twl-drm: eglQueryDeviceStringEXT(0x%x) = %s\n", name, r ? r : "(null)");
    if (!active) return r;
    if ((name == TWL_EGL_DRM_RENDER_NODE_FILE || name == TWL_EGL_DRM_DEVICE_FILE) && !r) return "/dev/dri/renderD128";
    if (name == TWL_EGL_EXTENSIONS && r && !strstr(r, "EGL_EXT_device_drm ")) {
        static __thread char buf[512];
        snprintf(buf, sizeof buf, "%s EGL_EXT_device_drm", r);
        return buf;
    }
    return r;
}
// programs usually get these two through eglGetProcAddress
EXPORT void (*eglGetProcAddress(const char *name))(void) {
    if (debug() && name && strncmp(name, "egl", 3) == 0) dprintf(2, "twl-drm: eglGetProcAddress(%s)\n", name);
    if (name && strcmp(name, "eglGetPlatformDisplayEXT") == 0) return (void (*)(void))eglGetPlatformDisplayEXT;
    if (name && strcmp(name, "eglGetPlatformDisplay") == 0) return (void (*)(void))eglGetPlatformDisplay;
    if (name && strcmp(name, "eglQueryDeviceStringEXT") == 0) return (void (*)(void))eglQueryDeviceStringEXT;
    if (!real_gpa) real_gpa = (void (*(*)(const char *))(void))dlsym(RTLD_NEXT, "eglGetProcAddress");
    return real_gpa ? real_gpa(name) : NULL;
}

// ---- programs that load libEGL themselves (KWin through libepoxy: dlopen("libEGL.so.1") and dlsym on that handle) do not see the functions
// above, a preloaded library's symbols are not in the lookup of a handle. dlopen / dlsym are hooked to answer those lookups, only for the handle
// of libEGL itself: libglvnd's own lookups in the vendor library (libEGL_mesa) must reach the real functions or they would call themselves.
#ifndef __BIONIC__
static void *(*real_dlopen)(const char *, int);
static void *(*real_dlsym)(void *, const char *);
static void *egl_handles[8];
static int n_egl_handles;
static pthread_mutex_t egl_lock = PTHREAD_MUTEX_INITIALIZER;
static void *libc_sym(const char *name) {
    // dlsym / dlopen live in libc since glibc 2.34 (version GLIBC_2.34), in libdl before (GLIBC_2.17 on aarch64)
    void *f = dlvsym(RTLD_NEXT, name, "GLIBC_2.34");
    if (!f) f = dlvsym(RTLD_NEXT, name, "GLIBC_2.17");
    if (!f) f = dlvsym(RTLD_NEXT, name, "GLIBC_2.2.5");
    return f;
}
static int is_egl_handle(void *h) {
    int r = 0;
    pthread_mutex_lock(&egl_lock);
    for (int i = 0; i < n_egl_handles; i++) if (egl_handles[i] == h) { r = 1; break; }
    pthread_mutex_unlock(&egl_lock);
    return r;
}
EXPORT void *dlopen(const char *file, int flags) {
    if (!real_dlopen) real_dlopen = (void *(*)(const char *, int))libc_sym("dlopen");
    if (!real_dlopen) return NULL;
    void *h = real_dlopen(file, flags);
    if (h && file && strstr(file, "libEGL.so")) {
        pthread_mutex_lock(&egl_lock);
        if (n_egl_handles < 8) egl_handles[n_egl_handles++] = h;
        pthread_mutex_unlock(&egl_lock);
    }
    return h;
}
EXPORT void *dlsym(void *handle, const char *name) {
    if (!real_dlsym) real_dlsym = (void *(*)(void *, const char *))libc_sym("dlsym");
    if (!real_dlsym) return NULL;
    if (name && name[0] == 'e' && name[1] == 'g' && name[2] == 'l' && is_egl_handle(handle)) {
        if (strcmp(name, "eglGetProcAddress") == 0) return (void *)eglGetProcAddress;
        if (strcmp(name, "eglGetPlatformDisplayEXT") == 0) return (void *)eglGetPlatformDisplayEXT;
        if (strcmp(name, "eglGetPlatformDisplay") == 0) return (void *)eglGetPlatformDisplay;
        if (strcmp(name, "eglQueryDeviceStringEXT") == 0) return (void *)eglQueryDeviceStringEXT;
    }
    return real_dlsym(handle, name);
}
#endif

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

static void put(char *dst, size_t *len, const char *src) {
    size_t n = strlen(src);
    if (dst && *len) memcpy(dst, src, n < *len ? n : *len);
    *len = n;
}
#ifdef __BIONIC__
typedef int ioctl_req_t;
#else
typedef unsigned long ioctl_req_t; // glibc
#endif
EXPORT int ioctl(int fd, ioctl_req_t req, ...) {
    va_list a;
    va_start(a, req);
    void *arg = va_arg(a, void *);
    va_end(a);
    if (!is_fake_fd(fd)) return (int)syscall(SYS_ioctl, fd, req, arg);
    if ((unsigned)req == IOCTL_VERSION) {
        struct drm_version_t *v = arg;
        v->major = 1; v->minor = 0; v->patchlevel = 0;
        put(v->name, &v->name_len, "mali");
        put(v->date, &v->date_len, "20260101");
        put(v->desc, &v->desc_len, "Mali kbase (Termux:Wayland render node)");
        return 0;
    }
    if ((unsigned)req == IOCTL_GET_CAP) {
        struct drm_get_cap_t *c = arg;
        c->value = (c->capability == 5) ? 1 : 0; // DRM_CAP_PRIME (import|export)
        return 0;
    }
    errno = ENOTTY;
    return -1;
}

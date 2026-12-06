// An EGL vendor library for libglvnd (loaded with __EGL_VENDOR_LIBRARY_FILENAMES) that wraps Mesa's own vendor library, unchanged, and
// changes one thing: a display request for the GBM platform is answered with Mesa's surfaceless display.  A compositor that renders through
// a GBM device (KWin) then gets Zink on PanVK, with dma-buf import and export, although Mesa's GBM platform needs Mesa's own libgbm and this
// phone has no DRM device.  Everything else goes to Mesa as it is.  libglvnd's ABI header (MIT licence) is in glvnd/.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "glvnd/libeglabi.h"

#ifndef EGL_PLATFORM_GBM_KHR
#define EGL_PLATFORM_GBM_KHR 0x31D7
#endif
#define EGL_PLATFORM_SURFACELESS_MESA 0x31DD

static EGLDisplay (*mesa_get_platform_display)(EGLenum, void *, const EGLAttrib *);

static EGLDisplay twl_get_platform_display(EGLenum platform, void *native, const EGLAttrib *attribs) {
    EGLDisplay d;
    if (platform == EGL_PLATFORM_GBM_KHR) d = mesa_get_platform_display(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
    else d = mesa_get_platform_display(platform, native, attribs);
    if (getenv("TWL_DRM_DEBUG")) dprintf(2, "twl-egl: platform 0x%x -> display %p\n", platform, d);
    return d;
}

// The kernel driver has no implicit dma-buf synchronisation, so a frame KWin has "flushed" may still be running on the GPU when our compositor
// reads it (black dashes).  glFlush therefore waits for the GPU (glFinish) when TWL_GL_FLUSH_SYNC is set.
static void *(*mesa_get_proc)(const char *);
static void *(*mesa_get_dispatch)(const char *);
static void (*real_finish)(void);
static unsigned long flush_calls;

static void twl_flush(void) {
    if (real_finish) real_finish();
    if (getenv("TWL_DRM_DEBUG") && ++flush_calls % 200 == 1) dprintf(2, "twl-egl: glFlush -> glFinish (%lu)\n", flush_calls);
}

static void *twl_get_proc(const char *name) {
    void *f = mesa_get_proc(name);
    if (getenv("TWL_GL_FLUSH_SYNC")) {
        if (!strcmp(name, "glFinish") && f) real_finish = (void (*)(void))f;
        if (!strcmp(name, "glFlush")) {
            if (!real_finish) real_finish = (void (*)(void))mesa_get_proc("glFinish");
            return (void *)twl_flush;
        }
    }
    return f;
}

static void *twl_get_dispatch(const char *name) {
    void *f = mesa_get_dispatch(name);
    if (getenv("TWL_GL_FLUSH_SYNC")) {
        if (!strcmp(name, "glFinish") && f) real_finish = (void (*)(void))f;
        if (!strcmp(name, "glFlush")) {
            if (!real_finish) real_finish = (void (*)(void))mesa_get_dispatch("glFinish");
            return (void *)twl_flush;
        }
    }
    return f;
}

__attribute__((visibility("default")))
EGLBoolean __egl_Main(uint32_t version, const __EGLapiExports *exports, __EGLvendorInfo *vendor, __EGLapiImports *imports) {
    // this library has no search path of its own: Mesa's vendor library is looked up in Termux's lib directory first
    void *mesa = NULL;
    const char *prefix = getenv("PREFIX");
    if (prefix) {
        char path[512];
        snprintf(path, sizeof path, "%s/lib/libEGL_mesa.so.0", prefix);
        mesa = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    }
    if (!mesa) mesa = dlopen("libEGL_mesa.so.0", RTLD_NOW | RTLD_LOCAL);
    if (!mesa) {
        if (getenv("TWL_DRM_DEBUG")) dprintf(2, "twl-egl: cannot load Mesa's EGL vendor library: %s\n", dlerror());
        return EGL_FALSE;
    }
    __PFNEGLMAINPROC mesa_main = (__PFNEGLMAINPROC)dlsym(mesa, __EGL_MAIN_PROTO_NAME);
    if (!mesa_main || !mesa_main(version, exports, vendor, imports)) return EGL_FALSE;
    mesa_get_platform_display = imports->getPlatformDisplay;
    imports->getPlatformDisplay = twl_get_platform_display;
    mesa_get_proc = imports->getProcAddress;
    mesa_get_dispatch = imports->getDispatchAddress;
    if (mesa_get_proc) imports->getProcAddress = twl_get_proc;
    if (mesa_get_dispatch) imports->getDispatchAddress = twl_get_dispatch;
    return EGL_TRUE;
}

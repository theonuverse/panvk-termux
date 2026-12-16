/*
 * Device checks for the way Pave takes dma-bufs (plan step 7.2). Runs in the Fedora guest: ./run.sh <mode>
 *
 *   shm [seconds]                 a light animated window; prints the times between Pave's frame callbacks
 *   reattach                      attaches the same dma-buf again and counts the releases
 *   held                          commits a half-written buffer whose fence (a sync_file of our Vulkan driver) stays
 *                                 open for some seconds: the screen must show the old picture until then. The CPU
 *                                 plays the GPU, so this does not depend on how the GPU schedules its work.
 *
 * Nothing here loads the GPU, on purpose: the phone's own screen is drawn by the same GPU. A mode with slow frames was
 * removed after it made the phone lag (docs/STATUS.md).
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/dma-buf.h>
#include <linux/dma-heap.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>
#include <wayland-client.h>

#include "linux-dmabuf-v1.h"
#include "xdg-shell.h"

#define SIZE 512
#define DRM_FORMAT_XRGB8888 0x34325258

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct xdg_wm_base *wm;
static struct zwp_linux_dmabuf_v1 *dmabuf;
static int configured, closed;

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static void die(const char *what) {
    fprintf(stderr, "fence_client: %s: %s\n", what, strerror(errno));
    exit(2);
}

static void ping(void *d, struct xdg_wm_base *w, uint32_t serial) { xdg_wm_base_pong(w, serial); }
static const struct xdg_wm_base_listener wm_listener = {ping};

static void global(void *d, struct wl_registry *r, uint32_t name, const char *i, uint32_t version) {
    if (!strcmp(i, wl_compositor_interface.name))
        compositor = wl_registry_bind(r, name, &wl_compositor_interface, 4);
    else if (!strcmp(i, wl_shm_interface.name))
        shm = wl_registry_bind(r, name, &wl_shm_interface, 1);
    else if (!strcmp(i, xdg_wm_base_interface.name)) {
        wm = wl_registry_bind(r, name, &xdg_wm_base_interface, 1);
        xdg_wm_base_add_listener(wm, &wm_listener, NULL);
    } else if (!strcmp(i, zwp_linux_dmabuf_v1_interface.name))
        dmabuf = wl_registry_bind(r, name, &zwp_linux_dmabuf_v1_interface, 3);
}
static void global_remove(void *d, struct wl_registry *r, uint32_t name) {}
static const struct wl_registry_listener registry_listener = {global, global_remove};

static void surface_configure(void *d, struct xdg_surface *s, uint32_t serial) {
    xdg_surface_ack_configure(s, serial);
    configured = 1;
}
static const struct xdg_surface_listener surface_listener = {surface_configure};
static void toplevel_configure(void *d, struct xdg_toplevel *t, int32_t w, int32_t h, struct wl_array *s) {}
static void toplevel_close(void *d, struct xdg_toplevel *t) { closed = 1; }
static const struct xdg_toplevel_listener toplevel_listener = {.configure = toplevel_configure, .close = toplevel_close};

static struct wl_surface *window(struct wl_display *display, const char *title) {
    struct wl_surface *surface = wl_compositor_create_surface(compositor);
    struct xdg_surface *xs = xdg_wm_base_get_xdg_surface(wm, surface);
    struct xdg_toplevel *top = xdg_surface_get_toplevel(xs);
    xdg_surface_add_listener(xs, &surface_listener, NULL);
    xdg_toplevel_add_listener(top, &toplevel_listener, NULL);
    xdg_toplevel_set_title(top, title);
    wl_surface_commit(surface);
    while (!configured)
        if (wl_display_dispatch(display) < 0)
            die("dispatch");
    return surface;
}

/* ---- frame callbacks ---- */

static int frame_done;
static void done(void *d, struct wl_callback *cb, uint32_t time) {
    wl_callback_destroy(cb);
    frame_done = 1;
}
static const struct wl_callback_listener frame_listener = {done};

static void commit_and_wait(struct wl_display *display, struct wl_surface *s, struct wl_buffer *b) {
    frame_done = 0;
    wl_callback_add_listener(wl_surface_frame(s), &frame_listener, NULL);
    wl_surface_attach(s, b, 0, 0);
    wl_surface_damage(s, 0, 0, SIZE, SIZE);
    wl_surface_commit(s);
    while (!frame_done)
        if (wl_display_dispatch(display) < 0)
            die("dispatch");
}

/* ---- shm: how long Pave takes from one frame to the next ---- */

static int by_value(const void *a, const void *b) {
    double d = *(const double *)a - *(const double *)b;
    return (d > 0) - (d < 0);
}

static int run_shm(struct wl_display *display, int seconds) {
    struct wl_surface *s = window(display, "fence-shm");
    size_t len = 2 * SIZE * SIZE * 4;
    int fd = memfd_create("fence-shm", 0);
    if (fd < 0 || ftruncate(fd, len))
        die("memfd");
    uint32_t *px = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, len);
    struct wl_buffer *buf[2];
    for (int i = 0; i < 2; i++)
        buf[i] = wl_shm_pool_create_buffer(pool, i * SIZE * SIZE * 4, SIZE, SIZE, SIZE * 4, WL_SHM_FORMAT_XRGB8888);
    static double gap[100000];
    int n = 0;
    double end = now_ms() + seconds * 1e3, last = 0;
    for (int frame = 0; now_ms() < end && !closed && n < 100000; frame++) {
        uint32_t *p = px + (frame & 1) * SIZE * SIZE;
        for (int i = 0; i < SIZE * SIZE; i++)
            p[i] = (i % SIZE) == (frame * 4) % SIZE ? 0xffffff : 0x202020;
        commit_and_wait(display, s, buf[frame & 1]);
        double t = now_ms();
        if (frame > 10) /* settled */
            gap[n++] = t - last;
        last = t;
    }
    if (!n)
        return 1;
    qsort(gap, n, sizeof *gap, by_value);
    double sum = 0;
    for (int i = 0; i < n; i++)
        sum += gap[i];
    printf("shm: %d frames, between callbacks: mean %.1f ms, median %.1f, p95 %.1f, p99 %.1f, max %.1f\n", n, sum / n,
           gap[n / 2], gap[n * 95 / 100], gap[n * 99 / 100], gap[n - 1]);
    return 0;
}

/* ---- reattach: one release, after the last use ---- */

static int releases[2];
static void release(void *d, struct wl_buffer *b) { (*(int *)d)++; }
static const struct wl_buffer_listener buffer_listener = {release};

struct dma {
    struct wl_buffer *buffer;
    int fd;
    uint32_t *pixels;
};

/* Writes rows y0..y1 of a dma-buf from the CPU. */
static void fill(struct dma *d, int y0, int y1, uint32_t pixel) {
    struct dma_buf_sync sync = {DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE};
    ioctl(d->fd, DMA_BUF_IOCTL_SYNC, &sync);
    for (int i = y0 * SIZE; i < y1 * SIZE; i++)
        d->pixels[i] = pixel;
    sync.flags = DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE;
    ioctl(d->fd, DMA_BUF_IOCTL_SYNC, &sync);
}

static struct dma dma_buffer(int heap, uint32_t pixel, int *released) {
    struct dma_heap_allocation_data a = {.len = SIZE * SIZE * 4, .fd_flags = O_RDWR | O_CLOEXEC};
    if (ioctl(heap, DMA_HEAP_IOCTL_ALLOC, &a))
        die("dma-heap alloc");
    uint32_t *p = mmap(NULL, a.len, PROT_READ | PROT_WRITE, MAP_SHARED, a.fd, 0);
    if (p == MAP_FAILED)
        die("map dma-buf");
    struct dma d = {.fd = a.fd, .pixels = p};
    fill(&d, 0, SIZE, pixel);
    struct zwp_linux_buffer_params_v1 *params = zwp_linux_dmabuf_v1_create_params(dmabuf);
    zwp_linux_buffer_params_v1_add(params, a.fd, 0, 0, SIZE * 4, 0, 0);
    struct wl_buffer *b = zwp_linux_buffer_params_v1_create_immed(params, SIZE, SIZE, DRM_FORMAT_XRGB8888, 0);
    wl_buffer_add_listener(b, &buffer_listener, released);
    d.buffer = b;
    return d;
}

static void settle(struct wl_display *display) {
    for (int i = 0; i < 10; i++) {
        usleep(30000);
        wl_display_roundtrip(display);
    }
}

static int expect(const char *when, int a, int b) {
    int ok = releases[0] == a && releases[1] == b;
    printf("reattach: %s: releases A %d B %d, expected %d %d: %s\n", when, releases[0], releases[1], a, b,
           ok ? "ok" : "WRONG");
    return !ok;
}

static int run_reattach(struct wl_display *display) {
    int heap = open("/dev/dma_heap/system", O_RDONLY | O_CLOEXEC);
    if (heap < 0)
        die("open dma-heap");
    struct wl_surface *s = window(display, "fence-reattach");
    struct wl_buffer *a = dma_buffer(heap, 0x3060c0, &releases[0]).buffer;
    struct wl_buffer *b = dma_buffer(heap, 0xc06030, &releases[1]).buffer;
    int bad = 0;
    for (int i = 0; i < 4; i++) /* A, and A again while it is on screen */
        commit_and_wait(display, s, a);
    settle(display);
    bad += expect("A attached four times, still shown", 0, 0);
    commit_and_wait(display, s, b);
    settle(display);
    bad += expect("replaced by B", 1, 0);
    commit_and_wait(display, s, a);
    commit_and_wait(display, s, a);
    settle(display);
    bad += expect("back to A, twice", 1, 1);
    return bad != 0;
}

/* ---- Vulkan ---- */

#define CHECK(x)                                                           \
    do {                                                                   \
        VkResult r_ = (x);                                                 \
        if (r_ != VK_SUCCESS && r_ != VK_SUBOPTIMAL_KHR) {                 \
            fprintf(stderr, "fence_client: %s: VkResult %d\n", #x, r_);    \
            exit(2);                                                       \
        }                                                                  \
    } while (0)

static VkDevice device(VkInstance *inst, VkQueue *queue, VkPhysicalDevice *gpu_out, const char *extension) {
    VkApplicationInfo app = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
    VkInstanceCreateInfo ic = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
    CHECK(vkCreateInstance(&ic, NULL, inst));
    VkPhysicalDevice gpus[8], gpu;
    uint32_t n = 8;
    vkEnumeratePhysicalDevices(*inst, &n, gpus);
    gpu = gpus[0];
    for (uint32_t i = 0; i < n; i++) {
        VkPhysicalDeviceProperties p;
        vkGetPhysicalDeviceProperties(gpus[i], &p);
        if (p.deviceType != VK_PHYSICAL_DEVICE_TYPE_CPU) {
            gpu = gpus[i];
            printf("fence_client: %s\n", p.deviceName);
            break;
        }
    }
    float prio = 1;
    VkDeviceQueueCreateInfo qc = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &prio};
    VkDeviceCreateInfo dc = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qc,
                             .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
    VkDevice dev;
    CHECK(vkCreateDevice(gpu, &dc, NULL, &dev));
    vkGetDeviceQueue(dev, 0, 0, queue);
    *gpu_out = gpu;
    return dev;
}

/* ---- held: a commit whose GPU work is finished when we say so ---- */

static int run_held(struct wl_display *display) {
    int heap = open("/dev/dma_heap/system", O_RDONLY | O_CLOEXEC);
    if (heap < 0)
        die("open dma-heap");
    struct wl_surface *s = window(display, "fence-held");
    VkInstance inst;
    VkQueue queue;
    VkPhysicalDevice gpu;
    VkDevice dev = device(&inst, &queue, &gpu, VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME);
    PFN_vkGetSemaphoreFdKHR get_fd = (PFN_vkGetSemaphoreFdKHR)vkGetDeviceProcAddr(dev, "vkGetSemaphoreFdKHR");

    struct dma old = dma_buffer(heap, 0xff0000, &releases[0]); /* red */
    struct dma new = dma_buffer(heap, 0x0000ff, &releases[1]); /* blue: what was in it before */
    commit_and_wait(display, s, old.buffer);
    fill(&new, 0, SIZE / 2, 0x00ff00); /* half of the new frame, green */

    /* GPU work that waits for an event, and a sync_file that signals when it is done */
    VkEventCreateInfo ec = {VK_STRUCTURE_TYPE_EVENT_CREATE_INFO};
    VkEvent event;
    CHECK(vkCreateEvent(dev, &ec, NULL, &event));
    VkExportSemaphoreCreateInfo ex = {VK_STRUCTURE_TYPE_EXPORT_SEMAPHORE_CREATE_INFO,
                                      .handleTypes = VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT};
    VkSemaphoreCreateInfo smc = {VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = &ex};
    VkSemaphore done;
    CHECK(vkCreateSemaphore(dev, &smc, NULL, &done));
    VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
    VkCommandPool pool;
    CHECK(vkCreateCommandPool(dev, &pci, NULL, &pool));
    VkCommandBufferAllocateInfo ai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool,
                                      .commandBufferCount = 1};
    VkCommandBuffer cb;
    CHECK(vkAllocateCommandBuffers(dev, &ai, &cb));
    VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    CHECK(vkBeginCommandBuffer(cb, &bi));
    /* HOST alone is what a host-set event asks for, but panvk (2026-12-16) does not wait then: it waits for the
     * event per GPU subqueue, and HOST names none. A device stage beside it makes it wait. */
    vkCmdWaitEvents(cb, 1, &event, VK_PIPELINE_STAGE_HOST_BIT | VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                    VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, NULL, 0, NULL, 0, NULL);
    CHECK(vkEndCommandBuffer(cb));
    VkSubmitInfo si = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb,
                       .signalSemaphoreCount = 1, .pSignalSemaphores = &done};
    CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
    VkSemaphoreGetFdInfoKHR gi = {VK_STRUCTURE_TYPE_SEMAPHORE_GET_FD_INFO_KHR, .semaphore = done,
                                  .handleType = VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT};
    int sync_fd = -1;
    CHECK(get_fd(dev, &gi, &sync_fd));
    struct pollfd p = {.fd = sync_fd, .events = POLLIN};
    if (sync_fd < 0 || poll(&p, 1, 200)) {
        fprintf(stderr, "held: the sync_file is signalled before the event is set: nothing to test with\n");
        return 2;
    }
    struct dma_buf_import_sync_file import = {.flags = DMA_BUF_SYNC_WRITE, .fd = sync_fd};
    if (ioctl(new.fd, DMA_BUF_IOCTL_IMPORT_SYNC_FILE, &import))
        die("import sync_file into the dma-buf");

    frame_done = 0;
    wl_callback_add_listener(wl_surface_frame(s), &frame_listener, NULL);
    wl_surface_attach(s, new.buffer, 0, 0);
    wl_surface_damage(s, 0, 0, SIZE, SIZE);
    wl_surface_commit(s);
    wl_display_roundtrip(display);
    printf("held: committed, unfinished\n");
    double end = now_ms() + 4000;
    while (now_ms() < end) {
        usleep(100000);
        wl_display_roundtrip(display);
    }
    int early = frame_done;

    fill(&new, SIZE / 2, SIZE, 0x00ff00);
    double t = now_ms();
    CHECK(vkSetEvent(dev, event));
    while (!frame_done)
        if (wl_display_dispatch(display) < 0)
            die("dispatch");
    printf("held: finished; shown %.0f ms later\n", now_ms() - t);
    printf("held: frame callback while unfinished: %s\n", early ? "YES, WRONG" : "no, ok");
    sleep(4);
    vkDeviceWaitIdle(dev);
    return early;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    const char *mode = argc > 1 ? argv[1] : "";
    int seconds = argc > 2 ? atoi(argv[2]) : 20;
    struct wl_display *display = wl_display_connect(NULL);
    if (!display)
        die("connect");
    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!compositor || !wm || !shm || !dmabuf) {
        fprintf(stderr, "fence_client: a global is missing\n");
        return 2;
    }
    if (!strcmp(mode, "shm"))
        return run_shm(display, seconds);
    if (!strcmp(mode, "reattach"))
        return run_reattach(display);
    if (!strcmp(mode, "held"))
        return run_held(display);
    fprintf(stderr, "usage: fence_client held | reattach | shm [seconds]\n");
    return 2;
}

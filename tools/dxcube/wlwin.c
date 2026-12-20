#include "wlwin.h"
#include "xdg-shell-client-protocol.h"

#include <stdio.h>
#include <string.h>
#include <sys/select.h>

static void wm_ping(void *data, struct xdg_wm_base *wm, uint32_t serial)
{
   xdg_wm_base_pong(wm, serial);
}

static const struct xdg_wm_base_listener wm_listener = { .ping = wm_ping };

static void registry_global(void *data, struct wl_registry *reg, uint32_t name,
                            const char *iface, uint32_t version)
{
   struct wlwin *w = data;
   if (!strcmp(iface, wl_compositor_interface.name))
      w->compositor = wl_registry_bind(reg, name, &wl_compositor_interface, 4);
   else if (!strcmp(iface, xdg_wm_base_interface.name)) {
      w->wm_base = wl_registry_bind(reg, name, &xdg_wm_base_interface, 1);
      xdg_wm_base_add_listener(w->wm_base, &wm_listener, w);
   }
}

static void registry_remove(void *data, struct wl_registry *reg, uint32_t name) {}

static const struct wl_registry_listener registry_listener = {
   .global = registry_global,
   .global_remove = registry_remove,
};

static void surface_configure(void *data, struct xdg_surface *s, uint32_t serial)
{
   struct wlwin *w = data;
   xdg_surface_ack_configure(s, serial);
   w->configured = 1;
}

static const struct xdg_surface_listener surface_listener = { .configure = surface_configure };

/* The size stays ours: the swapchains are made once, at the size asked for. */
static void toplevel_configure(void *data, struct xdg_toplevel *t, int32_t width,
                               int32_t height, struct wl_array *states) {}

static void toplevel_close(void *data, struct xdg_toplevel *t)
{
   ((struct wlwin *)data)->closed = 1;
}

static const struct xdg_toplevel_listener toplevel_listener = {
   .configure = toplevel_configure,
   .close = toplevel_close,
};

int wlwin_open(struct wlwin *w, const char *title, int width, int height)
{
   memset(w, 0, sizeof(*w));
   w->width = width;
   w->height = height;

   w->display = wl_display_connect(NULL);
   if (!w->display) {
      fprintf(stderr, "cannot connect to the Wayland display (WAYLAND_DISPLAY)\n");
      return -1;
   }
   w->registry = wl_display_get_registry(w->display);
   wl_registry_add_listener(w->registry, &registry_listener, w);
   wl_display_roundtrip(w->display);
   if (!w->compositor || !w->wm_base) {
      fprintf(stderr, "the compositor has no wl_compositor or xdg_wm_base\n");
      return -1;
   }

   w->surface = wl_compositor_create_surface(w->compositor);
   w->xdg_surface = xdg_wm_base_get_xdg_surface(w->wm_base, w->surface);
   xdg_surface_add_listener(w->xdg_surface, &surface_listener, w);
   w->toplevel = xdg_surface_get_toplevel(w->xdg_surface);
   xdg_toplevel_add_listener(w->toplevel, &toplevel_listener, w);
   xdg_toplevel_set_title(w->toplevel, title);
   xdg_toplevel_set_app_id(w->toplevel, "dxcube");
   wl_surface_commit(w->surface);

   while (!w->configured && !w->closed)
      if (wl_display_dispatch(w->display) < 0)
         return -1;
   return w->closed ? -1 : 0;
}

int wlwin_poll(struct wlwin *w)
{
   wl_display_dispatch_pending(w->display);
   wl_display_flush(w->display);
   if (wl_display_prepare_read(w->display) == 0) {
      /* Nonblocking: read only what is already there. */
      struct wl_display *d = w->display;
      int fd = wl_display_get_fd(d);
      fd_set set;
      struct timeval tv = {0, 0};
      FD_ZERO(&set);
      FD_SET(fd, &set);
      if (select(fd + 1, &set, NULL, NULL, &tv) > 0)
         wl_display_read_events(d);
      else
         wl_display_cancel_read(d);
      wl_display_dispatch_pending(d);
   }
   return !w->closed;
}

void wlwin_destroy(struct wlwin *w)
{
   if (w->toplevel)
      xdg_toplevel_destroy(w->toplevel);
   if (w->xdg_surface)
      xdg_surface_destroy(w->xdg_surface);
   if (w->surface)
      wl_surface_destroy(w->surface);
   if (w->display)
      wl_display_disconnect(w->display);
}

/* A plain xdg-shell window for the DirectX cube tests. */
#pragma once

#include <wayland-client.h>

#ifdef __cplusplus
extern "C" {
#endif

struct wlwin {
   struct wl_display *display;
   struct wl_registry *registry;
   struct wl_compositor *compositor;
   struct xdg_wm_base *wm_base;
   struct wl_surface *surface;
   struct xdg_surface *xdg_surface;
   struct xdg_toplevel *toplevel;
   int width, height;
   int configured;
   int closed;
};

/* Connects to $WAYLAND_DISPLAY and maps a toplevel; returns 0 on success. */
int wlwin_open(struct wlwin *w, const char *title, int width, int height);
/* Handles pending events without blocking; returns 0 once the window was closed. */
int wlwin_poll(struct wlwin *w);
void wlwin_destroy(struct wlwin *w);

#ifdef __cplusplus
}
#endif

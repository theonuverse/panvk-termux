// Shared by the DXVK-native cube tests (D3D8 to D3D11): the Wayland window as
// DXVK's HWND, and the DXBC shaders build.sh writes next to the binaries.
#pragma once

#include "wlwin.h"

#include <windows.h>
#include <native_wayland.h>

#include <cstdio>
#include <cstdlib>
#include <string>
#include <unistd.h>
#include <vector>

#include "cube.h"

struct dx_window {
   wlwin wl;
   dxvk_wayland_window dxvk;

   bool open(const char *title)
   {
      // DXVK native picks its window system from this variable.
      setenv("DXVK_WSI_DRIVER", "Wayland", 0);
      // No vsync unless asked: D3D8/9 windowed presents follow
      // d3d9.presentInterval, DXGI follows dxgi.syncInterval.
      if (!cube_vsync())
         setenv("DXVK_CONFIG", "dxgi.syncInterval = 0; d3d9.presentInterval = 0", 0);
      printf("vsync %s\n", cube_vsync() ? "on" : "off");
      if (wlwin_open(&wl, title, CUBE_W, CUBE_H))
         return false;
      dxvk = {wl.display, wl.surface, (uint32_t)CUBE_W, (uint32_t)CUBE_H, 0};
      return true;
   }

   HWND hwnd() { return reinterpret_cast<HWND>(&dxvk); }
};

static inline void dx_check(HRESULT hr, const char *what)
{
   if (FAILED(hr)) {
      fprintf(stderr, "%s failed: 0x%08x\n", what, (unsigned)hr);
      exit(1);
   }
}

// cube_vs.dxbc / cube_ps.dxbc from the binary's directory
static inline std::vector<char> dx_shader(const char *name)
{
   char exe[4096];
   ssize_t n = readlink("/proc/self/exe", exe, sizeof(exe) - 1);
   std::string dir = n > 0 ? std::string(exe, n) : std::string("./x");
   dir = dir.substr(0, dir.rfind('/') + 1);
   std::string path = dir + name;
   FILE *f = fopen(path.c_str(), "rb");
   if (!f) {
      fprintf(stderr, "cannot open %s\n", path.c_str());
      exit(1);
   }
   std::vector<char> data;
   char buf[4096];
   size_t r;
   while ((r = fread(buf, 1, sizeof(buf), f)) > 0)
      data.insert(data.end(), buf, buf + r);
   fclose(f);
   return data;
}

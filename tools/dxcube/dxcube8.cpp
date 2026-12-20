// D3D8 cube through DXVK native, fixed-function pipeline. Usage: dxcube8 [seconds]
#include "dxnative.hpp"

#include <d3d8.h>

struct v8 {
   float x, y, z;
   DWORD color;
};

int main(int argc, char **argv)
{
   dx_window win;
   if (!win.open("dxcube8: Direct3D 8 (DXVK)"))
      return 1;

   IDirect3D8 *d3d = Direct3DCreate8(D3D_SDK_VERSION);
   if (!d3d) {
      fprintf(stderr, "Direct3DCreate8 failed\n");
      return 1;
   }
   D3DPRESENT_PARAMETERS pp = {};
   pp.BackBufferWidth = CUBE_W;
   pp.BackBufferHeight = CUBE_H;
   pp.BackBufferFormat = D3DFMT_X8R8G8B8;
   pp.BackBufferCount = 1;
   pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
   pp.hDeviceWindow = win.hwnd();
   pp.Windowed = TRUE;
   pp.EnableAutoDepthStencil = TRUE;
   pp.AutoDepthStencilFormat = D3DFMT_D24S8;
   IDirect3DDevice8 *dev;
   dx_check(d3d->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, win.hwnd(),
                              D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev),
            "CreateDevice");

   v8 verts[8];
   for (int i = 0; i < 8; i++)
      verts[i] = {cube_vertices[i].pos[0], cube_vertices[i].pos[1], cube_vertices[i].pos[2],
                  cube_argb(&cube_vertices[i])};

   dev->SetRenderState(D3DRS_LIGHTING, FALSE);
   dev->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
   dev->SetRenderState(D3DRS_ZENABLE, D3DZB_TRUE);
   dev->SetVertexShader(D3DFVF_XYZ | D3DFVF_DIFFUSE); // D3D8: an FVF is a "vertex shader"
   cube_mat view = cube_view(), proj = cube_proj((float)CUBE_W / CUBE_H);
   dev->SetTransform(D3DTS_VIEW, reinterpret_cast<D3DMATRIX *>(&view));
   dev->SetTransform(D3DTS_PROJECTION, reinterpret_cast<D3DMATRIX *>(&proj));

   cube_clock clock;
   cube_clock_init(&clock, "dxcube8", argc, argv);
   do {
      if (!wlwin_poll(&win.wl))
         break;
      cube_mat world = cube_world(cube_time(&clock));
      dev->SetTransform(D3DTS_WORLD, reinterpret_cast<D3DMATRIX *>(&world));
      dev->Clear(0, nullptr, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, D3DCOLOR_XRGB(51, 40, 10), 1.0f, 0);
      dev->BeginScene();
      dev->DrawIndexedPrimitiveUP(D3DPT_TRIANGLELIST, 0, 8, 12, cube_indices, D3DFMT_INDEX16,
                                  verts, sizeof(v8));
      dev->EndScene();
      dx_check(dev->Present(nullptr, nullptr, nullptr, nullptr), "Present");
   } while (cube_clock_tick(&clock));

   printf("dxcube8: %u frames, done\n", clock.total);
   dev->Release();
   d3d->Release();
   return 0;
}

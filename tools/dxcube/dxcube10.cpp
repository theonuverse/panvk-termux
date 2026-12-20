// D3D10 cube through DXVK native (d3d10core). Usage: dxcube10 [seconds]
#include "dxnative.hpp"

#include <d3d10.h>
#include <dxgi.h>

// Exported by DXVK's d3d10core; not in the public headers.
extern "C" HRESULT __stdcall D3D10CoreCreateDevice(IDXGIFactory *factory, IDXGIAdapter *adapter,
                                                   UINT flags, D3D_FEATURE_LEVEL level,
                                                   ID3D10Device **device);

int main(int argc, char **argv)
{
   dx_window win;
   if (!win.open("dxcube10: Direct3D 10 (DXVK)"))
      return 1;

   IDXGIFactory *factory;
   dx_check(CreateDXGIFactory(__uuidof(IDXGIFactory), (void **)&factory), "CreateDXGIFactory");
   IDXGIAdapter *adapter;
   dx_check(factory->EnumAdapters(0, &adapter), "EnumAdapters");
   ID3D10Device *dev;
   dx_check(D3D10CoreCreateDevice(factory, adapter, 0, D3D_FEATURE_LEVEL_10_0, &dev),
            "D3D10CoreCreateDevice");

   DXGI_SWAP_CHAIN_DESC sd = {};
   sd.BufferDesc.Width = CUBE_W;
   sd.BufferDesc.Height = CUBE_H;
   sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
   sd.SampleDesc.Count = 1;
   sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
   sd.BufferCount = 2;
   sd.OutputWindow = win.hwnd();
   sd.Windowed = TRUE;
   sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
   IDXGISwapChain *sc;
   dx_check(factory->CreateSwapChain(dev, &sd, &sc), "CreateSwapChain");

   ID3D10Texture2D *back;
   dx_check(sc->GetBuffer(0, __uuidof(ID3D10Texture2D), (void **)&back), "GetBuffer");
   ID3D10RenderTargetView *rtv;
   dx_check(dev->CreateRenderTargetView(back, nullptr, &rtv), "CreateRenderTargetView");

   D3D10_TEXTURE2D_DESC dd = {};
   dd.Width = CUBE_W;
   dd.Height = CUBE_H;
   dd.MipLevels = 1;
   dd.ArraySize = 1;
   dd.Format = DXGI_FORMAT_D32_FLOAT;
   dd.SampleDesc.Count = 1;
   dd.Usage = D3D10_USAGE_DEFAULT;
   dd.BindFlags = D3D10_BIND_DEPTH_STENCIL;
   ID3D10Texture2D *depth;
   ID3D10DepthStencilView *dsv;
   dx_check(dev->CreateTexture2D(&dd, nullptr, &depth), "CreateTexture2D(depth)");
   dx_check(dev->CreateDepthStencilView(depth, nullptr, &dsv), "CreateDepthStencilView");

   std::vector<char> vsb = dx_shader("cube_vs.dxbc"), psb = dx_shader("cube_ps.dxbc");
   ID3D10VertexShader *vs;
   ID3D10PixelShader *ps;
   dx_check(dev->CreateVertexShader(vsb.data(), vsb.size(), &vs), "CreateVertexShader");
   dx_check(dev->CreatePixelShader(psb.data(), psb.size(), &ps), "CreatePixelShader");
   D3D10_INPUT_ELEMENT_DESC elems[] = {
      {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0, D3D10_INPUT_PER_VERTEX_DATA, 0},
      {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 12, D3D10_INPUT_PER_VERTEX_DATA, 0},
   };
   ID3D10InputLayout *layout;
   dx_check(dev->CreateInputLayout(elems, 2, vsb.data(), vsb.size(), &layout), "CreateInputLayout");

   D3D10_BUFFER_DESC bd = {};
   D3D10_SUBRESOURCE_DATA init = {};
   ID3D10Buffer *vb, *ib, *cb;
   bd.ByteWidth = sizeof(cube_vertices);
   bd.Usage = D3D10_USAGE_IMMUTABLE;
   bd.BindFlags = D3D10_BIND_VERTEX_BUFFER;
   init.pSysMem = cube_vertices;
   dx_check(dev->CreateBuffer(&bd, &init, &vb), "CreateBuffer(vertices)");
   bd.ByteWidth = sizeof(cube_indices);
   bd.BindFlags = D3D10_BIND_INDEX_BUFFER;
   init.pSysMem = cube_indices;
   dx_check(dev->CreateBuffer(&bd, &init, &ib), "CreateBuffer(indices)");
   bd.ByteWidth = sizeof(cube_mat);
   bd.Usage = D3D10_USAGE_DEFAULT;
   bd.BindFlags = D3D10_BIND_CONSTANT_BUFFER;
   dx_check(dev->CreateBuffer(&bd, nullptr, &cb), "CreateBuffer(constants)");

   D3D10_RASTERIZER_DESC rd = {};
   rd.FillMode = D3D10_FILL_SOLID;
   rd.CullMode = D3D10_CULL_NONE;
   rd.DepthClipEnable = TRUE;
   ID3D10RasterizerState *rs;
   dx_check(dev->CreateRasterizerState(&rd, &rs), "CreateRasterizerState");

   UINT stride = sizeof(cube_vertex), offset = 0;
   D3D10_VIEWPORT vp = {0, 0, CUBE_W, CUBE_H, 0, 1};
   const float clear[4] = {0.10f, 0.20f, 0.10f, 1.0f};

   cube_clock clock;
   cube_clock_init(&clock, "dxcube10", argc, argv);
   do {
      if (!wlwin_poll(&win.wl))
         break;
      cube_mat mvp = cube_mvp(cube_time(&clock));
      dev->UpdateSubresource(cb, 0, nullptr, &mvp, 0, 0);
      dev->ClearRenderTargetView(rtv, clear);
      dev->ClearDepthStencilView(dsv, D3D10_CLEAR_DEPTH, 1.0f, 0);
      dev->OMSetRenderTargets(1, &rtv, dsv);
      dev->RSSetViewports(1, &vp);
      dev->RSSetState(rs);
      dev->IASetInputLayout(layout);
      dev->IASetPrimitiveTopology(D3D10_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
      dev->IASetVertexBuffers(0, 1, &vb, &stride, &offset);
      dev->IASetIndexBuffer(ib, DXGI_FORMAT_R16_UINT, 0);
      dev->VSSetShader(vs);
      dev->VSSetConstantBuffers(0, 1, &cb);
      dev->PSSetShader(ps);
      dev->DrawIndexed(36, 0, 0);
      dx_check(sc->Present(cube_vsync() ? 1 : 0, 0), "Present");
   } while (cube_clock_tick(&clock));

   printf("dxcube10: %u frames, done\n", clock.total);
   return 0;
}

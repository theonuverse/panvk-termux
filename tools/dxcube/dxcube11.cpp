// D3D11 cube through DXVK native. Usage: dxcube11 [seconds]
#include "dxnative.hpp"

#include <d3d11.h>
#include <dxgi.h>

int main(int argc, char **argv)
{
   dx_window win;
   if (!win.open("dxcube11: Direct3D 11 (DXVK)"))
      return 1;

   DXGI_SWAP_CHAIN_DESC sd = {};
   sd.BufferDesc.Width = CUBE_W;
   sd.BufferDesc.Height = CUBE_H;
   sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
   sd.SampleDesc.Count = 1;
   sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
   sd.BufferCount = 2;
   sd.OutputWindow = win.hwnd();
   sd.Windowed = TRUE;
   sd.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;

   IDXGISwapChain *sc;
   ID3D11Device *dev;
   ID3D11DeviceContext *ctx;
   D3D_FEATURE_LEVEL fl;
   dx_check(D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr,
                                          0, D3D11_SDK_VERSION, &sd, &sc, &dev, &fl, &ctx),
            "D3D11CreateDeviceAndSwapChain");
   printf("dxcube11: feature level %x\n", (unsigned)fl);

   ID3D11Texture2D *back;
   dx_check(sc->GetBuffer(0, __uuidof(ID3D11Texture2D), (void **)&back), "GetBuffer");
   ID3D11RenderTargetView *rtv;
   dx_check(dev->CreateRenderTargetView(back, nullptr, &rtv), "CreateRenderTargetView");

   D3D11_TEXTURE2D_DESC dd = {};
   dd.Width = CUBE_W;
   dd.Height = CUBE_H;
   dd.MipLevels = 1;
   dd.ArraySize = 1;
   dd.Format = DXGI_FORMAT_D32_FLOAT;
   dd.SampleDesc.Count = 1;
   dd.Usage = D3D11_USAGE_DEFAULT;
   dd.BindFlags = D3D11_BIND_DEPTH_STENCIL;
   ID3D11Texture2D *depth;
   ID3D11DepthStencilView *dsv;
   dx_check(dev->CreateTexture2D(&dd, nullptr, &depth), "CreateTexture2D(depth)");
   dx_check(dev->CreateDepthStencilView(depth, nullptr, &dsv), "CreateDepthStencilView");

   std::vector<char> vsb = dx_shader("cube_vs.dxbc"), psb = dx_shader("cube_ps.dxbc");
   ID3D11VertexShader *vs;
   ID3D11PixelShader *ps;
   dx_check(dev->CreateVertexShader(vsb.data(), vsb.size(), nullptr, &vs), "CreateVertexShader");
   dx_check(dev->CreatePixelShader(psb.data(), psb.size(), nullptr, &ps), "CreatePixelShader");
   D3D11_INPUT_ELEMENT_DESC elems[] = {
      {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0},
      {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 12, D3D11_INPUT_PER_VERTEX_DATA, 0},
   };
   ID3D11InputLayout *layout;
   dx_check(dev->CreateInputLayout(elems, 2, vsb.data(), vsb.size(), &layout), "CreateInputLayout");

   D3D11_BUFFER_DESC bd = {};
   D3D11_SUBRESOURCE_DATA init = {};
   ID3D11Buffer *vb, *ib, *cb;
   bd.ByteWidth = sizeof(cube_vertices);
   bd.Usage = D3D11_USAGE_IMMUTABLE;
   bd.BindFlags = D3D11_BIND_VERTEX_BUFFER;
   init.pSysMem = cube_vertices;
   dx_check(dev->CreateBuffer(&bd, &init, &vb), "CreateBuffer(vertices)");
   bd.ByteWidth = sizeof(cube_indices);
   bd.BindFlags = D3D11_BIND_INDEX_BUFFER;
   init.pSysMem = cube_indices;
   dx_check(dev->CreateBuffer(&bd, &init, &ib), "CreateBuffer(indices)");
   bd.ByteWidth = sizeof(cube_mat);
   bd.Usage = D3D11_USAGE_DEFAULT;
   bd.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
   dx_check(dev->CreateBuffer(&bd, nullptr, &cb), "CreateBuffer(constants)");

   D3D11_RASTERIZER_DESC rd = {};
   rd.FillMode = D3D11_FILL_SOLID;
   rd.CullMode = D3D11_CULL_NONE;
   rd.DepthClipEnable = TRUE;
   ID3D11RasterizerState *rs;
   dx_check(dev->CreateRasterizerState(&rd, &rs), "CreateRasterizerState");

   UINT stride = sizeof(cube_vertex), offset = 0;
   D3D11_VIEWPORT vp = {0, 0, (float)CUBE_W, (float)CUBE_H, 0, 1};
   const float clear[4] = {0.20f, 0.10f, 0.10f, 1.0f};

   cube_clock clock;
   cube_clock_init(&clock, "dxcube11", argc, argv);
   do {
      if (!wlwin_poll(&win.wl))
         break;
      cube_mat mvp = cube_mvp(cube_time(&clock));
      ctx->UpdateSubresource(cb, 0, nullptr, &mvp, 0, 0);
      ctx->ClearRenderTargetView(rtv, clear);
      ctx->ClearDepthStencilView(dsv, D3D11_CLEAR_DEPTH, 1.0f, 0);
      ctx->OMSetRenderTargets(1, &rtv, dsv);
      ctx->RSSetViewports(1, &vp);
      ctx->RSSetState(rs);
      ctx->IASetInputLayout(layout);
      ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
      ctx->IASetVertexBuffers(0, 1, &vb, &stride, &offset);
      ctx->IASetIndexBuffer(ib, DXGI_FORMAT_R16_UINT, 0);
      ctx->VSSetShader(vs, nullptr, 0);
      ctx->VSSetConstantBuffers(0, 1, &cb);
      ctx->PSSetShader(ps, nullptr, 0);
      ctx->DrawIndexed(36, 0, 0);
      dx_check(sc->Present(cube_vsync() ? 1 : 0, 0), "Present");
   } while (cube_clock_tick(&clock));

   printf("dxcube11: %u frames, done\n", clock.total);
   return 0;
}

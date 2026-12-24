// What Direct3D 11 (DXVK native) sees of the driver, without a window: the feature
// level, then tessellation (11_0) and stores in vertex shaders (11_1), checked.
#include "dxnative.hpp"

#include <d3d11_1.h>

static ID3D11Device *dev;
static ID3D11DeviceContext *ctx;
static const unsigned WIDTH = 512;


static ID3D11Buffer *buffer(unsigned size, D3D11_USAGE usage, unsigned bind, const void *data = nullptr)
{
   D3D11_BUFFER_DESC d = {size, usage, bind, usage == D3D11_USAGE_STAGING ? (UINT)D3D11_CPU_ACCESS_READ : 0u, 0, 0};
   D3D11_SUBRESOURCE_DATA init = {data, 0, 0};
   ID3D11Buffer *b;
   dx_check(dev->CreateBuffer(&d, data ? &init : nullptr, &b), "CreateBuffer");
   return b;
}

static ID3D11VertexShader *vs(const char *file)
{
   ID3D11VertexShader *s;
   auto c = dx_shader(file);
   dx_check(dev->CreateVertexShader(c.data(), c.size(), nullptr, &s), file);
   return s;
}

// How often each pixel was drawn
static std::vector<uint8_t> read_target(ID3D11Texture2D *t)
{
   D3D11_TEXTURE2D_DESC d;
   t->GetDesc(&d);
   d.Usage = D3D11_USAGE_STAGING, d.BindFlags = 0, d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
   ID3D11Texture2D *s;
   dx_check(dev->CreateTexture2D(&d, nullptr, &s), "staging texture");
   ctx->CopyResource(s, t);
   D3D11_MAPPED_SUBRESOURCE m;
   dx_check(ctx->Map(s, 0, D3D11_MAP_READ, 0, &m), "Map");
   std::vector<uint8_t> out(WIDTH * WIDTH);
   for (unsigned y = 0; y < WIDTH; y++)
      for (unsigned x = 0; x < WIDTH; x++)
         out[y * WIDTH + x] = ((uint8_t *)m.pData)[y * m.RowPitch + x * 4];
   ctx->Unmap(s, 0);
   s->Release();
   return out;
}

int main()
{
   setenv("DXVK_WSI_DRIVER", "Wayland", 0);
   const D3D_FEATURE_LEVEL all[] = {D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1,
                                    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0};
   D3D_FEATURE_LEVEL fl;
   dx_check(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, all, 6, D3D11_SDK_VERSION, &dev, &fl,
                              &ctx), "D3D11CreateDevice");
   printf("Direct3D 11 feature level %x_%x\n", fl >> 12, (fl >> 8) & 15);
   if (fl < D3D_FEATURE_LEVEL_11_0)
      return 1;

   D3D11_TEXTURE2D_DESC td = {WIDTH, WIDTH, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT,
                              D3D11_BIND_RENDER_TARGET, 0, 0};
   ID3D11Texture2D *target;
   dx_check(dev->CreateTexture2D(&td, nullptr, &target), "target");
   ID3D11RenderTargetView *rtv;
   dx_check(dev->CreateRenderTargetView(target, nullptr, &rtv), "rtv");
   D3D11_BLEND_DESC bd = {};
   bd.RenderTarget[0] = {TRUE, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE, D3D11_BLEND_ONE,
                         D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL};
   ID3D11BlendState *add;
   dx_check(dev->CreateBlendState(&bd, &add), "blend state");
   D3D11_RASTERIZER_DESC rd = {};
   rd.FillMode = D3D11_FILL_SOLID, rd.CullMode = D3D11_CULL_NONE, rd.DepthClipEnable = TRUE;
   ID3D11RasterizerState *nocull;
   dx_check(dev->CreateRasterizerState(&rd, &nocull), "rasterizer state");
   auto c = dx_shader("feat_one_ps.dxbc");
   ID3D11PixelShader *ps;
   dx_check(dev->CreatePixelShader(c.data(), c.size(), nullptr, &ps), "ps");
   c = dx_shader("feat_hs.dxbc");
   ID3D11HullShader *hs;
   dx_check(dev->CreateHullShader(c.data(), c.size(), nullptr, &hs), "hs");
   c = dx_shader("feat_ds.dxbc");
   ID3D11DomainShader *ds;
   dx_check(dev->CreateDomainShader(c.data(), c.size(), nullptr, &ds), "ds");

   const D3D11_VIEWPORT vp = {0, 0, (float)WIDTH, (float)WIDTH, 0, 1};
   ctx->RSSetViewports(1, &vp);
   ctx->RSSetState(nocull);
   ctx->OMSetBlendState(add, nullptr, ~0u);
   ctx->PSSetShader(ps, nullptr, 0);
   ctx->OMSetRenderTargets(1, &rtv, nullptr);
   const float black[4] = {};
   int bad = 0;

   // the square as two triangles, then tessellated: each pixel once, and the same pixels
   ctx->ClearRenderTargetView(rtv, black);
   ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
   ctx->VSSetShader(vs("feat_plain_vs.dxbc"), nullptr, 0);
   ctx->Draw(6, 0);
   const auto want = read_target(target);
   unsigned covered = 0;
   for (uint8_t v : want)
      covered += v == 1;
   printf("square: %u pixels\n", covered);
   bad += covered != WIDTH * WIDTH * 9 / 16;

   ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_4_CONTROL_POINT_PATCHLIST);
   ctx->VSSetShader(vs("feat_corner_vs.dxbc"), nullptr, 0);
   ctx->HSSetShader(hs, nullptr, 0);
   ctx->DSSetShader(ds, nullptr, 0);
   for (float edge : {1.f, 2.5f, 7.f, 64.f})
      for (float inside : {1.f, 3.3f, 16.f, 64.f}) {
         const float f[4] = {edge, inside};
         ID3D11Buffer *cb = buffer(16, D3D11_USAGE_DEFAULT, D3D11_BIND_CONSTANT_BUFFER, f);
         ctx->HSSetConstantBuffers(0, 1, &cb);
         ctx->ClearRenderTargetView(rtv, black);
         ctx->Draw(4, 0);
         const auto got = read_target(target);
         unsigned wrong = 0;
         for (size_t i = 0; i < got.size(); i++)
            wrong += got[i] != want[i];
         printf("tessellation, edges %4.1f, inside %4.1f: %u pixels wrong\n", edge, inside, wrong);
         bad += wrong != 0;
         cb->Release();
      }
   ctx->HSSetShader(nullptr, nullptr, 0);
   ctx->DSSetShader(nullptr, nullptr, 0);

   if (fl >= D3D_FEATURE_LEVEL_11_1) {
      const unsigned n = 30000;
      const std::vector<uint32_t> zero(n);
      ID3D11Buffer *b = buffer(n * 4, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS, zero.data());
      ID3D11Buffer *s = buffer(n * 4, D3D11_USAGE_STAGING, 0);
      D3D11_UNORDERED_ACCESS_VIEW_DESC ud = {};
      ud.Format = DXGI_FORMAT_R32_UINT, ud.ViewDimension = D3D11_UAV_DIMENSION_BUFFER;
      ud.Buffer = {0, n, 0};
      ID3D11UnorderedAccessView *uav;
      dx_check(dev->CreateUnorderedAccessView(b, &ud, &uav), "uav");
      ctx->OMSetRenderTargetsAndUnorderedAccessViews(1, &rtv, nullptr, 1, 1, &uav, nullptr);
      ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
      ctx->VSSetShader(vs("feat_count_vs.dxbc"), nullptr, 0);
      ctx->Draw(n, 0);
      ctx->CopyResource(s, b);
      D3D11_MAPPED_SUBRESOURCE m;
      dx_check(ctx->Map(s, 0, D3D11_MAP_READ, 0, &m), "Map");
      unsigned wrong = 0;
      for (unsigned i = 0; i < n; i++)
         wrong += ((uint32_t *)m.pData)[i] != 1;
      printf("vertex shader stores: %u of %u vertices not counted once\n", wrong, n);
      bad += wrong != 0;
   }
   dx_check(dev->GetDeviceRemovedReason(), "the device");
   printf(bad ? "WRONG: %d\n" : "all right\n", bad);
   return bad != 0;
}

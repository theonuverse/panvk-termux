// Block-compressed textures through Direct3D 11 (DXVK native), without a window.
//
//   dxbc11 check                 every BC format in, copied around, and read back
//                                with CopyResource: bit for bit?
//   dxbc11 first                 is the first picture of a new pipeline right? DXVK
//                                draws it with one that is linked from libraries
//   dxbc11 show <out> <dds>...   the textures' first levels as the shader reads them,
//                                each into <out><n>.rgba (width, height, RGBA8)
//   dxbc11 scene <blocks> <set>  the frame times of a scene of BC textures
//
// scene: 8 planes over a target of 1920x1080, each blended over the last, each
// with 4 textures (2 anisotropic, 2 trilinear). <blocks>/<bc1a|bc3|...>.<set>:
// the textures' blocks. Settings (environment):
//   FMT=mix|bc1|bc2|bc3|bc4|bc5|bc6|bc7   mix: colours in BC1, BC3 and BC7, normals
//                                in BC5, masks in BC4, light in BC6H
//   SECONDS=8  COUNT=48 (textures of 1024x1024 with mips)
//   STREAM=0                     textures replaced with new ones per frame
//   LAYERS=8  FT=<file>          frame times in ms, one per line
#include "dxnative.hpp"

#include <d3d11.h>
#include <dxgi1_4.h>

#include <algorithm>
#include <chrono>
#include <cstring>

struct bc_format {
   const char *name, *file;
   DXGI_FORMAT format, as_uint;
   unsigned bytes;
};

static const bc_format formats[] = {
   {"BC1_UNORM", "bc1a", DXGI_FORMAT_BC1_UNORM, DXGI_FORMAT_R32G32_UINT, 8},
   {"BC1_UNORM_SRGB", "bc1a", DXGI_FORMAT_BC1_UNORM_SRGB, DXGI_FORMAT_R32G32_UINT, 8},
   {"BC2_UNORM", "bc3", DXGI_FORMAT_BC2_UNORM, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC3_UNORM", "bc3", DXGI_FORMAT_BC3_UNORM, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC3_UNORM_SRGB", "bc3", DXGI_FORMAT_BC3_UNORM_SRGB, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC4_UNORM", "bc4", DXGI_FORMAT_BC4_UNORM, DXGI_FORMAT_R32G32_UINT, 8},
   {"BC4_SNORM", "bc4", DXGI_FORMAT_BC4_SNORM, DXGI_FORMAT_R32G32_UINT, 8},
   {"BC5_UNORM", "bc5", DXGI_FORMAT_BC5_UNORM, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC5_SNORM", "bc5", DXGI_FORMAT_BC5_SNORM, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC6H_UF16", "bc6", DXGI_FORMAT_BC6H_UF16, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC6H_SF16", "bc6", DXGI_FORMAT_BC6H_SF16, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC7_UNORM", "bc7", DXGI_FORMAT_BC7_UNORM, DXGI_FORMAT_R32G32B32A32_UINT, 16},
   {"BC7_UNORM_SRGB", "bc7", DXGI_FORMAT_BC7_UNORM_SRGB, DXGI_FORMAT_R32G32B32A32_UINT, 16},
};

static ID3D11Device *dev;
static ID3D11DeviceContext *ctx;

static int env(const char *name, int other)
{
   const char *s = getenv(name);
   return s ? atoi(s) : other;
}

static void open_device()
{
   setenv("DXVK_WSI_DRIVER", "Wayland", 0);
   D3D_FEATURE_LEVEL fl;
   dx_check(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION,
                              &dev, &fl, &ctx), "D3D11CreateDevice");
}

static unsigned blocks_of(unsigned texels) { return (texels + 3) / 4; }

struct level {
   unsigned width, height, offset, pitch, size;
};

// a chain of levels in one buffer; its size
static size_t lay_out(unsigned w, unsigned h, unsigned mips, unsigned bytes, std::vector<level> &out)
{
   size_t at = 0;
   out.clear();
   for (unsigned m = 0; m < mips; m++) {
      const unsigned x = std::max(w >> m, 1u), y = std::max(h >> m, 1u), pitch = blocks_of(x) * bytes;
      out.push_back({x, y, (unsigned)at, pitch, pitch * blocks_of(y)});
      at += out.back().size;
   }
   return at;
}

static ID3D11Texture2D *texture(DXGI_FORMAT f, unsigned w, unsigned h, const std::vector<level> &l, const uint8_t *data,
                                D3D11_USAGE usage = D3D11_USAGE_DEFAULT)
{
   D3D11_TEXTURE2D_DESC d = {};
   d.Width = w;
   d.Height = h;
   d.MipLevels = l.size();
   d.ArraySize = 1;
   d.Format = f;
   d.SampleDesc.Count = 1;
   d.Usage = usage;
   d.BindFlags = usage == D3D11_USAGE_STAGING ? 0 : D3D11_BIND_SHADER_RESOURCE;
   d.CPUAccessFlags = usage == D3D11_USAGE_STAGING ? D3D11_CPU_ACCESS_READ : 0;
   std::vector<D3D11_SUBRESOURCE_DATA> init(l.size());
   for (size_t m = 0; data && m < l.size(); m++)
      init[m] = {data + l[m].offset, l[m].pitch, 0};
   ID3D11Texture2D *t;
   dx_check(dev->CreateTexture2D(&d, data ? init.data() : nullptr, &t), "CreateTexture2D");
   return t;
}

static ID3D11ShaderResourceView *view(ID3D11Texture2D *t)
{
   ID3D11ShaderResourceView *v;
   dx_check(dev->CreateShaderResourceView(t, nullptr, &v), "CreateShaderResourceView");
   return v;
}

// ---- check ---------------------------------------------------------------------

static uint32_t rng_state = 1;
static uint32_t rng()
{
   rng_state ^= rng_state << 13;
   rng_state ^= rng_state >> 17;
   return rng_state ^= rng_state << 5;
}

// the blocks that differ from what they should be
static unsigned compare(ID3D11Texture2D *t, const bc_format &f, unsigned w, unsigned h, const std::vector<level> &l,
                        const std::vector<uint8_t> &want)
{
   ID3D11Texture2D *s = texture(f.format, w, h, l, nullptr, D3D11_USAGE_STAGING);
   ctx->CopyResource(s, t);
   unsigned wrong = 0;
   for (unsigned m = 0; m < l.size(); m++) {
      D3D11_MAPPED_SUBRESOURCE map;
      dx_check(ctx->Map(s, m, D3D11_MAP_READ, 0, &map), "Map");
      for (unsigned y = 0; y < l[m].size / l[m].pitch; y++)
         for (unsigned x = 0; x < l[m].pitch; x += f.bytes)
            wrong += memcmp((const uint8_t *)map.pData + y * map.RowPitch + x, &want[l[m].offset + y * l[m].pitch + x],
                            f.bytes) != 0;
      ctx->Unmap(s, m);
   }
   s->Release();
   return wrong;
}

static int check()
{
   unsigned failures = 0;
   const unsigned sizes[][3] = {{512, 512, 10}, {256, 64, 9}, {300, 100, 9}, {16, 16, 5}, {4, 4, 3}};
   for (const bc_format &f : formats) {
      size_t blocks = 0;
      unsigned wrong[5] = {};
      for (const auto &s : sizes) {
         const unsigned w = s[0], h = s[1];
         std::vector<level> l;
         const size_t size = lay_out(w, h, s[2], f.bytes, l);
         std::vector<uint8_t> a(size), b(size);
         for (size_t i = 0; i < size; i += 4) {
            const uint32_t x = rng(), y = rng();
            memcpy(&a[i], &x, 4);
            memcpy(&b[i], &y, 4);
         }
         blocks += size / f.bytes;

         std::vector<uint8_t> first = a; // what t holds; a follows u

         // the data given at the creation
         ID3D11Texture2D *t = texture(f.format, w, h, l, a.data());
         wrong[0] += compare(t, f, w, h, l, a);
         // a copy of the texture
         ID3D11Texture2D *u = texture(f.format, w, h, l, b.data());
         wrong[1] += compare(u, f, w, h, l, b);
         ctx->CopyResource(u, t);
         wrong[1] += compare(u, f, w, h, l, a);
         // a region of every level that has more than one block, replaced from the CPU
         for (unsigned m = 0; m < l.size(); m++) {
            if (l[m].width < 16 || l[m].height < 16)
               continue;
            D3D11_BOX box = {4, 4, 0, l[m].width / 8 * 4, l[m].height / 8 * 4, 1};
            const unsigned at = l[m].offset + l[m].pitch + f.bytes;
            ctx->UpdateSubresource(u, m, &box, &b[at], l[m].pitch, 0);
            for (unsigned y = 0; y < (box.bottom - 4) / 4; y++)
               memcpy(&a[at + y * l[m].pitch], &b[at + y * l[m].pitch], (box.right - 4) / 4 * f.bytes);
         }
         wrong[2] += compare(u, f, w, h, l, a);
         // a region of every level from the other texture, GPU to GPU: its first 2x2 blocks one block further in
         for (unsigned m = 0; m < l.size(); m++) {
            if (l[m].width < 16 || l[m].height < 16)
               continue;
            D3D11_BOX box = {0, 0, 0, 8, 8, 1};
            ctx->CopySubresourceRegion(t, m, 4, 4, 0, u, m, &box);
            for (unsigned y = 0; y < 2; y++)
               memcpy(&first[l[m].offset + (y + 1) * l[m].pitch + f.bytes], &a[l[m].offset + y * l[m].pitch], 2 * f.bytes);
         }
         wrong[3] += compare(t, f, w, h, l, first);
         wrong[3] += compare(u, f, w, h, l, a);
         // through an uncompressed texture of blocks, and from there into a BC one
         if (s[0] == 512) {
            std::vector<level> one(1, level{w / 4, h / 4, 0, l[0].pitch, l[0].size});
            ID3D11Texture2D *raw = texture(f.as_uint, w / 4, h / 4, one, b.data());
            ctx->CopySubresourceRegion(u, 0, 0, 0, 0, raw, 0, nullptr);
            memcpy(a.data(), b.data(), l[0].size);
            wrong[4] += compare(u, f, w, h, l, a);
            raw->Release();
         }
         t->Release();
         u->Release();
      }
      printf("%-15s %7zu blocks; wrong after creation %u, CopyResource %u, UpdateSubresource %u, regions %u, from UINT %u\n",
             f.name, blocks, wrong[0], wrong[1], wrong[2], wrong[3], wrong[4]);
      for (unsigned w : wrong)
         failures += w;
   }
   printf("%s\n", failures ? "FAIL" : "PASS");
   return failures != 0;
}

// ---- drawing -------------------------------------------------------------------

struct constants {
   float tilt[4], place[4];
};

static ID3D11Buffer *cb;
static ID3D11VertexShader *vs;
static ID3D11SamplerState *samplers[2];

static ID3D11PixelShader *pixel_shader(const char *file)
{
   std::vector<char> b = dx_shader(file);
   ID3D11PixelShader *ps;
   dx_check(dev->CreatePixelShader(b.data(), b.size(), nullptr, &ps), "CreatePixelShader");
   return ps;
}

static ID3D11RenderTargetView *target(unsigned w, unsigned h, ID3D11Texture2D **t,
                                      DXGI_FORMAT f = DXGI_FORMAT_R8G8B8A8_UNORM)
{
   D3D11_TEXTURE2D_DESC d = {};
   d.Width = w;
   d.Height = h;
   d.MipLevels = d.ArraySize = 1;
   d.Format = f;
   d.SampleDesc.Count = 1;
   d.BindFlags = D3D11_BIND_RENDER_TARGET;
   dx_check(dev->CreateTexture2D(&d, nullptr, t), "CreateTexture2D(target)");
   ID3D11RenderTargetView *v;
   dx_check(dev->CreateRenderTargetView(*t, nullptr, &v), "CreateRenderTargetView");
   return v;
}

static void set_up()
{
   std::vector<char> b = dx_shader("bcscene_vs.dxbc");
   dx_check(dev->CreateVertexShader(b.data(), b.size(), nullptr, &vs), "CreateVertexShader");
   D3D11_BUFFER_DESC bd = {};
   bd.ByteWidth = sizeof(constants);
   bd.Usage = D3D11_USAGE_DYNAMIC;
   bd.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
   bd.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
   dx_check(dev->CreateBuffer(&bd, nullptr, &cb), "CreateBuffer");
   for (int i = 0; i < 2; i++) {
      D3D11_SAMPLER_DESC sd = {};
      sd.Filter = i ? D3D11_FILTER_MIN_MAG_MIP_LINEAR : D3D11_FILTER_ANISOTROPIC;
      sd.AddressU = sd.AddressV = sd.AddressW = D3D11_TEXTURE_ADDRESS_WRAP;
      sd.MaxAnisotropy = i ? 1 : 8;
      sd.MaxLOD = D3D11_FLOAT32_MAX;
      dx_check(dev->CreateSamplerState(&sd, &samplers[i]), "CreateSamplerState");
   }
   D3D11_RASTERIZER_DESC rd = {};
   rd.FillMode = D3D11_FILL_SOLID;
   rd.CullMode = D3D11_CULL_NONE;
   ID3D11RasterizerState *rs;
   dx_check(dev->CreateRasterizerState(&rd, &rs), "CreateRasterizerState");
   ctx->RSSetState(rs);
   ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
   ctx->VSSetShader(vs, nullptr, 0);
   ctx->VSSetConstantBuffers(0, 1, &cb);
   ctx->PSSetConstantBuffers(0, 1, &cb);
   ctx->PSSetSamplers(0, 2, samplers);
}

static void set_constants(const constants &c)
{
   D3D11_MAPPED_SUBRESOURCE map;
   dx_check(ctx->Map(cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &map), "Map(constants)");
   memcpy(map.pData, &c, sizeof(c));
   ctx->Unmap(cb, 0);
}

static ID3D11Texture2D *staging_copy(ID3D11Texture2D *t)
{
   D3D11_TEXTURE2D_DESC d;
   t->GetDesc(&d);
   d.Usage = D3D11_USAGE_STAGING;
   d.BindFlags = 0;
   d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
   ID3D11Texture2D *s;
   dx_check(dev->CreateTexture2D(&d, nullptr, &s), "CreateTexture2D(staging)");
   ctx->CopyResource(s, t);
   return s;
}

static void write_target(ID3D11Texture2D *t, unsigned w, unsigned h, const std::string &path)
{
   ID3D11Texture2D *s = staging_copy(t);
   D3D11_MAPPED_SUBRESOURCE map;
   dx_check(ctx->Map(s, 0, D3D11_MAP_READ, 0, &map), "Map(target)");
   FILE *f = fopen(path.c_str(), "wb");
   if (!f) {
      perror(path.c_str());
      exit(1);
   }
   const uint32_t size[2] = {w, h};
   fwrite(size, 4, 2, f);
   for (unsigned y = 0; y < h; y++)
      fwrite((const uint8_t *)map.pData + y * map.RowPitch, 4, w, f);
   fclose(f);
   ctx->Unmap(s, 0);
   s->Release();
}

// ---- show ----------------------------------------------------------------------

static std::vector<uint8_t> file(const std::string &path)
{
   std::vector<uint8_t> v;
   FILE *f = fopen(path.c_str(), "rb");
   if (!f) {
      perror(path.c_str());
      exit(1);
   }
   uint8_t buf[65536];
   size_t n;
   while ((n = fread(buf, 1, sizeof(buf), f)) > 0)
      v.insert(v.end(), buf, buf + n);
   fclose(f);
   return v;
}

static int show(int argc, char **argv)
{
   set_up();
   ID3D11PixelShader *ps = pixel_shader("bcscene_show.dxbc");
   for (int i = 1; i < argc; i++) {
      const std::vector<uint8_t> d = file(argv[i]);
      uint32_t head[32];
      memcpy(head, d.data(), sizeof(head));
      const unsigned h = head[3], w = head[4], code = head[21];
      size_t at = 128;
      DXGI_FORMAT f = DXGI_FORMAT_UNKNOWN;
      if (code == 0x31545844) /* DXT1 */
         f = DXGI_FORMAT_BC1_UNORM;
      else if (code == 0x33545844)
         f = DXGI_FORMAT_BC2_UNORM;
      else if (code == 0x35545844)
         f = DXGI_FORMAT_BC3_UNORM;
      else if (code == 0x30315844) { /* DX10: the format is in a second header */
         uint32_t v;
         memcpy(&v, &d[128], 4);
         f = (DXGI_FORMAT)v;
         at = 148;
      }
      const bc_format *b = nullptr;
      for (const bc_format &x : formats)
         if (x.format == f)
            b = &x;
      if (!b) {
         fprintf(stderr, "%s: no BC format I know\n", argv[i]);
         return 1;
      }
      std::vector<level> l;
      lay_out(w, h, 1, b->bytes, l);
      ID3D11Texture2D *t = texture(f, w, h, l, &d[at]), *rt;
      ID3D11ShaderResourceView *v = view(t);
      ID3D11RenderTargetView *rtv = target(w, h, &rt);
      const D3D11_VIEWPORT vp = {0, 0, (float)w, (float)h, 0, 1};
      ctx->OMSetRenderTargets(1, &rtv, nullptr);
      ctx->RSSetViewports(1, &vp);
      ctx->PSSetShader(ps, nullptr, 0);
      ctx->PSSetShaderResources(0, 1, &v);
      set_constants({{1, 0, 0, 1}, {1, 1, 0, 0}});
      ctx->Draw(4, 0);
      write_target(rt, w, h, std::string(argv[0]) + std::to_string(i - 1) + ".rgba");
      printf("%d %s %ux%u %s\n", i - 1, b->name, w, h, argv[i]);
      v->Release();
      t->Release();
      rtv->Release();
      rt->Release();
   }
   return 0;
}

// ---- first ---------------------------------------------------------------------

// A plain texture of one grey, read without a sampler, onto targets of formats that
// were not used before: each needs a new pipeline. Every byte must be the grey.
static int first()
{
   static const struct {
      const char *name;
      DXGI_FORMAT format;
      unsigned bytes;
   } targets[] = {{"R8G8B8A8", DXGI_FORMAT_R8G8B8A8_UNORM, 4}, {"B8G8R8A8", DXGI_FORMAT_B8G8R8A8_UNORM, 4},
                  {"R8G8", DXGI_FORMAT_R8G8_UNORM, 2}, {"R8", DXGI_FORMAT_R8_UNORM, 1}};
   const unsigned N = 64, grey = 200, draws = 3;
   const std::vector<uint8_t> texels(N * N * 4, grey);
   set_up();
   ID3D11PixelShader *ps = pixel_shader("bcscene_show.dxbc");
   ID3D11ShaderResourceView *v = view(texture(DXGI_FORMAT_R8G8B8A8_UNORM, N, N, {{N, N, 0, N * 4, N * N * 4}}, texels.data()));
   unsigned failures = 0;
   for (const auto &f : targets) {
      printf("%-9s wrong bytes in draw", f.name);
      for (unsigned i = 0; i < draws; i++) {
         ID3D11Texture2D *rt;
         ID3D11RenderTargetView *rtv = target(N, N, &rt, f.format);
         const D3D11_VIEWPORT vp = {0, 0, (float)N, (float)N, 0, 1};
         const float black[4] = {};
         ctx->ClearRenderTargetView(rtv, black);
         ctx->OMSetRenderTargets(1, &rtv, nullptr);
         ctx->RSSetViewports(1, &vp);
         ctx->PSSetShader(ps, nullptr, 0);
         ctx->PSSetShaderResources(0, 1, &v);
         set_constants({{1, 0, 0, 1}, {1, 1, 0, 0}});
         ctx->Draw(4, 0);
         ID3D11Texture2D *s = staging_copy(rt);
         D3D11_MAPPED_SUBRESOURCE map;
         dx_check(ctx->Map(s, 0, D3D11_MAP_READ, 0, &map), "Map(target)");
         unsigned wrong = 0;
         for (unsigned y = 0; y < N; y++)
            for (unsigned x = 0; x < N * f.bytes; x++)
               wrong += ((const uint8_t *)map.pData)[y * map.RowPitch + x] != grey;
         ctx->Unmap(s, 0);
         printf(" %u: %u%s", i + 1, wrong, i + 1 < draws ? "," : "\n");
         failures += wrong;
         s->Release();
         rtv->Release();
         rt->Release();
      }
   }
   printf("%s\n", failures ? "FAIL" : "PASS");
   return failures != 0;
}

// ---- scene ---------------------------------------------------------------------

#define SIDE 1024
#define MIPS 11

struct kind {
   const bc_format *f;
   std::vector<level> l;
   size_t size, next;
   std::vector<uint8_t> blocks;

   // another texture: the next blocks of the file, from the start again at its end
   ID3D11ShaderResourceView *make()
   {
      if (next + size > blocks.size())
         next = (next * 7 + 1009 * f->bytes) % (blocks.size() - size) / f->bytes * f->bytes;
      ID3D11Texture2D *t = texture(f->format, SIDE, SIDE, l, &blocks[next]);
      next += size;
      ID3D11ShaderResourceView *v = view(t);
      t->Release();
      return v;
   }
};

static int scene(const char *dir, const char *set)
{
   const std::string which = getenv("FMT") ? getenv("FMT") : "mix";
   const int seconds = env("SECONDS", 8), count = env("COUNT", 48) / 4 * 4, stream = env("STREAM", 0), layers = env("LAYERS", 8);
   const unsigned W = 1920, H = 1080;

   // what the 4 textures of a plane are
   std::vector<std::string> names[4];
   if (which == "mix") {
      names[0] = {"BC1_UNORM_SRGB", "BC7_UNORM_SRGB", "BC3_UNORM_SRGB"};
      names[1] = {"BC5_UNORM"};
      names[2] = {"BC4_UNORM"};
      names[3] = {"BC6H_UF16", "BC1_UNORM_SRGB"};
   } else {
      for (auto &n : names)
         n = {which == "bc1"   ? "BC1_UNORM"
              : which == "bc2" ? "BC2_UNORM"
              : which == "bc3" ? "BC3_UNORM"
              : which == "bc4" ? "BC4_UNORM"
              : which == "bc5" ? "BC5_UNORM"
              : which == "bc6" ? "BC6H_UF16"
                               : "BC7_UNORM"};
   }
   std::vector<kind> kinds;
   std::vector<unsigned> of(count);
   for (int i = 0; i < count; i++) {
      const std::string &n = names[i % 4][i / 4 % names[i % 4].size()];
      unsigned k = 0;
      while (k < kinds.size() && n != kinds[k].f->name)
         k++;
      if (k == kinds.size()) {
         kind x;
         for (const bc_format &f : formats)
            if (n == f.name)
               x.f = &f;
         x.size = lay_out(SIDE, SIDE, MIPS, x.f->bytes, x.l);
         x.next = 0;
         x.blocks = file(std::string(dir) + "/" + x.f->file + "." + set);
         while (x.blocks.size() <= x.size) /* small files: again and again */
            x.blocks.insert(x.blocks.end(), x.blocks.begin(), x.blocks.end());
         kinds.push_back(std::move(x));
      }
      of[i] = k;
   }
   std::vector<ID3D11ShaderResourceView *> t(count);
   for (int i = 0; i < count; i++)
      t[i] = kinds[of[i]].make();

   set_up();
   ID3D11PixelShader *ps = pixel_shader("bcscene_ps.dxbc");
   ID3D11Texture2D *rt;
   ID3D11RenderTargetView *rtv = target(W, H, &rt);
   D3D11_BLEND_DESC bd = {};
   bd.RenderTarget[0].BlendEnable = TRUE;
   bd.RenderTarget[0].SrcBlend = bd.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_SRC_ALPHA;
   bd.RenderTarget[0].DestBlend = bd.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
   bd.RenderTarget[0].BlendOp = bd.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
   bd.RenderTarget[0].RenderTargetWriteMask = 15;
   ID3D11BlendState *bs;
   dx_check(dev->CreateBlendState(&bd, &bs), "CreateBlendState");

   // two frames in flight
   ID3D11Query *done[2];
   D3D11_QUERY_DESC qd = {D3D11_QUERY_EVENT, 0};
   for (auto &q : done)
      dx_check(dev->CreateQuery(&qd, &q), "CreateQuery");

   std::vector<double> ms;
   typedef std::chrono::steady_clock clock;
   clock::time_point start, last;
   int replaced = 0;
   const int warm = 30;
   for (int n = 0;; n++) {
      if (n >= 2)
         while (ctx->GetData(done[n & 1], nullptr, 0, 0) != S_OK)
            usleep(50);
      const clock::time_point now = clock::now();
      if (n == warm)
         start = now;
      else if (n > warm)
         ms.push_back(std::chrono::duration<double, std::milli>(now - last).count());
      last = now;
      if (n > warm && std::chrono::duration<double>(now - start).count() > seconds)
         break;

      for (int i = 0; i < stream; i++) {
         const int k = replaced++ % count;
         t[k]->Release();
         t[k] = kinds[of[k]].make();
      }

      const D3D11_VIEWPORT vp = {0, 0, (float)W, (float)H, 0, 1};
      const float black[4] = {0, 0, 0, 1};
      ctx->OMSetRenderTargets(1, &rtv, nullptr);
      ctx->ClearRenderTargetView(rtv, black);
      ctx->RSSetViewports(1, &vp);
      ctx->OMSetBlendState(bs, nullptr, ~0u);
      ctx->PSSetShader(ps, nullptr, 0);
      for (int i = 0; i < layers; i++) {
         const float angle = 0.9f * i + 0.004f * n;
         set_constants({{0.55f, 0.35f * cosf(angle), 0.35f * sinf(angle), i ? 0.5f : 1.0f},
                        {1.0f + 0.13f * i, (1.0f + 0.13f * i) * H / W, 0.002f * n, 0.1f * i}});
         ID3D11ShaderResourceView *v[4];
         for (int j = 0; j < 4; j++)
            v[j] = t[((i + n / 16) * 4 + j) % count];
         ctx->PSSetShaderResources(0, 4, v);
         ctx->Draw(4, 0);
      }
      ctx->End(done[n & 1]);
      ctx->Flush();
   }

   if (const char *out = getenv("FT")) {
      FILE *f = fopen(out, "w");
      for (double x : ms)
         fprintf(f, "%.3f\n", x);
      fclose(f);
   }
   if (const char *out = getenv("SHOT"))
      write_target(rt, W, H, out);
   double sum = 0, worst = 0;
   int over = 0;
   for (double x : ms) {
      sum += x;
      over += x > 50;
   }
   std::vector<double> s = ms;
   std::sort(s.begin(), s.end());
   const size_t slow = std::max<size_t>(s.size() / 100, 1);
   for (size_t i = 0; i < slow; i++)
      worst += s[s.size() - 1 - i];
   printf("%-4s stream %d: %6.1f fps, median %6.2f ms, p99 %6.2f ms, 1%% low %6.1f fps, over 50 ms %d of %zu\n", which.c_str(),
          stream, 1000 * ms.size() / sum, s[s.size() / 2], s[s.size() * 99 / 100], 1000 * slow / worst, over, ms.size());

   /* What a game would see as its use of the GPU's memory. */
   IDXGIDevice *dxgi = nullptr;
   IDXGIAdapter *adapter = nullptr;
   IDXGIAdapter3 *adapter3 = nullptr;
   DXGI_QUERY_VIDEO_MEMORY_INFO mem = {};
   if (SUCCEEDED(dev->QueryInterface(__uuidof(IDXGIDevice), reinterpret_cast<void **>(&dxgi))) &&
       SUCCEEDED(dxgi->GetAdapter(&adapter)) &&
       SUCCEEDED(adapter->QueryInterface(__uuidof(IDXGIAdapter3), reinterpret_cast<void **>(&adapter3))) &&
       SUCCEEDED(adapter3->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mem)))
      printf("video memory in use: %.1f MiB\n", mem.CurrentUsage / 1048576.0);
   return 0;
}

int main(int argc, char **argv)
{
   const std::string what = argc > 1 ? argv[1] : "";
   if (!(what == "check" || what == "first" || (what == "show" && argc > 3) || (what == "scene" && argc == 4))) {
      fprintf(stderr, "usage: dxbc11 check | first | show <out> <dds>... | scene <blocks> <set>\n");
      return 1;
   }
   open_device();
   return what == "check" ? check() : what == "first" ? first() : what == "show" ? show(argc - 2, argv + 2) : scene(argv[2], argv[3]);
}

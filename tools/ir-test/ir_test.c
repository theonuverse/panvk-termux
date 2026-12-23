/*
 * D-0027b test: a render pass that is drawn in parts because its geometry does not fit into the
 * tiler heap (incremental rendering) gives the same image as one that is drawn at once.
 *
 *   ir_test [-p part/parts] [-l] [-v] [-n quads] [-r repeats] [-s loops] [-c chunks]
 *           [-g global priority] [-m: do not wait for other ir_tests] [filter ...]
 *
 * Every case is drawn with the normal heap and with PANVK_TILER_MAX_CHUNKS=2 and 3, each on a
 * device of its own. Every sample of every image is compared with a CPU reference and, bit for
 * bit, with the normal heap's. The driver says how often its out-of-memory handler ran: a small
 * heap that did not overflow, or a normal one that did, is an error of the test ("NOT SPLIT").
 * Each case runs in a worker process, so that a crash or a hang costs one case only. -c tests one
 * heap only (0: the normal one) and does not ask whether it overflowed.
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <math.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>
#include "ir_shaders.h"

#define ARRAY(a) (sizeof(a) / sizeof((a)[0]))
#define MAX_RT 8
#define DRAWS 6
#define MAX_FRAMES 3

static char current[300] = "setup";
static int loops = 1, loop, only = -1, priority; /* -s, -c, -g */
#define CHECK(x) do { VkResult r_ = (x); if (r_) { printf("ERROR %s, loop %d: line %d, %.60s = %d\n", current, loop, __LINE__, #x, r_); fflush(stdout); _exit(r_ == VK_ERROR_DEVICE_LOST ? 3 : r_ == VK_TIMEOUT ? 4 : 2); } } while (0)

typedef union { float f[4]; uint32_t u[4]; int32_t i[4]; } v4;

/* ---- Formats: component c of number h is ((h >> 8c) & mask) * scale + bias ---- */
enum kind { F, I, U };
struct fmt { const char *name; VkFormat vk; enum kind k; uint32_t mask[4]; float scale[4]; float bias; int flags; };
#define BLEND 1
#define SRGB 2
#define S(a, b, c, d) {1.f / (a), 1.f / (b), 1.f / (c), 1.f / (d)}
static const struct fmt fmts[] = {
   {"rgba8", VK_FORMAT_R8G8B8A8_UNORM, F, {255, 255, 255, 255}, S(255, 255, 255, 255), 0, BLEND},
   {"r8", VK_FORMAT_R8_UNORM, F, {255}, S(255, 1, 1, 1), 0, BLEND},
   {"rg8", VK_FORMAT_R8G8_UNORM, F, {255, 255}, S(255, 255, 1, 1), 0, BLEND},
   {"bgra8", VK_FORMAT_B8G8R8A8_UNORM, F, {255, 255, 255, 255}, S(255, 255, 255, 255), 0, BLEND},
   {"srgba8", VK_FORMAT_R8G8B8A8_SRGB, F, {255, 255, 255, 255}, S(255, 255, 255, 255), 0, SRGB},
   {"rgba8s", VK_FORMAT_R8G8B8A8_SNORM, F, {127, 127, 127, 127}, S(127, 127, 127, 127), 0, 0},
   {"rgb10a2", VK_FORMAT_A2B10G10R10_UNORM_PACK32, F, {255, 255, 255, 3}, S(1023, 1023, 1023, 3), 0, 0},
   {"rgb565", VK_FORMAT_R5G6B5_UNORM_PACK16, F, {31, 63, 31}, S(31, 63, 31, 1), 0, 0},
   {"rgb5a1", VK_FORMAT_A1R5G5B5_UNORM_PACK16, F, {31, 31, 31, 1}, S(31, 31, 31, 1), 0, 0},
   {"rgba4", VK_FORMAT_R4G4B4A4_UNORM_PACK16, F, {15, 15, 15, 15}, S(15, 15, 15, 15), 0, 0},
   {"r16", VK_FORMAT_R16_UNORM, F, {255}, S(65535, 1, 1, 1), 0, 0},
   {"rgba16", VK_FORMAT_R16G16B16A16_UNORM, F, {255, 255, 255, 255}, S(65535, 65535, 65535, 65535), 0, 0},
   {"rgba16s", VK_FORMAT_R16G16B16A16_SNORM, F, {255, 255, 255, 255}, S(32767, 32767, 32767, 32767), 0, 0},
   {"r16f", VK_FORMAT_R16_SFLOAT, F, {255}, S(1, 1, 1, 1), 0, BLEND},
   {"rgba16f", VK_FORMAT_R16G16B16A16_SFLOAT, F, {255, 255, 255, 255}, S(1, 1, 1, 1), -128, BLEND},
   {"r11g11b10f", VK_FORMAT_B10G11R11_UFLOAT_PACK32, F, {63, 63, 31}, S(1, 1, 1, 1), 0, 0},
   {"r32f", VK_FORMAT_R32_SFLOAT, F, {255}, S(1, 1, 1, 1), -128, BLEND},
   {"rg32f", VK_FORMAT_R32G32_SFLOAT, F, {255, 255}, S(1, 1, 1, 1), -128, 0},
   {"rgba32f", VK_FORMAT_R32G32B32A32_SFLOAT, F, {255, 255, 255, 255}, S(1, 1, 1, 1), -128, BLEND},
   {"r8ui", VK_FORMAT_R8_UINT, U, {255}},
   {"rgba8ui", VK_FORMAT_R8G8B8A8_UINT, U, {255, 255, 255, 255}},
   {"rgb10a2ui", VK_FORMAT_A2B10G10R10_UINT_PACK32, U, {255, 255, 255, 3}},
   {"rg16ui", VK_FORMAT_R16G16_UINT, U, {255, 255}},
   {"rgba16ui", VK_FORMAT_R16G16B16A16_UINT, U, {255, 255, 255, 255}},
   {"r32ui", VK_FORMAT_R32_UINT, U, {~0u}},
   {"rg32ui", VK_FORMAT_R32G32_UINT, U, {~0u, ~0u}},
   {"rgba32ui", VK_FORMAT_R32G32B32A32_UINT, U, {~0u, ~0u, ~0u, ~0u}},
   {"rgba8i", VK_FORMAT_R8G8B8A8_SINT, I, {255, 255, 255, 255}, {0}, -128},
   {"rgba16i", VK_FORMAT_R16G16B16A16_SINT, I, {255, 255, 255, 255}, {0}, -128},
   {"r32i", VK_FORMAT_R32_SINT, I, {255}, {0}, -128},
   {"rgba32i", VK_FORMAT_R32G32B32A32_SINT, I, {255, 255, 255, 255}, {0}, -128},
};
static int fmt_of(const char *n)
{
   for (unsigned i = 0; i < ARRAY(fmts); i++)
      if (!strcmp(fmts[i].name, n))
         return i;
   abort();
}

/* ---- A case ---- */
enum comp { C_DEFAULT, C_NONE, C_LINEAR, C_FIXED };
enum blend { B_NONE, B_ADD, B_MIX };
enum zs { ZS_NONE, ZS_D16, ZS_D32, ZS_D24S8, ZS_D32S8, ZS_S8, ZS_X8D24 };
#define BIND_Z 1
#define BIND_S 2
#define LOAD VK_ATTACHMENT_LOAD_OP_LOAD
#define CLEAR VK_ATTACHMENT_LOAD_OP_CLEAR
#define DONT VK_ATTACHMENT_LOAD_OP_DONT_CARE
#define NONE VK_ATTACHMENT_LOAD_OP_NONE_KHR
#define ST_STORE VK_ATTACHMENT_STORE_OP_STORE
#define ST_DONT VK_ATTACHMENT_STORE_OP_DONT_CARE
#define ST_NONE VK_ATTACHMENT_STORE_OP_NONE
struct test {
   char name[120];
   int nrt, fmt[MAX_RT];
   uint32_t null_rts;         /* targets without an image */
   enum comp comp;
   enum zs zs;
   int bind;                  /* BIND_Z | BIND_S */
   int samples;
   int ms2ss;                 /* samples in the render pass, the images have one */
   VkResolveModeFlagBits resolve, zresolve;
   VkAttachmentLoadOp load, zload, sload;
   VkAttachmentStoreOp store, zstore, sstore;
   VkRect2D ra;               /* extent 0: all */
   int size, layers;
   uint32_t views;
   int dim3;
   enum blend blend;
   int ztest, stest;          /* ztest: LESS and write; stest: GREATER 4, increment */
   int nowrite;               /* color write mask 0 */
   int discard, fsdepth, count, oq, input, tile, gs, xfb, viewports; /* viewports 2: a quarter of the image each */
   int secondary, simul, suspend, frames, queues;
};
static struct test tests[1000];
static int ntests;

/* ---- The scene, as in ir_scene.vert ---- */
static uint32_t nquads, all_quads = 60000;
static uint32_t hash(uint32_t x)
{
   x ^= x >> 16; x *= 0x7feb352du;
   x ^= x >> 15; x *= 0x846ca68bu;
   return x ^ (x >> 16);
}
struct quad { uint32_t h; float z, x0, y0, x1, y1; };
static struct quad quad_at(uint32_t p, uint32_t n, uint32_t seed, uint32_t size)
{
   const uint32_t a = hash(p * 2 + seed), b = hash(p * 2 + 1 + seed + 0x9e3779b9u);
   const uint32_t t = p * 5 / n, block = size / 4;
   const uint32_t zone = t < 2 ? (a & 1) * 2 : t == 2 ? 2 : 1 + (a & 1);
   const uint32_t by = (a >> 1) & 3, bx = (zone - 2 * by) & 3;
   const uint32_t x = bx * block * 4 + (a >> 12) % ((block - 4) * 4), y = by * block * 4 + (b & 0xffff) % ((block - 4) * 4);
   const uint32_t w = 4 + (b >> 16) % 9, h = 4 + (b >> 20) % 9;
   return (struct quad){hash(a ^ b), (b >> 24) / 256.f, x / 4.f + 1 / 32.f, y / 4.f + 1 / 32.f, (x + w) / 4.f + 1 / 32.f, (y + h) / 4.f + 1 / 32.f};
}
static const float spos1[1][2] = {{.5, .5}}, spos2[2][2] = {{.75, .75}, {.25, .25}},
   spos4[4][2] = {{.375, .125}, {.875, .375}, {.125, .625}, {.625, .875}},
   spos8[8][2] = {{.5625, .3125}, {.4375, .6875}, {.8125, .5625}, {.3125, .1875}, {.1875, .8125}, {.0625, .4375}, {.6875, .9375}, {.9375, .0625}},
   spos16[16][2] = {{.5625, .5625}, {.4375, .3125}, {.3125, .625}, {.75, .4375}, {.1875, .375}, {.625, .8125}, {.8125, .6875}, {.6875, .1875},
                    {.375, .875}, {.5, .0625}, {.25, .125}, {.125, .75}, {0, .5}, {.9375, .25}, {.875, .9375}, {.0625, 0}};
static const float (*spos(int n))[2]
{
   return n == 1 ? spos1 : n == 2 ? spos2 : n == 4 ? spos4 : n == 8 ? spos8 : spos16;
}

static uint32_t mask_of(const struct test *t, int rt, int c)
{
   const uint32_t m = fmts[t->fmt[rt]].mask[c];
   return t->blend == B_ADD ? (m ? 1 : 0) : m;
}
static v4 value(const struct test *t, uint32_t h, int rt)
{
   const struct fmt *f = &fmts[t->fmt[rt]];
   v4 r;
   for (int c = 0; c < 4; c++) {
      const uint32_t m = mask_of(t, rt, c), k = ((h * (2 * rt + 1) + rt) >> (8 * c)) & m;
      if (f->k == U) r.u[c] = m ? k : c == 3;
      else if (f->k == I) r.i[c] = m ? (int)k + (int)f->bias : c == 3;
      else r.f[c] = m ? k * f->scale[c] + (t->blend == B_ADD ? 0 : f->bias) : c == 3;
   }
   return r;
}

/* ---- What must be in the images ---- */
struct ref {
   v4 *c[MAX_RT], *res[MAX_RT];
   uint8_t *known[MAX_RT];
   float *z, *zres;
   uint8_t *s, *sres;
   uint32_t *count;
   uint64_t oq[2];
};
#define AT(l, s, x, y) ((((size_t)(l) * ns + (s)) * size + (y)) * size + (x))

static uint32_t clear_h(void) { return 0x05030b07u; }

static void reference(const struct test *t, uint32_t seed, struct ref *r)
{
   const int size = t->size, layers = t->layers, ns = t->ms2ss ? t->ms2ss : t->samples;
   const size_t n = (size_t)size * size * layers * ns, n1 = (size_t)size * size * layers;
   const int x0 = t->ra.offset.x, y0 = t->ra.offset.y, x1 = x0 + (int)t->ra.extent.width, y1 = y0 + (int)t->ra.extent.height;
   const float (*sp)[2] = spos(ns);

   for (int rt = 0; rt < t->nrt; rt++) {
      r->c[rt] = malloc(n * sizeof(v4));
      r->known[rt] = malloc(n);
   }
   r->z = malloc(n * 4);
   r->s = malloc(n);
   r->count = calloc(size * size, 4);
   r->oq[0] = r->oq[1] = 0;

   /* Before the render pass, and its load op */
   for (int l = 0; l < layers; l++)
   for (int s = 0; s < ns; s++)
   for (int y = 0; y < size; y++)
   for (int x = 0; x < size; x++) {
      const size_t i = AT(l, s, x, y);
      const uint32_t h = hash(x + y * 1024 + (t->ms2ss ? 0 : s) * 0x10000000u + l * 0x200000u + 0xabcdu);
      const int in = x >= x0 && x < x1 && y >= y0 && y < y1 && (!t->views || (t->views >> l & 1));
      for (int rt = 0; rt < t->nrt; rt++) {
         r->c[rt][i] = value(t, in && t->load == CLEAR ? clear_h() : h, rt);
         r->known[rt][i] = !(in && t->load == DONT);
      }
      r->z[i] = in && (t->bind & BIND_Z) && t->zload == CLEAR ? 1.f : (h >> 24) / 256.f;
      r->s[i] = in && (t->bind & BIND_S) && t->sload == CLEAR ? 1 : 3;
   }

   for (int rep = 0; rep < (t->simul ? 2 : 1); rep++)
   for (uint32_t p = 0; p < nquads; p++) {
      const struct quad q = quad_at(p, nquads, seed, size);
      const int only = t->layers > 1 && !t->views ? (int)(hash(q.h) % layers) : -1;
      const uint32_t draw = p / (nquads / DRAWS);
      for (int l = 0; l < layers; l++) {
         if (only >= 0 ? l != only : t->views ? !(t->views >> l & 1) : l != 0)
            continue;
         const uint32_t h = t->views ? q.h ^ l * 0x01000193u : q.h;
         for (int y = q.y0 < y0 ? y0 : (int)q.y0; y < y1 && y <= (int)q.y1; y++)
         for (int x = q.x0 < x0 ? x0 : (int)q.x0; x < x1 && x <= (int)q.x1; x++)
         for (int s = 0; s < ns; s++) {
            const float sx = x + sp[s][0], sy = y + sp[s][1];
            if (sx < q.x0 || sx >= q.x1 || sy < q.y0 || sy >= q.y1)
               continue;
            const size_t i = AT(l, s, x, y);
            if (t->viewports == 2 && (q.h & 3) != (uint32_t)(x >= size / 2) + 2 * (y >= size / 2))
               continue;
            if (t->count)
               r->count[y * size + x]++;
            if (t->discard && (q.h >> 28 & 3) == 0)
               continue;
            const float z = t->fsdepth ? (q.h >> 20 & 255) / 256.f : q.z;
            if (t->stest && !(4 > r->s[i]))
               continue;
            if (t->ztest && !(z < r->z[i]))
               continue;
            if (t->ztest)
               r->z[i] = z;
            if (t->stest)
               r->s[i]++;
            r->oq[draw >= 2]++;
            for (int rt = 0; rt < t->nrt && !t->nowrite; rt++) {
               v4 v = value(t, h, rt), *d = &r->c[rt][i];
               if (t->tile && rt == 0)
                  v.u[0] = d->u[0] * 3 + h;
               for (int c = 0; c < 4; c++) {
                  if (!mask_of(t, rt, c))
                     continue;
                  if (t->blend == B_ADD) d->f[c] += v.f[c];
                  else if (t->blend == B_MIX) d->f[c] = (d->f[c] + v.f[c]) * .5f;
                  else d->u[c] = v.u[c];
               }
               r->known[rt][i] |= t->blend == B_NONE;
            }
         }
      }
   }
   if (t->input) {
      /* ir_input.frag: target 1 is target 0 and the depth */
      for (int l = 0; l < layers; l++)
      for (int y = y0; y < y1; y++)
      for (int x = x0; x < x1; x++) {
         const size_t i = AT(l, 0, x, y);
         r->c[1][i] = (v4){.u = {r->c[0][i].u[0], (uint32_t)(r->z[i] * 256.f + .5f), 0, 0}};
         r->known[1][i] = 1;
      }
   }

   /* Resolves */
   if (t->resolve) {
      for (int rt = 0; rt < t->nrt; rt++) {
         r->res[rt] = malloc(n1 * sizeof(v4));
         for (int l = 0; l < layers; l++)
         for (int y = 0; y < size; y++)
         for (int x = 0; x < size; x++) {
            v4 o = r->c[rt][AT(l, 0, x, y)];
            for (int c = 0; c < 4 && t->resolve == VK_RESOLVE_MODE_AVERAGE_BIT; c++) {
               o.f[c] = 0;
               for (int s = 0; s < ns; s++)
                  o.f[c] += r->c[rt][AT(l, s, x, y)].f[c];
               o.f[c] /= ns;
            }
            r->res[rt][((size_t)l * size + y) * size + x] = o;
         }
      }
   }
   if (t->zresolve) {
      r->zres = malloc(n1 * 4);
      r->sres = malloc(n1);
      for (int l = 0; l < layers; l++)
      for (int y = 0; y < size; y++)
      for (int x = 0; x < size; x++) {
         float z = r->z[AT(l, 0, x, y)];
         for (int s = 1; s < ns; s++) {
            const float o = r->z[AT(l, s, x, y)];
            if (t->zresolve == VK_RESOLVE_MODE_MIN_BIT && o < z) z = o;
            if (t->zresolve == VK_RESOLVE_MODE_MAX_BIT && o > z) z = o;
         }
         r->zres[((size_t)l * size + y) * size + x] = z;
         r->sres[((size_t)l * size + y) * size + x] = r->s[AT(l, 0, x, y)];
      }
   }
}
static void ref_free(struct ref *r)
{
   for (int rt = 0; rt < MAX_RT; rt++) {
      free(r->c[rt]);
      free(r->res[rt]);
      free(r->known[rt]);
   }
   free(r->z); free(r->zres); free(r->s); free(r->sres); free(r->count);
   *r = (struct ref){0};
}

/* ---- Vulkan ---- */
struct vk {
   VkInstance inst;
   VkPhysicalDevice pdev;
   VkDevice dev;
   VkQueue queue[2];
   VkCommandPool pool;
   VkPhysicalDeviceMemoryProperties mp;
   VkDescriptorSetLayout dsl, rdsl;
   VkPipelineLayout pl, rpl;
   VkDescriptorPool dp;
};
static struct vk vk;
static VkInstance the_inst;

/* Everything made on a device, destroyed in the opposite order */
enum trash_kind { T_MEM, T_BUF, T_IMG, T_VIEW, T_MODULE, T_PIPE, T_QPOOL, T_FENCE };
static struct { enum trash_kind k; uint64_t h; } trash[4096];
static int ntrash;
static void track(enum trash_kind k, void *h)
{
   if (ntrash == ARRAY(trash))
      abort();
   trash[ntrash].k = k;
   trash[ntrash++].h = (uint64_t)(uintptr_t)h;
}
static void empty_trash(void)
{
   while (ntrash) {
      void *h = (void *)(uintptr_t)trash[--ntrash].h;
      switch (trash[ntrash].k) {
      case T_MEM: vkFreeMemory(vk.dev, h, NULL); break;
      case T_BUF: vkDestroyBuffer(vk.dev, h, NULL); break;
      case T_IMG: vkDestroyImage(vk.dev, h, NULL); break;
      case T_VIEW: vkDestroyImageView(vk.dev, h, NULL); break;
      case T_MODULE: vkDestroyShaderModule(vk.dev, h, NULL); break;
      case T_PIPE: vkDestroyPipeline(vk.dev, h, NULL); break;
      case T_QPOOL: vkDestroyQueryPool(vk.dev, h, NULL); break;
      case T_FENCE: vkDestroyFence(vk.dev, h, NULL); break;
      }
   }
   vkDestroyCommandPool(vk.dev, vk.pool, NULL);
   vkDestroyDescriptorPool(vk.dev, vk.dp, NULL);
   vkDestroyPipelineLayout(vk.dev, vk.pl, NULL);
   vkDestroyPipelineLayout(vk.dev, vk.rpl, NULL);
   vkDestroyDescriptorSetLayout(vk.dev, vk.dsl, NULL);
   vkDestroyDescriptorSetLayout(vk.dev, vk.rdsl, NULL);
}

static VkDeviceMemory alloc(VkMemoryRequirements r, VkMemoryPropertyFlags want, const void *next)
{
   uint32_t t = 0;
   VkDeviceMemory m;
   while (t < vk.mp.memoryTypeCount && (!(r.memoryTypeBits & (1u << t)) || (vk.mp.memoryTypes[t].propertyFlags & want) != want))
      t++;
   if (t == vk.mp.memoryTypeCount)
      return alloc(r, want & ~VK_MEMORY_PROPERTY_HOST_CACHED_BIT, next);
   CHECK(vkAllocateMemory(vk.dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, next, r.size, t}, NULL, &m));
   track(T_MEM, m);
   return m;
}
struct buf { VkBuffer b; VkDeviceMemory m; void *map; };
static struct buf buffer(VkDeviceSize size, VkBufferUsageFlags usage)
{
   struct buf b;
   VkMemoryRequirements r;
   CHECK(vkCreateBuffer(vk.dev, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage}, NULL, &b.b));
   track(T_BUF, b.b);
   vkGetBufferMemoryRequirements(vk.dev, b.b, &r);
   b.m = alloc(r, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT | VK_MEMORY_PROPERTY_HOST_CACHED_BIT, NULL);
   CHECK(vkBindBufferMemory(vk.dev, b.b, b.m, 0));
   CHECK(vkMapMemory(vk.dev, b.m, 0, VK_WHOLE_SIZE, 0, &b.map));
   return b;
}
static VkShaderModule module(const uint32_t *code, size_t size)
{
   VkShaderModule m;
   CHECK(vkCreateShaderModule(vk.dev, &(VkShaderModuleCreateInfo){.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code}, NULL, &m));
   track(T_MODULE, m);
   return m;
}
#define MOD(n) module(n, sizeof(n))

struct image { VkImage img; VkImageView view, zview, sview; int samples; VkFormat fmt; };

static const VkFormat zsfmts[] = {0, VK_FORMAT_D16_UNORM, VK_FORMAT_D32_SFLOAT, VK_FORMAT_D24_UNORM_S8_UINT, VK_FORMAT_D32_SFLOAT_S8_UINT, VK_FORMAT_S8_UINT, VK_FORMAT_X8_D24_UNORM_PACK32};
static VkImageAspectFlags zs_aspects(enum zs z)
{
   return (z != ZS_S8 ? VK_IMAGE_ASPECT_DEPTH_BIT : 0) | (z == ZS_S8 || z == ZS_D24S8 || z == ZS_D32S8 ? VK_IMAGE_ASPECT_STENCIL_BIT : 0);
}

static int image_ok(const struct test *t, VkFormat f, int samples, VkImageUsageFlags usage, VkImageCreateFlags flags)
{
   VkImageFormatProperties p;
   const VkImageTiling til = t->comp == C_LINEAR ? VK_IMAGE_TILING_LINEAR : VK_IMAGE_TILING_OPTIMAL;
   return !vkGetPhysicalDeviceImageFormatProperties(vk.pdev, f, t->dim3 ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D, til, usage, flags, &p) &&
      (p.sampleCounts & samples) && p.maxArrayLayers >= (t->dim3 ? 1u : (uint32_t)t->layers);
}

static struct image image(const struct test *t, VkFormat f, int samples, int zs, int ms2ss)
{
   struct image im = {.samples = samples, .fmt = f};
   VkMemoryRequirements r;
   const VkImageAspectFlags as = zs ? zs_aspects(t->zs) : VK_IMAGE_ASPECT_COLOR_BIT;
   const VkImageUsageFlags usage = VK_IMAGE_USAGE_SAMPLED_BIT | (zs ? VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT : VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT) |
      (t->input ? VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT : 0);
   const VkImageCreateFlags flags = (t->dim3 && !zs ? VK_IMAGE_CREATE_2D_ARRAY_COMPATIBLE_BIT : 0) | (ms2ss ? VK_IMAGE_CREATE_MULTISAMPLED_RENDER_TO_SINGLE_SAMPLED_BIT_EXT : 0);
   if (!image_ok(t, f, samples, usage, flags))
      return im;
   VkImageCompressionControlEXT cc = {VK_STRUCTURE_TYPE_IMAGE_COMPRESSION_CONTROL_EXT, NULL, VK_IMAGE_COMPRESSION_DISABLED_EXT};
   /* The driver has AFRC, but only this knob of its own turns it on: 4 bits per component */
   if (t->comp == C_FIXED)
      setenv("PANVK_AFRC_RATE", "4", 1);
   CHECK(vkCreateImage(vk.dev, &(VkImageCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .pNext = t->comp == C_NONE ? &cc : NULL, .flags = flags,
      .imageType = t->dim3 ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D, .format = f, .extent = {t->size, t->size, t->dim3 ? t->layers : 1},
      .mipLevels = 1, .arrayLayers = t->dim3 ? 1 : t->layers, .samples = samples,
      .tiling = t->comp == C_LINEAR ? VK_IMAGE_TILING_LINEAR : VK_IMAGE_TILING_OPTIMAL, .usage = usage}, NULL, &im.img));
   track(T_IMG, im.img);
   unsetenv("PANVK_AFRC_RATE");
   vkGetImageMemoryRequirements(vk.dev, im.img, &r);
   if (t->comp == C_FIXED && !zs && r.size > (VkDeviceSize)t->size * t->size * t->layers * 3) {
      printf("ERROR %s: not compressed at a fixed rate, %llu bytes\n", current, (unsigned long long)r.size);
      fflush(stdout);
      _exit(2);
   }
   CHECK(vkBindImageMemory(vk.dev, im.img, alloc(r, 0, NULL), 0));
   VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = im.img, .viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY,
      .format = f, .subresourceRange = {as, 0, 1, 0, t->layers}};
   CHECK(vkCreateImageView(vk.dev, &vi, NULL, &im.view));
   track(T_VIEW, im.view);
   if (t->dim3) {
      vi.viewType = VK_IMAGE_VIEW_TYPE_3D;
      vi.subresourceRange.layerCount = 1;
   }
   if (as & (VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_COLOR_BIT)) {
      vi.subresourceRange.aspectMask = as & (VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_COLOR_BIT);
      CHECK(vkCreateImageView(vk.dev, &vi, NULL, &im.zview));
      track(T_VIEW, im.zview);
   }
   if (as & VK_IMAGE_ASPECT_STENCIL_BIT) {
      vi.subresourceRange.aspectMask = VK_IMAGE_ASPECT_STENCIL_BIT;
      CHECK(vkCreateImageView(vk.dev, &vi, NULL, &im.sview));
      track(T_VIEW, im.sview);
   }
   return im;
}

static VkCommandBuffer cmdbuf(int secondary)
{
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(vk.dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
      .commandPool = vk.pool, .level = secondary ? VK_COMMAND_BUFFER_LEVEL_SECONDARY : VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1}, &cb));
   return cb;
}
static void barrier(VkCommandBuffer cb)
{
   const VkAccessFlags2 all = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
   vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
      .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, all,
         VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, all}});
}

enum pipe_kind { P_FILL, P_SCENE, P_INPUT };
static VkPipeline pipeline(const struct test *t, enum pipe_kind what, int samples, int ms2ss, VkFormat zfmt, VkFormat sfmt)
{
   const enum kind k = fmts[t->fmt[0]].k;
   const int fill = what == P_FILL, scene = what == P_SCENE;
   VkShaderModule vs = !scene ? MOD(ir_fill_vert) : t->xfb ? MOD(ir_scene_xfb) : MOD(ir_scene_vert), fs;
   if (what == P_INPUT)
      fs = MOD(ir_input_frag);
   else if (fill)
      fs = k == F ? MOD(ir_fill_f) : k == I ? MOD(ir_fill_i) : MOD(ir_fill_u);
   else if (t->tile)
      fs = MOD(ir_scene_tile);
   else if (t->fsdepth)
      fs = k == F ? MOD(ir_scene_depth_f) : MOD(ir_scene_depth_u);
   else
      fs = k == F ? MOD(ir_scene_f) : k == I ? MOD(ir_scene_i) : MOD(ir_scene_u);
   const VkBool32 spec[2] = {t->discard, t->count};
   VkPipelineShaderStageCreateInfo st[3] = {
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, vs, "main"},
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_FRAGMENT_BIT, fs, "main",
         scene ? &(VkSpecializationInfo){2, (VkSpecializationMapEntry[]){{0, 0, 4}, {1, 4, 4}}, 8, spec} : NULL}};
   int nst = 2;
   if (scene && (t->gs || t->viewports))
      st[nst++] = (VkPipelineShaderStageCreateInfo){VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_GEOMETRY_BIT, t->viewports ? MOD(ir_scene_geom_vp) : MOD(ir_scene_geom), "main"};

   VkFormat cf[MAX_RT];
   VkPipelineColorBlendAttachmentState ba[MAX_RT];
   for (int i = 0; i < t->nrt; i++) {
      cf[i] = t->null_rts >> i & 1 ? VK_FORMAT_UNDEFINED : fmts[t->fmt[i]].vk;
      ba[i] = (VkPipelineColorBlendAttachmentState){.colorWriteMask = (scene && t->nowrite) || (what == P_INPUT && i != 1) ? 0 : 0xf};
      if (scene && t->blend == B_ADD)
         ba[i] = (VkPipelineColorBlendAttachmentState){1, VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE, 0, VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE, 0, 0xf};
      if (scene && t->blend == B_MIX)
         ba[i] = (VkPipelineColorBlendAttachmentState){1, VK_BLEND_FACTOR_CONSTANT_COLOR, VK_BLEND_FACTOR_CONSTANT_COLOR, 0, VK_BLEND_FACTOR_CONSTANT_COLOR, VK_BLEND_FACTOR_CONSTANT_COLOR, 0, 0xf};
   }
   const VkRect2D all = {{0, 0}, {t->size, t->size}};
   VkRect2D sc[4];
   VkViewport vp[4];
   const int nvp = scene && t->viewports ? 4 : 1;
   for (int i = 0; i < 4; i++) {
      sc[i] = fill ? all : t->ra;
      if (nvp > 1 && t->viewports == 2)
         sc[i] = (VkRect2D){{(i & 1) * t->size / 2, (i >> 1) * t->size / 2}, {t->size / 2, t->size / 2}};
      vp[i] = nvp == 1 ? (VkViewport){0, 0, t->size, t->size, 0, 1} : (VkViewport){-(384 + 64 * i), 0, 1024, t->size, 0, 1};
   }
   const VkStencilOpState so = fill ? (VkStencilOpState){VK_STENCIL_OP_REPLACE, VK_STENCIL_OP_REPLACE, VK_STENCIL_OP_REPLACE, VK_COMPARE_OP_ALWAYS, 255, 255, 3}
                                    : (VkStencilOpState){VK_STENCIL_OP_KEEP, VK_STENCIL_OP_INCREMENT_AND_WRAP, VK_STENCIL_OP_KEEP, VK_COMPARE_OP_GREATER, 255, 255, 4};
   VkMultisampledRenderToSingleSampledInfoEXT ms = {VK_STRUCTURE_TYPE_MULTISAMPLED_RENDER_TO_SINGLE_SAMPLED_INFO_EXT, NULL, 1, ms2ss};
   uint32_t zin = 4, cin[MAX_RT] = {0, 1, 2, 3, VK_ATTACHMENT_UNUSED, 5, 6, 7};
   VkRenderingInputAttachmentIndexInfo ia = {VK_STRUCTURE_TYPE_RENDERING_INPUT_ATTACHMENT_INDEX_INFO, NULL, t->nrt, cin, &zin, NULL};
   VkPipeline p;
   CHECK(vkCreateGraphicsPipelines(vk.dev, NULL, 1, &(VkGraphicsPipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
      .pNext = &(VkPipelineRenderingCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
         .pNext = ms2ss ? (void *)&ms : what == P_INPUT ? (void *)&ia : NULL, .viewMask = scene ? t->views : 0,
         .colorAttachmentCount = t->nrt, .pColorAttachmentFormats = cf, .depthAttachmentFormat = zfmt, .stencilAttachmentFormat = sfmt},
      .stageCount = nst, .pStages = st, .layout = vk.pl,
      .pVertexInputState = &(VkPipelineVertexInputStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO},
      .pInputAssemblyState = &(VkPipelineInputAssemblyStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
         .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST},
      .pViewportState = &(VkPipelineViewportStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
         .viewportCount = nvp, .pViewports = vp, .scissorCount = nvp, .pScissors = sc},
      .pRasterizationState = &(VkPipelineRasterizationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1},
      .pMultisampleState = &(VkPipelineMultisampleStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = samples},
      .pDepthStencilState = &(VkPipelineDepthStencilStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
         .depthTestEnable = fill ? !!zfmt : scene && t->ztest, .depthWriteEnable = fill ? !!zfmt : scene && t->ztest, .depthCompareOp = fill ? VK_COMPARE_OP_ALWAYS : VK_COMPARE_OP_LESS,
         .stencilTestEnable = fill ? !!sfmt : scene && t->stest, .front = so, .back = so},
      .pColorBlendState = &(VkPipelineColorBlendStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
         .attachmentCount = t->nrt, .pAttachments = ba, .blendConstants = {.5f, .5f, .5f, .5f}}}, NULL, &p));
   track(T_PIPE, p);
   return p;
}

struct frame {
   struct image rt[MAX_RT], res[MAX_RT], zs, zsres;
   uint32_t seed;
   VkDescriptorSet ds;
   struct buf counts, xfb;
   VkQueryPool qp;
};

struct result {
   v4 *data;                  /* everything that is compared, in order */
   size_t words;
   uint32_t *counts;
   uint32_t *xfb;
   uint64_t oq[2], xfb_written;
};

struct push { uint32_t n, seed, size, layers, flags; };

static int supported(const struct test *t)
{
   const VkImageUsageFlags u = VK_IMAGE_USAGE_SAMPLED_BIT | (t->input ? VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT : 0);
   const VkImageCreateFlags fl = (t->ms2ss ? VK_IMAGE_CREATE_MULTISAMPLED_RENDER_TO_SINGLE_SAMPLED_BIT_EXT : 0);
   for (int i = 0; i < t->nrt; i++) {
      if (!image_ok(t, fmts[t->fmt[i]].vk, t->samples, u | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, fl | (t->dim3 ? VK_IMAGE_CREATE_2D_ARRAY_COMPATIBLE_BIT : 0)))
         return 0;
      if (t->blend) {
         VkFormatProperties p;
         vkGetPhysicalDeviceFormatProperties(vk.pdev, fmts[t->fmt[i]].vk, &p);
         if (!((t->comp == C_LINEAR ? p.linearTilingFeatures : p.optimalTilingFeatures) & VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT))
            return 0;
      }
   }
   return !t->zs || image_ok(t, zsfmts[t->zs], t->samples, u | VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, fl);
}

/* What the device says on its way out: how often the heap overflowed */
static int destroy_device(void)
{
   FILE *f = tmpfile();
   const int old = dup(2);
   char line[400];
   int runs = 0, found = 0, n;
   fflush(stderr);
   dup2(fileno(f), 2);
   vkDestroyDevice(vk.dev, NULL);
   fflush(stderr);
   dup2(old, 2);
   close(old);
   rewind(f);
   while (fgets(line, sizeof(line), f)) {
      const char *at = strstr(line, "out-of-memory handler ran ");
      if (at && sscanf(at, "out-of-memory handler ran %d", &n) == 1) {
         runs += n;
         found = 1;
      } else if (!strstr(line, "tiler heap at exit") && !strstr(line, "not a conformant")) {
         fputs(line, stderr);
      }
   }
   fclose(f);
   return found ? runs : -1;
}

static void create_instance(void)
{
   CHECK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .pApplicationInfo = &(VkApplicationInfo){.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_4}}, NULL, &the_inst));
   uint32_t one = 1;
   vkEnumeratePhysicalDevices(the_inst, &one, &vk.pdev);
   vkGetPhysicalDeviceMemoryProperties(vk.pdev, &vk.mp);
}

static void create_device(void)
{
   static const char *ext[] = {"VK_EXT_multisampled_render_to_single_sampled", "VK_EXT_shader_tile_image", "VK_EXT_transform_feedback",
                               "VK_EXT_image_compression_control", "VK_KHR_load_store_op_none", "VK_KHR_global_priority"};
   VkPhysicalDeviceMultisampledRenderToSingleSampledFeaturesEXT ms = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTISAMPLED_RENDER_TO_SINGLE_SAMPLED_FEATURES_EXT, NULL, 1};
   VkPhysicalDeviceShaderTileImageFeaturesEXT ti = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_TILE_IMAGE_FEATURES_EXT, &ms, 1};
   VkPhysicalDeviceTransformFeedbackFeaturesEXT xf = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT, &ti, 1};
   VkPhysicalDeviceImageCompressionControlFeaturesEXT ic = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_COMPRESSION_CONTROL_FEATURES_EXT, &xf, 1};
   VkPhysicalDeviceVulkan14Features f14 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_4_FEATURES, &ic, .dynamicRenderingLocalRead = 1};
   VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, &f14, .dynamicRendering = 1, .synchronization2 = 1, .maintenance4 = 1};
   VkPhysicalDeviceVulkan12Features f12 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, &f13, .shaderOutputLayer = 1};
   VkPhysicalDeviceVulkan11Features f11 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_FEATURES, &f12, .multiview = 1};
   VkPhysicalDeviceFeatures2 f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f11, {.geometryShader = 1, .multiViewport = 1, .independentBlend = 1,
      .fragmentStoresAndAtomics = 1, .occlusionQueryPrecise = 1, .sampleRateShading = 1}};
   const float prio[2] = {.5f, .5f};
   VkDeviceQueueGlobalPriorityCreateInfoKHR gp = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_GLOBAL_PRIORITY_CREATE_INFO_KHR, NULL, priority};
   CHECK(vkCreateDevice(vk.pdev, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f,
      .enabledExtensionCount = ARRAY(ext) - !priority, .ppEnabledExtensionNames = ext,
      .queueCreateInfoCount = 1, .pQueueCreateInfos = &(VkDeviceQueueCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .pNext = priority ? &gp : NULL,
      .queueCount = 2, .pQueuePriorities = prio}}, NULL, &vk.dev));
   vkGetDeviceQueue(vk.dev, 0, 0, &vk.queue[0]);
   vkGetDeviceQueue(vk.dev, 0, 1, &vk.queue[1]);
   CHECK(vkCreateCommandPool(vk.dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, NULL, &vk.pool));
   const VkShaderStageFlags fr = VK_SHADER_STAGE_FRAGMENT_BIT, co = VK_SHADER_STAGE_COMPUTE_BIT;
   CHECK(vkCreateDescriptorSetLayout(vk.dev, &(VkDescriptorSetLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 4,
      .pBindings = (VkDescriptorSetLayoutBinding[]){{0, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1, fr}, {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, fr},
         {2, VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, 1, fr}, {3, VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, 1, fr}}}, NULL, &vk.dsl));
   CHECK(vkCreateDescriptorSetLayout(vk.dev, &(VkDescriptorSetLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 2,
      .pBindings = (VkDescriptorSetLayoutBinding[]){{0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, co}, {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, co}}}, NULL, &vk.rdsl));
   CHECK(vkCreatePipelineLayout(vk.dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &vk.dsl,
      .pushConstantRangeCount = 1, .pPushConstantRanges = &(VkPushConstantRange){VK_SHADER_STAGE_VERTEX_BIT | fr, 0, sizeof(struct push)}}, NULL, &vk.pl));
   CHECK(vkCreatePipelineLayout(vk.dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &vk.rdsl,
      .pushConstantRangeCount = 1, .pPushConstantRanges = &(VkPushConstantRange){co, 0, 12}}, NULL, &vk.rpl));
   CHECK(vkCreateDescriptorPool(vk.dev, &(VkDescriptorPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 100, .poolSizeCount = 4,
      .pPoolSizes = (VkDescriptorPoolSize[]){{VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 100}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 200}, {VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 100},
         {VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, 200}}}, NULL, &vk.dp));
}

static VkDescriptorSet descriptor_set(VkDescriptorSetLayout l)
{
   VkDescriptorSet ds;
   CHECK(vkAllocateDescriptorSets(vk.dev, &(VkDescriptorSetAllocateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, NULL, vk.dp, 1, &l}, &ds));
   return ds;
}

/* Record a compute pass that reads one aspect of an image to its place in the read-back buffer */
struct reader { VkCommandBuffer cb; struct buf out; size_t at, cap; };
static void read_image(const struct test *t, struct reader *r, VkImageView view, int samples, enum kind k)
{
   const size_t words = (size_t)t->size * t->size * t->layers * samples;
   VkShaderModule cs = samples > 1 ? (k == F ? MOD(ir_read_ms_f) : k == I ? MOD(ir_read_ms_i) : MOD(ir_read_ms_u)) :
      t->dim3 ? (k == F ? MOD(ir_read_3d_f) : k == I ? MOD(ir_read_3d_i) : MOD(ir_read_3d_u)) :
      (k == F ? MOD(ir_read_2d_f) : k == I ? MOD(ir_read_2d_i) : MOD(ir_read_2d_u));
   VkPipeline p;
   CHECK(vkCreateComputePipelines(vk.dev, NULL, 1, &(VkComputePipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, cs, "main"}, .layout = vk.rpl}, NULL, &p));
   track(T_PIPE, p);
   VkDescriptorSet ds = descriptor_set(vk.rdsl);
   if (r->at + words > r->cap)
      abort();
   vkUpdateDescriptorSets(vk.dev, 2, (VkWriteDescriptorSet[]){
      {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, ds, 0, 0, 1, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, &(VkDescriptorImageInfo){NULL, view, VK_IMAGE_LAYOUT_GENERAL}},
      {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, ds, 1, 0, 1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, NULL, &(VkDescriptorBufferInfo){r->out.b, r->at * 16, words * 16}}}, 0, NULL);
   vkCmdBindPipeline(r->cb, VK_PIPELINE_BIND_POINT_COMPUTE, p);
   vkCmdBindDescriptorSets(r->cb, VK_PIPELINE_BIND_POINT_COMPUTE, vk.rpl, 0, 1, &ds, 0, NULL);
   vkCmdPushConstants(r->cb, vk.rpl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 12, (uint32_t[]){t->size, t->layers, samples});
   vkCmdDispatch(r->cb, (t->size + 7) / 8, (t->size + 7) / 8, t->layers);
   r->at += words;
}

static VkClearColorValue clear_color(const struct test *t, int rt)
{
   const v4 v = value(t, clear_h(), rt);
   VkClearColorValue c;
   memcpy(&c, &v, 16);
   return c;
}

static void begin_rendering(const struct test *t, VkCommandBuffer cb, const struct frame *f, int fill, VkRenderingFlags flags)
{
   VkRenderingAttachmentInfo c[MAX_RT], z, s;
   const VkImageLayout g = VK_IMAGE_LAYOUT_GENERAL;
   for (int i = 0; i < t->nrt; i++) {
      c[i] = (VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = t->null_rts >> i & 1 ? NULL : f->rt[i].view, .imageLayout = g,
         .loadOp = fill ? DONT : t->load, .storeOp = fill ? ST_STORE : t->store, .clearValue.color = clear_color(t, i)};
      if (!fill && t->resolve) {
         c[i].resolveMode = t->resolve;
         c[i].resolveImageView = t->ms2ss ? NULL : f->res[i].view;
         c[i].resolveImageLayout = g;
      }
   }
   z = s = (VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = f->zs.view, .imageLayout = g, .loadOp = DONT, .storeOp = ST_STORE};
   if (!fill) {
      z.loadOp = t->zload; z.storeOp = t->zstore; z.clearValue.depthStencil.depth = 1;
      s.loadOp = t->sload; s.storeOp = t->sstore; s.clearValue.depthStencil.stencil = 1;
      if (t->zresolve) {
         z.resolveMode = t->zresolve;
         s.resolveMode = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
         z.resolveImageView = s.resolveImageView = t->ms2ss ? NULL : f->zsres.view;
         z.resolveImageLayout = s.resolveImageLayout = g;
      }
   }
   const VkImageAspectFlags as = t->zs ? zs_aspects(t->zs) : 0;
   const int bz = (as & VK_IMAGE_ASPECT_DEPTH_BIT) && (fill || (t->bind & BIND_Z)), bs = (as & VK_IMAGE_ASPECT_STENCIL_BIT) && (fill || (t->bind & BIND_S));
   VkMultisampledRenderToSingleSampledInfoEXT ms = {VK_STRUCTURE_TYPE_MULTISAMPLED_RENDER_TO_SINGLE_SAMPLED_INFO_EXT, NULL, 1, t->ms2ss};
   vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .pNext = !fill && t->ms2ss ? &ms : NULL, .flags = flags,
      .renderArea = fill ? (VkRect2D){{0, 0}, {t->size, t->size}} : t->ra, .layerCount = !fill && t->views ? 1 : t->layers, .viewMask = fill ? 0 : t->views,
      .colorAttachmentCount = t->nrt, .pColorAttachments = c, .pDepthAttachment = bz ? &z : NULL, .pStencilAttachment = bs ? &s : NULL});
}

static void draw_scene(const struct test *t, VkCommandBuffer cb, const struct frame *f, VkPipeline p, int first, int last)
{
   const uint32_t n = nquads / DRAWS * 6;
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
   vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, vk.pl, 0, 1, &f->ds, 0, NULL);
   vkCmdPushConstants(cb, vk.pl, VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, sizeof(struct push),
      &(struct push){nquads, f->seed, t->size, t->layers, (t->layers > 1 && !t->views ? 1 : 0) | (t->viewports ? 2 : 0) | (t->views ? 4 : 0)});
   for (int d = first; d < last; d++) {
      if (t->oq && (d == 0 || d == 2))
         vkCmdBeginQuery(cb, f->qp, d == 2, VK_QUERY_CONTROL_PRECISE_BIT);
      if (t->xfb) {
         PFN_vkCmdBindTransformFeedbackBuffersEXT bind = (void *)vkGetDeviceProcAddr(vk.dev, "vkCmdBindTransformFeedbackBuffersEXT");
         PFN_vkCmdBeginTransformFeedbackEXT begin = (void *)vkGetDeviceProcAddr(vk.dev, "vkCmdBeginTransformFeedbackEXT");
         bind(cb, 0, 1, &f->xfb.b, &(VkDeviceSize){(VkDeviceSize)d * n * 8}, &(VkDeviceSize){n * 8});
         begin(cb, 0, 0, NULL, NULL);
      }
      vkCmdDraw(cb, n, 1, d * n, 0);
      if (t->xfb) {
         PFN_vkCmdEndTransformFeedbackEXT end = (void *)vkGetDeviceProcAddr(vk.dev, "vkCmdEndTransformFeedbackEXT");
         end(cb, 0, 0, NULL, NULL);
      }
      if (t->oq && (d == 1 || d == DRAWS - 1))
         vkCmdEndQuery(cb, f->qp, d != 1);
   }
}

static double now(void)
{
   struct timespec ts;
   clock_gettime(CLOCK_MONOTONIC, &ts);
   return ts.tv_sec + ts.tv_nsec * 1e-9;
}

/* Draw the case on a new device. Returns the runs of the out-of-memory handler. */
static int run(const struct test *t, int chunks, struct result *res, double *ms_gpu)
{
   char v[12];
   snprintf(v, sizeof(v), "%d", chunks);
   if (chunks)
      setenv("PANVK_TILER_MAX_CHUNKS", v, 1);
   else
      unsetenv("PANVK_TILER_MAX_CHUNKS");
   create_device();

   const VkImageAspectFlags as = t->zs ? zs_aspects(t->zs) : 0;
   const VkFormat zf = as & VK_IMAGE_ASPECT_DEPTH_BIT ? zsfmts[t->zs] : 0, sf = as & VK_IMAGE_ASPECT_STENCIL_BIT ? zsfmts[t->zs] : 0;
   const int ns = t->ms2ss ? t->ms2ss : t->samples;
   VkPipeline fill = pipeline(t, P_FILL, t->samples, 0, zf, sf);
   VkPipeline scene = pipeline(t, P_SCENE, ns, t->ms2ss, t->bind & BIND_Z ? zf : 0, t->bind & BIND_S ? sf : 0);
   VkPipeline input = t->input ? pipeline(t, P_INPUT, ns, 0, t->bind & BIND_Z ? zf : 0, t->bind & BIND_S ? sf : 0) : NULL;
   const int nq = t->queues ? 2 : 1, xverts = nquads * 6;

   struct { uint32_t mask[4]; float scale[4], bias[4]; } *u;
   struct buf ub = buffer(sizeof(*u) * 8, VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT);
   u = ub.map;
   memset(u, 0, sizeof(*u) * 8);
   for (int i = 0; i < t->nrt; i++)
      for (int c = 0; c < 4; c++) {
         u[i].mask[c] = mask_of(t, i, c);
         u[i].scale[c] = fmts[t->fmt[i]].k == F ? fmts[t->fmt[i]].scale[c] : 0;
         u[i].bias[c] = t->blend == B_ADD ? 0 : fmts[t->fmt[i]].bias;
      }

   struct frame fr[MAX_FRAMES] = {0};
   size_t texels = 0;
   for (int k = 0; k < t->frames; k++) {
      struct frame *f = &fr[k];
      f->seed = 1000003 * (k + 1);
      for (int i = 0; i < t->nrt; i++) {
         f->rt[i] = image(t, fmts[t->fmt[i]].vk, t->samples, 0, t->ms2ss);
         texels += t->samples;
         if (t->resolve && !t->ms2ss) {
            f->res[i] = image(t, fmts[t->fmt[i]].vk, 1, 0, 0);
            texels++;
         }
      }
      if (t->zs) {
         f->zs = image(t, zsfmts[t->zs], t->samples, 1, t->ms2ss);
         texels += 2 * t->samples;
         if (t->zresolve && !t->ms2ss) {
            f->zsres = image(t, zsfmts[t->zs], 1, 1, 0);
            texels += 2;
         }
      }
      f->counts = buffer(t->size * t->size * 4, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
      memset(f->counts.map, 0, t->size * t->size * 4);
      if (t->xfb) {
         f->xfb = buffer(xverts * 8, VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT);
         memset(f->xfb.map, 0, xverts * 8);
      }
      CHECK(vkCreateQueryPool(vk.dev, &(VkQueryPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_OCCLUSION, .queryCount = 2}, NULL, &f->qp));
      track(T_QPOOL, f->qp);
      f->ds = descriptor_set(vk.dsl);
      vkUpdateDescriptorSets(vk.dev, 2, (VkWriteDescriptorSet[]){
         {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, f->ds, 0, 0, 1, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, NULL, &(VkDescriptorBufferInfo){ub.b, 0, VK_WHOLE_SIZE}},
         {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, f->ds, 1, 0, 1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, NULL, &(VkDescriptorBufferInfo){f->counts.b, 0, VK_WHOLE_SIZE}}}, 0, NULL);
      if (t->input)
         vkUpdateDescriptorSets(vk.dev, 2, (VkWriteDescriptorSet[]){
            {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, f->ds, 2, 0, 1, VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, &(VkDescriptorImageInfo){NULL, f->rt[0].view, VK_IMAGE_LAYOUT_GENERAL}},
            {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, f->ds, 3, 0, 1, VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, &(VkDescriptorImageInfo){NULL, f->zs.zview, VK_IMAGE_LAYOUT_GENERAL}}}, 0, NULL);
   }

   /* What was there before */
   VkCommandBuffer pre = cmdbuf(0);
   CHECK(vkBeginCommandBuffer(pre, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
   for (int k = 0; k < t->frames; k++) {
      struct frame *f = &fr[k];
      VkImageMemoryBarrier2 ib[2 * MAX_RT + 2];
      int n = 0;
#define TO_GENERAL(im, a) if ((im).img) ib[n++] = (VkImageMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, \
         .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = (im).img, .subresourceRange = {a, 0, 1, 0, VK_REMAINING_ARRAY_LAYERS}}
      for (int i = 0; i < t->nrt; i++) {
         TO_GENERAL(f->rt[i], 1);
         TO_GENERAL(f->res[i], 1);
      }
      TO_GENERAL(f->zs, as);
      TO_GENERAL(f->zsres, as);
      vkCmdPipelineBarrier2(pre, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = n, .pImageMemoryBarriers = ib});
      vkCmdResetQueryPool(pre, f->qp, 0, 2);
      begin_rendering(t, pre, f, 1, 0);
      vkCmdBindPipeline(pre, VK_PIPELINE_BIND_POINT_GRAPHICS, fill);
      vkCmdBindDescriptorSets(pre, VK_PIPELINE_BIND_POINT_GRAPHICS, vk.pl, 0, 1, &f->ds, 0, NULL);
      vkCmdDraw(pre, 3, t->layers, 0, 0);
      vkCmdEndRendering(pre);
   }
   barrier(pre);
   CHECK(vkEndCommandBuffer(pre));
   CHECK(vkQueueSubmit(vk.queue[0], 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &pre}, NULL));
   CHECK(vkQueueWaitIdle(vk.queue[0]));

   /* The render passes that overflow the heap */
   VkCommandBuffer cbs[MAX_FRAMES][2];
   int ncb = t->suspend ? 2 : 1;
   for (int k = 0; k < t->frames; k++)
   for (int half = 0; half < ncb; half++) {
      VkCommandBuffer cb = cbs[k][half] = cmdbuf(0);
      const int first = half * DRAWS / 2, last = ncb == 2 && !half ? DRAWS / 2 : DRAWS;
      CHECK(vkBeginCommandBuffer(cb, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = t->simul ? VK_COMMAND_BUFFER_USAGE_SIMULTANEOUS_USE_BIT : 0}));
      begin_rendering(t, cb, &fr[k], 0, (t->secondary ? VK_RENDERING_CONTENTS_SECONDARY_COMMAND_BUFFERS_BIT : 0) |
         (ncb == 2 ? half ? VK_RENDERING_RESUMING_BIT : VK_RENDERING_SUSPENDING_BIT : 0));
      if (t->secondary) {
         VkFormat cf[MAX_RT];
         for (int i = 0; i < t->nrt; i++)
            cf[i] = fmts[t->fmt[i]].vk;
         for (int d = first; d < last; d += 2) {
            VkCommandBuffer s = cmdbuf(1);
            CHECK(vkBeginCommandBuffer(s, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
               .flags = VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT | (t->simul ? VK_COMMAND_BUFFER_USAGE_SIMULTANEOUS_USE_BIT : 0),
               .pInheritanceInfo = &(VkCommandBufferInheritanceInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_INHERITANCE_INFO,
                  .pNext = &(VkCommandBufferInheritanceRenderingInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_INHERITANCE_RENDERING_INFO, .flags = VK_RENDERING_CONTENTS_SECONDARY_COMMAND_BUFFERS_BIT,
                     .viewMask = t->views, .colorAttachmentCount = t->nrt, .pColorAttachmentFormats = cf, .depthAttachmentFormat = t->bind & BIND_Z ? zf : 0,
                     .stencilAttachmentFormat = t->bind & BIND_S ? sf : 0, .rasterizationSamples = ns}}}));
            draw_scene(t, s, &fr[k], scene, d, d + 2 < last ? d + 2 : last);
            CHECK(vkEndCommandBuffer(s));
            vkCmdExecuteCommands(cb, 1, &s);
         }
      } else {
         draw_scene(t, cb, &fr[k], scene, first, last);
      }
      if (t->input && half == ncb - 1) {
         const VkAccessFlags2 wr = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT | VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
         vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .dependencyFlags = VK_DEPENDENCY_BY_REGION_BIT, .memoryBarrierCount = 1,
            .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT, wr,
               VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT, VK_ACCESS_2_INPUT_ATTACHMENT_READ_BIT}});
         uint32_t zin = 4, cin[MAX_RT] = {0, 1, 2, 3, VK_ATTACHMENT_UNUSED, 5, 6, 7};
         vkCmdSetRenderingInputAttachmentIndices(cb, &(VkRenderingInputAttachmentIndexInfo){VK_STRUCTURE_TYPE_RENDERING_INPUT_ATTACHMENT_INDEX_INFO, NULL, t->nrt, cin, &zin, NULL});
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, input);
         vkCmdDraw(cb, 3, 1, 0, 0);
      }
      vkCmdEndRendering(cb);
      if (half == ncb - 1)
         barrier(cb);
      CHECK(vkEndCommandBuffer(cb));
   }
   VkFence fence[2];
   for (int q = 0; q < nq; q++) {
      CHECK(vkCreateFence(vk.dev, &(VkFenceCreateInfo){.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO}, NULL, &fence[q]));
      track(T_FENCE, fence[q]);
   }
   const double t0 = now();
   for (loop = 0; loop < loops; loop++) {
      if (loop) {
         /* All over again: the last time has to be as right as the first */
         memset(fr[0].counts.map, 0, t->size * t->size * 4);
         CHECK(vkResetFences(vk.dev, nq, fence));
         CHECK(vkQueueSubmit(vk.queue[0], 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &pre}, NULL));
         CHECK(vkQueueWaitIdle(vk.queue[0]));
      }
      for (int rep = 0; rep < (t->simul ? 2 : 1); rep++)
         for (int k = 0; k < t->frames; k++)
            CHECK(vkQueueSubmit(vk.queue[k % nq], 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = ncb, .pCommandBuffers = cbs[k]}, NULL));
      for (int q = 0; q < nq; q++) {
         CHECK(vkQueueSubmit(vk.queue[q], 0, NULL, fence[q]));
         CHECK(vkWaitForFences(vk.dev, 1, &fence[q], 1, 15000000000ull));
      }
   }
   *ms_gpu = (now() - t0) * 1e3;

   /* Read all of it */
   struct reader rd = {.cap = texels * t->size * t->size * t->layers};
   rd.out = buffer(rd.cap * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
   rd.cb = cmdbuf(0);
   CHECK(vkBeginCommandBuffer(rd.cb, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
   barrier(rd.cb);
   for (int k = 0; k < t->frames; k++) {
      struct frame *f = &fr[k];
      for (int i = 0; i < t->nrt; i++) {
         read_image(t, &rd, f->rt[i].zview, t->samples, fmts[t->fmt[i]].k);
         if (f->res[i].img)
            read_image(t, &rd, f->res[i].zview, 1, fmts[t->fmt[i]].k);
      }
      if (as & VK_IMAGE_ASPECT_DEPTH_BIT)
         read_image(t, &rd, f->zs.zview, t->samples, F);
      if (as & VK_IMAGE_ASPECT_STENCIL_BIT)
         read_image(t, &rd, f->zs.sview, t->samples, U);
      if (f->zsres.img && (as & VK_IMAGE_ASPECT_DEPTH_BIT))
         read_image(t, &rd, f->zsres.zview, 1, F);
      if (f->zsres.img && (as & VK_IMAGE_ASPECT_STENCIL_BIT))
         read_image(t, &rd, f->zsres.sview, 1, U);
   }
   barrier(rd.cb);
   CHECK(vkEndCommandBuffer(rd.cb));
   CHECK(vkQueueSubmit(vk.queue[0], 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &rd.cb}, NULL));
   CHECK(vkQueueWaitIdle(vk.queue[0]));
   res->words = rd.at;
   res->data = malloc(rd.at * 16);
   memcpy(res->data, rd.out.map, rd.at * 16);
   res->counts = malloc(t->size * t->size * 4);
   memcpy(res->counts, fr[0].counts.map, t->size * t->size * 4);
   if (t->oq)
      CHECK(vkGetQueryPoolResults(vk.dev, fr[0].qp, 0, 2, 16, res->oq, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
   if (t->xfb) {
      res->xfb = malloc(xverts * 8);
      memcpy(res->xfb, fr[0].xfb.map, xverts * 8);
   }
   empty_trash();
   return destroy_device();
}

/* ---- Compare ---- */
static float srgb_to_linear(float c) { return c <= .04045f ? c / 12.92f : powf((c + .055f) / 1.055f, 2.4f); }
static int report;
static char why[2000];
static void fail(const char *what, size_t bad, size_t total, int x, int y, int l, int s, const v4 *got, const v4 *want, enum kind k)
{
   const size_t at = strlen(why);
   if (at > sizeof(why) - 400)
      return;
   if (k == F)
      snprintf(why + at, sizeof(why) - at, "\n     %s: %zu of %zu wrong, first at x %d y %d layer %d sample %d: %g %g %g %g, want %g %g %g %g", what, bad, total, x, y, l, s,
               got->f[0], got->f[1], got->f[2], got->f[3], want->f[0], want->f[1], want->f[2], want->f[3]);
   else
      snprintf(why + at, sizeof(why) - at, "\n     %s: %zu of %zu wrong, first at x %d y %d layer %d sample %d: %x %x %x %x, want %x %x %x %x", what, bad, total, x, y, l, s,
               got->u[0], got->u[1], got->u[2], got->u[3], want->u[0], want->u[1], want->u[2], want->u[3]);
}

/* One image against the reference. in_known: may the render area be compared? */
static int check_color(const struct test *t, const char *what, const v4 *got, const v4 *want, const uint8_t *known, int ns, int rt, int resolved, int in_known)
{
   const struct fmt *f = &fmts[t->fmt[rt]];
   const int size = t->size;
   const int x0 = t->ra.offset.x, y0 = t->ra.offset.y, x1 = x0 + (int)t->ra.extent.width, y1 = y0 + (int)t->ra.extent.height;
   size_t bad = 0, total = 0, first = 0;
   v4 fw = {0};
   for (int l = 0; l < t->layers; l++)
   for (int s = 0; s < ns; s++)
   for (int y = 0; y < size; y++)
   for (int x = 0; x < size; x++) {
      const size_t i = AT(l, s, x, y);
      const int in = x >= x0 && x < x1 && y >= y0 && y < y1 && (!t->views || (t->views >> l & 1));
      if (in && (!in_known || (known && !known[i])))
         continue;
      v4 w = want[i];
      int ok = 1;
      total++;
      for (int c = 0; c < 4; c++) {
         if (!f->mask[c])
            continue;
         if (f->k != F) {
            ok &= got[i].u[c] == w.u[c];
            continue;
         }
         float tol = f->scale[c] * .02f + fabsf(w.f[c]) * 1e-6f;
         if (f->flags & SRGB) {
            if (c < 3 && t->comp != C_FIXED)
               tol = .006f;
         }
         if (resolved && t->resolve == VK_RESOLVE_MODE_AVERAGE_BIT)
            tol += f->scale[c] * 1.01f + fabsf(w.f[c]) * .02f;
         if (t->blend == B_MIX)
            tol += f->scale[c] * 2.1f + fabsf(w.f[c]) * .02f;
         if (t->comp == C_FIXED)
            tol += 1.f;    /* only looked at against the normal heap, see below */
         ok &= fabsf(got[i].f[c] - w.f[c]) <= tol;
      }
      if (!ok && !bad++) {
         first = i;
         fw = w;
      }
   }
   if (bad)
      fail(what, bad, total, first % size, first / size % size, first / size / size / ns, first / size / size % ns, &got[first], &fw, f->k);
   return !!bad;
}

static int check_zs(const struct test *t, const char *what, const v4 *got, const float *z, const uint8_t *s8, int ns, int in_known)
{
   const int size = t->size;
   const int x0 = t->ra.offset.x, y0 = t->ra.offset.y, x1 = x0 + (int)t->ra.extent.width, y1 = y0 + (int)t->ra.extent.height;
   const float tol = t->zs == ZS_D16 ? 1.1f / 65535 : 1e-6f;
   size_t bad = 0, total = 0, first = 0;
   for (int l = 0; l < t->layers; l++)
   for (int s = 0; s < ns; s++)
   for (int y = 0; y < size; y++)
   for (int x = 0; x < size; x++) {
      const size_t i = AT(l, s, x, y);
      if (!in_known && x >= x0 && x < x1 && y >= y0 && y < y1 && (!t->views || (t->views >> l & 1)))
         continue;
      total++;
      if ((z ? fabsf(got[i].f[0] - z[i]) > tol : got[i].u[0] != s8[i]) && !bad++)
         first = i;
   }
   if (bad) {
      v4 w = {.f = {z ? z[first] : 0}};
      if (!z)
         w.u[0] = s8[first];
      fail(what, bad, total, first % size, first / size % size, first / size / size / ns, first / size / size % ns, &got[first], &w, z ? F : U);
   }
   return !!bad;
}

static int compare(const struct test *t, const struct result *r, struct ref *refs)
{
   const int size = t->size, ns = t->ms2ss ? t->ms2ss : t->samples;
   const size_t plane = (size_t)size * size * t->layers;
   const VkImageAspectFlags as = t->zs ? zs_aspects(t->zs) : 0;
   const v4 *d = r->data;
   int bad = 0;
   char what[100];
   for (int k = 0; k < t->frames; k++) {
      struct ref *f = &refs[k];
      for (int rt = 0; rt < t->nrt; rt++) {
         const int unwritten = t->nowrite && t->load != CLEAR;
         const int keep = t->null_rts >> rt & 1;
         snprintf(what, sizeof(what), "frame %d target %d", k, rt);
         if (t->ms2ss)
            bad += check_color(t, what, d, t->resolve ? f->res[rt] : f->c[rt], NULL, 1, rt, 1, 1);
         else if (!keep)
            bad += check_color(t, what, d, f->c[rt], f->known[rt], ns, rt, 0, t->store == ST_STORE || (t->store == ST_NONE && unwritten));
         d += plane * t->samples;
         if (t->resolve && !t->ms2ss) {
            /* What lies outside the render area of a resolve target was never written */
            struct test in = *t;
            const int x0 = t->ra.offset.x, y0 = t->ra.offset.y;
            (void)x0; (void)y0;
            snprintf(what, sizeof(what), "frame %d resolve target %d", k, rt);
            uint8_t *kn = malloc(plane);
            for (size_t i = 0; i < plane; i++) {
               const int x = i % size, y = i / size % size;
               kn[i] = x >= t->ra.offset.x && x < t->ra.offset.x + (int)t->ra.extent.width && y >= t->ra.offset.y && y < t->ra.offset.y + (int)t->ra.extent.height &&
                  (!t->views || (t->views >> (i / size / size) & 1));
            }
            in.ra = (VkRect2D){{0, 0}, {size, size}};
            in.views = 0;
            bad += check_color(&in, what, d, f->res[rt], kn, 1, rt, 1, 1);
            free(kn);
            d += plane;
         }
      }
      if (as & VK_IMAGE_ASPECT_DEPTH_BIT) {
         const int known = !(t->bind & BIND_Z) || t->zstore == ST_STORE || (t->zstore == ST_NONE && t->zload != CLEAR && !t->ztest);
         snprintf(what, sizeof(what), "frame %d depth", k);
         bad += t->ms2ss ? check_zs(t, what, d, t->zresolve ? f->zres : f->z, NULL, 1, known && t->zresolve) : check_zs(t, what, d, f->z, NULL, ns, known);
         d += plane * t->samples;
      }
      if (as & VK_IMAGE_ASPECT_STENCIL_BIT) {
         const int known = !(t->bind & BIND_S) || t->sstore == ST_STORE || (t->sstore == ST_NONE && t->sload != CLEAR && !t->stest);
         snprintf(what, sizeof(what), "frame %d stencil", k);
         bad += t->ms2ss ? check_zs(t, what, d, NULL, t->zresolve ? f->sres : f->s, 1, known && t->zresolve) : check_zs(t, what, d, NULL, f->s, ns, known);
         d += plane * t->samples;
      }
      if (t->zresolve && !t->ms2ss && t->ra.extent.width == (uint32_t)size) {
         if (as & VK_IMAGE_ASPECT_DEPTH_BIT) {
            snprintf(what, sizeof(what), "frame %d resolved depth", k);
            bad += check_zs(t, what, d, f->zres, NULL, 1, 1);
            d += plane;
         }
         if (as & VK_IMAGE_ASPECT_STENCIL_BIT) {
            snprintf(what, sizeof(what), "frame %d resolved stencil", k);
            bad += check_zs(t, what, d, NULL, f->sres, 1, 1);
            d += plane;
         }
      } else if (t->zresolve && !t->ms2ss) {
         d += plane * (!!(as & VK_IMAGE_ASPECT_DEPTH_BIT) + !!(as & VK_IMAGE_ASPECT_STENCIL_BIT));
      }
   }
   if (t->count) {
      size_t wrong = 0, at = 0;
      for (int i = 0; i < size * size; i++)
         if (r->counts[i] != refs[0].count[i] && !wrong++)
            at = i;
      if (wrong) {
         bad++;
         fail("fragment count", wrong, size * size, at % size, at / size, 0, 0, &(v4){.u = {r->counts[at]}}, &(v4){.u = {refs[0].count[at]}}, U);
      }
   }
   if (t->oq && memcmp(r->oq, refs[0].oq, 16)) {
      bad++;
      snprintf(why + strlen(why), 200, "\n     occlusion queries %lu %lu, want %lu %lu", r->oq[0], r->oq[1], refs[0].oq[0], refs[0].oq[1]);
   }
   if (t->xfb) {
      uint32_t wrong = 0;
      for (uint32_t v = 0; v < nquads * 6; v++)
         wrong += r->xfb[v * 2] != v || r->xfb[v * 2 + 1] != quad_at(v / 6, nquads, 1000003, size).h;
      if (wrong) {
         bad++;
         snprintf(why + strlen(why), 200, "\n     transform feedback: %u of %u vertices wrong", wrong, nquads * 6);
      }
   }
   return bad;
}

/* Bit for bit against the normal heap, wherever a store op says what is there */
static size_t differ(const struct test *t, const struct result *a, const struct result *b)
{
   size_t n = 0;
   if (t->store != ST_STORE || t->load == DONT || (t->bind && (t->zstore != ST_STORE || t->sstore != ST_STORE)) || t->ms2ss || t->null_rts ||
       (t->resolve && t->ra.extent.width != (uint32_t)t->size))
      return 0;
   if (t->comp == C_FIXED) {
      /* Lossy: each part loads and stores once more. The mean difference stays small, a part that
       * is lost does not */
      double sum = 0;
      for (size_t i = 0; i < a->words; i++)
         for (int c = 0; c < 4; c++)
            sum += fabsf(a->data[i].f[c] - b->data[i].f[c]);
      sum /= a->words * 4.0;
      if (report)
         printf("     fixed rate: mean difference to the normal heap %g\n", sum);
      return sum > .03;   /* 0.02 with a right driver, 0.06 and more with a part that is not stored */
   }
   for (size_t i = 0; i < a->words; i++)
      n += !!memcmp(&a->data[i], &b->data[i], 16);
   return n;
}

/* One program at a time on the GPU: with others next to it, a render pass that overflows the heap
 * can lose the device (docs/LESSONS.md, "Heavy frames"). The parts share the CPU work only.
 */
static int gpu_lock = -1;

static int run_case(const struct test *t)
{
   const int heaps[] = {only >= 0 ? only : 0, 2, 3}, nheaps = only >= 0 ? 1 : 3;
   struct result res[3] = {0};
   struct ref refs[MAX_FRAMES] = {0};
   int bad = 0, runs[3] = {0}, unsplit = 0;
   double ms[3] = {0};
   snprintf(current, sizeof(current), "%s", t->name);
   /* Every view of a multiview pass takes its own space in the heap */
   nquads = all_quads / (t->views ? __builtin_popcount(t->views) : 1) / DRAWS * DRAWS;
   if (!supported(t)) {
      printf("skip %s\n", t->name);
      return 2;
   }
   for (int k = 0; k < t->frames; k++)
      reference(t, 1000003 * (k + 1), &refs[k]);
   why[0] = 0;
   for (int h = 0; h < nheaps; h++) {
      const size_t len = strlen(why);
      snprintf(current, sizeof(current), "%s, %d chunks", t->name, heaps[h]);
      flock(gpu_lock, LOCK_EX);
      runs[h] = run(t, heaps[h], &res[h], &ms[h]);
      flock(gpu_lock, LOCK_UN);
      snprintf(why + len, sizeof(why) - len, "\n   heap of %d chunks, %d parts:", heaps[h], runs[h] + 1);
      const size_t head = strlen(why);
      const int wrong = compare(t, &res[h], refs);
      const size_t diff = h ? differ(t, &res[0], &res[h]) : 0;
      if (diff)
         snprintf(why + strlen(why), 100, "\n     %zu of %zu samples differ from the normal heap", diff, res[h].words);
      bad |= wrong || diff;
      if (!wrong && !diff && head < sizeof(why))
         snprintf(why + head, sizeof(why) - head, " right");
      unsplit |= only < 0 && (h ? runs[h] < 2 : runs[h] > 0);
   }
   if (bad || unsplit || report)
      printf("%s %s (%d, %d, %d runs of the handler; %.0f, %.0f, %.0f ms)%s\n", bad ? "FAIL" : unsplit ? "NOT SPLIT" : "ok", t->name, runs[0], runs[1], runs[2], ms[0], ms[1], ms[2], bad ? why : "");
   for (int h = 0; h < 3; h++) {
      free(res[h].data);
      free(res[h].counts);
      free(res[h].xfb);
   }
   for (int k = 0; k < MAX_FRAMES; k++)
      ref_free(&refs[k]);
   return bad ? 1 : unsplit ? 3 : 0;
}

/* ---- The list ---- */
static struct test *add(struct test t, const char *fmt, ...)
{
   va_list ap;
   va_start(ap, fmt);
   vsnprintf(t.name, sizeof(t.name), fmt, ap);
   va_end(ap);
   if (!t.nrt) t.nrt = 1;
   if (!t.samples) t.samples = 1;
   if (!t.size) t.size = 256;
   if (!t.layers) t.layers = 1;
   if (!t.frames) t.frames = 1;
   if (!t.ra.extent.width) t.ra.extent = (VkExtent2D){t.size, t.size};
   if (ntests == ARRAY(tests))
      abort();
   tests[ntests] = t;
   return &tests[ntests++];
}
#include "ir_cases.h"

int main(int argc, char **argv)
{
   int part = 0, parts = 1, list = 0, repeats = 1, alone = 1, i = 1;
   for (; i < argc && argv[i][0] == '-'; i++) {
      if (!strcmp(argv[i], "-p") && i + 1 < argc) sscanf(argv[++i], "%d/%d", &part, &parts);
      else if (!strcmp(argv[i], "-n") && i + 1 < argc) all_quads = atoi(argv[++i]);
      else if (!strcmp(argv[i], "-r") && i + 1 < argc) repeats = atoi(argv[++i]);
      else if (!strcmp(argv[i], "-s") && i + 1 < argc) loops = atoi(argv[++i]);
      else if (!strcmp(argv[i], "-c") && i + 1 < argc) only = atoi(argv[++i]);
      else if (!strcmp(argv[i], "-g") && i + 1 < argc) priority = atoi(argv[++i]);
      else if (!strcmp(argv[i], "-m")) alone = 0;
      else if (!strcmp(argv[i], "-l")) list = 1;
      else if (!strcmp(argv[i], "-v")) report = 1;
   }
   cases();
   setenv("PANVK_HEAP_STATS", "1", 1);
   setenv("MESA_LOG_LEVEL", "info", 1);
   setvbuf(stdout, NULL, _IOLBF, 0);

   int *todo = calloc(ntests, sizeof(int)), n = 0;
   for (int c = 0; c < ntests; c++) {
      int take = i == argc;
      for (int a = i; a < argc; a++)
         take |= !!strstr(tests[c].name, argv[a]);
      if (take)
         todo[n++] = c;
   }
   todo = realloc(todo, n * repeats * sizeof(int));
   for (int c = n; c < n * repeats; c++)
      todo[c] = todo[c - n];
   n *= repeats;
   if (list) {
      for (int c = 0; c < n; c++)
         puts(tests[todo[c]].name);
      return 0;
   }
   /* shared with the workers: the next case, and how many ended how */
   int *sh = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
   sh[0] = part;
   while (sh[0] < n) {
      const pid_t pid = fork();
      if (!pid) {
         create_instance();
         gpu_lock = alone ? open("ir_test.lock", O_RDWR | O_CREAT | O_CLOEXEC, 0600) : -1;
         while (sh[0] < n) {
            const int c = todo[sh[0]];
            alarm(60);
            const int r = run_case(&tests[c]);
            sh[1 + r]++;
            sh[0] += parts;
         }
         _exit(0);
      }
      int st;
      waitpid(pid, &st, 0);
      if (WIFSIGNALED(st) || WEXITSTATUS(st)) {
         printf("DIED %s: %s %d\n", tests[todo[sh[0]]].name, WIFSIGNALED(st) ? "signal" : "exit", WIFSIGNALED(st) ? WTERMSIG(st) : WEXITSTATUS(st));
         sh[5]++;
         sh[0] += parts;
      }
   }
   printf("part %d/%d: %d right, %d wrong, %d not split, %d died, %d not supported\n", part, parts, sh[1], sh[2], sh[4], sh[5], sh[3]);
   return sh[2] || sh[4] || sh[5];
}

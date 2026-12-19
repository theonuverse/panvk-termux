/*
 * D-0015 test: the BCn decode shaders of Mesa's vk_texcompress_bcn, run on a
 * Vulkan device and compared texel by texel with a reference on the CPU.
 *
 *   BC1-BC5: written here from the Khronos Data Format spec in double
 *            precision, rounded to the destination (RGBA8, or 16 bits for
 *            BC4 and BC5); ties (only BC1's 1/2 mix) round up.
 *   BC6H, BC7: Mesa's util/format BPTC decoder (integer, follows the spec).
 *
 * It uses the very SPIR-V headers the Mesa build embeds, with the same
 * descriptor layout, push constants and per-shader workgroup size as
 * vk_texcompress_bcn.c, and every other layout of bcn_common.h (BCN_TEXELS
 * 1, 4, 8, 16, built by run.sh): 2D array and 3D variants, an image whose
 * last block column and row are cut off, and three dispatches with offsets
 * and partial workgroups. "compile" builds each decoder once with a marker
 * line (for KRAID_DEBUG=stats); "bench uniform" puts every BC6H/BC7 block in
 * one mode.
 *
 * "bench" times each 2D decoder on a 2048x2048 texture with GPU timestamps,
 * next to a floor shader (bcn_floor.comp: the same fetch and store, no
 * decode), and prints the memory of the blocks and of the decoded image.
 *
 * Build and run in the guest: tools/bcn-test/run.sh (see there).
 * Usage: bcn_test [device-name-substring [bench]] (default: the first device)
 */

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#include <vulkan/vulkan.h>

#include "util/format/texcompress_bptc_tmp.h"

#include "bcn_s3tc_2d_spv.h"
#include "bcn_s3tc_3d_spv.h"
#include "bcn_s3tc_t8_2d_spv.h"
#include "bcn_s3tc_t8_3d_spv.h"
#include "bcn_rgtc1_2d_spv.h"
#include "bcn_rgtc1_3d_spv.h"
#include "bcn_rgtc2_2d_spv.h"
#include "bcn_rgtc2_3d_spv.h"
#include "bcn_bc6_2d_spv.h"
#include "bcn_bc6_3d_spv.h"
#include "bcn_bc7_2d_spv.h"
#include "bcn_bc7_3d_spv.h"
/* every layout (BCN_TEXELS 1, 4, 8 and 16) and the floors, built by run.sh */
#include "bcn_s3tc_2d_t1_spv.h"
#include "bcn_s3tc_2d_t4_spv.h"
#include "bcn_s3tc_2d_t8_spv.h"
#include "bcn_s3tc_2d_t16_spv.h"
#include "bcn_s3tc_3d_t1_spv.h"
#include "bcn_s3tc_3d_t4_spv.h"
#include "bcn_s3tc_3d_t8_spv.h"
#include "bcn_s3tc_3d_t16_spv.h"
#include "bcn_rgtc1_2d_t1_spv.h"
#include "bcn_rgtc1_2d_t4_spv.h"
#include "bcn_rgtc1_2d_t8_spv.h"
#include "bcn_rgtc1_2d_t16_spv.h"
#include "bcn_rgtc1_3d_t1_spv.h"
#include "bcn_rgtc1_3d_t4_spv.h"
#include "bcn_rgtc1_3d_t8_spv.h"
#include "bcn_rgtc1_3d_t16_spv.h"
#include "bcn_rgtc2_2d_t1_spv.h"
#include "bcn_rgtc2_2d_t4_spv.h"
#include "bcn_rgtc2_2d_t8_spv.h"
#include "bcn_rgtc2_2d_t16_spv.h"
#include "bcn_rgtc2_3d_t1_spv.h"
#include "bcn_rgtc2_3d_t4_spv.h"
#include "bcn_rgtc2_3d_t8_spv.h"
#include "bcn_rgtc2_3d_t16_spv.h"
#include "bcn_bc6_2d_t1_spv.h"
#include "bcn_bc6_2d_t4_spv.h"
#include "bcn_bc6_2d_t8_spv.h"
#include "bcn_bc6_2d_t16_spv.h"
#include "bcn_bc6_3d_t1_spv.h"
#include "bcn_bc6_3d_t4_spv.h"
#include "bcn_bc6_3d_t8_spv.h"
#include "bcn_bc6_3d_t16_spv.h"
#include "bcn_bc7_2d_t1_spv.h"
#include "bcn_bc7_2d_t4_spv.h"
#include "bcn_bc7_2d_t8_spv.h"
#include "bcn_bc7_2d_t16_spv.h"
#include "bcn_bc7_3d_t1_spv.h"
#include "bcn_bc7_3d_t4_spv.h"
#include "bcn_bc7_3d_t8_spv.h"
#include "bcn_bc7_3d_t16_spv.h"
#include "bcn_floor_rgba8ui_t16_spv.h"
#include "bcn_floor_rgba8ui_t1_spv.h"
#include "bcn_floor_rgba8ui_t4_spv.h"
#include "bcn_floor_rgba8ui_t8_spv.h"
#include "bcn_floor_r16ui_t16_spv.h"
#include "bcn_floor_r16ui_t1_spv.h"
#include "bcn_floor_r16ui_t4_spv.h"
#include "bcn_floor_r16ui_t8_spv.h"
#include "bcn_floor_rg16ui_t16_spv.h"
#include "bcn_floor_rg16ui_t1_spv.h"
#include "bcn_floor_rg16ui_t4_spv.h"
#include "bcn_floor_rg16ui_t8_spv.h"
#include "bcn_floor_rgba16ui_t16_spv.h"
/* research: subgroup-cooperative BC7 in the per-texel layout (bc7_coop.comp) */
#include "bc7_coop_2d_spv.h"
#include "bc7_coop_3d_spv.h"
#include "bcn_floor_rgba16ui_t1_spv.h"
#include "bcn_floor_rgba16ui_t4_spv.h"
#include "bcn_floor_rgba16ui_t8_spv.h"

#define CHECK(x)                                                                \
   do {                                                                         \
      VkResult r_ = (x);                                                        \
      if (r_ != VK_SUCCESS) {                                                   \
         fprintf(stderr, "%s:%d: %s = %d\n", __FILE__, __LINE__, #x, r_);       \
         exit(2);                                                               \
      }                                                                         \
   } while (0)

#define BX 37 /* blocks across */
#define BY 29 /* blocks down */
#define BZ 2  /* layers or slices */
/* not multiples of 4: the last block column and row are cut off */
#define W (BX * 4 - 1)
#define H (BY * 4 - 2)

enum kind { BC1_RGB, BC1_RGBA, BC2, BC3, BC4U, BC4S, BC5U, BC5S, BC6U, BC6S, BC7, KINDS };

static struct {
   const char *name;
   const uint32_t *code[5][2]; /* [layout][3D] */
   size_t size[5][2];
   unsigned mesa_wg;
   uint32_t spec[2];
   unsigned block_bytes;
   VkFormat store; /* the UINT destination view */
   unsigned texel_bytes;
} kinds[KINDS] = {
/* layout 0: the Mesa build (mesa: its shader's name, wg: its workgroup in
 * texels); 1-4: BCN_TEXELS 1, 4, 8, 16 of the shader source (src)
 */
#define S(mesa, src)                                                                                            \
   {{bcn_##mesa##_2d_spv, bcn_##mesa##_3d_spv}, {bcn_##src##_2d_t1_spv, bcn_##src##_3d_t1_spv},                   \
    {bcn_##src##_2d_t4_spv, bcn_##src##_3d_t4_spv}, {bcn_##src##_2d_t8_spv, bcn_##src##_3d_t8_spv},                 \
    {bcn_##src##_2d_t16_spv, bcn_##src##_3d_t16_spv}},                                                            \
      {{sizeof(bcn_##mesa##_2d_spv), sizeof(bcn_##mesa##_3d_spv)},                                                \
       {sizeof(bcn_##src##_2d_t1_spv), sizeof(bcn_##src##_3d_t1_spv)},                                            \
       {sizeof(bcn_##src##_2d_t4_spv), sizeof(bcn_##src##_3d_t4_spv)},                                            \
       {sizeof(bcn_##src##_2d_t8_spv), sizeof(bcn_##src##_3d_t8_spv)},                                            \
       {sizeof(bcn_##src##_2d_t16_spv), sizeof(bcn_##src##_3d_t16_spv)}}
   [BC1_RGB] = {"BC1_RGB", S(s3tc, s3tc), 16, {0, 1}, 8, VK_FORMAT_R8G8B8A8_UINT, 4},
   [BC1_RGBA] = {"BC1_RGBA", S(s3tc, s3tc), 16, {1, 1}, 8, VK_FORMAT_R8G8B8A8_UINT, 4},
   [BC2] = {"BC2", S(s3tc, s3tc), 16, {1, 2}, 16, VK_FORMAT_R8G8B8A8_UINT, 4},
   [BC3] = {"BC3", S(s3tc_t8, s3tc), 32, {1, 3}, 16, VK_FORMAT_R8G8B8A8_UINT, 4},
   [BC4U] = {"BC4_UNORM", S(rgtc1, rgtc1), 16, {0, 0}, 8, VK_FORMAT_R16_UINT, 2},
   [BC4S] = {"BC4_SNORM", S(rgtc1, rgtc1), 16, {1, 0}, 8, VK_FORMAT_R16_UINT, 2},
   [BC5U] = {"BC5_UNORM", S(rgtc2, rgtc2), 32, {0, 0}, 16, VK_FORMAT_R16G16_UINT, 4},
   [BC5S] = {"BC5_SNORM", S(rgtc2, rgtc2), 32, {1, 0}, 16, VK_FORMAT_R16G16_UINT, 4},
   [BC6U] = {"BC6H_UFLOAT", S(bc6, bc6), 16, {0, 0}, 16, VK_FORMAT_R16G16B16A16_UINT, 8},
   [BC6S] = {"BC6H_SFLOAT", S(bc6, bc6), 16, {1, 0}, 16, VK_FORMAT_R16G16B16A16_UINT, 8},
   [BC7] = {"BC7", S(bc7, bc7), 32, {0, 0}, 16, VK_FORMAT_R8G8B8A8_UINT, 4},
#undef S
};

/* ---- references ------------------------------------------------------ */

static unsigned
round_half_up(double v)
{
   return (unsigned)floor(v + 0.5);
}

static int
round_away(double v)
{
   return v < 0 ? -(int)floor(-v + 0.5) : (int)floor(v + 0.5);
}

static uint64_t
le64(const uint8_t *p)
{
   uint64_t v = 0;
   for (int i = 7; i >= 0; i--)
      v = v << 8 | p[i];
   return v;
}

/* S3TC colour block (8 bytes) -> RGBA8 of texel t. */
static void
ref_s3tc_color(const uint8_t *b, int t, bool four_always, bool alpha_ok, uint8_t out[4])
{
   unsigned c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
   unsigned idx = (le64(b) >> (32 + 2 * t)) & 3;
   bool four = four_always || c0 > c1;
   unsigned shift[3] = {11, 5, 0}, max[3] = {31, 63, 31};

   if (!four && idx == 3) {
      out[0] = out[1] = out[2] = 0;
      out[3] = alpha_ok ? 0 : 255;
      return;
   }
   for (int c = 0; c < 3; c++) {
      double e0 = (double)((c0 >> shift[c]) & max[c]) / max[c];
      double e1 = (double)((c1 >> shift[c]) & max[c]) / max[c];
      double v;
      if (idx == 0)
         v = e0;
      else if (idx == 1)
         v = e1;
      else if (four)
         v = idx == 2 ? (2 * e0 + e1) / 3 : (e0 + 2 * e1) / 3;
      else
         v = (e0 + e1) / 2;
      /* (c0 + c1) / 62 * 255 can be exactly x.5 in real arithmetic; compute
       * that case from integers so double rounding cannot hide the tie.
       */
      if (!four && idx == 2) {
         unsigned s = ((c0 >> shift[c]) & max[c]) + ((c1 >> shift[c]) & max[c]);
         out[c] = (2 * s * 255 + 2 * max[c]) / (4 * max[c]);
      } else {
         out[c] = round_half_up(v * 255);
      }
   }
   out[3] = 255;
}

/* RGTC channel (8 bytes) of texel t as a real number in [0,1] or [-1,1]. */
static double
ref_rgtc(const uint8_t *b, int t, bool is_signed)
{
   int r0 = is_signed ? (int8_t)b[0] : b[0];
   int r1 = is_signed ? (int8_t)b[1] : b[1];
   double s = is_signed ? 127.0 : 255.0;
   double e0 = (r0 < -127 ? -127 : r0) / s, e1 = (r1 < -127 ? -127 : r1) / s;
   int code = (le64(b) >> (16 + 3 * t)) & 7;

   if (code == 0)
      return e0;
   if (code == 1)
      return e1;
   if (r0 > r1)
      return ((8 - code) * e0 + (code - 1) * e1) / 7;
   if (code < 6)
      return ((6 - code) * e0 + (code - 1) * e1) / 5;
   if (code == 6)
      return is_signed ? -1.0 : 0.0;
   return 1.0;
}

static uint16_t
ref_rgtc16(const uint8_t *b, int t, bool is_signed)
{
   double v = ref_rgtc(b, t, is_signed);
   if (is_signed)
      return (uint16_t)(int16_t)round_away(v * 32767);
   return round_half_up(v * 65535);
}

/* The expected destination texel (kinds[k].texel_bytes bytes). */
static void
reference(enum kind k, const uint8_t *b, int t, uint8_t *out)
{
   uint16_t *o16 = (uint16_t *)out;
   switch (k) {
   case BC1_RGB:
   case BC1_RGBA:
      ref_s3tc_color(b, t, false, k == BC1_RGBA, out);
      break;
   case BC2:
      ref_s3tc_color(b + 8, t, true, true, out);
      out[3] = ((le64(b) >> (4 * t)) & 0xf) * 17;
      break;
   case BC3:
      ref_s3tc_color(b + 8, t, true, true, out);
      out[3] = round_half_up(ref_rgtc(b, t, false) * 255);
      break;
   case BC4U:
   case BC4S:
      o16[0] = ref_rgtc16(b, t, k == BC4S);
      break;
   case BC5U:
   case BC5S:
      o16[0] = ref_rgtc16(b, t, k == BC5S);
      o16[1] = ref_rgtc16(b + 8, t, k == BC5S);
      break;
   case BC6U:
   case BC6S: {
      float f[4];
      fetch_rgb_float_from_block(b, f, t, k == BC6S);
      for (int c = 0; c < 4; c++)
         o16[c] = _mesa_float_to_half(f[c]);
      break;
   }
   case BC7:
      fetch_rgba_unorm_from_block(b, out, t);
      break;
   default:
      abort();
   }
}

/* ---- test blocks ----------------------------------------------------- */

static uint64_t rng = 0x9e3779b97f4a7c15ull;

static uint8_t
rnd8(void)
{
   rng ^= rng << 13;
   rng ^= rng >> 7;
   rng ^= rng << 17;
   return rng >> 24;
}

static bool
has_neg_zero(const uint8_t *b)
{
   for (int t = 0; t < 16; t++) {
      float f[4];
      fetch_rgb_float_from_block(b, f, t, true);
      for (int c = 0; c < 3; c++)
         if (f[c] == 0.0f && signbit(f[c]))
            return true;
   }
   return false;
}

/* bench uniform: every BC6H/BC7 block in this mode (BC7: the mode number;
 * BC6H: the low mode bits, 5 of them), as real textures use few modes;
 * negative: random blocks
 */
static int g_force_mode = -1;

/* Random blocks, with every fourth block steered at the cases that matter. */
static void
make_block(enum kind k, unsigned n, uint8_t *b)
{
   for (unsigned i = 0; i < kinds[k].block_bytes; i++)
      b[i] = rnd8();
   if (g_force_mode >= 0) {
      if (k == BC7)
         b[0] = (b[0] & ~((2u << g_force_mode) - 1)) | (1u << g_force_mode);
      else if (k == BC6U || k == BC6S)
         b[0] = (b[0] & ~0x1fu) | g_force_mode;
      return;
   }
   if (n % 4)
      return;
   unsigned sel = (n / 4) % 8;
   switch (k) {
   case BC1_RGB:
   case BC1_RGBA:
      if (sel < 4) { /* three-colour mode, and the 1/2 tie (red 31 = 15 + 16) */
         uint16_t c0 = (b[0] | b[1] << 8) & 0x07ff, c1 = (b[2] | b[3] << 8) | 0x8000;
         if (sel == 0)
            c0 |= 15 << 11, c1 = (c1 & 0x07ff) | 16 << 11;
         b[0] = c0, b[1] = c0 >> 8, b[2] = c1, b[3] = c1 >> 8;
      } else if (sel == 4) {
         b[2] = b[0], b[3] = b[1]; /* c0 == c1 */
      }
      break;
   case BC3:
   case BC4U:
   case BC4S:
   case BC5U:
   case BC5S:
      if (sel == 0)
         b[0] = 0x80, b[1] = 0x81; /* -128 and -127 signed */
      else if (sel == 1)
         b[0] = b[1]; /* equal endpoints: the five-value mode */
      else if (sel == 2)
         b[0] = 0x00, b[1] = 0xff;
      if (k == BC5U || k == BC5S)
         b[8] = b[1], b[9] = b[0];
      break;
   case BC7:
      if (sel == 7)
         b[0] = 0; /* no mode bit: reserved, decodes to zero */
      else
         b[0] = (b[0] & ~((2u << sel) - 1)) | (1u << sel); /* mode sel */
      break;
   case BC6S:
      /* -0.0 (0x8000) must stay -0.0. */
      /* Mode 15 (16-bit endpoints, 4-bit deltas): all-ones endpoints and
       * zero deltas make every channel -1 before finish_unquantize, which
       * is -0.0; the index bits (65 and up) stay random.
       */
      if (sel < 2) {
         uint8_t bits[65];
         for (int i = 0; i < 65; i++)
            bits[i] = i < 5 ? (0x0f >> i) & 1 : !((i >= 35 && i <= 38) || (i >= 45 && i <= 48) || (i >= 55 && i <= 58));
         for (int i = 0; i < 65; i++)
            b[i / 8] = (b[i / 8] & ~(1u << (i % 8))) | bits[i] << (i % 8);
      }
      break;
   default: /* BC6H: the 5 random mode bits already cover reserved modes */
      break;
   }
}

/* ---- Vulkan ---------------------------------------------------------- */

static VkDevice dev;
static VkPhysicalDevice pdev;
static VkQueue queue;
static uint32_t qfam;
static VkCommandPool pool;
static PFN_vkCmdPushDescriptorSetKHR push_desc;

static uint32_t
mem_type(uint32_t bits, VkMemoryPropertyFlags want)
{
   VkPhysicalDeviceMemoryProperties p;
   vkGetPhysicalDeviceMemoryProperties(pdev, &p);
   for (uint32_t i = 0; i < p.memoryTypeCount; i++)
      if ((bits & (1u << i)) && (p.memoryTypes[i].propertyFlags & want) == want)
         return i;
   fprintf(stderr, "no memory type\n");
   exit(2);
}

static VkDeviceMemory
bind_mem(VkMemoryRequirements req, VkMemoryPropertyFlags want)
{
   VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, req.size, mem_type(req.memoryTypeBits, want)};
   VkDeviceMemory m;
   CHECK(vkAllocateMemory(dev, &ai, NULL, &m));
   return m;
}

static VkBuffer
make_buffer(VkDeviceSize size, VkBufferUsageFlags usage, VkDeviceMemory *mem, void **map)
{
   VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage};
   VkBuffer b;
   CHECK(vkCreateBuffer(dev, &bi, NULL, &b));
   VkMemoryRequirements req;
   vkGetBufferMemoryRequirements(dev, b, &req);
   *mem = bind_mem(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
   CHECK(vkBindBufferMemory(dev, b, *mem, 0));
   CHECK(vkMapMemory(dev, *mem, 0, size, 0, map));
   return b;
}

static VkImage
make_image(bool is3d, VkFormat fmt, uint32_t w, uint32_t h, VkImageUsageFlags usage, VkDeviceMemory *mem,
           VkImageView *view)
{
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = is3d ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {w, h, is3d ? BZ : 1},
      .mipLevels = 1,
      .arrayLayers = is3d ? 1 : BZ,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = usage,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   *mem = bind_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, *mem, 0));
   VkImageViewCreateInfo vi = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      .image = img,
      .viewType = is3d ? VK_IMAGE_VIEW_TYPE_3D : VK_IMAGE_VIEW_TYPE_2D_ARRAY,
      .format = fmt,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, is3d ? 1 : BZ},
   };
   CHECK(vkCreateImageView(dev, &vi, NULL, view));
   return img;
}

static void
barrier(VkCommandBuffer cb, VkImage img, bool is3d, VkImageLayout from, VkImageLayout to, VkAccessFlags src_access,
        VkAccessFlags dst_access, VkPipelineStageFlags src, VkPipelineStageFlags dst)
{
   VkImageMemoryBarrier b = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
      .srcAccessMask = src_access,
      .dstAccessMask = dst_access,
      .oldLayout = from,
      .newLayout = to,
      .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .image = img,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, is3d ? 1 : BZ},
   };
   vkCmdPipelineBarrier(cb, src, dst, 0, 0, NULL, 0, NULL, 1, &b);
}

/* Decodes one kind in one image type; returns the number of wrong texels. */
/* the layouts of bcn_common.h: texels per invocation (16 is the Mesa build)
 * and texels per workgroup in x and y
 */
#define LAYOUTS 5
static const unsigned layout_texels[LAYOUTS] = {0, 1, 4, 8, 16}; /* 0: the Mesa build's */
static const unsigned layout_tile[LAYOUTS] = {0, 8, 16, 32, 32};
static int g_layout; /* the one run() tests */

static unsigned
tile_of(enum kind k, int layout)
{
   return layout ? layout_tile[layout] : kinds[k].mesa_wg;
}

static unsigned
run(enum kind k, bool is3d, VkDescriptorSetLayout dsl, VkPipelineLayout pl)
{
   const unsigned tile = tile_of(k, g_layout);
   const unsigned nblocks = BX * BY * BZ, bb = kinds[k].block_bytes, tb = kinds[k].texel_bytes;
   const VkFormat load = bb == 16 ? VK_FORMAT_R32G32B32A32_UINT : VK_FORMAT_R32G32_UINT;

   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, kinds[k].size[g_layout][is3d],
                                  kinds[k].code[g_layout][is3d]};
   VkShaderModule mod;
   CHECK(vkCreateShaderModule(dev, &mi, NULL, &mod));
   VkSpecializationMapEntry me[2] = {{0, 0, 4}, {1, 4, 4}};
   VkSpecializationInfo si = {2, me, 8, kinds[k].spec};
   VkComputePipelineCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, mod, "main",
                &si},
      .layout = pl,
   };
   VkPipeline pipe;
   CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &pipe));

   VkDeviceMemory up_mem, down_mem, src_mem, dst_mem;
   uint8_t *up, *down;
   VkBuffer upb = make_buffer(nblocks * bb, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &up_mem, (void **)&up);
   VkBuffer downb = make_buffer((size_t)W * H * BZ * tb, VK_BUFFER_USAGE_TRANSFER_DST_BIT, &down_mem, (void **)&down);
   unsigned neg_zero = 0;
   for (unsigned n = 0; n < nblocks; n++) {
      make_block(k, n, up + n * bb);
      neg_zero += k == BC6S && has_neg_zero(up + n * bb);
   }
   if (k == BC6S)
      printf("  (%u blocks with a -0.0 texel)\n", neg_zero);
   memset(down, 0xcd, (size_t)W * H * BZ * tb);

   VkImageView src_view, dst_view;
   VkImage src = make_image(is3d, load, BX, BY, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT,
                            &src_mem, &src_view);
   VkImage dst = make_image(is3d, kinds[k].store, W, H, VK_IMAGE_USAGE_STORAGE_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
                            &dst_mem, &dst_view);

   VkCommandBuffer cb;
   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   CHECK(vkBeginCommandBuffer(cb, &bi));

   barrier(cb, src, is3d, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 0,
           VK_ACCESS_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   VkBufferImageCopy up_copy = {
      .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, is3d ? 1 : BZ},
      .imageExtent = {BX, BY, is3d ? BZ : 1},
   };
   vkCmdCopyBufferToImage(cb, upb, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &up_copy);
   barrier(cb, src, is3d, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
           VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
           VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   barrier(cb, dst, is3d, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, 0, VK_ACCESS_SHADER_WRITE_BIT,
           VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);

   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
   VkDescriptorImageInfo s_info = {VK_NULL_HANDLE, src_view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorImageInfo d_info = {VK_NULL_HANDLE, dst_view, VK_IMAGE_LAYOUT_GENERAL};
   VkWriteDescriptorSet wr[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &s_info},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, .pImageInfo = &d_info},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);

   /* Three regions: the top of layer 0 (60 rows, a partial tile), the rest
    * of layer 0 from row 60, and all of layer 1 (or slice 1).
    */
   const int32_t regions[3][6] = {
      {0, 0, 0, W, 60, 1},
      {0, 60, 0, W, H - 60, 1},
      {0, 0, 1, W, H, 1},
   };
   for (int r = 0; r < 3; r++) {
      int32_t pc[8] = {regions[r][0], regions[r][1], regions[r][2], 0, regions[r][3], regions[r][4], regions[r][5], 0};
      vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(pc), pc);
      vkCmdDispatch(cb, (regions[r][3] + tile - 1) / tile, (regions[r][4] + tile - 1) / tile, regions[r][5]);
   }

   barrier(cb, dst, is3d, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, VK_ACCESS_SHADER_WRITE_BIT,
           VK_ACCESS_TRANSFER_READ_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   VkBufferImageCopy down_copy = {
      .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, is3d ? 1 : BZ},
      .imageExtent = {W, H, is3d ? BZ : 1},
   };
   vkCmdCopyImageToBuffer(cb, dst, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, downb, 1, &down_copy);
   VkMemoryBarrier hb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &hb, 0, NULL, 0, NULL);
   CHECK(vkEndCommandBuffer(cb));

   VkSubmitInfo sub = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &sub, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));

   unsigned bad = 0, shown = 0;
   for (unsigned z = 0; z < BZ; z++) {
      for (unsigned y = 0; y < H; y++) {
         for (unsigned x = 0; x < W; x++) {
            const uint8_t *blk = up + ((z * BY + y / 4) * BX + x / 4) * bb;
            uint8_t want[8] = {0};
            reference(k, blk, (y % 4) * 4 + x % 4, want);
            const uint8_t *got = down + (((size_t)z * H + y) * W + x) * tb;
            if (memcmp(want, got, tb)) {
               if (shown++ < 4) {
                  printf("  %s %s texel (%u,%u,%u) block", kinds[k].name, is3d ? "3D" : "2D", x, y, z);
                  for (unsigned i = 0; i < bb; i++)
                     printf(" %02x", blk[i]);
                  printf("\n    want");
                  for (unsigned i = 0; i < tb; i++)
                     printf(" %02x", want[i]);
                  printf("  got");
                  for (unsigned i = 0; i < tb; i++)
                     printf(" %02x", got[i]);
                  printf("\n");
               }
               bad++;
            }
         }
      }
   }

   vkDestroyImageView(dev, src_view, NULL);
   vkDestroyImageView(dev, dst_view, NULL);
   vkDestroyImage(dev, src, NULL);
   vkDestroyImage(dev, dst, NULL);
   vkDestroyBuffer(dev, upb, NULL);
   vkDestroyBuffer(dev, downb, NULL);
   vkFreeMemory(dev, up_mem, NULL);
   vkFreeMemory(dev, down_mem, NULL);
   vkFreeMemory(dev, src_mem, NULL);
   vkFreeMemory(dev, dst_mem, NULL);
   vkDestroyPipeline(dev, pipe, NULL);
   vkDestroyShaderModule(dev, mod, NULL);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   return bad;
}

/* ---- benchmark --------------------------------------------------------- */

#define BENCH_SIZE 2048
#define BENCH_REPS 20

static VkPipeline
make_pipeline(const uint32_t *code, size_t size, const uint32_t spec[2], VkPipelineLayout pl)
{
   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, size, code};
   VkShaderModule mod;
   CHECK(vkCreateShaderModule(dev, &mi, NULL, &mod));
   VkSpecializationMapEntry me[2] = {{0, 0, 4}, {1, 4, 4}};
   VkSpecializationInfo si = {2, me, 8, spec};
   VkComputePipelineCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, mod, "main",
                &si},
      .layout = pl,
   };
   VkPipeline pipe;
   CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &pipe));
   vkDestroyShaderModule(dev, mod, NULL);
   return pipe;
}

static VkImage
make_image_2d(VkFormat fmt, uint32_t w, uint32_t h, VkImageUsageFlags usage, VkDeviceMemory *mem, VkImageView *view,
              VkDeviceSize *bytes)
{
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {w, h, 1},
      .mipLevels = 1,
      .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = usage,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   *bytes = req.size;
   *mem = bind_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, *mem, 0));
   VkImageViewCreateInfo vi = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      .image = img,
      .viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY,
      .format = fmt,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
   };
   CHECK(vkCreateImageView(dev, &vi, NULL, view));
   return img;
}

static void
img_barrier(VkCommandBuffer cb, VkImage img, VkImageLayout from, VkImageLayout to, VkAccessFlags sa,
            VkAccessFlags da, VkPipelineStageFlags ss, VkPipelineStageFlags ds)
{
   VkImageMemoryBarrier b = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
      .srcAccessMask = sa,
      .dstAccessMask = da,
      .oldLayout = from,
      .newLayout = to,
      .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .image = img,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
   };
   vkCmdPipelineBarrier(cb, ss, ds, 0, 0, NULL, 0, NULL, 1, &b);
}

/* The floor shader of kind k's store format in a layout (0: the Mesa
 * build's, whose workgroup tells its BCN_TEXELS: 16x16 is 4, 32x32 is 8).
 */
static void
floor_code(enum kind k, int layout, const uint32_t **code, size_t *size)
{
   if (!layout)
      layout = kinds[k].mesa_wg == 16 ? 2 : 3;
#define F(n)                                                                                                    \
   {                                                                                                            \
      const uint32_t *c[LAYOUTS] = {NULL, bcn_floor_##n##_t1_spv, bcn_floor_##n##_t4_spv,                        \
                                    bcn_floor_##n##_t8_spv, bcn_floor_##n##_t16_spv};                             \
      const size_t z[LAYOUTS] = {0, sizeof(bcn_floor_##n##_t1_spv), sizeof(bcn_floor_##n##_t4_spv),               \
                                 sizeof(bcn_floor_##n##_t8_spv), sizeof(bcn_floor_##n##_t16_spv)};                \
      *code = c[layout];                                                                                        \
      *size = z[layout];                                                                                        \
   }
   switch (kinds[k].store) {
   case VK_FORMAT_R8G8B8A8_UINT: F(rgba8ui); break;
   case VK_FORMAT_R16_UINT: F(r16ui); break;
   case VK_FORMAT_R16G16_UINT: F(rg16ui); break;
   default: F(rgba16ui); break;
   }
#undef F
}

/* Times BENCH_REPS decodes of a BENCH_SIZE^2 texture and as many floor
 * passes, in one command buffer (a barrier between passes, so each one
 * finishes before the next starts). Prints ms per pass and memory.
 */
static void
bench(enum kind k, VkPipelineLayout pl, double ts_period)
{
   const unsigned bw = BENCH_SIZE / 4, nblocks = bw * bw, bb = kinds[k].block_bytes;
   const VkFormat load = bb == 16 ? VK_FORMAT_R32G32B32A32_UINT : VK_FORMAT_R32G32_UINT;
   static const uint32_t no_spec[2] = {0, 0};
   /* each layout's decode, then each layout's floor */
   VkPipeline pipes[2 * LAYOUTS];
   unsigned tile[2 * LAYOUTS];
   for (int l = 0; l < LAYOUTS; l++) {
      const uint32_t *fc;
      size_t fs;
      floor_code(k, l, &fc, &fs);
      pipes[l] = make_pipeline(kinds[k].code[l][0], kinds[k].size[l][0], kinds[k].spec, pl);
      pipes[LAYOUTS + l] = make_pipeline(fc, fs, no_spec, pl);
      tile[l] = tile[LAYOUTS + l] = tile_of(k, l);
   }

   VkDeviceMemory up_mem, src_mem, dst_mem;
   uint8_t *up;
   VkBuffer upb = make_buffer((VkDeviceSize)nblocks * bb, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &up_mem, (void **)&up);
   for (unsigned n = 0; n < nblocks; n++)
      make_block(k, n, up + (size_t)n * bb);
   VkImageView src_view, dst_view;
   VkDeviceSize src_bytes, dst_bytes;
   VkImage src = make_image_2d(load, bw, bw, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &src_mem,
                               &src_view, &src_bytes);
   VkImage dst = make_image_2d(kinds[k].store, BENCH_SIZE, BENCH_SIZE, VK_IMAGE_USAGE_STORAGE_BIT, &dst_mem, &dst_view,
                               &dst_bytes);

   VkQueryPoolCreateInfo qpi = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
                                .queryType = VK_QUERY_TYPE_TIMESTAMP, .queryCount = 4 * 2 * LAYOUTS};
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &qpi, NULL, &qp));

   VkCommandBuffer cb;
   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   vkCmdResetQueryPool(cb, qp, 0, 4 * 2 * LAYOUTS);
   img_barrier(cb, src, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 0,
               VK_ACCESS_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   VkBufferImageCopy up_copy = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {bw, bw, 1}};
   vkCmdCopyBufferToImage(cb, upb, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &up_copy);
   img_barrier(cb, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
               VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
               VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   img_barrier(cb, dst, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, 0, VK_ACCESS_SHADER_WRITE_BIT,
               VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);

   VkDescriptorImageInfo s_info = {VK_NULL_HANDLE, src_view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorImageInfo d_info = {VK_NULL_HANDLE, dst_view, VK_IMAGE_LAYOUT_GENERAL};
   VkWriteDescriptorSet wr[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &s_info},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, .pImageInfo = &d_info},
   };
   int32_t pc[8] = {0, 0, 0, 0, BENCH_SIZE, BENCH_SIZE, 1, 0};
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT,
                         VK_ACCESS_SHADER_WRITE_BIT};

   /* each pipeline twice, in turn: the best of two for each, so none gains
    * from its place in the order
    */
   for (int seg = 0; seg < 2 * 2 * LAYOUTS; seg++) {
      int p = seg % (2 * LAYOUTS);
      unsigned n = BENCH_SIZE / tile[p];
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipes[p]);
      push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);
      vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(pc), pc);
      /* one warm-up pass, then the timed ones */
      vkCmdDispatch(cb, n, n, 1);
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 1, &mb,
                           0, NULL, 0, NULL);
      /* bottom of pipe: written when all earlier work is done */
      vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, 2 * seg);
      for (int r = 0; r < BENCH_REPS; r++) {
         vkCmdDispatch(cb, n, n, 1);
         vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 1,
                              &mb, 0, NULL, 0, NULL);
      }
      vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, 2 * seg + 1);
   }
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo sub = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &sub, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   uint64_t ts[4 * 2 * LAYOUTS];
   CHECK(vkGetQueryPoolResults(dev, qp, 0, 4 * 2 * LAYOUTS, sizeof(ts), ts, 8,
                               VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));

   double ms[2 * LAYOUTS];
   for (int p = 0; p < 2 * LAYOUTS; p++)
      ms[p] = 1e9;
   for (int seg = 0; seg < 2 * 2 * LAYOUTS; seg++) {
      double t = (double)(ts[2 * seg + 1] - ts[2 * seg]) * ts_period / 1e6 / BENCH_REPS;
      if (t < ms[seg % (2 * LAYOUTS)])
         ms[seg % (2 * LAYOUTS)] = t;
   }
   printf("%-12s Mesa %5.3f (%5.3f)", kinds[k].name, ms[0], ms[LAYOUTS]);
   for (int l = 1; l < LAYOUTS; l++)
      printf("  t%-2u %5.3f (%5.3f)", layout_texels[l], ms[l], ms[LAYOUTS + l]);
   printf("  ms (floor)\n");

   vkDestroyQueryPool(dev, qp, NULL);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyImageView(dev, src_view, NULL);
   vkDestroyImageView(dev, dst_view, NULL);
   vkDestroyImage(dev, src, NULL);
   vkDestroyImage(dev, dst, NULL);
   vkDestroyBuffer(dev, upb, NULL);
   vkFreeMemory(dev, up_mem, NULL);
   vkFreeMemory(dev, src_mem, NULL);
   vkFreeMemory(dev, dst_mem, NULL);
   for (int p = 0; p < 2 * LAYOUTS; p++)
      vkDestroyPipeline(dev, pipes[p], NULL);
}

static VkInstance inst;
static VkDescriptorSetLayout dsl;
static VkPhysicalDeviceProperties props;
static VkQueueFamilyProperties qf[8];

/* Picks the device, creates it with push descriptors (and shaderInt64 when
 * offered, for astc_bench.c), and the layouts of vk_texcompress_bcn.c.
 */
static VkPipelineLayout
init_device(const char *want)
{
   VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
   VkInstanceCreateInfo ici = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   CHECK(vkCreateInstance(&ici, NULL, &inst));

   uint32_t n = 8;
   VkPhysicalDevice pds[8];
   CHECK(vkEnumeratePhysicalDevices(inst, &n, pds));
   for (uint32_t i = 0; i < n; i++) {
      vkGetPhysicalDeviceProperties(pds[i], &props);
      if (strstr(props.deviceName, want)) {
         pdev = pds[i];
         break;
      }
   }
   if (!pdev) {
      fprintf(stderr, "no device matching \"%s\"\n", want);
      exit(2);
   }
   printf("device: %s\n", props.deviceName);

   VkPhysicalDeviceFeatures feat;
   vkGetPhysicalDeviceFeatures(pdev, &feat);
   if (!feat.shaderStorageImageExtendedFormats)
      printf("note: shaderStorageImageExtendedFormats is off (needed for R16/R16G16 UINT storage)\n");

   uint32_t nq = 8;
   vkGetPhysicalDeviceQueueFamilyProperties(pdev, &nq, qf);
   for (qfam = 0; qfam < nq && !(qf[qfam].queueFlags & VK_QUEUE_COMPUTE_BIT); qfam++)
      ;
   float prio = 1.0f;
   VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, NULL, 0, qfam, 1, &prio};
   const char *exts[] = {VK_KHR_PUSH_DESCRIPTOR_EXTENSION_NAME};
   VkPhysicalDeviceFeatures enable = {.shaderStorageImageExtendedFormats = feat.shaderStorageImageExtendedFormats,
                                      .shaderInt64 = feat.shaderInt64};
   VkDeviceCreateInfo dci = {
      .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
      .queueCreateInfoCount = 1,
      .pQueueCreateInfos = &qci,
      .enabledExtensionCount = 1,
      .ppEnabledExtensionNames = exts,
      .pEnabledFeatures = &enable,
   };
   CHECK(vkCreateDevice(pdev, &dci, NULL, &dev));
   vkGetDeviceQueue(dev, qfam, 0, &queue);
   push_desc = (PFN_vkCmdPushDescriptorSetKHR)vkGetDeviceProcAddr(dev, "vkCmdPushDescriptorSetKHR");
   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, NULL, 0, qfam};
   CHECK(vkCreateCommandPool(dev, &pci, NULL, &pool));

   /* The same layouts as vk_texcompress_bcn.c. */
   VkDescriptorSetLayoutBinding binds[2] = {
      {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo dslci = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                            VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, binds};
   CHECK(vkCreateDescriptorSetLayout(dev, &dslci, NULL, &dsl));
   VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 32};
   VkPipelineLayoutCreateInfo plci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
   VkPipelineLayout pl;
   CHECK(vkCreatePipelineLayout(dev, &plci, NULL, &pl));
   return pl;
}

#ifndef BCN_TEST_NO_MAIN
int
main(int argc, char **argv)
{
   VkPipelineLayout pl = init_device(argc > 1 ? argv[1] : "");

   /* "coop" as the last argument: BC7's per-texel layout (t1) is the
    * subgroup-cooperative decoder instead
    */
   if (argc > 2 && !strcmp(argv[argc - 1], "coop")) {
      kinds[BC7].code[1][0] = bc7_coop_2d_spv;
      kinds[BC7].code[1][1] = bc7_coop_3d_spv;
      kinds[BC7].size[1][0] = sizeof(bc7_coop_2d_spv);
      kinds[BC7].size[1][1] = sizeof(bc7_coop_3d_spv);
      printf("BC7 t1 is bc7_coop.comp\n");
      argc--;
   }

   if (argc > 2 && !strcmp(argv[2], "compile")) {
      /* each decoder once, a marker line first (for compiler statistics such
       * as KRAID_DEBUG=stats with the shader cache off)
       */
      for (int l = 0; l < LAYOUTS; l++) {
         for (int k = 0; k < KINDS; k++) {
            printf("=== %s %s%u\n", kinds[k].name, l ? "t" : "Mesa wg ", l ? layout_texels[l] : kinds[k].mesa_wg);
            fflush(stdout);
            vkDestroyPipeline(dev, make_pipeline(kinds[k].code[l][0], kinds[k].size[l][0], kinds[k].spec, pl), NULL);
         }
      }
      return 0;
   }

   if (argc > 2 && !strcmp(argv[2], "bench")) {
      if (!qf[qfam].timestampValidBits) {
         fprintf(stderr, "no timestamps on queue family %u\n", qfam);
         return 2;
      }
      if (argc > 3 && !strcmp(argv[3], "uniform")) {
         static const struct {
            enum kind k;
            int mode;
            const char *what;
         } u[] = {
            {BC7, 6, "BC7 mode 6 (1 subset, RGBA)"},
            {BC7, 1, "BC7 mode 1 (2 subsets, RGB)"},
            {BC6U, 0x03, "BC6H_UFLOAT 1 region 10-bit"},
            {BC6U, 0x02, "BC6H_UFLOAT 2 regions"},
            {BC6S, 0x03, "BC6H_SFLOAT 1 region 10-bit"},
         };
         printf("%dx%d, 2D, %d timed passes each (every block in one mode)\n", BENCH_SIZE, BENCH_SIZE, BENCH_REPS);
         for (unsigned i = 0; i < sizeof(u) / sizeof(u[0]); i++) {
            g_force_mode = u[i].mode;
            printf("%s\n", u[i].what);
            bench(u[i].k, pl, props.limits.timestampPeriod);
         }
         return 0;
      }
      printf("%dx%d, 2D, %d timed passes each (random blocks)\n", BENCH_SIZE, BENCH_SIZE, BENCH_REPS);
      for (int k = 0; k < KINDS; k++)
         bench(k, pl, props.limits.timestampPeriod);
      return 0;
   }

   unsigned total_bad = 0;
   for (g_layout = 0; g_layout < LAYOUTS; g_layout++) {
      for (int is3d = 0; is3d < 2; is3d++) {
         for (int k = 0; k < KINDS; k++) {
            unsigned bad = run(k, is3d, dsl, pl);
            printf("%-12s %s%-2u %s: %s (%u of %u texels wrong)\n", kinds[k].name, g_layout ? "t" : "Mesa wg ",
                   g_layout ? layout_texels[g_layout] : kinds[k].mesa_wg,
                   is3d ? "3D      " : "2D array", bad ? "FAIL" : "pass", bad, W * H * BZ);
            total_bad += bad;
         }
      }
   }

   vkDestroyPipelineLayout(dev, pl, NULL);
   vkDestroyDescriptorSetLayout(dev, dsl, NULL);
   vkDestroyCommandPool(dev, pool, NULL);
   vkDestroyDevice(dev, NULL);
   vkDestroyInstance(inst, NULL);
   printf("%s\n", total_bad ? "FAIL" : "all pass");
   return total_bad != 0;
}
#endif

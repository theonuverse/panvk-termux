/*
 * D-0016 test: BC images used the way applications use them, on any Vulkan
 * device (PanVK emulates BC with a hidden decoded plane, lavapipe samples BC
 * itself), compared texel by texel with the CPU reference of bcn_ref.h.
 *
 * For each of the 14 BC formats, in a 2D array image (61x45, 6 mips,
 * 3 layers) and a 3D image (29x21x5, 5 mips):
 *   1. vkCmdCopyBufferToImage of every mip level (all layers or slices);
 *   2. partial updates: a region of mip 0 reaching the right edge with a
 *      buffer row length longer than the region, in one layer (slice), and
 *      an interior 8x8 region of mip 1 over two layers (slices);
 *   3. vkCmdCopyImage from another BC image into mip 0 (BC to BC);
 *   4. vkCmdCopyImage from an R32G32(B32A32)_UINT image (one texel per
 *      block) over the whole of mip 2, layer (slice) 0, which runs past the
 *      level's edge in texels;
 * then, after the application's barrier (COPY -> compute/copy):
 *   - every texel of every level and layer through a sampled view in the
 *     image's format (texelFetch in bcn_upload_read.comp), exact; sRGB
 *     formats also through their UNORM alias (MUTABLE_FORMAT), exact, while
 *     the sRGB view is checked against the sRGB decode of the reference;
 *   - the blocks, copied back out with vkCmdCopyImageToBuffer, exact;
 *   - 2D, UNORM/SNORM/FLOAT: vkCmdBlitImage of mip 1, layer 0 into the
 *     emulation format (NEAREST, same size), exact, where BLIT_DST allows.
 * It also prints the format features and the image's memory size against
 * the size of its blocks.
 *
 * "bench": GPU time of vkCmdCopyBufferToImage of a 2048x2048 BC1, BC3, BC4, BC5, BC7
 * mip chain against the same bytes copied into an R32G32(B32A32)_UINT image
 * of the block extent (the copy alone), BOTTOM_OF_PIPE timestamps around 8
 * uploads into 8 images in one command buffer (a loading screen's shape:
 * the GPU stays busy). With panvk_bcn_emulation=false in the environment
 * it times the copy into a BC image without the hidden plane (a
 * measurement only: BC is then not supported).
 *
 * Build and run in the guest: tools/bcn-test/run.sh upload (see there).
 * "approx" (for lavapipe, whose S3TC and RGTC decoders work in 8 bits):
 * sampled and blitted texels may be two 8-bit steps off; blocks stay exact.
 *
 * "lowmem" (D-0017, PanVK with panvk_bcn_lowmem=true): BC1 images keep ASTC
 * 4x4 in the hidden plane, so their sampled and blitted texels are compared
 * with the model of lm_bc1_to_astc (bcn_lowmem_ref.h: the transcode as the
 * Mali decodes it, RGBA8 decode mode; sRGB views: the ASTC sRGB decode),
 * and BC4/BC5 keep R8/RG8, compared with the spec's values rounded to 8
 * bits, both exactly; every other format and all blocks stay exact against
 * bcn_ref.h.
 *
 * "noread" as the last argument (after bench, lowmem or exact): the images
 * have no TRANSFER_SRC usage, so PanVK keeps no blocks and decodes straight
 * from the upload buffer; nothing is copied or blitted out of them.
 *
 * "quality <file.dds> ...": what a driver's BC images look like against the
 * exact decode, on real textures (DDS files with BC1 or BC3 blocks, all
 * their mips): the file's own blocks, and made from its decode BC4 (BC3's
 * alpha blocks), BC5 (red and green, for *_norm* files), BC6H (rgb^2.2 * 8)
 * and BC7 with Mesa's encoders. Prints for each format the PSNR over all
 * textures (BC6H: of v / (1 + v)), the worst texture's, the largest error
 * and the share of texels more than 2/255 and 8/255 off.
 *
 * Usage: bcn_upload [device-name-substring [exact|approx|bench|lowmem [noread]]]
 *        bcn_upload device-name-substring quality <file.dds> ...
 */

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>

#include <vulkan/vulkan.h>

#include "util/format/texcompress_bptc_tmp.h"
#include "util/format/u_format_bptc.h"
#include "util/format/u_format_rgtc.h"

#include "bcn_ref.h"
#include "bcn_lowmem_ref.h"
#include "bcn_upload_read_2d_spv.h"
#include "bcn_upload_read_3d_spv.h"

#define CHECK(x)                                                                \
   do {                                                                         \
      VkResult r_ = (x);                                                        \
      if (r_ != VK_SUCCESS) {                                                   \
         fprintf(stderr, "%s:%d: %s = %d\n", __FILE__, __LINE__, #x, r_);       \
         exit(2);                                                               \
      }                                                                         \
   } while (0)

#define MAX_MIPS 12

static const struct fmt {
   VkFormat format;
   VkFormat unorm; /* sRGB formats: the UNORM alias, else 0 */
   VkFormat emu;   /* what the blit writes, exact */
   enum kind kind;
   const char *name;
} fmts[] = {
   {VK_FORMAT_BC1_RGB_UNORM_BLOCK, 0, VK_FORMAT_R8G8B8A8_UNORM, BC1_RGB, "BC1_RGB_UNORM"},
   {VK_FORMAT_BC1_RGB_SRGB_BLOCK, VK_FORMAT_BC1_RGB_UNORM_BLOCK, 0, BC1_RGB, "BC1_RGB_SRGB"},
   {VK_FORMAT_BC1_RGBA_UNORM_BLOCK, 0, VK_FORMAT_R8G8B8A8_UNORM, BC1_RGBA, "BC1_RGBA_UNORM"},
   {VK_FORMAT_BC1_RGBA_SRGB_BLOCK, VK_FORMAT_BC1_RGBA_UNORM_BLOCK, 0, BC1_RGBA, "BC1_RGBA_SRGB"},
   {VK_FORMAT_BC2_UNORM_BLOCK, 0, VK_FORMAT_R8G8B8A8_UNORM, BC2, "BC2_UNORM"},
   {VK_FORMAT_BC2_SRGB_BLOCK, VK_FORMAT_BC2_UNORM_BLOCK, 0, BC2, "BC2_SRGB"},
   {VK_FORMAT_BC3_UNORM_BLOCK, 0, VK_FORMAT_R8G8B8A8_UNORM, BC3, "BC3_UNORM"},
   {VK_FORMAT_BC3_SRGB_BLOCK, VK_FORMAT_BC3_UNORM_BLOCK, 0, BC3, "BC3_SRGB"},
   {VK_FORMAT_BC4_UNORM_BLOCK, 0, VK_FORMAT_R16_UNORM, BC4U, "BC4_UNORM"},
   {VK_FORMAT_BC4_SNORM_BLOCK, 0, VK_FORMAT_R16_SNORM, BC4S, "BC4_SNORM"},
   {VK_FORMAT_BC5_UNORM_BLOCK, 0, VK_FORMAT_R16G16_UNORM, BC5U, "BC5_UNORM"},
   {VK_FORMAT_BC5_SNORM_BLOCK, 0, VK_FORMAT_R16G16_SNORM, BC5S, "BC5_SNORM"},
   {VK_FORMAT_BC6H_UFLOAT_BLOCK, 0, VK_FORMAT_R16G16B16A16_SFLOAT, BC6U, "BC6H_UFLOAT"},
   {VK_FORMAT_BC6H_SFLOAT_BLOCK, 0, VK_FORMAT_R16G16B16A16_SFLOAT, BC6S, "BC6H_SFLOAT"},
   {VK_FORMAT_BC7_UNORM_BLOCK, 0, VK_FORMAT_R8G8B8A8_UNORM, BC7, "BC7_UNORM"},
   {VK_FORMAT_BC7_SRGB_BLOCK, VK_FORMAT_BC7_UNORM_BLOCK, 0, BC7, "BC7_SRGB"},
};

/* channels the format has, and bytes of the reference texel */
static unsigned
channels(enum kind k)
{
   return k == BC4U || k == BC4S ? 1 : k == BC5U || k == BC5S ? 2 : 4;
}

static unsigned
texel_bytes(enum kind k)
{
   return k == BC4U || k == BC4S ? 2 : k == BC6U || k == BC6S ? 8 : 4;
}

/* ---- Vulkan ---------------------------------------------------------- */

static VkInstance inst;
static VkPhysicalDevice pdev;
static VkPhysicalDeviceProperties props;
static VkDevice dev;
static VkQueue queue;
static uint32_t qfam;
static VkCommandPool pool;
static PFN_vkCmdPushDescriptorSetKHR push_desc;
static VkDescriptorSetLayout dsl;
static VkPipelineLayout pl;
static VkPipeline read_pipe[2]; /* 2D array, 3D */
static VkSampler sampler;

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

struct buf {
   VkBuffer b;
   VkDeviceMemory m;
   void *p;
};

static struct buf
make_buffer(VkDeviceSize size, VkBufferUsageFlags usage)
{
   struct buf r;
   VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage};
   CHECK(vkCreateBuffer(dev, &bi, NULL, &r.b));
   VkMemoryRequirements req;
   vkGetBufferMemoryRequirements(dev, r.b, &req);
   VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, req.size,
                              mem_type(req.memoryTypeBits, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT |
                                                              VK_MEMORY_PROPERTY_HOST_COHERENT_BIT)};
   CHECK(vkAllocateMemory(dev, &ai, NULL, &r.m));
   CHECK(vkBindBufferMemory(dev, r.b, r.m, 0));
   CHECK(vkMapMemory(dev, r.m, 0, size, 0, &r.p));
   return r;
}

static void
free_buffer(struct buf *b)
{
   vkDestroyBuffer(dev, b->b, NULL);
   vkFreeMemory(dev, b->m, NULL);
}

struct img {
   VkImage i;
   VkDeviceMemory m;
   VkDeviceSize size;
};

static struct img
make_image(VkFormat format, VkImageType type, VkExtent3D extent, uint32_t mips, uint32_t layers,
           VkImageUsageFlags usage, VkImageCreateFlags flags)
{
   struct img r;
   VkImageCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .flags = flags,
      .imageType = type,
      .format = format,
      .extent = extent,
      .mipLevels = mips,
      .arrayLayers = layers,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = usage,
      .initialLayout = VK_IMAGE_LAYOUT_UNDEFINED,
   };
   CHECK(vkCreateImage(dev, &ci, NULL, &r.i));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, r.i, &req);
   r.size = req.size;
   VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, req.size,
                              mem_type(req.memoryTypeBits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT)};
   CHECK(vkAllocateMemory(dev, &ai, NULL, &r.m));
   CHECK(vkBindImageMemory(dev, r.i, r.m, 0));
   return r;
}

static void
free_image(struct img *im)
{
   vkDestroyImage(dev, im->i, NULL);
   vkFreeMemory(dev, im->m, NULL);
}

static VkCommandBuffer
begin(void)
{
   VkCommandBufferAllocateInfo ai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                     VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &ai, &cb));
   VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, NULL,
                                  VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, NULL};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   return cb;
}

static void
submit(VkCommandBuffer cb)
{
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   vkFreeCommandBuffers(dev, pool, 1, &cb);
}

static void
image_barrier(VkCommandBuffer cb, VkImage img, VkImageLayout from, VkImageLayout to, VkPipelineStageFlags2 src,
              VkAccessFlags2 src_access, VkPipelineStageFlags2 dst, VkAccessFlags2 dst_access)
{
   VkImageMemoryBarrier2 b = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2,
      .srcStageMask = src,
      .srcAccessMask = src_access,
      .dstStageMask = dst,
      .dstAccessMask = dst_access,
      .oldLayout = from,
      .newLayout = to,
      .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .image = img,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, VK_REMAINING_MIP_LEVELS, 0, VK_REMAINING_ARRAY_LAYERS},
   };
   VkDependencyInfo di = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1,
                          .pImageMemoryBarriers = &b};
   vkCmdPipelineBarrier2(cb, &di);
}

/* bench with panvk_bcn_emulation=false: time the copy into a BC image
 * without the hidden plane or the decode (invalid use, a measurement only)
 */
static bool g_bench_raw_bc;

static void
init_device(const char *want)
{
   VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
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

   VkPhysicalDeviceFeatures feat;
   vkGetPhysicalDeviceFeatures(pdev, &feat);
   printf("device: %s, textureCompressionBC %u\n", props.deviceName, feat.textureCompressionBC);
   if (!feat.textureCompressionBC && !g_bench_raw_bc) {
      printf("FAIL: textureCompressionBC is off\n");
      exit(1);
   }

   VkQueueFamilyProperties qf[8];
   uint32_t nq = 8;
   vkGetPhysicalDeviceQueueFamilyProperties(pdev, &nq, qf);
   for (qfam = 0; qfam < nq && !(qf[qfam].queueFlags & VK_QUEUE_COMPUTE_BIT); qfam++)
      ;
   float prio = 1.0f;
   VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, NULL, 0, qfam, 1, &prio};
   const char *exts[] = {VK_KHR_PUSH_DESCRIPTOR_EXTENSION_NAME};
   VkPhysicalDeviceFeatures enable = {.textureCompressionBC = feat.textureCompressionBC};
   VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES,
                                           .synchronization2 = VK_TRUE};
   VkDeviceCreateInfo dci = {
      .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
      .pNext = &f13,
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

   VkSamplerCreateInfo sci = {
      .sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
      .magFilter = VK_FILTER_NEAREST,
      .minFilter = VK_FILTER_NEAREST,
      .mipmapMode = VK_SAMPLER_MIPMAP_MODE_NEAREST,
      .addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
      .addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
      .addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
      .maxLod = VK_LOD_CLAMP_NONE,
   };
   CHECK(vkCreateSampler(dev, &sci, NULL, &sampler));

   VkDescriptorSetLayoutBinding binds[2] = {
      {0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, VK_SHADER_STAGE_COMPUTE_BIT, &sampler},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo dslci = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                            VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, binds};
   CHECK(vkCreateDescriptorSetLayout(dev, &dslci, NULL, &dsl));
   VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 16};
   VkPipelineLayoutCreateInfo plci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
   CHECK(vkCreatePipelineLayout(dev, &plci, NULL, &pl));

   const uint32_t *code[2] = {bcn_upload_read_2d_spv, bcn_upload_read_3d_spv};
   const size_t size[2] = {sizeof(bcn_upload_read_2d_spv), sizeof(bcn_upload_read_3d_spv)};
   for (int d = 0; d < 2; d++) {
      VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, size[d], code[d]};
      VkShaderModule mod;
      CHECK(vkCreateShaderModule(dev, &mi, NULL, &mod));
      VkComputePipelineCreateInfo ci = {
         .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
         .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, mod,
                   "main", NULL},
         .layout = pl,
      };
      CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &read_pipe[d]));
      vkDestroyShaderModule(dev, mod, NULL);
   }
}

/* ---- the CPU model of an image's blocks -------------------------------- */

struct model {
   VkImageType type;
   VkExtent3D extent;
   uint32_t mips, layers, bb;
   uint8_t *blocks[MAX_MIPS]; /* [z or layer][by][bx][bb] */
};

static uint32_t
mip_dim(uint32_t v, uint32_t m)
{
   return v >> m ? v >> m : 1;
}

/* blocks across, down, and layers or slices of mip m */
static void
mip_blocks(const struct model *md, uint32_t m, uint32_t *bw, uint32_t *bh, uint32_t *bz)
{
   *bw = (mip_dim(md->extent.width, m) + 3) / 4;
   *bh = (mip_dim(md->extent.height, m) + 3) / 4;
   *bz = md->type == VK_IMAGE_TYPE_3D ? mip_dim(md->extent.depth, m) : md->layers;
}

static uint8_t *
model_block(const struct model *md, uint32_t m, uint32_t x, uint32_t y, uint32_t z)
{
   uint32_t bw, bh, bz;
   mip_blocks(md, m, &bw, &bh, &bz);
   return md->blocks[m] + (((size_t)z * bh + y) * bw + x) * md->bb;
}

static unsigned g_block_n; /* make_block's counter: steers every fourth block */

/* Writes new blocks for the region (in blocks) into the model and into the
 * buffer at p, rows row_blocks apart; returns the bytes used.
 */
static size_t
fill_region(struct model *md, enum kind k, uint32_t m, uint32_t x0, uint32_t y0, uint32_t z0, uint32_t w, uint32_t h,
            uint32_t d, uint32_t row_blocks, uint8_t *p)
{
   for (uint32_t z = 0; z < d; z++)
      for (uint32_t y = 0; y < h; y++)
         for (uint32_t x = 0; x < w; x++) {
            uint8_t *blk = model_block(md, m, x0 + x, y0 + y, z0 + z);
            make_block(k, g_block_n++, blk);
            memcpy(p + (((size_t)z * h + y) * row_blocks + x) * md->bb, blk, md->bb);
         }
   return (size_t)d * h * row_blocks * md->bb;
}

/* ---- checks ------------------------------------------------------------ */

static double
srgb_to_linear(unsigned v)
{
   double c = v / 255.0;
   return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
}

static double
linear_to_srgb(double l)
{
   return l <= 0.0031308 ? l * 12.92 : 1.055 * pow(l, 1 / 2.4) - 0.055;
}

/* The sampled value of one texel in the reference's encoding. */
static void
encode(enum kind k, const float *v, uint8_t *out)
{
   uint16_t *o16 = (uint16_t *)out;
   switch (k) {
   case BC4U:
   case BC5U:
      for (unsigned c = 0; c < channels(k); c++)
         o16[c] = (uint16_t)lrint(v[c] * 65535.0);
      break;
   case BC4S:
   case BC5S:
      for (unsigned c = 0; c < channels(k); c++)
         o16[c] = (uint16_t)(int16_t)lrint(v[c] * 32767.0);
      break;
   case BC6U:
   case BC6S:
      for (unsigned c = 0; c < 4; c++)
         o16[c] = _mesa_float_to_half(v[c]);
      break;
   default:
      for (unsigned c = 0; c < 4; c++)
         out[c] = (uint8_t)lrint(v[c] * 255.0);
      break;
   }
}

/* approx (lavapipe, whose S3TC and RGTC decoders work in 8 bits, truncate
 * and do not round like the spec): sampled texels may be off by two steps
 * of the 8-bit encoding (1/255, or 1/127 for SNORM); the blocks must still
 * be exact.
 */
static bool g_approx;
static bool g_lowmem;
static bool g_noread;

/* The expected texel t of a block: the reference, or in lowmem for BC1
 * the ASTC transcode's model (srgb: the sRGB view's, still encoded) and for
 * BC4/BC5 the spec's values rounded to R8/RG8 UNORM or SNORM, as sampled
 */
static void
expected(enum kind k, const uint8_t *b, int t, bool srgb, uint8_t *out)
{
   if (g_lowmem && (k == BC1_RGB || k == BC1_RGBA)) {
      uint8_t astc[16], model[16][4];
      struct lm_stats st = {0};
      lm_astc_srgb = srgb;
      lm_bc1_to_astc(b, k == BC1_RGBA, astc, model, &st);
      lm_astc_srgb = 0;
      memcpy(out, model[t], 4);
      return;
   }
   if (g_lowmem && (k == BC4U || k == BC4S || k == BC5U || k == BC5S)) {
      bool s = k == BC4S || k == BC5S;
      float v[4] = {0};
      for (unsigned c = 0; c < channels(k); c++) {
         double r = ref_rgtc(b + 8 * c, t, s);
         v[c] = s ? round_away(r * 127) / 127.0 : round_half_up(r * 255) / 255.0;
      }
      encode(k, v, out);
      return;
   }
   reference(k, b, t, out);
}

enum check { CHECK_VIEW, CHECK_BLOCKS, CHECK_BLIT, CHECKS };
static const char *check_name[CHECKS] = {"view", "blocks", "blit"};

struct tally {
   unsigned checked, wrong[CHECKS];
   double max_err;      /* sampled/blitted texels, as numbers */
   double max_srgb_err;
};

/* A reference-encoded texel as numbers. */
static void
decode_texel(enum kind k, const uint8_t *in, double *v)
{
   const uint16_t *i16 = (const uint16_t *)in;
   for (unsigned c = 0; c < 4; c++) {
      switch (k) {
      case BC4U:
      case BC5U:
         v[c] = c < channels(k) ? i16[c] / 65535.0 : 0;
         break;
      case BC4S:
      case BC5S:
         v[c] = c < channels(k) ? fmax((int16_t)i16[c] / 32767.0, -1.0) : 0;
         break;
      case BC6U:
      case BC6S:
         v[c] = _mesa_half_to_float(i16[c]);
         break;
      default:
         v[c] = in[c] / 255.0;
         break;
      }
   }
}

static double
texel_err(enum kind k, const uint8_t *got, const uint8_t *want)
{
   double g[4], w[4], err = 0;
   decode_texel(k, got, g);
   decode_texel(k, want, w);
   for (unsigned c = 0; c < 4; c++) {
      /* BC6H: relative to the value, as halfs are */
      double scale = (k == BC6U || k == BC6S) ? fmax(fabs(w[c]), 1.0) : 1.0;
      err = fmax(err, fabs(g[c] - w[c]) / scale);
   }
   return err;
}

static void
report(struct tally *t, enum check what, enum kind k, uint32_t m, uint32_t z, uint32_t x, uint32_t y,
       const uint8_t *got, const uint8_t *want, unsigned n)
{
   if (what != CHECK_BLOCKS) {
      double err = texel_err(k, got, want);
      t->max_err = fmax(t->max_err, err);
      const double step = (k == BC4S || k == BC5S) ? 1.0 / 127 : 1.0 / 255;
      if (g_approx && err <= 2.01 * step)
         return;
   }
   t->wrong[what]++;
   if (t->wrong[what] > 3)
      return;
   printf("    %s: mip %u z %u (%u,%u): got", check_name[what], m, z, x, y);
   for (unsigned i = 0; i < n; i++)
      printf(" %02x", got[i]);
   printf(", want");
   for (unsigned i = 0; i < n; i++)
      printf(" %02x", want[i]);
   printf("\n");
}

/* Compares the vec4s read from every level (bcn_upload_read.comp) with the
 * reference; srgb: the view was the sRGB one, compare in linear with a
 * tolerance.
 */
static void
check_texels(const struct model *md, enum kind k, const float *texels, bool srgb, struct tally *t)
{
   size_t base = 0;
   for (uint32_t m = 0; m < md->mips; m++) {
      uint32_t w = mip_dim(md->extent.width, m), h = mip_dim(md->extent.height, m), bw, bh, bz;
      mip_blocks(md, m, &bw, &bh, &bz);
      for (uint32_t z = 0; z < bz; z++)
         for (uint32_t y = 0; y < h; y++)
            for (uint32_t x = 0; x < w; x++) {
               const float *v = texels + 4 * (base + ((size_t)z * h + y) * w + x);
               uint8_t want[8], got[8];
               expected(k, model_block(md, m, x / 4, y / 4, z), (y % 4) * 4 + x % 4, srgb, want);
               t->checked++;
               if (srgb) {
                  /* exact: in linear, as sampled; approx: in sRGB steps */
                  double err = fabs(v[3] - want[3] / 255.0);
                  for (int c = 0; c < 3; c++)
                     err = fmax(err, g_approx ? fabs(linear_to_srgb(v[c]) - want[c] / 255.0)
                                              : fabs(v[c] - srgb_to_linear(want[c])));
                  t->max_srgb_err = fmax(t->max_srgb_err, err);
                  /* approx: lavapipe's sRGB S3TC was measured up to 2.3
                   * 8-bit steps off (0.0091), so allow 3
                   */
                  if (err > (g_approx ? 3.0 / 255 : 2e-3)) {
                     encode(k, v, got);
                     t->wrong[CHECK_VIEW]++;
                     printf("    srgb view: mip %u z %u (%u,%u): error %.3g\n", m, z, x, y, err);
                  }
                  continue;
               }
               encode(k, v, got);
               unsigned n = texel_bytes(k);
               if (memcmp(got, want, n))
                  report(t, CHECK_VIEW, k, m, z, x, y, got, want, n);
            }
      base += (size_t)w * h * bz;
   }
}

/* ---- one image --------------------------------------------------------- */

static size_t
texel_count(const struct model *md)
{
   size_t n = 0;
   for (uint32_t m = 0; m < md->mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(md, m, &bw, &bh, &bz);
      n += (size_t)mip_dim(md->extent.width, m) * mip_dim(md->extent.height, m) * bz;
   }
   return n;
}

/* Reads every level of im through a view in view_format into out. */
static void
read_view(const struct model *md, VkImage img, VkFormat view_format, struct buf *out)
{
   const bool is3d = md->type == VK_IMAGE_TYPE_3D;
   VkImageViewCreateInfo vi = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      .image = img,
      .viewType = is3d ? VK_IMAGE_VIEW_TYPE_3D : VK_IMAGE_VIEW_TYPE_2D_ARRAY,
      .format = view_format,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, md->mips, 0, md->layers},
   };
   VkImageView view;
   CHECK(vkCreateImageView(dev, &vi, NULL, &view));

   VkCommandBuffer cb = begin();
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, read_pipe[is3d]);
   VkDescriptorImageInfo ii = {sampler, view, VK_IMAGE_LAYOUT_GENERAL};
   VkDescriptorBufferInfo bi = {out->b, 0, VK_WHOLE_SIZE};
   VkWriteDescriptorSet w[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, .pImageInfo = &ii},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &bi},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, w);
   int32_t base = 0;
   for (uint32_t m = 0; m < md->mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(md, m, &bw, &bh, &bz);
      int32_t regs[4] = {(int32_t)m, (int32_t)mip_dim(md->extent.width, m), (int32_t)mip_dim(md->extent.height, m),
                         base};
      vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(regs), regs);
      vkCmdDispatch(cb, (regs[1] + 7) / 8, (regs[2] + 7) / 8, bz);
      base += regs[1] * regs[2] * bz;
   }
   VkMemoryBarrier2 mb = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2,
                          .srcStageMask = VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT,
                          .srcAccessMask = VK_ACCESS_2_SHADER_STORAGE_WRITE_BIT,
                          .dstStageMask = VK_PIPELINE_STAGE_2_HOST_BIT,
                          .dstAccessMask = VK_ACCESS_2_HOST_READ_BIT};
   VkDependencyInfo di = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
                          .pMemoryBarriers = &mb};
   vkCmdPipelineBarrier2(cb, &di);
   submit(cb);
   vkDestroyImageView(dev, view, NULL);
}

/* Steps 1-4 of the comment at the top on one image; returns wrong texels. */
static unsigned
test_image(const struct fmt *f, VkImageType type)
{
   const bool is3d = type == VK_IMAGE_TYPE_3D;
   const enum kind k = f->kind;
   const uint32_t bb = bcn_ref_block_bytes(k);
   const VkFormat block_uint = bb == 16 ? VK_FORMAT_R32G32B32A32_UINT : VK_FORMAT_R32G32_UINT;
   struct model md = {
      .type = type,
      .extent = is3d ? (VkExtent3D){29, 21, 5} : (VkExtent3D){61, 45, 1},
      .mips = is3d ? 5 : 6,
      .layers = is3d ? 1 : 3,
      .bb = bb,
   };
   const uint32_t zlast = is3d ? 4 : 2; /* the last layer or slice of mip 0 */

   for (uint32_t m = 0; m < md.mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      md.blocks[m] = calloc((size_t)bw * bh * bz, bb);
   }

   const VkImageUsageFlags usage =
      VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
   struct img a = make_image(f->format, type, md.extent, md.mips, md.layers,
                             g_noread ? usage & ~VK_IMAGE_USAGE_TRANSFER_SRC_BIT : usage,
                             f->unorm ? VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT : 0);
   /* step 3's source, and step 4's: one uint texel per block of mip 2 */
   struct img b = make_image(f->format, type, (VkExtent3D){16, 16, 1}, 1, 1, usage, 0);
   uint32_t c_w, c_h, c_z;
   mip_blocks(&md, 2, &c_w, &c_h, &c_z);
   struct img c = make_image(block_uint, type, (VkExtent3D){c_w, c_h, 1}, 1, 1,
                             VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0);

   size_t raw_size = 0;
   for (uint32_t m = 0; m < md.mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      raw_size += (size_t)bw * bh * bz * bb;
   }
   struct buf up = make_buffer(4 * raw_size + 4096, VK_BUFFER_USAGE_TRANSFER_SRC_BIT);
   uint8_t *p = up.p;
   size_t off = 0;

   VkCommandBuffer cb = begin();
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                 VK_PIPELINE_STAGE_2_NONE, 0, VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
   image_barrier(cb, b.i, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                 VK_PIPELINE_STAGE_2_NONE, 0, VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
   image_barrier(cb, c.i, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                 VK_PIPELINE_STAGE_2_NONE, 0, VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);

   /* 1. every level, one copy command */
   VkBufferImageCopy regions[MAX_MIPS];
   for (uint32_t m = 0; m < md.mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      regions[m] = (VkBufferImageCopy){
         .bufferOffset = off,
         .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, m, 0, md.layers},
         .imageExtent = {mip_dim(md.extent.width, m), mip_dim(md.extent.height, m), is3d ? bz : 1},
      };
      off += fill_region(&md, k, m, 0, 0, 0, bw, bh, bz, bw, p + off);
   }
   vkCmdCopyBufferToImage(cb, up.b, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, md.mips, regions);

   /* The application's barrier between two writes of the same image. */
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                 VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_WRITE_BIT);

   /* 2. partial updates, one copy command with two regions */
   {
      uint32_t bw0, bh0, bz0;
      mip_blocks(&md, 0, &bw0, &bh0, &bz0);
      const uint32_t rw = bw0 - 2, rh = 3, row = rw + 3; /* blocks; row longer than the region */
      off = (off + 15) & ~(size_t)15;
      VkBufferImageCopy pr[2] = {{
         .bufferOffset = off,
         .bufferRowLength = row * 4,
         .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, is3d ? 0 : 1, 1},
         .imageOffset = {8, 4, is3d ? 2 : 0},
         .imageExtent = {md.extent.width - 8, rh * 4, 1},
      }};
      off += fill_region(&md, k, 0, 2, 1, is3d ? 2 : 1, rw, rh, 1, row, p + off);
      off = (off + 15) & ~(size_t)15;
      pr[1] = (VkBufferImageCopy){
         .bufferOffset = off,
         .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 1, 0, is3d ? 1 : 2},
         .imageOffset = {4, 4, 0},
         .imageExtent = {8, 8, is3d ? 2 : 1},
      };
      off += fill_region(&md, k, 1, 1, 1, 0, 2, 2, 2, 2, p + off);
      vkCmdCopyBufferToImage(cb, up.b, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 2, pr);
   }

   /* 3. BC to BC: b (fresh blocks) into mip 0 at (12,4), last layer/slice */
   struct model mb = {.type = type, .extent = {16, 16, 1}, .mips = 1, .layers = 1, .bb = bb};
   mb.blocks[0] = calloc(16, bb);
   {
      off = (off + 15) & ~(size_t)15;
      VkBufferImageCopy r = {.bufferOffset = off,
                             .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
                             .imageExtent = {16, 16, 1}};
      off += fill_region(&mb, k, 0, 0, 0, 0, 4, 4, 1, 4, p + off);
      vkCmdCopyBufferToImage(cb, up.b, b.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   }
   /* 4's source: c holds fresh blocks as uint texels */
   {
      off = (off + 15) & ~(size_t)15;
      VkBufferImageCopy r = {.bufferOffset = off,
                             .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
                             .imageExtent = {c_w, c_h, 1}};
      off += fill_region(&md, k, 2, 0, 0, 0, c_w, c_h, 1, c_w, p + off);
      vkCmdCopyBufferToImage(cb, up.b, c.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   }
   image_barrier(cb, b.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                 VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_READ_BIT);
   image_barrier(cb, c.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                 VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_READ_BIT);
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                 VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_WRITE_BIT);
   {
      VkImageCopy r = {
         .srcSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
         .dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, is3d ? 0 : zlast, 1},
         .dstOffset = {12, 4, is3d ? (int32_t)zlast : 0},
         .extent = {16, 16, 1},
      };
      vkCmdCopyImage(cb, b.i, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
      for (uint32_t y = 0; y < 4; y++)
         for (uint32_t x = 0; x < 4; x++)
            memcpy(model_block(&md, 0, 3 + x, 1 + y, zlast), model_block(&mb, 0, x, y, 0), bb);
   }
   /* 4. uncompressed (one texel per block) to BC, the whole of mip 2 z 0 */
   {
      VkImageCopy r = {
         .srcSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
         .dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 2, 0, 1},
         .extent = {c_w, c_h, 1},
      };
      vkCmdCopyImage(cb, c.i, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   }

   /* The application's barrier before it reads the image. */
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_GENERAL, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT | VK_PIPELINE_STAGE_2_COPY_BIT |
                    VK_PIPELINE_STAGE_2_BLIT_BIT,
                 VK_ACCESS_2_SHADER_SAMPLED_READ_BIT | VK_ACCESS_2_TRANSFER_READ_BIT);
   submit(cb);

   struct tally t = {0};
   const size_t ntexels = texel_count(&md);
   struct buf texels = make_buffer(ntexels * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);

   /* sampled, exact (sRGB formats through the UNORM alias) */
   memset(texels.p, 0xcd, ntexels * 16);
   read_view(&md, a.i, f->unorm ? f->unorm : f->format, &texels);
   check_texels(&md, k, texels.p, false, &t);
   if (f->unorm) {
      memset(texels.p, 0xcd, ntexels * 16);
      read_view(&md, a.i, f->format, &texels);
      check_texels(&md, k, texels.p, true, &t);
   }
   free_buffer(&texels);

   bool blitted = false;
   if (g_noread)
      goto done;

   /* the blocks, copied out */
   struct buf down = make_buffer(raw_size, VK_BUFFER_USAGE_TRANSFER_DST_BIT);
   memset(down.p, 0xcd, raw_size);
   cb = begin();
   off = 0;
   for (uint32_t m = 0; m < md.mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      regions[m] = (VkBufferImageCopy){
         .bufferOffset = off,
         .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, m, 0, md.layers},
         .imageExtent = {mip_dim(md.extent.width, m), mip_dim(md.extent.height, m), is3d ? bz : 1},
      };
      off += (size_t)bw * bh * bz * bb;
   }
   vkCmdCopyImageToBuffer(cb, a.i, VK_IMAGE_LAYOUT_GENERAL, down.b, md.mips, regions);
   submit(cb);
   off = 0;
   for (uint32_t m = 0; m < md.mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      for (uint32_t z = 0; z < bz; z++)
         for (uint32_t y = 0; y < bh; y++)
            for (uint32_t x = 0; x < bw; x++, off += bb) {
               t.checked++;
               if (memcmp((uint8_t *)down.p + off, model_block(&md, m, x, y, z), bb))
                  report(&t, CHECK_BLOCKS, k, m, z, x * 4, y * 4, (uint8_t *)down.p + off,
                         model_block(&md, m, x, y, z), 8);
            }
   }
   free_buffer(&down);

   /* blit of mip 1, layer 0 into the emulation format */
   if (!is3d && f->emu) {
      VkFormatProperties fp;
      vkGetPhysicalDeviceFormatProperties(pdev, f->emu, &fp);
      if (fp.optimalTilingFeatures & VK_FORMAT_FEATURE_BLIT_DST_BIT) {
         const uint32_t w = mip_dim(md.extent.width, 1), h = mip_dim(md.extent.height, 1);
         const unsigned tb = texel_bytes(k);
         struct img d = make_image(f->emu, VK_IMAGE_TYPE_2D, (VkExtent3D){w, h, 1}, 1, 1,
                                   VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0);
         struct buf out = make_buffer((size_t)w * h * tb, VK_BUFFER_USAGE_TRANSFER_DST_BIT);
         cb = begin();
         image_barrier(cb, d.i, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                       VK_PIPELINE_STAGE_2_NONE, 0, VK_PIPELINE_STAGE_2_BLIT_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
         VkImageBlit r = {
            .srcSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 1, 0, 1},
            .srcOffsets = {{0, 0, 0}, {(int32_t)w, (int32_t)h, 1}},
            .dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
            .dstOffsets = {{0, 0, 0}, {(int32_t)w, (int32_t)h, 1}},
         };
         vkCmdBlitImage(cb, a.i, VK_IMAGE_LAYOUT_GENERAL, d.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r,
                        VK_FILTER_NEAREST);
         image_barrier(cb, d.i, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                       VK_PIPELINE_STAGE_2_BLIT_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
                       VK_ACCESS_2_TRANSFER_READ_BIT);
         VkBufferImageCopy cr = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}};
         vkCmdCopyImageToBuffer(cb, d.i, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, out.b, 1, &cr);
         submit(cb);
         for (uint32_t y = 0; y < h; y++)
            for (uint32_t x = 0; x < w; x++) {
               uint8_t want[8];
               const uint8_t *got = (uint8_t *)out.p + ((size_t)y * w + x) * tb;
               expected(k, model_block(&md, 1, x / 4, y / 4, 0), (y % 4) * 4 + x % 4, false, want);
               t.checked++;
               if (memcmp(got, want, tb))
                  report(&t, CHECK_BLIT, k, 1, 0, x, y, got, want, tb);
            }
         free_buffer(&out);
         free_image(&d);
         blitted = true;
      }
   }

done:;
   const unsigned wrong = t.wrong[CHECK_VIEW] + t.wrong[CHECK_BLOCKS] + t.wrong[CHECK_BLIT];
   printf("  %-14s %s: %6u checked, wrong: view %u, blocks %u, ", f->name, is3d ? "3D      " : "2D array",
          t.checked, t.wrong[CHECK_VIEW], t.wrong[CHECK_BLOCKS]);
   if (blitted)
      printf("blit %u", t.wrong[CHECK_BLIT]);
   else
      printf("blit -");
   printf("; max error %.2g", t.max_err);
   if (f->unorm)
      printf(", srgb view max error %.2g", t.max_srgb_err);
   printf(", memory %zu B = %.2fx the blocks\n", (size_t)a.size, (double)a.size / raw_size);

   free_buffer(&up);
   free_image(&a);
   free_image(&b);
   free_image(&c);
   free(mb.blocks[0]);
   for (uint32_t m = 0; m < md.mips; m++)
      free(md.blocks[m]);
   return wrong;
}

/* ---- bench ------------------------------------------------------------- */

#define BENCH_SIZE 2048
#define BENCH_MIPS 12

/* The uint image of the blocks has 2 levels fewer (512x512 down to 1x1),
 * so it is the same bytes but for the last two 1-block levels.
 */
#define BENCH_RAW_MIPS (BENCH_MIPS - 2)
/* uploads per command buffer, into different images: the GPU stays busy,
 * as when a game loads its textures, and no barrier is needed between them
 */
#define BENCH_IMAGES 8

/* ms per image of BENCH_IMAGES uploads in one command buffer, best of 5 */
static double
time_copies(const VkImage *imgs, VkBuffer src, bool bc, uint32_t bb, VkQueryPool qp)
{
   VkBufferImageCopy r[BENCH_MIPS];
   size_t off = 0;
   for (uint32_t m = 0; m < BENCH_MIPS; m++) {
      uint32_t dim = BENCH_SIZE >> m, blocks = (dim + 3) / 4;
      /* bc: texels of the BC image; else one uint texel per block */
      r[m] = (VkBufferImageCopy){
         .bufferOffset = off,
         .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, m, 0, 1},
         .imageExtent = bc ? (VkExtent3D){dim, dim, 1} : (VkExtent3D){blocks, blocks, 1},
      };
      off += (size_t)blocks * blocks * bb;
   }
   /* BENCH_LEVELS=<n>: only the first n levels of the BC images */
   const uint32_t levels = getenv("BENCH_LEVELS") ? atoi(getenv("BENCH_LEVELS")) : BENCH_MIPS;
   double best = 1e9;
   for (int rep = 0; rep < 5; rep++) {
      VkCommandBuffer cb = begin();
      vkCmdResetQueryPool(cb, qp, 0, 2);
      vkCmdWriteTimestamp2(cb, VK_PIPELINE_STAGE_2_BOTTOM_OF_PIPE_BIT, qp, 0);
      for (int i = 0; i < BENCH_IMAGES; i++)
         vkCmdCopyBufferToImage(cb, src, imgs[i], VK_IMAGE_LAYOUT_GENERAL, bc ? levels : BENCH_RAW_MIPS, r);
      vkCmdWriteTimestamp2(cb, VK_PIPELINE_STAGE_2_BOTTOM_OF_PIPE_BIT, qp, 1);
      submit(cb);
      uint64_t ts[2];
      CHECK(vkGetQueryPoolResults(dev, qp, 0, 2, sizeof(ts), ts, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
      double ms = (ts[1] - ts[0]) * props.limits.timestampPeriod / 1e6 / BENCH_IMAGES;
      best = ms < best ? ms : best;
   }
   return best;
}

static void
bench(void)
{
   VkQueryPoolCreateInfo qi = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
                               .queryType = VK_QUERY_TYPE_TIMESTAMP, .queryCount = 2};
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &qi, NULL, &qp));
   /* BC1_RGB_UNORM, BC3_UNORM, BC4_UNORM, BC5_UNORM, BC6H_UFLOAT, BC7_UNORM */
   const struct fmt *which[] = {&fmts[0], &fmts[6], &fmts[8], &fmts[10], &fmts[12], &fmts[14]};
   printf("bench: vkCmdCopyBufferToImage of a %dx%d mip chain, %d images per command buffer, ms per image, "
          "best of 5\n",
          BENCH_SIZE, BENCH_SIZE, BENCH_IMAGES);
   for (unsigned i = 0; i < sizeof(which) / sizeof(which[0]); i++) {
      const struct fmt *f = which[i];
      const uint32_t bb = bcn_ref_block_bytes(f->kind);
      const VkFormat block_uint = bb == 16 ? VK_FORMAT_R32G32B32A32_UINT : VK_FORMAT_R32G32_UINT;
      size_t bytes = 0;
      for (uint32_t m = 0; m < BENCH_MIPS; m++) {
         uint32_t blocks = ((BENCH_SIZE >> m) + 3) / 4;
         bytes += (size_t)blocks * blocks * bb;
      }
      struct buf src = make_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_SRC_BIT);
      g_block_n = 0;
      for (size_t o = 0; o < bytes; o += bb)
         make_block(f->kind, g_block_n++, (uint8_t *)src.p + o);
      /* BENCH_DDS=<file.dds>: BC1 or BC3 blocks of a real texture, repeated */
      FILE *dds = getenv("BENCH_DDS") ? fopen(getenv("BENCH_DDS"), "rb") : NULL;
      if (dds) {
         uint8_t hd[128];
         size_t got = 0, n;
         if (fread(hd, 1, 128, dds) == 128 && !memcmp(hd + 84, bb == 8 ? "DXT1" : "DXT5", 4) &&
             (f->kind == BC1_RGB || f->kind == BC3)) {
            while (got < bytes && (n = fread((uint8_t *)src.p + got, 1, bytes - got, dds)) > 0)
               got += n;
            const size_t have = got / bb * bb;
            for (size_t o = have; have && o < bytes; o += bb)
               memcpy((uint8_t *)src.p + o, (uint8_t *)src.p + (o - have), bb);
         }
         fclose(dds);
      }
      const VkImageUsageFlags usage =
         VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
      struct img bc[BENCH_IMAGES], raw[BENCH_IMAGES];
      VkImage bci[BENCH_IMAGES], rawi[BENCH_IMAGES];
      VkCommandBuffer cb = begin();
      for (int n = 0; n < BENCH_IMAGES; n++) {
         bc[n] = make_image(f->format, VK_IMAGE_TYPE_2D, (VkExtent3D){BENCH_SIZE, BENCH_SIZE, 1}, BENCH_MIPS, 1,
                            g_noread ? usage & ~VK_IMAGE_USAGE_TRANSFER_SRC_BIT : usage, 0);
         raw[n] = make_image(block_uint, VK_IMAGE_TYPE_2D, (VkExtent3D){BENCH_SIZE / 4, BENCH_SIZE / 4, 1},
                             BENCH_RAW_MIPS, 1, usage, 0);
         bci[n] = bc[n].i;
         rawi[n] = raw[n].i;
         image_barrier(cb, bci[n], VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, VK_PIPELINE_STAGE_2_NONE, 0,
                       VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
         image_barrier(cb, rawi[n], VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, VK_PIPELINE_STAGE_2_NONE, 0,
                       VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
      }
      submit(cb);
      /* the CPU time to record the first upload: it makes the pipelines */
      {
         VkBufferImageCopy one = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
                                  .imageExtent = {BENCH_SIZE, BENCH_SIZE, 1}};
         struct timespec c0, c1;
         VkCommandBuffer first = begin();
         clock_gettime(CLOCK_MONOTONIC, &c0);
         vkCmdCopyBufferToImage(first, src.b, bci[0], VK_IMAGE_LAYOUT_GENERAL, 1, &one);
         clock_gettime(CLOCK_MONOTONIC, &c1);
         submit(first);
         printf("  %-14s first copy recorded in %.1f ms\n", f->name,
                (c1.tv_sec - c0.tv_sec) * 1e3 + (c1.tv_nsec - c0.tv_nsec) / 1e6);
      }
      /* warm up: the GPU clock rises */
      time_copies(bci, src.b, true, bb, qp);
      double t_bc = time_copies(bci, src.b, true, bb, qp);
      double t_raw = time_copies(rawi, src.b, false, bb, qp);
      printf("  %-14s copy into BC image %.3f, copy of the blocks alone %.3f, difference %.3f; memory %zu B "
             "(blocks %zu B, %.2fx)\n",
             f->name, t_bc, t_raw, t_bc - t_raw, (size_t)bc[0].size, bytes, (double)bc[0].size / bytes);
      for (int n = 0; n < BENCH_IMAGES; n++) {
         free_image(&bc[n]);
         free_image(&raw[n]);
      }
      free_buffer(&src);
   }
   vkDestroyQueryPool(dev, qp, NULL);
}

/* ---- quality ------------------------------------------------------------ */

struct quality {
   double se, n, worst_psnr, max;
   double over2, over8, texels;
   char worst[256];
   unsigned images;
};

static double
psnr(double se, double n)
{
   return se > 0 ? 10 * log10(n / se) : 99.0;
}

/* QUALITY_PIECES: every level in pieces of 33x35 blocks in one command, so
 * that their edges cut whatever a fixed-rate format compresses together: a
 * piece that damages its neighbour shows in the PSNR.
 */
static void
upload_pieces(VkCommandBuffer cb, const struct model *md, VkBuffer src, VkImage dst, const VkBufferImageCopy *levels)
{
   VkBufferImageCopy *r = NULL;
   uint32_t n = 0;

   for (uint32_t m = 0; m < md->mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(md, m, &bw, &bh, &bz);
      for (uint32_t y = 0; y < bh; y += 35) {
         for (uint32_t x = 0; x < bw; x += 33) {
            const VkExtent3D full = levels[m].imageExtent;
            r = realloc(r, (n + 1) * sizeof(*r));
            r[n] = levels[m];
            r[n].bufferOffset += (VkDeviceSize)(y * bw + x) * md->bb;
            r[n].bufferRowLength = bw * 4;
            r[n].bufferImageHeight = bh * 4;
            r[n].imageOffset = (VkOffset3D){x * 4, y * 4, 0};
            r[n].imageExtent = (VkExtent3D){full.width - x * 4 < 132 ? full.width - x * 4 : 132,
                                            full.height - y * 4 < 140 ? full.height - y * 4 : 140, 1};
            n++;
         }
      }
   }
   vkCmdCopyBufferToImage(cb, src, dst, VK_IMAGE_LAYOUT_GENERAL, n, r);
   free(r);
}

/* Uploads the blocks (all mips, tightly packed), samples every texel and
 * adds the differences from the exact decode to q.
 */
static void
quality_image(const struct fmt *f, uint32_t w, uint32_t h, uint32_t mips, const uint8_t *blocks, const char *name,
              struct quality *q)
{
   const enum kind k = f->kind;
   const uint32_t bb = bcn_ref_block_bytes(k);
   struct model md = {.type = VK_IMAGE_TYPE_2D, .extent = {w, h, 1}, .mips = mips, .layers = 1, .bb = bb};
   VkBufferImageCopy regions[MAX_MIPS + 4];
   size_t off = 0;
   for (uint32_t m = 0; m < mips; m++) {
      uint32_t bw, bh, bz;
      mip_blocks(&md, m, &bw, &bh, &bz);
      md.blocks[m] = (uint8_t *)blocks + off;
      regions[m] = (VkBufferImageCopy){.bufferOffset = off,
                                       .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, m, 0, 1},
                                       .imageExtent = {mip_dim(w, m), mip_dim(h, m), 1}};
      off += (size_t)bw * bh * bb;
   }
   struct buf up = make_buffer(off, VK_BUFFER_USAGE_TRANSFER_SRC_BIT);
   memcpy(up.p, blocks, off);
   struct img a = make_image(f->format, VK_IMAGE_TYPE_2D, md.extent, mips, 1,
                             VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT |
                                VK_IMAGE_USAGE_SAMPLED_BIT, 0);
   VkCommandBuffer cb = begin();
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, VK_PIPELINE_STAGE_2_NONE, 0,
                 VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT);
   if (getenv("QUALITY_PIECES"))
      upload_pieces(cb, &md, up.b, a.i, regions);
   else
      vkCmdCopyBufferToImage(cb, up.b, a.i, VK_IMAGE_LAYOUT_GENERAL, mips, regions);
   image_barrier(cb, a.i, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL, VK_PIPELINE_STAGE_2_COPY_BIT,
                 VK_ACCESS_2_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT,
                 VK_ACCESS_2_SHADER_SAMPLED_READ_BIT);
   submit(cb);
   const size_t ntexels = texel_count(&md);
   struct buf texels = make_buffer(ntexels * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
   read_view(&md, a.i, f->format, &texels);

   const float *v = texels.p;
   const bool hdr = k == BC6U || k == BC6S;
   const unsigned nc = hdr || k == BC1_RGB ? 3 : channels(k);
   double se = 0;
   for (uint32_t m = 0; m < mips; m++) {
      for (uint32_t y = 0; y < mip_dim(h, m); y++) {
         for (uint32_t x = 0; x < mip_dim(w, m); x++, v += 4) {
            uint8_t want[8];
            double d[4], err = 0, peak = 1e-3;
            reference(k, model_block(&md, m, x / 4, y / 4, 0), (y % 4) * 4 + x % 4, want);
            decode_texel(k, want, d);
            for (unsigned c = 0; c < nc; c++)
               peak = fmax(peak, d[c]);
            for (unsigned c = 0; c < nc; c++) {
               double e = hdr ? v[c] / (1.0 + v[c]) - d[c] / (1.0 + d[c]) : v[c] - d[c];
               se += e * e;
               err = fmax(err, hdr ? fabs(v[c] - d[c]) / peak : fabs(e));
            }
            q->max = fmax(q->max, err);
            q->over2 += err > 2.5 / 255;
            q->over8 += err > 8.5 / 255;
         }
      }
   }
   q->se += se;
   q->n += (double)ntexels * nc;
   q->texels += ntexels;
   double p = psnr(se, (double)ntexels * nc);
   if (!q->images++ || p < q->worst_psnr) {
      q->worst_psnr = p;
      snprintf(q->worst, sizeof(q->worst), "%s", name);
   }
   free_buffer(&texels);
   free_buffer(&up);
   free_image(&a);
}

static int
quality(int n, char **files)
{
   struct quality q[sizeof(fmts) / sizeof(fmts[0])] = {0};
   struct lm_stats blocks = {0};

   for (int i = 0; i < n; i++) {
      FILE *f = fopen(files[i], "rb");
      uint8_t hd[128];
      const char *name = strrchr(files[i], '/') ? strrchr(files[i], '/') + 1 : files[i];
      if (!f || fread(hd, 1, 128, f) != 128 || (memcmp(hd + 84, "DXT1", 4) && memcmp(hd + 84, "DXT5", 4))) {
         if (f)
            fclose(f);
         continue;
      }
      const bool bc3 = !memcmp(hd + 84, "DXT5", 4);
      const uint32_t h = *(uint32_t *)(hd + 12), w = *(uint32_t *)(hd + 16);
      uint32_t mips = *(uint32_t *)(hd + 28);
      mips = mips ? mips : 1;
      mips = mips > MAX_MIPS ? MAX_MIPS : mips;
      const uint32_t bb = bc3 ? 16 : 8;
      size_t nb = 0;
      for (uint32_t m = 0; m < mips; m++)
         nb += (size_t)((mip_dim(w, m) + 3) / 4) * ((mip_dim(h, m) + 3) / 4);
      uint8_t *b = malloc(nb * bb), *b16 = malloc(nb * 16), *b4 = malloc(nb * 8);
      if (fread(b, bb, nb, f) != nb) {
         printf("%s: short\n", name);
         fclose(f);
         continue;
      }
      fclose(f);
      for (size_t j = 0; !bc3 && j < nb; j++) {
         uint8_t astc[16], model[16][4];
         lm_bc1_to_astc(b + 8 * j, true, astc, model, &blocks);
      }
      /* BC1: as BC1_RGBA, whose transparent texels count too */
      quality_image(&fmts[bc3 ? 6 : 2], w, h, mips, b, name, &q[bc3 ? 6 : 2]);

      if (bc3) {
         for (size_t j = 0; j < nb; j++)
            memcpy(b4 + 8 * j, b + 16 * j, 8);
         quality_image(&fmts[8], w, h, mips, b4, name, &q[8]);
      }
      const bool norm = strstr(name, "_norm") != NULL;
      /* the encoders are slow: the others from the first few files */
      const bool bptc = i % 8 == 0;
      if (norm || bptc) {
         uint8_t *b7 = malloc(nb * 16), *b6 = malloc(nb * 16);
         for (size_t j = 0; j < nb; j++) {
            uint8_t px[64];
            float hdr[64];
            for (int t = 0; t < 16; t++) {
               reference(bc3 ? BC3 : BC1_RGBA, b + bb * j, t, px + 4 * t);
               for (int c = 0; c < 4; c++)
                  hdr[4 * t + c] = powf(px[4 * t + c] / 255.0f, 2.2f) * 8.0f;
            }
            if (norm)
               util_format_rgtc2_unorm_pack_rgba_8unorm(b16 + 16 * j, 16, px, 16, 4, 4);
            if (bptc) {
               util_format_bptc_rgba_unorm_pack_rgba_8unorm(b7 + 16 * j, 16, px, 16, 4, 4);
               util_format_bptc_rgb_ufloat_pack_rgba_float(b6 + 16 * j, 16, hdr, 64, 4, 4);
            }
         }
         if (norm)
            quality_image(&fmts[10], w, h, mips, b16, name, &q[10]);
         if (bptc) {
            quality_image(&fmts[12], w, h, mips, b6, name, &q[12]);
            quality_image(&fmts[14], w, h, mips, b7, name, &q[14]);
         }
         free(b7);
         free(b6);
      }
      free(b);
      free(b16);
      free(b4);
   }
   const double nblocks = blocks.four + blocks.three + blocks.black_all + blocks.black_cem4 + blocks.black_2p;
   if (nblocks)
      printf("BC1 blocks: %.0f; four colours %.3f %%, three %.3f %%, all black %.3f %%, black in a pattern %.3f %%, "
             "black in no pattern (lossy) %.3f %%\n", nblocks, 100 * blocks.four / nblocks,
             100 * blocks.three / nblocks, 100 * blocks.black_all / nblocks, 100 * blocks.black_cem4 / nblocks,
             100 * blocks.black_2p / nblocks);
   for (unsigned i = 0; i < sizeof(fmts) / sizeof(fmts[0]); i++) {
      if (!q[i].images)
         continue;
      printf("quality %-14s %3u images: PSNR %.2f dB, worst %.2f dB (%s), max error %.1f/255, texels > 2/255 off "
             "%.4f %%, > 8/255 off %.4f %%\n",
             fmts[i].name, q[i].images, psnr(q[i].se, q[i].n), q[i].worst_psnr, q[i].worst, q[i].max * 255,
             100 * q[i].over2 / q[i].texels, 100 * q[i].over8 / q[i].texels);
   }
   return 0;
}

int
main(int argc, char **argv)
{
   g_bench_raw_bc = argc > 2 && !strcmp(argv[2], "bench") && !strcmp(getenv("panvk_bcn_emulation") ?: "", "false");
   init_device(argc > 1 ? argv[1] : "");
   g_approx = argc > 2 && !strcmp(argv[2], "approx");
   g_lowmem = argc > 2 && !strcmp(argv[2], "lowmem");
   g_noread = argc > 3 && !strcmp(argv[3], "noread");
   lm_init();
   lm_astc_fp16_mode = 5; /* the RGBA8 decode mode PanVK sets */

   if (argc > 2 && !strcmp(argv[2], "bench")) {
      bench();
      return 0;
   }

   if (argc > 3 && !strcmp(argv[2], "quality"))
      return quality(argc - 3, argv + 3);

   unsigned wrong = 0, tested = 0;
   for (unsigned i = 0; i < sizeof(fmts) / sizeof(fmts[0]); i++) {
      const struct fmt *f = &fmts[i];
      VkFormatProperties fp;
      vkGetPhysicalDeviceFormatProperties(pdev, f->format, &fp);
      printf("%s: optimal 0x%x linear 0x%x\n", f->name, fp.optimalTilingFeatures, fp.linearTilingFeatures);
      const VkFormatFeatureFlags need = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT | VK_FORMAT_FEATURE_TRANSFER_SRC_BIT |
                                        VK_FORMAT_FEATURE_TRANSFER_DST_BIT | VK_FORMAT_FEATURE_BLIT_SRC_BIT |
                                        VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
      if ((fp.optimalTilingFeatures & need) != need) {
         printf("  FAIL: missing format features 0x%x\n", need & ~fp.optimalTilingFeatures);
         wrong++;
         continue;
      }
      for (int d = 0; d < 2; d++) {
         VkImageType type = d ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D;
         VkImageFormatProperties ifp;
         VkResult r = vkGetPhysicalDeviceImageFormatProperties(
            pdev, f->format, type, VK_IMAGE_TILING_OPTIMAL,
            VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT,
            f->unorm ? VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT : 0, &ifp);
         if (r != VK_SUCCESS) {
            printf("  %s: not supported (%d)\n", d ? "3D" : "2D array", r);
            if (!d)
               wrong++; /* 2D is required with textureCompressionBC */
            continue;
         }
         g_block_n = 0;
         wrong += test_image(f, type);
         tested++;
      }
   }
   printf("%s: %u images, %u wrong\n", wrong ? "FAIL" : "PASS", tested, wrong);
   return wrong ? 1 : 0;
}

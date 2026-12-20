/*
 * D-0017 quality harness: how much a low-memory path loses against the
 * exact decode (D-0016), on real images.
 *
 * Source images (raw RGBA8, from run.sh) are encoded to BC with Mesa's own
 * util/format encoders (the input a game would ship); the exact decode is
 * bcn_ref.h. Each path's blocks come from bcn_lowmem_ref.h (our encoders)
 * and are decoded by the GPU's texture unit (texelFetch into a float
 * buffer), so the numbers are what the Mali really samples:
 *
 *   BC1_RGB, BC1_RGBA (cut-out alpha) -> ASTC 4x4 repack
 *   BC4/BC5 UNORM and SNORM -> EAC R11/RG11, and -> R8/RG8 (rounding, CPU)
 *
 * BC4 is the image's luminance, BC5 a normal map made from it. Printed per
 * image and path: PSNR against the exact decode and against the source,
 * the largest error, the share of texels that differ, the angular error of
 * the BC5 normals, and how many texels of the GPU's decode differ from the
 * encoder's own model (0 means our blocks mean what we think they mean).
 * "random" adds random BC1 blocks (every block kind) for the model check.
 *
 * Environment: BCN_PSNR_FP16=0..5 the ASTC decode model (bcn_lowmem_ref.h;
 * default 5, the UNORM8 decode mode; 0 is the default FP16 decode),
 * BCN_EAC_FULL=1 the exhaustive EAC search, BCN_PSNR_DUMP=1 the
 * first texels where the GPU and the model differ.
 *
 * "transcode" runs the GPU transcoder of the Mesa build (bcn_bc1_astc.comp,
 * vk_texcompress_bcn's layout) on steered random BC1 blocks and compares
 * every output block with lm_bc1_to_astc, byte for byte.
 *
 * Usage: bcn_psnr <device> [transcode] [random] file.rgba:WxH ...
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
#include "util/format/u_format_s3tc.h"
#include "util/format/u_format_rgtc.h"
#include "util/format/u_format_bptc.h"

#include "bcn_psnr_fetch_spv.h"
#include "bcn_psnr_fetch_arr_spv.h"
#include "bcn_psnr_fetch_3d_spv.h"
#include "bcn_psnr_sgprobe_spv.h"
#include "bcn_psnr_afrc_vert_spv.h"
#include "bcn_psnr_afrc_frag_spv.h"
/* the transcoder as the Mesa build embeds it (src/vulkan/runtime/bcn) */
#include "bcn_bc1_astc_2d_spv.h"
#include "bcn_bc1_astc_3d_spv.h"

#define CHECK(x)                                                                \
   do {                                                                         \
      VkResult r_ = (x);                                                        \
      if (r_ != VK_SUCCESS) {                                                   \
         fprintf(stderr, "%s:%d: %s = %d\n", __FILE__, __LINE__, #x, r_);       \
         exit(2);                                                               \
      }                                                                         \
   } while (0)

#include "bcn_ref.h"
#include "bcn_lowmem_ref.h"

/* ---- Vulkan ---------------------------------------------------------- */

static VkInstance inst;
static VkDevice dev;
static VkPhysicalDevice pdev;
static VkQueue queue;
static uint32_t qfam;
static VkCommandPool pool;
static PFN_vkCmdPushDescriptorSetKHR push_desc;
static VkPipelineLayout pl, tc_pl;
static VkPipeline tc_pipe[2][2]; /* [alpha][3D] */
/* texels per workgroup in x and y: bcn_bc1_astc.comp's 16x16 blocks, as
 * vk_texcompress_bcn.c dispatches it */
#define TC_WG_TEXELS 64
static VkPipeline fetch_pipe;
static VkPipeline fetch_layer_pipe[2]; /* 2D array, 3D: one layer or slice */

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
alloc_mem(VkMemoryRequirements req, VkMemoryPropertyFlags want)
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
   *mem = alloc_mem(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
   CHECK(vkBindBufferMemory(dev, b, *mem, 0));
   CHECK(vkMapMemory(dev, *mem, 0, size, 0, map));
   return b;
}

static void
init_device(const char *want)
{
   VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
   VkInstanceCreateInfo ici = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   CHECK(vkCreateInstance(&ici, NULL, &inst));
   uint32_t n = 8;
   VkPhysicalDevice pds[8];
   VkPhysicalDeviceProperties props;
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
   printf("textureCompressionASTC_LDR %u, textureCompressionETC2 %u\n", feat.textureCompressionASTC_LDR,
          feat.textureCompressionETC2);

   VkQueueFamilyProperties qf[8];
   uint32_t nq = 8;
   vkGetPhysicalDeviceQueueFamilyProperties(pdev, &nq, qf);
   for (qfam = 0; qfam < nq && !(qf[qfam].queueFlags & VK_QUEUE_COMPUTE_BIT); qfam++)
      ;
   float prio = 1.0f;
   VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, NULL, 0, qfam, 1, &prio};
   const char *exts[] = {VK_KHR_PUSH_DESCRIPTOR_EXTENSION_NAME, VK_EXT_ASTC_DECODE_MODE_EXTENSION_NAME,
                         VK_KHR_PIPELINE_EXECUTABLE_PROPERTIES_EXTENSION_NAME};
   /* the transcoder's compiler statistics ("tcstats") */
   VkPhysicalDevicePipelineExecutablePropertiesFeaturesKHR pexec = {
      .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PIPELINE_EXECUTABLE_PROPERTIES_FEATURES_KHR,
      .pipelineExecutableInfo = VK_TRUE,
   };
   VkPhysicalDeviceFeatures enable = {.textureCompressionASTC_LDR = feat.textureCompressionASTC_LDR,
                                      .textureCompressionETC2 = feat.textureCompressionETC2};
   VkDeviceCreateInfo dci = {
      .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
      .queueCreateInfoCount = 1,
      .pQueueCreateInfos = &qci,
      .pNext = &pexec,
      .enabledExtensionCount = 3,
      .ppEnabledExtensionNames = exts,
      .pEnabledFeatures = &enable,
   };
   CHECK(vkCreateDevice(pdev, &dci, NULL, &dev));
   vkGetDeviceQueue(dev, qfam, 0, &queue);
   push_desc = (PFN_vkCmdPushDescriptorSetKHR)vkGetDeviceProcAddr(dev, "vkCmdPushDescriptorSetKHR");
   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, NULL, 0, qfam};
   CHECK(vkCreateCommandPool(dev, &pci, NULL, &pool));

   VkDescriptorSetLayoutBinding binds[2] = {
      {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo dslci = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                            VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, binds};
   VkDescriptorSetLayout dsl;
   CHECK(vkCreateDescriptorSetLayout(dev, &dslci, NULL, &dsl));
   VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 16};
   VkPipelineLayoutCreateInfo plci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
   CHECK(vkCreatePipelineLayout(dev, &plci, NULL, &pl));
   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, sizeof(bcn_psnr_fetch_spv),
                                  bcn_psnr_fetch_spv};
   VkShaderModule mod;
   CHECK(vkCreateShaderModule(dev, &mi, NULL, &mod));
   VkComputePipelineCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, mod, "main"},
      .layout = pl,
   };
   CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &fetch_pipe));
   for (unsigned d3 = 0; d3 < 2; d3++) {
      VkShaderModuleCreateInfo lmi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0,
                                      d3 ? sizeof(bcn_psnr_fetch_3d_spv) : sizeof(bcn_psnr_fetch_arr_spv),
                                      d3 ? bcn_psnr_fetch_3d_spv : bcn_psnr_fetch_arr_spv};
      VkShaderModule lm;
      CHECK(vkCreateShaderModule(dev, &lmi, NULL, &lm));
      ci.stage.module = lm;
      CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &fetch_layer_pipe[d3]));
      vkDestroyShaderModule(dev, lm, NULL);
   }

   /* the transcoder: vk_texcompress_bcn's layout (blocks sampled, output
    * storage image, 32 bytes of push constants, spec constants 0 and 1)
    */
   VkDescriptorSetLayoutBinding tb[2] = {
      {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo tdsl = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                           VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, tb};
   VkDescriptorSetLayout tdl;
   CHECK(vkCreateDescriptorSetLayout(dev, &tdsl, NULL, &tdl));
   VkPushConstantRange tpcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 32};
   VkPipelineLayoutCreateInfo tplci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &tdl, 1, &tpcr};
   CHECK(vkCreatePipelineLayout(dev, &tplci, NULL, &tc_pl));
   for (unsigned d3 = 0; d3 < 2; d3++) {
      VkShaderModuleCreateInfo tmi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0,
                                      d3 ? sizeof(bcn_bc1_astc_3d_spv) : sizeof(bcn_bc1_astc_2d_spv),
                                      d3 ? bcn_bc1_astc_3d_spv : bcn_bc1_astc_2d_spv};
      VkShaderModule tm;
      CHECK(vkCreateShaderModule(dev, &tmi, NULL, &tm));
      for (unsigned al = 0; al < 2; al++) {
         uint32_t spec[2] = {al, 0};
         VkSpecializationMapEntry me[2] = {{0, 0, 4}, {1, 4, 4}};
         VkSpecializationInfo si = {2, me, 8, spec};
         VkComputePipelineCreateInfo tci = {
            .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
            .flags = VK_PIPELINE_CREATE_CAPTURE_STATISTICS_BIT_KHR |
                     VK_PIPELINE_CREATE_CAPTURE_INTERNAL_REPRESENTATIONS_BIT_KHR,
            .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, tm,
                      "main", &si},
            .layout = tc_pl,
         };
         CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &tci, NULL, &tc_pipe[al][d3]));
      }
      vkDestroyShaderModule(dev, tm, NULL);
   }
}

/* Uploads blocks of a compressed format, samples every texel with
 * texelFetch, returns w * h * 4 floats (malloc'd).
 */
/* ASTC views: decode mode R8G8B8A8_UNORM (VK_EXT_astc_decode_mode) */
static bool g_narrow;
static bool g_tcbench; /* "tcbench": time the transcoder, skip the quality tests */
static bool g_afrc;    /* "afrc": AFRC quality and speed for the images that follow */
static bool g_afrc_drv; /* "afrc-driver": PanVK's AFRC path against the measurement */
static void tc_hist(const char *label, bool alpha, const uint8_t *bc, size_t n);
static void tc_quality(const char *label, bool alpha, const uint8_t *bc, unsigned bw, unsigned bh);
static bool
tc_want_quality(void)
{
   const char *q = getenv("TC_QUALITY");
   return q && *q;
}
static void tc_time(const char *label, bool alpha, const uint8_t *blocks, unsigned bw, unsigned bh);

static float *
gpu_decode(VkFormat fmt, const void *blocks, size_t bytes, unsigned w, unsigned h)
{
   VkImageViewASTCDecodeModeEXT dm = {VK_STRUCTURE_TYPE_IMAGE_VIEW_ASTC_DECODE_MODE_EXT, NULL,
                                      VK_FORMAT_R8G8B8A8_UNORM};
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {w, h, 1},
      .mipLevels = 1,
      .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   VkDeviceMemory imem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, imem, 0));
   VkImageViewCreateInfo vi = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      .pNext = g_narrow && fmt == VK_FORMAT_ASTC_4x4_UNORM_BLOCK ? &dm : NULL,
      .image = img,
      .viewType = VK_IMAGE_VIEW_TYPE_2D,
      .format = fmt,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
   };
   VkImageView view;
   CHECK(vkCreateImageView(dev, &vi, NULL, &view));

   VkDeviceMemory smem, omem;
   void *smap, *omap;
   VkBuffer src = make_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &smem, &smap);
   memcpy(smap, blocks, bytes);
   size_t obytes = (size_t)w * h * 16;
   VkBuffer out = make_buffer(obytes, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &omem, &omap);

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   VkImageMemoryBarrier b = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
      .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
      .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED,
      .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
      .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .image = img,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
   };
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1,
                        &b);
   VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}};
   vkCmdCopyBufferToImage(cb, src, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   b.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
   b.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
   b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
   b.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 0, NULL, 0, NULL,
                        1, &b);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, fetch_pipe);
   VkDescriptorImageInfo dii = {VK_NULL_HANDLE, view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorBufferInfo dbi = {out, 0, VK_WHOLE_SIZE};
   VkWriteDescriptorSet wr[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &dii},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &dbi},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);
   int32_t ext[2] = {(int32_t)w, (int32_t)h};
   vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, ext);
   vkCmdDispatch(cb, (w + 7) / 8, (h + 7) / 8, 1);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0,
                        NULL);
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   float *res = malloc(obytes);
   memcpy(res, omap, obytes);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyBuffer(dev, src, NULL);
   vkDestroyBuffer(dev, out, NULL);
   vkFreeMemory(dev, smem, NULL);
   vkFreeMemory(dev, omem, NULL);
   vkDestroyImageView(dev, view, NULL);
   vkDestroyImage(dev, img, NULL);
   vkFreeMemory(dev, imem, NULL);
   return res;
}

/* ---- metrics --------------------------------------------------------- */

struct acc {
   double se, maxe;
   unsigned long n, diff;
};

static void
acc_add(struct acc *a, double ref, double v, double lsb)
{
   double e = v - ref;
   a->se += e * e;
   a->n++;
   if (fabs(e) > a->maxe)
      a->maxe = fabs(e);
   if (fabs(e) > lsb * 0.5)
      a->diff++;
}

/* PSNR with peak 1 (values in [0,1]); inf prints as "exact" */
static void
acc_print(const char *what, const struct acc *a, double lsb)
{
   double mse = a->se / a->n;
   if (mse == 0)
      printf("  %-26s exact\n", what);
   else
      printf("  %-26s %6.2f dB  max %5.2f LSB  %5.2f%% texels differ\n", what, 10 * log10(1.0 / mse), a->maxe / lsb,
             100.0 * a->diff / a->n);
}

/* ---- images ---------------------------------------------------------- */

struct image {
   const char *name;
   unsigned w, h;
   uint8_t *rgba;
};

static double
lum(const uint8_t *p)
{
   return (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) / 255.0;
}

/* BC1 through ASTC: blocks of a w x h RGBA8 image (exact decode compared). */
static void
test_bc1(const char *label, const uint8_t *bc, unsigned w, unsigned h, bool alpha, const uint8_t *src)
{
   unsigned bw = w / 4, bh = h / 4, nb = bw * bh;
   uint8_t *astc = malloc((size_t)nb * 16);
   uint8_t(*model)[4] = malloc((size_t)w * h * 4);
   uint8_t(*exact)[4] = malloc((size_t)w * h * 4);
   uint8_t *kind = malloc((size_t)w * h);
   struct lm_stats st = {0};
   for (unsigned by = 0; by < bh; by++)
      for (unsigned bx = 0; bx < bw; bx++) {
         unsigned i = by * bw + bx;
         uint8_t m[16][4];
         lm_bc1_to_astc(bc + 8 * i, alpha, astc + 16 * i, m, &st);
         for (unsigned t = 0; t < 16; t++) {
            unsigned x = bx * 4 + (t & 3), y = by * 4 + (t >> 2);
            memcpy(model[y * w + x], m[t], 4);
            kind[y * w + x] = st.last;
            ref_s3tc_color(bc + 8 * i, t, false, alpha, exact[y * w + x]);
         }
      }
   float *g = gpu_decode(VK_FORMAT_ASTC_4x4_UNORM_BLOCK, astc, (size_t)nb * 16, w, h);
   struct acc vs_exact = {0}, vs_src = {0}, ex_src = {0}, a_exact = {0}, opq = {0}, trn = {0}, by_kind[5] = {{0}};
   unsigned long model_bad = 0, model_bad_1 = 0;
   for (unsigned p = 0; p < w * h; p++) {
      uint8_t gv[4];
      for (unsigned c = 0; c < 4; c++)
         gv[c] = (uint8_t)floor(g[4 * p + c] * 255.0f + 0.5f);
      bool bad = false, bad1 = false;
      for (unsigned c = 0; c < 4; c++) {
         int d = abs(gv[c] - model[p][c]);
         bad |= d != 0, bad1 |= d > 1;
      }
      model_bad += bad, model_bad_1 += bad1;
      if (bad && getenv("BCN_PSNR_DUMP") && model_bad <= 12) {
         for (unsigned c = 0; c < 3; c++) {
            uint32_t bits;
            memcpy(&bits, &g[4 * p + c], 4);
            printf("   texel %u ch %u: gpu %08x = %.6f (x65535 %.3f, x255 %.4f) model %u\n", p, c, bits, g[4 * p + c],
                   g[4 * p + c] * 65535.0, g[4 * p + c] * 255.0, model[p][c]);
         }
      }
      for (unsigned c = 0; c < 3; c++) {
         acc_add(&vs_exact, exact[p][c] / 255.0, gv[c] / 255.0, 1 / 255.0);
         acc_add(exact[p][3] ? &opq : &trn, exact[p][c] / 255.0, gv[c] / 255.0, 1 / 255.0);
         if (exact[p][3])
            acc_add(&by_kind[kind[p]], exact[p][c] / 255.0, gv[c] / 255.0, 1 / 255.0);
         if (src) {
            acc_add(&vs_src, src[4 * p + c] / 255.0, gv[c] / 255.0, 1 / 255.0);
            acc_add(&ex_src, src[4 * p + c] / 255.0, exact[p][c] / 255.0, 1 / 255.0);
         }
      }
      if (alpha)
         acc_add(&a_exact, exact[p][3] / 255.0, gv[3] / 255.0, 1 / 255.0);
   }
   printf(" %s -> ASTC 4x4: blocks four-colour %lu, three-colour %lu, three+black: 2-partition %lu (black alone %lu), all black %lu\n",
          label, st.four, st.three, st.black_2p + st.black_cem4, st.black_cem4, st.black_all);
   acc_print("RGB vs exact", &vs_exact, 1 / 255.0);
   if (alpha) {
      acc_print("alpha vs exact", &a_exact, 1 / 255.0);
      acc_print("RGB, opaque texels", &opq, 1 / 255.0);
      if (trn.n)
         acc_print("RGB, transparent texels", &trn, 1 / 255.0);
   }
   if (src) {
      acc_print("RGB vs source (ASTC)", &vs_src, 1 / 255.0);
      acc_print("RGB vs source (exact BC1)", &ex_src, 1 / 255.0);
   }
   static const char *kn[5] = {"  opaque RGB, four-colour", "  opaque RGB, three-colour", "  opaque RGB, 2-partition",
                               "  opaque RGB, black alone", "  opaque RGB, all black"};
   for (unsigned k = 0; k < 5; k++)
      if (by_kind[k].n)
         acc_print(kn[k], &by_kind[k], 1 / 255.0);
   printf("  GPU vs our model: %lu texels differ (%lu by more than 1)\n", model_bad, model_bad_1);
   free(g);
   free(astc);
   free(model);
   free(exact);
   free(kind);
}

/* BC4 (ch 1) or BC5 (ch 2), UNORM or SNORM, through EAC and through 8 bits. */
static void
test_rgtc(const char *label, const uint8_t *bc, unsigned w, unsigned h, unsigned ch, bool snorm)
{
   unsigned bw = w / 4, bh = h / 4, nb = bw * bh, bb = 8 * ch;
   struct timespec t0, t1;
   clock_gettime(CLOCK_MONOTONIC, &t0);
   uint8_t *eac = malloc((size_t)nb * bb);
   double *exact = malloc(sizeof(double) * w * h * ch), *model = malloc(sizeof(double) * w * h * ch);
   for (unsigned by = 0; by < bh; by++)
      for (unsigned bx = 0; bx < bw; bx++) {
         unsigned i = by * bw + bx;
         for (unsigned c = 0; c < ch; c++) {
            double t[16], m[16];
            for (unsigned k = 0; k < 16; k++) {
               /* the exact decode stores 16 bits; compare against that */
               uint16_t v = ref_rgtc16(bc + bb * i + 8 * c, k, snorm);
               t[k] = snorm ? fmax((int16_t)v / 32767.0, -1.0) : v / 65535.0;
            }
            lm_eac_encode(t, snorm, eac + bb * i + 8 * c, m);
            for (unsigned k = 0; k < 16; k++) {
               unsigned x = bx * 4 + (k & 3), y = by * 4 + (k >> 2);
               exact[(y * w + x) * ch + c] = t[k];
               model[(y * w + x) * ch + c] = m[k];
            }
         }
      }
   clock_gettime(CLOCK_MONOTONIC, &t1);
   double enc_ms = (t1.tv_sec - t0.tv_sec) * 1e3 + (t1.tv_nsec - t0.tv_nsec) / 1e6;
   VkFormat f = ch == 1 ? (snorm ? VK_FORMAT_EAC_R11_SNORM_BLOCK : VK_FORMAT_EAC_R11_UNORM_BLOCK)
                        : (snorm ? VK_FORMAT_EAC_R11G11_SNORM_BLOCK : VK_FORMAT_EAC_R11G11_UNORM_BLOCK);
   float *g = gpu_decode(f, eac, (size_t)nb * bb, w, h);
   /* errors on a [0,1] scale (SNORM halved), LSB = one step of 8 bits */
   double scale = snorm ? 0.5 : 1.0, lsb8 = snorm ? 0.5 / 127 : 1 / 255.0;
   struct acc e_eac = {0}, e_8 = {0};
   double model_max = 0, ang_sum[2] = {0}, ang_max[2] = {0};
   for (unsigned p = 0; p < w * h; p++) {
      double n_ex[3], n_e[3], n_8[3];
      for (unsigned c = 0; c < ch; c++) {
         double ex = exact[p * ch + c], ge = g[4 * p + c];
         double e8 = snorm ? round(ex * 127) / 127 : round(ex * 255) / 255;
         acc_add(&e_eac, ex * scale, ge * scale, lsb8);
         acc_add(&e_8, ex * scale, e8 * scale, lsb8);
         model_max = fmax(model_max, fabs(ge - model[p * ch + c]));
         double to_n = snorm ? 1 : 2, off = snorm ? 0 : 1;
         n_ex[c] = ex * to_n - off, n_e[c] = ge * to_n - off, n_8[c] = e8 * to_n - off;
      }
      if (ch == 2) {
         double *ns[3] = {n_ex, n_e, n_8};
         for (unsigned k = 0; k < 3; k++) {
            double z = 1 - ns[k][0] * ns[k][0] - ns[k][1] * ns[k][1];
            ns[k][2] = z > 0 ? sqrt(z) : 0;
            double l = sqrt(ns[k][0] * ns[k][0] + ns[k][1] * ns[k][1] + ns[k][2] * ns[k][2]);
            for (unsigned c = 0; c < 3; c++)
               ns[k][c] /= l;
         }
         for (unsigned k = 0; k < 2; k++) {
            double *o = ns[k + 1];
            double dot = fmin(1.0, n_ex[0] * o[0] + n_ex[1] * o[1] + n_ex[2] * o[2]);
            double a = acos(dot) * 180 / M_PI;
            ang_sum[k] += a;
            ang_max[k] = fmax(ang_max[k], a);
         }
      }
   }
   printf(" %s (EAC encode on the CPU %.0f ms):\n", label, enc_ms);
   acc_print("-> EAC vs exact", &e_eac, lsb8);
   acc_print(ch == 1 ? "-> R8 vs exact" : "-> RG8 vs exact", &e_8, lsb8);
   if (ch == 2)
      printf("  normal angle: EAC mean %.3f max %.2f deg; RG8 mean %.3f max %.2f deg\n", ang_sum[0] / (w * h),
             ang_max[0], ang_sum[1] / (w * h), ang_max[1]);
   printf("  GPU vs our model: max %.2g\n", model_max);
   free(g);
   free(eac);
   free(exact);
   free(model);
}

static void
run_image(const struct image *im)
{
   unsigned w = im->w, h = im->h, n = w * h;
   printf("\n== %s %ux%u\n", im->name, w, h);
   uint8_t *bc = malloc((size_t)n), *bc2 = malloc((size_t)n);
   uint8_t *tmp = malloc((size_t)n * 4);

   util_format_dxt1_rgb_pack_rgba_8unorm(bc, w * 2, im->rgba, w * 4, w, h);
   if (!g_tcbench)
      test_bc1("BC1_RGB", bc, w, h, false, im->rgba);
   else
      tc_hist("opaque (Mesa's encoder), BC1_RGB", false, bc, (size_t)n / 16);

   /* cut-out alpha: the darker half transparent (median luminance) */
   unsigned hist[256] = {0}, med = 0;
   for (unsigned p = 0; p < n; p++)
      hist[(unsigned)(lum(im->rgba + 4 * p) * 255)]++;
   for (unsigned acc = 0; med < 255 && (acc += hist[med]) < n / 2; med++)
      ;
   memcpy(tmp, im->rgba, (size_t)n * 4);
   for (unsigned p = 0; p < n; p++)
      tmp[4 * p + 3] = (unsigned)(lum(im->rgba + 4 * p) * 255) > med ? 255 : 0;
   util_format_dxt1_rgba_pack_rgba_8unorm(bc, w * 2, tmp, w * 4, w, h);
   if (g_tcbench) {
      tc_hist("cut-out (Mesa's encoder), BC1_RGBA", true, bc, (size_t)n / 16);
      /* the image's blocks tiled 2x2 times over 512x512 blocks */
      unsigned ibw = w / 4, ibh = h / 4;
      uint8_t *big = malloc((size_t)512 * 512 * 8);
      for (unsigned y = 0; y < 512; y++)
         for (unsigned x = 0; x < 512; x++)
            memcpy(big + 8 * ((size_t)y * 512 + x), bc + 8 * ((size_t)(y % ibh) * ibw + x % ibw), 8);
      char label[96];
      snprintf(label, sizeof(label), "%s cut-out, BC1_RGBA", im->name);
      tc_time(label, true, big, 512, 512);
      if (tc_want_quality())
         tc_quality(label, true, bc, ibw, ibh);
      free(big);
      free(bc), free(bc2), free(tmp);
      return;
   }
   test_bc1("BC1_RGBA cut-out", bc, w, h, true, NULL);

   /* BC4: luminance */
   float *fl = malloc(sizeof(float) * n * 4);
   for (unsigned p = 0; p < n; p++) {
      uint8_t l = (uint8_t)floor(lum(im->rgba + 4 * p) * 255 + 0.5);
      tmp[4 * p] = tmp[4 * p + 1] = tmp[4 * p + 2] = l, tmp[4 * p + 3] = 255;
      fl[4 * p] = l / 127.5f - 1.0f, fl[4 * p + 1] = 0, fl[4 * p + 2] = 0, fl[4 * p + 3] = 1;
   }
   util_format_rgtc1_unorm_pack_rgba_8unorm(bc, w * 2, tmp, w * 4, w, h);
   test_rgtc("BC4_UNORM (luminance)", bc, w, h, 1, false);
   util_format_rgtc1_snorm_pack_rgba_float(bc, w * 2, fl, w * 16, w, h);
   test_rgtc("BC4_SNORM (luminance)", bc, w, h, 1, true);

   /* BC5: a normal map from the luminance as height */
   for (unsigned y = 0; y < h; y++)
      for (unsigned x = 0; x < w; x++) {
         unsigned xl = x ? x - 1 : x, xr = x + 1 < w ? x + 1 : x, yu = y ? y - 1 : y, yd = y + 1 < h ? y + 1 : y;
         double dx = (lum(im->rgba + 4 * (y * w + xr)) - lum(im->rgba + 4 * (y * w + xl))) * 4;
         double dy = (lum(im->rgba + 4 * (yd * w + x)) - lum(im->rgba + 4 * (yu * w + x))) * 4;
         double l = sqrt(dx * dx + dy * dy + 1), nx = -dx / l, ny = -dy / l;
         unsigned p = y * w + x;
         tmp[4 * p] = (uint8_t)floor((nx * 0.5 + 0.5) * 255 + 0.5);
         tmp[4 * p + 1] = (uint8_t)floor((ny * 0.5 + 0.5) * 255 + 0.5);
         tmp[4 * p + 2] = 0, tmp[4 * p + 3] = 255;
         fl[4 * p] = nx, fl[4 * p + 1] = ny, fl[4 * p + 2] = 0, fl[4 * p + 3] = 1;
      }
   util_format_rgtc2_unorm_pack_rgba_8unorm(bc2, w * 4, tmp, w * 4, w, h);
   test_rgtc("BC5_UNORM (normal map)", bc2, w, h, 2, false);
   util_format_rgtc2_snorm_pack_rgba_float(bc2, w * 4, fl, w * 16, w, h);
   test_rgtc("BC5_SNORM (normal map)", bc2, w, h, 2, true);
   free(fl);
   free(bc);
   free(bc2);
   free(tmp);
}


/* ---- "afrc": what AFRC loses (D-0017, BC2/BC3/BC7) ------------------------
 *
 * The exact decode of a BC image (Mesa's util/format decoders, RGBA8) is
 * rendered by a fragment pass into an RGBA8 colour attachment that PanVK
 * makes AFRC (PANVK_AFRC_RATE=<bits per component>, a test knob: only for
 * images used as colour attachment and sampled alone), then read back
 * through the texture unit. Rate 0 is PanVK's own choice (AFBC), which
 * must give the exact decode back.
 */
static VkRenderPass afrc_rp;
static VkPipelineLayout afrc_pl;
static VkPipeline afrc_pipe;

static void
afrc_init(void)
{
   if (afrc_pipe)
      return;
   VkDescriptorSetLayoutBinding b = {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_FRAGMENT_BIT, NULL};
   VkDescriptorSetLayoutCreateInfo dsli = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                           VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 1, &b};
   VkDescriptorSetLayout dsl;
   CHECK(vkCreateDescriptorSetLayout(dev, &dsli, NULL, &dsl));
   VkPipelineLayoutCreateInfo pli = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 0, NULL};
   CHECK(vkCreatePipelineLayout(dev, &pli, NULL, &afrc_pl));

   VkAttachmentDescription att = {
      .format = VK_FORMAT_R8G8B8A8_UNORM,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .loadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE,
      .storeOp = VK_ATTACHMENT_STORE_OP_STORE,
      .stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE,
      .stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE,
      .initialLayout = VK_IMAGE_LAYOUT_UNDEFINED,
      .finalLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
   };
   VkAttachmentReference ref = {0, VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL};
   VkSubpassDescription sp = {.pipelineBindPoint = VK_PIPELINE_BIND_POINT_GRAPHICS,
                              .colorAttachmentCount = 1,
                              .pColorAttachments = &ref};
   VkSubpassDependency dep[2] = {
      {VK_SUBPASS_EXTERNAL, 0, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_TRANSFER_BIT,
       VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
       VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT | VK_ACCESS_TRANSFER_WRITE_BIT,
       VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT | VK_ACCESS_SHADER_READ_BIT, 0},
      {0, VK_SUBPASS_EXTERNAL, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
       VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT | VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
       VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, 0},
   };
   VkRenderPassCreateInfo rpi = {.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
                                 .attachmentCount = 1,
                                 .pAttachments = &att,
                                 .subpassCount = 1,
                                 .pSubpasses = &sp,
                                 .dependencyCount = 2,
                                 .pDependencies = dep};
   CHECK(vkCreateRenderPass(dev, &rpi, NULL, &afrc_rp));

   VkShaderModule vm, fm;
   VkShaderModuleCreateInfo vmi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0,
                                   sizeof(bcn_psnr_afrc_vert_spv), bcn_psnr_afrc_vert_spv};
   VkShaderModuleCreateInfo fmi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0,
                                   sizeof(bcn_psnr_afrc_frag_spv), bcn_psnr_afrc_frag_spv};
   CHECK(vkCreateShaderModule(dev, &vmi, NULL, &vm));
   CHECK(vkCreateShaderModule(dev, &fmi, NULL, &fm));
   VkPipelineShaderStageCreateInfo st[2] = {
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, vm, "main", NULL},
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_FRAGMENT_BIT, fm, "main", NULL},
   };
   VkPipelineVertexInputStateCreateInfo vi = {VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
   VkPipelineInputAssemblyStateCreateInfo ia = {VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, NULL, 0,
                                                VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, VK_FALSE};
   VkPipelineViewportStateCreateInfo vp = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
                                           .viewportCount = 1,
                                           .scissorCount = 1};
   VkPipelineRasterizationStateCreateInfo rs = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
                                                .polygonMode = VK_POLYGON_MODE_FILL,
                                                .cullMode = VK_CULL_MODE_NONE,
                                                .frontFace = VK_FRONT_FACE_COUNTER_CLOCKWISE,
                                                .lineWidth = 1.0f};
   VkPipelineMultisampleStateCreateInfo ms = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
                                              .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
   VkPipelineColorBlendAttachmentState cba = {.colorWriteMask = 0xf};
   VkPipelineColorBlendStateCreateInfo cb = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
                                             .attachmentCount = 1,
                                             .pAttachments = &cba};
   VkDynamicState dyn[2] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR};
   VkPipelineDynamicStateCreateInfo ds = {VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, NULL, 0, 2, dyn};
   VkGraphicsPipelineCreateInfo gi = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                                      .stageCount = 2,
                                      .pStages = st,
                                      .pVertexInputState = &vi,
                                      .pInputAssemblyState = &ia,
                                      .pViewportState = &vp,
                                      .pRasterizationState = &rs,
                                      .pMultisampleState = &ms,
                                      .pColorBlendState = &cb,
                                      .pDynamicState = &ds,
                                      .layout = afrc_pl,
                                      .renderPass = afrc_rp};
   CHECK(vkCreateGraphicsPipelines(dev, VK_NULL_HANDLE, 1, &gi, NULL, &afrc_pipe));
   vkDestroyShaderModule(dev, vm, NULL);
   vkDestroyShaderModule(dev, fm, NULL);
}

struct afrc_img {
   VkImage img;
   VkDeviceMemory mem;
   VkImageView view;
   VkFramebuffer fb;
   VkDeviceSize size;
};

/* An RGBA8 2D image; rate > 0: the render target PanVK makes AFRC. */
static struct afrc_img
afrc_image(unsigned w, unsigned h, VkImageUsageFlags usage, unsigned rate)
{
   struct afrc_img r = {0};
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = VK_IMAGE_TYPE_2D,
      .format = VK_FORMAT_R8G8B8A8_UNORM,
      .extent = {w, h, 1},
      .mipLevels = 1,
      .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = usage,
   };
   char rs[16];
   snprintf(rs, sizeof(rs), "%u", rate);
   if (rate)
      setenv("PANVK_AFRC_RATE", rs, 1);
   CHECK(vkCreateImage(dev, &ii, NULL, &r.img));
   unsetenv("PANVK_AFRC_RATE");
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, r.img, &req);
   r.size = req.size;
   r.mem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, r.img, r.mem, 0));
   VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                               .image = r.img,
                               .viewType = VK_IMAGE_VIEW_TYPE_2D,
                               .format = VK_FORMAT_R8G8B8A8_UNORM,
                               .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   CHECK(vkCreateImageView(dev, &vi, NULL, &r.view));
   if (usage & VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT) {
      VkFramebufferCreateInfo fi = {.sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
                                    .renderPass = afrc_rp,
                                    .attachmentCount = 1,
                                    .pAttachments = &r.view,
                                    .width = w,
                                    .height = h,
                                    .layers = 1};
      CHECK(vkCreateFramebuffer(dev, &fi, NULL, &r.fb));
   }
   return r;
}

static void
afrc_free(struct afrc_img *r)
{
   if (r->fb)
      vkDestroyFramebuffer(dev, r->fb, NULL);
   vkDestroyImageView(dev, r->view, NULL);
   vkDestroyImage(dev, r->img, NULL);
   vkFreeMemory(dev, r->mem, NULL);
}

/* Records: the source's upload (from buffer sb) and its layout change. */
static void
afrc_upload(VkCommandBuffer cb, VkBuffer sb, const struct afrc_img *src, unsigned w, unsigned h)
{
   VkImageMemoryBarrier b = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                             .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                             .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED,
                             .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                             .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .image = src->img,
                             .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1,
                        &b);
   VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}};
   vkCmdCopyBufferToImage(cb, sb, src->img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   b.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
   b.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
   b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
   b.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT, 0, 0, NULL, 0, NULL,
                        1, &b);
}

/* Records: one render pass writing src (repeated) over all of dst. */
static void
afrc_render(VkCommandBuffer cb, const struct afrc_img *src, const struct afrc_img *dst, unsigned w, unsigned h)
{
   VkRenderPassBeginInfo rbi = {.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
                                .renderPass = afrc_rp,
                                .framebuffer = dst->fb,
                                .renderArea = {{0, 0}, {w, h}}};
   vkCmdBeginRenderPass(cb, &rbi, VK_SUBPASS_CONTENTS_INLINE);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, afrc_pipe);
   VkDescriptorImageInfo dii = {VK_NULL_HANDLE, src->view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkWriteDescriptorSet wr = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
                              .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &dii};
   push_desc(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, afrc_pl, 0, 1, &wr);
   VkViewport v = {0, 0, (float)w, (float)h, 0, 1};
   VkRect2D sc = {{0, 0}, {w, h}};
   vkCmdSetViewport(cb, 0, 1, &v);
   vkCmdSetScissor(cb, 0, 1, &sc);
   vkCmdDraw(cb, 3, 1, 0, 0);
   vkCmdEndRenderPass(cb);
}

/* The image rgba (w x h) through a render target at rate; returns the
 * texels read back (floats) and the target's size in bytes. The target is
 * rounded up to 4x4 (AFRC's RGBA8 clumps, the BC blocks), as the driver's
 * hidden plane would be rendered, so the texels past the edge are shaded
 * (repeating the edge) instead of left undefined in the clumps.
 */
static float *
afrc_roundtrip(const uint8_t *rgba, unsigned w, unsigned h, unsigned rate, VkDeviceSize *size)
{
   afrc_init();
   struct afrc_img src = afrc_image(w, h, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0);
   unsigned aw = (w + 3) & ~3u, ah = (h + 3) & ~3u;
   struct afrc_img dst = afrc_image(aw, ah, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT, rate);
   *size = dst.size;
   VkDeviceMemory smem, omem;
   void *smap, *omap;
   VkBuffer sb = make_buffer((size_t)w * h * 4, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &smem, &smap);
   memcpy(smap, rgba, (size_t)w * h * 4);
   size_t obytes = (size_t)w * h * 16;
   VkBuffer ob = make_buffer(obytes, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &omem, &omap);

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   afrc_upload(cb, sb, &src, w, h);
   afrc_render(cb, &src, &dst, aw, ah);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, fetch_pipe);
   VkDescriptorImageInfo dii = {VK_NULL_HANDLE, dst.view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorBufferInfo dbi = {ob, 0, VK_WHOLE_SIZE};
   VkWriteDescriptorSet wr[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &dii},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &dbi},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);
   int32_t ext[2] = {(int32_t)w, (int32_t)h};
   vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, ext);
   vkCmdDispatch(cb, (w + 7) / 8, (h + 7) / 8, 1);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0,
                        NULL);
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   float *res = malloc(obytes);
   memcpy(res, omap, obytes);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyBuffer(dev, sb, NULL);
   vkDestroyBuffer(dev, ob, NULL);
   vkFreeMemory(dev, smem, NULL);
   vkFreeMemory(dev, omem, NULL);
   afrc_free(&src);
   afrc_free(&dst);
   return res;
}

/* GPU time of the render pass alone into a 2048x2048 target at rate (the
 * source repeated): median and best of 24 after 8 warm-up passes.
 */
static void
afrc_time(const uint8_t *rgba, unsigned w, unsigned h, unsigned rate)
{
   const unsigned reps = 24, warm = 8, tw = 2048, th = 2048;
   afrc_init();
   struct afrc_img src = afrc_image(w, h, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0);
   struct afrc_img dst = afrc_image(tw, th, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT, rate);
   VkDeviceMemory smem;
   void *smap;
   VkBuffer sb = make_buffer((size_t)w * h * 4, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &smem, &smap);
   memcpy(smap, rgba, (size_t)w * h * 4);
   VkQueryPoolCreateInfo qi = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
                               .queryType = VK_QUERY_TYPE_TIMESTAMP,
                               .queryCount = reps + 1};
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &qi, NULL, &qp));
   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   vkCmdResetQueryPool(cb, qp, 0, reps + 1);
   afrc_upload(cb, sb, &src, w, h);
   for (unsigned i = 0; i < warm; i++)
      afrc_render(cb, &src, &dst, tw, th);
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, 0);
   for (unsigned i = 0; i < reps; i++) {
      afrc_render(cb, &src, &dst, tw, th);
      vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, i + 1);
   }
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   uint64_t ts[25];
   CHECK(vkGetQueryPoolResults(dev, qp, 0, reps + 1, sizeof(ts), ts, 8,
                               VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
   VkPhysicalDeviceProperties props;
   vkGetPhysicalDeviceProperties(pdev, &props);
   double ms[24];
   for (unsigned i = 0; i < reps; i++)
      ms[i] = (double)(ts[i + 1] - ts[i]) * props.limits.timestampPeriod / 1e6;
   for (unsigned i = 0; i < reps; i++)
      for (unsigned j = i + 1; j < reps; j++)
         if (ms[j] < ms[i]) {
            double t = ms[i];
            ms[i] = ms[j], ms[j] = t;
         }
   printf("  render pass into 2048x2048, rate %u: median %.3f ms, best %.3f ms, target %.2f MB\n", rate,
          ms[reps / 2], ms[0], dst.size / 1048576.0);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyQueryPool(dev, qp, NULL);
   vkDestroyBuffer(dev, sb, NULL);
   vkFreeMemory(dev, smem, NULL);
   afrc_free(&src);
   afrc_free(&dst);
}

/* PSNR in dB of a sum of squared errors over n values (99: none). */
static double
afrc_db(double se, unsigned long n)
{
   return se && n ? 10 * log10(255.0 * 255.0 * n / se) : 99.0;
}

/* One BC image (exact decode ex, source src) through rates 0 (PanVK's
 * choice), 2, 3, 4 bits per component: RGB (opaque texels only when it has
 * alpha) and alpha against the exact decode, and RGB against the source.
 */
static void
afrc_case(const char *label, const uint8_t *ex, const uint8_t *src, unsigned w, unsigned h, bool alpha)
{
   static const unsigned rates[] = {0, 2, 3, 4};
   double se_bc = 0;
   unsigned long n_src = 0;
   for (unsigned p = 0; p < w * h; p++)
      if (!alpha || ex[4 * p + 3])
         for (unsigned c = 0; c < 3; c++) {
            double d = (double)ex[4 * p + c] - src[4 * p + c];
            se_bc += d * d, n_src++;
         }
   printf(" %s %ux%u: the BC encoding itself %.2f dB RGB against the source\n", label, w, h, afrc_db(se_bc, n_src));
   for (unsigned r = 0; r < sizeof(rates) / sizeof(rates[0]); r++) {
      VkDeviceSize size;
      float *g = afrc_roundtrip(ex, w, h, rates[r], &size);
      double se = 0, se_a = 0, se_s = 0;
      unsigned long n = 0, n_a = 0, differ = 0;
      int maxd = 0, maxd_a = 0;
      for (unsigned p = 0; p < w * h; p++) {
         int v[4];
         bool dif = false;
         for (unsigned c = 0; c < 4; c++) {
            v[c] = (int)floor(g[4 * p + c] * 255.0f + 0.5f);
            dif |= v[c] != ex[4 * p + c];
         }
         differ += dif;
         if (!alpha || ex[4 * p + 3])
            for (unsigned c = 0; c < 3; c++) {
               int d = v[c] - ex[4 * p + c], ds = v[c] - src[4 * p + c];
               se += d * d, se_s += ds * ds, n++;
               maxd = MAX2(maxd, abs(d));
            }
         if (alpha) {
            int d = v[3] - ex[4 * p + 3];
            se_a += d * d, n_a++;
            maxd_a = MAX2(maxd_a, abs(d));
         }
      }
      if (getenv("AFRC_WHERE") && *getenv("AFRC_WHERE")) {
         /* where the texels more than AFRC_WHERE off are */
         unsigned x0 = w, y0 = h, x1 = 0, y1 = 0, nbad = 0, hx[64] = {0}, hy[64] = {0};
         for (unsigned p = 0; p < w * h; p++) {
            int worst = 0;
            for (unsigned c = 0; c < 4; c++)
               worst = MAX2(worst, abs((int)floor(g[4 * p + c] * 255.0f + 0.5f) - ex[4 * p + c]));
            if (worst > atoi(getenv("AFRC_WHERE"))) {
               unsigned x = p % w, y = p / w;
               x0 = MIN2(x0, x), y0 = MIN2(y0, y), x1 = MAX2(x1, x), y1 = MAX2(y1, y);
               hx[x / 32 % 64]++, hy[y / 32 % 64]++;
               nbad++;
            }
         }
         printf("   rate %u: %u texels > %s off, x %u..%u, y %u..%u; by 32-texel column:", rates[r], nbad, getenv("AFRC_WHERE"), x0, x1, y0,
                y1);
         for (unsigned i = 0; i < (w + 31) / 32; i++)
            if (hx[i])
               printf(" %u:%u", i, hx[i]);
         printf("; by row:");
         for (unsigned i = 0; i < (h + 31) / 32; i++)
            if (hy[i])
               printf(" %u:%u", i, hy[i]);
         printf("\n");
      }
      printf("  rate %u (%5.2f bpp): RGB %6.2f dB (max %3d)", rates[r], size * 8.0 / ((double)w * h),
             afrc_db(se, n), maxd);
      if (alpha)
         printf(", alpha %6.2f dB (max %3d)", afrc_db(se_a, n_a), maxd_a);
      printf(", against the source %6.2f dB; %lu of %u texels differ from the exact decode\n", afrc_db(se_s, n),
             differ, w * h);
      free(g);
   }
}

/* ---- PanVK's AFRC path (panvk_bcn_lowmem) against the measurement ------ */

/* A BC image of w x h through the driver: its blocks from blocks (a block
 * grid row_texels wide), then, if uw, a second copy of the blocks at the
 * buffer's start into (ux, uy, uw, uh) with no barrier between (disjoint
 * regions need none); every texel sampled through a view in view_fmt (the
 * UNORM alias of an sRGB image: MUTABLE_FORMAT). Returns w * h * 4 floats,
 * the image's size in *size.
 */
static float *
drv_decode(VkFormat fmt, VkFormat view_fmt, VkBuffer sb, VkDeviceSize off, unsigned row_texels, unsigned w,
           unsigned h, unsigned ux, unsigned uy, unsigned uw, unsigned uh, VkDeviceSize *size)
{
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .flags = view_fmt != fmt ? VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT : 0,
      .imageType = VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {w, h, 1},
      .mipLevels = 1,
      .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   *size = req.size;
   VkDeviceMemory imem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, imem, 0));
   VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                               .image = img,
                               .viewType = VK_IMAGE_VIEW_TYPE_2D,
                               .format = view_fmt,
                               .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   VkImageView view;
   CHECK(vkCreateImageView(dev, &vi, NULL, &view));
   VkDeviceMemory omem;
   void *omap;
   size_t obytes = (size_t)w * h * 16;
   VkBuffer out = make_buffer(obytes, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &omem, &omap);

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   VkImageMemoryBarrier b = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                             .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                             .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED,
                             .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                             .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .image = img,
                             .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1,
                        &b);
   VkBufferImageCopy r = {.bufferOffset = off,
                          .bufferRowLength = row_texels,
                          .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
                          .imageExtent = {w, h, 1}};
   vkCmdCopyBufferToImage(cb, sb, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   if (uw) {
      VkBufferImageCopy u = {.bufferRowLength = row_texels,
                             .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
                             .imageOffset = {(int32_t)ux, (int32_t)uy, 0},
                             .imageExtent = {uw, uh, 1}};
      vkCmdCopyBufferToImage(cb, sb, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &u);
   }
   b.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
   b.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
   b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
   b.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 0, NULL, 0, NULL,
                        1, &b);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, fetch_pipe);
   VkDescriptorImageInfo dii = {VK_NULL_HANDLE, view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorBufferInfo dbi = {out, 0, VK_WHOLE_SIZE};
   VkWriteDescriptorSet wr[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &dii},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &dbi},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);
   int32_t ext[2] = {(int32_t)w, (int32_t)h};
   vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, ext);
   vkCmdDispatch(cb, (w + 7) / 8, (h + 7) / 8, 1);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0,
                        NULL);
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   float *res = malloc(obytes);
   memcpy(res, omap, obytes);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyBuffer(dev, out, NULL);
   vkFreeMemory(dev, omem, NULL);
   vkDestroyImageView(dev, view, NULL);
   vkDestroyImage(dev, img, NULL);
   vkFreeMemory(dev, imem, NULL);
   return res;
}

/* The driver's rate: drirc panvk_bcn_afrc_bpp (environment), 12 if unset */
static unsigned
drv_rate(void)
{
   const char *e = getenv("panvk_bcn_afrc_bpp");
   return (e && *e ? atoi(e) : 12) / 4;
}

/* Region (x0, y0, w, h) of the exact decode (bcn_ref.h, the spec's; Mesa's
 * util S3TC unpack rounds the colour mixes otherwise) of a block grid of bw
 * blocks a row (16 bytes each) into rgba (w x h), whole blocks: x0, y0, w
 * and h multiples of 4.
 */
static void
drv_unpack(VkFormat fmt, const uint8_t *bc, unsigned bw, unsigned x0, unsigned y0, unsigned w, unsigned h,
           uint8_t *rgba)
{
   const enum kind k = fmt == VK_FORMAT_BC3_UNORM_BLOCK ? BC3 : fmt == VK_FORMAT_BC2_UNORM_BLOCK ? BC2 : BC7;
   for (unsigned y = 0; y < h; y++)
      for (unsigned x = 0; x < w; x++)
         reference(k, bc + ((size_t)((y0 + y) / 4) * bw + (x0 + x) / 4) * 16, (y & 3) * 4 + (x & 3),
                   rgba + ((size_t)y * w + x) * 4);
}

/* One driver image against the harness's AFRC render of the same texels:
 * the BC image (cw x ch at block (ox, oy) of the grid bc, bw blocks a row)
 * uploaded through the driver, sampled, and compared with afrc_roundtrip()
 * of the exact decode of its whole blocks (the texels past the edge as the
 * driver decodes them) at the driver's rate. Same encoder, same input: the
 * same bytes expected. With upd, a second copy of the grid's first blocks
 * into the region (ux, uy, uw, uh); the clumps it covers must match the
 * render of the updated decode, the others in its partly covered tiles are
 * re-encoded from the plane (the render pass keeps them), counted apart.
 */
static unsigned
drv_case(const char *label, VkFormat fmt, VkFormat view_fmt, VkBuffer sb, const uint8_t *bc, unsigned bw,
         unsigned ox, unsigned oy, unsigned cw, unsigned ch, bool upd)
{
   const unsigned aw = (cw + 3) & ~3u, ah = (ch + 3) & ~3u, rate = drv_rate();
   const unsigned ux = upd ? 36 : 0, uy = upd ? 20 : 0, uw = upd ? 40 : 0, uh = upd ? 24 : 0;
   uint8_t *ex = malloc((size_t)aw * ah * 4);
   drv_unpack(fmt, bc, bw, ox, oy, aw, ah, ex);
   if (upd) {
      uint8_t *u = malloc((size_t)uw * uh * 4);
      drv_unpack(fmt, bc, bw, 0, 0, uw, uh, u);
      for (unsigned y = 0; y < uh; y++)
         memcpy(ex + ((size_t)(uy + y) * aw + ux) * 4, u + (size_t)y * uw * 4, (size_t)uw * 4);
      free(u);
   }
   VkDeviceSize size, asize;
   float *g = drv_decode(fmt, view_fmt, sb, ((size_t)(oy / 4) * bw + ox / 4) * 16, bw * 4, cw, ch, ux, uy, uw, uh,
                         &size);
   float *e = afrc_roundtrip(ex, aw, ah, rate, &asize);
   unsigned long differ = 0, differ_in = 0, n_in = 0;
   int maxd = 0, maxd_ex = 0;
   for (unsigned y = 0; y < ch; y++)
      for (unsigned x = 0; x < cw; x++) {
         const float *gv = g + ((size_t)y * cw + x) * 4, *ev = e + ((size_t)y * aw + x) * 4;
         const bool in = upd && x >= ux && x < ux + uw && y >= uy && y < uy + uh;
         int d = 0;
         for (unsigned c = 0; c < 4; c++) {
            int gi = (int)floor(gv[c] * 255.0f + 0.5f), ei = (int)floor(ev[c] * 255.0f + 0.5f);
            d = MAX2(d, abs(gi - ei));
            maxd_ex = MAX2(maxd_ex, abs(gi - ex[((size_t)y * aw + x) * 4 + c]));
         }
         n_in += in;
         if (d && in)
            differ_in++;
         else if (d)
            differ++;
         maxd = MAX2(maxd, d);
      }
   printf("  %-28s %4ux%-4u rate %u: %lu texels differ from the harness's AFRC render", label, cw, ch, rate,
          differ + differ_in);
   if (upd)
      printf(" (%lu of the %lu updated)", differ_in, n_in);
   printf(", max %d; max %d off the exact decode; image %.1f KB (%.2f bpp)\n", maxd, maxd_ex, size / 1024.0,
          size * 8.0 / ((double)cw * ch));
   free(g), free(e), free(ex);
   return upd ? differ_in : differ;
}

static unsigned drv_layers(const char *label, VkFormat fmt, const uint8_t *bc, unsigned bw, bool is3d);

/* The images of run_afrc through PanVK's AFRC path (panvk_bcn_lowmem=true),
 * against the measurement's renders; returns the texels that differ where
 * they must not.
 */
static unsigned
run_afrc_driver(const char *name, VkFormat fmt, const uint8_t *bc, unsigned w, unsigned h, bool first)
{
   const size_t bytes = (size_t)(w / 4) * (h / 4) * 16;
   VkDeviceMemory smem;
   void *smap;
   VkBuffer sb = make_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &smem, &smap);
   memcpy(smap, bc, bytes);
   unsigned bad = drv_case(name, fmt, fmt, sb, bc, w / 4, 0, 0, w, h, false);
   if (first) {
      static const unsigned crop[][2] = {{1001, 777}, {1, 1}, {3, 3}, {17, 5}, {33, 65}};
      for (unsigned k = 0; k < 5; k++) {
         unsigned cw = crop[k][0], ch = crop[k][1];
         unsigned ox = MIN2(800, w - ((cw + 3) & ~3u)) & ~3u, oy = MIN2(200, h - ((ch + 3) & ~3u)) & ~3u;
         bad += drv_case("  cropped", fmt, fmt, sb, bc, w / 4, ox, oy, cw, ch, false);
      }
      bad += drv_case("  partial update", fmt, fmt, sb, bc, w / 4, 0, 0, w, h, true);
      bad += drv_case("  partial update, 1001x777", fmt, fmt, sb, bc, w / 4, 0, 0, 1001, 777, true);
      if (fmt == VK_FORMAT_BC7_UNORM_BLOCK)
         bad += drv_case("  BC7_SRGB as BC7_UNORM", VK_FORMAT_BC7_SRGB_BLOCK, fmt, sb, bc, w / 4, 0, 0, w, h,
                         false);
      bad += drv_layers("  2D array", fmt, bc, w / 4, false);
      bad += drv_layers("  3D", fmt, bc, w / 4, true);
   }
   vkDestroyBuffer(dev, sb, NULL);
   vkFreeMemory(dev, smem, NULL);
   return bad;
}

/* Mip levels, layers and 3D slices through the driver: a BC image of
 * 202x138 (2D array of 3 layers, or 3D of 3 slices), 2 levels, each level
 * and layer (slice) its own blocks from the grid bc (bw blocks a row), all
 * layers of a level in one copy (one render, an instance per layer), then a
 * partial copy into layer (slice) 1 of level 0 alone (a render at layer 1
 * of the view for 3D). Every level and layer is compared with
 * afrc_roundtrip() of its exact decode, as drv_case().
 */
static unsigned
drv_layers(const char *label, VkFormat fmt, const uint8_t *bc, unsigned bw, bool is3d)
{
   const unsigned W = 202, H = 138, L = 3, M = 2, rate = drv_rate();
   const unsigned ux = 12, uy = 8, uw = 24, uh = 16;
   /* block offset in the grid of level m, layer l; the update's */
#define GRID_X(m, l) ((l) * 40 + (m) * 7)
#define GRID_Y(m, l) ((m) * 11 + (l) * 5)
   /* layers of level m: a 3D image's slices halve with the level */
#define LAYERS(m) (is3d ? MAX2(L >> (m), 1u) : L)
   const unsigned upd_gx = 100, upd_gy = 60;
   size_t lvl_off[2], bytes = 0;
   for (unsigned m = 0; m < M; m++) {
      lvl_off[m] = bytes;
      bytes += (size_t)LAYERS(m) * DIV_ROUND_UP(MAX2(W >> m, 1), 4) * DIV_ROUND_UP(MAX2(H >> m, 1), 4) * 16;
   }
   const size_t upd_off = bytes;
   bytes += (size_t)(uw / 4) * (uh / 4) * 16;
   VkDeviceMemory smem;
   uint8_t *sp;
   VkBuffer sb = make_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &smem, (void **)&sp);
   for (unsigned m = 0; m < M; m++) {
      const unsigned bx = DIV_ROUND_UP(MAX2(W >> m, 1), 4), by = DIV_ROUND_UP(MAX2(H >> m, 1), 4);
      for (unsigned l = 0; l < LAYERS(m); l++)
         for (unsigned y = 0; y < by; y++)
            memcpy(sp + lvl_off[m] + ((size_t)l * by + y) * bx * 16,
                   bc + ((size_t)(GRID_Y(m, l) + y) * bw + GRID_X(m, l)) * 16, (size_t)bx * 16);
   }
   for (unsigned y = 0; y < uh / 4; y++)
      memcpy(sp + upd_off + (size_t)y * (uw / 4) * 16, bc + ((size_t)(upd_gy + y) * bw + upd_gx) * 16,
             (size_t)(uw / 4) * 16);

   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = is3d ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {W, H, is3d ? L : 1},
      .mipLevels = M,
      .arrayLayers = is3d ? 1 : L,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   VkDeviceMemory imem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, imem, 0));
   VkImageView views[2];
   for (unsigned m = 0; m < M; m++) {
      VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                                  .image = img,
                                  .viewType = is3d ? VK_IMAGE_VIEW_TYPE_3D : VK_IMAGE_VIEW_TYPE_2D_ARRAY,
                                  .format = fmt,
                                  .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, m, 1, 0, is3d ? 1 : L}};
      CHECK(vkCreateImageView(dev, &vi, NULL, &views[m]));
   }
   size_t texels = 0, base[2][3];
   for (unsigned m = 0; m < M; m++)
      for (unsigned l = 0; l < LAYERS(m); l++)
         base[m][l] = texels, texels += (size_t)MAX2(W >> m, 1) * MAX2(H >> m, 1);
   VkDeviceMemory omem;
   float *omap;
   VkBuffer ob = make_buffer(texels * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &omem, (void **)&omap);

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   VkImageMemoryBarrier b = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                             .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                             .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED,
                             .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                             .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .image = img,
                             .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, M, 0, is3d ? 1 : L}};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1,
                        &b);
   for (unsigned m = 0; m < M; m++) {
      VkBufferImageCopy r = {.bufferOffset = lvl_off[m],
                             .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, m, 0, is3d ? 1 : L},
                             .imageExtent = {MAX2(W >> m, 1), MAX2(H >> m, 1), is3d ? LAYERS(m) : 1}};
      vkCmdCopyBufferToImage(cb, sb, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   }
   VkBufferImageCopy u = {.bufferOffset = upd_off,
                          .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, is3d ? 0 : 1, 1},
                          .imageOffset = {ux, uy, is3d ? 1 : 0},
                          .imageExtent = {uw, uh, 1}};
   vkCmdCopyBufferToImage(cb, sb, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &u);
   b.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
   b.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
   b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
   b.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 0, NULL, 0, NULL,
                        1, &b);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, fetch_layer_pipe[is3d]);
   for (unsigned m = 0; m < M; m++)
      for (unsigned l = 0; l < LAYERS(m); l++) {
         VkDescriptorImageInfo dii = {VK_NULL_HANDLE, views[m], VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
         VkDescriptorBufferInfo dbi = {ob, 0, VK_WHOLE_SIZE};
         VkWriteDescriptorSet wr[2] = {
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
             .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &dii},
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
             .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &dbi},
         };
         push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 2, wr);
         int32_t pc[4] = {(int32_t)MAX2(W >> m, 1), (int32_t)MAX2(H >> m, 1), (int32_t)l, (int32_t)base[m][l]};
         vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 16, pc);
         vkCmdDispatch(cb, DIV_ROUND_UP(pc[0], 8), DIV_ROUND_UP(pc[1], 8), 1);
      }
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0,
                        NULL);
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));

   unsigned bad = 0;
   printf("  %-28s %ux%u, %u %s, %u levels, rate %u:", label, W, H, L, is3d ? "slices" : "layers", M, rate);
   for (unsigned m = 0; m < M; m++)
      for (unsigned l = 0; l < LAYERS(m); l++) {
         const unsigned w = MAX2(W >> m, 1), h = MAX2(H >> m, 1), aw = ALIGN_POT(w, 4), ah = ALIGN_POT(h, 4);
         uint8_t *ex = malloc((size_t)aw * ah * 4);
         drv_unpack(fmt, bc, bw, GRID_X(m, l) * 4, GRID_Y(m, l) * 4, aw, ah, ex);
         if (m == 0 && l == 1) {
            uint8_t *up = malloc((size_t)uw * uh * 4);
            drv_unpack(fmt, bc, bw, upd_gx * 4, upd_gy * 4, uw, uh, up);
            for (unsigned y = 0; y < uh; y++)
               memcpy(ex + ((size_t)(uy + y) * aw + ux) * 4, up + (size_t)y * uw * 4, (size_t)uw * 4);
            free(up);
         }
         VkDeviceSize asize;
         float *e = afrc_roundtrip(ex, aw, ah, rate, &asize);
         unsigned differ = 0;
         for (unsigned y = 0; y < h; y++)
            for (unsigned x = 0; x < w; x++)
               for (unsigned c = 0; c < 4; c++) {
                  int gi = (int)floor(omap[(base[m][l] + (size_t)y * w + x) * 4 + c] * 255.0f + 0.5f);
                  int ei = (int)floor(e[((size_t)y * aw + x) * 4 + c] * 255.0f + 0.5f);
                  if (gi != ei) {
                     differ++;
                     break;
                  }
               }
         printf(" L%u/%u %u", m, l, differ);
         bad += differ;
         free(e), free(ex);
      }
   printf(" texels differ; image %.1f KB\n", req.size / 1024.0);
#undef GRID_X
#undef GRID_Y
#undef LAYERS
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   for (unsigned m = 0; m < M; m++)
      vkDestroyImageView(dev, views[m], NULL);
   vkDestroyImage(dev, img, NULL);
   vkFreeMemory(dev, imem, NULL);
   vkDestroyBuffer(dev, sb, NULL);
   vkDestroyBuffer(dev, ob, NULL);
   vkFreeMemory(dev, smem, NULL);
   vkFreeMemory(dev, omem, NULL);
   return bad;
}

static unsigned g_afrc_drv_bad;

static void
run_afrc(const struct image *im, bool first)
{
   unsigned w = im->w, h = im->h, n = w * h;
   printf("\n== AFRC: %s %ux%u\n", im->name, w, h);
   uint8_t *src = malloc((size_t)n * 4), *ex = malloc((size_t)n * 4), *bc = malloc((size_t)n);
   /* luminance as smooth alpha; the cut-out: the darker half transparent */
   unsigned hist[256] = {0}, med = 0;
   for (unsigned p = 0; p < n; p++)
      hist[(unsigned)(lum(im->rgba + 4 * p) * 255)]++;
   for (unsigned acc = 0; med < 255 && (acc += hist[med]) < n / 2; med++)
      ;
   for (unsigned v = 0; v < 4; v++) {
      static const char *names[4] = {"BC7 opaque", "BC7 smooth alpha", "BC3 smooth alpha", "BC2 smooth alpha"};
      memcpy(src, im->rgba, (size_t)n * 4);
      for (unsigned p = 0; p < n; p++)
         src[4 * p + 3] = v == 0 ? 255 : (uint8_t)(lum(im->rgba + 4 * p) * 255);
      if (v < 2) {
         util_format_bptc_rgba_unorm_pack_rgba_8unorm(bc, w * 4, src, w * 4, w, h);
         util_format_bptc_rgba_unorm_unpack_rgba_8unorm(ex, w * 4, bc, w * 4, w, h);
      } else if (v == 2) {
         util_format_dxt5_rgba_pack_rgba_8unorm(bc, w * 4, src, w * 4, w, h);
         util_format_dxt5_rgba_unpack_rgba_8unorm(ex, w * 4, bc, w * 4, w, h);
      } else {
         util_format_dxt3_rgba_pack_rgba_8unorm(bc, w * 4, src, w * 4, w, h);
         util_format_dxt3_rgba_unpack_rgba_8unorm(ex, w * 4, bc, w * 4, w, h);
      }
      if (g_afrc_drv) {
         static const VkFormat fmts[4] = {VK_FORMAT_BC7_UNORM_BLOCK, VK_FORMAT_BC7_UNORM_BLOCK,
                                          VK_FORMAT_BC3_UNORM_BLOCK, VK_FORMAT_BC2_UNORM_BLOCK};
         g_afrc_drv_bad += run_afrc_driver(names[v], fmts[v], bc, w, h, first && v != 0);
         continue;
      }
      afrc_case(names[v], ex, src, w, h, v != 0);
      if (first && v == 0) {
         /* edges: sizes that are no multiple of the clumps or tiles */
         static const unsigned crop[][2] = {{1001, 777}, {1, 1}, {3, 3}, {17, 5}, {33, 65}};
         for (unsigned k = 0; k < 5; k++) {
            unsigned cw = crop[k][0], ch = crop[k][1], ox = MIN2(800, w - cw), oy = MIN2(200, h - ch);
            uint8_t *c = malloc((size_t)cw * ch * 4), *cs = malloc((size_t)cw * ch * 4);
            for (unsigned y = 0; y < ch; y++) {
               memcpy(c + (size_t)y * cw * 4, ex + ((size_t)(y + oy) * w + ox) * 4, (size_t)cw * 4);
               memcpy(cs + (size_t)y * cw * 4, src + ((size_t)(y + oy) * w + ox) * 4, (size_t)cw * 4);
            }
            afrc_case("BC7 opaque, cropped", c, cs, cw, ch, false);
            free(c), free(cs);
         }
         static const unsigned rates[] = {0, 2, 3, 4};
         for (unsigned r = 0; r < 4; r++)
            afrc_time(ex, w, h, rates[r]);
      }
   }
   /* cut-out alpha (foliage): binary alpha, BC3 */
   memcpy(src, im->rgba, (size_t)n * 4);
   for (unsigned p = 0; p < n; p++)
      src[4 * p + 3] = (unsigned)(lum(im->rgba + 4 * p) * 255) > med ? 255 : 0;
   util_format_dxt5_rgba_pack_rgba_8unorm(bc, w * 4, src, w * 4, w, h);
   util_format_dxt5_rgba_unpack_rgba_8unorm(ex, w * 4, bc, w * 4, w, h);
   if (g_afrc_drv)
      g_afrc_drv_bad += run_afrc_driver("BC3 cut-out alpha", VK_FORMAT_BC3_UNORM_BLOCK, bc, w, h, false);
   else
      afrc_case("BC3 cut-out alpha", ex, src, w, h, true);
   free(src), free(ex), free(bc);
}

/* ---- the GPU transcoder against lm_bc1_to_astc ------------------------ */

static VkImage
tc_image(bool is3d, VkFormat fmt, unsigned w, unsigned h, unsigned d, VkImageUsageFlags usage, VkDeviceMemory *mem,
         VkImageView *view)
{
   VkImageCreateInfo ii = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      .imageType = is3d ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D,
      .format = fmt,
      .extent = {w, h, is3d ? d : 1},
      .mipLevels = 1,
      .arrayLayers = is3d ? 1 : d,
      .samples = VK_SAMPLE_COUNT_1_BIT,
      .tiling = VK_IMAGE_TILING_OPTIMAL,
      .usage = usage,
   };
   VkImage img;
   CHECK(vkCreateImage(dev, &ii, NULL, &img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, img, &req);
   *mem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, img, *mem, 0));
   VkImageViewCreateInfo vi = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      .image = img,
      .viewType = is3d ? VK_IMAGE_VIEW_TYPE_3D : VK_IMAGE_VIEW_TYPE_2D_ARRAY,
      .format = fmt,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, is3d ? 1 : d},
   };
   CHECK(vkCreateImageView(dev, &vi, NULL, view));
   return img;
}

static void
tc_barrier(VkCommandBuffer cb, VkImage img, VkImageLayout from, VkImageLayout to, VkAccessFlags sa, VkAccessFlags da,
           VkPipelineStageFlags ss, VkPipelineStageFlags ds)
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
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, VK_REMAINING_ARRAY_LAYERS},
   };
   vkCmdPipelineBarrier(cb, ss, ds, 0, 0, NULL, 0, NULL, 1, &b);
}

/* Runs the transcoder over the region (in blocks; z: layers or slices) of
 * bw x bh x bd blocks; returns the output image's blocks (16 bytes each),
 * zero outside the region.
 */
static uint8_t *
tc_run(bool is3d, bool alpha, const uint8_t *blocks, unsigned bw, unsigned bh, unsigned bd, const int off[3],
       const int ext[3])
{
   VkDeviceMemory sm, dm, ub_m, rb_m;
   VkImageView sv, dv;
   VkImage src = tc_image(is3d, VK_FORMAT_R32G32_UINT, bw, bh, bd,
                          VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &sm, &sv);
   VkImage dst = tc_image(is3d, VK_FORMAT_R32G32B32A32_UINT, bw, bh, bd,
                          VK_IMAGE_USAGE_STORAGE_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT |
                             VK_IMAGE_USAGE_TRANSFER_DST_BIT,
                          &dm, &dv);
   size_t n = (size_t)bw * bh * bd;
   void *um, *rm;
   VkBuffer ub = make_buffer(n * 8, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &ub_m, &um);
   VkBuffer rb = make_buffer(n * 16, VK_BUFFER_USAGE_TRANSFER_DST_BIT, &rb_m, &rm);
   memcpy(um, blocks, n * 8);

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   tc_barrier(cb, src, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 0,
              VK_ACCESS_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   tc_barrier(cb, dst, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, 0, VK_ACCESS_TRANSFER_WRITE_BIT,
              VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, is3d ? 1 : bd},
                          .imageExtent = {bw, bh, is3d ? bd : 1}};
   vkCmdCopyBufferToImage(cb, ub, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   VkClearColorValue zero = {{0}};
   VkImageSubresourceRange all = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, VK_REMAINING_ARRAY_LAYERS};
   vkCmdClearColorImage(cb, dst, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &all);
   tc_barrier(cb, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
              VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
              VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   tc_barrier(cb, dst, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL, VK_ACCESS_TRANSFER_WRITE_BIT,
              VK_ACCESS_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, tc_pipe[alpha][is3d]);
   VkDescriptorImageInfo si = {VK_NULL_HANDLE, sv, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorImageInfo di = {VK_NULL_HANDLE, dv, VK_IMAGE_LAYOUT_GENERAL};
   VkWriteDescriptorSet w[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &si},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, .pImageInfo = &di},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, tc_pl, 0, 2, w);
   /* texels, as vk_texcompress_bcn pushes them */
   int32_t regs[8] = {off[0] * 4, off[1] * 4, off[2], 0, ext[0] * 4, ext[1] * 4, ext[2], 0};
   vkCmdPushConstants(cb, tc_pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 32, regs);
   vkCmdDispatch(cb, (regs[4] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, (regs[5] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, ext[2]);
   tc_barrier(cb, dst, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, VK_ACCESS_SHADER_WRITE_BIT,
              VK_ACCESS_TRANSFER_READ_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   vkCmdCopyImageToBuffer(cb, dst, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, rb, 1, &r);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0, NULL);
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo sub = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &sub, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   uint8_t *out = malloc(n * 16);
   memcpy(out, rm, n * 16);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyBuffer(dev, ub, NULL);
   vkDestroyBuffer(dev, rb, NULL);
   vkFreeMemory(dev, ub_m, NULL);
   vkFreeMemory(dev, rb_m, NULL);
   vkDestroyImageView(dev, sv, NULL);
   vkDestroyImageView(dev, dv, NULL);
   vkDestroyImage(dev, src, NULL);
   vkDestroyImage(dev, dst, NULL);
   vkFreeMemory(dev, sm, NULL);
   vkFreeMemory(dev, dm, NULL);
   return out;
}

/* GPU time of the transcoder alone (timestamps around each dispatch) on
 * bw x bh blocks of one layer: median and best of reps dispatches, in ms.
 */
static void
tc_time(const char *label, bool alpha, const uint8_t *blocks, unsigned bw, unsigned bh)
{
   /* warm-up dispatches first: the GPU clock ramps up under load */
   const unsigned reps = 24, warm = 16;
   VkDeviceMemory sm, dm, ub_m;
   VkImageView sv, dv;
   VkImage src = tc_image(false, VK_FORMAT_R32G32_UINT, bw, bh, 1,
                          VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &sm, &sv);
   VkImage dst = tc_image(false, VK_FORMAT_R32G32B32A32_UINT, bw, bh, 1, VK_IMAGE_USAGE_STORAGE_BIT, &dm, &dv);
   size_t n = (size_t)bw * bh;
   void *um;
   VkBuffer ub = make_buffer(n * 8, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, &ub_m, &um);
   memcpy(um, blocks, n * 8);
   VkQueryPoolCreateInfo qi = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
                               .queryType = VK_QUERY_TYPE_TIMESTAMP,
                               .queryCount = 2 * reps};
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &qi, NULL, &qp));

   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                      VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   vkCmdResetQueryPool(cb, qp, 0, 2 * reps);
   tc_barrier(cb, src, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 0,
              VK_ACCESS_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT);
   VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {bw, bh, 1}};
   vkCmdCopyBufferToImage(cb, ub, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
   tc_barrier(cb, src, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
              VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
              VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   tc_barrier(cb, dst, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL, 0, VK_ACCESS_SHADER_WRITE_BIT,
              VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, tc_pipe[alpha][0]);
   VkDescriptorImageInfo si = {VK_NULL_HANDLE, sv, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
   VkDescriptorImageInfo di = {VK_NULL_HANDLE, dv, VK_IMAGE_LAYOUT_GENERAL};
   VkWriteDescriptorSet w[2] = {
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 0, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &si},
      {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
       .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, .pImageInfo = &di},
   };
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, tc_pl, 0, 2, w);
   int32_t regs[8] = {0, 0, 0, 0, (int)bw * 4, (int)bh * 4, 1, 0};
   vkCmdPushConstants(cb, tc_pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 32, regs);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT,
                         VK_ACCESS_SHADER_WRITE_BIT};
   for (unsigned i = 0; i < warm; i++) {
      vkCmdDispatch(cb, (regs[4] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, (regs[5] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, 1);
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 1, &mb,
                           0, NULL, 0, NULL);
   }
   /* end-of-pipe stamps only (a top-of-pipe stamp does not wait for the
    * work before it here): dispatch i takes stamp i+1 - stamp i
    */
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, 0);
   for (unsigned i = 0; i < reps; i++) {
      vkCmdDispatch(cb, (regs[4] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, (regs[5] + TC_WG_TEXELS - 1) / TC_WG_TEXELS, 1);
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, 0, 1, &mb,
                           0, NULL, 0, NULL);
      vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, qp, i + 1);
   }
   CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo sub = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   CHECK(vkQueueSubmit(queue, 1, &sub, VK_NULL_HANDLE));
   CHECK(vkQueueWaitIdle(queue));
   uint64_t ts[2 * 24];
   CHECK(vkGetQueryPoolResults(dev, qp, 0, reps + 1, (reps + 1) * 8, ts, 8,
                               VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
   VkPhysicalDeviceProperties props;
   vkGetPhysicalDeviceProperties(pdev, &props);
   double ms[24];
   for (unsigned i = 0; i < reps; i++)
      ms[i] = (double)(ts[i + 1] - ts[i]) * props.limits.timestampPeriod / 1e6;
   for (unsigned i = 0; i < reps; i++) /* sort */
      for (unsigned j = i + 1; j < reps; j++)
         if (ms[j] < ms[i]) {
            double t = ms[i];
            ms[i] = ms[j], ms[j] = t;
         }
   printf("  %-34s %ux%u blocks: median %.3f ms, best %.3f ms\n", label, bw, bh, ms[reps / 2], ms[0]);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
   vkDestroyQueryPool(dev, qp, NULL);
   vkDestroyBuffer(dev, ub, NULL);
   vkFreeMemory(dev, ub_m, NULL);
   vkDestroyImageView(dev, sv, NULL);
   vkDestroyImageView(dev, dv, NULL);
   vkDestroyImage(dev, src, NULL);
   vkDestroyImage(dev, dst, NULL);
   vkFreeMemory(dev, sm, NULL);
   vkFreeMemory(dev, dm, NULL);
}


/* Random BC1 blocks steered at every case of the transcoder: four-colour,
 * three-colour, three-colour with black texels where a pattern isolates
 * them (and its complement), where none does, and all black.
 */
static void
tc_blocks(uint8_t *bc, unsigned n)
{
   for (unsigned i = 0; i < n; i++) {
      uint8_t *b = bc + 8 * i;
      make_block(BC1_RGBA, i, b);
      unsigned sel = i % 6;
      if (sel < 2)
         continue; /* as generated (both modes, ties, c0 == c1) */
      uint16_t c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
      if (c0 > c1) /* three-colour mode */
         b[0] = c1, b[1] = c1 >> 8, b[2] = c0, b[3] = c0 >> 8;
      if (sel == 5 && (i / 6) % 2) {
         /* c0 near or at black: black texels on the line cost little or
          * nothing, the search's rare paths
          */
         c1 = b[2] | b[3] << 8;
         uint16_t dk = rnd8() % 3 ? (rnd8() & 1) << 11 | (rnd8() & 1) << 5 | (rnd8() & 1) : 0;
         dk = dk < c1 ? dk : c1;
         b[0] = dk, b[1] = dk >> 8;
      }
      uint32_t ind = b[4] | b[5] << 8 | b[6] << 16 | (uint32_t)b[7] << 24, black;
      if (sel == 2) {
         black = lm_part_mask[(rnd8() << 2 | rnd8() >> 6) & 1023];
         if (rnd8() & 1)
            black = ~black & 0xffff;
      } else if (sel == 3) {
         black = 0xffff;
      } else {
         black = (rnd8() | rnd8() << 8) & (sel == 4 ? 0xffff : rnd8() | rnd8() << 8);
      }
      for (unsigned t = 0; t < 16; t++) {
         unsigned v = (ind >> (2 * t)) & 3;
         if (black >> t & 1)
            v = 3;
         else if (v == 3)
            v = rnd8() % 3;
         ind = (ind & ~(3u << (2 * t))) | v << (2 * t);
      }
      b[4] = ind, b[5] = ind >> 8, b[6] = ind >> 16, b[7] = ind >> 24;
   }
}

/* Which part of the transcoder's search settles a BC1_RGB block (0: no
 * search): 1 the candidates holding every black texel, 2 those missing one
 * more, 3 all (black texels on the line cost at least 2 e3l more, or
 * nothing).
 */
static unsigned
tc_level(const uint8_t *b)
{
   uint8_t pal[4][4];
   unsigned idx[16], blk = 0, mk[3] = {0};
   bool four;
   lm_bc1_palette(b, false, pal, idx, &four);
   for (unsigned t = 0; t < 16; t++) {
      if (idx[t] == 3)
         blk |= 1u << t;
      else
         mk[idx[t]] |= 1u << t;
   }
   if (four || !blk || blk == 0xffff)
      return 0;
   for (unsigned s = 0; s < 1024; s++)
      if (lm_part_mask[s] == blk || (~lm_part_mask[s] & 0xffff) == blk)
         return 0;
   unsigned e3l = ~0u, D[3][3];
   for (unsigned k = 0; k < 3; k++)
      e3l = MIN2(e3l, lm_err4(pal[k], pal[3]));
   for (unsigned x = 0; x < 3; x++) {
      uint8_t mid[4];
      for (unsigned ch = 0; ch < 4; ch++)
         mid[ch] = (pal[3][ch] + pal[x][ch] + 1) >> 1;
      for (unsigned k = 0; k < 3; k++)
         D[k][x] = MIN2(lm_err4(pal[k], pal[x]), MIN2(lm_err4(pal[k], mid), lm_err4(pal[k], pal[3])));
   }
   unsigned u = ~0u;
   for (unsigned s = 0; s < 1024; s++)
      for (unsigned bp = 0; bp < 2; bp++) {
         unsigned B = bp ? lm_part_mask[s] : ~lm_part_mask[s] & 0xffff;
         if (blk & ~B)
            continue;
         unsigned n[3];
         for (unsigned k = 0; k < 3; k++)
            n[k] = __builtin_popcount(mk[k] & B);
         for (unsigned x = 0; x < 3; x++)
            u = MIN2(u, n[0] * D[0][x] + n[1] * D[1][x] + n[2] * D[2][x]);
      }
   return u < e3l ? 1 : e3l && u / e3l == 1 ? 2 : 3;
}

/* Every output block of the GPU transcoder against the CPU reference, both
 * BC1 kinds, 2D array and 3D, the whole image and a region at an offset.
 */
static unsigned
run_transcoder_size(unsigned bw, unsigned bh, unsigned bd, unsigned parts)
{
   const unsigned n = bw * bh * bd;
   uint8_t *bc = malloc((size_t)n * 8);
   unsigned bad_total = 0;
   tc_blocks(bc, n);
   printf("\n== GPU transcoder (Mesa's bcn_bc1_astc) against lm_bc1_to_astc, %ux%ux%u blocks\n", bw, bh, bd);
   for (unsigned alpha = 0; alpha < 2; alpha++)
      for (unsigned is3d = 0; is3d < 2; is3d++)
         for (unsigned part = 0; part < parts; part++) {
            int off[3] = {0, 0, 0}, ext[3] = {bw, bh, bd};
            if (part) {
               off[0] = 5, off[1] = 9, off[2] = 1, ext[0] = 40, ext[1] = bh - 9, ext[2] = 2;
            }
            uint8_t *got = tc_run(is3d, alpha, bc, bw, bh, bd, off, ext);
            struct lm_stats st = {0};
            unsigned bad = 0, checked = 0, lev[4] = {0};
            for (unsigned z = 0; z < bd; z++)
               for (unsigned y = 0; y < bh; y++)
                  for (unsigned x = 0; x < bw; x++) {
                     size_t i = ((size_t)z * bh + y) * bw + x;
                     bool in = (int)x >= off[0] && (int)x < off[0] + ext[0] && (int)y >= off[1] &&
                               (int)y < off[1] + ext[1] && (int)z >= off[2] && (int)z < off[2] + ext[2];
                     uint8_t want[16] = {0}, model[16][4];
                     if (in) {
                        lm_bc1_to_astc(bc + 8 * i, alpha, want, model, &st);
                        if (!alpha)
                           lev[tc_level(bc + 8 * i)]++;
                        checked++;
                     }
                     if (memcmp(got + 16 * i, want, 16)) {
                        if (++bad <= 3) {
                           printf("   block (%u,%u,%u) %s: got", x, y, z, in ? "in" : "outside");
                           for (unsigned k = 0; k < 16; k++)
                              printf(" %02x", got[16 * i + k]);
                           printf("\n                      want");
                           for (unsigned k = 0; k < 16; k++)
                              printf(" %02x", want[k]);
                           printf("\n");
                        }
                     }
                  }
            printf(" %s %s %s: %u wrong of %u blocks (four %lu, three %lu, 2-partition %lu, black alone %lu, "
                   "all black %lu)\n",
                   alpha ? "BC1_RGBA" : "BC1_RGB", is3d ? "3D" : "2D array", part ? "region" : "whole", bad,
                   bw * bh * bd, st.four, st.three, st.black_2p, st.black_cem4, st.black_all);
            if (!alpha)
               printf("   search settled by: covering %u, one miss %u, all %u\n", lev[1], lev[2], lev[3]);
            (void)checked;
            bad_total += bad;
            free(got);
         }
   free(bc);
   return bad_total;
}

/* The main check (61x37x3, whole and a region at an offset), then edge
 * sizes: partial workgroups and partial subgroups of the dispatch (one
 * block, a row, a column, one workgroup and one more block each way).
 */
static unsigned
run_transcoder(void)
{
   static const unsigned sz[][3] = {{1, 1, 1}, {17, 1, 1}, {1, 19, 2}, {16, 16, 1}, {17, 17, 1}, {33, 65, 2}};
   unsigned bad = run_transcoder_size(61, 37, 3, 2);
   for (unsigned i = 0; i < sizeof(sz) / sizeof(sz[0]); i++)
      bad += run_transcoder_size(sz[i][0], sz[i][1], sz[i][2], 1);
   return bad;
}

/* "sgprobe": bcn_bc1_astc's subgroup assumptions on the device: the
 * reported sizes, then bcn_psnr_sgprobe.comp (the transcoder's workgroup)
 * over several dispatch sizes: every subgroup whole, one size.
 */
static unsigned
run_sgprobe(void)
{
   VkPhysicalDeviceSubgroupSizeControlProperties sc = {
      VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_SIZE_CONTROL_PROPERTIES};
   VkPhysicalDeviceSubgroupProperties sp = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_PROPERTIES, &sc};
   VkPhysicalDeviceProperties2 p2 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, &sp};
   vkGetPhysicalDeviceProperties2(pdev, &p2);
   printf("\n== subgroups: size %u, min %u, max %u, required-size stages 0x%x, compute ops 0x%x (stages 0x%x)\n",
          sp.subgroupSize, sc.minSubgroupSize, sc.maxSubgroupSize, sc.requiredSubgroupSizeStages,
          sp.supportedOperations, sp.supportedStages);
   unsigned bad = 0;
   const VkSubgroupFeatureFlags need =
      VK_SUBGROUP_FEATURE_BASIC_BIT | VK_SUBGROUP_FEATURE_ARITHMETIC_BIT | VK_SUBGROUP_FEATURE_BALLOT_BIT |
      VK_SUBGROUP_FEATURE_SHUFFLE_BIT;
   if ((sp.supportedOperations & need) != need || !(sp.supportedStages & VK_SHADER_STAGE_COMPUTE_BIT)) {
      printf("  missing subgroup operations the transcoder needs\n");
      bad++;
   }

   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, sizeof(bcn_psnr_sgprobe_spv),
                                  bcn_psnr_sgprobe_spv};
   VkShaderModule mod;
   CHECK(vkCreateShaderModule(dev, &mi, NULL, &mod));
   VkComputePipelineCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, mod, "main"},
      .layout = pl,
   };
   VkPipeline pipe;
   CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, &pipe));
   vkDestroyShaderModule(dev, mod, NULL);
   VkDeviceMemory bm;
   uint32_t *o;
   VkBuffer buf = make_buffer(64, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &bm, (void **)&o);
   static const uint32_t g[][3] = {{1, 1, 1}, {1, 2, 3}, {3, 5, 2}, {17, 9, 3}, {32, 32, 1}, {128, 128, 1}};
   for (unsigned i = 0; i < sizeof(g) / sizeof(g[0]); i++) {
      uint32_t init[6] = {~0u, 0, 0, 0, 0, 0};
      memcpy(o, init, sizeof(init));
      VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                         VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
      VkCommandBuffer cb;
      CHECK(vkAllocateCommandBuffers(dev, &cai, &cb));
      VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
      CHECK(vkBeginCommandBuffer(cb, &bi));
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
      VkDescriptorBufferInfo dbi = {buf, 0, VK_WHOLE_SIZE};
      VkWriteDescriptorSet w = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1,
                                .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &dbi};
      push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &w);
      vkCmdDispatch(cb, g[i][0], g[i][1], g[i][2]);
      VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_SHADER_WRITE_BIT,
                            VK_ACCESS_HOST_READ_BIT};
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL,
                           0, NULL);
      CHECK(vkEndCommandBuffer(cb));
      VkSubmitInfo sub = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
      CHECK(vkQueueSubmit(queue, 1, &sub, VK_NULL_HANDLE));
      CHECK(vkQueueWaitIdle(queue));
      vkFreeCommandBuffers(dev, pool, 1, &cb);
      uint32_t want = g[i][0] * g[i][1] * g[i][2] * 256;
      bool ok = o[0] == o[1] && o[0] == sp.subgroupSize && !o[2] && !o[3] && o[5] == want;
      printf("  %3ux%3ux%u workgroups: size %u..%u, partial subgroups %u, wrong count %u, other lane layout %u, "
             "invocations %u of %u: %s\n",
             g[i][0], g[i][1], g[i][2], o[0], o[1], o[2], o[3], o[4], o[5], want, ok ? "ok" : "WRONG");
      bad += !ok;
   }
   vkDestroyPipeline(dev, pipe, NULL);
   vkDestroyBuffer(dev, buf, NULL);
   vkFreeMemory(dev, bm, NULL);
   return bad;
}

/* "tcbench": what the transcoder's blocks need, as percentages: one
 * partition (four colours, three without black, all black), pure (a pattern
 * fits the black texels), and the search, with for those the mean number of
 * candidates holding every black texel, the mean of the busiest of 16 lanes
 * (candidate i on lane i % 16, the shader's split), and for BC1_RGB how many
 * the covering candidates do not settle.
 */
static void
tc_hist(const char *label, bool alpha, const uint8_t *bc, size_t n)
{
   static uint16_t cand[1024];
   static unsigned ncand;
   if (!ncand) {
      static uint8_t seen[65536];
      for (unsigned s = 0; s < 1024; s++)
         for (int bp = 1; bp >= 0; bp--) {
            unsigned B = bp ? lm_part_mask[s] : ~lm_part_mask[s] & 0xffff;
            if (!seen[B])
               seen[B] = 1, cand[ncand++] = B;
         }
   }
   unsigned long one = 0, pure = 0, hard = 0, cov = 0, lanemax = 0, deeper = 0;
   for (size_t i = 0; i < n; i++) {
      const uint8_t *b = bc + 8 * i;
      uint8_t pal[4][4];
      unsigned idx[16], blk = 0;
      bool four;
      lm_bc1_palette(b, alpha, pal, idx, &four);
      for (unsigned t = 0; t < 16; t++)
         if (!four && idx[t] == 3)
            blk |= 1u << t;
      if (four || !blk || blk == 0xffff) {
         one++;
         continue;
      }
      bool p = false;
      for (unsigned c = 0; c < ncand && !p; c++)
         p = cand[c] == blk;
      if (p) {
         pure++;
         continue;
      }
      hard++;
      unsigned lanes[16] = {0}, m = 0;
      for (unsigned c = 0; c < ncand; c++)
         if (!(blk & ~cand[c]))
            cov++, lanes[c % 16]++;
      for (unsigned l = 0; l < 16; l++)
         m = lanes[l] > m ? lanes[l] : m;
      lanemax += m;
      if (!alpha && tc_level(b) > 1)
         deeper++;
   }
   printf("  %-36s %zu blocks: one partition %.1f %%, pure %.1f %%, search %.1f %% (covering candidates %.1f, "
          "busiest lane %.1f; not settled by them %.2f %% of all)\n",
          label, n, 100.0 * one / n, 100.0 * pure / n, 100.0 * hard / n, hard ? (double)cov / hard : 0,
          hard ? (double)lanemax / hard : 0, 100.0 * deeper / n);
}


/* "tcbench" with TC_QUALITY set: the GPU transcoder's output and
 * lm_bc1_to_astc's, each decoded by the Mali, against the exact BC1
 * decode: PSNR over RGB (and alpha), and blocks that differ.
 */
static void
tc_quality(const char *label, bool alpha, const uint8_t *bc, unsigned bw, unsigned bh)
{
   unsigned w = bw * 4, h = bh * 4, nb = bw * bh;
   int off[3] = {0, 0, 0}, ext[3] = {bw, bh, 1};
   uint8_t *got = tc_run(false, alpha, bc, bw, bh, 1, off, ext);
   uint8_t *ref = malloc((size_t)nb * 16);
   struct lm_stats st = {0};
   unsigned diff = 0;
   for (unsigned i = 0; i < nb; i++) {
      uint8_t m[16][4];
      lm_bc1_to_astc(bc + 8 * i, alpha, ref + 16 * i, m, &st);
      diff += memcmp(ref + 16 * i, got + 16 * i, 16) != 0;
   }
   float *gg = gpu_decode(VK_FORMAT_ASTC_4x4_UNORM_BLOCK, got, (size_t)nb * 16, w, h);
   float *gr = gpu_decode(VK_FORMAT_ASTC_4x4_UNORM_BLOCK, ref, (size_t)nb * 16, w, h);
   double se[2] = {0, 0}, maxd[2] = {0, 0};
   unsigned long cnt = 0;
   for (unsigned y = 0; y < h; y++)
      for (unsigned x = 0; x < w; x++) {
         uint8_t ex[4];
         unsigned b = (y / 4) * bw + x / 4, t = (y % 4) * 4 + x % 4, p = y * w + x;
         ref_s3tc_color(bc + 8 * b, t, false, alpha, ex);
         for (unsigned c = 0; c < (alpha ? 4u : 3u); c++) {
            if (c < 3 && alpha && !ex[3])
               continue; /* colour under alpha 0 does not show */
            for (unsigned k = 0; k < 2; k++) {
               double d = floor((k ? gr : gg)[4 * p + c] * 255.0 + 0.5) - ex[c];
               se[k] += d * d;
               maxd[k] = fmax(maxd[k], fabs(d));
            }
            cnt++;
         }
      }
   for (unsigned k = 0; k < 2; k++) {
      double mse = se[k] / cnt;
      printf("  quality %-34s %s: PSNR %6.2f dB, max %3.0f LSB", label, k ? "exact ref" : "this GPU ",
             mse ? 10 * log10(255.0 * 255.0 / mse) : 99.0, maxd[k]);
      if (!k)
         printf(", %u of %u blocks differ from the reference", diff, nb);
      printf("\n");
   }
   free(gg), free(gr), free(got), free(ref);
}



/* Random BC1 blocks (bcn_ref.h's steered generator: every block kind) and
 * blocks of three colours plus black, for the model check.
 */

/* "tcstats": the compiler's statistics of the four transcoder pipelines */
static void
run_tcstats(void)
{
   PFN_vkGetPipelineExecutableStatisticsKHR get_stats =
      (PFN_vkGetPipelineExecutableStatisticsKHR)vkGetDeviceProcAddr(dev, "vkGetPipelineExecutableStatisticsKHR");
   for (unsigned al = 0; al < 2; al++)
      for (unsigned d3 = 0; d3 < 2; d3++) {
         VkPipelineExecutableInfoKHR ei = {VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_INFO_KHR, NULL, tc_pipe[al][d3], 0};
         VkPipelineExecutableStatisticKHR st[64];
         uint32_t n = 64;
         for (unsigned i = 0; i < n; i++)
            st[i] = (VkPipelineExecutableStatisticKHR){.sType = VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_STATISTIC_KHR};
         CHECK(get_stats(dev, &ei, &n, st));
         printf("%s %s:", al ? "BC1_RGBA" : "BC1_RGB", d3 ? "3D" : "2D");
         for (unsigned i = 0; i < n; i++) {
            printf(" %s=", st[i].name);
            switch (st[i].format) {
            case VK_PIPELINE_EXECUTABLE_STATISTIC_FORMAT_BOOL32_KHR:
               printf("%u", st[i].value.b32);
               break;
            case VK_PIPELINE_EXECUTABLE_STATISTIC_FORMAT_INT64_KHR:
               printf("%lld", (long long)st[i].value.i64);
               break;
            case VK_PIPELINE_EXECUTABLE_STATISTIC_FORMAT_UINT64_KHR:
               printf("%llu", (unsigned long long)st[i].value.u64);
               break;
            case VK_PIPELINE_EXECUTABLE_STATISTIC_FORMAT_FLOAT64_KHR:
               printf("%.2f", st[i].value.f64);
               break;
            default:
               break;
            }
         }
         printf("\n");

         /* the internal representations, to tc_ir_<kind>_<name>.txt */
         PFN_vkGetPipelineExecutableInternalRepresentationsKHR get_ir =
            (PFN_vkGetPipelineExecutableInternalRepresentationsKHR)vkGetDeviceProcAddr(
               dev, "vkGetPipelineExecutableInternalRepresentationsKHR");
         VkPipelineExecutableInternalRepresentationKHR ir[8];
         uint32_t nir = 8;
         for (unsigned i = 0; i < nir; i++)
            ir[i] = (VkPipelineExecutableInternalRepresentationKHR){
               .sType = VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_INTERNAL_REPRESENTATION_KHR};
         CHECK(get_ir(dev, &ei, &nir, ir));
         for (unsigned i = 0; i < nir; i++)
            ir[i].pData = malloc(ir[i].dataSize);
         CHECK(get_ir(dev, &ei, &nir, ir));
         for (unsigned i = 0; i < nir; i++) {
            char fn[128];
            snprintf(fn, sizeof(fn), "tc_ir_%s%s_%s.txt", al ? "rgba" : "rgb", d3 ? "3d" : "2d", ir[i].name);
            for (char *c = fn; *c; c++)
               if (*c == ' ' || *c == '/')
                  *c = '_';
            FILE *f = fopen(fn, "w");
            if (f) {
               fwrite(ir[i].pData, 1, ir[i].dataSize ? ir[i].dataSize - 1 : 0, f);
               fclose(f);
            }
            free(ir[i].pData);
         }
      }
}

/* "tcbench": the transcoder's time on a 2048x2048 image (512x512 blocks):
 * steered random blocks (the worst case: most need the pattern search),
 * four-colour blocks only, and the cut-out of each image argument
 */
static void
run_tcbench(void)
{
   const unsigned bw = 512, bh = 512, n = bw * bh;
   uint8_t *bc = malloc((size_t)n * 8);
   printf("\n== transcoder time\n");
   tc_blocks(bc, n);
   tc_hist("steered random, BC1_RGB", false, bc, 65536);
   tc_hist("steered random, BC1_RGBA", true, bc, 65536);
   {
      uint8_t *mb = malloc((size_t)65536 * 8);
      for (unsigned i = 0; i < 65536; i++)
         make_block(BC1_RGB, i, mb + 8 * i);
      tc_hist("bcn_upload bench data, BC1_RGB", false, mb, 65536);
      free(mb);
   }
   tc_time("steered random, BC1_RGB", false, bc, bw, bh);
   tc_time("steered random, BC1_RGBA", true, bc, bw, bh);
   if (tc_want_quality()) {
      tc_quality("steered random, BC1_RGB", false, bc, 256, 256);
      tc_quality("steered random, BC1_RGBA", true, bc, 256, 256);
   }
   for (unsigned i = 0; i < n; i++) {
      uint8_t *b = bc + 8 * i;
      uint16_t c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
      if (c0 < c1)
         b[0] = c1, b[1] = c1 >> 8, b[2] = c0, b[3] = c0 >> 8;
      else if (c0 == c1)
         b[0] ^= 1;
   }
   tc_time("four-colour only, BC1_RGB", false, bc, bw, bh);
   free(bc);
}

static void
run_random(void)
{
   unsigned w = 256, h = 256, nb = w * h / 16;
   uint8_t *bc = malloc((size_t)nb * 8);
   for (unsigned i = 0; i < nb; i++) {
      make_block(BC1_RGBA, i, bc + 8 * i);
      if (i % 3 == 0) { /* three-colour with index 3 in use */
         uint16_t c0 = bc[8 * i] | bc[8 * i + 1] << 8, c1 = bc[8 * i + 2] | bc[8 * i + 3] << 8;
         if (c0 > c1)
            bc[8 * i] = c1, bc[8 * i + 1] = c1 >> 8, bc[8 * i + 2] = c0, bc[8 * i + 3] = c0 >> 8;
         bc[8 * i + 4] |= 3;
      }
   }
   printf("\n== random BC1 blocks %ux%u\n", w, h);
   test_bc1("BC1_RGB random", bc, w, h, false, NULL);
   test_bc1("BC1_RGBA random", bc, w, h, true, NULL);
   free(bc);
}

int
main(int argc, char **argv)
{
   if (argc < 2) {
      fprintf(stderr, "usage: bcn_psnr <device> [random] file.rgba:WxH ...\n");
      return 2;
   }
   int exit_code = 0;
   lm_init();
   /* default: the UNORM8 decode mode the driver's hidden plane will use */
   lm_astc_fp16_mode = getenv("BCN_PSNR_FP16") ? atoi(getenv("BCN_PSNR_FP16")) : 5;
   g_narrow = lm_astc_fp16_mode >= 4; /* the UNORM8 decode mode */
   lm_eac_full = getenv("BCN_EAC_FULL") != NULL;
   init_device(argv[1]);
   for (int a = 2; a < argc; a++) {
      if (!strcmp(argv[a], "transcode")) {
         if (run_transcoder())
            exit_code = 1;
         continue;
      }
      if (!strcmp(argv[a], "afrc")) {
         g_afrc = true;
         continue;
      }
      if (!strcmp(argv[a], "afrc-driver")) {
         g_afrc = g_afrc_drv = true;
         continue;
      }
      if (!strcmp(argv[a], "sgprobe")) {
         if (run_sgprobe())
            exit_code = 1;
         continue;
      }
      if (!strcmp(argv[a], "tcstats")) {
         run_tcstats();
         continue;
      }
      if (!strcmp(argv[a], "tcbench")) {
         g_tcbench = true;
         run_tcbench();
         continue;
      }
      if (!strcmp(argv[a], "random")) {
         run_random();
         continue;
      }
      struct image im = {argv[a]};
      char *colon = strrchr(argv[a], ':');
      if (!colon || sscanf(colon + 1, "%ux%u", &im.w, &im.h) != 2) {
         fprintf(stderr, "bad image argument %s\n", argv[a]);
         return 2;
      }
      *colon = 0;
      FILE *f = fopen(argv[a], "rb");
      if (!f) {
         perror(argv[a]);
         return 2;
      }
      im.rgba = malloc((size_t)im.w * im.h * 4);
      if (fread(im.rgba, 4, (size_t)im.w * im.h, f) != (size_t)im.w * im.h) {
         fprintf(stderr, "%s: short file\n", argv[a]);
         return 2;
      }
      fclose(f);
      const char *base = strrchr(argv[a], '/');
      im.name = base ? base + 1 : argv[a];
      static bool afrc_first = true;
      if (g_afrc)
         run_afrc(&im, afrc_first), afrc_first = false;
      else
         run_image(&im);
      free(im.rgba);
   }
   if (g_afrc_drv) {
      printf("%s: %u texels differ where the driver must match the measurement\n", g_afrc_drv_bad ? "FAIL" : "PASS",
             g_afrc_drv_bad);
      exit_code |= g_afrc_drv_bad != 0;
   }
   return exit_code;
}

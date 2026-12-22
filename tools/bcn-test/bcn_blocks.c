/*
 * What the GPU's texture unit makes of compressed blocks (docs/BCN-2X.md).
 * Needs nothing but Vulkan, our own code.
 *
 *   bcn_blocks <device> spare [blocks-per-planned-layout]
 *     Does the texture unit ignore the bits of an ASTC 4x4 block that belong
 *     to nothing? Every legal layout that has such bits (astc4x4.h: range of
 *     the weights, 1 to 4 partitions, dual plane, endpoint modes) with random
 *     contents, once with zeros and once with random spare bits: UNORM (FP16
 *     and RGBA8 decode mode), sRGB, HDR. The layouts our encoders use get a
 *     million blocks each, the others 4096. The texture unit's texels are
 *     compared with each other and with our own decoder.
 *   bcn_blocks <device> fetch <VkFormat>[:rgba8] <in> <W>x<H> <out>
 *     Raw blocks in, RGBA32F texels out: what lets the PC look at a file of
 *     blocks through the phone's eyes (":rgba8": the ASTC decode mode).
 */

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <vulkan/vulkan.h>

#include "astc4x4.h"
#include "bcn_blocks_cmp_spv.h"
#include "bcn_blocks_fetch_spv.h"

#define CHECK(x)                                                                \
   do {                                                                         \
      VkResult r_ = (x);                                                        \
      if (r_ != VK_SUCCESS) {                                                   \
         fprintf(stderr, "%s:%d: %s = %d\n", __FILE__, __LINE__, #x, r_);       \
         exit(2);                                                               \
      }                                                                         \
   } while (0)

static VkPhysicalDevice pdev;
static VkDevice dev;
static VkQueue queue;
static VkCommandPool pool;
static VkPipelineLayout pl;
static VkPipeline cmp_pipe, fetch_pipe;
static PFN_vkCmdPushDescriptorSetKHR push_desc;

static uint64_t rng = 0x243f6a8885a308d3ull;
static uint64_t
rnd(void)
{
   rng ^= rng << 13, rng ^= rng >> 7, rng ^= rng << 17;
   return rng * 0x2545f4914f6cdd1dull;
}

static VkDeviceMemory
alloc_mem(VkMemoryRequirements req, VkMemoryPropertyFlags want)
{
   VkPhysicalDeviceMemoryProperties p;
   vkGetPhysicalDeviceMemoryProperties(pdev, &p);
   for (uint32_t i = 0; i < p.memoryTypeCount; i++)
      if ((req.memoryTypeBits & (1u << i)) && (p.memoryTypes[i].propertyFlags & want) == want) {
         VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, req.size, i};
         VkDeviceMemory m;
         CHECK(vkAllocateMemory(dev, &ai, NULL, &m));
         return m;
      }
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
   r.m = alloc_mem(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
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

static void
init_device(const char *want)
{
   VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
   VkInstanceCreateInfo ici = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   VkInstance inst;
   CHECK(vkCreateInstance(&ici, NULL, &inst));
   uint32_t n = 8;
   VkPhysicalDevice pds[8];
   VkPhysicalDeviceProperties props;
   CHECK(vkEnumeratePhysicalDevices(inst, &n, pds));
   for (uint32_t i = 0; i < n && !pdev; i++) {
      vkGetPhysicalDeviceProperties(pds[i], &props);
      if (strstr(props.deviceName, want))
         pdev = pds[i];
   }
   if (!pdev) {
      fprintf(stderr, "no device matching \"%s\"\n", want);
      exit(2);
   }
   fprintf(stderr, "device: %s\n", props.deviceName);
   float prio = 1.0f;
   VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, NULL, 0, 0, 1, &prio};
   const char *exts[] = {VK_KHR_PUSH_DESCRIPTOR_EXTENSION_NAME, VK_EXT_ASTC_DECODE_MODE_EXTENSION_NAME};
   VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES,
                                           .textureCompressionASTC_HDR = VK_TRUE};
   VkPhysicalDeviceFeatures feat = {.textureCompressionASTC_LDR = VK_TRUE, .textureCompressionETC2 = VK_TRUE};
   VkDeviceCreateInfo dci = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                             .pNext = &f13,
                             .queueCreateInfoCount = 1,
                             .pQueueCreateInfos = &qci,
                             .enabledExtensionCount = 2,
                             .ppEnabledExtensionNames = exts,
                             .pEnabledFeatures = &feat};
   CHECK(vkCreateDevice(pdev, &dci, NULL, &dev));
   vkGetDeviceQueue(dev, 0, 0, &queue);
   push_desc = (PFN_vkCmdPushDescriptorSetKHR)vkGetDeviceProcAddr(dev, "vkCmdPushDescriptorSetKHR");
   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, NULL, 0, 0};
   CHECK(vkCreateCommandPool(dev, &pci, NULL, &pool));
   VkDescriptorSetLayoutBinding b[3] = {
      {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo di = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                         VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 3, b};
   VkDescriptorSetLayout dsl;
   CHECK(vkCreateDescriptorSetLayout(dev, &di, NULL, &dsl));
   VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 8};
   VkPipelineLayoutCreateInfo pi = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
   CHECK(vkCreatePipelineLayout(dev, &pi, NULL, &pl));
   for (unsigned k = 0; k < 2; k++) {
      VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0,
                                     k ? sizeof(bcn_blocks_fetch_spv) : sizeof(bcn_blocks_cmp_spv),
                                     k ? bcn_blocks_fetch_spv : bcn_blocks_cmp_spv};
      VkShaderModule m;
      CHECK(vkCreateShaderModule(dev, &mi, NULL, &m));
      VkComputePipelineCreateInfo ci = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
                                        .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0,
                                                  VK_SHADER_STAGE_COMPUTE_BIT, m, "main"},
                                        .layout = pl};
      CHECK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &ci, NULL, k ? &fetch_pipe : &cmp_pipe));
   }
}

struct tex {
   VkImage img;
   VkDeviceMemory mem;
   VkImageView view;
   struct buf src;
};

static struct tex
make_tex(VkFormat fmt, bool rgba8, unsigned w, unsigned h, size_t bytes)
{
   struct tex t;
   VkImageCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                           .imageType = VK_IMAGE_TYPE_2D,
                           .format = fmt,
                           .extent = {w, h, 1},
                           .mipLevels = 1,
                           .arrayLayers = 1,
                           .samples = VK_SAMPLE_COUNT_1_BIT,
                           .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
   CHECK(vkCreateImage(dev, &ii, NULL, &t.img));
   VkMemoryRequirements req;
   vkGetImageMemoryRequirements(dev, t.img, &req);
   t.mem = alloc_mem(req, 0);
   CHECK(vkBindImageMemory(dev, t.img, t.mem, 0));
   VkImageViewASTCDecodeModeEXT dm = {VK_STRUCTURE_TYPE_IMAGE_VIEW_ASTC_DECODE_MODE_EXT, NULL,
                                      VK_FORMAT_R8G8B8A8_UNORM};
   VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                               .pNext = rgba8 ? &dm : NULL,
                               .image = t.img,
                               .viewType = VK_IMAGE_VIEW_TYPE_2D,
                               .format = fmt,
                               .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   CHECK(vkCreateImageView(dev, &vi, NULL, &t.view));
   t.src = make_buffer(bytes, VK_BUFFER_USAGE_TRANSFER_SRC_BIT);
   return t;
}

static void
free_tex(struct tex *t)
{
   vkDestroyImageView(dev, t->view, NULL);
   vkDestroyImage(dev, t->img, NULL);
   vkFreeMemory(dev, t->mem, NULL);
   free_buffer(&t->src);
}

/* uploads t[0..n-1] from their buffers, then runs pipe over w x h */
static void
run(struct tex *t, unsigned n, VkPipeline pipe, VkBuffer out, unsigned w, unsigned h)
{
   VkCommandBufferAllocateInfo ai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool,
                                     VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &ai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   CHECK(vkBeginCommandBuffer(cb, &bi));
   for (unsigned pass = 0; pass < 2; pass++) {
      for (unsigned i = 0; i < n; i++) {
         VkImageMemoryBarrier b = {
            .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            .srcAccessMask = pass ? VK_ACCESS_TRANSFER_WRITE_BIT : 0,
            .dstAccessMask = pass ? VK_ACCESS_SHADER_READ_BIT : VK_ACCESS_TRANSFER_WRITE_BIT,
            .oldLayout = pass ? VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL : VK_IMAGE_LAYOUT_UNDEFINED,
            .newLayout = pass ? VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL : VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
            .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
            .image = t[i].img,
            .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
         };
         vkCmdPipelineBarrier(cb, pass ? VK_PIPELINE_STAGE_TRANSFER_BIT : VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
                              pass ? VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT : VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0,
                              NULL, 0, NULL, 1, &b);
         if (!pass) {
            VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}};
            vkCmdCopyBufferToImage(cb, t[i].src.b, t[i].img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r);
         }
      }
   }
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
   VkDescriptorImageInfo di[2];
   VkDescriptorBufferInfo db = {out, 0, VK_WHOLE_SIZE};
   VkWriteDescriptorSet wr[3];
   for (unsigned i = 0; i < 2; i++) {
      di[i] = (VkDescriptorImageInfo){VK_NULL_HANDLE, t[i < n ? i : 0].view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
      wr[i] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                                     .dstBinding = i,
                                     .descriptorCount = 1,
                                     .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
                                     .pImageInfo = &di[i]};
   }
   wr[2] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                                  .dstBinding = 2,
                                  .descriptorCount = 1,
                                  .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
                                  .pBufferInfo = &db};
   push_desc(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 3, wr);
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
   vkFreeCommandBuffers(dev, pool, 1, &cb);
}

/* ---- spare ----------------------------------------------------------------- */

static float
half_to_float(unsigned h)
{
   unsigned e = (h >> 10) & 31, m = h & 1023;
   return e ? ldexpf(1024 + m, (int)e - 25) : ldexpf(m, -24);
}

/* what the UNORM view gives in the default FP16 decode mode: the 16-bit
 * value over 65536, cut to 11 significant bits; 65535 is 1.0
 */
static float
unorm16_to_float(unsigned c)
{
   if (c == 65535)
      return 1.0f;
   if (!c)
      return 0.0f;
   int e = 31 - __builtin_clz(c), drop = e > 10 ? e - 10 : 0;
   /* below 2^-14 the half is a subnormal with a step of 2^-24 */
   return ldexpf((float)((c >> drop) << drop), -16);
}

enum { V_FP16, V_RGBA8, V_SRGB, V_HDR, VIEWS };
static const char *const view_name[VIEWS] = {"UNORM", "UNORM rgba8", "SRGB", "SFLOAT"};
static const VkFormat view_fmt[VIEWS] = {VK_FORMAT_ASTC_4x4_UNORM_BLOCK, VK_FORMAT_ASTC_4x4_UNORM_BLOCK,
                                         VK_FORMAT_ASTC_4x4_SRGB_BLOCK, VK_FORMAT_ASTC_4x4_SFLOAT_BLOCK};

struct total {
   unsigned long layouts, blocks, spare_differ, model_differ;
};

static void
spare_layout(const struct a4_layout *l, unsigned side, struct total *tot)
{
   bool hdr = false;
   for (unsigned p = 0; p < l->parts; p++)
      hdr |= a4_cem_hdr(l->cem[p]);
   unsigned bw = side, bh = side, w = bw * 4, h = bh * 4;
   size_t n = (size_t)bw * bh;
   a4_u128 *zero = malloc(n * 16), *fill = malloc(n * 16);
   for (size_t i = 0; i < n; i++) {
      uint8_t code[18], wt[32];
      for (unsigned k = 0; k < l->nvals; k++)
         code[k] = rnd() % a4_ranges[l->crange].levels;
      for (unsigned k = 0; k < l->nweights; k++)
         wt[k] = (rnd() >> 7) % a4_ranges[l->wrange].levels;
      a4_u128 s = (a4_u128)rnd() << 64 | rnd();
      unsigned seed = rnd() & 1023, ccs = rnd() & 3;
      zero[i] = a4_write(l, seed, ccs, code, wt, 0);
      fill[i] = a4_write(l, seed, ccs, code, wt, s);
   }
   for (unsigned v = 0; v < VIEWS; v++) {
      if (hdr != (v == V_HDR))
         continue;
      struct tex t[2];
      for (unsigned k = 0; k < 2; k++) {
         t[k] = make_tex(view_fmt[v], v == V_RGBA8, w, h, n * 16);
         memcpy(t[k].src.p, k ? fill : zero, n * 16);
      }
      struct buf res = make_buffer(12, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
      uint32_t *r = res.p;
      r[0] = r[1] = 0, r[2] = ~0u;
      run(t, 2, cmp_pipe, res.b, w, h);
      unsigned long model = 0;
      long ex = -1;
      if (r[0] != w * h)
         printf("  !! only %u of %u texels compared\n", r[0], w * h);
      /* our decoder against the texture unit, on up to 65536 blocks */
      unsigned mh = bh < 65536 / bw ? bh : 65536 / bw;
      struct buf tx = make_buffer((size_t)w * h * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
      run(&t[1], 1, fetch_pipe, tx.b, w, h);
      const float *f = tx.p;
      for (unsigned by = 0; by < mh; by++)
         for (unsigned bx = 0; bx < bw; bx++) {
            uint16_t o[16][4];
            unsigned hm;
            bool ok = a4_decode(fill[by * bw + bx], v == V_RGBA8 ? A4_UNORM8 : v == V_SRGB ? A4_SRGB : A4_RAW16, o, &hm);
            for (unsigned i = 0; i < 16; i++) {
               const float *g = &f[4 * ((size_t)(by * 4 + (i >> 2)) * w + bx * 4 + (i & 3))];
               bool bad = !ok;
               for (unsigned c = 0; c < 4; c++) {
                  float want;
                  if (v == V_HDR && c == 3 && l->cem[0] == 14)
                     want = unorm16_to_float(o[i][c]);
                  else if (v == V_HDR)
                     want = half_to_float(a4_lns_to_half(o[i][c]));
                  else if (v == V_FP16)
                     want = unorm16_to_float(o[i][c]);
                  else if (v == V_SRGB && c < 3) {
                     double s = o[i][c] / 255.0;
                     want = s <= 0.04045 ? s / 12.92 : pow((s + 0.055) / 1.055, 2.4);
                     bad |= fabsf(g[c] - want) > 0.0025f * want + 0.0002f;
                     continue;
                  } else
                     want = o[i][c] / 255.0f;
                  bad |= fabsf(g[c] - want) > (v == V_RGBA8 || v == V_SRGB ? 1e-4f : 0.0f);
               }
               model += bad;
               if (bad && ex < 0)
                  ex = (by * bw + bx) * 16l + i;
            }
         }
      tot->spare_differ += r[1], tot->model_differ += model, tot->blocks += n, tot->layouts++;
      if (r[1] || model || side > 64) {
         printf("  %2u weights levels, %u part, %s, CEM", a4_ranges[l->wrange].levels, l->parts, l->dual ? "dual" : "one plane");
         for (unsigned p = 0; p < l->parts; p++)
            printf(" %u", l->cem[p]);
         printf(", colours %u, %u spare, %s: %zu blocks, %u texels differ, %lu against our decoder", a4_ranges[l->crange].levels,
                l->spare_bits, view_name[v], n, r[1], model);
         if (ex >= 0) {
            uint16_t o[16][4];
            a4_decode(fill[ex / 16], v == V_RGBA8 ? A4_UNORM8 : v == V_SRGB ? A4_SRGB : A4_RAW16, o, NULL);
            unsigned bx = (ex / 16) % bw, by = (ex / 16) / bw, i = ex % 16;
            const float *g = &f[4 * ((size_t)(by * 4 + (i >> 2)) * w + bx * 4 + (i & 3))];
            printf(" (e.g. got %g %g %g %g, ours %u %u %u %u)", g[0], g[1], g[2], g[3], o[i][0], o[i][1], o[i][2], o[i][3]);
         }
         printf("\n");
         fflush(stdout);
      }
      free_buffer(&tx);
      free_buffer(&res);
      free_tex(&t[0]);
      free_tex(&t[1]);
   }
   free(zero);
   free(fill);
}

static int
spare(unsigned planned_blocks)
{
   unsigned side = 1;
   while (side * side < planned_blocks)
      side <<= 1;
   /* the layouts the encoders use or may use: weights range, dual, CEMs */
   static const struct {
      const char *what;
      uint8_t wr, dual, parts, cem[2];
   } planned[] = {
      {"BC1, four colours", 2, 0, 1, {8}},
      {"BC1, three colours", 1, 0, 1, {8}},
      {"BC1, all black", 1, 0, 1, {4}},
      {"BC1, black alone", 1, 0, 2, {4, 8}},
      {"BC1, black alone", 1, 0, 2, {8, 4}},
      {"BC1, black mixed in", 1, 1, 1, {12}},
      {"BC4, 8 levels", 5, 0, 1, {0}},
      {"BC4, 20 levels", 9, 0, 1, {0}},
      {"BC4, 32 levels", 11, 0, 1, {0}},
      {"BC4, two lines", 8, 0, 2, {0, 0}},
   };
   struct total a = {0}, b = {0};
   printf("layouts of the reversible encoders, %u blocks each:\n", side * side);
   for (unsigned i = 0; i < sizeof(planned) / sizeof(planned[0]); i++) {
      struct a4_layout l = {.wrange = planned[i].wr, .dual = planned[i].dual, .parts = planned[i].parts};
      memcpy(l.cem, planned[i].cem, 2);
      if (!a4_layout_init(&l) || !l.spare_bits) {
         printf("  %s: no legal layout with spare bits\n", planned[i].what);
         continue;
      }
      printf(" %s\n", planned[i].what);
      spare_layout(&l, side, &a);
   }
   printf("planned: %lu runs, %lu blocks, texels that differ with spare bits set: %lu; against our decoder: %lu\n\n",
          a.layouts, a.blocks, a.spare_differ, a.model_differ);
   /* everything else that is legal, equal endpoint modes in every partition */
   for (unsigned wr = 0; wr < A4_WEIGHT_RANGES; wr++)
      for (unsigned d = 0; d < 2; d++)
         for (unsigned parts = 1; parts <= 4; parts++)
            for (unsigned cem = 0; cem < 16; cem++) {
               struct a4_layout l = {.wrange = wr, .dual = d, .parts = parts, .cem = {cem, cem, cem, cem}};
               if (a4_layout_init(&l) && l.spare_bits)
                  spare_layout(&l, 64, &b);
            }
   printf("every legal layout with spare bits: %lu runs, %lu blocks, texels that differ with spare bits set: %lu; "
          "against our decoder: %lu\n",
          b.layouts, b.blocks, b.spare_differ, b.model_differ);
   return a.spare_differ || b.spare_differ;
}

int
main(int argc, char **argv)
{
   if (argc < 3)
      return 1;
   a4_init();
   init_device(argv[1]);
   if (!strcmp(argv[2], "spare"))
      return spare(argc > 3 ? atoi(argv[3]) : 1 << 20);
   if (!strcmp(argv[2], "fetch") && argc == 7) {
      unsigned w, h;
      if (sscanf(argv[5], "%ux%u", &w, &h) != 2)
         return 1;
      FILE *f = fopen(argv[4], "rb");
      if (!f)
         return perror(argv[4]), 1;
      fseek(f, 0, SEEK_END);
      size_t n = ftell(f);
      rewind(f);
      struct tex t = make_tex(atoi(argv[3]), strstr(argv[3], ":rgba8") != NULL, w, h, n);
      if (fread(t.src.p, 1, n, f) != n)
         return 1;
      fclose(f);
      struct buf o = make_buffer((size_t)w * h * 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
      run(&t, 1, fetch_pipe, o.b, w, h);
      f = fopen(argv[6], "wb");
      return !f || fwrite(o.p, 16, (size_t)w * h, f) != (size_t)w * h || fclose(f);
   }
   return 1;
}

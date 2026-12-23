/*
 * Runs the driver's BC transcoder shaders (src/vulkan/runtime/bcn, one
 * invocation per block) by themselves, on the PC (lavapipe) and on the phone,
 * with the interface the driver gives them. Our own code, nothing but Vulkan.
 *
 *   sh_init("llvmpipe");
 *   struct sh e = sh_load("bcn_bc1_astc.spv", alpha, 0);
 *   sh_encode(&e, blocks, 8, n, out, 16);    blocks in memory -> 4x4 blocks
 *   sh_restore(&r, astc, 16, n, blocks);     and back
 */

#ifndef BCN_SHADER_H
#define BCN_SHADER_H

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <vulkan/vulkan.h>

#define SH_W 1024u /* the images' width in blocks */
#define SH_H 1024u
#define SH_MAX ((size_t)SH_W * SH_H) /* blocks per call */

#define SH_CHECK(x)                                                             \
   do {                                                                         \
      VkResult r_ = (x);                                                        \
      if (r_ != VK_SUCCESS) {                                                   \
         fprintf(stderr, "%s:%d: %s = %d\n", __FILE__, __LINE__, #x, r_);       \
         exit(2);                                                               \
      }                                                                         \
   } while (0)

static struct {
   VkPhysicalDevice pdev;
   VkDevice dev;
   VkQueue queue;
   VkCommandPool pool;
   VkPipelineLayout layout;
   VkQueryPool query;
   VkBuffer buf[2]; /* in, out: 16 MB each */
   void *map[2];
   VkDeviceAddress addr[2];
   VkImage img[2]; /* RGBA32UI, RG32UI */
   VkImageView view[2];
   PFN_vkCmdPushDescriptorSetKHR push;
   float period;
} sh;

struct sh {
   VkPipeline p;
};

struct sh_push {
   int32_t offset[3];
   uint32_t row_blocks;
   int32_t extent[3];
   uint32_t slice_blocks;
   uint64_t blocks;
};

static VkDeviceMemory
sh_alloc(VkMemoryRequirements req, VkMemoryPropertyFlags want, bool address)
{
   VkPhysicalDeviceMemoryProperties p;
   vkGetPhysicalDeviceMemoryProperties(sh.pdev, &p);
   for (uint32_t i = 0; i < p.memoryTypeCount; i++)
      if ((req.memoryTypeBits & (1u << i)) && (p.memoryTypes[i].propertyFlags & want) == want) {
         VkMemoryAllocateFlagsInfo fi = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_FLAGS_INFO,
                                         .flags = VK_MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT};
         VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, address ? &fi : NULL, req.size, i};
         VkDeviceMemory m;
         SH_CHECK(vkAllocateMemory(sh.dev, &ai, NULL, &m));
         return m;
      }
   fprintf(stderr, "no memory type\n");
   exit(2);
}

static VkCommandBuffer
sh_begin(void)
{
   VkCommandBufferAllocateInfo ai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, sh.pool,
                                     VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1};
   VkCommandBuffer cb;
   SH_CHECK(vkAllocateCommandBuffers(sh.dev, &ai, &cb));
   VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                                  .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
   SH_CHECK(vkBeginCommandBuffer(cb, &bi));
   return cb;
}

static void
sh_end(VkCommandBuffer cb)
{
   SH_CHECK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   SH_CHECK(vkQueueSubmit(sh.queue, 1, &si, VK_NULL_HANDLE));
   SH_CHECK(vkQueueWaitIdle(sh.queue));
   vkFreeCommandBuffers(sh.dev, sh.pool, 1, &cb);
}

static void
sh_barrier(VkCommandBuffer cb, VkImage img, VkImageLayout from, VkImageLayout to)
{
   VkImageMemoryBarrier b = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                             .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT,
                             .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT,
                             .oldLayout = from,
                             .newLayout = to,
                             .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                             .image = img,
                             .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   VkMemoryBarrier m = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_MEMORY_WRITE_BIT,
                        VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT | VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_HOST_BIT,
                        0, 1, &m, 0, NULL, img ? 1 : 0, &b);
}

static void
sh_init(const char *want)
{
   VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
   VkInstanceCreateInfo ici = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   VkInstance inst;
   SH_CHECK(vkCreateInstance(&ici, NULL, &inst));
   uint32_t n = 8;
   VkPhysicalDevice pds[8];
   VkPhysicalDeviceProperties props;
   SH_CHECK(vkEnumeratePhysicalDevices(inst, &n, pds));
   for (uint32_t i = 0; i < n && !sh.pdev; i++) {
      vkGetPhysicalDeviceProperties(pds[i], &props);
      if (strstr(props.deviceName, want))
         sh.pdev = pds[i];
   }
   if (!sh.pdev) {
      fprintf(stderr, "no device matching \"%s\"\n", want);
      exit(2);
   }
   sh.period = props.limits.timestampPeriod;
   float prio = 1.0f;
   VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, NULL, 0, 0, 1, &prio};
   const bool stats = getenv("STATS") != NULL;
   const char *exts[3] = {VK_KHR_PUSH_DESCRIPTOR_EXTENSION_NAME};
   uint32_t ext_count = 1;
   if (stats)
      exts[ext_count++] = VK_KHR_PIPELINE_EXECUTABLE_PROPERTIES_EXTENSION_NAME;
   if (getenv("MOD"))
      exts[ext_count++] = VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME;
   VkPhysicalDevicePipelineExecutablePropertiesFeaturesKHR fx = {
      .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PIPELINE_EXECUTABLE_PROPERTIES_FEATURES_KHR,
      .pipelineExecutableInfo = VK_TRUE};
   VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES,
                                           .pNext = stats ? &fx : NULL,
                                           .shaderFloat16 = VK_TRUE,
                                           .bufferDeviceAddress = VK_TRUE,
                                           .hostQueryReset = VK_TRUE};
   VkPhysicalDeviceFeatures feat = {.shaderInt64 = VK_TRUE, .shaderInt16 = VK_TRUE, .shaderStorageImageWriteWithoutFormat = VK_TRUE};
   VkDeviceCreateInfo dci = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                             .pNext = &f12,
                             .queueCreateInfoCount = 1,
                             .pQueueCreateInfos = &qci,
                             .enabledExtensionCount = ext_count,
                             .ppEnabledExtensionNames = exts,
                             .pEnabledFeatures = &feat};
   SH_CHECK(vkCreateDevice(sh.pdev, &dci, NULL, &sh.dev));
   vkGetDeviceQueue(sh.dev, 0, 0, &sh.queue);
   sh.push = (PFN_vkCmdPushDescriptorSetKHR)vkGetDeviceProcAddr(sh.dev, "vkCmdPushDescriptorSetKHR");
   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, NULL, 0, 0};
   SH_CHECK(vkCreateCommandPool(sh.dev, &pci, NULL, &sh.pool));
   VkQueryPoolCreateInfo qi = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
                               .queryType = VK_QUERY_TYPE_TIMESTAMP,
                               .queryCount = 2};
   SH_CHECK(vkCreateQueryPool(sh.dev, &qi, NULL, &sh.query));
   VkDescriptorSetLayoutBinding b[2] = {
      {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo di = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                         VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, b};
   VkDescriptorSetLayout dsl;
   SH_CHECK(vkCreateDescriptorSetLayout(sh.dev, &di, NULL, &dsl));
   VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(struct sh_push)};
   VkPipelineLayoutCreateInfo pi = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
   SH_CHECK(vkCreatePipelineLayout(sh.dev, &pi, NULL, &sh.layout));
   for (unsigned k = 0; k < 2; k++) {
      VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                               .size = SH_MAX * 16,
                               .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT |
                                        VK_BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT};
      SH_CHECK(vkCreateBuffer(sh.dev, &bi, NULL, &sh.buf[k]));
      VkMemoryRequirements req;
      vkGetBufferMemoryRequirements(sh.dev, sh.buf[k], &req);
      VkDeviceMemory m = sh_alloc(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, true);
      SH_CHECK(vkBindBufferMemory(sh.dev, sh.buf[k], m, 0));
      SH_CHECK(vkMapMemory(sh.dev, m, 0, VK_WHOLE_SIZE, 0, &sh.map[k]));
      VkBufferDeviceAddressInfo ba = {VK_STRUCTURE_TYPE_BUFFER_DEVICE_ADDRESS_INFO, NULL, sh.buf[k]};
      sh.addr[k] = vkGetBufferDeviceAddress(sh.dev, &ba);
   }
   VkCommandBuffer cb = sh_begin();
   for (unsigned k = 0; k < 2; k++) {
      const VkFormat f = k ? VK_FORMAT_R32G32_UINT : VK_FORMAT_R32G32B32A32_UINT;
      VkImageCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                              .imageType = VK_IMAGE_TYPE_2D,
                              .format = f,
                              .extent = {SH_W, SH_H, 1},
                              .mipLevels = 1,
                              .arrayLayers = 1,
                              .samples = VK_SAMPLE_COUNT_1_BIT,
                              .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_STORAGE_BIT |
                                       VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT};
      SH_CHECK(vkCreateImage(sh.dev, &ii, NULL, &sh.img[k]));
      VkMemoryRequirements req;
      vkGetImageMemoryRequirements(sh.dev, sh.img[k], &req);
      SH_CHECK(vkBindImageMemory(sh.dev, sh.img[k], sh_alloc(req, 0, false), 0));
      VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                                  .image = sh.img[k],
                                  .viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY,
                                  .format = f,
                                  .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
      SH_CHECK(vkCreateImageView(sh.dev, &vi, NULL, &sh.view[k]));
      sh_barrier(cb, sh.img[k], VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
   }
   sh_end(cb);
}

static struct sh
sh_load(const char *path, uint32_t spec0, uint32_t spec1)
{
   FILE *f = fopen(path, "rb");
   if (!f) {
      perror(path);
      exit(2);
   }
   static uint32_t code[1 << 18];
   size_t n = fread(code, 1, sizeof(code), f);
   fclose(f);
   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, n, code};
   VkShaderModule m;
   SH_CHECK(vkCreateShaderModule(sh.dev, &mi, NULL, &m));
   const uint32_t spec[2] = {spec0, spec1};
   const VkSpecializationMapEntry me[2] = {{0, 0, 4}, {1, 4, 4}};
   const VkSpecializationInfo si = {2, me, 8, spec};
   const bool stats = getenv("STATS") != NULL;
   VkComputePipelineCreateInfo ci = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
                                     .flags = stats ? VK_PIPELINE_CREATE_CAPTURE_STATISTICS_BIT_KHR : 0,
                                     .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0,
                                               VK_SHADER_STAGE_COMPUTE_BIT, m, "main", &si},
                                     .layout = sh.layout};
   struct sh s;
   SH_CHECK(vkCreateComputePipelines(sh.dev, VK_NULL_HANDLE, 1, &ci, NULL, &s.p));
   vkDestroyShaderModule(sh.dev, m, NULL);
   if (stats) { /* STATS=1: what the compiler made of it */
      PFN_vkGetPipelineExecutableStatisticsKHR get =
         (PFN_vkGetPipelineExecutableStatisticsKHR)vkGetDeviceProcAddr(sh.dev, "vkGetPipelineExecutableStatisticsKHR");
      VkPipelineExecutableInfoKHR ei = {VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_INFO_KHR, NULL, s.p, 0};
      VkPipelineExecutableStatisticKHR st[64];
      uint32_t k = 64;
      for (unsigned i = 0; i < 64; i++)
         st[i] = (VkPipelineExecutableStatisticKHR){.sType = VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_STATISTIC_KHR};
      SH_CHECK(get(sh.dev, &ei, &k, st));
      printf("%s:", path);
      for (unsigned i = 0; i < k; i++)
         if (st[i].format == VK_PIPELINE_EXECUTABLE_STATISTIC_FORMAT_FLOAT64_KHR)
            printf(" %s %.2f,", st[i].name, st[i].value.f64);
         else
            printf(" %s %llu,", st[i].name, (unsigned long long)st[i].value.u64);
      printf("\n");
   }
   return s;
}

static void
sh_copy(VkCommandBuffer cb, VkBuffer b, VkImage i, uint32_t rows, bool to_image)
{
   VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {SH_W, rows, 1}};
   if (to_image)
      vkCmdCopyBufferToImage(cb, b, i, VK_IMAGE_LAYOUT_GENERAL, 1, &r);
   else
      vkCmdCopyImageToBuffer(cb, i, VK_IMAGE_LAYOUT_GENERAL, b, 1, &r);
}

static double /* GPU milliseconds */
sh_run(const struct sh *s, uint32_t img, uint32_t rows, bool restore, unsigned repeat, unsigned wg)
{
   VkCommandBuffer cb = sh_begin();
   if (restore) {
      sh_copy(cb, sh.buf[0], sh.img[img], rows, true);
      sh_barrier(cb, sh.img[img], VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
   }
   vkResetQueryPool(sh.dev, sh.query, 0, 2);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, s->p);
   VkDescriptorImageInfo di = {VK_NULL_HANDLE, sh.view[img], VK_IMAGE_LAYOUT_GENERAL};
   VkWriteDescriptorSet wr = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                              .dstBinding = restore ? 0 : 1,
                              .descriptorCount = 1,
                              .descriptorType =
                                 restore ? VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE : VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
                              .pImageInfo = &di};
   sh.push(cb, VK_PIPELINE_BIND_POINT_COMPUTE, sh.layout, 0, 1, &wr);
   struct sh_push pc = {.row_blocks = SH_W, .extent = {SH_W * 4, rows * 4, 1}, .blocks = sh.addr[restore]};
   vkCmdPushConstants(cb, sh.layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(pc), &pc);
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, sh.query, 0);
   for (unsigned i = 0; i < repeat; i++) {
      vkCmdDispatch(cb, (SH_W + wg - 1) / wg, (rows + wg - 1) / wg, 1);
      sh_barrier(cb, sh.img[img], VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
   }
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, sh.query, 1);
   if (!restore)
      sh_copy(cb, sh.buf[1], sh.img[img], rows, false);
   sh_barrier(cb, VK_NULL_HANDLE, 0, 0);
   sh_end(cb);
   uint64_t t[2];
   SH_CHECK(vkGetQueryPoolResults(sh.dev, sh.query, 0, 2, sizeof(t), t, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
   return (t[1] - t[0]) * (double)sh.period * 1e-6 / repeat;
}

/* n blocks of in_bytes each to blocks of out_bytes (8 or 16) */
static void
sh_encode(const struct sh *s, const void *in, size_t in_bytes, size_t n, void *out, size_t out_bytes)
{
   for (size_t at = 0; at < n; at += SH_MAX) {
      const size_t k = n - at < SH_MAX ? n - at : SH_MAX, rows = (k + SH_W - 1) / SH_W;
      memcpy(sh.map[0], (const char *)in + at * in_bytes, k * in_bytes);
      memset((char *)sh.map[0] + k * in_bytes, 0, (rows * SH_W - k) * in_bytes);
      sh_run(s, out_bytes == 8, rows, false, 1, 8);
      memcpy((char *)out + at * out_bytes, sh.map[1], k * out_bytes);
   }
}

/* and back: n blocks of in_bytes to 8 bytes each */
static void
sh_restore(const struct sh *s, const void *in, size_t in_bytes, size_t n, void *out)
{
   for (size_t at = 0; at < n; at += SH_MAX) {
      const size_t k = n - at < SH_MAX ? n - at : SH_MAX, rows = (k + SH_W - 1) / SH_W;
      memcpy(sh.map[0], (const char *)in + at * in_bytes, k * in_bytes);
      memset((char *)sh.map[0] + k * in_bytes, 0, (rows * SH_W - k) * in_bytes);
      sh_run(s, in_bytes == 8, rows, true, 1, 8);
      memcpy((char *)out + at * 8, sh.map[1], k * 8);
   }
}

#endif

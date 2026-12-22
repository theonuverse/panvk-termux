/*
 * D-0018 test and benchmark: draws through a geometry shader, headless.
 *
 *   gs_bench [draws] [triangles per draw] [frames] [direct|indirect|strip]
 *
 * Every frame re-records its command buffer (3 in flight) and draws a grid of
 * small triangles into a 1024x1024 image through a GS that passes them on.
 * Prints the time per frame, the slowest frame (without the first ones), the
 * memory the process has on the GPU (VK_EXT_memory_budget) and a hash of the
 * image, which must be the same for the three draw kinds and any driver.
 * An instance-rate attribute with firstInstance 3 gives the colour.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <vulkan/vulkan.h>
#include "gs_bench_vert.h"
#include "gs_bench_geom.h"
#include "gs_bench_frag.h"

#define SIZE 1024
#define INFLIGHT 3
#define CHECK(x) do { VkResult r_ = (x); if (r_) { fprintf(stderr, "%d: %s = %d\n", __LINE__, #x, r_); exit(2); } } while (0)

static VkPhysicalDevice pdev;
static VkDevice dev;

static double now(void)
{
   struct timespec t;
   clock_gettime(CLOCK_MONOTONIC, &t);
   return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static double usage_mb(void)
{
   VkPhysicalDeviceMemoryBudgetPropertiesEXT b = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MEMORY_BUDGET_PROPERTIES_EXT};
   VkPhysicalDeviceMemoryProperties2 p = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MEMORY_PROPERTIES_2, &b};
   vkGetPhysicalDeviceMemoryProperties2(pdev, &p);
   return b.heapUsage[0] / 1048576.0;
}

static uint32_t mem_type(uint32_t bits, VkMemoryPropertyFlags want)
{
   VkPhysicalDeviceMemoryProperties p;
   vkGetPhysicalDeviceMemoryProperties(pdev, &p);
   for (uint32_t i = 0; i < p.memoryTypeCount; i++)
      if ((bits & (1u << i)) && (p.memoryTypes[i].propertyFlags & want) == want)
         return i;
   exit(2);
}

static VkBuffer make_buffer(VkDeviceSize size, VkBufferUsageFlags usage, void **map)
{
   VkBuffer b;
   VkDeviceMemory m;
   VkMemoryRequirements r;
   CHECK(vkCreateBuffer(dev, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage}, NULL, &b));
   vkGetBufferMemoryRequirements(dev, b, &r);
   CHECK(vkAllocateMemory(dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size,
      mem_type(r.memoryTypeBits, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT)}, NULL, &m));
   CHECK(vkBindBufferMemory(dev, b, m, 0));
   CHECK(vkMapMemory(dev, m, 0, VK_WHOLE_SIZE, 0, map));
   return b;
}

static VkShaderModule module(const uint32_t *code, size_t size)
{
   VkShaderModule m;
   CHECK(vkCreateShaderModule(dev, &(VkShaderModuleCreateInfo){.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code}, NULL, &m));
   return m;
}

int main(int argc, char **argv)
{
   uint32_t draws = argc > 1 ? atoi(argv[1]) : 64;
   uint32_t tris = argc > 2 ? atoi(argv[2]) : 4096;
   uint32_t frames = argc > 3 ? atoi(argv[3]) : 200;
   const char *kind = argc > 4 ? argv[4] : "direct";
   int indirect = !strcmp(kind, "indirect"), strip = !strcmp(kind, "strip");

   VkInstance inst;
   CHECK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .pApplicationInfo = &(VkApplicationInfo){.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3}}, NULL, &inst));
   uint32_t n = 1;
   vkEnumeratePhysicalDevices(inst, &n, &pdev);
   VkPhysicalDeviceProperties props;
   vkGetPhysicalDeviceProperties(pdev, &props);

   VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = 1, .synchronization2 = 1};
   VkPhysicalDeviceFeatures2 f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f13,
      {.geometryShader = 1, .drawIndirectFirstInstance = 1}};
   const char *ext[] = {"VK_EXT_memory_budget"};
   CHECK(vkCreateDevice(pdev, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f,
      .queueCreateInfoCount = 1, .pQueueCreateInfos = &(VkDeviceQueueCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
      .queueCount = 1, .pQueuePriorities = &(float){0.5f}}, .enabledExtensionCount = 1, .ppEnabledExtensionNames = ext}, NULL, &dev));
   VkQueue queue;
   vkGetDeviceQueue(dev, 0, 0, &queue);
   double mem_device = usage_mb();

   VkImage img;
   VkDeviceMemory im;
   VkMemoryRequirements r;
   VkImageView view;
   CHECK(vkCreateImage(dev, &(VkImageCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D,
      .format = VK_FORMAT_R8G8B8A8_UNORM, .extent = {SIZE, SIZE, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = 1,
      .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT}, NULL, &img));
   vkGetImageMemoryRequirements(dev, img, &r);
   CHECK(vkAllocateMemory(dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size, mem_type(r.memoryTypeBits, 0)}, NULL, &im));
   CHECK(vkBindImageMemory(dev, img, im, 0));
   CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = img,
      .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = VK_FORMAT_R8G8B8A8_UNORM, .subresourceRange = {1, 0, 1, 0, 1}}, NULL, &view));

   void *map;
   float *colors;
   VkBuffer colorbuf = make_buffer(16 * 16, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT, &map);
   colors = map;
   for (int i = 0; i < 16; i++)
      for (int c = 0; c < 4; c++)
         colors[i * 4 + c] = i == 3 ? (float[]){1.0f, 0.5f, 0.25f, 1.0f}[c] : i == 0 ? 0.1f : 0.0f;
   /* strips of one triangle each, cut by the restart index */
   uint32_t *idx, index_count = tris * 4;
   VkBuffer idxbuf = make_buffer(index_count * 4, VK_BUFFER_USAGE_INDEX_BUFFER_BIT, (void **)&idx);
   for (uint32_t i = 0; i < index_count; i++)
      idx[i] = i % 4 == 3 ? 0xffffffffu : i / 4 * 3 + i % 4;
   VkDrawIndirectCommand *cmds;
   VkBuffer cmdbuf_ind = make_buffer(draws * sizeof(*cmds), VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, (void **)&cmds);
   for (uint32_t i = 0; i < draws; i++)
      cmds[i] = (VkDrawIndirectCommand){tris * 3, 1, 0, 3};
   uint32_t *pix;
   VkBuffer readback = make_buffer(SIZE * SIZE * 4, VK_BUFFER_USAGE_TRANSFER_DST_BIT, (void **)&pix);

   VkPipelineLayout pl;
   VkPushConstantRange pc = {VK_SHADER_STAGE_VERTEX_BIT, 0, 12};
   CHECK(vkCreatePipelineLayout(dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
      .pushConstantRangeCount = 1, .pPushConstantRanges = &pc}, NULL, &pl));
   VkFormat fmt = VK_FORMAT_R8G8B8A8_UNORM;
   VkPipelineRenderingCreateInfo ri = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &fmt};
   VkPipelineShaderStageCreateInfo st[3] = {
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, module(gs_bench_vert, sizeof(gs_bench_vert)), "main"},
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_GEOMETRY_BIT, module(gs_bench_geom, sizeof(gs_bench_geom)), "main"},
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_FRAGMENT_BIT, module(gs_bench_frag, sizeof(gs_bench_frag)), "main"},
   };
   VkVertexInputBindingDescription bd = {0, 16, VK_VERTEX_INPUT_RATE_INSTANCE};
   VkVertexInputAttributeDescription ad = {0, 0, VK_FORMAT_R32G32B32A32_SFLOAT, 0};
   VkViewport vp = {0, 0, SIZE, SIZE, 0, 1};
   VkRect2D sc = {{0, 0}, {SIZE, SIZE}};
   VkPipeline pipe;
   CHECK(vkCreateGraphicsPipelines(dev, NULL, 1, &(VkGraphicsPipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
      .pNext = &ri, .stageCount = 3, .pStages = st,
      .pVertexInputState = &(VkPipelineVertexInputStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
         .vertexBindingDescriptionCount = 1, .pVertexBindingDescriptions = &bd, .vertexAttributeDescriptionCount = 1, .pVertexAttributeDescriptions = &ad},
      .pInputAssemblyState = &(VkPipelineInputAssemblyStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
         .topology = strip ? VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP : VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, .primitiveRestartEnable = strip},
      .pViewportState = &(VkPipelineViewportStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
         .viewportCount = 1, .pViewports = &vp, .scissorCount = 1, .pScissors = &sc},
      .pRasterizationState = &(VkPipelineRasterizationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1},
      .pMultisampleState = &(VkPipelineMultisampleStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = 1},
      .pColorBlendState = &(VkPipelineColorBlendStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
         .attachmentCount = 1, .pAttachments = &(VkPipelineColorBlendAttachmentState){.colorWriteMask = 0xf}},
      .layout = pl}, NULL, &pipe));

   VkCommandPool pool[INFLIGHT];
   VkCommandBuffer cb[INFLIGHT];
   VkFence fence[INFLIGHT];
   for (int i = 0; i < INFLIGHT; i++) {
      CHECK(vkCreateCommandPool(dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, NULL, &pool[i]));
      CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
         .commandPool = pool[i], .commandBufferCount = 1}, &cb[i]));
      CHECK(vkCreateFence(dev, &(VkFenceCreateInfo){.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, .flags = VK_FENCE_CREATE_SIGNALED_BIT}, NULL, &fence[i]));
   }

   double start = 0, last = 0, worst = 0, rec = 0, peak = 0;
   const uint32_t warm = 2 * INFLIGHT;
   for (uint32_t fr = 0; fr < frames + warm; fr++) {
      int s = fr % INFLIGHT;
      CHECK(vkWaitForFences(dev, 1, &fence[s], 1, UINT64_MAX));
      double t = now();
      if (fr == warm)
         start = t;
      if (fr > warm && t - last > worst)
         worst = t - last;
      last = t;
      vkResetFences(dev, 1, &fence[s]);
      vkResetCommandPool(dev, pool[s], 0);
      vkBeginCommandBuffer(cb[s], &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT});
      VkImageMemoryBarrier2 ib = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2,
         .srcStageMask = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_2_COPY_BIT, .srcAccessMask = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT,
         .dstStageMask = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT, .dstAccessMask = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT,
         .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = img, .subresourceRange = {1, 0, 1, 0, 1}};
      VkDependencyInfo di = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &ib};
      vkCmdPipelineBarrier2(cb[s], &di);
      vkCmdBeginRendering(cb[s], &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = sc, .layerCount = 1,
         .colorAttachmentCount = 1, .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO,
            .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
      vkCmdBindPipeline(cb[s], VK_PIPELINE_BIND_POINT_GRAPHICS, pipe);
      vkCmdBindVertexBuffers(cb[s], 0, 1, &colorbuf, &(VkDeviceSize){0});
      vkCmdBindIndexBuffer(cb[s], idxbuf, 0, VK_INDEX_TYPE_UINT32);
      for (uint32_t d = 0; d < draws; d++) {
         uint32_t push[3] = {d, draws, tris};
         vkCmdPushConstants(cb[s], pl, VK_SHADER_STAGE_VERTEX_BIT, 0, 12, push);
         if (strip)
            vkCmdDrawIndexed(cb[s], index_count, 1, 0, 0, 3);
         else if (indirect)
            vkCmdDrawIndirect(cb[s], cmdbuf_ind, d * sizeof(*cmds), 1, sizeof(*cmds));
         else
            vkCmdDraw(cb[s], tris * 3, 1, 0, 3);
      }
      vkCmdEndRendering(cb[s]);
      if (fr == frames + warm - 1) {
         ib.srcStageMask = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
         ib.dstStageMask = VK_PIPELINE_STAGE_2_COPY_BIT;
         ib.dstAccessMask = VK_ACCESS_2_TRANSFER_READ_BIT;
         ib.oldLayout = VK_IMAGE_LAYOUT_GENERAL;
         vkCmdPipelineBarrier2(cb[s], &di);
         vkCmdCopyImageToBuffer(cb[s], img, VK_IMAGE_LAYOUT_GENERAL, readback, 1,
            &(VkBufferImageCopy){.imageSubresource = {1, 0, 0, 1}, .imageExtent = {SIZE, SIZE, 1}});
         vkCmdPipelineBarrier2(cb[s], &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
            .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT,
               VK_PIPELINE_STAGE_2_HOST_BIT, VK_ACCESS_2_HOST_READ_BIT}});
      }
      CHECK(vkEndCommandBuffer(cb[s]));
      CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb[s]}, fence[s]));
      if (fr >= warm)
         rec += now() - t;
      if (fr % 16 == 15 || fr == frames + warm - 1) {
         double u = usage_mb();
         peak = u > peak ? u : peak;
      }
   }
   CHECK(vkDeviceWaitIdle(dev));
   double total = now() - start;

   uint64_t hash = 14695981039346656037ull;
   uint32_t lit = 0;
   for (uint32_t i = 0; i < SIZE * SIZE; i++) {
      hash = (hash ^ pix[i]) * 1099511628211ull;
      lit += (pix[i] & 0xffffff) != 0;
   }
   double u = usage_mb();
   printf("%-8s %u draws x %u tris: %.2f ms/frame, worst %.2f, record %.2f; GPU memory %.1f MB (device alone %.1f); image %016llx lit %u\n",
          kind, draws, tris, total / frames, worst, rec / frames, peak > u ? peak : u, mem_device, (unsigned long long)hash, lit);
   return 0;
}

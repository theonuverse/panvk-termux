/*
 * D-0018 test: what a geometry shader emits reaches the image. Primitive p
 * emits 0 to 3 points, lines or triangles, as the pattern says; each covers a
 * pixel of its own, which must have its number afterwards, and no other pixel
 * may have been written.
 *
 *   gs_raster [seed]
 *
 * Direct and indirect draws, 1 to 3 instances, 1 to 5,000 primitives, with
 * patterns such as "only the last one emits something". Every pipeline has
 * one of the cull modes: they apply to what the geometry shader emits, and to
 * triangles only. The same with four viewports, each a quarter of the image,
 * chosen by the geometry shader.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>
#include "gs_raster_vert.h"
#include "gs_raster_frag.h"
#include "gs_raster_points_points.h"
#include "gs_raster_points_points_multi.h"
#include "gs_raster_points_line_strip.h"
#include "gs_raster_points_line_strip_multi.h"
#include "gs_raster_points_triangle_strip.h"
#include "gs_raster_points_triangle_strip_multi.h"
#include "gs_raster_triangles_points.h"
#include "gs_raster_triangles_points_multi.h"
#include "gs_raster_triangles_line_strip.h"
#include "gs_raster_triangles_line_strip_multi.h"
#include "gs_raster_triangles_triangle_strip.h"
#include "gs_raster_triangles_triangle_strip_multi.h"

static char current[200] = "setup";
#define CHECK(x) do { VkResult r_ = (x); if (r_) { fprintf(stderr, "%d: %s = %d in: %s\n", __LINE__, #x, r_, current); exit(2); } } while (0)
#define SIZE 256
#define MAX_PRIMS (SIZE * SIZE / 4)

static VkPhysicalDevice pdev;
static VkDevice dev;

static VkDeviceMemory alloc(VkMemoryRequirements r, VkMemoryPropertyFlags want)
{
   VkPhysicalDeviceMemoryProperties p;
   VkDeviceMemory m;
   uint32_t t = 0;
   vkGetPhysicalDeviceMemoryProperties(pdev, &p);
   while (!(r.memoryTypeBits & (1u << t)) || (p.memoryTypes[t].propertyFlags & want) != want)
      t++;
   CHECK(vkAllocateMemory(dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size, t}, NULL, &m));
   return m;
}

static VkBuffer make_buffer(VkDeviceSize size, VkBufferUsageFlags usage, void *map)
{
   VkBuffer b;
   VkMemoryRequirements r;
   CHECK(vkCreateBuffer(dev, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage}, NULL, &b));
   vkGetBufferMemoryRequirements(dev, b, &r);
   VkDeviceMemory m = alloc(r, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
   CHECK(vkBindBufferMemory(dev, b, m, 0));
   CHECK(vkMapMemory(dev, m, 0, VK_WHOLE_SIZE, 0, (void **)map));
   return b;
}

static VkShaderModule module(const uint32_t *code, size_t size)
{
   VkShaderModule m;
   CHECK(vkCreateShaderModule(dev, &(VkShaderModuleCreateInfo){.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code}, NULL, &m));
   return m;
}

/* Where gs_raster.geom puts number `at` with MULTI */
static uint32_t quarter_pixel(uint32_t at)
{
   const uint32_t h = SIZE / 2, q = at / (h * h), l = at % (h * h);
   return (q / 2 * h + l / h) * SIZE + q % 2 * h + l % h;
}

int main(int argc, char **argv)
{
   srand(argc > 1 ? atoi(argv[1]) : 1);

   VkInstance inst;
   CHECK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .pApplicationInfo = &(VkApplicationInfo){.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3}}, NULL, &inst));
   uint32_t one = 1;
   vkEnumeratePhysicalDevices(inst, &one, &pdev);
   VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = 1, .synchronization2 = 1};
   VkPhysicalDeviceFeatures2 f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f13, {.geometryShader = 1, .multiViewport = 1, .shaderTessellationAndGeometryPointSize = 1}};
   CHECK(vkCreateDevice(pdev, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f,
      .queueCreateInfoCount = 1, .pQueueCreateInfos = &(VkDeviceQueueCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
      .queueCount = 1, .pQueuePriorities = &(float){0.5f}}}, NULL, &dev));
   VkQueue queue;
   vkGetDeviceQueue(dev, 0, 0, &queue);

   VkImage img;
   VkImageView view;
   VkMemoryRequirements r;
   CHECK(vkCreateImage(dev, &(VkImageCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = VK_FORMAT_R32_UINT,
      .extent = {SIZE, SIZE, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = 1,
      .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT}, NULL, &img));
   vkGetImageMemoryRequirements(dev, img, &r);
   CHECK(vkBindImageMemory(dev, img, alloc(r, 0), 0));
   CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = img, .viewType = VK_IMAGE_VIEW_TYPE_2D,
      .format = VK_FORMAT_R32_UINT, .subresourceRange = {1, 0, 1, 0, 1}}, NULL, &view));
   uint32_t *pix, *want = malloc(SIZE * SIZE * 4);
   VkDrawIndirectCommand *cmd;
   VkBuffer readback = make_buffer(SIZE * SIZE * 4, VK_BUFFER_USAGE_TRANSFER_DST_BIT, &pix);
   VkBuffer indbuf = make_buffer(sizeof(*cmd), VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, &cmd);

   VkCommandPool pool;
   VkCommandBuffer cb;
   VkPipelineLayout pl;
   CHECK(vkCreateCommandPool(dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, NULL, &pool));
   CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1}, &cb));
   CHECK(vkCreatePipelineLayout(dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
      .pushConstantRangeCount = 1, .pPushConstantRanges = &(VkPushConstantRange){VK_SHADER_STAGE_VERTEX_BIT, 0, 4}}, NULL, &pl));

#define M(n) module(gs_raster_##n, sizeof(gs_raster_##n))
   VkShaderModule vs = M(vert), fs = M(frag);
   VkShaderModule gs[2][2][3] = {
      {{M(points_points), M(points_line_strip), M(points_triangle_strip)},
       {M(triangles_points), M(triangles_line_strip), M(triangles_triangle_strip)}},
      {{M(points_points_multi), M(points_line_strip_multi), M(points_triangle_strip_multi)},
       {M(triangles_points_multi), M(triangles_line_strip_multi), M(triangles_triangle_strip_multi)}}};
   static const char *outs[] = {"points", "lines", "triangles"};
   /* All, none, only the first, not the first, only the last of 16, ... */
   static const uint32_t patterns[] = {0x55555555, 0, 1, 0xfffffffc, 0x40000000, 0x4, 0x44444444, 0x11111111, 0xe4e4e4e4, 0xffffffff, 0};
   static const uint32_t prims_of[] = {1, 2, 3, 15, 16, 17, 33, 500, 5000};
   int cases = 0, bad = 0;

   for (int multi = 0; multi < 2; multi++)
   for (int in = 0; in < 2; in++)
   for (int out = 0; out < 3; out++)
   for (unsigned c = 0; c < sizeof(prims_of) / sizeof(prims_of[0]); c++) {
      const int32_t prims = prims_of[c];
      const VkCullModeFlags cull = c % 4;
      const VkFrontFace front = rand() & 1 ? VK_FRONT_FACE_CLOCKWISE : VK_FRONT_FACE_COUNTER_CLOCKWISE;
      /* gs_raster.geom emits clockwise triangles */
      const int culled = out == 2 && (cull & (front == VK_FRONT_FACE_CLOCKWISE ? VK_CULL_MODE_FRONT_BIT : VK_CULL_MODE_BACK_BIT));
      VkPipelineShaderStageCreateInfo st[3] = {
         {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, vs, "main"},
         {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_GEOMETRY_BIT, gs[multi][in][out], "main",
            &(VkSpecializationInfo){1, &(VkSpecializationMapEntry){0, 0, 4}, 4, &prims}},
         {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_FRAGMENT_BIT, fs, "main"}};
      const VkRect2D sc = {{0, 0}, {SIZE, SIZE}};
      VkRect2D scs[4] = {sc};
      VkViewport vps[4] = {{0, 0, SIZE, SIZE, 0, 1}};
      for (int i = 0; multi && i < 4; i++) {
         scs[i] = (VkRect2D){{i % 2 * SIZE / 2, i / 2 * SIZE / 2}, {SIZE / 2, SIZE / 2}};
         vps[i] = (VkViewport){scs[i].offset.x, scs[i].offset.y, SIZE / 2, SIZE / 2, 0, 1};
      }
      VkPipeline pipe;
      CHECK(vkCreateGraphicsPipelines(dev, NULL, 1, &(VkGraphicsPipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
         .pNext = &(VkPipelineRenderingCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &(VkFormat){VK_FORMAT_R32_UINT}},
         .stageCount = 3, .pStages = st, .layout = pl,
         .pVertexInputState = &(VkPipelineVertexInputStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO},
         .pInputAssemblyState = &(VkPipelineInputAssemblyStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            .topology = in ? VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST : VK_PRIMITIVE_TOPOLOGY_POINT_LIST},
         .pViewportState = &(VkPipelineViewportStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = multi ? 4 : 1,
            .pViewports = vps, .scissorCount = multi ? 4 : 1, .pScissors = scs},
         .pRasterizationState = &(VkPipelineRasterizationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1,
            .cullMode = cull, .frontFace = front},
         .pMultisampleState = &(VkPipelineMultisampleStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = 1},
         .pColorBlendState = &(VkPipelineColorBlendStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            .attachmentCount = 1, .pAttachments = &(VkPipelineColorBlendAttachmentState){.colorWriteMask = 0xf}}}, NULL, &pipe));

      for (unsigned pt = 0; pt < sizeof(patterns) / sizeof(patterns[0]); pt++)
      for (int indirect = 0; indirect < 2; indirect++) {
         const uint32_t pattern = pt == sizeof(patterns) / sizeof(patterns[0]) - 1 ? (uint32_t)rand() * 2654435761u : patterns[pt];
         const uint32_t instances = 1 + rand() % 3;
         const uint32_t count = prims * (in ? 3 : 1);

         snprintf(current, sizeof(current), "%s%s to %s, %d prims, pattern %08x, %u instances, cull %u front %s, %s", multi ? "4 viewports, " : "", in ? "triangles" : "points", outs[out],
                  prims, pattern, instances, cull, front == VK_FRONT_FACE_CLOCKWISE ? "cw" : "ccw", indirect ? "indirect" : "direct");
         memset(want, 0, SIZE * SIZE * 4);
         uint32_t emitted = 0;
         for (uint32_t p = 0; p < prims * instances && !culled; p++)
            for (uint32_t k = 0; k < (pattern >> (2 * (p % prims % 16)) & 3); k++, emitted++)
               want[multi ? quarter_pixel(p * 4 + k) : p * 4 + k] = p * 4 + k + 1;

         *cmd = (VkDrawIndirectCommand){count, instances, 0, 0};
         vkResetCommandPool(dev, pool, 0);
         vkBeginCommandBuffer(cb, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO});
         VkImageMemoryBarrier2 ib = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_COPY_BIT,
            .dstStageMask = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT, .dstAccessMask = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT,
            .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = img, .subresourceRange = {1, 0, 1, 0, 1}};
         VkDependencyInfo di = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &ib};
         vkCmdPipelineBarrier2(cb, &di);
         vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = sc, .layerCount = 1,
            .colorAttachmentCount = 1, .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO,
               .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe);
         vkCmdPushConstants(cb, pl, VK_SHADER_STAGE_VERTEX_BIT, 0, 4, &pattern);
         if (indirect)
            vkCmdDrawIndirect(cb, indbuf, 0, 1, sizeof(*cmd));
         else
            vkCmdDraw(cb, count, instances, 0, 0);
         vkCmdEndRendering(cb);
         ib.srcStageMask = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
         ib.srcAccessMask = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
         ib.dstStageMask = VK_PIPELINE_STAGE_2_COPY_BIT;
         ib.dstAccessMask = VK_ACCESS_2_TRANSFER_READ_BIT;
         ib.oldLayout = VK_IMAGE_LAYOUT_GENERAL;
         vkCmdPipelineBarrier2(cb, &di);
         vkCmdCopyImageToBuffer(cb, img, VK_IMAGE_LAYOUT_GENERAL, readback, 1,
            &(VkBufferImageCopy){.imageSubresource = {1, 0, 0, 1}, .imageExtent = {SIZE, SIZE, 1}});
         vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
            .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_WRITE_BIT,
               VK_PIPELINE_STAGE_2_HOST_BIT, VK_ACCESS_2_HOST_READ_BIT}});
         CHECK(vkEndCommandBuffer(cb));
         CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb}, NULL));
         CHECK(vkQueueWaitIdle(queue));

         uint32_t missing = 0, extra = 0, first = ~0u;
         for (uint32_t i = 0; i < SIZE * SIZE; i++) {
            if (pix[i] == want[i])
               continue;
            if (first == ~0u)
               first = i;
            if (want[i]) missing++; else extra++;
         }
         cases++;
         if (missing || extra) {
            if (++bad <= 40)
               printf("FAIL %s: %u of %u missing, %u extra, first pixel %u is %u, want %u\n", current, missing, emitted, extra, first, pix[first], want[first]);
         }
      }
      vkDestroyPipeline(dev, pipe, NULL);
   }
   printf("%d cases, %d wrong\n", cases, bad);
   return bad != 0;
}

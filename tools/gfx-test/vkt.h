/*
 * The few Vulkan helpers that the tests in this directory share.
 * Everything is host visible memory: these tests check results, not speed.
 */
#define _GNU_SOURCE
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

#define ARRAY(a) (sizeof(a) / sizeof((a)[0]))
#define CHECK(x) do { VkResult r_ = (x); if (r_) { printf("ERROR %s: line %d, %.70s = %d\n", vkt_name, __LINE__, #x, r_); fflush(stdout); _exit(r_ == VK_ERROR_DEVICE_LOST ? 3 : r_ == VK_TIMEOUT ? 4 : 2); } } while (0)

static char vkt_name[300] = "setup";
static VkInstance inst;
static VkPhysicalDevice pdev;
static VkDevice dev;
static VkQueue queue;
static VkCommandPool pool;
static VkPhysicalDeviceMemoryProperties memprops;
static VkPhysicalDeviceFeatures feats;
static VkBufferUsageFlags vkt_usage;       /* for all buffers, besides what buf_new() sets */
static const char *vkt_inst_ext[4];        /* instance extensions, to be set before vkt_init() */
static unsigned vkt_inst_n;

static uint32_t hash(uint32_t x)
{
   x ^= x >> 16; x *= 0x7feb352du;
   x ^= x >> 15; x *= 0x846ca68bu;
   return x ^ (x >> 16);
}
static double now(void)
{
   struct timespec ts;
   clock_gettime(CLOCK_MONOTONIC, &ts);
   return ts.tv_sec + ts.tv_nsec * 1e-9;
}

static void vkt_init(void *next, const char **ext, unsigned next_n)
{
   CHECK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .enabledExtensionCount = vkt_inst_n, .ppEnabledExtensionNames = vkt_inst_ext,
      .pApplicationInfo = &(VkApplicationInfo){.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_4}}, NULL, &inst));
   uint32_t one = 1;
   vkEnumeratePhysicalDevices(inst, &one, &pdev);
   vkGetPhysicalDeviceMemoryProperties(pdev, &memprops);
   vkGetPhysicalDeviceFeatures(pdev, &feats);
   VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, next, .dynamicRendering = 1, .synchronization2 = 1, .maintenance4 = 1};
   VkPhysicalDeviceFeatures2 f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f13, feats};
   f.features.robustBufferAccess = 0;
   CHECK(vkCreateDevice(pdev, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f,
      .enabledExtensionCount = next_n, .ppEnabledExtensionNames = ext,
      .queueCreateInfoCount = 1, .pQueueCreateInfos = &(VkDeviceQueueCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
      .queueCount = 1, .pQueuePriorities = (float[]){.5f}}}, NULL, &dev));
   vkGetDeviceQueue(dev, 0, 0, &queue);
   CHECK(vkCreateCommandPool(dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, NULL, &pool));
}

static VkDeviceMemory vkt_alloc(VkMemoryRequirements r, void **map)
{
   const VkMemoryPropertyFlags want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
   VkDeviceMemory m;
   for (uint32_t i = 0; i < memprops.memoryTypeCount; i++) {
      if (!(r.memoryTypeBits >> i & 1) || (map && (memprops.memoryTypes[i].propertyFlags & want) != want))
         continue;
      CHECK(vkAllocateMemory(dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size, i}, NULL, &m));
      if (map)
         CHECK(vkMapMemory(dev, m, 0, VK_WHOLE_SIZE, 0, map));
      return m;
   }
   abort();
}

struct buf { VkBuffer b; VkDeviceMemory m; void *p; VkDeviceSize size; };
static struct buf buf_new(VkDeviceSize size)
{
   struct buf b = {.size = size};
   VkMemoryRequirements r;
   CHECK(vkCreateBuffer(dev, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size,
      .usage = vkt_usage | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_VERTEX_BUFFER_BIT | VK_BUFFER_USAGE_INDEX_BUFFER_BIT | VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT |
               VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT}, NULL, &b.b));
   vkGetBufferMemoryRequirements(dev, b.b, &r);
   b.m = vkt_alloc(r, &b.p);
   CHECK(vkBindBufferMemory(dev, b.b, b.m, 0));
   memset(b.p, 0, size);
   return b;
}
static void buf_free(struct buf *b)
{
   vkDestroyBuffer(dev, b->b, NULL);
   vkFreeMemory(dev, b->m, NULL);
}

struct img { VkImage i; VkImageView v; VkDeviceMemory m; VkFormat f; uint32_t w, h, layers, samples; VkImageAspectFlags as; };
static struct img img_new(VkFormat f, uint32_t w, uint32_t h, uint32_t layers, uint32_t samples, VkImageAspectFlags as, VkImageUsageFlags usage)
{
   struct img im = {.f = f, .w = w, .h = h, .layers = layers, .samples = samples, .as = as};
   VkMemoryRequirements r;
   CHECK(vkCreateImage(dev, &(VkImageCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = f, .extent = {w, h, 1},
      .mipLevels = 1, .arrayLayers = layers, .samples = samples, .usage = usage | VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT}, NULL, &im.i));
   vkGetImageMemoryRequirements(dev, im.i, &r);
   im.m = vkt_alloc(r, NULL);
   CHECK(vkBindImageMemory(dev, im.i, im.m, 0));
   CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = im.i,
      .viewType = layers > 1 ? VK_IMAGE_VIEW_TYPE_2D_ARRAY : VK_IMAGE_VIEW_TYPE_2D, .format = f, .subresourceRange = {as, 0, 1, 0, layers}}, NULL, &im.v));
   return im;
}
static void img_free(struct img *im)
{
   vkDestroyImageView(dev, im->v, NULL);
   vkDestroyImage(dev, im->i, NULL);
   vkFreeMemory(dev, im->m, NULL);
}

static VkShaderModule vkt_module(const uint32_t *code, size_t size)
{
   VkShaderModule m;
   CHECK(vkCreateShaderModule(dev, &(VkShaderModuleCreateInfo){.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code}, NULL, &m));
   return m;
}
#define MOD(x) ({ static VkShaderModule m_; if (!m_) m_ = vkt_module(x, sizeof(x)); m_; })

static VkCommandBuffer cb_begin(void)
{
   VkCommandBuffer cb;
   CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1}, &cb));
   CHECK(vkBeginCommandBuffer(cb, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
   return cb;
}
static void cb_run(VkCommandBuffer cb)
{
   VkFence f;
   CHECK(vkEndCommandBuffer(cb));
   CHECK(vkCreateFence(dev, &(VkFenceCreateInfo){.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO}, NULL, &f));
   CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb}, f));
   CHECK(vkWaitForFences(dev, 1, &f, 1, 30000000000ull));
   vkDestroyFence(dev, f, NULL);
   vkFreeCommandBuffers(dev, pool, 1, &cb);
}
static void barrier(VkCommandBuffer cb, VkPipelineStageFlags2 src, VkAccessFlags2 sa, VkPipelineStageFlags2 dst, VkAccessFlags2 da)
{
   vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
      .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, src, sa, dst, da}});
}
static void barrier_all(VkCommandBuffer cb)
{
   const VkAccessFlags2 all = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
   barrier(cb, VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, all, VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, all);
}
static void img_layout(VkCommandBuffer cb, const struct img *im)
{
   vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1,
      .pImageMemoryBarriers = &(VkImageMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2,
         .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT | VK_ACCESS_2_MEMORY_READ_BIT,
         .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = im->i, .subresourceRange = {im->as, 0, 1, 0, im->layers}}});
}

/* A graphics pipeline: what a test does not set is off */
struct pipe {
   VkShaderModule vs, tcs, tes, gs, fs;
   VkPipelineLayout layout;
   const VkSpecializationInfo *spec;   /* for all stages */
   VkPrimitiveTopology topo;
   int restart, patch;
   VkCullModeFlags cull;
   int discard;                        /* rasterizer discard */
   VkFormat color[4], zs;
   int ncolor, blend_add;
   uint32_t w, h, samples;
   const VkSampleMask *sample_mask;
   int alpha_to_coverage;
   VkPipelineDepthStencilStateCreateInfo ds;
   const VkPipelineVertexInputStateCreateInfo *vi;
   uint32_t nvp;                       /* viewports, 0: one; more than one only with dynamic viewports and scissors */
   const VkDynamicState *dyn;
   int ndyn;
   uint32_t views;                     /* mask, 0: no multiview */
   VkPolygonMode mode;
   int depth_clamp;
};
static VkPipeline pipe_new(const struct pipe *p)
{
   VkPipelineShaderStageCreateInfo st[5];
   const struct { VkShaderModule m; VkShaderStageFlagBits s; } mods[] = {{p->vs, VK_SHADER_STAGE_VERTEX_BIT}, {p->tcs, VK_SHADER_STAGE_TESSELLATION_CONTROL_BIT},
      {p->tes, VK_SHADER_STAGE_TESSELLATION_EVALUATION_BIT}, {p->gs, VK_SHADER_STAGE_GEOMETRY_BIT}, {p->fs, VK_SHADER_STAGE_FRAGMENT_BIT}};
   int n = 0;
   for (unsigned i = 0; i < 5; i++)
      if (mods[i].m)
         st[n++] = (VkPipelineShaderStageCreateInfo){VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, mods[i].s, mods[i].m, "main", p->spec};
   VkPipelineColorBlendAttachmentState ba[4];
   for (int i = 0; i < p->ncolor; i++)
      ba[i] = (VkPipelineColorBlendAttachmentState){p->blend_add, VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE, 0, VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE, 0, 0xf};
   VkPipelineDepthStencilStateCreateInfo ds = p->ds;
   ds.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO;
   VkPipeline r;
   CHECK(vkCreateGraphicsPipelines(dev, NULL, 1, &(VkGraphicsPipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
      .pNext = &(VkPipelineRenderingCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .viewMask = p->views, .colorAttachmentCount = p->ncolor,
         .pColorAttachmentFormats = p->color, .depthAttachmentFormat = p->zs},
      .stageCount = n, .pStages = st, .layout = p->layout,
      .pVertexInputState = p->vi ? p->vi : &(VkPipelineVertexInputStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO},
      .pInputAssemblyState = &(VkPipelineInputAssemblyStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
         .topology = p->topo, .primitiveRestartEnable = p->restart},
      .pTessellationState = &(VkPipelineTessellationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_TESSELLATION_STATE_CREATE_INFO, .patchControlPoints = p->patch ? p->patch : 1},
      .pViewportState = &(VkPipelineViewportStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = p->nvp ? p->nvp : 1,
         .pViewports = &(VkViewport){0, 0, p->w, p->h, 0, 1}, .scissorCount = p->nvp ? p->nvp : 1, .pScissors = &(VkRect2D){{0, 0}, {p->w, p->h}}},
      .pRasterizationState = &(VkPipelineRasterizationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
         .depthClampEnable = p->depth_clamp, .rasterizerDiscardEnable = p->discard, .polygonMode = p->mode, .cullMode = p->cull, .lineWidth = 1},
      .pMultisampleState = &(VkPipelineMultisampleStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = p->samples ? p->samples : 1,
         .pSampleMask = p->sample_mask, .alphaToCoverageEnable = p->alpha_to_coverage},
      .pDepthStencilState = &ds,
      .pColorBlendState = &(VkPipelineColorBlendStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = p->ncolor, .pAttachments = ba},
      .pDynamicState = &(VkPipelineDynamicStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, .dynamicStateCount = p->ndyn, .pDynamicStates = p->dyn}}, NULL, &r));
   return r;
}

/* One set of storage buffers and one of push constants, for all stages */
struct binds { VkDescriptorSetLayout sl; VkPipelineLayout pl; VkDescriptorPool dp; VkDescriptorSet ds; };
static struct binds binds_new(const struct buf *const *b, int n, uint32_t push)
{
   struct binds r;
   VkDescriptorSetLayoutBinding lb[8];
   for (int i = 0; i < n; i++)
      lb[i] = (VkDescriptorSetLayoutBinding){i, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_ALL};
   CHECK(vkCreateDescriptorSetLayout(dev, &(VkDescriptorSetLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = n, .pBindings = lb}, NULL, &r.sl));
   CHECK(vkCreatePipelineLayout(dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &r.sl,
      .pushConstantRangeCount = 1, .pPushConstantRanges = &(VkPushConstantRange){VK_SHADER_STAGE_ALL, 0, push}}, NULL, &r.pl));
   CHECK(vkCreateDescriptorPool(dev, &(VkDescriptorPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1,
      .pPoolSizes = &(VkDescriptorPoolSize){VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 8}}, NULL, &r.dp));
   CHECK(vkAllocateDescriptorSets(dev, &(VkDescriptorSetAllocateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, NULL, r.dp, 1, &r.sl}, &r.ds));
   for (int i = 0; i < n; i++)
      vkUpdateDescriptorSets(dev, 1, &(VkWriteDescriptorSet){VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, r.ds, i, 0, 1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, NULL,
         &(VkDescriptorBufferInfo){b[i]->b, 0, VK_WHOLE_SIZE}}, 0, NULL);
   return r;
}
static void binds_free(struct binds *b)
{
   vkDestroyDescriptorPool(dev, b->dp, NULL);
   vkDestroyPipelineLayout(dev, b->pl, NULL);
   vkDestroyDescriptorSetLayout(dev, b->sl, NULL);
}

/*
 * D-0018 test: what a geometry shader is given, checked against a reference
 * on the CPU. Each case draws once with transform feedback; the GS writes the
 * primitive id and the ids of the vertices it got.
 *
 *   gs_check [seed]
 *
 * - every topology a geometry shader takes, with primitive restart (strips
 *   of random length, runs of restarts) and without, 16 and 32 bit indices,
 *   direct and indirect, first and last provoking vertex, 1 to 60,000 indices
 * - 1 to 7 instances from a random first one, a first index and a vertex
 *   offset, with attributes per vertex, per instance and per three instances
 * - the same with a number of points per primitive only the GPU knows
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>
#include "gs_check_vert.h"
#include "gs_check_points.h"
#include "gs_check_points_dyn.h"
#include "gs_check_lines.h"
#include "gs_check_lines_dyn.h"
#include "gs_check_triangles.h"
#include "gs_check_triangles_dyn.h"
#include "gs_check_lines_adjacency.h"
#include "gs_check_lines_adjacency_dyn.h"
#include "gs_check_triangles_adjacency.h"
#include "gs_check_triangles_adjacency_dyn.h"

static char current[200] = "setup";
#define CHECK(x) do { VkResult r_ = (x); if (r_) { fprintf(stderr, "%d: %s = %d in: %s\n", __LINE__, #x, r_, current); exit(2); } } while (0)
#define MAX_INDICES 60000
#define MAX_OUT (MAX_INDICES * 2)
#define MAX_FIRST_INDEX 100
#define MAX_VERTEX (60000 + 100)
#define MAX_INSTANCE (100 + 7)

static VkPhysicalDevice pdev;
static VkDevice dev;

static VkBuffer make_buffer(VkDeviceSize size, VkBufferUsageFlags usage, void *map)
{
   VkBuffer b;
   VkDeviceMemory m;
   VkMemoryRequirements r;
   VkPhysicalDeviceMemoryProperties p;
   uint32_t t = 0;
   const VkMemoryPropertyFlags want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
   CHECK(vkCreateBuffer(dev, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = usage}, NULL, &b));
   vkGetBufferMemoryRequirements(dev, b, &r);
   vkGetPhysicalDeviceMemoryProperties(pdev, &p);
   while (!(r.memoryTypeBits & (1u << t)) || (p.memoryTypes[t].propertyFlags & want) != want)
      t++;
   CHECK(vkAllocateMemory(dev, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size, t}, NULL, &m));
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

struct topo {
   const char *name;
   VkPrimitiveTopology vk;
   int in;      /* index of the GS */
   int strip;
};

static const struct topo topos[] = {
   {"point_list", VK_PRIMITIVE_TOPOLOGY_POINT_LIST, 0, 0},
   {"line_list", VK_PRIMITIVE_TOPOLOGY_LINE_LIST, 1, 0},
   {"line_strip", VK_PRIMITIVE_TOPOLOGY_LINE_STRIP, 1, 1},
   {"triangle_list", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, 2, 0},
   {"triangle_strip", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, 2, 1},
   {"triangle_fan", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN, 2, 1},
   {"line_list_adj", VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY, 3, 0},
   {"line_strip_adj", VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY, 3, 1},
   {"triangle_list_adj", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST_WITH_ADJACENCY, 4, 0},
   {"triangle_strip_adj", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP_WITH_ADJACENCY, 4, 1},
};

struct out { uint32_t prim, copy, v[6]; };

/* Same triangle, any vertex first: the order may be rotated, not mirrored.
 * step: 2 where every second id is an adjacent vertex. */
static int same_prim(const uint32_t *a, const uint32_t *b, int n, int step)
{
   for (int r = 0; r < n; r += step) {
      int i = 0;
      while (i < n && a[i] == b[(i + r) % n])
         i++;
      if (i == n)
         return 1;
   }
   return 0;
}

/* The primitives of one strip or list, from the tables in the specification
 * (chapter "Primitive Topologies"), first vertex provoking. */
static uint32_t assemble(VkPrimitiveTopology t, const uint32_t *x, uint32_t n, struct out *o)
{
   uint32_t k = 0;
#define EMIT(...) do { const uint32_t v_[] = {__VA_ARGS__}; memset(o[k].v, 0xff, sizeof(o[k].v)); memcpy(o[k].v, v_, sizeof(v_)); k++; } while (0)
   switch (t) {
   case VK_PRIMITIVE_TOPOLOGY_POINT_LIST: for (uint32_t i = 0; i < n; i++) EMIT(x[i]); break;
   case VK_PRIMITIVE_TOPOLOGY_LINE_LIST: for (uint32_t i = 0; i + 1 < n; i += 2) EMIT(x[i], x[i + 1]); break;
   case VK_PRIMITIVE_TOPOLOGY_LINE_STRIP: for (uint32_t i = 0; i + 1 < n; i++) EMIT(x[i], x[i + 1]); break;
   case VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: for (uint32_t i = 0; i + 2 < n; i += 3) EMIT(x[i], x[i + 1], x[i + 2]); break;
   case VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP: for (uint32_t i = 0; i + 2 < n; i++) EMIT(x[i], x[i + 1 + i % 2], x[i + 2 - i % 2]); break;
   case VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN: for (uint32_t i = 0; i + 2 < n; i++) EMIT(x[i + 1], x[i + 2], x[0]); break;
   case VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY: for (uint32_t i = 0; i + 3 < n; i += 4) EMIT(x[i], x[i + 1], x[i + 2], x[i + 3]); break;
   case VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY: for (uint32_t i = 0; i + 3 < n; i++) EMIT(x[i], x[i + 1], x[i + 2], x[i + 3]); break;
   case VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST_WITH_ADJACENCY: for (uint32_t i = 0; i + 5 < n; i += 6) EMIT(x[i], x[i + 1], x[i + 2], x[i + 3], x[i + 4], x[i + 5]); break;
   case VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP_WITH_ADJACENCY: {
      uint32_t prims = n < 6 ? 0 : (n - 4) / 2;
      for (uint32_t i = 0; i < prims; i++) {
         const uint32_t *p = x + 2 * i;
         int last = i == prims - 1;
         if (prims == 1)
            EMIT(p[0], p[1], p[2], p[5], p[4], p[3]);
         else if (i == 0)
            EMIT(p[0], p[1], p[2], p[6], p[4], p[3]);
         else if (i % 2)
            EMIT(p[0], p[3], p[4], p[last ? 5 : 6], p[2], *(p - 2));
         else
            EMIT(p[0], *(p - 2), p[2], p[last ? 5 : 6], p[4], p[3]);
      }
      break;
   }
   default: break;
   }
   return k;
}

int main(int argc, char **argv)
{
   srand(argc > 1 ? atoi(argv[1]) : 1);

   VkInstance inst;
   CHECK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .pApplicationInfo = &(VkApplicationInfo){.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3}}, NULL, &inst));
   uint32_t one = 1;
   vkEnumeratePhysicalDevices(inst, &one, &pdev);
   VkPhysicalDeviceVulkan11Features f11 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_FEATURES, .shaderDrawParameters = 1};
   VkPhysicalDeviceVertexAttributeDivisorFeaturesEXT fdv = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_FEATURES_EXT, &f11, .vertexAttributeInstanceRateDivisor = 1};
   VkPhysicalDeviceProvokingVertexFeaturesEXT fpv = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROVOKING_VERTEX_FEATURES_EXT, &fdv, .provokingVertexLast = 1};
   VkPhysicalDevicePrimitiveTopologyListRestartFeaturesEXT flr = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PRIMITIVE_TOPOLOGY_LIST_RESTART_FEATURES_EXT, &fpv, .primitiveTopologyListRestart = 1};
   VkPhysicalDeviceTransformFeedbackFeaturesEXT fx = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT, &flr, .transformFeedback = 1};
   VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, &fx, .dynamicRendering = 1, .synchronization2 = 1};
   VkPhysicalDeviceFeatures2 f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f13, {.geometryShader = 1, .drawIndirectFirstInstance = 1, .shaderTessellationAndGeometryPointSize = 1}};
   const char *ext[] = {"VK_EXT_transform_feedback", "VK_EXT_primitive_topology_list_restart", "VK_EXT_provoking_vertex", "VK_EXT_vertex_attribute_divisor"};
   CHECK(vkCreateDevice(pdev, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f,
      .queueCreateInfoCount = 1, .pQueueCreateInfos = &(VkDeviceQueueCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
      .queueCount = 1, .pQueuePriorities = &(float){0.5f}}, .enabledExtensionCount = 4, .ppEnabledExtensionNames = ext}, NULL, &dev));
   VkQueue queue;
   vkGetDeviceQueue(dev, 0, 0, &queue);
   PFN_vkCmdBindTransformFeedbackBuffersEXT bind_xfb = (void *)vkGetDeviceProcAddr(dev, "vkCmdBindTransformFeedbackBuffersEXT");
   PFN_vkCmdBeginTransformFeedbackEXT begin_xfb = (void *)vkGetDeviceProcAddr(dev, "vkCmdBeginTransformFeedbackEXT");
   PFN_vkCmdEndTransformFeedbackEXT end_xfb = (void *)vkGetDeviceProcAddr(dev, "vkCmdEndTransformFeedbackEXT");

   uint32_t *idx32, *counter, *ids = malloc(MAX_INDICES * 4);
   struct out *got, *want = malloc(MAX_OUT * sizeof(*want)), *prims = malloc(MAX_INDICES * sizeof(*prims));
   VkDrawIndexedIndirectCommand *cmd;
   VkBuffer idxbuf = make_buffer((MAX_INDICES + MAX_FIRST_INDEX) * 4, VK_BUFFER_USAGE_INDEX_BUFFER_BIT, &idx32);
   VkBuffer indbuf = make_buffer(sizeof(*cmd), VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, &cmd);
   VkBuffer xfbbuf = make_buffer(MAX_OUT * sizeof(*got), VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT, &got);
   VkBuffer cntbuf = make_buffer(16, VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_COUNTER_BUFFER_BIT_EXT, &counter);
   uint16_t *idx16 = (uint16_t *)idx32;

   /* Bindings 0 to 2: per vertex, per instance, per three instances */
   static const VkVertexInputBindingDescription binds[] = {
      {0, 4, VK_VERTEX_INPUT_RATE_VERTEX}, {1, 12, VK_VERTEX_INPUT_RATE_INSTANCE}, {2, 20, VK_VERTEX_INPUT_RATE_INSTANCE}};
   static const VkVertexInputAttributeDescription attrs[] = {
      {2, 0, VK_FORMAT_R32_UINT, 0}, {1, 1, VK_FORMAT_R32_UINT, 4}, {4, 2, VK_FORMAT_R32_UINT, 8}};
   const VkPipelineVertexInputDivisorStateCreateInfoEXT divisor = {VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO_EXT, NULL,
      1, &(VkVertexInputBindingDivisorDescriptionEXT){2, 3}};
   uint32_t *v_vertex, *v_instance, *v_third;
   const VkBuffer vbs[] = {make_buffer(MAX_VERTEX * 4, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT, &v_vertex),
      make_buffer(MAX_INSTANCE * 12, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT, &v_instance),
      make_buffer(MAX_INSTANCE * 20, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT, &v_third)};
   for (uint32_t i = 0; i < MAX_VERTEX; i++)
      v_vertex[i] = i * 7 + 1;
   for (uint32_t i = 0; i < MAX_INSTANCE; i++) {
      v_instance[i * 3 + 1] = i * 11 + 2;
      v_third[i * 5 + 2] = i * 13 + 3;
   }

   VkCommandPool pool;
   VkCommandBuffer cb;
   VkPipelineLayout pl;
   CHECK(vkCreateCommandPool(dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, NULL, &pool));
   CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1}, &cb));
   CHECK(vkCreatePipelineLayout(dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO}, NULL, &pl));

#define M(n) module(gs_check_##n, sizeof(gs_check_##n))
   VkShaderModule vs = M(vert);
   VkShaderModule gs[5][2] = {{M(points), M(points_dyn)}, {M(lines), M(lines_dyn)}, {M(triangles), M(triangles_dyn)},
      {M(lines_adjacency), M(lines_adjacency_dyn)}, {M(triangles_adjacency), M(triangles_adjacency_dyn)}};
   static const uint32_t counts[] = {1, 2, 3, 5, 6, 7, 15, 16, 17, 100, 255, 256, 257, 258, 511, 513, 1025, 3000, MAX_INDICES};
   int cases = 0, bad = 0;

   for (unsigned t = 0; t < sizeof(topos) / sizeof(topos[0]); t++)
   for (int dyn = 0; dyn < 2; dyn++)
   for (int restart = 0; restart < 2; restart++)
   for (int last = 0; last < 2; last++) {
      VkPipelineShaderStageCreateInfo st[2] = {
         {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, vs, "main"},
         {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_GEOMETRY_BIT, gs[topos[t].in][dyn], "main"}};
      VkPipelineRasterizationProvokingVertexStateCreateInfoEXT pv = {VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_PROVOKING_VERTEX_STATE_CREATE_INFO_EXT, NULL,
         last ? VK_PROVOKING_VERTEX_MODE_LAST_VERTEX_EXT : VK_PROVOKING_VERTEX_MODE_FIRST_VERTEX_EXT};
      VkPipelineRenderingCreateInfo ri = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};
      VkPipeline pipe;
      CHECK(vkCreateGraphicsPipelines(dev, NULL, 1, &(VkGraphicsPipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &ri,
         .stageCount = 2, .pStages = st, .layout = pl,
         .pVertexInputState = &(VkPipelineVertexInputStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, .pNext = &divisor,
            .vertexBindingDescriptionCount = 3, .pVertexBindingDescriptions = binds,
            .vertexAttributeDescriptionCount = 3, .pVertexAttributeDescriptions = attrs},
         .pInputAssemblyState = &(VkPipelineInputAssemblyStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            .topology = topos[t].vk, .primitiveRestartEnable = restart},
         .pRasterizationState = &(VkPipelineRasterizationStateCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .pNext = &pv,
            .rasterizerDiscardEnable = 1, .lineWidth = 1}}, NULL, &pipe));

      for (unsigned c = 0; c < sizeof(counts) / sizeof(counts[0]); c++)
      for (int wide = 0; wide < 2; wide++) {
         const uint32_t count = counts[c];
         const int indirect = rand() & 1;
         const uint32_t cut = wide ? 0xffffffffu : 0xffffu;
         const int mean = (int[]){2, 5, 40, 2000}[rand() % 4];
         uint32_t n = 0, np = 0, start = 0;
         /* Half of the draws have all of it, as far as the output has room */
         const int plain = rand() & 1;
         const uint32_t instances = plain || count > MAX_INDICES / 7 ? 1 : 1 + rand() % 7;
         const uint32_t first_instance = plain ? 0 : rand() % 100;
         const uint32_t first_index = plain ? 0 : rand() % MAX_FIRST_INDEX;
         const uint32_t vertex_offset = plain ? 0 : rand() % 100;

         for (uint32_t i = 0; i < count; i++) {
            const uint32_t at = first_index + i;
            ids[i] = restart && rand() % mean == 0 ? cut : (uint32_t)rand() % 60000;
            if (wide) idx32[at] = ids[i]; else idx16[at] = ids[i];
            if (!restart || ids[i] != cut)
               ids[i] += vertex_offset;
         }
         for (uint32_t i = 0; i <= count; i++) {
            if (i == count || (restart && ids[i] == cut)) {
               np += assemble(topos[t].vk, ids + start, i - start, prims + np);
               start = i + 1;
            }
         }
         for (uint32_t in = first_instance; in < first_instance + instances; in++)
         for (uint32_t p = 0; p < np; p++)
            for (uint32_t k = 0; k < (dyn ? p % 4 : 1); k++) {
               want[n] = prims[p];
               for (int v = 0; v < (int[]){1, 2, 3, 4, 6}[topos[t].in]; v++)
                  want[n].v[v] |= in << 17;
               want[n].prim = p;
               want[n++].copy = k;
            }

         snprintf(current, sizeof(current), "%s%s%s%s %s %d bit, %u indices from %u, vertex offset %u, %u instances from %u", topos[t].name, dyn ? " dynamic" : "", restart ? " restart" : "",
                  last ? " last" : "", indirect ? "indirect" : "direct", wide ? 32 : 16, count,
                  first_index, vertex_offset, instances, first_instance);
         memset(got, 0xee, (n + 8 < MAX_OUT ? n + 8 : MAX_OUT) * sizeof(*got));
         counter[0] = 0xdeadbeef;
         *cmd = (VkDrawIndexedIndirectCommand){count, instances, first_index, vertex_offset, first_instance};
         vkResetCommandPool(dev, pool, 0);
         vkBeginCommandBuffer(cb, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO});
         vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {16, 16}}, .layerCount = 1});
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe);
         vkCmdBindIndexBuffer(cb, idxbuf, 0, wide ? VK_INDEX_TYPE_UINT32 : VK_INDEX_TYPE_UINT16);
         vkCmdBindVertexBuffers(cb, 0, 3, vbs, (VkDeviceSize[]){0, 0, 0});
         bind_xfb(cb, 0, 1, &xfbbuf, &(VkDeviceSize){0}, &(VkDeviceSize){MAX_OUT * sizeof(*got)});
         begin_xfb(cb, 0, 0, NULL, NULL);
         if (indirect)
            vkCmdDrawIndexedIndirect(cb, indbuf, 0, 1, sizeof(*cmd));
         else
            vkCmdDrawIndexed(cb, count, instances, first_index, vertex_offset, first_instance);
         end_xfb(cb, 0, 1, &cntbuf, &(VkDeviceSize){0});
         vkCmdEndRendering(cb);
         vkCmdPipelineBarrier2(cb, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
            .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, VK_PIPELINE_STAGE_2_TRANSFORM_FEEDBACK_BIT_EXT,
               VK_ACCESS_2_TRANSFORM_FEEDBACK_WRITE_BIT_EXT | VK_ACCESS_2_TRANSFORM_FEEDBACK_COUNTER_WRITE_BIT_EXT, VK_PIPELINE_STAGE_2_HOST_BIT, VK_ACCESS_2_HOST_READ_BIT}});
         CHECK(vkEndCommandBuffer(cb));
         CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb}, NULL));
         CHECK(vkQueueWaitIdle(queue));

         const int nv = (int[]){1, 2, 3, 4, 6}[topos[t].in];
         uint32_t wrong = 0, first = 0;
         for (uint32_t i = 0; i < n; i++) {
            /* Lines keep their order, triangles may start anywhere */
            int ok = got[i].prim == want[i].prim && got[i].copy == want[i].copy &&
                     (nv == 3 || nv == 6 ? same_prim(want[i].v, got[i].v, nv, nv / 3)
                                         : !memcmp(want[i].v, got[i].v, nv * 4));
            if (!ok && !wrong++)
               first = i;
            if (!ok && getenv("GS_CHECK_DUMP") && bad < 3)
               printf("  [%u] got %u.%u (%d %d %d %d %d %d) want %u.%u (%d %d %d %d %d %d)\n", i, got[i].prim, got[i].copy,
                      got[i].v[0], got[i].v[1], got[i].v[2], got[i].v[3], got[i].v[4], got[i].v[5], want[i].prim, want[i].copy,
                      want[i].v[0], want[i].v[1], want[i].v[2], want[i].v[3], want[i].v[4], want[i].v[5]);
         }
         int past = n < MAX_OUT && got[n].prim != 0xeeeeeeee;
         cases++;
         if (wrong || past || counter[0] != n * sizeof(*got)) {
            /* The first two of every topology and pipeline kind */
            static int last_kind = -1, of_kind;
            const int kind = t * 8 + dyn * 4 + restart * 2 + last;
            of_kind = kind == last_kind ? of_kind + 1 : 0;
            last_kind = kind;
            bad++;
            if (of_kind < 2)
               printf("FAIL %s: %u of %u wrong, first %u (prim %u.%u, want %u.%u), %s, counter %u want %zu\n",
                      current, wrong, n, first, got[first].prim, got[first].copy, want[first].prim, want[first].copy,
                      past ? "wrote too much" : "end ok", counter[0], n * sizeof(*got));
         }
      }
      vkDestroyPipeline(dev, pipe, NULL);
   }
   printf("%d cases, %d wrong\n", cases, bad);
   return bad != 0;
}

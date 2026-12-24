/*
 * A draw whose vertex, tessellation or geometry shader writes gl_ViewportIndex and gl_Layer
 * gives the picture that a draw for each viewport and layer alone gives (patch 0147). The
 * driver draws once per viewport. So this also asks: do indirect draws and attributes that
 * change with the instance survive the second time, are primitives counted once, does a shader
 * that writes memory run once, and is the draw after it unharmed.
 *
 *   vport_test [-v] [filter ...]
 */
#include "vkt.h"
#include "vport_shaders.h"

#define W 128
#define LAYERS 2
#define VPS 4
#define N 36
#define INST 16

static const struct { uint32_t n, inst, first, first_inst; } draws[] = {{12, 3, 0, 2}, {18, 1, 12, 0}, {6, 5, 30, 7}};
static const VkViewport vps[VPS] = {{0, 0, 60, 60, 0, 1}, {64, 2, 50, 62, 0, 1}, {0, 64, 64, 40, 0, 1}, {70, 70, 58, 58, 0, 1}};
static const VkRect2D scs[VPS] = {{{0, 0}, {60, 60}}, {{70, 0}, {58, 64}}, {{0, 64}, {64, 64}}, {{64, 64}, {60, 64}}};

static struct binds b;
static struct buf vb, inb, ib, cmd, icmd, count, hits;
static VkQueryPool queries;
static uint32_t prims;

static void draw(VkCommandBuffer cb, int kind)
{
   for (unsigned i = 0; i < ARRAY(draws) && kind < 2; i++) {
      if (kind == 0)
         vkCmdDraw(cb, draws[i].n, draws[i].inst, draws[i].first, draws[i].first_inst);
      else
         vkCmdDrawIndexed(cb, draws[i].n, draws[i].inst, draws[i].first, 0, draws[i].first_inst);
   }
   if (kind == 2)
      vkCmdDrawIndirect(cb, cmd.b, 0, ARRAY(draws), 16);
   else if (kind == 3)
      vkCmdDrawIndexedIndirect(cb, icmd.b, 0, ARRAY(draws), 20);
   else if (kind == 4)
      vkCmdDrawIndirectCount(cb, cmd.b, 0, count.b, 0, ARRAY(draws) + 1, 16);
}

/* p draws to vp and layer; vp -1: to all, and last after it to viewport 0 of layer 0 */
static void pass(const struct img *im, VkImageView view, VkPipeline p, VkPipeline last, int vp, uint32_t layer, int kind, int clear)
{
   VkCommandBuffer cb = cb_begin();
   if (clear) {
      img_layout(cb, im);
      vkCmdClearColorImage(cb, im->i, VK_IMAGE_LAYOUT_GENERAL, &(VkClearColorValue){.uint32 = {7, 7, 7, 0}}, 1, &(VkImageSubresourceRange){VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, LAYERS});
      barrier_all(cb);
   }
   vkCmdResetQueryPool(cb, queries, 0, 1);
   vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {W, W}}, .layerCount = view == im->v ? LAYERS : 1, .colorAttachmentCount = 1,
      .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
         .loadOp = VK_ATTACHMENT_LOAD_OP_LOAD, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
   vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
   vkCmdBindIndexBuffer(cb, ib.b, 0, VK_INDEX_TYPE_UINT16);
   vkCmdBindVertexBuffers(cb, 0, 2, (VkBuffer[]){vb.b, inb.b}, (VkDeviceSize[]){0, 0});
   if (p) {
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
      vkCmdSetViewport(cb, 0, vp < 0 ? VPS : 1, &vps[vp < 0 ? 0 : vp]);
      vkCmdSetScissor(cb, 0, vp < 0 ? VPS : 1, &scs[vp < 0 ? 0 : vp]);
      vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 8, (uint32_t[]){vp, layer});
      vkCmdBeginQuery(cb, queries, 0, 0);
      draw(cb, kind);
      vkCmdEndQuery(cb, queries, 0);
   }
   if (last) {
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, last);
      vkCmdSetViewport(cb, 0, 1, vps);
      vkCmdSetScissor(cb, 0, 1, scs);
      vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 8, (uint32_t[]){2, 0});
      draw(cb, kind);
   }
   vkCmdEndRendering(cb);
   barrier_all(cb);
   cb_run(cb);
   if (p)
      CHECK(vkGetQueryPoolResults(dev, queries, 0, 1, 4, &prims, 4, VK_QUERY_RESULT_WAIT_BIT));
}

static void read_back(const struct img *im, struct buf *out)
{
   VkCommandBuffer cb = cb_begin();
   vkCmdCopyImageToBuffer(cb, im->i, VK_IMAGE_LAYOUT_GENERAL, out->b, 1, &(VkBufferImageCopy){.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, LAYERS}, .imageExtent = {W, W, 1}});
   barrier_all(cb);
   cb_run(cb);
}

int main(int argc, char **argv)
{
   int verbose = 0, right = 0, wrong = 0;
   argc--; argv++;
   if (argc && !strcmp(argv[0], "-v")) { verbose = 1; argc--; argv++; }
   vkt_init(&(VkPhysicalDeviceVulkan12Features){VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES,
      &(VkPhysicalDevicePrimitivesGeneratedQueryFeaturesEXT){VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PRIMITIVES_GENERATED_QUERY_FEATURES_EXT, .primitivesGeneratedQuery = 1},
      .drawIndirectCount = 1, .shaderOutputLayer = 1, .shaderOutputViewportIndex = 1}, (const char *[]){"VK_EXT_primitives_generated_query"}, 1);
   CHECK(vkCreateQueryPool(dev, &(VkQueryPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_PRIMITIVES_GENERATED_EXT, .queryCount = 1}, NULL, &queries));

   vb = buf_new(N * 4); inb = buf_new(INST * 4); ib = buf_new(N * 2); hits = buf_new(4); count = buf_new(4);
   cmd = buf_new(16 * (ARRAY(draws) + 1)); icmd = buf_new(20 * ARRAY(draws));
   struct buf got = buf_new(W * W * 16 * LAYERS), ref = buf_new(W * W * 16 * LAYERS);
   uint32_t vertices = 0;
   for (uint32_t i = 0; i < N; i++) {
      ((uint32_t *)vb.p)[i] = i / 3 * 4 + i % 3;
      ((uint16_t *)ib.p)[i] = N - 1 - i;
   }
   for (uint32_t i = 0; i < INST; i++)
      ((uint32_t *)inb.p)[i] = 11 + 3 * i;
   for (uint32_t i = 0; i < ARRAY(draws); i++) {
      memcpy((char *)cmd.p + 16 * i, (uint32_t[]){draws[i].n, draws[i].inst, draws[i].first, draws[i].first_inst}, 16);
      memcpy((char *)icmd.p + 20 * i, (uint32_t[]){draws[i].n, draws[i].inst, draws[i].first, 0, draws[i].first_inst}, 20);
      vertices += draws[i].n * draws[i].inst;
   }
   *(uint32_t *)count.p = ARRAY(draws);
   b = binds_new((const struct buf *[]){&hits}, 1, 8);
   struct img im = img_new(VK_FORMAT_R32G32B32A32_UINT, W, W, LAYERS, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
   VkImageView one[LAYERS];
   for (int i = 0; i < LAYERS; i++)
      CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = im.i, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = im.f,
         .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, i, 1}}, NULL, &one[i]));
   const VkPipelineVertexInputStateCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
      .vertexBindingDescriptionCount = 2, .pVertexBindingDescriptions = (VkVertexInputBindingDescription[]){{0, 4, VK_VERTEX_INPUT_RATE_VERTEX}, {1, 4, VK_VERTEX_INPUT_RATE_INSTANCE}},
      .vertexAttributeDescriptionCount = 2, .pVertexAttributeDescriptions = (VkVertexInputAttributeDescription[]){{0, 0, VK_FORMAT_R32_UINT, 0}, {1, 1, VK_FORMAT_R32_UINT, 0}}};

   static const char *const stages[] = {"vs", "wire", "dots", "stores", "tes", "gs"}, *const kinds[] = {"direct", "indexed", "indirect", "indexed_indirect", "indirect_count"};
   for (unsigned st = 0; st < ARRAY(stages); st++)
   for (int kind = 0; kind < 5; kind++) {
      snprintf(vkt_name, sizeof(vkt_name), "%s/%s", stages[st], kinds[kind]);
      int want = !argc;
      for (int i = 0; i < argc; i++)
         want |= strstr(vkt_name, argv[i]) != NULL;
      if (!want)
         continue;
      const int tes = st == 4, gs = st == 5;
      uint32_t stores = 0;
      const VkSpecializationInfo si = {1, (VkSpecializationMapEntry[]){{0, 0, 4}}, 4, &stores};
      struct pipe pp = {.vs = tes || gs ? MOD(vport_pass_vert) : MOD(vport_vsref_vert), .tcs = tes ? MOD(vport_tcs_tesc) : NULL, .tes = tes ? MOD(vport_tesref_tese) : NULL,
         .gs = gs ? MOD(vport_gsref_geom) : NULL, .fs = MOD(vport_fsref_frag), .layout = b.pl, .spec = &si, .topo = tes ? VK_PRIMITIVE_TOPOLOGY_PATCH_LIST : VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
         .patch = 3, .mode = st == 1 ? VK_POLYGON_MODE_LINE : st == 2 ? VK_POLYGON_MODE_POINT : VK_POLYGON_MODE_FILL, .color = {im.f}, .ncolor = 1, .w = W, .h = W, .vi = &vi,
         .dyn = (VkDynamicState[]){VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR}, .ndyn = 2};
      /* The reference never draws indirectly */
      VkPipeline r = pipe_new(&pp);
      for (int i = 0; i < VPS * LAYERS; i++)
         pass(&im, one[i / VPS], r, NULL, i % VPS, i / VPS, kind & 1, i == 0);
      const uint32_t ref_prims = prims;
      pass(&im, one[0], NULL, r, 0, 0, kind & 1, 0);
      read_back(&im, &ref);

      stores = st == 3;
      if (tes)
         pp.tes = MOD(vport_tes_tese);
      else if (gs)
         pp.gs = MOD(vport_gs_geom);
      else
         pp.vs = MOD(vport_vs_vert);
      pp.fs = MOD(vport_fs_frag);
      pp.nvp = VPS;
      VkPipeline p = pipe_new(&pp);
      memset(hits.p, 0, 4);
      pass(&im, im.v, p, r, -1, 0, kind, 1);
      read_back(&im, &got);
      vkDestroyPipeline(dev, p, NULL);
      vkDestroyPipeline(dev, r, NULL);

      int bad = 0, drawn = 0;
      char first[200] = "";
      for (uint32_t i = 0; i < W * W * LAYERS; i++) {
         const uint32_t *g = (uint32_t *)got.p + i * 4, *e = (uint32_t *)ref.p + i * 4;
         drawn += e[3] != 0;
         if (memcmp(g, e, 16) && !bad++)
            snprintf(first, sizeof(first), "layer %u, pixel %u,%u: %x %x %x %x, not %x %x %x %x", i / W / W, i % W, i / W % W, g[0], g[1], g[2], g[3], e[0], e[1], e[2], e[3]);
      }
      const uint32_t h = *(uint32_t *)hits.p;
      if (h != (stores ? vertices : 0) && !bad++)
         snprintf(first, sizeof(first), "the vertex shader ran %u times, not %u", h, vertices);
      if (prims != ref_prims && !bad++)
         snprintf(first, sizeof(first), "%u primitives counted, not %u", prims, ref_prims);
      if (!drawn && !bad++)
         snprintf(first, sizeof(first), "the reference is empty");
      if (bad)
         wrong++, printf("WRONG %s: %d, first: %s\n", vkt_name, bad, first);
      else
         right++;
      if (verbose && !bad)
         printf("right %s: %d pixels, %u primitives\n", vkt_name, drawn, prims);
      fflush(stdout);
   }
   printf("%d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

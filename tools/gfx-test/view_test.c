/*
 * A draw to several views at once (multiview) gives each view the picture that a draw to it
 * alone gives, also when the driver runs the vertex shader as a compute shader: because it
 * writes memory (D-0024), or for lines and points as polygon mode.
 *
 *   view_test [-v] [filter ...]
 *
 * Vulkan asks for at least one run of the vertex shader per vertex, and one per view if it asks
 * for the view. More are a waste, and wrong for programs that count: they fail the test.
 */
#include "vkt.h"
#include "view_shaders.h"

#define W 128
#define VIEWS 6
#define N 60

static void draw(const struct img *im, VkImageView view, uint32_t mask, VkPipeline p, const struct binds *b, uint32_t v, const struct buf *ib, const struct buf *cmd, int kind, uint32_t inst)
{
   VkCommandBuffer cb = cb_begin();
   if (!v)
      img_layout(cb, im);
   if (mask) {
      vkCmdClearColorImage(cb, im->i, VK_IMAGE_LAYOUT_GENERAL, &(VkClearColorValue){.uint32 = {7, 7, 7, 7}}, 1, &(VkImageSubresourceRange){VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, VIEWS});
      barrier_all(cb);
   }
   vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {W, W}}, .layerCount = 1, .viewMask = mask, .colorAttachmentCount = 1,
      .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
         .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE, .clearValue = {.color = {.uint32 = {1, 2, 3, 4}}}}});
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
   vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b->pl, 0, 1, &b->ds, 0, NULL);
   vkCmdPushConstants(cb, b->pl, VK_SHADER_STAGE_ALL, 0, 8, (uint32_t[]){v, N});
   vkCmdBindIndexBuffer(cb, ib->b, 0, VK_INDEX_TYPE_UINT16);
   if (kind == 0)
      vkCmdDraw(cb, N, inst, 0, 0);
   else if (kind == 1)
      vkCmdDrawIndexed(cb, N, inst, 0, 0, 0);
   else
      vkCmdDrawIndirect(cb, cmd->b, 0, 1, 16);
   vkCmdEndRendering(cb);
   barrier_all(cb);
   cb_run(cb);
}

static void read_back(const struct img *im, struct buf *out)
{
   VkCommandBuffer cb = cb_begin();
   vkCmdCopyImageToBuffer(cb, im->i, VK_IMAGE_LAYOUT_GENERAL, out->b, 1, &(VkBufferImageCopy){.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, VIEWS}, .imageExtent = {W, W, 1}});
   barrier_all(cb);
   cb_run(cb);
}

int main(int argc, char **argv)
{
   int verbose = 0, right = 0, wrong = 0;
   argc--; argv++;
   if (argc && !strcmp(argv[0], "-v")) { verbose = 1; argc--; argv++; }
   vkt_init(&(VkPhysicalDeviceVulkan11Features){VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_FEATURES, .multiview = 1}, NULL, 0);
   struct buf hits = buf_new(N * VIEWS * 4), ib = buf_new(N * 2), cmd = buf_new(16), got = buf_new(W * W * 16 * VIEWS), ref = buf_new(W * W * 16 * VIEWS);
   for (int i = 0; i < N; i++)
      ((uint16_t *)ib.p)[i] = N - 1 - i;
   struct binds b = binds_new((const struct buf *[]){&hits}, 1, 8);
   struct img im = img_new(VK_FORMAT_R32G32B32A32_UINT, W, W, VIEWS, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
   VkImageView one[VIEWS];
   for (int i = 0; i < VIEWS; i++)
      CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = im.i, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = im.f,
         .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, i, 1}}, NULL, &one[i]));

   static const struct { const char *n; VkPrimitiveTopology t; VkPolygonMode m; } prims[] = {
      {"tris", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST}, {"strip", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP}, {"lines", VK_PRIMITIVE_TOPOLOGY_LINE_LIST}, {"points", VK_PRIMITIVE_TOPOLOGY_POINT_LIST},
      {"wire", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, VK_POLYGON_MODE_LINE}, {"dots", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, VK_POLYGON_MODE_POINT}};
   static const char *const kinds[] = {"direct", "indexed", "indirect"};
   static const uint32_t masks[] = {0x1, 0x2, 0x3, 0xb, 0x3f};

   for (unsigned pi = 0; pi < ARRAY(prims); pi++)
   for (uint32_t by_view = 0; by_view < 2; by_view++)
   for (int kind = 0; kind < 3; kind++)
   for (uint32_t inst = 1; inst <= 3; inst += 2) {
      int have_ref = 0;
      for (unsigned mi = 0; mi < ARRAY(masks); mi++)
      for (uint32_t stores = 0; stores < 2; stores++) {
         const uint32_t mask = masks[mi];
         snprintf(vkt_name, sizeof(vkt_name), "%s/%s/%s/x%u/views%x/%s", prims[pi].n, by_view ? "by_view" : "same", kinds[kind], inst, mask, stores ? "stores" : "plain");
         int want = !argc;
         for (int i = 0; i < argc; i++)
            want |= strstr(vkt_name, argv[i]) != NULL;
         if (!want)
            continue;
         memcpy(cmd.p, (uint32_t[]){N, inst, 0, 0}, 16);
         uint32_t spec[3] = {0, 0, by_view};
         const VkSpecializationInfo si = {3, (VkSpecializationMapEntry[]){{0, 0, 4}, {1, 4, 4}, {2, 8, 4}}, 12, spec};
         struct pipe pp = {.vs = MOD(view_draw_vert), .fs = MOD(view_draw_frag), .layout = b.pl, .spec = &si, .topo = prims[pi].t, .mode = prims[pi].m,
            .color = {im.f}, .ncolor = 1, .w = W, .h = W};
         if (!have_ref) {
            VkPipeline p = pipe_new(&pp);
            for (uint32_t v = 0; v < VIEWS; v++)
               draw(&im, one[v], 0, p, &b, v, &ib, &cmd, kind, inst);
            read_back(&im, &ref);
            vkDestroyPipeline(dev, p, NULL);
            have_ref = 1;
         }
         spec[0] = 1;
         spec[1] = stores;
         pp.views = mask;
         VkPipeline p = pipe_new(&pp);
         memset(hits.p, 0, hits.size);
         draw(&im, im.v, mask, p, &b, 0, &ib, &cmd, kind, inst);
         read_back(&im, &got);
         vkDestroyPipeline(dev, p, NULL);

         int bad = 0;
         char first[200] = "";
         for (uint32_t v = 0; v < VIEWS; v++)
            for (uint32_t i = 0; i < W * W; i++) {
               const uint32_t *g = (uint32_t *)got.p + (v * W * W + i) * 4, *r = (uint32_t *)ref.p + (v * W * W + i) * 4, untouched[4] = {7, 7, 7, 7};
               if (!(mask >> v & 1))
                  r = untouched;
               if (memcmp(g, r, 16) && !bad++)
                  snprintf(first, sizeof(first), "view %u, pixel %u,%u: %x %x %x %x, not %x %x %x %x", v, i % W, i / W, g[0], g[1], g[2], g[3], r[0], r[1], r[2], r[3]);
            }
         for (uint32_t v = 0; v < VIEWS; v++)
            for (uint32_t i = 0; i < N; i++) {
               const uint32_t h = ((uint32_t *)hits.p)[v * N + i], views = by_view ? 1 : __builtin_popcount(mask);
               const int on = stores && (by_view ? mask >> v & 1 : v == 0);
               if ((on ? h < inst || h > inst * views : h != 0) && !bad++)
                  snprintf(first, sizeof(first), "view %u, vertex %u ran %u times", v, i, h);
            }
         if (bad)
            wrong++, printf("WRONG %s: %d, first: %s\n", vkt_name, bad, first);
         else
            right++;
         if (verbose && !bad)
            printf("right %s\n", vkt_name);
         fflush(stdout);
      }
   }
   printf("%d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

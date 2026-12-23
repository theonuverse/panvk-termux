/*
 * D-0024 test: a geometry shader that writes memory runs exactly once for each input primitive
 * and invocation, and what it emits can depend on the results of its atomics. Transform feedback
 * has to capture all of it in the order of the primitives.
 *
 *   gs_test [-v] [-r n] [filter ...]
 *
 * -r <n>: every case n times. Several at a time find what is missing between CPU and GPU.
 */
#include "vkt.h"
#include "gs_shaders.h"

int main(int argc, char **argv)
{
   int i, verbose = 0, repeats = 1;
   for (i = 1; i < argc && argv[i][0] == '-'; i++)
      if (argv[i][1] == 'r')
         repeats = atoi(argv[++i]);
      else
         verbose = 1;
   vkt_usage = VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT;
   vkt_init(&(VkPhysicalDeviceTransformFeedbackFeaturesEXT){.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT, .transformFeedback = 1},
            (const char *[]){"VK_EXT_transform_feedback"}, 1);
   if (!feats.vertexPipelineStoresAndAtomics || !feats.geometryShader) {
      printf("NOT SUPPORTED: vertexPipelineStoresAndAtomics or geometryShader\n");
      return 1;
   }
#define FN(n) const PFN_##n n = (PFN_##n)vkGetDeviceProcAddr(dev, #n)
   FN(vkCmdBindTransformFeedbackBuffersEXT);
   FN(vkCmdBeginTransformFeedbackEXT);
   FN(vkCmdEndTransformFeedbackEXT);

   static const struct { const char *n; VkPrimitiveTopology t; } topos[] = {{"tris", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST}, {"tristrip", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP}};
   static const char *const enames[] = {"one", "dynamic", "result", "none"}, *const xnames[] = {"plain", "xfb", "query"}, *const dnames[] = {"direct", "indirect", "indexed"};
   static const uint32_t sizes[] = {1, 40, 3000, 60000};
   int right = 0, wrong = 0;
   struct img im = img_new(VK_FORMAT_R8G8B8A8_UNORM, 512, 512, 1, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
   VkCommandBuffer cb = cb_begin();
   img_layout(cb, &im);
   cb_run(cb);
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &(VkQueryPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_TRANSFORM_FEEDBACK_STREAM_EXT, .queryCount = 1}, NULL, &qp));

   for (unsigned tp = 0; tp < ARRAY(topos); tp++)
   for (uint32_t emit = 0; emit < 4; emit++)
   for (int xfb = 0; xfb < 3; xfb++)
   for (int how = 0; how < 3; how++)
   for (unsigned s = 0; s < ARRAY(sizes); s++)
   for (uint32_t inst_n = 1; inst_n <= 5; inst_n += 4)
   for (int discard = 0; discard < 2; discard++) {
      const uint32_t prims = sizes[s], verts = tp ? prims + 2 : prims * 3, keys = prims * inst_n * 2;
      if (inst_n > 1 && s == 3) continue;
      snprintf(vkt_name, sizeof(vkt_name), "%s/%s/%s/%s/%u%s%s", topos[tp].n, enames[emit], xnames[xfb], dnames[how], prims, inst_n > 1 ? "x5" : "", discard ? "/discard" : "");
      int skip = i < argc;
      for (int k = i; k < argc; k++)
         skip &= !strstr(vkt_name, argv[k]);
      if (skip) continue;

      struct buf hits = buf_new(keys * 4), tickets = buf_new(keys * 4), total = buf_new(16), seen = buf_new(16), xb = buf_new(keys * 6 * 32 + 64), args = buf_new(64), ib = buf_new(verts * 4);
      struct binds b = binds_new((const struct buf *[]){&hits, &tickets, &total, &seen}, 4, 16);
      struct pipe pp = {.vs = MOD(gs_once_vert), .gs = MOD(gs_once_geom), .fs = MOD(gs_once_frag), .layout = b.pl, .spec = &(VkSpecializationInfo){1, &(VkSpecializationMapEntry){0, 0, 4}, 4, &emit},
         .topo = topos[tp].t, .discard = discard, .color = {im.f}, .ncolor = 1, .w = 512, .h = 512};
      VkPipeline p = pipe_new(&pp);
      for (uint32_t k = 0; k < verts; k++) ((uint32_t *)ib.p)[k] = k;
      memcpy(args.p, (uint32_t[]){verts, inst_n, 0, 0}, 16);

      for (int r = 0; r < repeats; r++) {
         memset(hits.p, 0, hits.size); memset(tickets.p, 0xff, tickets.size); memset(total.p, 0, 16); memset(seen.p, 0, 16); memset(xb.p, 0xee, xb.size);
         cb = cb_begin();
         vkCmdResetQueryPool(cb, qp, 0, 1);
         vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {512, 512}}, .layerCount = 1, .colorAttachmentCount = 1,
            .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = im.v, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
               .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
         vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
         vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 4, &prims);
         vkCmdBindTransformFeedbackBuffersEXT(cb, 0, 1, &xb.b, &(VkDeviceSize){0}, &xb.size);
         vkCmdBindIndexBuffer(cb, ib.b, 0, VK_INDEX_TYPE_UINT32);
         if (xfb == 2) vkCmdBeginQuery(cb, qp, 0, 0);
         if (xfb) vkCmdBeginTransformFeedbackEXT(cb, 0, 0, NULL, NULL);
         if (how == 1) vkCmdDrawIndirect(cb, args.b, 0, 1, 0);
         else if (how == 2) vkCmdDrawIndexed(cb, verts, inst_n, 0, 0, 0);
         else vkCmdDraw(cb, verts, inst_n, 0, 0);
         if (xfb) vkCmdEndTransformFeedbackEXT(cb, 0, 0, NULL, NULL);
         if (xfb == 2) vkCmdEndQuery(cb, qp, 0);
         vkCmdEndRendering(cb);
         barrier(cb, VK_PIPELINE_STAGE_2_GEOMETRY_SHADER_BIT | VK_PIPELINE_STAGE_2_TRANSFORM_FEEDBACK_BIT_EXT | VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT,
                 VK_ACCESS_2_SHADER_WRITE_BIT | VK_ACCESS_2_TRANSFORM_FEEDBACK_WRITE_BIT_EXT, VK_PIPELINE_STAGE_2_HOST_BIT, VK_ACCESS_2_HOST_READ_BIT);
         cb_run(cb);

         const uint32_t *h = hits.p, *tk = tickets.p, *sn = seen.p, (*x)[8] = xb.p;
         uint32_t missing = 0, more = 0, badt = 0, badx = 0, out = 0;
         uint8_t *used = calloc(keys, 1);
         for (uint32_t k = 0; k < keys; k++) {
            missing += h[k] == 0;
            more += h[k] > 1;
            if (tk[k] >= keys || used[tk[k]]++) badt++;
            const uint32_t n = emit == 0 ? 1 : emit == 1 ? hash(k) % 3 : emit == 2 ? 1 + (tk[k] & 1) : 0;
            for (uint32_t v = 0; v < n * 3 && xfb; v++, out++)
               badx += x[out][0] != k || x[out][1] != tk[k] || x[out][2] != v / 3 || x[out][3] != hash(k ^ tk[k] * 7 ^ v / 3) ||
                       fabsf(((const float *)x[out])[4] - ((hash(k) & 1023) / 520.0f - 1.0f + (v % 3 == 1 ? .02f : 0) * (1 + v / 3))) > 1e-5f;
         }
         free(used);
         const uint32_t behind = xfb && x[out][0] != 0xeeeeeeee;
         uint64_t q[2] = {out / 3, out / 3};
         if (xfb == 2) CHECK(vkGetQueryPoolResults(dev, qp, 0, 1, 16, q, 16, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
         const uint32_t tot = *(uint32_t *)total.p;
         const int pixels = !discard && emit != 3 && keys > 4;
         const int ok = !missing && !more && !badt && !badx && !behind && tot == keys && q[0] == out / 3 && q[1] == out / 3 && !sn[1] && (pixels ? sn[0] != 0 : sn[0] == 0 || keys <= 4);
         if (ok) right++; else wrong++;
         if ((!ok && wrong < 40) || verbose)
            printf("%s %s: %u runs for %u, %u missing, %u more than once, %u bad tickets, %u of %u captured vertices bad%s, queries %llu %llu, %u pixels, %u bad\n", ok ? "right" : "WRONG", vkt_name, tot, keys, missing, more, badt,
                   badx, out, behind ? " and more behind" : "", (unsigned long long)q[0], (unsigned long long)q[1], sn[0], sn[1]);
         fflush(stdout);
      }
      vkDestroyPipeline(dev, p, NULL);
      binds_free(&b);
      buf_free(&hits); buf_free(&tickets); buf_free(&total); buf_free(&seen); buf_free(&xb); buf_free(&args); buf_free(&ib);
   }
   printf("gs_test: %d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

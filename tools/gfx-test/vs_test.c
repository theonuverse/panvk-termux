/*
 * D-0024 test: how often a vertex shader runs for each vertex, and whether everything it writes
 * to a buffer arrives.
 *
 *   vs_test [-v] [-p] [-r n] [filter ...]
 *
 * -r <n>: n times the same small draw with the same buffers, which the CPU empties before each.
 * Several at a time find what is missing between CPU and GPU.
 * -p prints what the shader logs, for experiments with the driver.
 *
 * Vulkan asks for at least one run for every vertex that is drawn. A draw without index buffer
 * must not run it twice: programs count on it, although the text of the API leaves it open.
 */
#include "vkt.h"
#include "vs_shaders.h"

static int verbose, probe, repeats;

struct test {
   const char *topo_name; VkPrimitiveTopology topo;
   int index;                 /* 0 none, 1 every vertex once, 2 a grid that shares vertices, 3 with restart */
   uint32_t n, instances;
   int fs;                    /* 0 rasterizer discard, 1 no varyings, 2 varyings, 3 no fragment shader, 4 varyings with an atomic's result */
   int psiz;
   uint32_t mode;             /* see the shader */
   int cull;
};

static void begin(VkCommandBuffer cb, const struct img *im)
{
   vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {512, 512}}, .layerCount = 1, .colorAttachmentCount = 1,
      .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = im->v, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
         .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
}

static int reuse(const struct img *im, int n)
{
   struct buf hits = buf_new(4096 * 4), plain = buf_new(4096 * 8), total = buf_new(16), log = buf_new(1 << 16);
   struct binds b = binds_new((const struct buf *[]){&hits, &plain, &total, &log}, 4, 16);
   const uint32_t spec[3] = {1, 0, 0};
   const VkSpecializationInfo si = {3, (VkSpecializationMapEntry[]){{0, 0, 4}, {1, 4, 4}, {2, 8, 4}}, 12, spec};
   const uint32_t spec2[3] = {2, 1, 0};
   VkSpecializationInfo si2 = si;
   si2.pData = spec2;
   struct pipe pp = {.vs = MOD(vs_store_vert), .fs = MOD(vs_store_frag), .layout = b.pl, .spec = &si, .topo = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
      .color = {im->f}, .ncolor = 1, .w = 512, .h = 512};
   const VkPipeline first = pipe_new(&pp), p[2] = {first, (pp.spec = &si2, pipe_new(&pp))};
   int wrong = 0;
   for (int k = 0; k < n; k++) {
      const uint32_t count = 3 * (1 + hash(k) % 1300);
      memset(hits.p, 0, hits.size);
      memset(plain.p, 0, plain.size);
      memset(total.p, 0, total.size);
      VkCommandBuffer cb = cb_begin();
      begin(cb, im);
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p[k & 1]);
      vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
      vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 16, (uint32_t[]){0, 0, 6, 0});
      vkCmdDraw(cb, count, 1, 0, 0);
      vkCmdEndRendering(cb);
      barrier(cb, VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT, VK_ACCESS_2_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_2_HOST_BIT, VK_ACCESS_2_HOST_READ_BIT);
      cb_run(cb);
      const uint32_t *h = hits.p, (*pl)[2] = plain.p, got = *(uint32_t *)total.p;
      uint32_t bad = 0, badp = 0, extra = 0;
      for (uint32_t v = 0; v < 4096; v++) {
         bad += v < count && h[v] != 1;
         badp += v < count && pl[v][0] != hash(v);
         extra += v >= count && h[v];
      }
      if (got != count || bad || badp || extra) {
         if (wrong++ < 5)
            printf("WRONG repeat %d: %u vertices, total %u, %u wrong counts, %u wrong values, %u after the end\n", k, count, got, bad, badp, extra);
      }
   }
   return wrong;
}

int main(int argc, char **argv)
{
   int i;
   for (i = 1; i < argc && argv[i][0] == '-'; i++)
      if (argv[i][1] == 'r')
         repeats = atoi(argv[++i]);
      else
         *(argv[i][1] == 'p' ? &probe : &verbose) = 1;
   vkt_init(NULL, NULL, 0);
   if (!feats.vertexPipelineStoresAndAtomics) {
      printf("NOT SUPPORTED: vertexPipelineStoresAndAtomics\n");
      return 1;
   }
   static const struct { const char *n; VkPrimitiveTopology t; } topos[] = {
      {"points", VK_PRIMITIVE_TOPOLOGY_POINT_LIST}, {"lines", VK_PRIMITIVE_TOPOLOGY_LINE_LIST}, {"linestrip", VK_PRIMITIVE_TOPOLOGY_LINE_STRIP},
      {"tris", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST}, {"tristrip", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP}, {"trifan", VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN}};
   static const char *const inames[] = {"plain", "indexed", "shared", "restart"}, *const fnames[] = {"discard", "novary", "vary", "nofs", "result"},
      *const mnames[] = {"seen", "outside", "noarea", "nan"};
   static const uint32_t sizes[] = {6, 96, 6000, 300000};
   int right = 0, wrong = 0;
   struct img im = img_new(VK_FORMAT_R8G8B8A8_UNORM, 512, 512, 1, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
   VkCommandBuffer cb = cb_begin();
   img_layout(cb, &im);
   cb_run(cb);

   if (repeats) {
      const int bad = reuse(&im, repeats);
      printf("vs_test: %d of %d repeated draws wrong\n", bad, repeats);
      return bad != 0;
   }

   for (unsigned tp = 0; tp < ARRAY(topos); tp++)
   for (int index = 0; index < 4; index++)
   for (unsigned s = 0; s < ARRAY(sizes); s++)
   for (int fs = 0; fs < 5; fs++)
   for (uint32_t mode = 0; mode < 4; mode++)
   for (int inst_n = 1; inst_n <= 7; inst_n += 6) {
      struct test t = {topos[tp].n, topos[tp].t, index, sizes[s], inst_n, fs, tp == 0 || (s & 1), mode, (fs == 2 || fs == 4) && mode == 0 && s == 2};
      const int strip = tp == 2 || tp >= 4;
      if (inst_n > 1 && (s == 3 || mode)) continue;
      if (index == 3 && !strip) continue;
      snprintf(vkt_name, sizeof(vkt_name), "%s/%s/%s/%s/%u%s%s", t.topo_name, inames[index], fnames[fs], mnames[mode], t.n, inst_n > 1 ? "x7" : "", t.cull ? "/culled" : "");
      int skip = i < argc;
      for (int k = i; k < argc; k++)
         skip &= !strstr(vkt_name, argv[k]);
      if (skip) continue;

      struct buf hits = buf_new(t.n * t.instances * 4), plain = buf_new(t.n * t.instances * 8), total = buf_new(16), log = buf_new(1 << 16);
      struct buf ib = buf_new((t.n * 3 + 8) * 4), mid = buf_new(t.n * t.instances * 4);
      struct binds b = binds_new((const struct buf *[]){&hits, &plain, &total, &log}, 4, 16);
      const uint32_t spec[3] = {fs == 4 ? 2 : fs == 2, t.psiz, probe};
      const VkSpecializationInfo si = {3, (VkSpecializationMapEntry[]){{0, 0, 4}, {1, 4, 4}, {2, 8, 4}}, 12, spec};
      struct pipe pp = {.vs = MOD(vs_store_vert), .fs = fs == 0 || fs == 3 ? NULL : MOD(vs_store_frag), .layout = b.pl, .spec = &si, .topo = t.topo, .restart = index == 3,
         .cull = t.cull ? VK_CULL_MODE_FRONT_AND_BACK : 0, .discard = fs == 0, .color = {im.f}, .ncolor = 1, .w = 512, .h = 512};
      VkPipeline p = pipe_new(&pp);

      /* What is drawn, and how many references each vertex has */
      uint32_t *refs = calloc(t.n, 4), *idx = ib.p, ni = 0;
      if (index == 1) {
         /* The primitives in another order */
         for (uint32_t k = 0; k < t.n; k++) idx[ni++] = strip ? t.n - 1 - k : k / 6 * 7919u % (t.n / 6) * 6 + k % 6;
      } else if (index == 2) {
         for (uint32_t k = 0; k + 3 < t.n && ni + 6 <= t.n * 3; k += 2) {
            const uint32_t q[6] = {k, k + 1, k + 2, k + 2, k + 1, k + 3};
            for (int j = 0; j < 6; j++) idx[ni++] = q[j];
         }
         ni = ni / 6 * 6;
      } else if (index == 3) {
         for (uint32_t k = 0; k < t.n; k++) {
            if (k && k % 6 == 0) idx[ni++] = ~0u;
            idx[ni++] = k;
         }
      }
      for (uint32_t k = 0; k < (index ? ni : t.n); k++) {
         /* The hardware drops a line from a vertex to itself before it runs the vertex */
         if (tp == 1 && index && idx[k] == idx[k ^ 1]) continue;
         if (!index || idx[k] != ~0u) refs[index ? idx[k] : k]++;
      }

      cb = cb_begin();
      begin(cb, &im);
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
      vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
      const uint32_t base = index ? 0 : 12;
      vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 16, (uint32_t[]){base, t.n, tp == 5 ? 1u << 30 : strip ? 60 : 6, mode});
      if (index) {
         vkCmdBindIndexBuffer(cb, ib.b, 0, VK_INDEX_TYPE_UINT32);
         vkCmdDrawIndexed(cb, ni, t.instances, 0, 0, 0);
      } else {
         vkCmdDraw(cb, t.n, t.instances, base, 0);
      }
      vkCmdEndRendering(cb);
      /* The narrowest barrier that has to make the writes visible */
      barrier(cb, VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT, VK_ACCESS_2_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_2_COPY_BIT | VK_PIPELINE_STAGE_2_HOST_BIT,
              VK_ACCESS_2_TRANSFER_READ_BIT | VK_ACCESS_2_HOST_READ_BIT);
      vkCmdCopyBuffer(cb, hits.b, mid.b, 1, &(VkBufferCopy){0, 0, mid.size});
      barrier_all(cb);
      cb_run(cb);

      uint32_t missing = 0, once = 0, more = 0, most = 0, bad = 0, stale = 0, unwanted = 0;
      const uint32_t *h = hits.p, *m = mid.p, (*pl)[2] = plain.p;
      uint64_t sum = 0;
      for (uint32_t v = 0; v < t.n * t.instances; v++) {
         const uint32_t r = refs[v % t.n];
         sum += h[v];
         most = h[v] > most ? h[v] : most;
         if (!r) { unwanted += h[v] != 0 && tp != 1; continue; }
         if (!h[v]) { missing++; continue; }
         *(h[v] == 1 ? &once : &more) += 1;
         bad += pl[v][0] != hash(v) || pl[v][1] >= h[v];
         stale += m[v] != h[v];
      }
      /* More runs than references of the vertex would be wrong in any case */
      const uint32_t *tot = total.p;
      const uint32_t varbad = tot[1], pixels = tot[2];
      const uint32_t hub = index == 1 ? t.n - 1 : 0;
      if (tp == 5 && h[hub]) {  /* the hub of a fan runs again and again */
         for (uint32_t k = 0; k < t.instances; k++)
            more -= h[k * t.n + hub] > 1;
         most = more ? most : 1;
      }
      const int want_pixels = (mode == 0 || (mode == 2 && !tp)) && !(t.cull && tp >= 3) && (fs == 2 || fs == 4);
      const int ok = !missing && !bad && !stale && !unwanted && tot[0] == sum && (index >= 2 ? most <= 6 : !more) && !varbad && (!!pixels == want_pixels);
      if (ok) right++; else wrong++;
      if (!ok || verbose) {
         printf("%s %s: %u missing, %u once, %u more (up to %u), %u bad, %u stale, %u unwanted, total %u of %llu, varyings of %u pixels, %u bad\n", ok ? "right" : "WRONG", vkt_name, missing, once, more, most,
                bad, stale, unwanted, tot[0], (unsigned long long)sum, pixels, varbad);
         if (probe && t.n <= 96) {
            const uint32_t (*l)[4] = log.p;
            for (uint32_t k = 0; k < *(uint32_t *)total.p && k < 24; k++) printf("   vertex %u: %x %08x %08x\n", l[k][0], l[k][1], l[k][3], l[k][2]);
         }
      }
      fflush(stdout);
      vkDestroyPipeline(dev, p, NULL);
      binds_free(&b);
      buf_free(&hits); buf_free(&plain); buf_free(&total); buf_free(&log); buf_free(&ib); buf_free(&mid);
      free(refs);
   }
   printf("vs_test: %d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

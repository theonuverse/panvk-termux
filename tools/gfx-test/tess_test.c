/*
 * D-0022 test: tessellation of many patches with random levels, against what the CPU says.
 *
 *   tess_test [-v] [filter ...]
 *
 * image: every patch fills a cell of its own. Every pixel in there has to be covered exactly once
 *        by a triangle of this patch, with the right coordinates: no hole, no overlap, no mix-up.
 * xfb:   the tessellated primitives of every patch: how many there are, that they have the size of
 *        the patch together, which way round they are, and the points on the outer edges.
 */
#include "vkt.h"
#include "tess_shaders.h"

enum { TRI, QUAD, ISO };
enum { EQUAL, ODD, EVEN };

static float bits(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }
static float level(uint32_t id, uint32_t i, uint32_t high)
{
   const uint32_t h = hash(id * 8 + i), kind = hash(id) & 15;
   if (kind < high) return 1 + (h % 1008) / 16.0f;
   if (kind == 13) return i == (id & 3) ? id & 4 ? NAN : -(float)(h & 1) : 2;
   if (kind == 14) return 1;
   if (kind == 15) return i == (id & 3) ? 3 : 1;
   return 1 + (h % 80) / 16.0f;
}
/* Segments of an edge, as the text of the API has it */
static uint32_t segments(float l, int spacing)
{
   const uint32_t n = ceilf(fminf(fmaxf(l, spacing == EVEN ? 2 : 1), spacing == ODD ? 63 : 64));
   return spacing == EQUAL ? n : n + ((n & 1) != (spacing == ODD));
}
struct want { int culled; uint32_t outer[4], prims, points; int crowded; };
static struct want reference(uint32_t id, uint32_t high, int domain, int spacing)
{
   struct want w = {0};
   const int edges = domain == TRI ? 3 : domain == QUAD ? 4 : 2;
   uint32_t in[2], sum = 0, all_one = 1;
   for (int i = 0; i < edges; i++) {
      const float l = level(id, i, high);
      if (!(l > 0)) w.culled = 1;
      w.outer[i] = segments(l, domain == ISO && i == 0 ? EQUAL : spacing);
      sum += w.outer[i];
      all_one &= w.outer[i] == 1;
   }
   if (w.culled) return w;
   if (domain == ISO) {
      w.prims = w.outer[0] * w.outer[1];
      w.points = w.outer[0] * (w.outer[1] + 1);
      return w;
   }
   for (int i = 0; i < 2; i++) in[i] = segments(level(id, 4 + i, high), spacing);
   all_one &= in[0] == 1 && (domain == TRI || in[1] == 1);
   if (all_one) {
      w.prims = domain == TRI ? 1 : 2;
      w.points = domain == TRI ? 3 : 4;
      return w;
   }
   /* Inner level 1 with odd spacing: three segments, the first and the last have no length. Inner points of a
    * quad are on two of the edges. */
   for (int i = 0; i < 2; i++)
      if (in[i] == 1) {
         in[i] = spacing == ODD ? 3 : 2;
         w.crowded |= (spacing == ODD && domain == QUAD) << i;
      }
   if (domain == QUAD) {
      w.prims = sum + 2 * (in[0] - 2) + 2 * (in[1] - 2) + 2 * (in[0] - 2) * (in[1] - 2);
      w.points = sum + (in[0] - 1) * (in[1] - 1);
      return w;
   }
   uint32_t m = in[0] - 2;
   w.prims = sum + 3 * m;
   w.points = sum + (m ? 3 * m : 1);
   while (m > 1) {
      w.prims += 3 * m + 3 * (m - 2);
      m -= 2;
      w.points += m ? 3 * m : 1;
   }
   w.prims += m;
   return w;
}
static int by_value(const void *a, const void *b) { return (*(const float *)a > *(const float *)b) - (*(const float *)a < *(const float *)b); }
/* The points on an edge with n segments. The tessellator adds up steps that are rounded to 1 / 65536, up to 32
 * from each end, and the segment in the middle gets the rest. With fractional spacing, two segments are shorter. */
static int edge_ok(float *p, uint32_t have, uint32_t n, int spacing)
{
   uint32_t u = 0;
   qsort(p, have, 4, by_value);
   for (uint32_t i = 0; i < have; i++)
      if (!u || p[i] - p[u - 1] > 4e-5f) p[u++] = p[i];
   if (u != n + 1 || fabsf(p[0]) > 1e-6f || fabsf(p[n] - 1) > 1e-6f) return 0;
   float longest = 0;
   for (uint32_t i = 0; i < n; i++) longest = fmaxf(longest, p[i + 1] - p[i]);
   uint32_t shorter = 0;
   for (uint32_t i = 0; i <= n; i++) {
      if (fabsf(p[i] + p[n - i] - 1) > 3e-4f) return 0;
      if (spacing == EQUAL && fabsf(p[i] - (float)i / n) > 3e-4f) return 0;
      shorter += i < n && p[i + 1] - p[i] < longest - 6e-4f;
   }
   return shorter <= 2;
}

/* The evaluation shader with other execution modes */
static VkShaderModule tes_module(int domain, int spacing, int cw, int points)
{
   uint32_t *c = malloc(sizeof(tess_ref_tese));
   memcpy(c, tess_ref_tese, sizeof(tess_ref_tese));
   const uint32_t spacings[3] = {1, 3, 2}, domains[3] = {22, 24, 25};
   for (size_t i = 5; i < ARRAY(tess_ref_tese); i += c[i] >> 16) {
      if ((c[i] & 0xffff) != 16) continue;
      uint32_t *m = &c[i + 2];
      if (*m >= 1 && *m <= 3) *m = spacings[spacing];
      else if (*m == 4 || *m == 5) *m = cw ? 4 : 5;
      else if (*m == 10 && !points) *m = spacings[spacing];
      else if (*m == 22 || *m == 24 || *m == 25) *m = domains[domain];
   }
   VkShaderModule r = vkt_module(c, sizeof(tess_ref_tese));
   free(c);
   return r;
}

int main(int argc, char **argv)
{
   int i, verbose = 0;
   for (i = 1; i < argc && argv[i][0] == '-'; i++) verbose = 1;
   vkt_usage = VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT;
   vkt_init(&(VkPhysicalDeviceTransformFeedbackFeaturesEXT){.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT, .transformFeedback = 1},
            (const char *[]){"VK_EXT_transform_feedback"}, 1);
   if (!feats.tessellationShader) {
      printf("NOT SUPPORTED: tessellationShader\n");
      return 1;
   }
#define FN(n) const PFN_##n n = (PFN_##n)vkGetDeviceProcAddr(dev, #n)
   FN(vkCmdBindTransformFeedbackBuffersEXT);
   FN(vkCmdBeginTransformFeedbackEXT);
   FN(vkCmdEndTransformFeedbackEXT);
   static const char *const dnames[] = {"tri", "quad", "iso"}, *const snames[] = {"equal", "odd", "even"}, *const hnames[] = {"direct", "indexed", "indirect", "instanced", "draws"};
   static const struct { uint32_t cells, px; } sizes[] = {{8, 128}, {64, 32}, {256, 8}, {724, 2}};
   static const uint32_t patches_[] = {1, 3, 32};
   int right = 0, wrong = 0;
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &(VkQueryPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_TRANSFORM_FEEDBACK_STREAM_EXT, .queryCount = 1}, NULL, &qp));

   for (int xfb = 0; xfb < 2; xfb++)
   for (unsigned s = 0; s < ARRAY(sizes); s++)
   for (int domain = 0; domain < 3; domain++)
   for (int spacing = 0; spacing < 3; spacing++)
   for (int cw = 0; cw < 2; cw++)
   for (int points = 0; points < 2; points++)
   for (unsigned ps = 0; ps < ARRAY(patches_); ps++)
   for (int how = 0; how < 5; how++) {
      const uint32_t patch = patches_[ps], cells = sizes[s].cells, px = sizes[s].px, n = cells * cells, wh = cells * px;
      /* Levels up to 64: three patches of 16 while they are few */
      const uint32_t high = s <= 1 ? 3 : 0;
      if (!xfb && (points || domain == ISO)) continue;
      if (xfb && (s > 1 || (s == 1 && (how || ps != 1)))) continue;
      if (s >= 2 && (cw || (ps && s == 3) || (ps && how))) continue;
      snprintf(vkt_name, sizeof(vkt_name), "%s/%s/%s/%s%s/%s/patch%u/%u", xfb ? "xfb" : "image", dnames[domain], snames[spacing], cw ? "cw" : "ccw", points ? "/points" : "", hnames[how], patch, n);
      int skip = i < argc;
      for (int k = i; k < argc; k++) {
         /* a+b: both */
         char f[200], *save, *t;
         int all = 1;
         snprintf(f, sizeof(f), "%s", argv[k]);
         for (t = strtok_r(f, "+", &save); t; t = strtok_r(NULL, "+", &save)) all &= strstr(vkt_name, t) != NULL;
         skip &= !all;
      }
      if (skip) continue;

      uint64_t want_prims = 0;
      const int verts = points ? 1 : domain == ISO ? 2 : 3;
      if (xfb)
         for (uint32_t id = 0; id < n; id++) {
            const struct want w = reference(id, high, domain, spacing);
            want_prims += points ? w.points : w.prims;
         }
      const int fbo = wh;
      struct img im = img_new(VK_FORMAT_R16G16B16A16_SFLOAT, fbo, fbo, 1, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
      struct buf out = buf_new(xfb ? 16 : (VkDeviceSize)fbo * fbo * 8), xb = buf_new(want_prims * verts * 16 + 4096), dummy = buf_new(16);
      struct buf ib = buf_new(how == 1 ? n * patch * 4 : 16), args = buf_new(64);
      struct binds b = binds_new((const struct buf *[]){&dummy}, 1, 16);
      VkShaderModule tes = tes_module(domain, spacing, cw, points);
      const uint32_t spec[3] = {domain, patch, high};
      const VkSpecializationInfo si = {3, (VkSpecializationMapEntry[]){{0, 0, 4}, {1, 4, 4}, {2, 8, 4}}, 12, spec};
      VkPipeline p = pipe_new(&(struct pipe){.vs = MOD(tess_ref_vert), .tcs = MOD(tess_ref_tesc), .tes = tes, .fs = MOD(tess_ref_frag), .layout = b.pl, .spec = &si,
         .topo = VK_PRIMITIVE_TOPOLOGY_PATCH_LIST, .patch = patch, .color = {im.f}, .ncolor = 1, .blend_add = 1, .w = fbo, .h = fbo});
      if (how == 1)
         for (uint32_t k = 0; k < n * patch; k++) ((uint32_t *)ib.p)[k] = k + 1000;
      const uint32_t insts = how == 3 ? 4 : 1, draws = how == 4 ? 16 : 1, each = n / insts / draws;
      memcpy(args.p, (uint32_t[]){each * patch, insts, 0, 0}, 16);
      memset(xb.p, 0xee, xb.size);

      VkCommandBuffer cb = cb_begin();
      img_layout(cb, &im);
      vkCmdResetQueryPool(cb, qp, 0, 1);
      vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {fbo, fbo}}, .layerCount = 1, .colorAttachmentCount = 1,
         .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = im.v, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
            .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE}});
      vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
      vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
      if (xfb) {
         vkCmdBindTransformFeedbackBuffersEXT(cb, 0, 1, &xb.b, &(VkDeviceSize){0}, &xb.size);
         vkCmdBeginQuery(cb, qp, 0, 0);
         vkCmdBeginTransformFeedbackEXT(cb, 0, 0, NULL, NULL);
      }
      for (uint32_t d = 0; d < draws; d++) {
         vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, 16, (uint32_t[]){cells, px, each, d * each});
         if (how == 1) {
            vkCmdBindIndexBuffer(cb, ib.b, 0, VK_INDEX_TYPE_UINT32);
            vkCmdDrawIndexed(cb, each * patch, 1, 0, -1000, 0);
         } else if (how == 2) {
            vkCmdDrawIndirect(cb, args.b, 0, 1, 0);
         } else {
            vkCmdDraw(cb, each * patch, insts, 0, 0);
         }
      }
      if (xfb) {
         vkCmdEndTransformFeedbackEXT(cb, 0, 0, NULL, NULL);
         vkCmdEndQuery(cb, qp, 0);
      }
      vkCmdEndRendering(cb);
      barrier_all(cb);
      if (!xfb)
         vkCmdCopyImageToBuffer(cb, im.i, VK_IMAGE_LAYOUT_GENERAL, out.b, 1, &(VkBufferImageCopy){.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {fbo, fbo, 1}});
      barrier_all(cb);
      const double t0 = now();
      cb_run(cb);
      const double ms = (now() - t0) * 1e3;

      int ok;
      char what[200];
      if (!xfb) {
         const uint16_t (*o)[4] = out.p;
         uint32_t holes = 0, twice = 0, bad = 0, unwanted = 0, folded = 0;
         struct want *w = malloc(n * sizeof(*w));
         for (uint32_t id = 0; id < n; id++) w[id] = reference(id, high, domain, spacing);
         for (uint32_t y = 0; y < wh; y++)
            for (uint32_t x = 0; x < wh; x++) {
               const uint32_t id = y / px * cells + x / px, d = x % px + y % px + 1;
               const uint16_t *v = o[y * wh + x];
               /* 0x3c00 is 1.0. A pixel on the long side of a triangle is on neither side. A tiny triangle can turn over
                * when its corners are rounded to the raster: then the pixel has a back face for each front face too many. */
               const int inside = !w[id].culled && (domain == QUAD || d < px), edge = domain == TRI && d == px && !w[id].culled;
               const int many = v[0] > 0x3c00 && v[2] != (cw ? 0xbc00 : 0x3c00) && !(edge && !v[2]);
               folded += v[0] > 0x3c00 && !many;
               bad += v[1] != 0;
               if (edge) twice += many;
               else if (inside) { holes += v[0] == 0; twice += many; }
               else unwanted += v[0] != 0;
            }
         free(w);
         ok = !holes && !twice && !bad && !unwanted;
         snprintf(what, sizeof(what), "%u holes, %u covered more than once, %u bad, %u unwanted, %u folded", holes, twice, bad, unwanted, folded);
      } else {
         const uint32_t (*x)[4] = xb.p;
         uint32_t counts = 0, sizes_bad = 0, turned = 0, edges = 0, mixed = 0;
         uint64_t q[2], at = 0;
         CHECK(vkGetQueryPoolResults(dev, qp, 0, 1, 16, q, 16, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
         float *e[4];
         for (int k = 0; k < 4; k++) e[k] = malloc(65536 * 4);
         for (uint32_t id = 0; id < n && at < q[0]; id++) {
            const struct want w = reference(id, high, domain, spacing);
            uint32_t have = 0, ne[4] = {0};
            double area = 0;
            for (; at < q[0] && x[at * verts][2] == id; at++, have++) {
               const uint32_t (*v)[4] = &x[at * verts];
               float u[3][2];
               for (int k = 0; k < verts; k++) {
                  mixed += v[k][2] != id || v[k][3];
                  u[k][0] = bits(v[k][0]); u[k][1] = bits(v[k][1]);
                  const float pu = u[k][0], pv = u[k][1];
                  if (domain == ISO || ne[0] > 65000 || ne[1] > 65000 || ne[2] > 65000 || ne[3] > 65000) continue;
                  if (pu == 0) e[0][ne[0]++] = pv;
                  if (pv == 0) e[1][ne[1]++] = pu;
                  if (domain == TRI ? pu + pv > 1 - 1e-5f : pu == 1) e[2][ne[2]++] = pv;
                  if (domain == QUAD && pv == 1) e[3][ne[3]++] = pu;
               }
               if (verts == 3) {
                  const double a = ((double)u[1][0] - u[0][0]) * ((double)u[2][1] - u[0][1]) - ((double)u[2][0] - u[0][0]) * ((double)u[1][1] - u[0][1]);
                  /* The coordinates start at the upper left corner */
                  turned += cw ? a < -1e-7 : a > 1e-7;
                  area += fabs(a) / 2;
               } else if (verts == 2) {
                  area += fabsf(u[1][0] - u[0][0]);
                  turned += u[1][1] != u[0][1];
               }
            }
            counts += have != (points ? w.points : w.prims);
            if (w.culled) continue;
            if (!points) sizes_bad += fabs(area - (domain == TRI ? .5 : domain == QUAD ? 1 : w.outer[0])) > 1e-3;
            for (int k = 0; k < (domain == TRI ? 3 : domain == QUAD ? 4 : 0); k++) edges += !(w.crowded >> (k & 1) & 1) && !edge_ok(e[k], ne[k], w.outer[k], spacing);
         }
         for (int k = 0; k < 4; k++) free(e[k]);
         ok = q[0] == want_prims && q[1] == want_prims && at == q[0] && !counts && !sizes_bad && !turned && !edges && !mixed;
         snprintf(what, sizeof(what), "%llu of %llu primitives, patches with bad counts %u, sizes %u, edges %u; %u turned, %u mixed up", (unsigned long long)q[0], (unsigned long long)want_prims, counts,
                  sizes_bad, edges, turned, mixed);
      }
      if (ok) right++; else wrong++;
      if (!ok || verbose) printf("%s %s: %s, %.1f ms\n", ok ? "right" : "WRONG", vkt_name, what, ms);
      fflush(stdout);
      vkDestroyPipeline(dev, p, NULL);
      vkDestroyShaderModule(dev, tes, NULL);
      binds_free(&b);
      buf_free(&out); buf_free(&xb); buf_free(&dummy); buf_free(&ib); buf_free(&args);
      img_free(&im);
   }
   printf("tess_test: %d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

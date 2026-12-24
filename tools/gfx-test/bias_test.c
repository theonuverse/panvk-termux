/*
 * Depth bias on triangles drawn filled, as lines and as points (VK_POLYGON_MODE_*), and none on real
 * lines and points.
 * Every triangle is drawn without and with the bias. The difference in every pixel is compared with the
 * bias that Vulkan's formula gives for the triangle: slope * max(|dz/dx|, |dz/dy|) + r * constant, clamped.
 *
 *   bias_test [-v] [-n triangles] [filter ...]
 */
#include "vkt.h"
#include "bias_shaders.h"

enum { W = 96, H = 64 };
static const struct { const char *name; VkFormat f; int bits; } formats[] = {
   {"d16", VK_FORMAT_D16_UNORM, 16}, {"d24", VK_FORMAT_X8_D24_UNORM_PACK32, 24}, {"d24s8", VK_FORMAT_D24_UNORM_S8_UINT, 24}, {"d32", VK_FORMAT_D32_SFLOAT, 0},
};
static const struct { const char *name; VkPolygonMode m; VkPrimitiveTopology t; } shapes[] = {
   {"fill", VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST}, {"line", VK_POLYGON_MODE_LINE, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST},
   {"point", VK_POLYGON_MODE_POINT, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST},
   {"reallines", VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP}, {"realpoints", VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_POINT_LIST},
};
/* In units of a 16 bit depth for the constant */
static const struct { const char *name; float c, s, clamp; } biases[] = {
   {"constant", 700, 0, 0}, {"constant-", -700, 0, 0}, {"slope", 0, 3, 0}, {"slope-", 0, -3, 0}, {"both", 300, 2, 0}, {"against", 300, -2, 0},
   {"clamp", 900, 3, .004f}, {"clamp-", -900, -3, -.004f}, {"clampfar", 200, 1, .5f}, {"clampother", 200, 1, -.004f},
};
/* near and far: the bias moves the triangle out of the depth range. cross: it reaches out of the range itself, and is
 * clipped before the bias or, with depth clamp, not at all. behind: one vertex is behind the viewer */
enum { CROSS = 1, BEHIND = 2 };
static const struct { const char *name; int vp, clamp; VkViewport v; float lo, hi; int does; } views[] = {
   {"plain", 0, 0, {0, 0, W, H, 0, 1}, .25, .75}, {"flipped", 0, 0, {4, H - 3, W - 9, 7 - H, 0, 1}, .25, .75}, {"range", 0, 0, {3, 5, W - 7, H - 11, .3f, .85f}, .25, .75},
   {"reversed", 0, 0, {0, 0, W, H, 1, 0}, .25, .75}, {"second", 1, 0, {20, 10, W / 2, H / 3, .1f, .9f}, .25, .75},
   {"near", 0, 0, {0, 0, W, H, 0, 1}, 0, .002f}, {"far", 0, 0, {0, 0, W, H, 0, 1}, .998f, 1}, {"nearclamp", 0, 1, {0, 0, W, H, 0, 1}, 0, .002f}, {"farclamp", 0, 1, {0, 0, W, H, 0, 1}, .998f, 1},
   {"rangeclamp", 0, 1, {0, 0, W, H, .3f, .6f}, .993f, 1}, {"cross", 0, 0, {0, 0, W, H, 0, 1}, -.4f, 1.4f, CROSS}, {"crossclamp", 0, 1, {0, 0, W, H, 0, 1}, -.4f, 1.4f, CROSS},
   {"behind", 0, 0, {0, 0, W, H, 0, 1}, .25, .75, BEHIND},
};
static uint32_t seed_state;
static float rndf(float a, float b) { return a + (b - a) * (hash(seed_state += 0x9e3779b9u) & 0xffffff) / 0x1000000; }

int main(int argc, char **argv)
{
   int i, verbose = 0, tris = 24;
   for (i = 1; i < argc && argv[i][0] == '-'; i++)
      if (argv[i][1] == 'n') tris = atoi(argv[++i]);
      else verbose = 1;
   VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .shaderOutputViewportIndex = 1};
   vkt_init(&f12, NULL, 0);
   int right = 0, wrong = 0, none = 0;

   for (unsigned fi = 0; fi < ARRAY(formats); fi++)
   for (unsigned vi = 0; vi < ARRAY(views); vi++)
   for (unsigned si = 0; si < ARRAY(shapes); si++) {
      const VkFormat zf = formats[fi].f;
      const VkImageUsageFlags zu = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
      VkImageFormatProperties ip;
      const int has = !vkGetPhysicalDeviceImageFormatProperties(pdev, zf, VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL, zu, 0, &ip);
      struct img depth = {0}, color = {0};
      struct buf zb[2], cov[2];
      struct binds b;
      VkPipeline p = NULL;

      for (unsigned bi = 0; bi < ARRAY(biases); bi++) {
         snprintf(vkt_name, sizeof(vkt_name), "%s/%s/%s/%s/", formats[fi].name, views[vi].name, shapes[si].name, biases[bi].name);
         int skip = i < argc;
         for (int a = i; a < argc; a++) {
            char part[200];
            snprintf(part, sizeof(part), "%s", argv[a]);
            int all = 1;
            for (char *t = strtok(part, "+"); t; t = strtok(NULL, "+")) all &= strstr(vkt_name, t) != NULL;
            skip &= !all;
         }
         if (skip) continue;
         if (!has) { none++; continue; }
         if (!p) {
            const VkImageAspectFlags zas = VK_IMAGE_ASPECT_DEPTH_BIT | (zf == VK_FORMAT_D24_UNORM_S8_UINT ? VK_IMAGE_ASPECT_STENCIL_BIT : 0);
            depth = img_new(zf, W, H, 1, 1, zas, zu);
            color = img_new(VK_FORMAT_R8_UNORM, W, H, 1, 1, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT);
            for (int n = 0; n < 2; n++) zb[n] = buf_new(W * H * 4), cov[n] = buf_new(W * H);
            b = binds_new((const struct buf *[]){&zb[0]}, 1, 52);
            static const VkDynamicState dyn[] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR, VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE, VK_DYNAMIC_STATE_DEPTH_BIAS};
            p = pipe_new(&(struct pipe){.vs = views[vi].vp ? MOD(bias_vp_vert) : MOD(bias_tri_vert), .fs = MOD(bias_one_frag), .layout = b.pl, .topo = shapes[si].t,
               .mode = shapes[si].m, .color = {color.f}, .ncolor = 1, .zs = zf, .w = W, .h = H, .nvp = views[vi].vp ? 2 : 1, .dyn = dyn, .ndyn = ARRAY(dyn), .depth_clamp = views[vi].clamp,
               .ds = {.depthTestEnable = 1, .depthWriteEnable = 1, .depthCompareOp = VK_COMPARE_OP_ALWAYS}});
         }

         int bad = 0, pixels = 0, gone = 0;
         double worst = 0;
         char what[200] = "";
         for (int t = 0; t < tris; t++) {
            /* A triangle that is not too thin, in clip space with different w */
            const VkViewport v = views[vi].v;
            struct { float pos[3][4]; uint32_t vp; } pc = {.vp = views[vi].vp};
            double x[3], y[3], z[3], det, dx, dy;
            seed_state = hash(t * 7919 + 13);
            do {
               for (int n = 0; n < 3; n++) {
                  const int behind = views[vi].does & BEHIND && !n;
                  const float w = behind ? rndf(-3, -1) : t & 1 ? rndf(1, 3) : 1, q[3] = {rndf(-.95f, .95f), rndf(-.95f, .95f), behind ? rndf(1.05f, 1.4f) : rndf(views[vi].lo, views[vi].hi)};
                  for (int c = 0; c < 3; c++) pc.pos[n][c] = q[c] * w;
                  pc.pos[n][3] = w;
                  x[n] = (q[0] * .5 + .5) * v.width + v.x;
                  y[n] = (q[1] * .5 + .5) * v.height + v.y;
                  z[n] = q[2] * ((double)v.maxDepth - v.minDepth) + v.minDepth;
               }
               det = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
               dx = ((z[1] - z[0]) * (y[2] - y[0]) - (z[2] - z[0]) * (y[1] - y[0])) / det;
               dy = ((z[2] - z[0]) * (x[1] - x[0]) - (z[1] - z[0]) * (x[2] - x[0])) / det;
            } while (fabs(det) < 200 || fmax(fabs(dx), fabs(dy)) > (views[vi].does ? .1 : .02));

            /* The same constant bias in depth for all formats, as far as a float has it */
            const float zmax = fmin(1, fmax(z[0], fmax(z[1], z[2])));
            const double r = formats[fi].bits ? ldexp(1, -formats[fi].bits) : ldexp(1, ilogbf(zmax) - 23);
            const float c = biases[bi].c * (formats[fi].bits == 16 ? 1 : formats[fi].bits ? 256 : 128);
            double o = biases[bi].s * fmax(fabs(dx), fabs(dy)) + r * c;
            const double full = o, cl = biases[bi].clamp;
            o = cl > 0 ? fmin(o, cl) : cl < 0 ? fmax(o, cl) : o;
            if (si >= 3) o = 0;

            for (int n = 0; n < 2; n++) {
               VkCommandBuffer cb = cb_begin();
               img_layout(cb, &color);
               img_layout(cb, &depth);
               VkRenderingAttachmentInfo ca = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = color.v, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR,
                  .storeOp = VK_ATTACHMENT_STORE_OP_STORE}, za = ca;
               za.imageView = depth.v;
               za.clearValue.depthStencil.depth = .5f;
               vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {W, H}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &ca,
                  .pDepthAttachment = &za});
               vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
               /* The first viewport is another one if the triangle is for the second */
               const VkViewport two[2] = {views[vi].vp ? (VkViewport){0, 0, 11, 57, .5f, .6f} : v, v};
               vkCmdSetViewport(cb, 0, views[vi].vp ? 2 : 1, two);
               vkCmdSetScissor(cb, 0, views[vi].vp ? 2 : 1, (VkRect2D[]){{{0, 0}, {W, H}}, {{0, 0}, {W, H}}});
               vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, sizeof(pc), &pc);
               /* Another bias first, on the same triangle: all its pixels are drawn again */
               vkCmdSetDepthBiasEnable(cb, n || t % 3 == 0);
               vkCmdSetDepthBias(cb, n ? -c / 2 : 0, n ? .001f : 0, n ? .25f : 0);
               if (vi < 5) vkCmdDraw(cb, 3, 1, 0, 0);
               if (n) vkCmdSetDepthBias(cb, c, cl, biases[bi].s);
               vkCmdDraw(cb, 3, 1, 0, 0);
               vkCmdEndRendering(cb);
               barrier_all(cb);
               vkCmdCopyImageToBuffer(cb, depth.i, VK_IMAGE_LAYOUT_GENERAL, zb[n].b, 1, &(VkBufferImageCopy){.imageSubresource = {VK_IMAGE_ASPECT_DEPTH_BIT, 0, 0, 1}, .imageExtent = {W, H, 1}});
               vkCmdCopyImageToBuffer(cb, color.i, VK_IMAGE_LAYOUT_GENERAL, cov[n].b, 1, &(VkBufferImageCopy){.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {W, H, 1}});
               barrier_all(cb);
               cb_run(cb);
            }

            int ends = 0;
            for (int px = 0; px < W * H; px++) {
               const int c0 = ((uint8_t *)cov[0].p)[px], c1 = ((uint8_t *)cov[1].p)[px];
               if (!c0 && !c1) continue;
               pixels++;
               if (c0 != c1) { gone++; ends++; continue; }
               double d[2];
               for (int n = 0; n < 2; n++)
                  d[n] = formats[fi].bits == 16 ? ((uint16_t *)zb[n].p)[px] / 65535. : formats[fi].bits ? (((uint32_t *)zb[n].p)[px] & 0xffffff) / 16777215. : ((float *)zb[n].p)[px];
               const double lo = views[vi].clamp ? fmin(v.minDepth, v.maxDepth) : 0, hi = views[vi].clamp ? fmax(v.minDepth, v.maxDepth) : 1;
               if (views[vi].does && (d[0] <= lo || d[0] >= hi)) continue;   /* clamped already without the bias */
               const double want = fmin(fmax(d[0] + o, lo), hi), err = fabs(d[1] - want);
               /* One step of the format for each of the two depths, float rounding and 1 % of the slope */
               double tol = (formats[fi].bits == 16 ? 1.6 / 65535 : 6e-7) + .01 * fabs(full) * (biases[bi].s != 0);
               /* The new end of an edge that was cut is rounded to 1/256 of a pixel */
               if (views[vi].does && si == 1) tol += fmax(fabs(dx), fabs(dy)) * 2 / 256;
               if (err > worst) worst = err;
               if (err > tol && !bad++)
                  snprintf(what, sizeof(what), "triangle %d pixel %d,%d: %.7f + %.7f, got %.7f", t, px % W, px / W, d[0], o, d[1]);
            }
            /* Where an edge is cut may differ by a pixel: with a bias it is the shader that cuts lines */
            if (views[vi].does && si == 1 && ends <= 6) gone -= ends;
         }
         const int ok = !bad && !gone && pixels;
         ok ? right++ : wrong++;
         if (!ok || verbose)
            printf("%s %s %d pixels, %d wrong, %d only in one picture, worst %.7f %s\n", ok ? "ok   " : "WRONG", vkt_name, pixels, bad, gone, worst, what);
      }
      if (p) {
         vkDestroyPipeline(dev, p, NULL);
         binds_free(&b);
         for (int n = 0; n < 2; n++) buf_free(&zb[n]), buf_free(&cov[n]);
         img_free(&depth), img_free(&color);
      }
   }
   printf("%d right, %d wrong, %d not supported\n", right, wrong, none);
   return wrong != 0;
}

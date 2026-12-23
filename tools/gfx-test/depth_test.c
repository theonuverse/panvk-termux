/*
 * D-0023 test: the depth bounds test, together with everything around it: depth and stencil tests
 * and writes, occlusion queries, sample masks, multisampling, clip and cull distances and what a
 * fragment shader can do.
 * Every sample is compared with a model of the tests on the CPU.
 *
 *   depth_test [-v] [-n seeds] [filter ...]
 *
 * A filter is a part of a name, or several with "+" between them. -o: without the depth bounds test.
 */
#include "vkt.h"
#include "depth_shaders.h"

enum { W = 64, H = 40, DRAWS = 8 };

enum { COLOR = 1, COUNT = 2, DISCARD = 4, DEPTH = 8, MASK = 16, SAMPLE = 32, EARLY = 64, COUNT_KEPT = 128 };
static struct kind { const char *name; const uint32_t *code; size_t size; uint32_t does; } kinds[] = {
#define KIND(n, does) {#n, depth_##n##_frag, sizeof(depth_##n##_frag), COLOR | (does)}
   {"nofs"},
   KIND(color, 0), KIND(count, COUNT), KIND(discard, DISCARD), KIND(countdiscard, DISCARD | COUNT | COUNT_KEPT), KIND(depth, DEPTH), KIND(mask, MASK), KIND(sample, SAMPLE),
   KIND(early, EARLY | COUNT), KIND(earlydiscard, EARLY | COUNT | DISCARD), KIND(earlymask, EARLY | COUNT | MASK), KIND(earlydepth, EARLY | COUNT), KIND(earlysample, EARLY | COUNT | SAMPLE),
};
static const struct { const char *name; VkFormat f; uint32_t steps; int stencil; } formats[] = {
   {"d16", VK_FORMAT_D16_UNORM, 65535}, {"d32", VK_FORMAT_D32_SFLOAT}, {"d24s8", VK_FORMAT_D24_UNORM_S8_UINT, 16777215, 1}, {"d32s8", VK_FORMAT_D32_SFLOAT_S8_UINT, 0, 1},
};

static uint32_t seed_state;
static uint32_t rnd(uint32_t n) { return hash(seed_state += 0x9e3779b9u) % n; }
/* What the shaders compute */
static uint32_t shader_rnd(uint32_t pixel, uint32_t what, uint32_t seed) { return hash(pixel * 8 + what + hash(seed)); }

static int compare(VkCompareOp op, float a, float b)
{
   return op == VK_COMPARE_OP_ALWAYS || (op & VK_COMPARE_OP_LESS && a < b) || (op & VK_COMPARE_OP_EQUAL && a == b) || (op & VK_COMPARE_OP_GREATER && a > b);
}
static uint8_t stencil_op(VkStencilOp op, uint8_t s, uint8_t ref)
{
   switch (op) {
   case VK_STENCIL_OP_ZERO: return 0;
   case VK_STENCIL_OP_REPLACE: return ref;
   case VK_STENCIL_OP_INCREMENT_AND_CLAMP: return s == 255 ? s : s + 1;
   case VK_STENCIL_OP_DECREMENT_AND_CLAMP: return s ? s - 1 : s;
   case VK_STENCIL_OP_INVERT: return ~s;
   case VK_STENCIL_OP_INCREMENT_AND_WRAP: return s + 1;
   case VK_STENCIL_OP_DECREMENT_AND_WRAP: return s - 1;
   default: return s;
   }
}

struct draw { uint32_t seed; float z; int bounds, a2c, clips; float min, max, clip; uint32_t cull; VkPipelineDepthStencilStateCreateInfo ds; };

int main(int argc, char **argv)
{
   int i, verbose = 0, seeds = 12, off = 0;
   for (i = 1; i < argc && argv[i][0] == '-'; i++)
      if (argv[i][1] == 'n') seeds = atoi(argv[++i]);
      else if (argv[i][1] == 'o') off = 1;
      else verbose = 1;
   vkt_init(NULL, NULL, 0);
   if (!feats.depthBounds && !off) {
      printf("NOT SUPPORTED: depthBounds\n");
      return 1;
   }
   int right = 0, wrong = 0, none = 0;
   VkSampler sampler;
   CHECK(vkCreateSampler(dev, &(VkSamplerCreateInfo){.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO}, NULL, &sampler));
   VkQueryPool qp;
   CHECK(vkCreateQueryPool(dev, &(VkQueryPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_OCCLUSION, .queryCount = DRAWS}, NULL, &qp));

   for (unsigned fi = 0; fi < ARRAY(formats); fi++)
   for (uint32_t samples = 1; samples <= 16; samples *= 2)
   for (int split = 0; split < 2; split++)      /* the depth is from the same render pass, or loaded */
   for (int dynamic = 0; dynamic < 2; dynamic++)
   for (unsigned k = 0; k < ARRAY(kinds) + 1; k++) {
      const int mixed = k == ARRAY(kinds);
      snprintf(vkt_name, sizeof(vkt_name), "%s/x%u/%s/%s/%s/", formats[fi].name, samples, split ? "loaded" : "same", dynamic ? "dynamic" : "static", mixed ? "mixed" : kinds[k].name);
      int skip = i < argc;
      for (int a = i; a < argc; a++) {
         char part[200];
         snprintf(part, sizeof(part), "%s", argv[a]);
         int all = 1;
         for (char *t = strtok(part, "+"); t; t = strtok(NULL, "+")) all &= strstr(vkt_name, t) != NULL;
         skip &= !all;
      }
      if (skip) continue;

      const VkFormat zf = formats[fi].f;
      const VkImageUsageFlags zu = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
      VkImageFormatProperties ip;
      if (vkGetPhysicalDeviceImageFormatProperties(pdev, zf, VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL, zu, 0, &ip) || !(ip.sampleCounts & samples) ||
          vkGetPhysicalDeviceImageFormatProperties(pdev, VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT, 0, &ip) ||
          !(ip.sampleCounts & samples)) { none++; continue; }

      const int has_s = formats[fi].stencil;
      const VkImageAspectFlags zas = VK_IMAGE_ASPECT_DEPTH_BIT | (has_s ? VK_IMAGE_ASPECT_STENCIL_BIT : 0);
      struct img color = img_new(VK_FORMAT_R8G8B8A8_UNORM, W, H, 1, samples, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT);
      struct img depth = img_new(zf, W, H, 1, samples, zas, zu);
      VkImageView only[2] = {0};
      for (int v = 0; v <= has_s; v++)
         CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = depth.i, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = zf,
            .subresourceRange = {v ? VK_IMAGE_ASPECT_STENCIL_BIT : VK_IMAGE_ASPECT_DEPTH_BIT, 0, 1, 0, 1}}, NULL, &only[v]));

      struct buf runs = buf_new(DRAWS * 8192 * 4), z0 = buf_new(W * H * samples * 4), zs = buf_new(16 * 4), out = buf_new(W * H * samples * 16);
      struct binds b = binds_new((const struct buf *[]){&runs, &z0, &zs}, 3, 28);

      /* The compute shader that reads the images */
      VkDescriptorSetLayout csl; VkPipelineLayout cpl; VkDescriptorPool cdp; VkDescriptorSet cds; VkPipeline cp;
      VkDescriptorSetLayoutBinding lb[4];
      for (int n = 0; n < 4; n++) lb[n] = (VkDescriptorSetLayoutBinding){n, n < 3 ? VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER : VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT};
      CHECK(vkCreateDescriptorSetLayout(dev, &(VkDescriptorSetLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 4, .pBindings = lb}, NULL, &csl));
      CHECK(vkCreatePipelineLayout(dev, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &csl,
         .pushConstantRangeCount = 1, .pPushConstantRanges = &(VkPushConstantRange){VK_SHADER_STAGE_COMPUTE_BIT, 0, 16}}, NULL, &cpl));
      CHECK(vkCreateDescriptorPool(dev, &(VkDescriptorPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 2,
         .pPoolSizes = (VkDescriptorPoolSize[]){{VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 3}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1}}}, NULL, &cdp));
      CHECK(vkAllocateDescriptorSets(dev, &(VkDescriptorSetAllocateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, NULL, cdp, 1, &csl}, &cds));
      for (int n = 0; n < 4; n++)
         if (n != 2 || has_s)
            vkUpdateDescriptorSets(dev, 1, &(VkWriteDescriptorSet){VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, NULL, cds, n, 0, 1, lb[n].descriptorType,
               &(VkDescriptorImageInfo){sampler, n ? only[n - 1 < 2 ? n - 1 : 0] : color.v, VK_IMAGE_LAYOUT_GENERAL}, &(VkDescriptorBufferInfo){out.b, 0, VK_WHOLE_SIZE}}, 0, NULL);
      CHECK(vkCreateComputePipelines(dev, NULL, 1, &(VkComputePipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = cpl,
         .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, samples > 1 ? MOD(depth_readMS_comp) : MOD(depth_read_comp), "main"}}, NULL, &cp));

      /* 16 depths the format has, and 16 between them */
      float zp[16], zh[16];
      for (int n = 0; n < 16; n++) {
         zp[n] = formats[fi].steps ? (float)(formats[fi].steps / 15 * n) / (float)formats[fi].steps : (n + .37f) / 17;
         zh[n] = (n + .8f) / 17.5f;
      }
      memcpy(zs.p, zp, sizeof(zp));

      struct pipe pp = {.vs = MOD(depth_full_vert), .layout = b.pl, .topo = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, .color = {color.f}, .ncolor = 1, .blend_add = 1, .zs = zf, .w = W, .h = H, .samples = samples};
      struct pipe ip0 = pp;
      ip0.fs = MOD(depth_init_frag);
      ip0.color[0] = color.f;
      ip0.ds = (VkPipelineDepthStencilStateCreateInfo){.depthTestEnable = 1, .depthWriteEnable = 1, .depthCompareOp = VK_COMPARE_OP_ALWAYS};
      const VkPipeline init = pipe_new(&ip0);

      for (int seed = 0; seed < seeds; seed++) {
         seed_state = hash(seed * 977 + 5);
         const VkSampleMask mask = samples == 1 || rnd(2) ? ~0u : (1 + rnd((1 << samples) - 1));
         struct draw d[DRAWS];
         VkPipeline p[DRAWS];
         unsigned kd[DRAWS];
         for (int n = 0; n < DRAWS; n++) {
            kd[n] = mixed ? rnd(ARRAY(kinds)) : k;
            const float lo = rnd(3) ? zp[rnd(16)] : rnd(2) ? zh[rnd(16)] : 0, hi = rnd(3) ? zp[rnd(16)] : rnd(2) ? zh[rnd(16)] : 1;
            const int swap = lo > hi && rnd(8);
            d[n] = (struct draw){.seed = rnd(1 << 30), .z = zh[rnd(16)], .bounds = !off && rnd(4) != 0, .min = swap ? hi : lo, .max = swap ? lo : hi};
            d[n].a2c = kinds[kd[n]].does && !rnd(3);
            d[n].clips = !rnd(3);
            d[n].clip = d[n].clips ? rnd(W / 2) : 0;
            d[n].cull = d[n].clips ? rnd(3) : 0;
            VkStencilOpState so = {rnd(8), rnd(8), rnd(8), rnd(8), rnd(3) ? 0xff : rnd(256), rnd(3) ? 0xff : rnd(256), rnd(4) ? (uint32_t[]){0, 1, 0x7f, 0xff}[rnd(4)] : rnd(256)};
            d[n].ds = (VkPipelineDepthStencilStateCreateInfo){.depthTestEnable = rnd(4) != 0, .depthWriteEnable = rnd(2), .depthCompareOp = rnd(8), .depthBoundsTestEnable = dynamic ? 0 : d[n].bounds,
               .stencilTestEnable = has_s && rnd(3) != 0, .front = so, .back = so, .minDepthBounds = dynamic ? 0 : d[n].min, .maxDepthBounds = dynamic ? 1 : d[n].max};
            struct pipe q = pp;
            q.fs = kinds[kd[n]].code ? vkt_module(kinds[kd[n]].code, kinds[kd[n]].size) : NULL;
            if (d[n].clips) q.vs = MOD(depth_clip_vert);
            q.ds = d[n].ds;
            q.sample_mask = &mask;
            q.alpha_to_coverage = d[n].a2c;
            if (dynamic) {
               static const VkDynamicState bounds[] = {VK_DYNAMIC_STATE_DEPTH_BOUNDS_TEST_ENABLE, VK_DYNAMIC_STATE_DEPTH_BOUNDS};
               q.dyn = bounds;
               q.ndyn = off ? 0 : 2;
            }
            p[n] = pipe_new(&q);
            if (q.fs) vkDestroyShaderModule(dev, q.fs, NULL);
         }
         float *z0p = z0.p;
         for (uint32_t s = 0; s < W * H * samples; s++) z0p[s] = zp[rnd(16)];
         memset(runs.p, 0, runs.size);
         memset(out.p, 0xee, out.size);

         VkCommandBuffer cb = cb_begin();
         img_layout(cb, &color);
         img_layout(cb, &depth);
         vkCmdResetQueryPool(cb, qp, 0, DRAWS);
         VkRenderingAttachmentInfo ca = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = color.v, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR,
            .storeOp = VK_ATTACHMENT_STORE_OP_STORE}, za = ca, sa;
         za.imageView = depth.v;
         sa = za;
         const VkRenderingInfo ri = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {W, H}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &ca, .pDepthAttachment = &za,
            .pStencilAttachment = has_s ? &sa : NULL};
         vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, b.pl, 0, 1, &b.ds, 0, NULL);
         vkCmdBeginRendering(cb, &ri);
         struct { uint32_t draw, w, samples, seed; float z, clip; uint32_t cull; } pc = {0, W, samples, 0, .5f};
         static const uint8_t stripes[4] = {0, 1, 0x7f, 0xff};
         if (has_s)
            for (uint32_t n = 0; n < 4; n++)
               vkCmdClearAttachments(cb, 1, &(VkClearAttachment){VK_IMAGE_ASPECT_STENCIL_BIT, 0, {.depthStencil = {0, stripes[n]}}}, 1, &(VkClearRect){{{n * W / 4, 0}, {W / 4, H}}, 0, 1});
         vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, sizeof(pc), &pc);
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, init);
         vkCmdDraw(cb, 3, 1, 0, 0);
         if (split) {
            vkCmdEndRendering(cb);
            barrier_all(cb);
            za.loadOp = sa.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
            vkCmdBeginRendering(cb, &ri);
         }
         for (uint32_t n = 0; n < DRAWS; n++) {
            pc.draw = n; pc.seed = d[n].seed; pc.z = d[n].z; pc.clip = d[n].clip; pc.cull = d[n].cull;
            vkCmdPushConstants(cb, b.pl, VK_SHADER_STAGE_ALL, 0, sizeof(pc), &pc);
            vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p[n]);
            if (dynamic && !off) {
               vkCmdSetDepthBoundsTestEnable(cb, d[n].bounds);
               vkCmdSetDepthBounds(cb, d[n].min, d[n].max);
            }
            if (n & 1) vkCmdBeginQuery(cb, qp, n, VK_QUERY_CONTROL_PRECISE_BIT);
            vkCmdDraw(cb, 3, 1, 0, 0);
            if (n & 1) vkCmdEndQuery(cb, qp, n);
         }
         vkCmdEndRendering(cb);
         barrier_all(cb);
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, cp);
         vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_COMPUTE, cpl, 0, 1, &cds, 0, NULL);
         vkCmdPushConstants(cb, cpl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 16, (uint32_t[]){W, H, samples, has_s});
         vkCmdDispatch(cb, W / 8, H / 8, 1);
         barrier_all(cb);
         cb_run(cb);

         /* The model */
         uint32_t bad_color = 0, bad_depth = 0, bad_stencil = 0, bad_runs = 0, bad_query = 0, first = ~0u;
         uint64_t queries[DRAWS] = {0};
         const uint32_t *rp = runs.p, (*op)[4] = out.p;
         char what[300] = "";
         uint32_t runs_bad[DRAWS] = {0}, runs_want[DRAWS] = {0};
         for (uint32_t px = 0; px < W * H; px++) {
            float z[16];
            uint8_t st[16];
            uint32_t col[16] = {0};
            for (uint32_t s = 0; s < samples; s++) { z[s] = z0p[px * samples + s]; st[s] = has_s ? stripes[px % W / (W / 4)] : 0; }
            for (uint32_t n = 0; n < DRAWS; n++) {
               const uint32_t does = kinds[kd[n]].does, all = mask & ((1u << samples) - 1);
               const VkPipelineDepthStencilStateCreateInfo *ds = &d[n].ds;
               const int clipped = d[n].cull == 2 || px % W < d[n].clip;
               const int gone = does & DISCARD && shader_rnd(px, 0, d[n].seed) & 1;
               uint32_t keep = gone ? 0 : ~0u, cov = all, passed = 0, count = 0;
               if (does & MASK) keep = shader_rnd(px, 2, d[n].seed) >> 8;
               if (does & SAMPLE) keep = ~shader_rnd(px, 3, d[n].seed);
               if (d[n].a2c && !(shader_rnd(px, 4, d[n].seed) & 1)) keep = 0;
               if (!(does & EARLY)) cov &= keep;
               if (clipped) cov = 0;
               const float fz = does & DEPTH ? zp[shader_rnd(px, 1, d[n].seed) & 15] : d[n].z;
               for (uint32_t s = 0; s < samples; s++) {
                  if (!(cov >> s & 1) || (d[n].bounds && !(z[s] >= d[n].min && z[s] <= d[n].max))) continue;
                  const VkStencilOpState *so = &ds->front;
                  const int sp = !ds->stencilTestEnable || compare(so->compareOp, so->reference & so->compareMask, st[s] & so->compareMask);
                  const int dp = !ds->depthTestEnable || compare(ds->depthCompareOp, fz, z[s]);
                  if (ds->stencilTestEnable)
                     st[s] = (st[s] & ~so->writeMask) | (stencil_op(!sp ? so->failOp : dp ? so->passOp : so->depthFailOp, st[s], so->reference) & so->writeMask);
                  if (!sp || !dp) continue;
                  if (ds->depthTestEnable && ds->depthWriteEnable) z[s] = fz;
                  passed |= 1u << s;
               }
               queries[n] += __builtin_popcount(passed);
               if (does & COLOR)
                  for (uint32_t s = 0; s < samples; s++) if ((passed & keep) >> s & 1) col[s] += 1u << n;
               if (does & COUNT) {
                  if (does & SAMPLE) {
                     for (uint32_t s = 0; s < samples && s < 8; s++) count += (passed >> s & 1) << (4 * s);
                  } else {
                     count = does & EARLY ? passed != 0 : !clipped && (does & COUNT_KEPT ? !gone : 1);
                  }
                  runs_want[n] += count != 0;
                  if (rp[n * 8192 + px] != count && !(does & SAMPLE && samples > 8)) {
                     runs_bad[n]++;
                     if (!bad_runs++) snprintf(what, sizeof(what), "; pixel %u draw %u (%s): %x runs, not %x", px, n, kinds[kd[n]].name, rp[n * 8192 + px], count);
                  }
               }
            }
            for (uint32_t s = 0; s < samples; s++) {
               const uint32_t *o = op[px * samples + s];
               float oz;
               memcpy(&oz, &o[1], 4);
               const int bz = formats[fi].steps ? fabsf(oz - z[s]) * formats[fi].steps > 1.01f : fabsf(oz - z[s]) > 1e-6f;
               const int bc = o[0] != col[s], bs = has_s && o[2] != st[s];
               bad_color += bc; bad_depth += bz; bad_stencil += bs;
               if ((bz || bc || bs) && first == ~0u) {
                  first = px;
                  const size_t l = strlen(what);
                  snprintf(what + l, sizeof(what) - l, "; pixel %u sample %u: color %02x depth %.7f stencil %02x, not %02x %.7f %02x", px, s, o[0], oz, o[2], col[s], z[s], st[s]);
               }
            }
         }
         for (int n = 1; n < DRAWS; n += 2) {
            uint64_t q;
            CHECK(vkGetQueryPoolResults(dev, qp, n, 1, 8, &q, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
            if (q != queries[n] && !bad_query++) { const size_t l = strlen(what); snprintf(what + l, sizeof(what) - l, "; query of draw %d (%s): %llu, not %llu", n, kinds[kd[n]].name, (unsigned long long)q, (unsigned long long)queries[n]); }
         }
         const int ok = !bad_color && !bad_depth && !bad_stencil && !bad_runs && !bad_query;
         if (ok) right++; else wrong++;
         if ((!ok && wrong <= 40) || verbose)
            printf("%s %s%d: %u color, %u depth, %u stencil, %u runs, %u queries bad%s\n", ok ? "right" : "WRONG", vkt_name, seed, bad_color, bad_depth, bad_stencil, bad_runs, bad_query, what);
         if (verbose && !ok)
            for (int n = 0; n < DRAWS; n++) {
               const VkStencilOpState *so = &d[n].ds.front;
               printf("   draw %d %s: clip %d %.0f %u a2c %d bounds %d %.7f..%.7f, z %.7f, depth %d write %d op %d, stencil %d op %d ops %d %d %d ref %02x masks %02x %02x, runs %u, %u bad\n", n, kinds[kd[n]].name, d[n].clips, d[n].clip, d[n].cull, d[n].a2c, d[n].bounds, d[n].min, d[n].max, d[n].z,
                      d[n].ds.depthTestEnable, d[n].ds.depthWriteEnable, d[n].ds.depthCompareOp, d[n].ds.stencilTestEnable, so->compareOp, so->failOp, so->depthFailOp, so->passOp, so->reference, so->compareMask, so->writeMask, runs_want[n], runs_bad[n]);
            }
         fflush(stdout);
         for (int n = 0; n < DRAWS; n++) vkDestroyPipeline(dev, p[n], NULL);
      }
      vkDestroyPipeline(dev, init, NULL);
      vkDestroyPipeline(dev, cp, NULL);
      vkDestroyDescriptorPool(dev, cdp, NULL);
      vkDestroyPipelineLayout(dev, cpl, NULL);
      vkDestroyDescriptorSetLayout(dev, csl, NULL);
      for (int v = 0; v <= has_s; v++) vkDestroyImageView(dev, only[v], NULL);
      binds_free(&b);
      buf_free(&runs); buf_free(&z0); buf_free(&zs); buf_free(&out);
      img_free(&color); img_free(&depth);
   }
   printf("depth_test: %d right, %d wrong, %d formats not supported\n", right, wrong, none);
   return wrong != 0;
}

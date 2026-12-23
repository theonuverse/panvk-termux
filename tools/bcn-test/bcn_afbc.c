/*
 * docs/BCN-2X.md, exact mode, E0.2: how small would the exact decode of BC
 * textures be in AFBC, the GPU's lossless compression? Draws each texture 1:1
 * into an attachment of the exact mode's format, which PanVK lays out as AFBC,
 * and adds up what the header blocks say the superblocks take.
 *
 *   bcn_afbc <device> <format> <width>x<height>:<file of blocks> ...
 *   format: bc1 bc2 bc3 bc4 bc5 bc6 bc7
 *
 * PACK=<bytes> also moves the superblocks together (each at a multiple of that
 * many bytes, at least 16) in a second image of the same layout, compares what
 * the GPU reads from both and times 64 draws of each.
 *
 * MOD=<hex> another layout than the driver's choice, as a DRM modifier: AFBC
 * with superblocks of 32x8 texels or a split payload.
 *
 * Checked against the memory, which is zero before: nothing is written beyond
 * the size the headers give (they count in 2 bytes for 8-byte texels, which is
 * how that was found).
 */

#include <math.h>

#include "bcn_shader.h"

#include "bcn_afbc_frag_spv.h"
#include "bcn_afbc_vert_spv.h"

static const struct {
   const char *name;
   VkFormat bc, exact;
   unsigned block_B, texel_B;
} formats[] = {
   {"bc1", VK_FORMAT_BC1_RGBA_UNORM_BLOCK, VK_FORMAT_R8G8B8A8_UNORM, 8, 4},
   {"bc2", VK_FORMAT_BC2_UNORM_BLOCK, VK_FORMAT_R8G8B8A8_UNORM, 16, 4},
   {"bc3", VK_FORMAT_BC3_UNORM_BLOCK, VK_FORMAT_R8G8B8A8_UNORM, 16, 4},
   {"bc4", VK_FORMAT_BC4_UNORM_BLOCK, VK_FORMAT_R16_UNORM, 8, 2},
   {"bc5", VK_FORMAT_BC5_UNORM_BLOCK, VK_FORMAT_R16G16_UNORM, 16, 4},
   {"bc6", VK_FORMAT_BC6H_UFLOAT_BLOCK, VK_FORMAT_R16G16B16A16_SFLOAT, 16, 8},
   {"bc7", VK_FORMAT_BC7_UNORM_BLOCK, VK_FORMAT_R8G8B8A8_UNORM, 16, 4},
};

#define AFBC_USAGE (VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT)

static VkImage
image(VkFormat f, uint32_t w, uint32_t h, VkImageUsageFlags usage, VkDeviceMemory *mem, VkImageView *view)
{
   VkImageCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                           .imageType = VK_IMAGE_TYPE_2D,
                           .format = f,
                           .extent = {w, h, 1},
                           .mipLevels = 1,
                           .arrayLayers = 1,
                           .samples = VK_SAMPLE_COUNT_1_BIT,
                           .usage = usage};
   const uint64_t mod = getenv("MOD") && (usage & VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT) ? strtoull(getenv("MOD"), NULL, 16) : 0;
   const VkImageDrmFormatModifierListCreateInfoEXT ml = {
      .sType = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
      .drmFormatModifierCount = 1,
      .pDrmFormatModifiers = &mod};
   if (mod) {
      ii.pNext = &ml;
      ii.tiling = VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT;
   }
   VkImage img;
   VkMemoryRequirements req;
   SH_CHECK(vkCreateImage(sh.dev, &ii, NULL, &img));
   vkGetImageMemoryRequirements(sh.dev, img, &req);
   *mem = sh_alloc(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, false);
   SH_CHECK(vkBindImageMemory(sh.dev, img, *mem, 0));
   void *zero;
   SH_CHECK(vkMapMemory(sh.dev, *mem, 0, VK_WHOLE_SIZE, 0, &zero));
   memset(zero, 0, req.size);
   vkUnmapMemory(sh.dev, *mem);
   VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                               .image = img,
                               .viewType = VK_IMAGE_VIEW_TYPE_2D,
                               .format = f,
                               .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
   SH_CHECK(vkCreateImageView(sh.dev, &vi, NULL, view));
   return img;
}

static VkPipeline
pipeline(VkFormat f, VkPipelineLayout layout, bool blend)
{
   VkShaderModule m[2];
   const VkShaderModuleCreateInfo mi[2] = {
      {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof(bcn_afbc_vert_spv), .pCode = bcn_afbc_vert_spv},
      {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof(bcn_afbc_frag_spv), .pCode = bcn_afbc_frag_spv},
   };
   for (int i = 0; i < 2; i++)
      SH_CHECK(vkCreateShaderModule(sh.dev, &mi[i], NULL, &m[i]));
   const VkPipelineShaderStageCreateInfo st[2] = {
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_VERTEX_BIT, m[0], "main", NULL},
      {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_FRAGMENT_BIT, m[1], "main", NULL},
   };
   const VkPipelineVertexInputStateCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
   const VkPipelineInputAssemblyStateCreateInfo ia = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
                                                      .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
   const VkPipelineViewportStateCreateInfo vp = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
                                                 .viewportCount = 1, .scissorCount = 1};
   const VkPipelineRasterizationStateCreateInfo rs = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
                                                      .lineWidth = 1.0f};
   const VkPipelineMultisampleStateCreateInfo ms = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
                                                    .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
   const VkPipelineColorBlendAttachmentState at = {.colorWriteMask = 15,
                                                   .blendEnable = blend,
                                                   .srcColorBlendFactor = VK_BLEND_FACTOR_ONE,
                                                   .dstColorBlendFactor = VK_BLEND_FACTOR_ONE,
                                                   .srcAlphaBlendFactor = VK_BLEND_FACTOR_ONE,
                                                   .dstAlphaBlendFactor = VK_BLEND_FACTOR_ONE};
   const VkPipelineColorBlendStateCreateInfo cb = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
                                                   .attachmentCount = 1, .pAttachments = &at};
   const VkDynamicState d[2] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR};
   const VkPipelineDynamicStateCreateInfo dy = {.sType = VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
                                                .dynamicStateCount = 2, .pDynamicStates = d};
   const VkPipelineRenderingCreateInfo ri = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
                                             .colorAttachmentCount = 1, .pColorAttachmentFormats = &f};
   const VkGraphicsPipelineCreateInfo pi = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                                            .pNext = &ri,
                                            .stageCount = 2,
                                            .pStages = st,
                                            .pVertexInputState = &vi,
                                            .pInputAssemblyState = &ia,
                                            .pViewportState = &vp,
                                            .pRasterizationState = &rs,
                                            .pMultisampleState = &ms,
                                            .pColorBlendState = &cb,
                                            .pDynamicState = &dy,
                                            .layout = layout};
   VkPipeline p;
   SH_CHECK(vkCreateGraphicsPipelines(sh.dev, VK_NULL_HANDLE, 1, &pi, NULL, &p));
   return p;
}

/* t, n times over the whole of a */
static void
draw(VkCommandBuffer cb, VkPipelineLayout layout, VkPipeline p, VkImageView t, VkImageView a, uint32_t w, uint32_t h,
     unsigned n)
{
   const VkRenderingAttachmentInfo ca = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO,
                                         .imageView = a,
                                         .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
                                         .loadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE,
                                         .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
   const VkRenderingInfo ri = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO,
                               .renderArea = {{0, 0}, {w, h}},
                               .layerCount = 1,
                               .colorAttachmentCount = 1,
                               .pColorAttachments = &ca};
   vkCmdBeginRendering(cb, &ri);
   const VkViewport vp = {0, 0, w, h, 0, 1};
   const VkRect2D sc = {{0, 0}, {w, h}};
   vkCmdSetViewport(cb, 0, 1, &vp);
   vkCmdSetScissor(cb, 0, 1, &sc);
   vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
   const VkDescriptorImageInfo ii = {VK_NULL_HANDLE, t, VK_IMAGE_LAYOUT_GENERAL};
   const VkWriteDescriptorSet ws = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                                    .descriptorCount = 1,
                                    .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
                                    .pImageInfo = &ii};
   sh.push(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &ws);
   for (unsigned i = 0; i < n; i++)
      vkCmdDraw(cb, 3, 1, 0, 0);
   vkCmdEndRendering(cb);
}

/* the superblocks of a moved together in b: returns the bytes used */
static uint64_t
move_together(const uint8_t *a, uint8_t *b, uint32_t headers, uint32_t body_at, unsigned align, unsigned texel_B, unsigned unit)
{
   uint64_t next = body_at;
   uint32_t last = 0xfffffff0u, words = 0, solid = 0;
   for (uint32_t s = 0; s < headers; s++) {
      uint32_t hd[4];
      memcpy(hd, a + 16 * s, 16);
      const uint64_t lo = hd[1] | (uint64_t)hd[2] << 32;
      const unsigned __int128 bits = (unsigned __int128)lo | (unsigned __int128)hd[3] << 64;
      if (bits & 63) {
         uint64_t one = 0;
         for (unsigned q = 0; q < 16; q++) {
            const unsigned z = (unsigned)(bits >> 6 * q) & 63;
            one += z == 1 ? 16 * texel_B : z * unit;
         }
         memcpy(b + next, a + hd[0], one);
         hd[0] = next;
         next += (one + align - 1) / align * align;
         last = hd[0];
      } else {
         /* one colour: the driver keeps the address of a superblock's memory
          * here, which the GPU must not look at
          */
         words |= hd[0];
         hd[0] = last;
         solid++;
      }
      memcpy(b + 16 * s, hd, 16);
   }
   printf("   %u superblocks of one colour, their first words or-ed: %08x\n", solid, words);
   return next;
}

static double
time_draws(VkPipelineLayout layout, VkPipeline add, VkImage i, VkImageView v, VkImageView to, uint32_t w, uint32_t h)
{
   uint64_t t[2];
   vkResetQueryPool(sh.dev, sh.query, 0, 2);
   VkCommandBuffer cb = sh_begin();
   sh_barrier(cb, i, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, sh.query, 0);
   draw(cb, layout, add, v, to, w, h, 64);
   vkCmdWriteTimestamp(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, sh.query, 1);
   sh_end(cb);
   SH_CHECK(vkGetQueryPoolResults(sh.dev, sh.query, 0, 2, sizeof(t), t, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
   return (t[1] - t[0]) * sh.period / 1e6;
}

int
main(int argc, char **argv)
{
   if (argc < 4) {
      fprintf(stderr, "usage: bcn_afbc <device> <bc1..bc7> <w>x<h>:<blocks> ...\n");
      return 1;
   }
   unsigned k = 0;
   while (k < 7 && strcmp(formats[k].name, argv[2]))
      k++;
   if (k == 7)
      return 1;
   sh_init(argv[1]);

   const VkDescriptorSetLayoutBinding b = {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_FRAGMENT_BIT, NULL};
   const VkDescriptorSetLayoutCreateInfo di = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                               VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 1, &b};
   VkDescriptorSetLayout dsl;
   SH_CHECK(vkCreateDescriptorSetLayout(sh.dev, &di, NULL, &dsl));
   const VkPipelineLayoutCreateInfo pli = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 0, NULL};
   VkPipelineLayout layout;
   SH_CHECK(vkCreatePipelineLayout(sh.dev, &pli, NULL, &layout));
   VkPipeline p = pipeline(formats[k].exact, layout, false), add = pipeline(formats[k].exact, layout, true);
   const unsigned pack = getenv("PACK") ? atoi(getenv("PACK")) : 0;

   const unsigned unit = getenv("UNIT") ? atoi(getenv("UNIT")) : formats[k].texel_B > 4 ? 2 : 1;
   bool failed = false;
   uint64_t all_blocks = 0, all_afbc = 0, all_header = 0, all_pages = 0;
   for (int i = 3; i < argc; i++) {
      uint32_t w, h;
      int at = 0;
      if (sscanf(argv[i], "%ux%u:%n", &w, &h, &at) != 2 || !at)
         return 1;
      const size_t size = (size_t)((w + 3) / 4) * ((h + 3) / 4) * formats[k].block_B;
      FILE *f = fopen(argv[i] + at, "rb");
      if (!f || size > SH_MAX * 16 || fread(sh.map[0], 1, size, f) != size) {
         fprintf(stderr, "%s: cannot read %zu bytes\n", argv[i] + at, size);
         return 1;
      }
      fclose(f);

      VkDeviceMemory tm, am;
      VkImageView tv, av;
      VkImage t = image(formats[k].bc, w, h, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &tm, &tv);
      VkImage a = image(formats[k].exact, w, h, AFBC_USAGE, &am, &av);
      VkCommandBuffer cb = sh_begin();
      sh_barrier(cb, t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
      sh_barrier(cb, a, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
      const VkBufferImageCopy c = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}};
      vkCmdCopyBufferToImage(cb, sh.buf[0], t, VK_IMAGE_LAYOUT_GENERAL, 1, &c);
      sh_barrier(cb, t, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
      draw(cb, layout, p, tv, av, w, h, 1);
      sh_barrier(cb, a, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
      sh_end(cb);

      /* the headers: 16 bytes for each 16x16 texels: where they lie, and the
       * sizes of 16 4x4 parts in 6 bits each (0: as the last, 1: not compressed)
       */
      const uint32_t *m;
      SH_CHECK(vkMapMemory(sh.dev, am, 0, VK_WHOLE_SIZE, 0, (void **)&m));
      const uint32_t supers = ((w + 15) / 16) * ((h + 15) / 16);
      uint64_t body = 0, solid = 0, raw = 0, there = 0, beyond = 0;
      for (uint32_t s = 0; s < supers; s++) {
         const uint32_t *hd = m + 4 * s;
         uint64_t one = 0;
         const uint64_t lo = hd[1] | (uint64_t)hd[2] << 32;
         const unsigned __int128 bits = (unsigned __int128)lo | (unsigned __int128)hd[3] << 64;
         if (!(bits & 63)) {
            solid++;
            continue;
         }
         for (unsigned q = 0; q < 16; q++) {
            const unsigned z = (unsigned)(bits >> 6 * q) & 63;
            one += z == 1 ? 16 * formats[k].texel_B / unit : z;
            raw += z == 1;
         }
         one *= unit;
         body += (one + 15) / 16 * 16; /* the hardware wants them at 16 bytes */
         /* the memory was zero before: how far the superblock was really written */
         const uint8_t *data = (const uint8_t *)m + hd[0];
         uint64_t end = 256 * formats[k].texel_B;
         while (end && !data[end - 1])
            end--;
         there += end;
         beyond += end > one;
      }
      const uint64_t header = (uint64_t)supers * 16, packed = (header + 63) / 64 * 64 + body;
      if (pack && (size_t)w * h * formats[k].texel_B <= SH_MAX * 16) {
         VkDeviceMemory bm, om;
         VkImageView bv, ov;
         VkImage b = image(formats[k].exact, w, h, AFBC_USAGE, &bm, &bv);
         VkImage o = image(formats[k].exact, w, h, AFBC_USAGE, &om, &ov);
         uint8_t *bp;
         SH_CHECK(vkMapMemory(sh.dev, bm, 0, VK_WHOLE_SIZE, 0, (void **)&bp));
         /* 8x8 superblocks are a tile of headers; the bodies start at 4096 */
         const uint32_t tiles = w > 64 && h > 64 ? ((w + 127) / 128 * 8) * ((h + 127) / 128 * 8) : supers;
         const uint64_t used = move_together((const uint8_t *)m, bp, tiles, (tiles * 16 + 4095) / 4096 * 4096, pack,
                                             formats[k].texel_B, unit);
         vkUnmapMemory(sh.dev, bm);
         VkCommandBuffer cb2 = sh_begin();
         sh_barrier(cb2, b, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
         sh_barrier(cb2, o, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
         vkCmdCopyImageToBuffer(cb2, a, VK_IMAGE_LAYOUT_GENERAL, sh.buf[0], 1, &c);
         vkCmdCopyImageToBuffer(cb2, b, VK_IMAGE_LAYOUT_GENERAL, sh.buf[1], 1, &c);
         sh_barrier(cb2, VK_NULL_HANDLE, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
         sh_end(cb2);
         const size_t bytes = (size_t)w * h * formats[k].texel_B;
         size_t differ = 0, set = 0;
         for (size_t x = 0; x < bytes; x++) {
            differ += ((const uint8_t *)sh.map[0])[x] != ((const uint8_t *)sh.map[1])[x];
            set += ((const uint8_t *)sh.map[0])[x] != 0;
         }
         double ta = 1e9, tb = 1e9;
         for (int r = 0; r < 5; r++) {
            ta = fmin(ta, time_draws(layout, add, a, av, ov, w, h));
            tb = fmin(tb, time_draws(layout, add, b, bv, ov, w, h));
         }
         printf("   moved together at %u: %.2fx, %zu of %zu bytes differ (%zu not zero); 64 draws %.2f -> %.2f ms\n", pack,
                (double)used / size, differ, bytes, set, ta, tb);
         failed |= differ != 0;
         vkDestroyImageView(sh.dev, bv, NULL);
         vkDestroyImageView(sh.dev, ov, NULL);
         vkDestroyImage(sh.dev, b, NULL);
         vkDestroyImage(sh.dev, o, NULL);
         vkFreeMemory(sh.dev, bm, NULL);
         vkFreeMemory(sh.dev, om, NULL);
      }
      vkUnmapMemory(sh.dev, am);
      const char *base = strrchr(argv[i], '/');
      printf("%s %5ux%-5u exact %.2fx, AFBC packed %.2fx the blocks (headers %.2fx, solid %.0f%%, raw parts %.0f%%; written %.2fx, beyond the size %llu)  %s\n",
             argv[2], w, h, (double)w * h * formats[k].texel_B / size, (double)packed / size, (double)header / size,
             100.0 * solid / supers, 100.0 * raw / (16.0 * supers), (double)there / size,
             (unsigned long long)beyond, base ? base + 1 : argv[i]);
      all_blocks += size;
      all_afbc += packed;
      all_header += header;
      all_pages += (packed + 4095) / 4096 * 4096;
      vkDestroyImageView(sh.dev, tv, NULL);
      vkDestroyImageView(sh.dev, av, NULL);
      vkDestroyImage(sh.dev, t, NULL);
      vkDestroyImage(sh.dev, a, NULL);
      vkFreeMemory(sh.dev, tm, NULL);
      vkFreeMemory(sh.dev, am, NULL);
   }
   printf("%s all: %.1f MiB of blocks, AFBC packed %.2fx, in whole pages %.2fx\n", argv[2], all_blocks / 1048576.0,
          (double)all_afbc / all_blocks, (double)all_pages / all_blocks);
   return failed;
}

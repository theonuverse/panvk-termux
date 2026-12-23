/*
 * docs/BCN-2X.md, E4: what a BC image gives outside of itself with a border
 * colour. The rule of Vulkan ("Texel Replacement", "Conversion to RGBA"): the
 * border colour in the channels the format has, 0, 0, 0, 1 in the others, so an
 * image of BC1_RGB, BC4, BC5 or BC6H is opaque there too.
 *
 *   bcn_border <device>      (tools/bcn-test/upload.sh './bcn_border Mali')
 */

#include "bcn_shader.h"

#include "bcn_border_spv.h"

static const struct {
   const char *name;
   VkFormat format;
   unsigned channels;
} formats[] = {
   {"BC1_RGB", VK_FORMAT_BC1_RGB_UNORM_BLOCK, 3},   {"BC1_RGB sRGB", VK_FORMAT_BC1_RGB_SRGB_BLOCK, 3},
   {"BC1_RGBA", VK_FORMAT_BC1_RGBA_UNORM_BLOCK, 4}, {"BC2", VK_FORMAT_BC2_UNORM_BLOCK, 4},
   {"BC3", VK_FORMAT_BC3_UNORM_BLOCK, 4},           {"BC4", VK_FORMAT_BC4_UNORM_BLOCK, 1},
   {"BC4 SNORM", VK_FORMAT_BC4_SNORM_BLOCK, 1},     {"BC5", VK_FORMAT_BC5_UNORM_BLOCK, 2},
   {"BC5 SNORM", VK_FORMAT_BC5_SNORM_BLOCK, 2},     {"BC6H UFLOAT", VK_FORMAT_BC6H_UFLOAT_BLOCK, 3},
   {"BC6H SFLOAT", VK_FORMAT_BC6H_SFLOAT_BLOCK, 3}, {"BC7", VK_FORMAT_BC7_UNORM_BLOCK, 4},
};

static const struct {
   VkBorderColor color;
   float v[4];
} borders[] = {
   {VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK, {0, 0, 0, 0}},
   {VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK, {0, 0, 0, 1}},
   {VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE, {1, 1, 1, 1}},
};

int
main(int argc, char **argv)
{
   unsigned wrong = 0;

   if (argc < 2)
      return 1;
   sh_init(argv[1]);

   VkDescriptorSetLayoutBinding b[2] = {
      {0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo di = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                         VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, b};
   VkDescriptorSetLayout dsl;
   SH_CHECK(vkCreateDescriptorSetLayout(sh.dev, &di, NULL, &dsl));
   VkPipelineLayoutCreateInfo pi = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl};
   VkPipelineLayout layout;
   SH_CHECK(vkCreatePipelineLayout(sh.dev, &pi, NULL, &layout));
   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, sizeof(bcn_border_spv),
                                  bcn_border_spv};
   VkShaderModule m;
   SH_CHECK(vkCreateShaderModule(sh.dev, &mi, NULL, &m));
   VkComputePipelineCreateInfo ci = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
                                     .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0,
                                               VK_SHADER_STAGE_COMPUTE_BIT, m, "main", NULL},
                                     .layout = layout};
   VkPipeline p;
   SH_CHECK(vkCreateComputePipelines(sh.dev, VK_NULL_HANDLE, 1, &ci, NULL, &p));
   VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                            .size = 256,
                            .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
   VkBuffer out;
   SH_CHECK(vkCreateBuffer(sh.dev, &bi, NULL, &out));
   VkMemoryRequirements req;
   vkGetBufferMemoryRequirements(sh.dev, out, &req);
   VkDeviceMemory om =
      sh_alloc(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, false);
   float *got;
   SH_CHECK(vkBindBufferMemory(sh.dev, out, om, 0));
   SH_CHECK(vkMapMemory(sh.dev, om, 0, VK_WHOLE_SIZE, 0, (void **)&got));

   memset(sh.map[0], 0x5a, 64 * 64 * 16);
   for (unsigned f = 0; f < sizeof(formats) / sizeof(formats[0]); f++) {
      VkImageCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                              .imageType = VK_IMAGE_TYPE_2D,
                              .format = formats[f].format,
                              .extent = {256, 256, 1},
                              .mipLevels = 1,
                              .arrayLayers = 1,
                              .samples = VK_SAMPLE_COUNT_1_BIT,
                              .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
      VkImage img;
      SH_CHECK(vkCreateImage(sh.dev, &ii, NULL, &img));
      vkGetImageMemoryRequirements(sh.dev, img, &req);
      SH_CHECK(vkBindImageMemory(sh.dev, img, sh_alloc(req, 0, false), 0));
      VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                                  .image = img,
                                  .viewType = VK_IMAGE_VIEW_TYPE_2D,
                                  .format = formats[f].format,
                                  .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
      VkImageView view;
      SH_CHECK(vkCreateImageView(sh.dev, &vi, NULL, &view));

      for (unsigned k = 0; k < sizeof(borders) / sizeof(borders[0]); k++) {
         VkSamplerCreateInfo si = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
                                   .addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
                                   .addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
                                   .borderColor = borders[k].color};
         VkSampler s;
         SH_CHECK(vkCreateSampler(sh.dev, &si, NULL, &s));
         VkCommandBuffer cb = sh_begin();
         sh_barrier(cb, img, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
         VkBufferImageCopy r = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {256, 256, 1}};
         vkCmdCopyBufferToImage(cb, sh.buf[0], img, VK_IMAGE_LAYOUT_GENERAL, 1, &r);
         sh_barrier(cb, img, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, p);
         VkDescriptorImageInfo ti = {s, view, VK_IMAGE_LAYOUT_GENERAL};
         VkDescriptorBufferInfo oi = {out, 0, VK_WHOLE_SIZE};
         VkWriteDescriptorSet wr[2] = {
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
             .descriptorCount = 1,
             .descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
             .pImageInfo = &ti},
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
             .dstBinding = 1,
             .descriptorCount = 1,
             .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
             .pBufferInfo = &oi},
         };
         sh.push(cb, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 2, wr);
         vkCmdDispatch(cb, 1, 1, 1);
         sh_barrier(cb, VK_NULL_HANDLE, 0, 0);
         sh_end(cb);

         float want[4] = {0, 0, 0, 1};
         memcpy(want, borders[k].v, formats[f].channels * sizeof(float));
         const bool bad = memcmp(want, got, sizeof(want)) != 0;
         wrong += bad;
         if (bad || getenv("SHOW"))
            printf("%-12s border %g %g %g %g: %g %g %g %g%s\n", formats[f].name, borders[k].v[0], borders[k].v[1],
                   borders[k].v[2], borders[k].v[3], got[0], got[1], got[2], got[3], bad ? "  WRONG" : "");
      }
   }
   printf("%s: %u wrong\n", wrong ? "FAIL" : "PASS", wrong);
   return wrong != 0;
}

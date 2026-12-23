/*
 * docs/BCN-2X.md, Step 6: how fast the texture unit reads BC images the way
 * games do, in Gtexel/s. Eight filtered reads per invocation, trilinear, 2048 x
 * 2048 invocations, in eight modes: 8 from eight images in turn (- one image), M
 * between two mips (- level 0), S at an angle and turned (- upright).
 *
 *   bcn_sample <device> [format]     ANISO=1: 2x anisotropic
 *                                    LONG=<seconds>: only the hardest mode, all that time
 * Build and run: tools/bcn-test/sample.sh. Look at the driver's log
 * (PANVK_DEBUG=bcn) to see which way an image really took.
 */

#include "bcn_shader.h"

#include "bcn_sample_spv.h"
#include <time.h>

static const struct {
   const char *name;
   VkFormat format;
   unsigned channels;
} formats[] = {
   {"BC1_RGB", VK_FORMAT_BC1_RGB_UNORM_BLOCK, 3},   {"BC1_RGB sRGB", VK_FORMAT_BC1_RGB_SRGB_BLOCK, 3},
   {"BC1_RGBA", VK_FORMAT_BC1_RGBA_UNORM_BLOCK, 4}, {"BC2", VK_FORMAT_BC2_UNORM_BLOCK, 4},
   {"BC3", VK_FORMAT_BC3_UNORM_BLOCK, 4},           {"BC4", VK_FORMAT_BC4_UNORM_BLOCK, 1},
   {"BC4 SNORM", VK_FORMAT_BC4_SNORM_BLOCK, 1},     {"BC5", VK_FORMAT_BC5_UNORM_BLOCK, 2},
   {"BC5 SNORM", VK_FORMAT_BC5_SNORM_BLOCK, 2},     {"BC6H", VK_FORMAT_BC6H_UFLOAT_BLOCK, 3},
   {"BC6H SFLOAT", VK_FORMAT_BC6H_SFLOAT_BLOCK, 3}, {"BC7", VK_FORMAT_BC7_UNORM_BLOCK, 4},
};

static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e3+t.tv_nsec*1e-6;}
int
main(int argc, char **argv)
{

   if (argc < 2)
      return 1;
   sh_init(argv[1]);

   VkDescriptorSetLayoutBinding b[2] = {
      {0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 8, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
      {1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
   };
   VkDescriptorSetLayoutCreateInfo di = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL,
                                         VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR, 2, b};
   VkDescriptorSetLayout dsl;
   SH_CHECK(vkCreateDescriptorSetLayout(sh.dev, &di, NULL, &dsl));
   VkPipelineLayoutCreateInfo pi = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl};
   VkPipelineLayout layout;
   SH_CHECK(vkCreatePipelineLayout(sh.dev, &pi, NULL, &layout));
   VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, sizeof(bcn_sample_spv),
                                  bcn_sample_spv};
   VkShaderModule m;
   SH_CHECK(vkCreateShaderModule(sh.dev, &mi, NULL, &m));
   VkPipeline p[8];
   for (int far = 0; far < 8; far++) {
   VkSpecializationMapEntry me = {0, 0, 4};
   VkSpecializationInfo spi = {1, &me, 4, &far};
   VkComputePipelineCreateInfo ci = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
                                     .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0,
                                               VK_SHADER_STAGE_COMPUTE_BIT, m, "main", &spi},
                                     .layout = layout};
   SH_CHECK(vkCreateComputePipelines(sh.dev, VK_NULL_HANDLE, 1, &ci, NULL, &p[far]));
   }
   VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                            .size = 256,
                            .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
   VkBuffer out;
   SH_CHECK(vkCreateBuffer(sh.dev, &bi, NULL, &out));
   VkMemoryRequirements req;
   vkGetBufferMemoryRequirements(sh.dev, out, &req);
   VkDeviceMemory om =
      sh_alloc(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, false);
   void *got;
   SH_CHECK(vkBindBufferMemory(sh.dev, out, om, 0));
   SH_CHECK(vkMapMemory(sh.dev, om, 0, VK_WHOLE_SIZE, 0, &got));

   for (size_t i = 0; i < 16u << 20; i++) ((uint8_t *)sh.map[0])[i] = (i * 2654435761u) >> 13;
   for (unsigned f = 0; f < sizeof(formats) / sizeof(formats[0]); f++) {
      if (argc > 2 && strcmp(argv[2], formats[f].name)) continue;
      VkImageCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                              .imageType = VK_IMAGE_TYPE_2D,
                              .format = formats[f].format,
                              .extent = {1024, 1024, 1},
                              .mipLevels = 11,
                              .arrayLayers = 1,
                              .samples = VK_SAMPLE_COUNT_1_BIT,
                              .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
      VkImage img; VkImageView view; VkDescriptorImageInfo ti[8]; for (int t = 0; t < 8; t++) {
      SH_CHECK(vkCreateImage(sh.dev, &ii, NULL, &img));
      vkGetImageMemoryRequirements(sh.dev, img, &req);
      SH_CHECK(vkBindImageMemory(sh.dev, img, sh_alloc(req, 0, false), 0));
      VkImageViewCreateInfo vi = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                                  .image = img,
                                  .viewType = VK_IMAGE_VIEW_TYPE_2D,
                                  .format = formats[f].format,
                                  .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 11, 0, 1}};
      SH_CHECK(vkCreateImageView(sh.dev, &vi, NULL, &view));

      VkSamplerCreateInfo si = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .magFilter = VK_FILTER_LINEAR, .minFilter = VK_FILTER_LINEAR, .mipmapMode = VK_SAMPLER_MIPMAP_MODE_LINEAR, .maxLod = 13, .anisotropyEnable = getenv("ANISO") != NULL, .maxAnisotropy = 2};
      VkSampler s;
      SH_CHECK(vkCreateSampler(sh.dev, &si, NULL, &s));
      VkCommandBuffer cb = sh_begin();
      sh_barrier(cb, img, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
      for (unsigned l = 0; l < 11; l++) {
      VkBufferImageCopy r = {.bufferOffset = 4096 * l, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, l, 0, 1}, .imageExtent = {1024 >> l, 1024 >> l, 1}};
      vkCmdCopyBufferToImage(cb, sh.buf[0], img, VK_IMAGE_LAYOUT_GENERAL, 1, &r); }
      sh_barrier(cb, img, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_GENERAL);
      sh_end(cb);
      ti[t] = (VkDescriptorImageInfo){s, view, VK_IMAGE_LAYOUT_GENERAL}; }
      double end = now() + 1e3 * atof(getenv("LONG") ? getenv("LONG") : "0"); do
      for (int far = getenv("LONG") ? 7 : 0; far < 8; far++) {
         double best = 1e9;
         for (int rep = 0; rep < 12; rep++) {
         VkCommandBuffer cb = sh_begin();
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, p[far]);
         VkDescriptorBufferInfo oi = {out, 0, VK_WHOLE_SIZE};
         VkWriteDescriptorSet wr[2] = {
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .descriptorCount = 8, .descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, .pImageInfo = ti},
            {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstBinding = 1, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &oi},
         };
         sh.push(cb, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 2, wr);
         for (int k = 0; k < 4; k++) vkCmdDispatch(cb, 128, 128, 1);
         double t = now();
         sh_end(cb);
         t = now() - t;
         if (t < best) best = t;
         }
         printf("%-12s %s%s%s %.2f ms, %.1f Gtexel/s\n", formats[f].name, far & 1 ? "8" : "-", far & 2 ? "M" : "-", far & 4 ? "S" : "-", best, 4 * 2048.0 * 2048 * 8 / best * 1e-6);
      } while (now() < end);
   }
   return 0;
}

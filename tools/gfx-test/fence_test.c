/*
 * Present fences: those of one swapchain have to signal in the order of the presents, and a fence that has
 * signalled can be used again at once. No window: VK_EXT_headless_surface.
 *
 *   fence_test [-v] [-n presents] [filter ...]
 */
#include "vkt.h"
#include <time.h>

enum { FENCES = 48, SWAPS = 2, WAITS = 3 };
static const char *uses[] = {"present again", "submit"};
struct slot { VkFence f; uint64_t serial; VkSemaphore wait[WAITS], acq; };

static VkSemaphore sem_new(void)
{
   VkSemaphore s;
   CHECK(vkCreateSemaphore(dev, &(VkSemaphoreCreateInfo){VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO}, NULL, &s));
   return s;
}

int main(int argc, char **argv)
{
   int verbose = 0, presents = 3000, right = 0, wrong = 0, a = 1;
   for (; a < argc && argv[a][0] == '-'; a++) {
      if (argv[a][1] == 'v') verbose = 1;
      else if (argv[a][1] == 'n') presents = atoi(argv[++a]);
   }
   setvbuf(stdout, NULL, _IOLBF, 0);
   vkt_inst_ext[vkt_inst_n++] = VK_KHR_SURFACE_EXTENSION_NAME;
   vkt_inst_ext[vkt_inst_n++] = VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME;
   vkt_inst_ext[vkt_inst_n++] = VK_KHR_GET_SURFACE_CAPABILITIES_2_EXTENSION_NAME;
   vkt_inst_ext[vkt_inst_n++] = VK_EXT_SURFACE_MAINTENANCE_1_EXTENSION_NAME;
   VkPhysicalDeviceSwapchainMaintenance1FeaturesEXT m1 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SWAPCHAIN_MAINTENANCE_1_FEATURES_EXT, NULL, 1};
   vkt_init(&m1, (const char *[]){VK_KHR_SWAPCHAIN_EXTENSION_NAME, VK_EXT_SWAPCHAIN_MAINTENANCE_1_EXTENSION_NAME}, 2);
   struct buf from = buf_new(4 << 20), to = buf_new(4 << 20);

   for (unsigned c = 0; c < SWAPS * WAITS * ARRAY(uses); c++) {
      const unsigned swaps = 1 + c % SWAPS, waits = 1 + c / SWAPS % WAITS, use = c / SWAPS / WAITS;
      snprintf(vkt_name, sizeof(vkt_name), "%u swapchains, %u semaphores, fence for %s", swaps, waits, uses[use]);
      int run = a == argc;
      for (int i = a; i < argc; i++) run |= strstr(vkt_name, argv[i]) != NULL;
      if (!run) continue;

      VkSurfaceKHR surf[SWAPS];
      VkSwapchainKHR sc[SWAPS];
      VkImage im[SWAPS][8];
      uint32_t n[SWAPS];
      PFN_vkCreateHeadlessSurfaceEXT create = (void *)vkGetInstanceProcAddr(inst, "vkCreateHeadlessSurfaceEXT");
      for (unsigned k = 0; k < swaps; k++) {
         CHECK(create(inst, &(VkHeadlessSurfaceCreateInfoEXT){VK_STRUCTURE_TYPE_HEADLESS_SURFACE_CREATE_INFO_EXT}, NULL, &surf[k]));
         VkBool32 ok;
         CHECK(vkGetPhysicalDeviceSurfaceSupportKHR(pdev, 0, surf[k], &ok));
         CHECK(vkCreateSwapchainKHR(dev, &(VkSwapchainCreateInfoKHR){.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surf[k], .minImageCount = 4,
            .imageFormat = VK_FORMAT_B8G8R8A8_UNORM, .imageExtent = {64, 64}, .imageArrayLayers = 1, .imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT,
            .preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, .compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
            .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = 1}, NULL, &sc[k]));
         n[k] = 8;
         CHECK(vkGetSwapchainImagesKHR(dev, sc[k], &n[k], im[k]));
      }
      static struct slot sl[SWAPS][FENCES];
      memset(sl, 0, sizeof(sl));
      for (unsigned k = 0; k < swaps; k++)
         for (int i = 0; i < FENCES; i++) {
            CHECK(vkCreateFence(dev, &(VkFenceCreateInfo){VK_STRUCTURE_TYPE_FENCE_CREATE_INFO}, NULL, &sl[k][i].f));
            for (unsigned w = 0; w < waits; w++) sl[k][i].wait[w] = sem_new();
            sl[k][i].acq = sem_new();
         }
      /* The image goes to the present layout once; nothing draws to it */
      VkCommandBuffer init = cb_begin();
      for (unsigned k = 0; k < swaps; k++)
         for (uint32_t i = 0; i < n[k]; i++)
            vkCmdPipelineBarrier2(init, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers =
               &(VkImageMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, .image = im[k][i],
               .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}}});
      cb_run(init);
      VkCommandBuffer cb[2];                             /* short and long GPU work */
      CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, pool, VK_COMMAND_BUFFER_LEVEL_PRIMARY, 2}, cb));
      for (int i = 0; i < 2; i++) {
         CHECK(vkBeginCommandBuffer(cb[i], &(VkCommandBufferBeginInfo){VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, NULL, VK_COMMAND_BUFFER_USAGE_SIMULTANEOUS_USE_BIT}));
         vkCmdCopyBuffer(cb[i], from.b, to.b, 1, &(VkBufferCopy){.size = i ? from.size : 256});
         CHECK(vkEndCommandBuffer(cb[i]));
      }

      unsigned order = 0, lost = 0, back = 0, signalled = 0;
      uint64_t serial = 0;
      uint32_t rnd = 1;
      for (int p = 0; p < presents; p++) {
         const int i = p % FENCES;
         uint32_t idx[SWAPS];
         VkFence fences[SWAPS];
         VkSemaphore all[SWAPS * WAITS];
         for (unsigned k = 0; k < swaps; k++) {
            struct slot *s = &sl[k][i];
            if (s->serial) {                             /* 48 presents ago */
               CHECK(vkWaitForFences(dev, 1, &s->f, 1, 5000000000ull));
               CHECK(vkResetFences(dev, 1, &s->f));
               s->serial = 0;
            }
            CHECK(vkAcquireNextImageKHR(dev, sc[k], 5000000000ull, s->acq, NULL, &idx[k]));
            fences[k] = s->f;
         }
         /* One submit per semaphore, all of them with the present's name on it */
         for (unsigned w = 0; w < waits; w++) {
            VkSemaphore acq[SWAPS], *sig = &all[w];
            VkPipelineStageFlags st[SWAPS];
            for (unsigned k = 0; k < swaps; k++) acq[k] = sl[k][i].acq, st[k] = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
            *sig = sl[0][i].wait[w];
            rnd = hash(rnd);
            CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){VK_STRUCTURE_TYPE_SUBMIT_INFO, NULL, w ? 0 : swaps, acq, st, 1, &cb[rnd % 8 == 0], 1, sig}, NULL));
         }
         VkSwapchainPresentFenceInfoEXT fi = {VK_STRUCTURE_TYPE_SWAPCHAIN_PRESENT_FENCE_INFO_EXT, NULL, swaps, fences};
         CHECK(vkQueuePresentKHR(queue, &(VkPresentInfoKHR){VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, &fi, waits, all, swaps, sc, idx}));
         serial++;
         for (unsigned k = 0; k < swaps; k++) sl[k][i].serial = serial;

         /* From the newest to the oldest: after one that has signalled, all have to */
         for (int look = 0; look < 6; look++)
            for (unsigned k = 0; k < swaps; k++) {
               uint64_t seen = 0;
               int fresh = -1;
               for (int d = 0; d < FENCES; d++) {
                  const int j = ((i - d) % FENCES + FENCES) % FENCES;
                  struct slot *s = &sl[k][j];
                  if (!s->serial || s->serial > serial) continue;
                  VkResult r = vkGetFenceStatus(dev, s->f);
                  if (r < 0) CHECK(r);
                  if (r == VK_SUCCESS) {
                     signalled++;
                     if (!seen) seen = s->serial, fresh = j;
                  } else if (seen && ++order <= 3) {
                     printf("WRONG %s: present %llu has signalled, %llu has not\n", vkt_name, (unsigned long long)seen, (unsigned long long)s->serial);
                  }
               }
               /* The newest one that signalled, used for something else at once. Its value may not go back. */
               if (use && fresh >= 0) {
                  struct slot *s = &sl[k][fresh];
                  CHECK(vkResetFences(dev, 1, &s->f));
                  CHECK(vkQueueSubmit(queue, 0, NULL, s->f));
                  if (vkWaitForFences(dev, 1, &s->f, 1, 3000000000ull) != VK_SUCCESS && ++lost <= 3) printf("WRONG %s: a fence used again never signalled\n", vkt_name);
                  if (p % 16 == 0) nanosleep(&(struct timespec){0, 500000}, NULL);
                  if (vkGetFenceStatus(dev, s->f) != VK_SUCCESS && ++back <= 3) printf("WRONG %s: a fence went back to unsignalled\n", vkt_name);
                  CHECK(vkResetFences(dev, 1, &s->f));
                  s->serial = 0;
               }
            }
      }
      CHECK(vkDeviceWaitIdle(dev));
      const unsigned bad = order + lost + back;
      if (bad) wrong++; else right++;
      if (bad || verbose) printf("%s %s: %u out of order, %u lost, %u gone back, %u looks at a signalled one\n", bad ? "wrong" : "right", vkt_name, order, lost, back, signalled);
      for (unsigned k = 0; k < swaps; k++) {
         vkDestroySwapchainKHR(dev, sc[k], NULL);
         vkDestroySurfaceKHR(inst, surf[k], NULL);
         for (int i = 0; i < FENCES; i++) {
            vkDestroyFence(dev, sl[k][i].f, NULL);
            vkDestroySemaphore(dev, sl[k][i].acq, NULL);
            for (unsigned w = 0; w < waits; w++) vkDestroySemaphore(dev, sl[k][i].wait[w], NULL);
         }
      }
      vkFreeCommandBuffers(dev, pool, 2, cb);
   }
   printf("fence_test: %d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

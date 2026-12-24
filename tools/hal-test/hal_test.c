/* Loads a bionic Vulkan driver the way Android does (HMI -> hwvulkan), prints what it is, and checks that the
 * GPU really writes: a buffer fill, and an image clear that is copied back. Then it does what Android's swapchain
 * does: buffers from gralloc with the usage the driver asks for, cleared by the GPU, handed over with a fence and read
 * by the CPU; and a buffer of unknown layout, which the driver may refuse but must survive. Exit 0 = all right.
 * Build: scripts/driver/droiddeck.sh haltest    Usage: hal_test /path/to/libvulkan_panfrost.so */
#include <android/hardware_buffer.h>
#include <dlfcn.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <vulkan/vulkan.h>
#include <hardware/hwvulkan.h>
#include <vulkan/vk_android_native_buffer.h>

#define OK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { printf("FAIL %s = %d\n", #x, r_); return 1; } } while (0)
#define FN(n) PFN_##n n = (PFN_##n)gipa(inst, #n); if (!n) { printf("FAIL no %s\n", #n); return 1; }
#define N 256

#define DFN(n) PFN_##n n = (PFN_##n)gdpa(dev, #n); if (!n) { printf("FAIL no %s\n", #n); return 1; }
typedef const native_handle_t *(*get_handle_t)(const AHardwareBuffer *);

static int swapchain(PFN_vkGetInstanceProcAddr gipa, VkInstance inst, VkPhysicalDevice pd, VkDevice dev, VkQueue queue, VkCommandBuffer cb)
{
   static const struct { VkFormat vk; uint32_t ahb; int bpp; } fmts[] = {
      {VK_FORMAT_R8G8B8A8_UNORM, AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM, 4},
      {VK_FORMAT_A2B10G10R10_UNORM_PACK32, AHARDWAREBUFFER_FORMAT_R10G10B10A2_UNORM, 4},
      {VK_FORMAT_R16G16B16A16_SFLOAT, AHARDWAREBUFFER_FORMAT_R16G16B16A16_FLOAT, 8},
   };
   const uint32_t w = 1284, h = 720; /* the width is no multiple of 16 */
   FN(vkGetPhysicalDeviceImageFormatProperties2)
   PFN_vkGetDeviceProcAddr gdpa = (PFN_vkGetDeviceProcAddr)gipa(inst, "vkGetDeviceProcAddr");
   DFN(vkGetSwapchainGrallocUsage2ANDROID) DFN(vkAcquireImageANDROID) DFN(vkQueueSignalReleaseImageANDROID)
   DFN(vkCreateImage) DFN(vkDestroyImage) DFN(vkCreateSemaphore) DFN(vkDestroySemaphore) DFN(vkQueueSubmit) DFN(vkQueueWaitIdle)
   DFN(vkResetCommandBuffer) DFN(vkBeginCommandBuffer) DFN(vkEndCommandBuffer) DFN(vkCmdPipelineBarrier) DFN(vkCmdClearColorImage)
   get_handle_t get_handle = (get_handle_t)dlsym(RTLD_DEFAULT, "AHardwareBuffer_getNativeHandle");
   if (!get_handle) { printf("FAIL no AHardwareBuffer_getNativeHandle\n"); return 1; }
   VkImageUsageFlags iu = VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
   int failed = 0, fence = -1;

   for (int i = 0; i < 7; i++) {
      int f = i % 3, foreign = i == 6; /* the last buffer has only the GPU usage of another program */
      uint64_t cons = 0, prod = 0;
      if (i < 3) { /* Android 16 and later ask this way first */
         VkPhysicalDeviceExternalImageFormatInfo ex = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
            .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_ANDROID_HARDWARE_BUFFER_BIT_ANDROID};
         VkPhysicalDeviceImageFormatInfo2 fi = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2, &ex, fmts[f].vk,
                                                VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL, iu, 0};
         VkAndroidHardwareBufferUsageANDROID au = {VK_STRUCTURE_TYPE_ANDROID_HARDWARE_BUFFER_USAGE_ANDROID};
         VkImageFormatProperties2 fp = {VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2, &au};
         OK(vkGetPhysicalDeviceImageFormatProperties2(pd, &fi, &fp));
         prod = au.androidHardwareBufferUsage;
      } else {
         OK(vkGetSwapchainGrallocUsage2ANDROID(dev, fmts[f].vk, iu, 0, &cons, &prod));
      }
      uint64_t usage = foreign ? AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE | AHARDWAREBUFFER_USAGE_GPU_FRAMEBUFFER : cons | prod;
      AHardwareBuffer_Desc d = {.width = w, .height = h, .layers = 1, .format = fmts[f].ahb,
                                .usage = usage | AHARDWAREBUFFER_USAGE_COMPOSER_OVERLAY};
      AHardwareBuffer *ahb;
      if (AHardwareBuffer_allocate(&d, &ahb)) { printf("FAIL gralloc, usage 0x%llx\n", (unsigned long long)d.usage); return 1; }
      AHardwareBuffer_describe(ahb, &d);
      const native_handle_t *handle = get_handle(ahb);
      if (getenv("HAL_TEST_VERBOSE")) {
         printf("  gralloc: usage 0x%llx, stride %u, %d fds:", (unsigned long long)d.usage, d.stride, handle->numFds);
         for (int k = 0; k < handle->numFds; k++) printf(" %lld", (long long)lseek(handle->data[k], 0, SEEK_END));
         printf(" bytes, %d ints\n", handle->numInts);
         fflush(stdout);
      }
      VkNativeBufferANDROID nb = {.sType = VK_STRUCTURE_TYPE_NATIVE_BUFFER_ANDROID, .handle = handle, .stride = d.stride,
                                  .format = d.format, .usage = (int)d.usage, .usage3 = d.usage};
      VkImageCreateInfo ici = {VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .pNext = &nb, .imageType = VK_IMAGE_TYPE_2D,
                               .format = fmts[f].vk, .extent = {w, h, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = 1, .usage = iu};
      VkImage img;
      VkResult r = vkCreateImage(dev, &ici, NULL, &img);
      if (foreign) {
         printf("buffer of unknown layout: %s (%d)\n", r == VK_SUCCESS ? "taken" : "refused", r);
         if (r == VK_SUCCESS) vkDestroyImage(dev, img, NULL);
         AHardwareBuffer_release(ahb);
         break;
      }
      if (r != VK_SUCCESS) { printf("FAIL vkCreateImage for a swapchain buffer = %d\n", r); return 1; }

      VkSemaphoreCreateInfo sci = {VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};
      VkSemaphore acq, done;
      OK(vkCreateSemaphore(dev, &sci, NULL, &acq));
      OK(vkCreateSemaphore(dev, &sci, NULL, &done));
      OK(vkAcquireImageANDROID(dev, img, fence, acq, VK_NULL_HANDLE)); /* the fence of the frame before */
      OK(vkResetCommandBuffer(cb, 0));
      VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
      OK(vkBeginCommandBuffer(cb, &bi));
      VkImageSubresourceRange all = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
      VkImageMemoryBarrier b = {VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                                .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, .image = img, .subresourceRange = all};
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &b);
      VkClearColorValue c = {.float32 = {1.0f, 0.0f, i & 1, 1.0f}};
      vkCmdClearColorImage(cb, img, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &c, 1, &all);
      b.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
      b.dstAccessMask = 0;
      b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
      b.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
      vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, NULL, 0, NULL, 1, &b);
      OK(vkEndCommandBuffer(cb));
      VkPipelineStageFlags at = VK_PIPELINE_STAGE_TRANSFER_BIT;
      VkSubmitInfo si = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .waitSemaphoreCount = 1, .pWaitSemaphores = &acq, .pWaitDstStageMask = &at,
                         .commandBufferCount = 1, .pCommandBuffers = &cb, .signalSemaphoreCount = 1, .pSignalSemaphores = &done};
      OK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
      fence = -1;
      OK(vkQueueSignalReleaseImageANDROID(queue, 1, &done, img, &fence));
      struct pollfd pf = {.fd = fence, .events = POLLIN};
      int signaled = fence < 0 ? -1 : poll(&pf, 1, 2000);
      OK(vkQueueWaitIdle(queue));

      size_t len = (size_t)d.stride * h * fmts[f].bpp;
      int k = 0; /* the first file with a size holds the pixels */
      while (k < handle->numFds - 1 && lseek(handle->data[k], 0, SEEK_END) <= 0) k++;
      const uint8_t *px = mmap(NULL, len, PROT_READ, MAP_SHARED, handle->data[k], 0);
      if (px == MAP_FAILED) { printf("FAIL cannot map the buffer\n"); return 1; }
      const uint64_t want = f == 0 ? (i & 1 ? 0xFFFF00FF : 0xFF0000FF) : f == 1 ? (i & 1 ? 0xFFF003FF : 0xC00003FF)
                                   : (i & 1 ? 0x3C003C0000003C00 : 0x3C00000000003C00);
      unsigned wrong = 0;
      for (uint32_t y = 0; y < h; y++)
         for (uint32_t x = 0; x < w; x++)
            wrong += memcmp(px + ((size_t)y * d.stride + x) * fmts[f].bpp, &want, fmts[f].bpp) != 0;
      munmap((void *)px, len);
      printf("swapchain buffer %d: format %d, stride %u, usage 0x%llx, fence %s, %u wrong of %u\n", i, fmts[f].vk, d.stride,
             (unsigned long long)d.usage, signaled == 1 ? "signaled" : signaled < 0 ? "none" : "TIMEOUT", wrong, w * h);
      failed |= wrong || signaled == 0;
      vkDestroySemaphore(dev, acq, NULL);
      vkDestroySemaphore(dev, done, NULL);
      vkDestroyImage(dev, img, NULL);
      AHardwareBuffer_release(ahb);
   }
   if (fence >= 0) close(fence);
   return failed;
}

int main(int argc, char **argv)
{
   void *so = argc > 1 ? dlopen(argv[1], RTLD_NOW | RTLD_LOCAL) : NULL;
   if (!so) { printf("FAIL dlopen: %s\n", argc > 1 ? dlerror() : "no path given"); return 1; }
   struct hw_module_t *mod = dlsym(so, HAL_MODULE_INFO_SYM_AS_STR);
   if (!mod) { printf("FAIL no HMI symbol\n"); return 1; }
   hwvulkan_device_t *hal = NULL;
   if (mod->methods->open(mod, HWVULKAN_DEVICE_0, (struct hw_device_t **)&hal) || !hal) { printf("FAIL HAL open\n"); return 1; }
   PFN_vkGetInstanceProcAddr gipa = hal->GetInstanceProcAddr;

   VkApplicationInfo app = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
   VkInstanceCreateInfo ici = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   VkInstance inst;
   OK(hal->CreateInstance(&ici, NULL, &inst));
   FN(vkEnumeratePhysicalDevices) FN(vkGetPhysicalDeviceProperties) FN(vkEnumerateDeviceExtensionProperties)
   FN(vkGetPhysicalDeviceMemoryProperties) FN(vkCreateDevice) FN(vkGetDeviceQueue) FN(vkCreateBuffer) FN(vkCreateImage)
   FN(vkGetBufferMemoryRequirements) FN(vkGetImageMemoryRequirements) FN(vkAllocateMemory) FN(vkBindBufferMemory)
   FN(vkBindImageMemory) FN(vkMapMemory) FN(vkCreateCommandPool) FN(vkAllocateCommandBuffers) FN(vkBeginCommandBuffer)
   FN(vkEndCommandBuffer) FN(vkCmdFillBuffer) FN(vkCmdPipelineBarrier) FN(vkCmdClearColorImage)
   FN(vkCmdCopyImageToBuffer) FN(vkQueueSubmit) FN(vkQueueWaitIdle)

   uint32_t n = 1;
   VkPhysicalDevice pd;
   VkResult r = vkEnumeratePhysicalDevices(inst, &n, &pd);
   if ((r != VK_SUCCESS && r != VK_INCOMPLETE) || !n) { printf("FAIL no device (%d)\n", r); return 1; }
   VkPhysicalDeviceProperties p;
   vkGetPhysicalDeviceProperties(pd, &p);
   uint32_t ext = 0;
   OK(vkEnumerateDeviceExtensionProperties(pd, NULL, &ext, NULL));
   VkExtensionProperties *e = calloc(ext, sizeof(*e));
   OK(vkEnumerateDeviceExtensionProperties(pd, NULL, &ext, e));
   printf("%s, Vulkan %u.%u.%u, %u extensions\n", p.deviceName, VK_API_VERSION_MAJOR(p.apiVersion),
          VK_API_VERSION_MINOR(p.apiVersion), VK_API_VERSION_PATCH(p.apiVersion), ext);
   const char *want[] = {"VK_ANDROID_native_buffer", "VK_ANDROID_external_memory_android_hardware_buffer",
                         "VK_EXT_external_memory_dma_buf", "VK_EXT_image_drm_format_modifier"};
   for (int i = 0; i < 4; i++) {
      int have = 0;
      for (uint32_t j = 0; j < ext; j++) have |= !strcmp(e[j].extensionName, want[i]);
      printf("  %-52s %s\n", want[i], have ? "yes" : "no");
   }

   float prio = 1;
   VkDeviceQueueCreateInfo q = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &prio};
   const char *on[] = {"VK_ANDROID_native_buffer", "VK_KHR_external_semaphore_fd", "VK_KHR_external_fence_fd"};
   VkDeviceCreateInfo dci = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &q,
                             .enabledExtensionCount = 3, .ppEnabledExtensionNames = on};
   VkDevice dev;
   OK(vkCreateDevice(pd, &dci, NULL, &dev));
   VkQueue queue;
   vkGetDeviceQueue(dev, 0, 0, &queue);

   VkBufferCreateInfo bci = {VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 2 * N * N * 4,
                             .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT};
   VkImageCreateInfo imci = {VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D,
                             .format = VK_FORMAT_R8G8B8A8_UNORM, .extent = {N, N, 1}, .mipLevels = 1, .arrayLayers = 1,
                             .samples = 1, .usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
   VkBuffer buf;
   VkImage img;
   OK(vkCreateBuffer(dev, &bci, NULL, &buf));
   OK(vkCreateImage(dev, &imci, NULL, &img));
   VkPhysicalDeviceMemoryProperties mp;
   vkGetPhysicalDeviceMemoryProperties(pd, &mp);
   VkMemoryRequirements br, ir;
   vkGetBufferMemoryRequirements(dev, buf, &br);
   vkGetImageMemoryRequirements(dev, img, &ir);
   VkDeviceMemory bm, im;
   VkMemoryPropertyFlags host = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
   uint32_t bt = 0, it = 0;
   while (bt < mp.memoryTypeCount && (!(br.memoryTypeBits >> bt & 1) || (mp.memoryTypes[bt].propertyFlags & host) != host)) bt++;
   while (it < mp.memoryTypeCount && !(ir.memoryTypeBits >> it & 1)) it++;
   VkMemoryAllocateInfo ba = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = br.size, .memoryTypeIndex = bt};
   VkMemoryAllocateInfo ia = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = ir.size, .memoryTypeIndex = it};
   OK(vkAllocateMemory(dev, &ba, NULL, &bm));
   OK(vkAllocateMemory(dev, &ia, NULL, &im));
   OK(vkBindBufferMemory(dev, buf, bm, 0));
   OK(vkBindImageMemory(dev, img, im, 0));
   uint32_t *map;
   OK(vkMapMemory(dev, bm, 0, VK_WHOLE_SIZE, 0, (void **)&map));
   memset(map, 0, 2 * N * N * 4);

   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
                                  .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
   VkCommandPool pool;
   OK(vkCreateCommandPool(dev, &pci, NULL, &pool));
   VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
   VkCommandBuffer cb;
   OK(vkAllocateCommandBuffers(dev, &cai, &cb));
   VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   OK(vkBeginCommandBuffer(cb, &bi));
   VkImageSubresourceRange all = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
   VkImageMemoryBarrier b1 = {VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                              .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = img, .subresourceRange = all};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &b1);
   vkCmdFillBuffer(cb, buf, 0, N * N * 4, 0xC0DE1234);
   VkClearColorValue c = {.float32 = {1.0f, 0.0f, 1.0f, 1.0f}};
   vkCmdClearColorImage(cb, img, VK_IMAGE_LAYOUT_GENERAL, &c, 1, &all);
   VkImageMemoryBarrier b2 = {VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                              .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT, .oldLayout = VK_IMAGE_LAYOUT_GENERAL,
                              .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = img, .subresourceRange = all};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &b2);
   VkBufferImageCopy copy = {.bufferOffset = N * N * 4, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {N, N, 1}};
   vkCmdCopyImageToBuffer(cb, img, VK_IMAGE_LAYOUT_GENERAL, buf, 1, &copy);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0, NULL);
   OK(vkEndCommandBuffer(cb));
   VkSubmitInfo si = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
   OK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
   OK(vkQueueWaitIdle(queue));

   unsigned fill = 0, clear = 0;
   for (unsigned i = 0; i < N * N; i++) {
      fill += map[i] != 0xC0DE1234;
      clear += map[N * N + i] != 0xFFFF00FF;
   }
   printf("buffer fill: %u wrong, image clear: %u wrong, of %u\n", fill, clear, N * N);
   int bad = fill || clear || swapchain(gipa, inst, pd, dev, queue, cb);
   printf(bad ? "FAIL\n" : "PASS\n");
   return bad;
}

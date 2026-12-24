/* Loads a bionic Vulkan driver the way Android does (HMI -> hwvulkan), prints what it is, and checks that the
 * GPU really writes: a buffer fill, and an image clear that is copied back. Exit 0 = all right.
 * Build: scripts/driver/droiddeck.sh haltest    Usage: hal_test /path/to/libvulkan_panfrost.so */
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>
#include <hardware/hwvulkan.h>

#define OK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { printf("FAIL %s = %d\n", #x, r_); return 1; } } while (0)
#define FN(n) PFN_##n n = (PFN_##n)gipa(inst, #n); if (!n) { printf("FAIL no %s\n", #n); return 1; }
#define N 256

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
   VkDeviceCreateInfo dci = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &q};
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

   VkCommandPoolCreateInfo pci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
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
   printf(fill || clear ? "FAIL\n" : "PASS\n");
   return fill || clear;
}

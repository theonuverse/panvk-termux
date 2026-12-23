/*
 * Vulkan in an X11 window: every pixel that the X server shows is compared
 * with the pattern that was drawn.
 *
 *   x11_test [-v] [-n frames] [-p] [filter ...]
 *
 * For each size, format and present mode it draws a different pattern per
 * frame, presents it, reads the window back with GetImage and compares. A
 * frame that never shows up completely within a second is wrong. -p measures
 * frames per second instead (nothing is compared). It needs a DISPLAY: kwin.sh
 * starts a KWin without a screen, with its Xwayland; Termux:X11 is another one.
 */
#define VK_USE_PLATFORM_XCB_KHR
#include <xcb/xcb.h>
#include "vkt.h"

#define CELL 7                                  /* pixels: no multiple of a cache line or tile */
#define MAX_IMAGES 8
#define MIN(a, b) ((a) < (b) ? (a) : (b))

static xcb_connection_t *conn;
static xcb_screen_t *screen;
static VkSurfaceKHR surface;
static xcb_window_t window;
static VkSwapchainKHR swapchain;
static VkImage images[MAX_IMAGES];
static VkImageView views[MAX_IMAGES];
static VkSemaphore acquired[MAX_IMAGES + 1], rendered[MAX_IMAGES];
static VkFence fences[MAX_IMAGES + 1];
static VkCommandBuffer cmds[MAX_IMAGES + 1];
static uint32_t image_n;
static int verbose;

/* The color of a cell in 8 bit per channel, without alpha */
static uint32_t cell_color(uint32_t seed, uint32_t x, uint32_t y)
{
   return hash(seed * 7919 + y * 4099 + x) & 0xffffff;
}

static void window_new(uint32_t w, uint32_t h)
{
   window = xcb_generate_id(conn);
   xcb_create_window(conn, XCB_COPY_FROM_PARENT, window, screen->root, 0, 0, w, h, 0, XCB_WINDOW_CLASS_INPUT_OUTPUT, screen->root_visual,
                     XCB_CW_BACK_PIXEL | XCB_CW_OVERRIDE_REDIRECT, (uint32_t[]){0x123456, 1});
   xcb_map_window(conn, window);
   free(xcb_get_input_focus_reply(conn, xcb_get_input_focus(conn), NULL));
   CHECK(vkCreateXcbSurfaceKHR(inst, &(VkXcbSurfaceCreateInfoKHR){.sType = VK_STRUCTURE_TYPE_XCB_SURFACE_CREATE_INFO_KHR, .connection = conn, .window = window}, NULL, &surface));
}

static void swapchain_free(VkSwapchainKHR s)
{
   vkDeviceWaitIdle(dev);
   for (uint32_t i = 0; i < image_n; i++)
      vkDestroyImageView(dev, views[i], NULL);
   vkDestroySwapchainKHR(dev, s, NULL);
}

static void swapchain_new(uint32_t w, uint32_t h, VkSurfaceFormatKHR f, VkPresentModeKHR mode)
{
   VkSurfaceCapabilitiesKHR caps;
   CHECK(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(pdev, surface, &caps));
   VkSwapchainKHR old = swapchain;
   CHECK(vkCreateSwapchainKHR(dev, &(VkSwapchainCreateInfoKHR){.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surface,
      .minImageCount = caps.minImageCount, .imageFormat = f.format, .imageColorSpace = f.colorSpace, .imageExtent = {w, h}, .imageArrayLayers = 1,
      .imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, .preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, .compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
      .presentMode = mode, .clipped = 1, .oldSwapchain = old}, NULL, &swapchain));
   if (old)
      swapchain_free(old);
   image_n = MAX_IMAGES;
   CHECK(vkGetSwapchainImagesKHR(dev, swapchain, &image_n, images));
   for (uint32_t i = 0; i < image_n; i++)
      CHECK(vkCreateImageView(dev, &(VkImageViewCreateInfo){.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = images[i], .viewType = VK_IMAGE_VIEW_TYPE_2D,
         .format = f.format, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}}, NULL, &views[i]));
}

static void image_barrier(VkCommandBuffer c, VkImage i, VkImageLayout from, VkImageLayout to)
{
   vkCmdPipelineBarrier2(c, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &(VkImageMemoryBarrier2){
      .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT,
      .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT | VK_ACCESS_2_MEMORY_READ_BIT, .oldLayout = from, .newLayout = to,
      .image = i, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}}});
}

/* Draw the pattern of a seed and present it. */
static VkResult frame(uint32_t n, uint32_t seed, uint32_t w, uint32_t h, uint32_t cell)
{
   const uint32_t s = n % (image_n + 1);
   uint32_t i;
   CHECK(vkWaitForFences(dev, 1, &fences[s], 1, 10000000000ull));
   VkResult r = vkAcquireNextImageKHR(dev, swapchain, 5000000000ull, acquired[s], 0, &i);
   if (r != VK_SUBOPTIMAL_KHR && r != VK_ERROR_OUT_OF_DATE_KHR)
      CHECK(r);
   if (r == VK_ERROR_OUT_OF_DATE_KHR)
      return r;
   CHECK(vkResetFences(dev, 1, &fences[s]));
   VkCommandBuffer c = cmds[s];
   CHECK(vkBeginCommandBuffer(c, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
   image_barrier(c, images[i], VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
   vkCmdBeginRendering(c, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {w, h}}, .layerCount = 1, .colorAttachmentCount = 1,
      .pColorAttachments = &(VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = views[i], .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
         .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE, .clearValue.color.float32 = {0, 0, 0, 1}}});
   for (uint32_t y = 0; y * cell < h; y++) {
      for (uint32_t x = 0; x * cell < w; x++) {
         uint32_t v = cell_color(seed, x, y), rx = x * cell, ry = y * cell;
         VkClearAttachment a = {.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT, .clearValue.color.float32 = {(v >> 16 & 255) / 255.f, (v >> 8 & 255) / 255.f, (v & 255) / 255.f, 1}};
         VkClearRect q = {{{rx, ry}, {w - rx < cell ? w - rx : cell, h - ry < cell ? h - ry : cell}}, 0, 1};
         vkCmdClearAttachments(c, 1, &a, 1, &q);
      }
   }
   vkCmdEndRendering(c);
   image_barrier(c, images[i], VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR);
   CHECK(vkEndCommandBuffer(c));
   CHECK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .waitSemaphoreCount = 1, .pWaitSemaphores = &acquired[s],
      .pWaitDstStageMask = (VkPipelineStageFlags[]){VK_PIPELINE_STAGE_ALL_COMMANDS_BIT}, .commandBufferCount = 1, .pCommandBuffers = &c,
      .signalSemaphoreCount = 1, .pSignalSemaphores = &rendered[i]}, fences[s]));
   r = vkQueuePresentKHR(queue, &(VkPresentInfoKHR){.sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .waitSemaphoreCount = 1, .pWaitSemaphores = &rendered[i],
      .swapchainCount = 1, .pSwapchains = &swapchain, .pImageIndices = &i});
   if (r != VK_SUBOPTIMAL_KHR && r != VK_ERROR_OUT_OF_DATE_KHR)
      CHECK(r);
   return r;
}

/* Wrong pixels in the window; the first one goes to *at, its color to *is */
static uint32_t compare(uint32_t seed, uint32_t w, uint32_t h, uint32_t *at, uint32_t *is)
{
   xcb_get_image_reply_t *g = xcb_get_image_reply(conn, xcb_get_image(conn, XCB_IMAGE_FORMAT_Z_PIXMAP, window, 0, 0, w, h, ~0u), NULL);
   uint32_t bad = 0;
   if (!g) {
      printf("ERROR %s: GetImage failed\n", vkt_name);
      _exit(2);
   }
   const uint32_t *p = (const uint32_t *)xcb_get_image_data(g);
   for (uint32_t y = 0; y < h; y++)
      for (uint32_t x = 0; x < w; x++)
         if ((p[y * w + x] & 0xffffff) != cell_color(seed, x / CELL, y / CELL) && !bad++) {
            *at = y << 16 | x;
            *is = p[y * w + x] & 0xffffff;
         }
   free(g);
   return bad;
}

static int wanted(int argc, char **argv, int from)
{
   int ok = from == argc;
   for (int i = from; i < argc; i++)
      ok |= strstr(vkt_name, argv[i]) != NULL;
   return ok;
}

int main(int argc, char **argv)
{
   static const struct { uint32_t w, h; } sizes[] = {{1, 1}, {3, 5}, {64, 64}, {333, 217}, {801, 603}, {1280, 720}};
   static const struct { VkPresentModeKHR mode; const char *name; } modes[] = {
      {VK_PRESENT_MODE_FIFO_KHR, "fifo"}, {VK_PRESENT_MODE_MAILBOX_KHR, "mailbox"}, {VK_PRESENT_MODE_IMMEDIATE_KHR, "immediate"}};
   int opt, frames = 12, speed = 0, right = 0, wrong = 0;
   while ((opt = getopt(argc, argv, "vn:p")) != -1) {
      if (opt == 'v') verbose = 1;
      else if (opt == 'n') frames = atoi(optarg);
      else if (opt == 'p') speed = 1;
      else return 2;
   }

   setvbuf(stdout, NULL, _IOLBF, 0);
   conn = xcb_connect(NULL, NULL);
   if (xcb_connection_has_error(conn)) {
      printf("ERROR no X server\n");
      return 2;
   }
   screen = xcb_setup_roots_iterator(xcb_get_setup(conn)).data;
   vkt_inst_ext[vkt_inst_n++] = VK_KHR_SURFACE_EXTENSION_NAME;
   vkt_inst_ext[vkt_inst_n++] = VK_KHR_XCB_SURFACE_EXTENSION_NAME;
   vkt_init(NULL, (const char *[]){VK_KHR_SWAPCHAIN_EXTENSION_NAME}, 1);
   VkCommandPool p;
   CHECK(vkCreateCommandPool(dev, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT}, NULL, &p));
   CHECK(vkAllocateCommandBuffers(dev, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = p, .commandBufferCount = ARRAY(cmds)}, cmds));
   for (unsigned i = 0; i < ARRAY(fences); i++) {
      CHECK(vkCreateFence(dev, &(VkFenceCreateInfo){.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, .flags = VK_FENCE_CREATE_SIGNALED_BIT}, NULL, &fences[i]));
      CHECK(vkCreateSemaphore(dev, &(VkSemaphoreCreateInfo){.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO}, NULL, &acquired[i]));
      if (i < MAX_IMAGES)
         CHECK(vkCreateSemaphore(dev, &(VkSemaphoreCreateInfo){.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO}, NULL, &rendered[i]));
   }

   if (!vkGetPhysicalDeviceXcbPresentationSupportKHR(pdev, 0, conn, screen->root_visual)) {
      printf("ERROR no presentation support on this X server\n");
      return 2;
   }

   uint32_t n = 0;
   for (unsigned si = speed ? ARRAY(sizes) - 2 : 0; si < ARRAY(sizes); si++) {
      const uint32_t w = sizes[si].w, h = sizes[si].h;
      window_new(w, h);
      VkBool32 ok = 0;
      CHECK(vkGetPhysicalDeviceSurfaceSupportKHR(pdev, 0, surface, &ok));
      VkSurfaceFormatKHR formats[32];
      uint32_t format_n = ARRAY(formats);
      CHECK(vkGetPhysicalDeviceSurfaceFormatsKHR(pdev, surface, &format_n, formats));
      if (!ok || !format_n) {
         printf("ERROR the surface is not supported\n");
         return 2;
      }
      VkSurfaceFormatKHR unorm = {0};
      for (uint32_t fi = 0; fi < format_n; fi++) {
         /* The others convert the colors. */
         if (formats[fi].format != VK_FORMAT_B8G8R8A8_UNORM && formats[fi].format != VK_FORMAT_R8G8B8A8_UNORM)
            continue;
         unorm = formats[fi];
         for (unsigned m = 0; m < ARRAY(modes); m++) {
            snprintf(vkt_name, sizeof(vkt_name), "%ux%u format %d %s", w, h, formats[fi].format, modes[m].name);
            if (!wanted(argc, argv, optind))
               continue;
            swapchain_new(w, h, formats[fi], modes[m].mode);
            if (speed) {
               double t = now(), e;
               int k = 0;
               for (; (e = now()) - t < 3; k++)
                  frame(n++, k, w, h, 160);
               vkQueueWaitIdle(queue);
               printf("%s: %.0f frames/s\n", vkt_name, k / (e - t));
               continue;
            }
            uint32_t bad = 0, at = 0, is = 0, tries = 0;
            for (int k = 0; k < frames && !bad; k++) {
               const uint32_t seed = hash(n);
               VkResult r = frame(n++, seed, w, h, CELL);
               if (r == VK_ERROR_OUT_OF_DATE_KHR) {
                  bad = ~0u;
                  break;
               }
               double t = now();
               while ((bad = compare(seed, w, h, &at, &is)) && now() - t < 1) {
                  tries++;
                  usleep(2000);
               }
               if (bad)
                  printf("WRONG %s frame %d: %u pixels, first %u,%u is %06x, not %06x\n", vkt_name, k, bad, at & 0xffff, at >> 16, is,
                         cell_color(seed, (at & 0xffff) / CELL, (at >> 16) / CELL));
            }
            if (bad) wrong++; else right++;
            if (verbose)
               printf("%s %s, %.1f looks per frame\n", bad ? "wrong" : "right", vkt_name, 1 + (double)tries / frames);
         }
      }

      /* A window that changes its size while its swapchain lives */
      snprintf(vkt_name, sizeof(vkt_name), "%ux%u resize", w, h);
      if (!speed && w > 64 && wanted(argc, argv, optind)) {
         uint32_t bad = 0, at = 0, is = 0;
         for (int k = 0; k < frames && !bad; k++) {
            /* GetImage reads no pixel outside the screen */
            const uint32_t nw = MIN(w / 2 + hash(k) % w, screen->width_in_pixels), nh = MIN(h / 2 + hash(k + 99) % h, screen->height_in_pixels), seed = hash(n);
            xcb_configure_window(conn, window, XCB_CONFIG_WINDOW_WIDTH | XCB_CONFIG_WINDOW_HEIGHT, (uint32_t[]){nw, nh});
            if (swapchain)
               frame(n++, 1, w, h, CELL);          /* the old size: may only be reported */
            free(xcb_get_input_focus_reply(conn, xcb_get_input_focus(conn), NULL));
            VkSurfaceCapabilitiesKHR caps;
            CHECK(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(pdev, surface, &caps));
            if (caps.currentExtent.width != nw || caps.currentExtent.height != nh) {
               printf("WRONG %s: extent %ux%u instead of %ux%u\n", vkt_name, caps.currentExtent.width, caps.currentExtent.height, nw, nh);
               bad = 1;
               break;
            }
            swapchain_new(nw, nh, unorm, VK_PRESENT_MODE_FIFO_KHR);
            VkResult r = frame(n++, seed, nw, nh, CELL);
            if (verbose)
               printf("%s step %d: %ux%u, present = %d\n", vkt_name, k, nw, nh, r);
            double t = now();
            while ((bad = compare(seed, nw, nh, &at, &is)) && now() - t < 1)
               usleep(2000);
            if (bad)
               printf("WRONG %s step %d: %ux%u, %u pixels, first %u,%u is %06x\n", vkt_name, k, nw, nh, bad, at & 0xffff, at >> 16, is);
         }
         if (bad) wrong++; else right++;
      }

      if (swapchain)
         swapchain_free(swapchain);
      swapchain = VK_NULL_HANDLE;
      image_n = 0;
      vkDestroySurfaceKHR(inst, surface, NULL);
      xcb_destroy_window(conn, window);
   }
   if (!speed)
      printf("x11_test: %d right, %d wrong\n", right, wrong);
   return wrong != 0;
}

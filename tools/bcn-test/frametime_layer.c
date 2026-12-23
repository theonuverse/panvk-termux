/*
 * A Vulkan layer that writes when each vkQueuePresentKHR is called, for FPS,
 * 1 % low and p99 of real games in the guest (one instance and device at a
 * time, as games have).
 *
 * Build: cc -O2 -shared -fPIC -o libframetime.so frametime_layer.c
 * Use:   VK_ADD_LAYER_PATH=<dir with frametime_layer.json>
 *        VK_INSTANCE_LAYERS=VK_LAYER_PAVE_frametime FRAMETIME_LOG=<file> <game>
 * The file gets one line per frame: seconds since the first one.
 *
 * BCN_USAGE_LOG=<file> also says which share of the BC images a game uses: once
 * a second the seconds, and in MiB of blocks (and images) those alive, those in
 * a descriptor set bound in this frame, and those of the last 10 s. Only for
 * games that bind sets of their own per draw, not for bindless ones, and not
 * with descriptor update templates or push descriptors (counted, the last
 * column).
 */
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <vulkan/vk_layer.h>
#include <vulkan/vulkan.h>

#define EXPORT __attribute__((visibility("default")))

static PFN_vkGetInstanceProcAddr next_gipa;
static PFN_vkGetDeviceProcAddr next_gdpa;
static PFN_vkQueuePresentKHR next_present;
static VkInstance instance;
static FILE *out;
static double t0;

/* ---- BCN_USAGE_LOG */
#define MAX_KEYS (1 << 20)

/* A map from handles, or a set and a place in it, to a number (0: none). */
struct map {
   uint64_t key[MAX_KEYS];
   uint32_t value[MAX_KEYS];
};

static uint32_t *
map_at(struct map *m, uint64_t key)
{
   uint64_t h = key * 0x9e3779b97f4a7c15ull >> 44;

   while (m->key[h] && m->key[h] != key)
      h = (h + 1) % MAX_KEYS;
   m->key[h] = key;
   return &m->value[h];
}

struct bc_image {
   double mib, last;
   uint32_t frame;
   int alive;
};

struct set {
   uint32_t images[64]; /* by binding and element, folded */
   uint32_t count;
};

static struct map images, views, sets;
static struct bc_image bc[65536];
static struct set *set_list[262144];
static uint32_t bc_count = 1, set_count = 1, frame = 1, not_seen;
static double now;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static PFN_vkCreateImage next_create_image;
static PFN_vkDestroyImage next_destroy_image;
static PFN_vkCreateImageView next_create_view;
static PFN_vkUpdateDescriptorSets next_update;
static PFN_vkUpdateDescriptorSetWithTemplate next_update_template;
static PFN_vkCmdBindDescriptorSets next_bind;

static VKAPI_ATTR VkResult VKAPI_CALL
create_image(VkDevice dev, const VkImageCreateInfo *info, const VkAllocationCallbacks *alloc, VkImage *img)
{
   const VkResult r = next_create_image(dev, info, alloc, img);
   const VkFormat f = info->format;

   if (r != VK_SUCCESS)
      return r;
   pthread_mutex_lock(&lock);
   *map_at(&images, (uint64_t)*img) = 0;
   if (f >= VK_FORMAT_BC1_RGB_UNORM_BLOCK && f <= VK_FORMAT_BC7_SRGB_BLOCK && bc_count < 65536) {
      const int small = f <= VK_FORMAT_BC1_RGBA_SRGB_BLOCK || f == VK_FORMAT_BC4_UNORM_BLOCK ||
                        f == VK_FORMAT_BC4_SNORM_BLOCK;
      double bytes = 0;

      for (uint32_t l = 0; l < info->mipLevels; l++) {
         const uint32_t w = info->extent.width >> l ?: 1, h = info->extent.height >> l ?: 1;
         bytes += (double)((w + 3) / 4) * ((h + 3) / 4) * (small ? 8 : 16);
      }
      bc[bc_count] = (struct bc_image){.mib = bytes * info->arrayLayers / 1048576, .last = -1e9, .alive = 1};
      *map_at(&images, (uint64_t)*img) = bc_count++;
   }
   pthread_mutex_unlock(&lock);
   return r;
}

static VKAPI_ATTR void VKAPI_CALL
destroy_image(VkDevice dev, VkImage img, const VkAllocationCallbacks *alloc)
{
   if (img) {
      pthread_mutex_lock(&lock);
      bc[*map_at(&images, (uint64_t)img)].alive = 0;
      pthread_mutex_unlock(&lock);
   }
   next_destroy_image(dev, img, alloc);
}

static VKAPI_ATTR VkResult VKAPI_CALL
create_view(VkDevice dev, const VkImageViewCreateInfo *info, const VkAllocationCallbacks *alloc, VkImageView *view)
{
   const VkResult r = next_create_view(dev, info, alloc, view);

   if (r == VK_SUCCESS) {
      pthread_mutex_lock(&lock);
      *map_at(&views, (uint64_t)*view) = *map_at(&images, (uint64_t)info->image);
      pthread_mutex_unlock(&lock);
   }
   return r;
}

static VKAPI_ATTR void VKAPI_CALL
update(VkDevice dev, uint32_t n, const VkWriteDescriptorSet *w, uint32_t cn, const VkCopyDescriptorSet *c)
{
   pthread_mutex_lock(&lock);
   not_seen += cn;
   for (uint32_t i = 0; i < n; i++) {
      if (w[i].descriptorType != VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER &&
          w[i].descriptorType != VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE)
         continue;

      uint32_t *id = map_at(&sets, (uint64_t)w[i].dstSet);
      if (!*id && set_count < 262144) {
         set_list[set_count] = calloc(1, sizeof(struct set));
         *id = set_count++;
      }
      struct set *s = set_list[*id];
      for (uint32_t k = 0; s && k < w[i].descriptorCount; k++) {
         const uint32_t at = w[i].dstBinding + w[i].dstArrayElement + k;

         not_seen += at >= 64;
         if (at < 64) {
            s->images[at] = w[i].pImageInfo[k].imageView ? *map_at(&views, (uint64_t)w[i].pImageInfo[k].imageView) : 0;
            s->count = at >= s->count ? at + 1 : s->count;
         }
      }
   }
   pthread_mutex_unlock(&lock);
   next_update(dev, n, w, cn, c);
}

static VKAPI_ATTR void VKAPI_CALL
update_template(VkDevice dev, VkDescriptorSet set, VkDescriptorUpdateTemplate t, const void *data)
{
   not_seen++;
   next_update_template(dev, set, t, data);
}

static VKAPI_ATTR void VKAPI_CALL
bind(VkCommandBuffer cmd, VkPipelineBindPoint point, VkPipelineLayout layout, uint32_t first, uint32_t n,
     const VkDescriptorSet *s, uint32_t dn, const uint32_t *d)
{
   pthread_mutex_lock(&lock);
   for (uint32_t i = 0; i < n; i++) {
      const struct set *set = s[i] ? set_list[*map_at(&sets, (uint64_t)s[i])] : NULL;

      for (uint32_t k = 0; set && k < set->count; k++) {
         bc[set->images[k]].frame = frame;
         bc[set->images[k]].last = now;
      }
   }
   pthread_mutex_unlock(&lock);
   next_bind(cmd, point, layout, first, n, s, dn, d);
}

static void
log_usage(double t)
{
   static FILE *f;
   static double last;

   pthread_mutex_lock(&lock);
   now = t;
   if (!f)
      f = fopen(getenv("BCN_USAGE_LOG"), "w");
   if (f && t - last >= 1) {
      double mib[3] = {0};
      uint32_t n[3] = {0};

      last = t;
      for (uint32_t i = 1; i < bc_count; i++) {
         const int in[3] = {bc[i].alive, bc[i].alive && bc[i].frame == frame, bc[i].alive && t - bc[i].last < 10};

         for (int k = 0; k < 3; k++) {
            mib[k] += in[k] * bc[i].mib;
            n[k] += in[k];
         }
      }
      fprintf(f, "%.1f alive %.1f (%u) frame %.1f (%u) 10s %.1f (%u) not seen %u\n", t, mib[0], n[0], mib[1], n[1],
              mib[2], n[2], not_seen);
      fflush(f);
   }
   frame++;
   pthread_mutex_unlock(&lock);
}

static PFN_vkVoidFunction
usage_proc(VkDevice dev, const char *name)
{
#define HOOK(fn, next, ours)                                                   \
   if (!strcmp(name, fn)) {                                                    \
      next = (void *)next_gdpa(dev, fn);                                       \
      return next ? (PFN_vkVoidFunction)ours : NULL;                           \
   }
   HOOK("vkCreateImage", next_create_image, create_image)
   HOOK("vkDestroyImage", next_destroy_image, destroy_image)
   HOOK("vkCreateImageView", next_create_view, create_view)
   HOOK("vkUpdateDescriptorSets", next_update, update)
   HOOK("vkUpdateDescriptorSetWithTemplate", next_update_template, update_template)
   HOOK("vkCmdBindDescriptorSets", next_bind, bind)
#undef HOOK
   return NULL;
}

/* ---- */
static VKAPI_ATTR VkResult VKAPI_CALL
present(VkQueue queue, const VkPresentInfoKHR *info)
{
   struct timespec ts;
   clock_gettime(CLOCK_MONOTONIC, &ts);
   const double t = ts.tv_sec + ts.tv_nsec / 1e9;
   if (getenv("BCN_USAGE_LOG"))
      log_usage(t - (t0 ? t0 : t));
   if (!out) {
      out = fopen(getenv("FRAMETIME_LOG") ?: "/tmp/frametime.log", "w");
      t0 = t;
   }
   if (out) {
      fprintf(out, "%.6f\n", t - t0);
      fflush(out);
   }
   return next_present(queue, info);
}

static VKAPI_ATTR VkResult VKAPI_CALL
create_instance(const VkInstanceCreateInfo *info, const VkAllocationCallbacks *alloc, VkInstance *inst)
{
   VkLayerInstanceCreateInfo *link = (void *)info->pNext;
   while (link && !(link->sType == VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO && link->function == VK_LAYER_LINK_INFO))
      link = (void *)link->pNext;
   if (!link)
      return VK_ERROR_INITIALIZATION_FAILED;
   next_gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
   link->u.pLayerInfo = link->u.pLayerInfo->pNext;
   VkResult r = ((PFN_vkCreateInstance)next_gipa(NULL, "vkCreateInstance"))(info, alloc, inst);
   if (r == VK_SUCCESS)
      instance = *inst;
   return r;
}

static VKAPI_ATTR VkResult VKAPI_CALL
create_device(VkPhysicalDevice pdev, const VkDeviceCreateInfo *info, const VkAllocationCallbacks *alloc, VkDevice *dev)
{
   VkLayerDeviceCreateInfo *link = (void *)info->pNext;
   while (link && !(link->sType == VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO && link->function == VK_LAYER_LINK_INFO))
      link = (void *)link->pNext;
   if (!link)
      return VK_ERROR_INITIALIZATION_FAILED;
   PFN_vkGetInstanceProcAddr gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
   next_gdpa = link->u.pLayerInfo->pfnNextGetDeviceProcAddr;
   link->u.pLayerInfo = link->u.pLayerInfo->pNext;
   VkResult r = ((PFN_vkCreateDevice)gipa(instance, "vkCreateDevice"))(pdev, info, alloc, dev);
   if (r == VK_SUCCESS)
      next_present = (PFN_vkQueuePresentKHR)next_gdpa(*dev, "vkQueuePresentKHR");
   return r;
}

static VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL
get_device_proc(VkDevice dev, const char *name)
{
   if (!strcmp(name, "vkGetDeviceProcAddr"))
      return (PFN_vkVoidFunction)get_device_proc;
   if (!strcmp(name, "vkQueuePresentKHR") && next_present)
      return (PFN_vkVoidFunction)present;
   if (getenv("BCN_USAGE_LOG")) {
      PFN_vkVoidFunction p = usage_proc(dev, name);

      if (p)
         return p;
   }
   return next_gdpa(dev, name);
}

static VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL
get_instance_proc(VkInstance inst, const char *name)
{
   if (!strcmp(name, "vkGetInstanceProcAddr"))
      return (PFN_vkVoidFunction)get_instance_proc;
   if (!strcmp(name, "vkCreateInstance"))
      return (PFN_vkVoidFunction)create_instance;
   if (!strcmp(name, "vkCreateDevice"))
      return (PFN_vkVoidFunction)create_device;
   if (!strcmp(name, "vkGetDeviceProcAddr"))
      return (PFN_vkVoidFunction)get_device_proc;
   if (!strcmp(name, "vkQueuePresentKHR"))
      return (PFN_vkVoidFunction)present;
   return next_gipa ? next_gipa(inst, name) : NULL;
}

EXPORT VKAPI_ATTR VkResult VKAPI_CALL
vkNegotiateLoaderLayerInterfaceVersion(VkNegotiateLayerInterface *v)
{
   v->loaderLayerInterfaceVersion = 2;
   v->pfnGetInstanceProcAddr = get_instance_proc;
   v->pfnGetDeviceProcAddr = get_device_proc;
   v->pfnGetPhysicalDeviceProcAddr = NULL;
   return VK_SUCCESS;
}

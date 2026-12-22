/*
 * A Vulkan layer that writes when each vkQueuePresentKHR is called, for FPS,
 * 1 % low and p99 of real games in the guest (one instance and device at a
 * time, as games have).
 *
 * Build: cc -O2 -shared -fPIC -o libframetime.so frametime_layer.c
 * Use:   VK_ADD_LAYER_PATH=<dir with frametime_layer.json>
 *        VK_INSTANCE_LAYERS=VK_LAYER_PAVE_frametime FRAMETIME_LOG=<file> <game>
 * The file gets one line per frame: seconds since the first one.
 */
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

static VKAPI_ATTR VkResult VKAPI_CALL
present(VkQueue queue, const VkPresentInfoKHR *info)
{
   struct timespec ts;
   clock_gettime(CLOCK_MONOTONIC, &ts);
   const double t = ts.tv_sec + ts.tv_nsec / 1e9;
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

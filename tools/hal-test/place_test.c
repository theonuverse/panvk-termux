/* VK_EXT_map_memory_placed: can memory be mapped below 4 GB, where 32-bit Windows programs need it (Wine, WoW64)?
 * For every memory type the CPU can see: map two buffers at given low addresses, let the CPU write one, the GPU copy it
 * and the CPU read the other, eight times, with flushes only where Vulkan asks for them. Then unmap with the address
 * kept, and map again elsewhere. The same with exported memory, which a second import reads. Last it compares the cost
 * with a device that has the feature off. Exit 0 = all right, 2 = the driver does not offer it.
 * Build: scripts/driver/droiddeck.sh haltest    Usage: place_test /path/to/libvulkan_panfrost.so */
#include <dlfcn.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <hardware/hwvulkan.h>

#define OK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { printf("FAIL line %d: %s = %d\n", __LINE__, #x, r_); exit(1); } } while (0)
#define FNS(X) X(vkEnumeratePhysicalDevices) X(vkGetPhysicalDeviceFeatures2) X(vkGetPhysicalDeviceProperties2) \
   X(vkGetPhysicalDeviceMemoryProperties) X(vkCreateDevice) X(vkDestroyDevice) X(vkGetDeviceQueue) X(vkCreateBuffer) X(vkDestroyBuffer) \
   X(vkGetBufferMemoryRequirements) X(vkAllocateMemory) X(vkFreeMemory) X(vkBindBufferMemory) X(vkMapMemory) X(vkUnmapMemory) \
   X(vkMapMemory2KHR) X(vkUnmapMemory2KHR) X(vkFlushMappedMemoryRanges) X(vkInvalidateMappedMemoryRanges) X(vkGetMemoryFdKHR) \
   X(vkCreateCommandPool) X(vkAllocateCommandBuffers) X(vkBeginCommandBuffer) X(vkEndCommandBuffer) X(vkCmdCopyBuffer) \
   X(vkCmdPipelineBarrier) X(vkQueueSubmit) X(vkQueueWaitIdle) X(vkEnumerateDeviceExtensionProperties)
#define DECL(n) static PFN_##n n;
FNS(DECL)

struct dev { VkDevice d; VkQueue q; VkCommandBuffer cb; };
struct mem { VkDeviceMemory m; VkBuffer b; uint32_t *p; void *at; };
static VkPhysicalDevice pd;
static VkPhysicalDeviceMemoryProperties mp;
static int bad;

static void check(int ok, const char *what) { if (!ok) { printf("  WRONG: %s\n", what); bad = 1; } }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

/* A free range below 4 GB that nothing else can take. */
static void *reserve(size_t size)
{
   for (uintptr_t a = 0x20000000; a + size < 0xf0000000; a += 0x1000000) {
      void *p = mmap((void *)a, size, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED_NOREPLACE, -1, 0);
      if (p == (void *)a) return p;
      if (p != MAP_FAILED) munmap(p, size);
   }
   printf("FAIL no room below 4 GB\n"); exit(1);
}

static struct dev device(int placed)
{
   float prio = 1;
   VkDeviceQueueCreateInfo q = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &prio};
   VkPhysicalDeviceMapMemoryPlacedFeaturesEXT f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAP_MEMORY_PLACED_FEATURES_EXT,
                                                   .memoryMapPlaced = 1, .memoryUnmapReserve = 1};
   const char *on[] = {"VK_KHR_external_memory_fd", "VK_KHR_map_memory2", "VK_EXT_map_memory_placed"};
   VkDeviceCreateInfo ci = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, placed ? &f : NULL, .queueCreateInfoCount = 1, .pQueueCreateInfos = &q,
                            .enabledExtensionCount = 2 + placed, .ppEnabledExtensionNames = on};
   struct dev d;
   OK(vkCreateDevice(pd, &ci, NULL, &d.d));
   vkGetDeviceQueue(d.d, 0, 0, &d.q);
   VkCommandPoolCreateInfo pi = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
   VkCommandPool pool;
   OK(vkCreateCommandPool(d.d, &pi, NULL, &pool));
   VkCommandBufferAllocateInfo ai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
   OK(vkAllocateCommandBuffers(d.d, &ai, &d.cb));
   return d;
}

static struct mem alloc(struct dev *d, uint32_t type, size_t size, int export, int import_fd)
{
   struct mem m = {0};
   VkExternalMemoryBufferCreateInfo eb = {VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_BUFFER_CREATE_INFO, .handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT};
   VkBufferCreateInfo bi = {VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, export || import_fd >= 0 ? &eb : NULL, .size = size,
                            .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
   OK(vkCreateBuffer(d->d, &bi, NULL, &m.b));
   VkMemoryRequirements r;
   vkGetBufferMemoryRequirements(d->d, m.b, &r);
   if (r.size > size) { printf("FAIL buffer of %zu needs %zu\n", size, (size_t)r.size); exit(1); }
   VkExportMemoryAllocateInfo ex = {VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO, .handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT};
   VkImportMemoryFdInfoKHR im = {VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR, .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT, .fd = import_fd};
   VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, export ? (void *)&ex : import_fd >= 0 ? (void *)&im : NULL,
                              .allocationSize = size, .memoryTypeIndex = type};
   OK(vkAllocateMemory(d->d, &ai, NULL, &m.m));
   OK(vkBindBufferMemory(d->d, m.b, m.m, 0));
   return m;
}

static void place(struct dev *d, struct mem *m, void *at)
{
   VkMemoryMapPlacedInfoEXT pi = {VK_STRUCTURE_TYPE_MEMORY_MAP_PLACED_INFO_EXT, .pPlacedAddress = at};
   VkMemoryMapInfoKHR mi = {VK_STRUCTURE_TYPE_MEMORY_MAP_INFO_KHR, &pi, VK_MEMORY_MAP_PLACED_BIT_EXT, m->m, 0, VK_WHOLE_SIZE};
   OK(vkMapMemory2KHR(d->d, &mi, (void **)&m->p));
   check(m->p == at, "mapped somewhere else than asked");
   m->at = at;
}

static void copy(struct dev *d, VkBuffer from, VkBuffer to, size_t size)
{
   VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
   OK(vkBeginCommandBuffer(d->cb, &bi));
   VkBufferCopy c = {0, 0, size};
   vkCmdCopyBuffer(d->cb, from, to, 1, &c);
   VkMemoryBarrier mb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
   vkCmdPipelineBarrier(d->cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &mb, 0, NULL, 0, NULL);
   OK(vkEndCommandBuffer(d->cb));
   VkSubmitInfo si = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &d->cb};
   OK(vkQueueSubmit(d->q, 1, &si, VK_NULL_HANDLE));
   OK(vkQueueWaitIdle(d->q));
}

static uint32_t value(uint32_t i, int round) { return i * 2654435761u + round * 0x01000193u; }

/* The CPU writes a, the GPU copies `from` (a, or another handle on its memory) to b, the CPU reads b. */
static void rounds(struct dev *d, struct mem *a, VkBuffer from, struct mem *b, size_t size, int coherent, const char *what)
{
   size_t wrong = 0, n = size / 4;
   for (int r = 1; r <= 8; r++) {
      for (size_t i = 0; i < n; i++) a->p[i] = value(i, r);
      VkMappedMemoryRange ra = {VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE, .memory = a->m, .size = VK_WHOLE_SIZE}, rb = ra;
      rb.memory = b->m;
      if (!coherent) OK(vkFlushMappedMemoryRanges(d->d, 1, &ra));
      copy(d, from, b->b, size);
      if (!coherent) OK(vkInvalidateMappedMemoryRanges(d->d, 1, &rb));
      for (size_t i = 0; i < n; i++) wrong += b->p[i] != value(i, r);
   }
   if (wrong) printf("  %zu wrong words of %zu\n", wrong, n * 8);
   check(!wrong, what);
}

static void test(struct dev *d, uint32_t type, size_t size, int export, uint32_t local_type)
{
   VkMemoryPropertyFlags fl = mp.memoryTypes[type].propertyFlags;
   int coherent = !!(fl & VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
   printf("memory type %u (%s%s), %zu KB%s\n", type, coherent ? "coherent" : "not coherent", fl & VK_MEMORY_PROPERTY_HOST_CACHED_BIT ? ", cached" : "",
          size >> 10, export ? ", exported" : "");
   void *x = reserve(size), *y = reserve(size), *z = reserve(size);
   struct mem a = alloc(d, type, size, export, -1), b = alloc(d, type, size, 0, -1), c = {0};
   place(d, &a, x);
   place(d, &b, y);
   if (export) {
      VkMemoryGetFdInfoKHR gi = {VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR, .memory = a.m, .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT};
      int fd = -1;
      OK(vkGetMemoryFdKHR(d->d, &gi, &fd));
      c = alloc(d, local_type, size, 0, fd);
   }
   rounds(d, &a, export ? c.b : a.b, &b, size, coherent, "the GPU's copy differs");

   VkMemoryUnmapInfoKHR ui = {VK_STRUCTURE_TYPE_MEMORY_UNMAP_INFO_KHR, .flags = VK_MEMORY_UNMAP_RESERVE_BIT_EXT, .memory = a.m};
   OK(vkUnmapMemory2KHR(d->d, &ui));
   void *t = mmap(x, size, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
   check(t == MAP_FAILED && errno == EEXIST, "the address is free after unmapping with RESERVE");
   place(d, &a, z);
   check(a.p[7] == value(7, 8) && a.p[size / 4 - 1] == value(size / 4 - 1, 8), "contents lost by mapping again");
   rounds(d, &a, export ? c.b : a.b, &b, size, coherent, "the GPU's copy differs after mapping again");
   OK(vkUnmapMemory2KHR(d->d, &ui));
   OK(vkMapMemory(d->d, a.m, 0, VK_WHOLE_SIZE, 0, (void **)&a.p));
   check(a.p[7] == value(7, 8), "contents lost by an ordinary mapping");
   vkUnmapMemory(d->d, a.m);
   copy(d, a.b, b.b, size); /* the memory lives without a mapping */
   struct mem *all[] = {&a, &b, &c};
   for (int i = 0; i < 3; i++) if (all[i]->m) { vkDestroyBuffer(d->d, all[i]->b, NULL); vkFreeMemory(d->d, all[i]->m, NULL); }
   munmap(x, size); munmap(y, size); munmap(z, size);
}

static void cost(uint32_t type, const char *name)
{
   static const struct { size_t size; int n; } s[] = {{64 << 10, 400}, {1 << 20, 200}, {32 << 20, 16}};
   printf("%s memory, feature off / on:\n", name);
   for (int k = 0; k < 3; k++) {
      double ms[2], wr[2], gpu[2];
      for (int on = 0; on < 2; on++) {
         struct dev d = device(on);
         double t = 0;
         for (int i = 0; i < s[k].n; i++) {
            double t0 = now();
            struct mem m = alloc(&d, type, s[k].size, 0, -1);
            OK(vkMapMemory(d.d, m.m, 0, VK_WHOLE_SIZE, 0, (void **)&m.p));
            m.p[0] = 1;
            vkUnmapMemory(d.d, m.m); vkDestroyBuffer(d.d, m.b, NULL); vkFreeMemory(d.d, m.m, NULL);
            t += now() - t0;
         }
         ms[on] = t / s[k].n;
         struct mem a = alloc(&d, type, s[k].size, 0, -1), b = alloc(&d, type, s[k].size, 0, -1);
         OK(vkMapMemory(d.d, a.m, 0, VK_WHOLE_SIZE, 0, (void **)&a.p));
         int reps = (256 << 20) / s[k].size > 64 ? 64 : (256 << 20) / s[k].size;
         memset(a.p, 1, s[k].size);
         double t0 = now();
         for (int i = 0; i < reps; i++) memset(a.p, i, s[k].size);
         wr[on] = s[k].size / 1e6 * reps / (now() - t0);
         copy(&d, a.b, b.b, s[k].size);
         t0 = now();
         for (int i = 0; i < reps; i++) copy(&d, a.b, b.b, s[k].size);
         gpu[on] = (now() - t0) / reps;
         vkDestroyBuffer(d.d, a.b, NULL); vkDestroyBuffer(d.d, b.b, NULL); vkFreeMemory(d.d, a.m, NULL); vkFreeMemory(d.d, b.m, NULL);
      }
      printf("  %6zu KB: allocate, map and free %.3f / %.3f ms, CPU writes %.1f / %.1f GB/s, GPU copy %.2f / %.2f ms\n", s[k].size >> 10,
             ms[0], ms[1], wr[0], wr[1], gpu[0], gpu[1]);
   }
}

int main(int argc, char **argv)
{
   setvbuf(stdout, NULL, _IOLBF, 0);
   void *so = argc > 1 ? dlopen(argv[1], RTLD_NOW | RTLD_LOCAL) : NULL;
   if (!so) { printf("FAIL dlopen: %s\n", argc > 1 ? dlerror() : "no path given"); return 1; }
   struct hw_module_t *mod = dlsym(so, HAL_MODULE_INFO_SYM_AS_STR);
   hwvulkan_device_t *hal = NULL;
   if (!mod || mod->methods->open(mod, HWVULKAN_DEVICE_0, (struct hw_device_t **)&hal) || !hal) { printf("FAIL HAL open\n"); return 1; }
   VkApplicationInfo app = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
   VkInstanceCreateInfo ici = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
   VkInstance inst;
   OK(hal->CreateInstance(&ici, NULL, &inst));
#define LOAD(n) n = (PFN_##n)hal->GetInstanceProcAddr(inst, #n); if (!n) { printf("FAIL no %s\n", #n); return 1; }
   FNS(LOAD)
   uint32_t n = 1;
   VkResult r = vkEnumeratePhysicalDevices(inst, &n, &pd);
   if ((r != VK_SUCCESS && r != VK_INCOMPLETE) || !n) { printf("FAIL no device (%d)\n", r); return 1; }
   vkGetPhysicalDeviceMemoryProperties(pd, &mp);

   uint32_t ext = 0;
   int offered = 0;
   OK(vkEnumerateDeviceExtensionProperties(pd, NULL, &ext, NULL));
   VkExtensionProperties *e = calloc(ext, sizeof(*e));
   OK(vkEnumerateDeviceExtensionProperties(pd, NULL, &ext, e));
   for (uint32_t i = 0; i < ext; i++) offered |= !strcmp(e[i].extensionName, "VK_EXT_map_memory_placed");
   VkPhysicalDeviceMapMemoryPlacedFeaturesEXT f = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAP_MEMORY_PLACED_FEATURES_EXT};
   VkPhysicalDeviceFeatures2 f2 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &f};
   vkGetPhysicalDeviceFeatures2(pd, &f2);
   VkPhysicalDeviceMapMemoryPlacedPropertiesEXT pp = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAP_MEMORY_PLACED_PROPERTIES_EXT};
   VkPhysicalDeviceProperties2 p2 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, &pp};
   vkGetPhysicalDeviceProperties2(pd, &p2);
   printf("%s: VK_EXT_map_memory_placed %s, placed %d, range %d, reserve %d, alignment %zu\n", p2.properties.deviceName, offered ? "yes" : "no",
          f.memoryMapPlaced, f.memoryMapRangePlaced, f.memoryUnmapReserve, (size_t)pp.minPlacedMemoryMapAlignment);
   static const size_t sizes[] = {64 << 10, 3 << 20, 40 << 20};
   /* Exported memory of a program that does not know the feature must be as coherent as its type says, too. */
   for (uint32_t t = 0; t < mp.memoryTypeCount; t++) {
      VkMemoryPropertyFlags fl = mp.memoryTypes[t].propertyFlags;
      if (!(fl & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT)) continue;
      struct dev o = device(0);
      struct mem a = alloc(&o, t, sizes[1], 1, -1), b = alloc(&o, t, sizes[1], 1, -1);
      OK(vkMapMemory(o.d, a.m, 0, VK_WHOLE_SIZE, 0, (void **)&a.p));
      OK(vkMapMemory(o.d, b.m, 0, VK_WHOLE_SIZE, 0, (void **)&b.p));
      printf("memory type %u, exported, feature off\n", t);
      rounds(&o, &a, a.b, &b, sizes[1], !!(fl & VK_MEMORY_PROPERTY_HOST_COHERENT_BIT), "exported memory is not coherent");
   }

   if (!offered || !f.memoryMapPlaced || !f.memoryUnmapReserve) { printf(bad ? "FAIL\n" : "NOT OFFERED\n"); return 2; }

   struct dev d = device(1);
   uint32_t local = 0;
   for (uint32_t t = 0; t < mp.memoryTypeCount; t++) {
      if (!(mp.memoryTypes[t].propertyFlags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT)) { local = t; continue; }
      for (int i = 0; i < 3; i++) test(&d, t, sizes[i], 0, local);
      test(&d, t, sizes[1], 1, local);
   }
   for (uint32_t t = 0; t < mp.memoryTypeCount; t++)
      if (mp.memoryTypes[t].propertyFlags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT)
         cost(t, mp.memoryTypes[t].propertyFlags & VK_MEMORY_PROPERTY_HOST_CACHED_BIT ? "cached" : "uncached");
   printf(bad ? "FAIL\n" : "PASS\n");
   return bad;
}

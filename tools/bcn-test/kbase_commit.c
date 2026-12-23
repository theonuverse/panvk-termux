/*
 * docs/BCN-2X.md, exact mode, E0.4: can the memory behind a fixed GPU address
 * shrink and grow again (KBASE_IOCTL_MEM_COMMIT), how fast, and does the system
 * get it back? No GPU work, so nothing can fault.
 *
 *   kbase_commit      (needs access to /dev/mali0)
 *   build: cc -O2 -DMALI_USE_CSF=1 -I<mesa>/src/panfrost/lib/kmod/kbase kbase_commit.c
 */
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#include "mali_base_kernel.h"
#include "mali_kbase_ioctl.h"

static double
now(void)
{
   struct timespec t;
   clock_gettime(CLOCK_MONOTONIC, &t);
   return t.tv_sec * 1e6 + t.tv_nsec / 1e3;
}

static long
mem_available(void) /* KiB */
{
   char line[128];
   long v = 0;
   FILE *f = fopen("/proc/meminfo", "r");
   while (f && fgets(line, sizeof(line), f))
      if (sscanf(line, "MemAvailable: %ld", &v) == 1)
         break;
   if (f)
      fclose(f);
   return v;
}

static int fd;

static int
commit(uint64_t va, uint64_t pages)
{
   struct kbase_ioctl_mem_commit c = {.gpu_addr = va, .pages = pages};
   return ioctl(fd, KBASE_IOCTL_MEM_COMMIT, &c) ? errno : 0;
}

static uint8_t *
region(uint64_t pages, uint64_t committed)
{
   union kbase_ioctl_mem_alloc req = {
      .in = {.va_pages = pages,
             .commit_pages = committed,
             .flags = BASE_MEM_PROT_CPU_RD | BASE_MEM_PROT_CPU_WR | BASE_MEM_PROT_GPU_RD | BASE_MEM_PROT_GPU_WR |
                      BASE_MEM_COHERENT_LOCAL | BASE_MEM_SAME_VA}};
   if (ioctl(fd, KBASE_IOCTL_MEM_ALLOC, &req)) {
      perror("MEM_ALLOC");
      exit(1);
   }
   uint8_t *p = mmap(NULL, pages * 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, req.out.gpu_va);
   if (p == MAP_FAILED) {
      perror("mmap");
      exit(1);
   }
   return p;
}

int
main(void)
{
   fd = open("/dev/mali0", O_RDWR | O_CLOEXEC);
   struct kbase_ioctl_version_check v = {.major = 1, .minor = 10};
   struct kbase_ioctl_set_flags sf = {0};
   if (fd < 0 || ioctl(fd, KBASE_IOCTL_VERSION_CHECK, &v) || ioctl(fd, KBASE_IOCTL_SET_FLAGS, &sf)) {
      perror("mali0");
      return 1;
   }
   if (mmap(NULL, 4096, PROT_NONE, MAP_SHARED, fd, BASE_MEM_MAP_TRACKING_HANDLE) == MAP_FAILED) {
      perror("tracking page");
      return 1;
   }
   struct kbase_ioctl_mem_jit_init ji = {.va_pages = 1ull << 20, .max_allocations = 255, .phys_pages = 1ull << 20};
   if (ioctl(fd, KBASE_IOCTL_MEM_JIT_INIT, &ji))
      perror("MEM_JIT_INIT");
   printf("uAPI %u.%u\n", v.major, v.minor);

   /* one region: the kept part keeps its contents, the rest comes back as zeros */
   const uint64_t pages = 2048; /* 8 MiB */
   uint8_t *p = region(pages, pages);
   memset(p, 0x5a, pages * 4096);
   int e = commit((uintptr_t)p, 512);
   printf("shrink 8 MiB to 2: %s\n", e ? strerror(e) : "ok");
   if (e)
      return 1;
   int bad = 0;
   for (uint64_t i = 0; i < 512 * 4096; i += 64)
      bad += p[i] != 0x5a;
   e = commit((uintptr_t)p, pages);
   printf("grow back: %s; bytes lost in the kept part %d, ", e ? strerror(e) : "ok", bad);
   bad = 0;
   for (uint64_t i = 512 * 4096; i < pages * 4096; i += 64)
      bad += p[i] != 0;
   printf("in the new part not zero %d\n", bad);

   /* times, by size */
   for (uint64_t n = 16; n <= 4096; n *= 4) {
      uint8_t *q = region(n, n);
      double s = 0, g = 0;
      for (int i = 0; i < 50; i++) {
         double a = now();
         e |= commit((uintptr_t)q, n / 4);
         double b = now();
         e |= commit((uintptr_t)q, n);
         double c = now();
         s += b - a;
         g += c - b;
      }
      double a = now();
      munmap(q, n * 4096);
      double b = now();
      uint8_t *r = region(n, n);
      double c = now();
      munmap(r, n * 4096);
      printf("%5llu KiB: shrink to a quarter %.0f us, grow back %.0f us; a new region %.0f us, freeing one %.0f us%s\n",
             (unsigned long long)n * 4, s / 50, g / 50, c - b, b - a, e ? " ERRORS" : "");
   }

   /* does the system get it back? 1 GiB in 256 regions, shrunk to a quarter */
   enum { N = 256 };
   uint8_t *r[N];
   long m0 = mem_available();
   for (int i = 0; i < N; i++) {
      r[i] = region(1024, 1024);
      memset(r[i], 1, 1024 * 4096);
   }
   long m1 = mem_available();
   double a = now();
   for (int i = 0; i < N; i++)
      e |= commit((uintptr_t)r[i], 256);
   double b = now();
   long m2 = mem_available();
   usleep(500000);
   long m3 = mem_available();
   printf("1024 MiB in 256 regions took %ld MiB; shrunk to 256 MiB in %.1f ms: %ld MiB came back at once, %ld after 0.5 s%s\n",
          (m0 - m1) / 1024, (b - a) / 1e3, (m2 - m1) / 1024, (m3 - m1) / 1024, e ? " ERRORS" : "");
   return 0;
}

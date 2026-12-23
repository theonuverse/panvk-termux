/*
 * docs/BCN-2X.md, step 3: the driver's transcoder shaders by themselves
 * (bcn_shader.h), on the PC and on the phone.
 *
 *   bcn_shader <device> code <enc.spv> <spec> <in bytes> <out bytes> <in> <out>
 *     a file of BC blocks to a file of the shader's blocks
 *   bcn_shader <device> proof-bc1 | proof-bc4 <enc.spv> <back.spv> [million random blocks]
 *     there and back, every block must come back bit for bit: the same blocks
 *     as bcn_2x's proofs of the reference
 *   bcn_shader <device> time <enc.spv> <spec> <in bytes> <out bytes> [<workgroup>:]<in> ...
 *     GPU time of a 2048x2048 texture with mips made of the file's blocks
 *     (the best and the median of 60, after 30 that let the clock rise)
 *   bcn_shader <device> time-back <back.spv> <in bytes> <in>
 */

#include "bcn_shader.h"

static inline uint64_t
mix(uint64_t x) /* splitmix64 */
{
   x += 0x9e3779b97f4a7c15ull;
   x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
   x = (x ^ (x >> 27)) * 0x94d049bb133111ebull;
   return x ^ (x >> 31);
}

static struct sh enc[2], back;
static uint64_t *batch, *got;
static uint8_t *made;
static size_t in_batch;
static unsigned long bad, total;
static unsigned variants = 1;

static void
flush(void)
{
   for (unsigned v = 0; v < variants; v++) {
      sh_encode(&enc[v], batch, 8, in_batch, made, 16);
      sh_restore(&back, made, 16, in_batch, got);
      for (size_t i = 0; i < in_batch; i++)
         if (batch[i] != got[i] && bad++ < 8)
            printf("  wrong: %016llx came back as %016llx (variant %u, %08x %08x %08x %08x)\n", (unsigned long long)batch[i],
                   (unsigned long long)got[i], v, ((uint32_t *)made)[4 * i], ((uint32_t *)made)[4 * i + 1],
                   ((uint32_t *)made)[4 * i + 2], ((uint32_t *)made)[4 * i + 3]);
      total += in_batch;
   }
   in_batch = 0;
}

static void
add(uint64_t b)
{
   batch[in_batch++] = b;
   if (in_batch == SH_MAX)
      flush();
}

static void
done(const char *what)
{
   flush();
   printf("%s: %lu blocks, %lu wrong so far\n", what, total, bad);
   fflush(stdout);
}

static void
randoms(unsigned long millions)
{
   for (unsigned long at = 0; at < millions * 1000000; at += SH_MAX) {
#pragma omp parallel for
      for (size_t i = 0; i < SH_MAX; i++)
         batch[i] = mix(at + i);
      in_batch = SH_MAX;
      flush();
   }
   done("random");
}

static int
proof_bc1(unsigned long millions)
{
   static const uint16_t edge[] = {0x0000, 0x0001, 0x0020, 0x0800, 0x0821, 0x7bef, 0x8410, 0x8000, 0x07e0, 0xf800, 0x001f,
                                   0xffff, 0xfffe, 0xffdf, 0xf7ff, 0x1234, 0xfedc};
   const unsigned ne = sizeof(edge) / 2;
   for (unsigned m = 0; m < 65536; m++) {
      uint32_t spread = 0;
      for (unsigned t = 0; t < 16; t++)
         spread |= (m >> t & 1 ? 3u : 0) << (2 * t);
      for (unsigned i = 0; i < ne * ne; i++) {
         uint32_t cols = edge[i / ne] | (uint32_t)edge[i % ne] << 16, r = (uint32_t)mix((uint64_t)m << 20 | i);
         r &= ~(r & (r >> 1) & 0x55555555);
         add((uint64_t)(spread | r) << 32 | cols);
         add((uint64_t)(spread | (i % 3) * 0x55555555u) << 32 | cols);
         add((uint64_t)r << 32 | cols);
      }
   }
   done("BC1, every set of black texels");
   for (unsigned c = 0; c < 65536; c++)
      for (unsigned k = 0; k < 24; k++) {
         static const uint16_t d[6] = {0, 1, 0x20, 0x800, 0x821, 0xffff};
         uint32_t c2 = (k & 1 ? c - d[k / 2 % 6] : c + d[k / 2 % 6]) & 0xffff;
         add(mix((uint64_t)c << 8 | k) << 32 | c | c2 << 16);
      }
   done("every colour next to its neighbours");
   randoms(millions);
   return bad != 0;
}

static int
proof_bc4(unsigned long millions)
{
   for (unsigned r = 0; r < 65536; r++) {
      const uint64_t x = mix(r), y = mix(x);
      uint64_t s[6] = {x << 16, 0, 0, 0, 0, 0xfac688ull << 16 | 0xfac688ull << 40};
      for (unsigned t = 0; t < 16; t++) {
         const unsigned i = (x >> (3 * t)) & 7, f = (y >> t) & 1;
         s[1] |= (uint64_t)(i == 6 ? 7 : i) << (16 + 3 * t);
         s[2] |= (uint64_t)(i == 7 ? 6 : i) << (16 + 3 * t);
         s[3] |= (uint64_t)(i % 6) << (16 + 3 * t);
         s[4] |= (uint64_t)(6 + f) << (16 + 3 * t);
      }
      for (unsigned k = 0; k < 6; k++)
         add(s[k] | r);
   }
   done("BC4, every pair of ends");
   for (unsigned m = 0; m < 65536; m++)
      for (unsigned k = 0; k < 32; k++) {
         const uint64_t x = mix((uint64_t)m << 8 | k);
         unsigned r0 = x >> 48 & 255, r1 = x >> 56;
         if (r0 > r1) {
            const unsigned q = r0;
            r0 = r1, r1 = q;
         }
         uint64_t b = r0 | r1 << 8;
         for (unsigned t = 0; t < 16; t++) {
            const unsigned i = (x >> (3 * t)) & 7;
            b |= (uint64_t)(m >> t & 1 ? 6 + (k % 8 < 2 ? k % 8 : i & 1) : i % 6) << (16 + 3 * t);
         }
         add(b);
      }
   done("every set of fixed texels");
   randoms(millions);
   return bad != 0;
}

static size_t
read_file(const char *path, void **data)
{
   FILE *f = fopen(path, "rb");
   if (!f) {
      perror(path);
      exit(2);
   }
   fseek(f, 0, SEEK_END);
   size_t n = ftell(f);
   rewind(f);
   *data = malloc(n);
   if (fread(*data, 1, n, f) != n)
      exit(2);
   fclose(f);
   return n;
}

static int
cmp_double(const void *a, const void *b)
{
   const double x = *(const double *)a, y = *(const double *)b;
   return (x > y) - (x < y);
}

static void
time_it(const struct sh *s, const char *name, const char *arg, size_t in_bytes, uint32_t img, bool restore)
{
   unsigned wg = 8;
   if (strchr(arg, ':'))
      wg = atoi(arg), arg = strchr(arg, ':') + 1;
   void *data;
   const size_t n = read_file(arg, &data) / in_bytes, want = SH_MAX;
   for (size_t i = 0; i < want; i++) /* the whole image, so that caches do not flatter */
      memcpy((char *)sh.map[0] + i * in_bytes, (char *)data + (i % n) * in_bytes, in_bytes);
   free(data);
   /* long enough for the phone's GPU to reach its clock */
   double t[60];
   for (unsigned i = 0; i < 30; i++)
      sh_run(s, img, SH_H, restore, 2, wg);
   for (unsigned i = 0; i < 60; i++)
      t[i] = sh_run(s, img, SH_H, restore, 2, wg) * (350208.0 / SH_MAX);
   qsort(t, 60, sizeof(double), cmp_double);
   const char *slash = strrchr(arg, '/');
   printf("%-24s %-28s best %6.3f ms, median %6.3f ms\n", name, slash ? slash + 1 : arg, t[0], t[30]);
   fflush(stdout);
}

int
main(int argc, char **argv)
{
   if (argc < 5)
      return 1;
   sh_init(argv[1]);
   batch = malloc(SH_MAX * 8), got = malloc(SH_MAX * 8), made = malloc(SH_MAX * 16);
   if (!strncmp(argv[2], "proof-", 6)) {
      const unsigned long millions = argc > 5 ? strtoul(argv[5], NULL, 10) : 100;
      const bool bc1 = !strcmp(argv[2], "proof-bc1");
      variants = bc1 ? 2 : 1;
      for (unsigned v = 0; v < variants; v++)
         enc[v] = sh_load(argv[3], v, 0);
      back = sh_load(argv[4], 0, 0);
      return bc1 ? proof_bc1(millions) : proof_bc4(millions);
   }
   if (!strcmp(argv[2], "time-back") && argc > 5) {
      const struct sh s = sh_load(argv[3], 0, 0);
      time_it(&s, argv[3], argv[5], atoi(argv[4]), atoi(argv[4]) == 8, true);
      return 0;
   }
   if (argc < 8)
      return 1;
   const struct sh s = sh_load(argv[3], atoi(argv[4]), 0);
   const size_t ib = atoi(argv[5]), ob = atoi(argv[6]);
   if (!strcmp(argv[2], "time")) {
      for (int i = 7; i < argc; i++)
         time_it(&s, argv[3], argv[i], ib, ob == 8, false);
      return 0;
   }
   if (!strcmp(argv[2], "code") && argc > 8) {
      void *in;
      const size_t n = read_file(argv[7], &in) / ib;
      void *out = malloc(n * ob);
      sh_encode(&s, in, ib, n, out, ob);
      FILE *f = fopen(argv[8], "wb");
      if (!f || fwrite(out, ob, n, f) != n)
         return perror(argv[8]), 2;
      fclose(f);
      return 0;
   }
   return 1;
}

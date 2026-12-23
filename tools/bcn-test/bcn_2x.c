/*
 * docs/BCN-2X.md, step 2, on the PC: proofs and quality of the encoders that
 * keep BC textures at twice their blocks. Our own code.
 *   bcn_2x proof-bc1 | proof-bc4 [million random blocks]
 *   SPV=<directory> bcn_2x legal bc2 | bc3 | bc6 | bc7 [million random blocks]
 *   bcn_2x quality <format> <file.dds | kind_name.rgba | hdr_name.rgbaf> ...
 *     every way of the format (today's and the new ones) against the exact
 *     decode: PSNR over everything, the worst texture, the largest error
 *   bcn_2x blocks <format> <out> <files>: their blocks in the format, as a file
 *   bcn_2x encoders <files>: the test encoders against their sources
 * Build: tools/bcn-test/bcn_2x.sh
 */

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "util/format/texcompress_bptc_tmp.h"
#include "util/u_cpu_detect.h"
/* instead of linking Mesa: its half float code asks for F16C first */
struct _util_cpu_caps_state_t _util_cpu_caps_state;
void
_util_cpu_detect_once(void)
{
   _util_cpu_caps_state.detect_done = 1;
}

#include "astc4x4.h"
#include "bcn_2x_ref.h"
#include "bcn_enc.h"
#include "astc_fit.h"
#include "bcn_ref.h"
#include "bcn_lowmem_ref.h"
#include "bcn_shader.h"

/* With SPV=<directory of the driver's shaders as .spv> the new ways are what
 * those shaders make (on lavapipe, or DEVICE=<name>), not the references
 * here.
 */
static struct sh
shader(const char *name, uint32_t spec)
{
   char path[512];
   if (!sh.dev)
      sh_init(getenv("DEVICE") ? getenv("DEVICE") : "llvmpipe");
   snprintf(path, sizeof(path), "%s/%s.spv", getenv("SPV"), name);
   return sh_load(path, spec, 0);
}

/* what shader `name` makes of blocks (in bytes each): nb of `out` bytes; NULL
 * without SPV or when the directory does not have it
 */
static void *
made_by(const char *name, uint32_t spec, const void *blocks, size_t in, size_t nb, size_t out)
{
   char path[512];
   snprintf(path, sizeof(path), "%s/%s.spv", getenv("SPV") ? getenv("SPV") : "", name);
   FILE *f = getenv("SPV") ? fopen(path, "rb") : NULL;
   if (!f)
      return NULL;
   fclose(f);
   const struct sh s = shader(name, spec);
   void *made = malloc(nb * out);
   sh_encode(&s, blocks, in, nb, made, out);
   return made;
}

static inline uint64_t
mix(uint64_t x) /* splitmix64: a random block per index, in any order */
{
   x += 0x9e3779b97f4a7c15ull;
   x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
   x = (x ^ (x >> 27)) * 0x94d049bb133111ebull;
   return x ^ (x >> 31);
}

/* 0: ok */
static int
bc1_check(uint64_t block, unsigned long *count)
{
   int bad = 0;
   for (unsigned alpha = 0; alpha < 2; alpha++) {
      uint8_t b[8], r[8];
      memcpy(b, &block, 8);
      unsigned kind;
      a4_u128 a = bc1_to_astc(b, alpha, &kind);
      count[kind]++;
      if (!bc1_from_astc(a, r) || memcmp(b, r, 8)) {
         bad++;
#pragma omp critical
         {
            static int shown;
            if (shown++ < 8)
               printf("  wrong: %016llx alpha %u kind %u\n", (unsigned long long)block, alpha, kind);
         }
      }
   }
   return bad;
}

static int
bc4_check(uint64_t block, unsigned long *count)
{
   uint8_t b[8], r[8];
   memcpy(b, &block, 8);
   unsigned kind;
   a4_u128 a = bc4_to_astc(b, &kind);
   count[kind]++;
   if (bc4_from_astc(a, r) && !memcmp(b, r, 8))
      return 0;
#pragma omp critical
   {
      static int shown;
      if (shown++ < 8)
         printf("  wrong: %016llx kind %u\n", (unsigned long long)block, kind);
   }
   return 1;
}

static int
proof_bc4(unsigned long millions)
{
   unsigned long bad = 0, n = 0, count[BC4_KINDS] = {0};
   /* every pair of ends: random indices, only one of the fixed values, none,
    * only fixed values, and every index next to each other
    */
#pragma omp parallel for schedule(dynamic, 64) reduction(+ : bad, n, count[:BC4_KINDS])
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
         bad += bc4_check(s[k] | r, count), n++;
   }
   printf("BC4, every pair of ends: %lu blocks, %lu wrong\n", n, bad);
   /* every set of texels with a fixed value, eight pairs of ends each */
   n = 0;
#pragma omp parallel for schedule(dynamic, 64) reduction(+ : bad, n, count[:BC4_KINDS])
   for (unsigned m = 0; m < 65536; m++)
      for (unsigned k = 0; k < 8; k++) {
         const uint64_t x = mix((uint64_t)m << 8 | k);
         unsigned r0 = x >> 48 & 255, r1 = x >> 56;
         if (r0 > r1) {
            const unsigned q = r0;
            r0 = r1, r1 = q;
         }
         uint64_t b = r0 | r1 << 8;
         for (unsigned t = 0; t < 16; t++) {
            const unsigned i = (x >> (3 * t)) & 7;
            b |= (uint64_t)(m >> t & 1 ? 6 + (k < 2 ? k : i & 1) : i % 6) << (16 + 3 * t);
         }
         bad += bc4_check(b, count), n++;
      }
   printf("BC4, every set of fixed texels: %lu blocks, %lu wrong so far\n", n, bad);
   const unsigned long N = millions * 1000000;
#pragma omp parallel for schedule(dynamic, 1024) reduction(+ : bad, count[:BC4_KINDS])
   for (unsigned long i = 0; i < N; i++)
      bad += bc4_check(mix(i), count);
   printf("BC4, random: %lu blocks, %lu wrong in all; 8 levels %lu, 20 %lu, line %lu, two partitions %lu, hidden %lu\n", N, bad,
          count[0], count[1], count[2], count[3], count[4]);
   return bad != 0;
}

static int
proof_bc1(unsigned long millions)
{
   static const char *const names[BC1_KINDS] = {"four", "three", "all black", "pattern", "cover"};
   unsigned long bad = 0, n = 0, count[BC1_KINDS] = {0};
   /* c0, c1 at the edges: equal, both orders, black, white, one step apart */
   static const uint16_t edge[] = {0x0000, 0x0001, 0x0020, 0x0800, 0x0821, 0x7bef, 0x8410, 0x8000, 0x07e0, 0xf800, 0x001f,
                                   0xffff, 0xfffe, 0xffdf, 0xf7ff, 0x1234, 0xfedc};
   const unsigned ne = sizeof(edge) / 2;
#pragma omp parallel for reduction(+ : bad, n, count[:BC1_KINDS])
   for (unsigned m = 0; m < 65536; m++) {
      /* every set of black texels, the others at random and all alike */
      uint32_t spread = 0;
      for (unsigned t = 0; t < 16; t++)
         spread |= (m >> t & 1 ? 3u : 0) << (2 * t);
      for (unsigned i = 0; i < ne * ne; i++) {
         uint32_t cols = edge[i / ne] | (uint32_t)edge[i % ne] << 16;
         uint32_t r = (uint32_t)mix((uint64_t)m << 20 | i);
         r &= ~(r & (r >> 1) & 0x55555555); /* no index 3 */
         uint32_t set[3] = {spread | r, spread | (i % 3) * 0x55555555u, r};
         for (unsigned k = 0; k < 3; k++)
            bad += bc1_check((uint64_t)set[k] << 32 | cols, count), n += 2;
      }
   }
   printf("BC1, every black mask x %u edge colour pairs: %lu blocks, %lu wrong\n", ne * ne, n, bad);
   /* every pair of a colour with itself and its neighbours, both orders */
   unsigned long n2 = 0;
#pragma omp parallel for reduction(+ : bad, n2, count[:BC1_KINDS])
   for (unsigned c = 0; c < 65536; c++)
      for (unsigned k = 0; k < 24; k++) {
         static const uint16_t d[6] = {0, 1, 0x20, 0x800, 0x821, 0xffff};
         uint32_t c2 = (k & 1 ? c - d[k / 2 % 6] : c + d[k / 2 % 6]) & 0xffff;
         bad += bc1_check(mix((uint64_t)c << 8 | k) << 32 | c | c2 << 16, count), n2 += 2;
      }
   printf("BC1, every colour next to its neighbours: %lu blocks, %lu wrong so far\n", n2, bad);
   unsigned long N = millions * 1000000, n3 = 0;
#pragma omp parallel for reduction(+ : bad, n3, count[:BC1_KINDS])
   for (unsigned long i = 0; i < N; i++)
      bad += bc1_check(mix(i), count), n3 += 2;
   printf("BC1, random: %lu blocks, each as RGB and RGBA, %lu wrong in all\n", n3 / 2, bad);
   for (unsigned k = 0; k < BC1_KINDS; k++)
      printf("  %-10s %lu\n", names[k], count[k]);
   return bad != 0;
}

/* ---- textures ---------------------------------------------------------------- */

struct texture {
   char name[64];
   unsigned w, h;   /* in blocks, one level */
   bool bc1, bc3;   /* from a DDS file: has blocks of its own */
   uint8_t *blocks; /* those */
   float (*px)[16][4]; /* texels by block: 0..255, or linear HDR */
   bool hdr, alpha;
};

static bool
load(const char *path, struct texture *t)
{
   memset(t, 0, sizeof(*t));
   const char *n = strrchr(path, '/') ? strrchr(path, '/') + 1 : path;
   snprintf(t->name, sizeof(t->name), "%.*s", (int)strcspn(n, "."), n);
   FILE *f = fopen(path, "rb");
   if (!f)
      return false;
   if (strstr(n, ".dds")) {
      uint8_t hd[128];
      if (fread(hd, 1, 128, f) != 128)
         return fclose(f), false;
      t->bc1 = !memcmp(hd + 84, "DXT1", 4), t->bc3 = !memcmp(hd + 84, "DXT5", 4);
      if (!t->bc1 && !t->bc3)
         return fclose(f), false;
      unsigned h = *(uint32_t *)(hd + 12), w = *(uint32_t *)(hd + 16);
      t->w = (w + 3) / 4, t->h = (h + 3) / 4;
      size_t nb = (size_t)t->w * t->h, bb = t->bc3 ? 16 : 8;
      t->blocks = malloc(nb * bb);
      if (fread(t->blocks, bb, nb, f) != nb)
         return fclose(f), false;
      t->px = malloc(nb * sizeof(*t->px));
#pragma omp parallel for
      for (size_t i = 0; i < nb; i++)
         for (int k = 0; k < 16; k++) {
            uint8_t o[4] = {0, 0, 0, 255};
            ref_s3tc_color(t->blocks + bb * i + (t->bc3 ? 8 : 0), k, t->bc3, t->bc1, o);
            for (unsigned c = 0; c < 4; c++)
               t->px[i][k][c] = o[c];
            if (t->bc3)
               t->px[i][k][3] = ref_rgtc(t->blocks + bb * i, k, false) * 255;
         }
      t->alpha = true;
   } else {
      const unsigned N = 512;
      t->hdr = strstr(n, ".rgbaf") != NULL;
      t->alpha = !strncmp(n, "alpha", 5) || !strncmp(n, "cut", 3);
      t->w = t->h = N / 4;
      size_t sz = t->hdr ? 16 : 4;
      uint8_t *raw = malloc(N * N * sz);
      if (fread(raw, sz, N * N, f) != N * N)
         return fclose(f), false;
      t->px = malloc(sizeof(*t->px) * t->w * t->h);
      for (unsigned y = 0; y < N; y++)
         for (unsigned x = 0; x < N; x++)
            for (unsigned c = 0; c < 4; c++)
               t->px[y / 4 * t->w + x / 4][(y & 3) * 4 + (x & 3)][c] =
                  t->hdr ? ((float *)raw)[(y * N + x) * 4 + c] : raw[(y * N + x) * 4 + c];
      free(raw);
   }
   fclose(f);
   return true;
}

/* The BC blocks of a texture in a format: a DDS file's own where they are of
 * that format, else from the test encoders. bc1 (RGB), bc1a, bc4, bc5, bc2,
 * bc3, bc7, bc6.
 */
static size_t
block_bytes(const char *fmt)
{
   return !strncmp(fmt, "bc1", 3) || !strcmp(fmt, "bc4") ? 8 : 16;
}

static bool
has_format(const struct texture *t, const char *fmt)
{
   if (!strcmp(fmt, "bc6"))
      return true;
   if (t->hdr)
      return false;
   if (!strncmp(fmt, "bc1", 3))
      return !t->bc3;
   return !strcmp(fmt, "bc5") || !strcmp(fmt, "bc7") || !t->bc1;
}

static void
bc_block(const struct texture *t, const char *fmt, size_t i, uint8_t *b)
{
   const float(*px)[4] = (const float(*)[4])t->px[i];
   float v[2][16];
   for (unsigned k = 0; k < 16; k++)
      v[0][k] = px[k][0], v[1][k] = px[k][1];
   if (!strncmp(fmt, "bc1", 3)) {
      if (t->bc1)
         memcpy(b, t->blocks + 8 * i, 8);
      else
         enc_bc1(px, !strcmp(fmt, "bc1a") && t->alpha, false, b);
   } else if (!strcmp(fmt, "bc4")) {
      if (t->bc3)
         memcpy(b, t->blocks + 16 * i, 8);
      else
         enc_bc4(v[0], b);
   } else if (!strcmp(fmt, "bc5")) {
      enc_bc4(v[0], b);
      enc_bc4(v[1], b + 8);
   } else if (!strcmp(fmt, "bc7")) {
      enc_bc7(px, 0xff, b);
   } else if (!strcmp(fmt, "bc6")) {
      float src[16][4];
      for (unsigned k = 0; k < 16; k++)
         for (unsigned c = 0; c < 4; c++)
            src[k][c] = fminf(_mesa_float_to_half(fminf(fmaxf(t->hdr ? px[k][c] : powf(px[k][c] / 255, 2.2f), 0), 65504)),
                              0x7bff);
      enc_bc6h((const float(*)[4])src, b);
   } else if (t->bc3) {
      memcpy(b, t->blocks + 16 * i, 16);
   } else {
      for (unsigned k = 0; k < 16; k++)
         v[0][k] = px[k][3];
      enc_bc4(v[0], b);
      enc_bc1(px, false, true, b + 8);
      if (!strcmp(fmt, "bc2"))
         for (unsigned k = 0; k < 16; k += 2)
            b[k / 2] = (int)(v[0][k] / 17 + 0.5f) | (int)(v[0][k + 1] / 17 + 0.5f) << 4;
   }
}

static uint8_t *
bc_blocks(const struct texture *t, const char *fmt)
{
   const size_t nb = (size_t)t->w * t->h, bb = block_bytes(fmt);
   uint8_t *b = malloc(nb * bb);
#pragma omp parallel for schedule(dynamic, 64)
   for (size_t i = 0; i < nb; i++)
      bc_block(t, fmt, i, b + i * bb);
   return b;
}

/* writes the blocks of all the files after each other */
static int
write_blocks(const char *fmt, const char *out, int n, char **files)
{
   FILE *f = fopen(out, "wb");
   if (!f)
      return perror(out), 1;
   for (int i = 0; i < n; i++) {
      struct texture t;
      if (!load(files[i], &t))
         continue;
      if (has_format(&t, fmt)) {
         uint8_t *b = bc_blocks(&t, fmt);
         fwrite(b, block_bytes(fmt), (size_t)t.w * t.h, f);
         free(b);
      }
      free(t.px);
      free(t.blocks);
   }
   printf("%s: %ld blocks\n", out, ftell(f) / (long)block_bytes(fmt));
   return fclose(f) != 0;
}

/* ---- errors ------------------------------------------------------------------- */

struct way {
   const char *name;
   double se, n, worst, max, over2, texels, tex_se, tex_n;
   char worst_name[64];
};

static void
way_texture_done(struct way *w, const char *name)
{
   double p = w->tex_se > 0 ? 10 * log10(w->tex_n / w->tex_se) : 99;
   if (w->se == 0 && w->n == 0)
      w->worst = 1000;
   if (p < w->worst)
      w->worst = p, snprintf(w->worst_name, sizeof(w->worst_name), "%s", name);
   w->se += w->tex_se, w->n += w->tex_n;
   if (getenv("EACH"))
      printf("   %-28s %-26s %.2f dB\n", name, w->name, p);
   w->tex_se = w->tex_n = 0;
}

static void
way_print(const struct way *w)
{
   if (w->n)
      printf("  %-30s %6.2f dB, worst %6.2f dB (%s), max %5.1f/255, over 2/255: %.3f %%\n", w->name,
             w->se > 0 ? 10 * log10(w->n / w->se) : 99, w->worst, w->worst_name, w->max * 255,
             100 * w->over2 / w->texels);
}

/* err[t][c]: signed errors in 0..1 units of one block; nc channels */
static void
way_block(struct way *w, float err[16][4], unsigned nc)
{
   double se = 0, mx = 0;
   unsigned over = 0;
   for (unsigned t = 0; t < 16; t++) {
      double m = 0;
      for (unsigned c = 0; c < nc; c++)
         se += (double)err[t][c] * err[t][c], m = fmax(m, fabs(err[t][c]));
      over += m > 2.5 / 255, mx = fmax(mx, m);
   }
#pragma omp critical
   {
      w->tex_se += se, w->tex_n += 16 * nc, w->max = fmax(w->max, mx), w->over2 += over, w->texels += 16;
   }
}

#define SQ(x) ((x) * (x))

static void
quality_bc1(const struct texture *t, bool alpha, struct way *w, unsigned long *kinds)
{
   double ek[2][BC1_KINDS] = {{0}};
   const size_t nb = (size_t)t->w * t->h;
   uint8_t(*blocks)[8] = (uint8_t(*)[8])bc_blocks(t, alpha ? "bc1a" : "bc1");
   a4_u128 *made = made_by("bcn_bc1_astc", alpha, blocks, 8, nb, 16);
#pragma omp parallel for reduction(+ : kinds[:BC1_KINDS], ek[:2][:BC1_KINDS])
   for (size_t i = 0; i < nb; i++) {
      uint8_t ref[16][4], o[16], model[16][4], *b = blocks[i];
      for (int k = 0; k < 16; k++)
         ref_s3tc_color(b, k, false, alpha, ref[k]);
      float e[16][4], v[16][4];
      struct lm_stats st = {0};
      lm_bc1_to_astc(b, alpha, o, model, &st);
      unsigned kind;
      uint16_t d[16][4];
      const a4_u128 a = bc1_to_astc(b, alpha, &kind);
      a4_decode(made ? made[i] : a, A4_UNORM8, d, NULL);
      kinds[kind]++;
      for (unsigned k = 0; k < 16; k++)
         for (unsigned c = 0; c < 4; c++)
            e[k][c] = (model[k][c] - ref[k][c]) / 255.0f;
      way_block(&w[0], e, alpha ? 4 : 3);
      for (unsigned k = 0; k < 16; k++)
         for (unsigned c = 0; c < 4; c++) {
            e[k][c] = (d[k][c] - ref[k][c]) / 255.0f;
            v[k][c] = ref[k][3] ? e[k][c] : 0; /* what is not transparent */
            if (c < 3 || alpha) {
               ek[0][kind] += SQ((model[k][c] - ref[k][c]) / 255.0);
               ek[1][kind] += SQ(e[k][c]);
            }
         }
      way_block(&w[1], e, alpha ? 4 : 3);
      way_block(&w[2], v, alpha ? 4 : 3);
      for (unsigned k = 0; k < 16; k++)
         for (unsigned c = 0; c < 4; c++)
            v[k][c] = ref[k][3] ? (model[k][c] - ref[k][c]) / 255.0f : 0;
      way_block(&w[3], v, alpha ? 4 : 3);
   }
   if (getenv("KINDS")) {
      printf("  %-24s", t->name);
      for (unsigned p = 0; p < 2; p++)
         for (unsigned k = 0; k < BC1_KINDS; k++)
            printf("%s%7.3f", k ? " " : p ? "  | reversible " : "  today ", 1e6 * ek[p][k] / nb / 16 / (alpha ? 4 : 3));
      printf("\n");
   }
   free(blocks);
   free(made);
}

/* the channel a BC4 texture is made of: a mask's red, a BC3 file's alpha */
static void
quality_bc4(const struct texture *t, struct way *w, unsigned long *kinds)
{
   const size_t nb = (size_t)t->w * t->h;
   uint8_t(*blocks)[8] = (uint8_t(*)[8])bc_blocks(t, "bc4");
   a4_u128 *made = made_by("bcn_bc4_astc", 0, blocks, 8, nb, 16);
#pragma omp parallel for schedule(dynamic, 64) reduction(+ : kinds[:BC4_KINDS])
   for (size_t i = 0; i < nb; i++) {
      uint8_t *b = blocks[i], o[8];
      double ref[16], eac[16];
      for (int k = 0; k < 16; k++)
         ref[k] = ref_rgtc(b, k, false);
      unsigned kind;
      uint16_t d[2][16][4];
      a4_u128 a = bc4_to_astc(b, &kind);
      a = made ? made[i] : a;
      a4_decode(a, A4_RAW16, d[0], NULL), a4_decode(a, A4_UNORM8, d[1], NULL);
      kinds[kind]++;
      lm_eac_encode(ref, false, o, eac);
      float e[4][16][4];
      for (unsigned k = 0; k < 16; k++) {
         e[0][k][0] = floor(ref[k] * 255 + 0.5) / 255 - ref[k];
         e[1][k][0] = d[0][k][0] / 65535.0 - ref[k];
         e[2][k][0] = d[1][k][0] / 255.0 - ref[k];
         e[3][k][0] = eac[k] - ref[k];
      }
      for (unsigned k = 0; k < 4; k++)
         way_block(&w[k], e[k], 1);
   }
   free(blocks);
   free(made);
}

/* the two ends and a level each for 16 values in 0..1 with `n` levels of range
 * wr: least squares from several starts. Returns the error.
 */
static double
fit_line1(const double v[16], unsigned wr, unsigned n, unsigned cr, uint8_t code[2], uint8_t w[16])
{
   double lo = 1, hi = 0, best = 1e30;
   for (unsigned t = 0; t < 16; t++)
      lo = fmin(lo, v[t]), hi = fmax(hi, v[t]);
   for (unsigned start = 0; start < 9; start++) {
      double e0 = lo + (hi - lo) * (start % 3) * 0.07, e1 = hi - (hi - lo) * (start / 3) * 0.07;
      for (unsigned round = 0; round < 6; round++) {
         const unsigned c0 = a4_near_c[cr][(int)(fmin(fmax(e0, 0), 1) * 255 + 0.5)],
                        c1 = a4_near_c[cr][(int)(fmin(fmax(e1, 0), 1) * 255 + 0.5)];
         const double q0 = a4_unq_c[cr][c0] / 255.0, q1 = a4_unq_c[cr][c1] / 255.0;
         double e = 0, a = 0, b = 0, c = 0, x = 0, y = 0;
         uint8_t ww[16];
         for (unsigned t = 0; t < 16; t++) {
            double m = 1e30, mw = 0;
            for (unsigned l = 0; l < n; l++) {
               const double u = a4_unq_w[wr][l] / 64.0, d = SQ(q0 + (q1 - q0) * u - v[t]);
               if (d < m)
                  m = d, ww[t] = l, mw = u;
            }
            e += m, a += SQ(1 - mw), b += mw * (1 - mw), c += SQ(mw), x += (1 - mw) * v[t], y += mw * v[t];
         }
         if (e < best)
            best = e, code[0] = c0, code[1] = c1, memcpy(w, ww, 16);
         const double det = a * c - b * b;
         if (det < 1e-6)
            break;
         e0 = (x * c - y * b) / det, e1 = (y * a - x * b) / det;
      }
   }
   return best;
}

static void
quality_bc5(const struct texture *t, struct way *w)
{
   const size_t nb = (size_t)t->w * t->h;
   struct a4_layout l5, l6;
   bcn2x_must(&l5, W5, 1, 1, 4, 0), bcn2x_must(&l6, W6, 1, 1, 4, 0);
   uint8_t(*blocks)[16] = (uint8_t(*)[16])bc_blocks(t, "bc5");
   uint8_t(*made)[16] = made_by("bcn_eac_rg11", 0, blocks, 16, nb, 16);
#pragma omp parallel for schedule(dynamic, 64)
   for (size_t i = 0; i < nb; i++) {
      uint8_t *b = blocks[i], o[8];
      float e[5][16][4];
      double ref[2][16], best[2] = {0};
      uint8_t code[2][18], wt[2][32];
      for (unsigned c = 0; c < 2; c++) {
         double eac[16];
         for (int k = 0; k < 16; k++)
            ref[c][k] = ref_rgtc(b + 8 * c, k, false);
         if (made)
            lm_eac_decode(made[i] + 8 * c, false, eac);
         else
            lm_eac_encode(ref[c], false, o, eac);
         for (unsigned k = 0; k < 16; k++)
            e[0][k][c] = floor(ref[c][k] * 255 + 0.5) / 255 - ref[c][k], e[1][k][c] = eac[k] - ref[c][k];
         for (unsigned p = 0; p < 2; p++) {
            const struct a4_layout *l = p ? &l6 : &l5;
            uint8_t cd[2], ww[16];
            best[p] += fit_line1(ref[c], l->wrange, p ? 6 : 5, l->crange, cd, ww);
            code[p][2 * c] = cd[0], code[p][2 * c + 1] = cd[1];
            for (unsigned k = 0; k < 16; k++)
               wt[p][2 * k + c] = ww[k];
         }
      }
      for (unsigned p = 0; p < 2; p++) {
         uint16_t d[16][4];
         a4_decode(a4_write(p ? &l6 : &l5, 0, 3, code[p], wt[p], 0), A4_RAW16, d, NULL);
         for (unsigned k = 0; k < 16; k++)
            for (unsigned c = 0; c < 2; c++)
               e[2 + p][k][c] = d[k][c ? 3 : 0] / 65535.0 - ref[c][k];
      }
      memcpy(e[4], e[2 + (best[1] < best[0])], sizeof(e[4]));
      for (unsigned k = 0; k < 5; k++)
         way_block(&w[k], e[k], 2);
   }
   free(blocks);
   free(made);
}

/* a texture's block as BC2, BC3 or BC7, and what it holds */
static void
astc_source(const struct texture *t, size_t i, const char *fmt, uint8_t b[16], float px[16][4])
{
   if (!strcmp(fmt, "bc7")) {
      enc_bc7((const float(*)[4])t->px[i], 0xff, b);
      for (int k = 0; k < 16; k++) {
         uint8_t o[4];
         fetch_rgba_unorm_from_block(b, o, k);
         for (unsigned c = 0; c < 4; c++)
            px[k][c] = o[c];
      }
      return;
   }
   if (t->bc3) {
      memcpy(b, t->blocks + 16 * i, 16);
   } else {
      float v[16];
      for (unsigned k = 0; k < 16; k++)
         v[k] = t->px[i][k][3];
      enc_bc4(v, b);
      enc_bc1((const float(*)[4])t->px[i], false, true, b + 8);
      if (!strcmp(fmt, "bc2"))
         for (unsigned k = 0; k < 16; k += 2)
            b[k / 2] = (int)(v[k] / 17 + 0.5f) | (int)(v[k + 1] / 17 + 0.5f) << 4;
   }
   for (int k = 0; k < 16; k++) {
      uint8_t o[4];
      ref_s3tc_color(b + 8, k, true, true, o);
      for (unsigned c = 0; c < 3; c++)
         px[k][c] = o[c];
      px[k][3] = !strcmp(fmt, "bc2") ? (b[k / 2] >> (k % 2 * 4) & 15) * 17 : ref_rgtc(b, k, false) * 255;
   }
}

/* the ASTC block `o` as a way: what it is off the texels, m: view RGBA8 */
static void
astc_way(struct way *w, a4_u128 o, const float px[16][4], unsigned m)
{
   float e[16][4];
   uint16_t d[16][4];
   a4_decode(o, m ? A4_UNORM8 : A4_RAW16, d, NULL);
   for (unsigned k = 0; k < 16; k++)
      for (unsigned c = 0; c < 4; c++)
         e[k][c] = d[k][c] / (m ? 255.0f : 65535.0f) - px[k][c] / 255;
   way_block(w, e, 4);
}

/* WORST=1: how much more squared error the shader has, by the best layout */
static double excess[256];

/* BC2, BC3 and BC7 next to ASTC, by the thorough encoder and with SPV by the
 * shader, on every STEP-th block. HIST=1: which layouts it took. SEEDS=0
 * leaves the thorough one out, WORST=1: the shader's worst blocks,
 * TEXELS=1: with their texels
 */
static void
quality_astc(const struct texture *t, const char *fmt, struct way *w, unsigned long *hist)
{
   const size_t step = getenv("STEP") ? atoi(getenv("STEP")) : 16, nb = ((size_t)t->w * t->h + step - 1) / step;
   const unsigned seeds = getenv("SEEDS") ? atoi(getenv("SEEDS")) : 8;
   uint8_t(*blocks)[16] = malloc(nb * 16);
   float(*px)[16][4] = malloc(nb * sizeof(*px));
#pragma omp parallel for schedule(dynamic, 8)
   for (size_t i = 0; i < nb; i++)
      astc_source(t, i * step, fmt, blocks[i], px[i]);
   a4_u128 *made = made_by(!strcmp(fmt, "bc7") ? "bcn_bc7_astc" : !strcmp(fmt, "bc2") ? "bcn_bc2_astc" : "bcn_bc3_astc", 0,
                           blocks, 16, nb, 16);
   double worst = 0, *more_by = excess;
#pragma omp parallel for schedule(dynamic, 8) reduction(+ : hist[:256], more_by[:256])
   for (size_t i = 0; i < nb; i++) {
      const float(*x)[4] = (const float(*)[4])px[i];
      struct fit f;
      for (unsigned p = 0; p < 2 && seeds; p++) {
         fit_best(x, p ? seeds : 0, &f);
         astc_way(&w[2 * p], f.blk, x, 0), astc_way(&w[2 * p + 1], f.blk, x, 1);
      }
      if (seeds)
         hist[f.how]++;
      if (made) {
         astc_way(&w[4], made[i], x, 0), astc_way(&w[5], made[i], x, 1);
         if (seeds && getenv("WORST")) {
            uint16_t d[16][4];
            a4_decode(made[i], A4_RAW16, d, NULL);
            const double more = fit_err(x, d) - f.err;
            more_by[f.how] += more;
#pragma omp critical
            if (more > worst) {
               worst = more;
               printf("   %s block %zu: %.1f, best %.1f by%s:", t->name, i * step, fit_err(x, d), f.err, fit_layouts[f.how].name);
               for (unsigned k = 0; k < 4; k++)
                  printf(" 0x%08x", ((const uint32_t *)blocks[i])[k]);
               printf(" made");
               for (unsigned k = 0; k < 4; k++)
                  printf(" 0x%08x", ((const uint32_t *)&made[i])[k]);
               printf("\n");
               uint16_t g[16][4];
               a4_decode(f.blk, A4_RAW16, g, NULL);
               for (unsigned k = 0; k < 16 && getenv("TEXELS"); k++) {
                  printf("     ");
                  for (unsigned c = 0; c < 4; c++)
                     printf(" %3.0f (%+3.0f, best %+3.0f)", x[k][c], d[k][c] / 257.0f - x[k][c], g[k][c] / 257.0f - x[k][c]);
                  printf("\n");
               }
            }
         }
      }
   }
   free(blocks), free(px), free(made);
}

/* RGB9E5 as Vulkan packs it, back to floats: what lowmem does today */
static void
rgb9e5(const float in[3], float out[3])
{
   float m = fmaxf(fmaxf(in[0], in[1]), in[2]);
   m = fminf(m, 65408.0f);
   int e = m > 0 ? (int)floorf(log2f(m)) : -16;
   e = (e < -16 ? -16 : e) + 16;
   if (floorf(m / exp2f(e - 24) + 0.5f) == 512)
      e++;
   for (unsigned c = 0; c < 3; c++)
      out[c] = floorf(fminf(fmaxf(in[c], 0), 65408.0f) / exp2f(e - 24) + 0.5f) * exp2f(e - 24);
}

/* BC6H next to ASTC HDR: errors as a screen shows them, and BC6H's own against the
 * picture it was made from
 */
static void
quality_bc6(const struct texture *t, struct way *w, unsigned long *hist)
{
   const size_t step = getenv("STEP") ? atoi(getenv("STEP")) : 16, nb = ((size_t)t->w * t->h + step - 1) / step;
   const unsigned seeds = getenv("SEEDS") ? atoi(getenv("SEEDS")) : 8;
   uint8_t(*blocks)[16] = malloc(nb * 16);
#pragma omp parallel for schedule(dynamic, 8)
   for (size_t i = 0; i < nb; i++) {
      float src[16][4], own[16][4];
      for (unsigned k = 0; k < 16; k++)
         for (unsigned c = 0; c < 4; c++) {
            const float v = t->hdr ? t->px[i * step][k][c] : powf(t->px[i * step][k][c] / 255, 2.2f);
            src[k][c] = fminf(_mesa_float_to_half(fminf(fmaxf(v, 0), 65504)), 0x7bff);
         }
      enc_bc6h((const float(*)[4])src, blocks[i]);
      for (unsigned k = 0; k < 16; k++) {
         float r[4];
         fetch_rgb_float_from_block(blocks[i], r, k, false);
         for (unsigned c = 0; c < 3; c++)
            own[k][c] = seen(r[c]) - seen(_mesa_half_to_float((uint16_t)src[k][c]));
      }
      way_block(&w[4], own, 3);
   }
   a4_u128 *made = made_by("bcn_bc6_astc", 0, blocks, 16, nb, 16);
   double worst = 0;
#pragma omp parallel for schedule(dynamic, 8) reduction(+ : hist[:256])
   for (size_t i = 0; i < nb; i++) {
      float px[16][4], ref[16][4], e[16][4];
      for (int k = 0; k < 16; k++) {
         fetch_rgb_float_from_block(blocks[i], ref[k], k, false);
         float o[3];
         rgb9e5(ref[k], o);
         for (unsigned c = 0; c < 3; c++) {
            px[k][c] = fit_half_to_lns(_mesa_float_to_half(ref[k][c]));
            e[k][c] = seen(o[c]) - seen(ref[k][c]);
         }
         px[k][3] = 0;
      }
      way_block(&w[0], e, 3);
      struct fit f = {0};
      double by[3] = {0};
      for (unsigned p = 0; p < 3; p++) {
         uint16_t d[16][4];
         if (p == 2 ? !made : !seeds)
            continue;
         if (p < 2)
            fit_best_hdr((const float(*)[4])px, p ? seeds : 0, &f);
         a4_decode(p == 2 ? made[i] : f.blk, A4_RAW16, d, NULL);
         for (unsigned k = 0; k < 16; k++)
            for (unsigned c = 0; c < 3; c++) {
               e[k][c] = seen(_mesa_half_to_float(a4_lns_to_half(d[k][c]))) - seen(ref[k][c]);
               by[p] += e[k][c] * e[k][c] * 65025;
            }
         way_block(&w[1 + p], e, 3);
      }
      if (seeds)
         hist[f.how]++;
      if (seeds && made && getenv("WORST"))
#pragma omp critical
         if (by[2] - by[0] > worst) {
            worst = by[2] - by[0];
            printf("   %s block %zu: %.1f, best %.1f:", t->name, i * step, by[2], by[0]);
            for (unsigned k = 0; k < 4; k++)
               printf(" 0x%08x", ((const uint32_t *)blocks[i])[k]);
            printf(" made");
            for (unsigned k = 0; k < 4; k++)
               printf(" 0x%08x", ((const uint32_t *)&made[i])[k]);
            printf("\n");
            uint16_t d[16][4];
            a4_decode(made[i], A4_RAW16, d, NULL);
            for (unsigned k = 0; k < 16 && getenv("TEXELS"); k++)
               printf("      %6.0f %6.0f %6.0f   %+6.0f %+6.0f %+6.0f\n", px[k][0] / 16, px[k][1] / 16, px[k][2] / 16,
                      (d[k][0] - px[k][0]) / 16, (d[k][1] - px[k][1]) / 16, (d[k][2] - px[k][2]) / 16);
         }
   }
   free(blocks), free(made);
}

static int
quality(const char *fmt, int n, char **files)
{
   lm_init();
   bcn2x_init();
   fit_init();
   fit_init_hdr();
   lm_astc_fp16_mode = 5;
   struct way w[8] = {{0}};
   unsigned long kinds[16] = {0}, hist[256] = {0};
   for (int i = 0; i < n; i++) {
      struct texture t;
      if (!load(files[i], &t))
         continue;
      if (!strncmp(fmt, "bc1", 3) && !t.bc3 && !t.hdr) {
         static const char *const nm[4] = {"today (partition search)", "reversible", "reversible, visible texels",
                                           "today, visible texels"};
         for (unsigned k = 0; k < 4; k++)
            w[k].name = nm[k];
         quality_bc1(&t, !strcmp(fmt, "bc1a"), w, kinds);
         for (unsigned k = 0; k < 4; k++)
            way_texture_done(&w[k], t.name);
      }
      if (!strcmp(fmt, "bc4") && !t.bc1 && !t.hdr) {
         static const char *const nm[4] = {"today (R8)", "reversible, FP16", "reversible, RGBA8", "blocks + EAC R11"};
         for (unsigned k = 0; k < 4; k++)
            w[k].name = nm[k];
         quality_bc4(&t, w, kinds);
         for (unsigned k = 0; k < 4; k++)
            way_texture_done(&w[k], t.name);
      }
      if (!strcmp(fmt, "bc5") && !t.hdr) {
         static const char *const nm[5] = {"today (RG8)", "blocks + EAC RG11", "blocks + ASTC, 5 levels",
                                           "blocks + ASTC, 6 levels", "blocks + ASTC, the better"};
         for (unsigned k = 0; k < 5; k++)
            w[k].name = nm[k];
         quality_bc5(&t, w);
         for (unsigned k = 0; k < 5; k++)
            way_texture_done(&w[k], t.name);
      }
      if ((!strcmp(fmt, "bc7") || ((!strcmp(fmt, "bc3") || !strcmp(fmt, "bc2")) && !t.bc1)) && !t.hdr) {
         static const char *const nm[6] = {"ASTC, one partition", "  the same, RGBA8", "ASTC, up to three", "  the same, RGBA8",
                                           "ASTC, the shader", "  the same, RGBA8"};
         const bool made = getenv("SPV"), thorough = !getenv("SEEDS") || atoi(getenv("SEEDS"));
         quality_astc(&t, fmt, w, hist);
         for (unsigned k = 0; k < 6; k++) {
            if (k < 4 ? thorough : made) {
               w[k].name = nm[k];
               way_texture_done(&w[k], t.name);
            }
         }
      }
      if (!strcmp(fmt, "bc6")) {
         static const char *const nm[5] = {"RGB9E5", "ASTC HDR, one partition", "ASTC HDR, up to two", "ASTC HDR, the shader", "BC6H against its source"};
         for (unsigned k = 0; k < 5; k++)
            w[k].name = nm[k];
         quality_bc6(&t, w, hist);
         for (unsigned k = 0; k < 5; k++)
            way_texture_done(&w[k], t.name);
      }
      free(t.px);
      free(t.blocks);
   }
   if (getenv("HIST"))
      for (unsigned k = 0; k < 256; k++)
         if (hist[k])
            printf("   %-32s %lu\n", (strcmp(fmt, "bc6") ? fit_layouts : fit_hdr_layouts)[k].name, hist[k]);
   for (unsigned k = 0; k < 256; k++)
      if (excess[k])
         printf("   more error: %-32s %.0f\n", fit_layouts[k].name, excess[k]);
   for (unsigned k = 0; k < 8; k++)
      way_print(&w[k]);
   if (!strncmp(fmt, "bc1", 3)) {
      double sum = 0;
      for (unsigned k = 0; k < BC1_KINDS; k++)
         sum += kinds[k];
      printf("  blocks: four %.2f %%, three %.2f, all black %.2f, black alone %.3f, black and others %.3f\n",
             100 * kinds[0] / sum, 100 * kinds[1] / sum, 100 * kinds[2] / sum, 100 * kinds[3] / sum, 100 * kinds[4] / sum);
   }
   if (!strcmp(fmt, "bc4")) {
      double sum = kinds[0] + kinds[1] + kinds[2] + kinds[3] + kinds[4];
      printf("  blocks: 8 levels %.2f %%, 20 %.2f, 32 (line) %.2f, 16 (two partitions) %.2f, with hidden indices %.2f\n",
             100 * kinds[0] / sum, 100 * kinds[1] / sum, 100 * kinds[2] / sum, 100 * kinds[3] / sum, 100 * kinds[4] / sum);
   }
   return 0;
}

/* how good the test encoders are: PSNR against the source, blocks per mode */
static int
encoders(int n, char **files)
{
   struct way w[5] = {{"BC1"}, {"BC4 (red)"}, {"BC7"}, {"BC6H (v/(1+v))"}, {"BC3 (BC1 four + BC4)"}};
   unsigned long m7[8] = {0}, m6[14] = {0};
   for (int f = 0; f < n; f++) {
      struct texture t;
      if (!load(files[f], &t))
         continue;
#pragma omp parallel for reduction(+ : m7[:8], m6[:14])
      for (size_t i = 0; i < (size_t)t.w * t.h; i++) {
         const float(*px)[4] = (const float(*)[4])t.px[i];
         float e[16][4], one[16];
         uint8_t b[16], o[4];
         if (t.hdr) {
            float h[16][4];
            for (unsigned k = 0; k < 16; k++)
               for (unsigned c = 0; c < 3; c++)
                  h[k][c] = _mesa_float_to_half(px[k][c]);
            enc_bc6h((const float(*)[4])h, b);
            m6[b[0] & 2 ? (((b[0] >> 1) & 0xe) | (b[0] & 1)) + 2 : b[0] & 3]++;
            for (int k = 0; k < 16; k++) {
               float r[4];
               fetch_rgb_float_from_block(b, r, k, false);
               for (unsigned c = 0; c < 3; c++)
                  e[k][c] = r[c] / (1 + r[c]) - px[k][c] / (1 + px[k][c]);
            }
            way_block(&w[3], e, 3);
            continue;
         }
         enc_bc1(px, false, false, b);
         for (int k = 0; k < 16; k++) {
            ref_s3tc_color(b, k, false, false, o);
            for (unsigned c = 0; c < 3; c++)
               e[k][c] = (o[c] - px[k][c]) / 255;
            one[k] = px[k][0];
         }
         way_block(&w[0], e, 3);
         enc_bc4(one, b);
         for (int k = 0; k < 16; k++)
            e[k][0] = ref_rgtc(b, k, false) - px[k][0] / 255;
         way_block(&w[1], e, 1);
         memset(b, 0, 16);
         enc_bc7(px, 0xff, b);
         m7[__builtin_ctz(b[0] | 256) & 7]++;
         for (int k = 0; k < 16; k++) {
            fetch_rgba_unorm_from_block(b, o, k);
            for (unsigned c = 0; c < 4; c++)
               e[k][c] = (o[c] - px[k][c]) / 255;
         }
         way_block(&w[2], e, 4);
      }
      for (unsigned k = 0; k < 5; k++)
         if (w[k].tex_n)
            way_texture_done(&w[k], t.name);
   }
   for (unsigned k = 0; k < 5; k++)
      way_print(&w[k]);
   printf("BC7 blocks per mode:");
   for (unsigned k = 0; k < 8; k++)
      printf(" %lu", m7[k]);
   printf("\nBC6H blocks per mode:");
   for (unsigned k = 0; k < 14; k++)
      printf(" %lu", m6[k]);
   printf("\n");
   return 0;
}

/* Any BC2, BC3, BC6H or BC7 block at all: the shader's must be a legal ASTC block
 * (an illegal one shows as magenta), and with SPV not far off. The errors are
 * those of random blocks, which have nothing in common with textures.
 */
static int
legal(const char *fmt, unsigned long millions)
{
   char name[32];
   snprintf(name, sizeof(name), "bcn_%s_astc", fmt);
   const bool hdr = !strcmp(fmt, "bc6");
   unsigned long bad = 0, n = 0;
   double sum = 0;
   const size_t nb = 1 << 20;
   uint64_t(*b)[2] = malloc(nb * 16);
   for (unsigned long r = 0; r < millions; r++) {
      for (size_t i = 0; i < nb; i++) {
         const uint64_t k = r << 20 | i, m = mix(3 * k + 2);
         b[i][0] = mix(3 * k), b[i][1] = mix(3 * k + 1);
         /* half of them with structure: bytes that are 0 or 255, or the same */
         if (m & 1)
            for (unsigned j = 0; j < 16; j++) {
               const unsigned what = m >> (2 + 3 * j) & 7;
               if (what < 3)
                  ((uint8_t *)b[i])[j] = what == 0 ? 0 : what == 1 ? 255 : ((uint8_t *)b[i])[j & 1];
            }
         if (!strcmp(fmt, "bc7") && m & 2) /* every mode as often */
            ((uint8_t *)b[i])[0] = 1u << (m >> 60 & 7) | (((uint8_t *)b[i])[0] & -(2u << (m >> 60 & 7)));
      }
      a4_u128 *made = made_by(name, 0, b, 16, nb, 16);
      if (!made)
         return printf("SPV=<directory> is missing\n"), 1;
#pragma omp parallel for reduction(+ : bad, sum, n)
      for (size_t i = 0; i < nb; i++) {
         uint16_t d[16][4];
         float px[16][4];
         if (!a4_decode(made[i], A4_RAW16, d, NULL)) {
            if (!bad++)
               printf("   illegal: %016lx %016lx\n", b[i][0], b[i][1]);
            continue;
         }
         n++;
         if (hdr) {
            for (int k = 0; k < 16; k++) {
               fetch_rgb_float_from_block((const uint8_t *)b[i], px[k], k, false);
               for (unsigned c = 0; c < 3; c++) {
                  const double e = seen(_mesa_half_to_float(a4_lns_to_half(d[k][c]))) - seen(px[k][c]);
                  sum += e * e / 48;
               }
            }
         } else {
            for (int k = 0; k < 16; k++) {
               if (!strcmp(fmt, "bc7")) {
                  uint8_t o[4];
                  fetch_rgba_unorm_from_block((const uint8_t *)b[i], o, k);
                  for (unsigned c = 0; c < 4; c++)
                     px[k][c] = o[c];
               } else {
                  uint8_t o[4];
                  ref_s3tc_color((const uint8_t *)b[i] + 8, k, true, true, o);
                  for (unsigned c = 0; c < 3; c++)
                     px[k][c] = o[c];
                  px[k][3] = !strcmp(fmt, "bc2") ? (((const uint8_t *)b[i])[k / 2] >> (k % 2 * 4) & 15) * 17
                                                 : ref_rgtc((const uint8_t *)b[i], k, false) * 255;
               }
               for (unsigned c = 0; c < 4; c++)
                  sum += pow(d[k][c] / 65535.0 - px[k][c] / 255, 2) / 64;
            }
         }
      }
      free(made);
   }
   free(b);
   printf("%s: %lu random blocks, %lu illegal, %.2f dB\n", fmt, millions << 20, bad, -10 * log10(sum / n));
   return bad != 0;
}

int
main(int argc, char **argv)
{
   bcn2x_init();
   if (argc > 1 && !strcmp(argv[1], "proof-bc1"))
      return proof_bc1(argc > 2 ? atol(argv[2]) : 100);
   if (argc > 1 && !strcmp(argv[1], "proof-bc4"))
      return proof_bc4(argc > 2 ? strtoul(argv[2], NULL, 10) : 100);
   if (argc > 2 && !strcmp(argv[1], "legal"))
      return legal(argv[2], argc > 3 ? strtoul(argv[3], NULL, 10) : 4);
   if (argc > 3 && !strcmp(argv[1], "quality"))
      return quality(argv[2], argc - 3, argv + 3);
   if (argc > 4 && !strcmp(argv[1], "blocks"))
      return write_blocks(argv[2], argv[3], argc - 4, argv + 4);
   if (argc > 2 && !strcmp(argv[1], "encoders"))
      return encoders(argc - 2, argv + 2);
   return 1;
}

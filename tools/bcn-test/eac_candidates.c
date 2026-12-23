/*
 * docs/BCN-2X.md, step 3: writes bcn_eac_tables.h, what bcn_eac.comp tries for
 * a BC4 channel. Our own code, needs nothing but a C compiler:
 *   gcc -O3 -march=native -fopenmp -o eac_candidates eac_candidates.c -lm
 *   ./eac_candidates > build/mesa/src/vulkan/runtime/bcn/bcn_eac_tables.h
 *
 * The values of a BC4 block are evenly spaced, so which EAC table, multiplier
 * and base fit them depends on little more than how far the ends are apart.
 * For each distance, and for eight and for six values, every combination is
 * tried on random blocks (slopes, curves, edges, noise). The one with the
 * least error over all of them comes first, then the one that takes most of
 * what is left, and so on.
 */

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define KEEP 8
#define BLOCKS 1024

static const int mags[16][4] = {{2, 5, 8, 14}, {2, 6, 9, 12}, {1, 4, 7, 12}, {1, 3, 5, 12}, {2, 5, 7, 11}, {2, 6, 8, 10},
                                {3, 6, 7, 10}, {2, 4, 7, 10}, {1, 5, 7, 9},  {1, 4, 7, 9},  {1, 3, 7, 9},  {1, 4, 6, 9},
                                {2, 3, 6, 9},  {0, 1, 2, 9},  {3, 5, 7, 8},  {2, 4, 6, 8}};
static const float unit = 2047.0f / 255;

static uint64_t
mix(uint64_t x) /* splitmix64 */
{
   x += 0x9e3779b97f4a7c15ull;
   x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
   x = (x ^ (x >> 27)) * 0x94d049bb133111ebull;
   return x ^ (x >> 31);
}

static float
gauss(uint64_t *y)
{
   float s = 0;
   for (int i = 0; i < 4; i++) {
      *y = mix(*y);
      s += (*y >> 20 & 0xffff) / 65536.0f;
   }
   return (s - 2) * 1.7f;
}

/* how many texels of a random block have each of nv values */
static void
random_block(uint64_t seed, int nv, uint8_t n[8])
{
   uint64_t y = mix(seed);
   memset(n, 0, 8);
   if (seed & 1) { /* around one value */
      const float at = (nv - 1) * ((y & 255) / 255.0f), width = .7f + (y >> 8 & 255) / 255.0f * nv * .8f;
      int left = 14;
      n[0] = n[nv - 1] = 1;
      while (left) {
         y = mix(y);
         const int k = (y & 0xffff) % nv;
         if ((y >> 20 & 0xffff) / 65536.0f < expf(-(k - at) * (k - at) / (2 * width * width)) + .05f)
            n[k]++, left--;
      }
      return;
   }
   const float gx = gauss(&y), gy = gauss(&y), c = gauss(&y) * .4f, qx = gauss(&y) * .3f, qy = gauss(&y) * .3f;
   float edge = 0, at = 0, v[16], lo = 1e9f, hi = -1e9f;
   y = mix(y);
   if (y >> 60 < 4)
      edge = gauss(&y) * 4, at = gauss(&y);
   y = mix(y);
   float noise = (y >> 40 & 255) / 255.0f;
   noise *= noise * 2;
   for (int t = 0; t < 16; t++) {
      const float X = (t & 3) - 1.5f, Y = (t >> 2) - 1.5f;
      v[t] = gx * X + gy * Y + c * X * Y + qx * X * X + qy * Y * Y + noise * gauss(&y) + (gx * Y - gy * X > at ? edge : 0);
      lo = fminf(lo, v[t]), hi = fmaxf(hi, v[t]);
   }
   for (int t = 0; t < 16; t++)
      n[(int)((v[t] - lo) / (hi - lo + 1e-6f) * (nv - 1) + .5f)]++;
}

/* the error with the nearest magnitudes around `from`, after the base moved to
 * where they fit best: what the shader computes
 */
static float
error(const float v[8], const uint8_t n[8], int nv, int t, int m, float from)
{
   const float step = m ? 8 * m : 1;
   float sum = 0, mean = 0;
   for (int i = 0; i < nv; i++) {
      const float x = v[i] - from, a = fabsf(x) / step;
      int k = 0;
      while (k < 3 && a > (mags[t][k] + mags[t][k + 1] + 1) * .5f)
         k++;
      const float e = fabsf(x) - (mags[t][k] + .5f) * step;
      sum += n[i] * e * e, mean += n[i] * (x < 0 ? -e : e);
   }
   mean /= 16;
   const float at = from + step / 2 - 4 + mean, q = fminf(fmaxf(floorf(at / 8 + .5f), 0), 255), off = q * 8 - at;
   return sum + 16 * (off * off - mean * mean);
}

int
main(void)
{
   static uint32_t row[2][256][3];
#pragma omp parallel for schedule(dynamic, 1) collapse(2)
   for (int six = 0; six < 2; six++)
      for (int range = 1; range < 256; range++) {
         static __thread float e[16 * 4 * 16][BLOCKS];
         struct {
            uint8_t t, m;
            int8_t q;
         } c[16 * 4 * 16];
         const int nv = six ? 6 : 8;
         float v[BLOCKS][8], mid[BLOCKS], left[BLOCKS];
         uint8_t n[BLOCKS][8];
         int nc = 0;
         for (int s = 0; s < BLOCKS; s++) {
            const uint64_t x = mix(((uint64_t)six << 40 | (uint64_t)range << 20 | s) * 77);
            const int r0 = (x & 0xffff) % (256 - range);
            for (int i = 0; i < nv; i++)
               v[s][i] = unit * (r0 + (float)range * i / (nv - 1));
            mid[s] = unit * (r0 + range * .5f), left[s] = 1e9f;
            random_block(x, nv, n[s]);
         }
         for (int t = 0; t < 16; t++) {
            const int fit = (int)(range * unit / (8 * (2 * mags[t][3] + 1)));
            for (int m = fit; m < fit + 4 && m < 16; m++)
               for (int q = -8; q < 8; q++, nc++) {
                  const float half = (m ? 4 * m : .5f) - 4;
                  c[nc].t = t, c[nc].m = m, c[nc].q = q;
                  for (int s = 0; s < BLOCKS; s++) {
                     const float base = floorf((mid[s] + half) / 8 + .5f) + q;
                     e[nc][s] = base < 0 || base > 255 ? 1e9f : error(v[s], n[s], nv, t, m, base * 8 - half);
                  }
               }
         }
         for (int k = 0; k < KEEP; k++) {
            int best = 0;
            float least = 1e30f;
            for (int i = 0; i < nc; i++) {
               float sum = 0;
               for (int s = 0; s < BLOCKS; s++)
                  sum += fminf(left[s], e[i][s]);
               if (sum < least)
                  least = sum, best = i;
            }
            for (int s = 0; s < BLOCKS; s++)
               left[s] = fminf(left[s], e[best][s]);
            const uint32_t w = c[best].t | c[best].m << 4 | (c[best].q + 8) << 8, at = 12 * k;
            row[six][range][at / 32] |= w << at % 32;
            if (at % 32 > 20)
               row[six][range][at / 32 + 1] |= w >> (32 - at % 32);
         }
      }

   printf("/* Generated by tools/bcn-test/eac_candidates.c of the repository this patch is\n"
          " * from: what to try for a BC4 channel in EAC, by the distance of its ends.\n"
          " * Row 0..255: eight values, 256..511: six values without the fixed 0 and 1.\n"
          " * A row has %d candidates of 12 bits, the best first: table, multiplier, and\n"
          " * the base (+ 8) from where the middle of the values is.\n"
          " */\nconst uint bcn_eac_candidates[%d] = uint[](\n", KEEP, 2 * 256 * 3);
   for (int i = 0; i < 2 * 256; i++)
      printf("   0x%08xu, 0x%08xu, 0x%08xu%s\n", row[i >> 8][i & 255][0], row[i >> 8][i & 255][1], row[i >> 8][i & 255][2],
             i == 511 ? ");" : ",");
   return 0;
}

/*
 * docs/BCN-2X.md: finds an ASTC 4x4 block for 16 texels by trying one layout
 * after the other, each fitted by least squares. Our own test code, slow and
 * thorough: it says how good "blocks + ASTC" can get, the shaders aim at it.
 */

#ifndef ASTC_FIT_H
#define ASTC_FIT_H

#include "astc4x4.h"

struct fit {
   a4_u128 blk;
   float err; /* sum of squares, texels in 0..255 */
   uint16_t how;
};

/* the ends of the channels in `chs` for the texels in `in`, from the texels
 * alone: along their main direction
 */
static void
fit_start(const float px[16][4], unsigned in, unsigned chs, float e[2][4])
{
   float m[4] = {0}, cov[4][4] = {{0}}, d[4] = {0}, big = -1;
   const float n = __builtin_popcount(in);
   for (unsigned c = 0; c < 4; c++)
      for (unsigned t = 0; t < 16; t++)
         m[c] += in >> t & 1 ? px[t][c] / n : 0;
   for (unsigned a = 0; a < 4; a++)
      for (unsigned b = 0; b < 4; b++)
         for (unsigned t = 0; t < 16; t++)
            if (chs >> a & 1 && chs >> b & 1 && in >> t & 1)
               cov[a][b] += (px[t][a] - m[a]) * (px[t][b] - m[b]);
   for (unsigned a = 0; a < 4; a++)
      if (cov[a][a] > big)
         big = cov[a][a], memcpy(d, cov[a], sizeof(d));
   for (unsigned it = 0; it < 6; it++) {
      float v[4] = {0}, l = 0;
      for (unsigned a = 0; a < 4; a++) {
         for (unsigned b = 0; b < 4; b++)
            v[a] += cov[a][b] * d[b];
         l += v[a] * v[a];
      }
      if (l < 1e-12f)
         break;
      l = 1 / sqrtf(l);
      for (unsigned a = 0; a < 4; a++)
         d[a] = v[a] * l;
   }
   float t0 = 0, t1 = 0;
   for (unsigned t = 0; t < 16; t++) {
      float p = 0;
      if (!(in >> t & 1))
         continue;
      for (unsigned a = 0; a < 4; a++)
         p += (px[t][a] - m[a]) * d[a];
      t0 = fminf(t0, p), t1 = fmaxf(t1, p);
   }
   for (unsigned a = 0; a < 4; a++)
      if (chs >> a & 1)
         e[0][a] = m[a] + t0 * d[a], e[1][a] = m[a] + t1 * d[a];
}

static float
fit_err(const float px[16][4], const uint16_t d[16][4])
{
   float e = 0;
   for (unsigned t = 0; t < 16; t++)
      for (unsigned c = 0; c < 4; c++) {
         const float x = d[t][c] / 257.0f - px[t][c];
         e += x * x;
      }
   return e;
}

static inline unsigned
fit_near(unsigned cr, float v)
{
   return a4_near_c[cr][v <= 0 ? 0 : v >= 255 ? 255 : (int)(v + 0.5f)];
}

/* Tries layout l (CEM 8, 10 and 12) with this pattern. start: ends to begin
 * with per partition, or NULL
 */
static void
fit_try(const float px[16][4], const struct a4_layout *l, unsigned seed, unsigned ccs, const float (*start)[2][4],
        unsigned rounds, unsigned how, struct fit *best)
{
   const unsigned nl = 1u << a4_ranges[l->wrange].bits << 0, levels = nl * (a4_ranges[l->wrange].trit    ? 3
                                                                            : a4_ranges[l->wrange].quint ? 5
                                                                                                         : 1);
   uint8_t code[18], w[32] = {0};
   float e[4][2][4];
   unsigned in[4] = {0};
   for (unsigned t = 0; t < 16; t++)
      in[l->parts > 1 ? a4_pat[l->parts - 2][seed] >> (2 * t) & 3 : 0] |= 1u << t;
   for (unsigned p = 0; p < l->parts; p++) {
      if (!in[p]) {
         memset(e[p], 0, sizeof(e[p]));
         continue;
      }
      const unsigned chs = l->cem[p] == 8 ? 7 : 15;
      if (start) {
         memcpy(e[p], start[p], sizeof(e[p]));
      } else {
         if (l->dual)
            fit_start(px, in[p], chs & (1u << ccs), e[p]);
         fit_start(px, in[p], l->dual ? chs & ~(1u << ccs) : chs, e[p]);
      }
   }
   for (unsigned r = 0; r < rounds; r++) {
      unsigned pos = 0;
      float q[4][2][4];
      for (unsigned p = 0; p < l->parts; p++) {
         uint8_t *c = code + pos;
         pos += a4_cem_vals(l->cem[p]);
         const unsigned cr = l->crange;
         if (l->cem[p] == 10) {
            /* e0 = s * e1: the line through black */
            float dot = 0, len = 0;
            for (unsigned k = 0; k < 3; k++) {
               const float x = fmaxf(e[p][1][k], 0);
               dot += e[p][0][k] * x, len += x * x;
            }
            float s = len > 0 ? dot / len : 0;
            if (s > 1) { /* the other end is the brighter one */
               for (unsigned k = 0; k < 4; k++) {
                  const float x = e[p][0][k];
                  e[p][0][k] = e[p][1][k], e[p][1][k] = x;
               }
               s = 1 / s;
            }
            for (unsigned k = 0; k < 3; k++)
               c[k] = fit_near(cr, e[p][1][k]);
            c[3] = fit_near(cr, s * 256), c[4] = fit_near(cr, e[p][0][3]), c[5] = fit_near(cr, e[p][1][3]);
         } else {
            const unsigned nc = l->cem[p] == 8 ? 3 : 4;
            unsigned s0 = 0, s1 = 0;
            for (unsigned k = 0; k < nc; k++) {
               c[2 * k] = fit_near(cr, e[p][0][k]), c[2 * k + 1] = fit_near(cr, e[p][1][k]);
               if (k < 3)
                  s0 += a4_unq_c[cr][c[2 * k]], s1 += a4_unq_c[cr][c[2 * k + 1]];
            }
            if (s1 < s0) /* or blue contraction fires */
               for (unsigned k = 0; k < nc; k++) {
                  const uint8_t x = c[2 * k];
                  c[2 * k] = c[2 * k + 1], c[2 * k + 1] = x;
               }
         }
         int e0[4], e1[4];
         uint8_t v[8];
         for (unsigned k = 0; k < a4_cem_vals(l->cem[p]); k++)
            v[k] = a4_unq_c[cr][c[k]];
         a4_endpoints(l->cem[p], v, e0, e1);
         for (unsigned k = 0; k < 4; k++)
            q[p][0][k] = e0[k], q[p][1][k] = e1[k];
      }
      /* the nearest level for each texel and plane */
      for (unsigned p = 0; p < l->parts; p++)
         for (unsigned plane = 0; plane <= (unsigned)l->dual; plane++) {
            float len = 0;
            const unsigned chs = !l->dual ? 15 : plane ? 1u << ccs : 15 & ~(1u << ccs);
            for (unsigned k = 0; k < 4; k++)
               len += chs >> k & 1 ? (q[p][1][k] - q[p][0][k]) * (q[p][1][k] - q[p][0][k]) : 0;
            for (unsigned t = 0; t < 16; t++) {
               if (!(in[p] >> t & 1))
                  continue;
               float d = 0, bd = 1e30f;
               for (unsigned k = 0; k < 4; k++)
                  d += chs >> k & 1 ? (px[t][k] - q[p][0][k]) * (q[p][1][k] - q[p][0][k]) : 0;
               d = len > 0 ? 64 * d / len : 0;
               for (unsigned j = 0; j < levels; j++) {
                  const float x = fabsf(a4_unq_w[l->wrange][j] - d);
                  if (x < bd)
                     bd = x, w[l->dual ? 2 * t + plane : t] = j;
               }
            }
         }
      const a4_u128 blk = a4_write(l, seed, ccs, code, w, 0);
      uint16_t d[16][4];
      a4_decode(blk, A4_RAW16, d, NULL);
      const float err = fit_err(px, d);
      if (err < best->err)
         best->err = err, best->blk = blk, best->how = how;
      /* better ends for these levels */
      for (unsigned p = 0; p < l->parts; p++)
         for (unsigned plane = 0; plane <= (unsigned)l->dual; plane++) {
            float a = 0, b = 0, c = 0, x[4] = {0}, y[4] = {0};
            for (unsigned t = 0; t < 16; t++) {
               if (!(in[p] >> t & 1))
                  continue;
               const float u = a4_unq_w[l->wrange][w[l->dual ? 2 * t + plane : t]] / 64.0f, v = 1 - u;
               a += v * v, b += v * u, c += u * u;
               for (unsigned k = 0; k < 4; k++)
                  x[k] += v * px[t][k], y[k] += u * px[t][k];
            }
            const float det = a * c - b * b;
            for (unsigned k = 0; k < 4; k++) {
               if (l->dual && (k == ccs) != plane)
                  continue;
               if (det > 1e-3f)
                  e[p][0][k] = (x[k] * c - y[k] * b) / det, e[p][1][k] = (y[k] * a - x[k] * b) / det;
               else
                  e[p][0][k] = q[p][0][k], e[p][1][k] = q[p][1][k];
            }
         }
   }
}

/* the layouts worth trying, and their names */
struct fit_layout {
   struct a4_layout l;
   int ccs; /* of a dual plane, or -1 */
   char name[32];
};
static struct fit_layout fit_layouts[256];
static unsigned fit_nlayouts;

static void
fit_init(void)
{
   static const uint8_t cems[][4] = {{8}, {12}, {10}, {8, 8}, {12, 12}, {8, 12}, {12, 8}, {10, 10}, {8, 10}, {10, 8}, {8, 8, 8}, {12, 12, 12}};
   for (unsigned c = 0; c < sizeof(cems) / 4; c++)
      for (unsigned wr = 0; wr < A4_WEIGHT_RANGES; wr++)
         for (int ccs = -1; ccs < 4; ccs++) {
            const unsigned parts = c < 3 ? 1 : c < 10 ? 2 : 3;
            if (ccs >= 0 && (parts > 1 || (cems[c][0] == 8 && ccs == 3)))
               continue;
            struct fit_layout *f = &fit_layouts[fit_nlayouts];
            memset(f, 0, sizeof(*f));
            f->l.wrange = wr, f->l.dual = ccs >= 0, f->l.parts = parts, f->ccs = ccs;
            memcpy(f->l.cem, cems[c], 4);
            if (!a4_layout_init(&f->l))
               continue;
            const struct a4_range *r = &a4_ranges[wr];
            snprintf(f->name, sizeof(f->name), "%up cem %u+%u w%u%s c%u", parts, cems[c][0], parts > 1 ? cems[c][1] : 0,
                     (r->trit ? 3 : r->quint ? 5 : 1) << r->bits, ccs < 0 ? "" : ccs == 3 ? " dual a" : " dual rgb", f->l.crange);
            /* ONLY=",1:8:w4,1:12:w4a,2:8:w3,": these layouts alone */
            char id[32];
            snprintf(id, sizeof(id), ",%u:%u:w%u%s,", parts, cems[c][0], (r->trit ? 3 : r->quint ? 5 : 1) << r->bits, ccs < 0 ? "" : ccs == 3 ? "a" : "c");
            fit_nlayouts += !getenv("ONLY") || strstr(getenv("ONLY"), id) != NULL;
         }
}

/* Every layout; two and three partitions with the `seeds` patterns that leave
 * the least beside a line each
 */
static void
fit_best(const float px[16][4], unsigned seeds, struct fit *best)
{
   bool opaque = true, flat = true;
   for (unsigned t = 0; t < 16; t++)
      opaque &= px[t][3] >= 254.99f, flat &= px[t][3] == px[0][3];
   best->err = 1e30f;
   for (unsigned i = 0; i < fit_nlayouts; i++) {
      const struct fit_layout *f = &fit_layouts[i];
      if (f->l.parts > 1 || (f->l.cem[0] == 8 && !opaque) || (f->l.cem[0] == 12 && opaque) || (f->ccs == 3 && flat))
         continue;
      fit_try(px, &f->l, 0, f->ccs < 0 ? 0 : f->ccs, NULL, 4, i, best);
   }
   if (!seeds)
      return;
   for (unsigned parts = 2; parts <= 3; parts++) {
      /* what the covariances leave: total - along the main direction */
      float cost[1024];
      static __thread struct {
         float n, s[4], q[4][4];
      } sum;
      for (unsigned s = 0; s < 1024; s++) {
         cost[s] = 0;
         for (unsigned p = 0; p < parts; p++) {
            memset(&sum, 0, sizeof(sum));
            for (unsigned t = 0; t < 16; t++) {
               if ((a4_pat[parts - 2][s] >> (2 * t) & 3) != p)
                  continue;
               sum.n++;
               for (unsigned a = 0; a < 4; a++) {
                  sum.s[a] += px[t][a];
                  for (unsigned b = 0; b < 4; b++)
                     sum.q[a][b] += px[t][a] * px[t][b];
               }
            }
            if (sum.n < 2)
               continue;
            float tr = 0, d[4] = {0}, big = -1, l = 0;
            for (unsigned a = 0; a < 4; a++) {
               for (unsigned b = 0; b < 4; b++)
                  sum.q[a][b] -= sum.s[a] * sum.s[b] / sum.n;
               tr += sum.q[a][a];
               if (sum.q[a][a] > big)
                  big = sum.q[a][a], memcpy(d, sum.q[a], sizeof(d));
            }
            for (unsigned it = 0; it < 3; it++) {
               float v[4] = {0};
               l = 0;
               for (unsigned a = 0; a < 4; a++) {
                  for (unsigned b = 0; b < 4; b++)
                     v[a] += sum.q[a][b] * d[b];
                  l += v[a] * v[a];
               }
               l = sqrtf(l);
               if (l < 1e-6f)
                  break;
               for (unsigned a = 0; a < 4; a++)
                  d[a] = v[a] / l;
            }
            /* beside the line, and a level apart on it */
            cost[s] += fmaxf(tr - l, 0) + l * 0.02f;
         }
      }
      for (unsigned k = 0; k < seeds; k++) {
         unsigned s = 0;
         for (unsigned j = 1; j < 1024; j++)
            if (cost[j] < cost[s])
               s = j;
         cost[s] = 1e30f;
         for (unsigned i = 0; i < fit_nlayouts; i++) {
            const struct fit_layout *f = &fit_layouts[i];
            if (f->l.parts == parts && (opaque ? f->l.cem[0] == 8 && f->l.cem[1] == 8 : true))
               fit_try(px, &f->l, s, 0, NULL, 3, i, best);
         }
      }
   }
}

/* ---- HDR: ends of 12 bits, texels as ASTC's 16-bit logarithms ------------------ */

/* the bits of a half float (0..0x7bff) to ASTC's logarithm, in the middle of
 * what gives that half
 */
static float
fit_half_to_lns(unsigned h)
{
   const float m = (h & 1023) * 8 + 3.5f;
   const float x = m < 1536 ? m / 3 : m < 5632 ? (m + 512) / 4 : (m + 2048) / 5;
   return (h >> 10) * 2048.0f + x;
}

/* What a screen shows of a light value, 0..1: tone mapped, and with its gamma */
static inline double
seen(double v)
{
   v = v > 0 ? v / (1 + v) : 0;
   return v <= 0.0031308 ? 12.92 * v : 1.055 * pow(v, 1 / 2.4) - 0.055;
}

/* how much a step of the logarithm changes that, squared, scaled so that 1.0 has 1:
 * black next to light must not cost the light
 */
static float
fit_hdr_weight(float lns)
{
   const float v = exp2f(lns / 2048 - 15), d = (float)(seen(v * 1.01f) - seen(v * 0.99f)) / (1.055f * 0.7491535f * 0.005f / 2.4f);
   return d * d + 1e-4f;
}

static inline float
fit_tone(float lns)
{
   return 255 * (float)seen(exp2f(lns / 2048 - 15));
}

static float
fit_ends_err(unsigned cem, unsigned cr, const uint8_t *code, const float e[2][4])
{
   float wt[2][3];
   for (unsigned k = 0; k < 6; k++)
      wt[k / 3][k % 3] = fit_hdr_weight(e[k / 3][k % 3] * 16);
   uint8_t v[8];
   int q0[4], q1[4];
   float err = 0;
   for (unsigned i = 0; i < a4_cem_vals(cem); i++)
      v[i] = a4_unq_c[cr][code[i]];
   a4_endpoints(cem, v, q0, q1);
   for (unsigned k = 0; k < 3; k++)
      err += wt[0][k] * (q0[k] - e[0][k]) * (q0[k] - e[0][k]) + wt[1][k] * (q1[k] - e[1][k]) * (q1[k] - e[1][k]);
   return err;
}

static inline int
fit_round(float v, int lo, int hi)
{
   const int i = (int)floorf(v + 0.5f);
   return i < lo ? lo : i > hi ? hi : i;
}

/* codes for the ends e (0..4095), every sub-mode tried */
static void
fit_hdr_ends(unsigned cem, unsigned cr, const float e[2][4], uint8_t *code)
{
   float best = 1e30f;
   if (cem == 11) {
      for (unsigned maj = 0; maj < 4; maj++)
         for (unsigned mode = 0; mode < 8; mode++) {
            int v[6];
            if (maj == 3) {
               if (mode)
                  break;
               for (unsigned k = 0; k < 2; k++) {
                  v[k] = fit_round(e[k][0] / 16, 0, 255), v[2 + k] = fit_round(e[k][1] / 16, 0, 255);
                  v[4 + k] = 128 | fit_round(e[k][2] / 32, 0, 127);
               }
            } else {
               static const uint8_t abits[8] = {9, 9, 10, 10, 11, 11, 12, 12}, bbits[8] = {7, 8, 6, 7, 8, 6, 7, 6},
                                    cbits[8] = {6, 6, 7, 7, 6, 8, 7, 7}, dbits[8] = {7, 6, 7, 6, 5, 6, 5, 6};
               const unsigned i1 = maj == 1 ? 0 : 1, i2 = maj == 2 ? 0 : 2;
               const float s = 1 << ((mode >> 1) ^ 3);
               const int a = fit_round(e[1][maj] / s, 0, (1 << abits[mode]) - 1);
               const int b0 = fit_round(a - e[1][i1] / s, 0, (1 << bbits[mode]) - 1),
                         b1 = fit_round(a - e[1][i2] / s, 0, (1 << bbits[mode]) - 1),
                         c = fit_round(a - e[0][maj] / s, 0, (1 << cbits[mode]) - 1), dm = 1 << (dbits[mode] - 1);
               const int d0 = fit_round(a - b0 - c - e[0][i1] / s, -dm, dm - 1),
                         d1 = fit_round(a - b1 - c - e[0][i2] / s, -dm, dm - 1);
               const unsigned o = 1u << mode;
               int x0 = 0, x1 = 0, x2 = 0, x3 = 0, x4 = 0, x5 = 0;
               x4 = d0 >> 5 & 1, x5 = d1 >> 5 & 1, x2 = d0 >> 6 & 1, x3 = d1 >> 6 & 1;
               if (o & 0xa4) x0 = a >> 9 & 1;
               if (o & 0x08) x2 = a >> 9 & 1;
               if (o & 0x50) x4 = a >> 9 & 1, x5 = a >> 10 & 1;
               if (o & 0xa0) x1 = a >> 10 & 1;
               if (o & 0xc0) x2 = a >> 11 & 1;
               if (o & 0x04) x1 = c >> 6 & 1;
               if (o & 0xe8) x3 = c >> 6 & 1;
               if (o & 0x20) x2 = c >> 7 & 1;
               if (o & 0x5b) x0 = b0 >> 6 & 1, x1 = b1 >> 6 & 1;
               if (o & 0x12) x2 = b0 >> 7 & 1, x3 = b1 >> 7 & 1;
               v[0] = a & 255;
               v[1] = (mode & 1) << 7 | (a >> 8 & 1) << 6 | (c & 63);
               v[2] = (mode >> 1 & 1) << 7 | x0 << 6 | (b0 & 63);
               v[3] = (mode >> 2 & 1) << 7 | x1 << 6 | (b1 & 63);
               v[4] = (maj & 1) << 7 | x2 << 6 | x4 << 5 | (d0 & 31);
               v[5] = (maj >> 1) << 7 | x3 << 6 | x5 << 5 | (d1 & 31);
            }
            uint8_t c[6];
            for (unsigned i = 0; i < 6; i++)
               c[i] = a4_near_c[cr][v[i]];
            const float err = fit_ends_err(11, cr, c, e);
            if (err < best)
               best = err, memcpy(code, c, 6);
         }
      return;
   }
   /* CEM 7: e1, and e0 = e1 - s in every channel */
   for (unsigned maj = 0; maj < 3; maj++)
      for (unsigned mode = 0; mode < 6; mode++) {
         static const uint8_t rb[6] = {11, 11, 10, 9, 8, 7}, gb[6] = {5, 6, 5, 6, 7, 7}, sb[6] = {7, 5, 8, 7, 6, 7},
                              sh[6] = {1, 1, 2, 3, 4, 5};
         if (mode == 5 && maj)
            continue;
         const unsigned i1 = maj == 1 ? 0 : 1, i2 = maj == 2 ? 0 : 2;
         const float d = 1 << sh[mode], sc = ((e[1][0] - e[0][0]) + (e[1][1] - e[0][1]) + (e[1][2] - e[0][2])) / 3;
         const int r = fit_round(e[1][maj] / d, 0, (1 << rb[mode]) - 1), gm = (1 << gb[mode]) - 1;
         const int g = fit_round(mode == 5 ? e[1][1] / d : r - e[1][i1] / d, 0, gm),
                   b = fit_round(mode == 5 ? e[1][2] / d : r - e[1][i2] / d, 0, gm),
                   s = fit_round(sc / d, 0, (1 << sb[mode]) - 1);
         const unsigned o = 1u << mode, mv = mode == 5 ? 15 : mode == 4 ? 12 | maj : maj << 2 | mode;
         int x[7] = {0};
         if (o & 0x30) x[0] = g >> 6 & 1, x[2] = b >> 6 & 1;
         if (o & 0x3a) x[1] = g >> 5 & 1, x[3] = b >> 5 & 1;
         if (o & 0x3d) x[6] = s >> 5 & 1;
         if (o & 0x2d) x[5] = s >> 6 & 1;
         if (o & 0x04) x[4] = s >> 7 & 1;
         if (o & 0x3b) x[4] = r >> 6 & 1;
         if (o & 0x04) x[3] = r >> 6 & 1;
         if (o & 0x10) x[5] = r >> 7 & 1;
         if (o & 0x0f) x[2] = r >> 7 & 1;
         if (o & 0x05) x[1] = r >> 8 & 1;
         if (o & 0x0a) x[0] = r >> 8 & 1;
         if (o & 0x05) x[0] = r >> 9 & 1;
         if (o & 0x02) x[6] = r >> 9 & 1;
         if (o & 0x01) x[3] = r >> 10 & 1;
         if (o & 0x02) x[5] = r >> 10 & 1;
         const int v[4] = {(mv & 3) << 6 | (r & 63), (mv >> 2 & 1) << 7 | x[0] << 6 | x[1] << 5 | (g & 31),
                           (mv >> 3) << 7 | x[2] << 6 | x[3] << 5 | (b & 31), x[4] << 7 | x[5] << 6 | x[6] << 5 | (s & 31)};
         uint8_t c[4];
         for (unsigned i = 0; i < 4; i++)
            c[i] = a4_near_c[cr][v[i]];
         const float err = fit_ends_err(7, cr, c, e);
         if (err < best)
            best = err, memcpy(code, c, 4);
      }
}

/* px: logarithms, 0..65535 */
static void
fit_try_hdr(const float px[16][4], const struct a4_layout *l, unsigned seed, unsigned ccs, unsigned rounds, unsigned how,
            struct fit *best)
{
   const unsigned levels = (a4_ranges[l->wrange].trit ? 3 : a4_ranges[l->wrange].quint ? 5 : 1) << a4_ranges[l->wrange].bits;
   uint8_t code[18], w[32] = {0};
   float e[4][2][4] = {{{0}}};
   unsigned in[4] = {0};
   float wt[16][3];
   float want[16][3];
   for (unsigned t = 0; t < 16; t++)
      for (unsigned k = 0; k < 3; k++)
         wt[t][k] = fit_hdr_weight(px[t][k]), want[t][k] = fit_tone(px[t][k]);
   for (unsigned t = 0; t < 16; t++)
      in[l->parts > 1 ? a4_pat[l->parts - 2][seed] >> (2 * t) & 3 : 0] |= 1u << t;
   for (unsigned p = 0; p < l->parts; p++) {
      if (!in[p])
         continue;
      if (l->dual)
         fit_start(px, in[p], 1u << ccs, e[p]);
      fit_start(px, in[p], l->dual ? 7 & ~(1u << ccs) : 7, e[p]);
   }
   for (unsigned r = 0; r < rounds; r++) {
      unsigned pos = 0;
      float q[4][2][4];
      for (unsigned p = 0; p < l->parts; p++) {
         /* the brighter end second: both modes store differences downwards */
         for (unsigned plane = 0; plane <= (unsigned)l->dual; plane++) {
            const unsigned chs = !l->dual ? 7 : plane ? 1u << ccs : 7 & ~(1u << ccs);
            float d = 0;
            for (unsigned k = 0; k < 3; k++)
               d += chs >> k & 1 ? e[p][1][k] - e[p][0][k] : 0;
            for (unsigned k = 0; k < 3 && d < 0; k++)
               if (chs >> k & 1) {
                  const float x = e[p][0][k];
                  e[p][0][k] = e[p][1][k], e[p][1][k] = x;
               }
         }
         float e12[2][4] = {{0}};
         for (unsigned k = 0; k < 6; k++)
            e12[k / 3][k % 3] = fminf(fmaxf(e[p][k / 3][k % 3] / 16, 0), 4095);
         fit_hdr_ends(l->cem[p], l->crange, (const float(*)[4])e12, code + pos);
         int e0[4], e1[4];
         uint8_t v[8];
         for (unsigned k = 0; k < a4_cem_vals(l->cem[p]); k++)
            v[k] = a4_unq_c[l->crange][code[pos + k]];
         pos += a4_cem_vals(l->cem[p]);
         a4_endpoints(l->cem[p], v, e0, e1);
         for (unsigned k = 0; k < 4; k++)
            q[p][0][k] = e0[k] * 16, q[p][1][k] = e1[k] * 16;
         for (unsigned plane = 0; plane <= (unsigned)l->dual; plane++) {
            const unsigned chs = !l->dual ? 7 : plane ? 1u << ccs : 7 & ~(1u << ccs);
            for (unsigned t = 0; t < 16; t++) {
               if (!(in[p] >> t & 1))
                  continue;
               float d = 0, len = 0, bd = 1e30f;
               for (unsigned k = 0; k < 3; k++) {
                  const float x = q[p][1][k] - q[p][0][k];
                  d += chs >> k & 1 ? wt[t][k] * (px[t][k] - q[p][0][k]) * x : 0;
                  len += chs >> k & 1 ? wt[t][k] * x * x : 0;
               }
               d = len > 0 ? 64 * d / len : 0;
               for (unsigned j = 0; j < levels; j++) {
                  const float x = fabsf(a4_unq_w[l->wrange][j] - d);
                  if (x < bd)
                     bd = x, w[l->dual ? 2 * t + plane : t] = j;
               }
            }
         }
      }
      float err = 0;
      for (unsigned p = 0; p < l->parts; p++)
         for (unsigned plane = 0; plane <= (unsigned)l->dual; plane++) {
            float a[3] = {0}, b[3] = {0}, c[3] = {0}, x[4] = {0}, y[4] = {0};
            for (unsigned t = 0; t < 16; t++) {
               if (!(in[p] >> t & 1))
                  continue;
               const float u = a4_unq_w[l->wrange][w[l->dual ? 2 * t + plane : t]] / 64.0f, v = 1 - u;
               for (unsigned k = 0; k < 3; k++) {
                  if (l->dual && (k == ccs) != plane)
                     continue;
                  const float z = q[p][0][k] * v + q[p][1][k] * u - px[t][k], g = wt[t][k];
                  err += (fit_tone(z + px[t][k]) - want[t][k]) * (fit_tone(z + px[t][k]) - want[t][k]) + 1e-6f * g * z * z;
                  a[k] += g * v * v, b[k] += g * v * u, c[k] += g * u * u;
                  x[k] += g * v * px[t][k], y[k] += g * u * px[t][k];
               }
            }
            for (unsigned k = 0; k < 3; k++) {
               if (l->dual && (k == ccs) != plane)
                  continue;
               const float det = a[k] * c[k] - b[k] * b[k];
               if (det > 1e-4f * a[k] * c[k])
                  e[p][0][k] = (x[k] * c[k] - y[k] * b[k]) / det, e[p][1][k] = (y[k] * a[k] - x[k] * b[k]) / det;
               else
                  e[p][0][k] = q[p][0][k], e[p][1][k] = q[p][1][k];
            }
         }
      if (err < best->err)
         best->err = err, best->blk = a4_write(l, seed, ccs, code, w, 0), best->how = how;
   }
}

static struct fit_layout fit_hdr_layouts[128];
static unsigned fit_nhdr;

static void
fit_init_hdr(void)
{
   static const uint8_t cems[][4] = {{11}, {7}, {11, 11}, {7, 7}, {7, 11}, {11, 7}};
   for (unsigned c = 0; c < sizeof(cems) / 4; c++)
      for (unsigned wr = 0; wr < A4_WEIGHT_RANGES; wr++)
         for (int ccs = -1; ccs < 3; ccs++) {
            const unsigned parts = c < 2 ? 1 : 2;
            if (ccs >= 0 && parts > 1)
               continue;
            struct fit_layout *f = &fit_hdr_layouts[fit_nhdr];
            memset(f, 0, sizeof(*f));
            f->l.wrange = wr, f->l.dual = ccs >= 0, f->l.parts = parts, f->ccs = ccs;
            memcpy(f->l.cem, cems[c], 4);
            if (!a4_layout_init(&f->l) || f->l.crange < 15)
               continue; /* below 96 levels the packed ends fall apart */
            const struct a4_range *r = &a4_ranges[wr];
            snprintf(f->name, sizeof(f->name), "%up cem %u+%u w%u%s c%u", parts, cems[c][0], parts > 1 ? cems[c][1] : 0,
                     (r->trit ? 3 : r->quint ? 5 : 1) << r->bits, ccs < 0 ? "" : " dual", f->l.crange);
            char id[32];
            snprintf(id, sizeof(id), ",%u:%u:w%u%s,", parts, cems[c][0], (r->trit ? 3 : r->quint ? 5 : 1) << r->bits, ccs < 0 ? "" : "c");
            fit_nhdr += !getenv("ONLY") || strstr(getenv("ONLY"), id) != NULL;
         }
}

static void
fit_best_hdr(const float px[16][4], unsigned seeds, struct fit *best)
{
   best->err = 1e30f;
   for (unsigned i = 0; i < fit_nhdr; i++)
      if (fit_hdr_layouts[i].l.parts == 1)
         fit_try_hdr(px, &fit_hdr_layouts[i].l, 0, fit_hdr_layouts[i].ccs < 0 ? 0 : fit_hdr_layouts[i].ccs, 4, i, best);
   if (!seeds)
      return;
   float cost[1024];
   for (unsigned s = 0; s < 1024; s++) {
      unsigned m1 = 0;
      for (unsigned t = 0; t < 16; t++)
         m1 |= (a4_pat[0][s] >> (2 * t) & 1) << t;
      cost[s] = 0;
      for (unsigned p = 0; p < 2; p++) {
         const unsigned in = p ? m1 : m1 ^ 0xffff;
         float e[2][4] = {{0}}, d[4] = {0};
         if (!in)
            continue;
         fit_start(px, in, 7, e);
         for (unsigned k = 0; k < 3; k++)
            d[k] = e[1][k] - e[0][k];
         for (unsigned t = 0; t < 16; t++) {
            if (!(in >> t & 1))
               continue;
            float a = 0, sq = 0, n = 0;
            for (unsigned k = 0; k < 3; k++) {
               const float g = fit_hdr_weight(px[t][k]), x = px[t][k] - e[0][k];
               a += g * x * d[k], sq += g * x * x, n += g * d[k] * d[k];
            }
            cost[s] += sq - (n > 0 ? a * a / n : 0) + n * 0.002f;
         }
      }
   }
   for (unsigned k = 0; k < seeds; k++) {
      unsigned s = 0;
      for (unsigned j = 1; j < 1024; j++)
         if (cost[j] < cost[s])
            s = j;
      cost[s] = 1e30f;
      for (unsigned i = 0; i < fit_nhdr; i++)
         if (fit_hdr_layouts[i].l.parts == 2)
            fit_try_hdr(px, &fit_hdr_layouts[i].l, s, 0, 3, i, best);
   }
}

#endif

/*
 * docs/BCN-2X.md: BC encoders for test data, our own code. Not fast and not
 * the best, but they use what the formats have, as a game's encoder does:
 * both modes of BC1 and BC4, all eight of BC7, all fourteen of BC6H (the
 * tables of the last two come with Mesa's decoder, texcompress_bptc_tmp.h,
 * which the tests use as the reference anyway).
 */

#ifndef BCN_ENC_H
#define BCN_ENC_H

#include <float.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

static inline float
enc_sq(float x)
{
   return x * x;
}

/* the line through the texels idx[0..n-1] in the channels ch0..ch1-1 that
 * keeps the most of them: its two ends
 */
static void
enc_line(const float px[16][4], const uint8_t *idx, unsigned n, unsigned ch0, unsigned ch1, float lo[4], float hi[4],
         float *residual)
{
   float m[4] = {0}, cov[4][4] = {{0}}, d[4] = {0};
   for (unsigned i = 0; i < n; i++)
      for (unsigned c = ch0; c < ch1; c++)
         m[c] += px[idx[i]][c] / n;
   for (unsigned i = 0; i < n; i++)
      for (unsigned a = ch0; a < ch1; a++)
         for (unsigned b = ch0; b < ch1; b++)
            cov[a][b] += (px[idx[i]][a] - m[a]) * (px[idx[i]][b] - m[b]);
   float tr = 0, bg = -1;
   for (unsigned c = ch0; c < ch1; c++) {
      tr += cov[c][c];
      if (cov[c][c] > bg) {
         bg = cov[c][c];
         for (unsigned k = ch0; k < ch1; k++)
            d[k] = cov[c][k];
      }
   }
   float l = 0;
   for (unsigned it = 0; it < 8 && tr > 1e-6f; it++) {
      float e[4] = {0};
      l = 0;
      for (unsigned a = ch0; a < ch1; a++) {
         for (unsigned b = ch0; b < ch1; b++)
            e[a] += cov[a][b] * d[b];
         l += e[a] * e[a];
      }
      l = sqrtf(l);
      if (l < 1e-9f)
         break;
      for (unsigned a = ch0; a < ch1; a++)
         d[a] = e[a] / l;
   }
   float t0 = 0, t1 = 0;
   if (tr > 1e-6f) {
      t0 = FLT_MAX, t1 = -FLT_MAX;
      for (unsigned i = 0; i < n; i++) {
         float t = 0;
         for (unsigned c = ch0; c < ch1; c++)
            t += (px[idx[i]][c] - m[c]) * d[c];
         t0 = fminf(t0, t), t1 = fmaxf(t1, t);
      }
   }
   for (unsigned c = ch0; c < ch1; c++)
      lo[c] = m[c] + t0 * d[c], hi[c] = m[c] + t1 * d[c];
   if (residual)
      *residual = fmaxf(tr - l, 0);
}

/* the ends that fit best when texel i has weight w[i] (of 64) */
static bool
enc_lsq(const float px[16][4], const uint8_t *idx, unsigned n, const uint8_t *w, unsigned ch0, unsigned ch1, float lo[4],
        float hi[4])
{
   float aa = 0, ab = 0, bb = 0, ax[4] = {0}, bx[4] = {0};
   for (unsigned i = 0; i < n; i++) {
      float b = w[idx[i]] / 64.0f, a = 1 - b;
      aa += a * a, ab += a * b, bb += b * b;
      for (unsigned c = ch0; c < ch1; c++)
         ax[c] += a * px[idx[i]][c], bx[c] += b * px[idx[i]][c];
   }
   float det = aa * bb - ab * ab;
   if (det < 1e-3f)
      return false;
   for (unsigned c = ch0; c < ch1; c++)
      lo[c] = (ax[c] * bb - bx[c] * ab) / det, hi[c] = (bx[c] * aa - ax[c] * ab) / det;
   return true;
}

static void
enc_put(uint8_t *b, unsigned *pos, unsigned n, unsigned v)
{
   for (unsigned i = 0; i < n; i++, (*pos)++)
      if (v >> i & 1)
         b[*pos >> 3] |= 1u << (*pos & 7);
}

/* ---- BC1 -------------------------------------------------------------------- */

/* px in 0..255; alpha: texels below 128 become transparent. Without alpha the
 * dark texels of a three-colour block may use its black.
 */
static void
enc_bc1(const float px[16][4], bool alpha, bool four_only, uint8_t out[8])
{
   uint8_t idx[16];
   unsigned n = 0;
   for (unsigned t = 0; t < 16; t++)
      if (!alpha || px[t][3] >= 128)
         idx[n++] = t;
   if (!n) {
      memset(out, 0, 4), memset(out + 4, 0xff, 4);
      return;
   }
   float best = FLT_MAX;
   for (unsigned mode = 0; mode < 3; mode++) { /* four, three, three + black */
      if ((mode == 0 && n < 16) || (mode == 2 && alpha) || (mode && four_only))
         continue;
      uint8_t sub[16];
      unsigned ns = 0;
      for (unsigned i = 0; i < n; i++)
         if (mode < 2 || px[idx[i]][0] + px[idx[i]][1] + px[idx[i]][2] > 48)
            sub[ns++] = idx[i];
      if (!ns || (mode == 2 && ns == n))
         continue;
      float lo[4], hi[4];
      enc_line(px, sub, ns, 0, 3, lo, hi, NULL);
      uint8_t w[16];
      for (unsigned it = 0; it < 3; it++) {
         unsigned c[2] = {0};
         float pal[4][3];
         for (unsigned k = 0; k < 2; k++) {
            const float *e = k ? hi : lo;
            static const uint8_t mx[3] = {31, 63, 31}, sh[3] = {11, 5, 0};
            for (unsigned q = 0; q < 3; q++) {
               int v = (int)floorf(fminf(fmaxf(e[q], 0), 255) * mx[q] / 255 + 0.5f);
               c[k] |= v << sh[q];
            }
         }
         bool four = mode == 0;
         if (four ? c[0] < c[1] : c[0] > c[1]) {
            unsigned s = c[0];
            c[0] = c[1], c[1] = s;
         }
         if (four && c[0] == c[1])
            break;
         for (unsigned k = 0; k < 2; k++) {
            pal[k][0] = (c[k] >> 11) * 255.0f / 31, pal[k][1] = (c[k] >> 5 & 63) * 255.0f / 63;
            pal[k][2] = (c[k] & 31) * 255.0f / 31;
         }
         for (unsigned q = 0; q < 3; q++) {
            pal[2][q] = four ? (2 * pal[0][q] + pal[1][q]) / 3 : (pal[0][q] + pal[1][q]) / 2;
            pal[3][q] = four ? (pal[0][q] + 2 * pal[1][q]) / 3 : 0;
         }
         uint32_t bits = 0;
         float err = 0;
         for (unsigned t = 0; t < 16; t++) {
            unsigned bi = 3;
            if (!alpha || px[t][3] >= 128) {
               float bd = FLT_MAX;
               for (unsigned i = 0; i < (four || !alpha ? 4 : 3); i++) {
                  float d = 0;
                  for (unsigned q = 0; q < 3; q++)
                     d += enc_sq(px[t][q] - pal[i][q]);
                  if (d < bd)
                     bd = d, bi = i;
               }
               err += bd;
            }
            static const uint8_t w4[4] = {0, 64, 21, 43}, w3[4] = {0, 64, 32, 0};
            w[t] = four ? w4[bi] : w3[bi];
            bits |= (uint32_t)bi << (2 * t);
         }
         if (err < best) {
            best = err;
            out[0] = c[0], out[1] = c[0] >> 8, out[2] = c[1], out[3] = c[1] >> 8;
            for (unsigned k = 0; k < 4; k++)
               out[4 + k] = bits >> (8 * k);
         }
         if (!enc_lsq(px, sub, ns, w, 0, 3, lo, hi))
            break;
      }
   }
   if (best == FLT_MAX) { /* one colour in every texel: c0 == c1 */
      unsigned r = lrintf(px[idx[0]][0] * 31 / 255), g = lrintf(px[idx[0]][1] * 63 / 255), b = lrintf(px[idx[0]][2] * 31 / 255);
      unsigned c = r << 11 | g << 5 | b;
      out[0] = out[2] = c, out[1] = out[3] = c >> 8;
      memset(out + 4, 0, 4);
   }
}

/* ---- BC4 -------------------------------------------------------------------- */

static void
enc_bc4(const float v[16], uint8_t out[8])
{
   float best = FLT_MAX;
   for (unsigned mode = 0; mode < 2; mode++) {
      float lo = FLT_MAX, hi = -1;
      for (unsigned t = 0; t < 16; t++)
         if (!mode || (v[t] > 0.5f && v[t] < 254.5f))
            lo = fminf(lo, v[t]), hi = fmaxf(hi, v[t]);
      if (hi < 0)
         lo = hi = 128;
      int l = lrintf(lo), h = lrintf(hi);
      for (int da = 0; da <= 3; da++)
         for (int db = 0; db <= 3; db++) {
            int a = l + (da > (h - l) / 4 ? 0 : da), b = h - (db > (h - l) / 4 ? 0 : db);
            if (a > b || (!mode && a == b))
               continue;
            float pal[8];
            pal[0] = mode ? a : b, pal[1] = mode ? b : a;
            for (unsigned i = 2; i < 8; i++)
               pal[i] = mode ? (i > 5 ? (i - 6) * 255.0f : ((6 - i) * pal[0] + (i - 1) * pal[1]) / 5)
                             : ((8 - i) * pal[0] + (i - 1) * pal[1]) / 7;
            uint64_t bits = 0;
            float err = 0;
            for (unsigned t = 0; t < 16; t++) {
               unsigned bi = 0;
               for (unsigned i = 1; i < 8; i++)
                  if (fabsf(v[t] - pal[i]) < fabsf(v[t] - pal[bi]))
                     bi = i;
               err += enc_sq(v[t] - pal[bi]);
               bits |= (uint64_t)bi << (3 * t);
            }
            if (err < best) {
               best = err;
               out[0] = lrintf(pal[0]), out[1] = lrintf(pal[1]);
               for (unsigned k = 0; k < 6; k++)
                  out[2 + k] = bits >> (8 * k);
            }
         }
   }
}

/* ---- BC7 -------------------------------------------------------------------- */

static const uint8_t enc_w2[4] = {0, 21, 43, 64}, enc_w3[8] = {0, 9, 18, 27, 37, 46, 55, 64},
                     enc_w4[16] = {0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64};
static inline const uint8_t *
enc_weights(unsigned bits)
{
   return bits == 2 ? enc_w2 : bits == 3 ? enc_w3 : enc_w4;
}

struct enc_set { /* one subset's (or plane's) line, quantized */
   uint8_t q[2][4], p[2];
   uint8_t i[16];
   float err;
};

static inline int
enc_expand(int q, int p, unsigned bits, bool haspb)
{
   int v = haspb ? q << 1 | p : q;
   bits += haspb;
   v <<= 8 - bits;
   return v | v >> bits;
}

/* pb: 0 none, 1 one per endpoint, 2 shared by both */
static void
enc_set_try(const float px[16][4], const uint8_t *idx, unsigned n, unsigned ch0, unsigned ch1, const unsigned bits[4],
            unsigned pb, unsigned ib, const float lo[4], const float hi[4], struct enc_set *best)
{
   const uint8_t *w = enc_weights(ib);
   for (unsigned pc = 0; pc < (pb == 1 ? 4 : pb == 2 ? 2 : 1); pc++) {
      struct enc_set s = {.p = {pb == 2 ? pc : pc & 1, pb == 2 ? pc : pc >> 1}};
      int e[2][4];
      for (unsigned k = 0; k < 2; k++)
         for (unsigned c = ch0; c < ch1; c++) {
            float v = fminf(fmaxf(k ? hi[c] : lo[c], 0), 255);
            int mx = (1 << bits[c]) - 1, q = pb ? (int)(v / 255 * (2 * mx + 1) / 2) : (int)(v / 255 * mx), bq = 0;
            float bd = FLT_MAX;
            for (int t = q - 1; t <= q + 1; t++)
               if (t >= 0 && t <= mx && fabsf(enc_expand(t, s.p[k], bits[c], pb) - v) < bd)
                  bd = fabsf(enc_expand(t, s.p[k], bits[c], pb) - v), bq = t;
            s.q[k][c] = bq, e[k][c] = enc_expand(bq, s.p[k], bits[c], pb);
         }
      for (unsigned i = 0; i < n; i++) {
         float bd = FLT_MAX;
         for (unsigned j = 0; j < 1u << ib; j++) {
            float d = 0;
            for (unsigned c = ch0; c < ch1; c++)
               d += enc_sq(((e[0][c] * (64 - w[j]) + e[1][c] * w[j] + 32) >> 6) - px[idx[i]][c]);
            if (d < bd)
               bd = d, s.i[idx[i]] = j;
         }
         s.err += bd;
      }
      if (s.err < best->err)
         *best = s;
   }
}

static struct enc_set
enc_set_fit(const float px[16][4], const uint8_t *idx, unsigned n, unsigned ch0, unsigned ch1, const unsigned bits[4],
            unsigned pb, unsigned ib)
{
   struct enc_set best = {.err = FLT_MAX};
   float lo[4], hi[4];
   uint8_t wt[16];
   enc_line(px, idx, n, ch0, ch1, lo, hi, NULL);
   for (unsigned it = 0; it < 3; it++) {
      enc_set_try(px, idx, n, ch0, ch1, bits, pb, ib, lo, hi, &best);
      for (unsigned i = 0; i < n; i++)
         wt[idx[i]] = enc_weights(ib)[best.i[idx[i]]];
      if (!enc_lsq(px, idx, n, wt, ch0, ch1, lo, hi))
         break;
   }
   return best;
}

static void
enc_set_anchor(struct enc_set *s, unsigned anchor, unsigned ib, const uint8_t *idx, unsigned n)
{
   if (!(s->i[anchor] >> (ib - 1)))
      return;
   for (unsigned c = 0; c < 4; c++) {
      uint8_t t = s->q[0][c];
      s->q[0][c] = s->q[1][c], s->q[1][c] = t;
   }
   uint8_t t = s->p[0];
   s->p[0] = s->p[1], s->p[1] = t;
   for (unsigned i = 0; i < n; i++)
      s->i[idx[i]] = (1 << ib) - 1 - s->i[idx[i]];
}

static unsigned
enc_subset(unsigned ns, unsigned part, unsigned t)
{
   return ns == 1 ? 0 : ((ns == 2 ? partition_table1 : partition_table2)[part] >> (2 * t)) & 3;
}

/* modes: which may be used. px in 0..255. */
static void
enc_bc7(const float px[16][4], unsigned modes, uint8_t out[16])
{
   float best = FLT_MAX;
   uint8_t all[16];
   bool opaque = true;
   for (unsigned t = 0; t < 16; t++)
      all[t] = t, opaque &= px[t][3] > 254.5f;
   /* the most promising partitions, by what their lines leave over */
   uint8_t top[4][5];
   for (unsigned k = 0; k < 4; k++) { /* 2 subsets RGB, RGBA; 3 subsets of 64, of 16 */
      float r[5] = {FLT_MAX, FLT_MAX, FLT_MAX, FLT_MAX, FLT_MAX};
      memset(top[k], 0, 5);
      for (unsigned p = 0; p < (k == 3 ? 16 : 64); p++) {
         float sum = 0;
         for (unsigned s = 0; s < (k < 2 ? 2 : 3); s++) {
            uint8_t idx[16];
            unsigned n = 0;
            for (unsigned t = 0; t < 16; t++)
               if (enc_subset(k < 2 ? 2 : 3, p, t) == s)
                  idx[n++] = t;
            float lo[4], hi[4], res;
            enc_line(px, idx, n, 0, k == 1 ? 4 : 3, lo, hi, &res);
            sum += res;
         }
         for (int j = 4; j >= 0 && sum < r[j]; j--) {
            if (j < 4)
               r[j + 1] = r[j], top[k][j + 1] = top[k][j];
            r[j] = sum, top[k][j] = p;
         }
      }
   }
   for (unsigned m = 0; m < 8; m++) {
      const struct bptc_unorm_mode *md = &bptc_unorm_modes[m];
      if (!(modes >> m & 1) || (!opaque && !md->n_alpha_bits))
         continue;
      const unsigned bits[4] = {md->n_color_bits, md->n_color_bits, md->n_color_bits, md->n_alpha_bits};
      const unsigned pb = md->has_endpoint_pbits ? 1 : md->has_shared_pbits ? 2 : 0;
      const unsigned ntry = md->n_partition_bits ? 5 : 1;
      for (unsigned tr = 0; tr < ntry; tr++) {
         const unsigned part = !md->n_partition_bits ? 0 : top[md->n_subsets == 2 ? m == 7 : m == 0 ? 3 : 2][tr];
         for (unsigned rot = 0; rot < (md->has_rotation_bits ? 4 : 1); rot++)
            for (unsigned sel = 0; sel < (md->has_index_selection_bit ? 2 : 1); sel++) {
               float q[16][4];
               memcpy(q, px, sizeof(q));
               for (unsigned t = 0; t < 16 && rot; t++)
                  q[t][3] = px[t][rot - 1], q[t][rot - 1] = px[t][3];
               struct enc_set s[4];
               uint8_t idx[4][16];
               unsigned n[4] = {0};
               float err = 0;
               unsigned ns = md->n_subsets;
               const bool two = md->n_secondary_index_bits;
               unsigned ibc = md->n_index_bits, iba = md->n_secondary_index_bits;
               if (sel)
                  ibc = md->n_secondary_index_bits, iba = md->n_index_bits;
               for (unsigned k = 0; k < ns; k++) {
                  for (unsigned t = 0; t < 16; t++)
                     if (enc_subset(ns, part, t) == k)
                        idx[k][n[k]++] = t;
                  s[k] = enc_set_fit(q, idx[k], n[k], 0, two ? 3 : md->n_alpha_bits ? 4 : 3, bits, pb, ibc);
                  err += s[k].err;
               }
               if (two)
                  s[3] = enc_set_fit(q, all, 16, 3, 4, bits, 0, iba), err += s[3].err;
               if (err >= best)
                  continue;
               best = err;
               unsigned anchor[3] = {0, ns == 2 ? anchor_indices[0][part] : ns == 3 ? anchor_indices[1][part] : 0,
                                     ns == 3 ? anchor_indices[2][part] : 0};
               for (unsigned k = 0; k < ns; k++)
                  enc_set_anchor(&s[k], anchor[k], ibc, idx[k], n[k]);
               if (two)
                  enc_set_anchor(&s[3], 0, iba, all, 16);
               memset(out, 0, 16);
               unsigned pos = 0;
               enc_put(out, &pos, m + 1, 1u << m);
               enc_put(out, &pos, md->n_partition_bits, part);
               if (md->has_rotation_bits)
                  enc_put(out, &pos, 2, rot);
               if (md->has_index_selection_bit)
                  enc_put(out, &pos, 1, sel);
               for (unsigned c = 0; c < (md->n_alpha_bits ? 4 : 3); c++)
                  for (unsigned k = 0; k < ns; k++)
                     for (unsigned e = 0; e < 2; e++)
                        enc_put(out, &pos, bits[c], (two && c == 3 ? s[3] : s[k]).q[e][c]);
               for (unsigned k = 0; k < ns && pb; k++)
                  for (unsigned e = 0; e < (pb == 2 ? 1 : 2); e++)
                     enc_put(out, &pos, 1, s[k].p[e]);
               for (unsigned pass = 0; pass < (two ? 2 : 1); pass++) {
                  bool alpha = two && (pass ^ sel);
                  unsigned ib = pass ? md->n_secondary_index_bits : md->n_index_bits;
                  for (unsigned t = 0; t < 16; t++) {
                     unsigned k = enc_subset(ns, part, t);
                     bool a = t == anchor[k];
                     enc_put(out, &pos, ib - a, (alpha ? s[3] : s[k]).i[t]);
                  }
               }
            }
      }
   }
}

/* ---- BC6H (unsigned) ---------------------------------------------------------- */

/* px: half floats as integers (0..0x7bff), which is what BC6H mixes in */
static void
enc_bc6h(const float half[16][4], uint8_t out[16])
{
   float px[16][4], best = FLT_MAX;
   for (unsigned t = 0; t < 16; t++)
      for (unsigned c = 0; c < 3; c++)
         px[t][c] = half[t][c] * 64 / 31;
   uint8_t top[4] = {0};
   float r[4] = {FLT_MAX, FLT_MAX, FLT_MAX, FLT_MAX};
   for (unsigned p = 0; p < 32; p++) {
      float sum = 0;
      for (unsigned s = 0; s < 2; s++) {
         uint8_t idx[16];
         unsigned n = 0;
         for (unsigned t = 0; t < 16; t++)
            if (enc_subset(2, p, t) == s)
               idx[n++] = t;
         float lo[4], hi[4], res;
         enc_line(px, idx, n, 0, 3, lo, hi, &res);
         sum += res;
      }
      for (int j = 3; j >= 0 && sum < r[j]; j--) {
         if (j < 3)
            r[j + 1] = r[j], top[j + 1] = top[j];
         r[j] = sum, top[j] = p;
      }
   }
   for (unsigned m = 0; m < sizeof(bptc_float_modes) / sizeof(bptc_float_modes[0]); m++) {
      const struct bptc_float_mode *md = &bptc_float_modes[m];
      if (md->reserved)
         continue;
      const unsigned ns = md->n_partition_bits ? 2 : 1, nb = md->n_endpoint_bits, ib = md->n_index_bits;
      const uint8_t *w = enc_weights(ib);
      for (unsigned tr = 0; tr < (ns == 2 ? 4 : 1); tr++) {
         const unsigned part = ns == 2 ? top[tr] : 0;
         uint8_t idx[2][16];
         unsigned n[2] = {0};
         float e[4][4];
         for (unsigned k = 0; k < ns; k++) {
            for (unsigned t = 0; t < 16; t++)
               if (enc_subset(ns, part, t) == k)
                  idx[k][n[k]++] = t;
            enc_line(px, idx[k], n[k], 0, 3, e[2 * k], e[2 * k + 1], NULL);
         }
         for (unsigned it = 0; it < 3; it++) {
            int q[4][3];
            for (unsigned k = 0; k < 2 * ns; k++)
               for (unsigned c = 0; c < 3; c++)
                  q[k][c] = (int)fminf(fmaxf(e[k][c] * (1 << nb) / 65536, 0), (1 << nb) - 1);
            const unsigned anchor[2] = {0, ns == 2 ? anchor_indices[0][part] : 0};
            uint8_t in[16], wt[16];
            float err = 0;
            bool ok = false;
            /* indices, then the anchors' order, then the deltas; clamping a
             * delta changes the ends, so go round again
             */
            for (unsigned round = 0; round < 3 && !ok; round++) {
               int u[4][3];
               for (unsigned k = 0; k < 2 * ns; k++)
                  for (unsigned c = 0; c < 3; c++)
                     u[k][c] = unsigned_unquantize(q[k][c], nb);
               err = 0;
               for (unsigned k = 0; k < ns; k++)
                  for (unsigned i = 0; i < n[k]; i++) {
                     float bd = FLT_MAX;
                     for (unsigned j = 0; j < 1u << ib; j++) {
                        float d = 0;
                        for (unsigned c = 0; c < 3; c++)
                           d += enc_sq(((u[2 * k][c] * (64 - w[j]) + u[2 * k + 1][c] * w[j] + 32) >> 6) - px[idx[k][i]][c]);
                        if (d < bd)
                           bd = d, in[idx[k][i]] = j;
                     }
                     err += bd;
                  }
               for (unsigned k = 0; k < ns; k++) {
                  for (unsigned i = 0; i < n[k]; i++)
                     wt[idx[k][i]] = w[in[idx[k][i]]];
                  if (in[anchor[k]] >> (ib - 1)) {
                     for (unsigned c = 0; c < 3; c++) {
                        int t = q[2 * k][c];
                        q[2 * k][c] = q[2 * k + 1][c], q[2 * k + 1][c] = t;
                     }
                     for (unsigned i = 0; i < n[k]; i++)
                        in[idx[k][i]] = (1 << ib) - 1 - in[idx[k][i]];
                  }
               }
               ok = true;
               for (unsigned k = 1; k < 2 * ns && md->transformed_endpoints; k++)
                  for (unsigned c = 0; c < 3; c++) {
                     int d = q[k][c] - q[0][c], lim = 1 << (md->n_delta_bits[c] - 1);
                     if (d < -lim || d >= lim)
                        ok = false, q[k][c] = q[0][c] + (d < 0 ? -lim : lim - 1);
                  }
            }
            if (ok && err < best) {
               best = err;
               memset(out, 0, 16);
               unsigned pos = 0;
               if (m < 2)
                  enc_put(out, &pos, 2, m);
               else
                  enc_put(out, &pos, 5, ((m - 2) & 1) | 2 | ((m - 2) >> 1) << 2);
               for (const struct bptc_float_bitfield *f = md->bitfields; f->endpoint != -1; f++) {
                  int v = q[f->endpoint][f->component];
                  if (f->endpoint && md->transformed_endpoints)
                     v -= q[0][f->component];
                  v >>= f->offset;
                  unsigned o = 0;
                  for (unsigned b = 0; b < f->n_bits; b++)
                     o |= (unsigned)(v >> b & 1) << (f->reverse ? f->n_bits - 1 - b : b);
                  enc_put(out, &pos, f->n_bits, o);
               }
               enc_put(out, &pos, md->n_partition_bits, part);
               for (unsigned t = 0; t < 16; t++)
                  enc_put(out, &pos, ib - (t == anchor[enc_subset(ns, part, t)]), in[t]);
            }
            bool go = true;
            for (unsigned k = 0; k < ns; k++)
               go &= enc_lsq(px, idx[k], n[k], wt, 0, 3, e[2 * k], e[2 * k + 1]);
            if (!go)
               break;
         }
      }
   }
}

#endif

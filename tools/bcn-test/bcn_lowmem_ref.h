/*
 * D-0017: the CPU reference of the low-memory BC paths, our own code written
 * from the Khronos Data Format spec (ASTC and EAC chapters):
 *
 *   BC1 -> ASTC 4x4 LDR by repacking (endpoints and indices kept):
 *     four-colour blocks: one partition, CEM 8 (RGB direct), 2-bit weights
 *       (0, 21, 43, 64 of 64 for BC1's 0, 1/3, 2/3, 1), 8-bit endpoints;
 *     three-colour blocks without index 3: weights in trits (0, 32, 64),
 *       exact;
 *     three-colour blocks with index 3 (black, opaque in BC1_RGB, transparent
 *       in BC1_RGBA): the best of a 2-partition block (the 1024 partition
 *       patterns searched: one partition on the c0-c1 line, one holding black
 *       and one more colour) and, for BC1_RGBA, a dual-plane block (alpha on
 *       its own weights; the RGB of the transparent texels is then the line
 *       colour nearest black).
 *   BC4/BC5 -> EAC R11/RG11: a search over the 16 tables, the multipliers
 *     that fit the block's range and a few base values, on the exact BC4
 *     values.
 *
 * Each encoder also returns what the decoder must produce (the "model"), so
 * a test can check the GPU's decode of our blocks texel for texel. Include
 * after <stdint.h>, <stdbool.h>, <string.h>, <math.h>.
 */

#ifndef BCN_LOWMEM_REF_H
#define BCN_LOWMEM_REF_H

#ifndef MIN2
#define MIN2(a, b) ((a) < (b) ? (a) : (b))
#endif

/* ---- bits ------------------------------------------------------------ */

static void
lm_put(uint8_t *blk, unsigned pos, unsigned n, uint32_t v)
{
   for (unsigned i = 0; i < n; i++)
      if ((v >> i) & 1)
         blk[(pos + i) >> 3] |= 1u << ((pos + i) & 7);
}

static unsigned
lm_get(const uint8_t *blk, unsigned pos)
{
   return (blk[pos >> 3] >> (pos & 7)) & 1;
}

/* ---- ASTC integer sequence encoding ---------------------------------- */

/* The ranges in the spec's order: levels, trit, quint, bits. */
static const struct lm_range {
   unsigned levels, trit, quint, bits;
} lm_ranges[] = {
   {2, 0, 0, 1},   {3, 1, 0, 0},   {4, 0, 0, 2},   {5, 0, 1, 0},   {6, 1, 0, 1},   {8, 0, 0, 3},   {10, 0, 1, 1},
   {12, 1, 0, 2},  {16, 0, 0, 4},  {20, 0, 1, 2},  {24, 1, 0, 3},  {32, 0, 0, 5},  {40, 0, 1, 3},  {48, 1, 0, 4},
   {64, 0, 0, 6},  {80, 0, 1, 4},  {96, 1, 0, 5},  {128, 0, 0, 7}, {160, 0, 1, 5}, {192, 1, 0, 6}, {256, 0, 0, 8},
};
#define LM_RANGES (sizeof(lm_ranges) / sizeof(lm_ranges[0]))

static unsigned
lm_ise_bits(const struct lm_range *r, unsigned n)
{
   return n * r->bits + (r->trit ? (8 * n + 4) / 5 : 0) + (r->quint ? (7 * n + 2) / 3 : 0);
}

/* The colour range the decoder infers: the largest that fits. */
static const struct lm_range *
lm_color_range(unsigned avail_bits, unsigned nvals)
{
   const struct lm_range *best = NULL;
   for (unsigned i = 0; i < LM_RANGES; i++)
      if (lm_ise_bits(&lm_ranges[i], nvals) <= avail_bits)
         best = &lm_ranges[i];
   return best;
}

/* Trit packing: the spec gives the decode of an 8-bit T into 5 trits; the
 * encoder is its inverse, built once from it.
 */
static uint8_t lm_trit_T[243];

static void
lm_trit_decode(unsigned T, unsigned t[5])
{
   unsigned C;
   if (((T >> 2) & 7) == 7) {
      C = ((T >> 5) & 7) << 2 | (T & 3);
      t[4] = t[3] = 2;
   } else {
      C = T & 0x1f;
      if (((T >> 5) & 3) == 3) {
         t[4] = 2;
         t[3] = (T >> 7) & 1;
      } else {
         t[4] = (T >> 7) & 1;
         t[3] = (T >> 5) & 3;
      }
   }
   unsigned c0 = C & 1, c1 = (C >> 1) & 1, c2 = (C >> 2) & 1, c3 = (C >> 3) & 1, c4 = (C >> 4) & 1;
   if ((C & 3) == 3) {
      t[2] = 2;
      t[1] = c4;
      t[0] = c3 << 1 | (c2 & !c3);
   } else if (((C >> 2) & 3) == 3) {
      t[2] = 2;
      t[1] = 2;
      t[0] = C & 3;
   } else {
      t[2] = c4;
      t[1] = (C >> 2) & 3;
      t[0] = c1 << 1 | (c0 & !c1);
   }
}

static void
lm_init(void)
{
   bool seen[243] = {0};
   for (unsigned T = 0; T < 256; T++) {
      unsigned t[5];
      lm_trit_decode(T, t);
      unsigned i = t[0] + 3 * t[1] + 9 * t[2] + 27 * t[3] + 81 * t[4];
      if (!seen[i])
         lm_trit_T[i] = T, seen[i] = true;
   }
   for (unsigned i = 0; i < 243; i++)
      if (!seen[i])
         abort();
}

/* Writes n values of range r as an ISE stream into out (bit 0 up), returns
 * its length. Only bit and trit ranges (we use no quint range).
 */
static unsigned
lm_ise_write(uint8_t *out, const struct lm_range *r, const unsigned *v, unsigned n)
{
   unsigned pos = 0, m = r->bits;
   if (r->quint)
      abort();
   if (!r->trit) {
      for (unsigned i = 0; i < n; i++, pos += m)
         lm_put(out, pos, m, v[i]);
      return pos;
   }
   static const unsigned tbits[5][2] = {{0, 2}, {2, 2}, {4, 1}, {5, 2}, {7, 1}};
   for (unsigned g = 0; g < n; g += 5) {
      unsigned t[5] = {0}, lo[5] = {0};
      for (unsigned j = 0; j < 5 && g + j < n; j++)
         t[j] = v[g + j] >> m, lo[j] = v[g + j] & ((1u << m) - 1);
      unsigned T = lm_trit_T[t[0] + 3 * t[1] + 9 * t[2] + 27 * t[3] + 81 * t[4]];
      for (unsigned j = 0; j < 5; j++) {
         lm_put(out, pos, m, lo[j]);
         pos += m;
         lm_put(out, pos, tbits[j][1], (T >> tbits[j][0]) & ((1u << tbits[j][1]) - 1));
         pos += tbits[j][1];
      }
   }
   return lm_ise_bits(r, n); /* a partial last group stops early */
}

/* ---- ASTC partition pattern (spec, "Partition Pattern Generation") ---- */

static uint32_t
lm_hash52(uint32_t p)
{
   p ^= p >> 15;
   p -= p << 17;
   p += p << 7;
   p += p << 4;
   p ^= p >> 5;
   p += p << 16;
   p ^= p >> 7;
   p ^= p >> 3;
   p ^= p << 6;
   p ^= p >> 17;
   return p;
}

/* 2D, 4x4 blocks are "small" (fewer than 31 texels): coordinates doubled. */
static unsigned
lm_partition(unsigned seed, unsigned x, unsigned y, unsigned count)
{
   x <<= 1, y <<= 1;
   seed += (count - 1) * 1024;
   uint32_t rnum = lm_hash52(seed);
   uint8_t seed1 = rnum & 0xf, seed2 = (rnum >> 4) & 0xf, seed3 = (rnum >> 8) & 0xf, seed4 = (rnum >> 12) & 0xf;
   uint8_t seed5 = (rnum >> 16) & 0xf, seed6 = (rnum >> 20) & 0xf, seed7 = (rnum >> 24) & 0xf, seed8 = (rnum >> 28) & 0xf;
   uint8_t seed9 = (rnum >> 18) & 0xf, seed10 = (rnum >> 22) & 0xf, seed11 = (rnum >> 26) & 0xf;
   uint8_t seed12 = ((rnum >> 30) | (rnum << 2)) & 0xf;
   seed1 *= seed1, seed2 *= seed2, seed3 *= seed3, seed4 *= seed4;
   seed5 *= seed5, seed6 *= seed6, seed7 *= seed7, seed8 *= seed8;
   seed9 *= seed9, seed10 *= seed10, seed11 *= seed11, seed12 *= seed12;
   int sh1, sh2;
   if (seed & 1) {
      sh1 = seed & 2 ? 4 : 5;
      sh2 = count == 3 ? 6 : 5;
   } else {
      sh1 = count == 3 ? 6 : 5;
      sh2 = seed & 2 ? 4 : 5;
   }
   int sh3 = seed & 0x10 ? sh1 : sh2;
   seed1 >>= sh1, seed2 >>= sh2, seed3 >>= sh1, seed4 >>= sh2;
   seed5 >>= sh1, seed6 >>= sh2, seed7 >>= sh1, seed8 >>= sh2;
   seed9 >>= sh3, seed10 >>= sh3, seed11 >>= sh3, seed12 >>= sh3;
   unsigned z = 0;
   int a = (seed1 * x + seed2 * y + seed11 * z + (rnum >> 14)) & 0x3f;
   int b = (seed3 * x + seed4 * y + seed12 * z + (rnum >> 10)) & 0x3f;
   int c = (seed5 * x + seed6 * y + seed9 * z + (rnum >> 6)) & 0x3f;
   int d = (seed7 * x + seed8 * y + seed10 * z + (rnum >> 2)) & 0x3f;
   if (count < 4)
      d = 0;
   if (count < 3)
      c = 0;
   if (a >= b && a >= c && a >= d)
      return 0;
   if (b >= c && b >= d)
      return 1;
   if (c >= d)
      return 2;
   return 3;
}

/* ---- ASTC blocks of the repack ---------------------------------------- */

struct lm_astc_part {
   unsigned cem;      /* 4 (LA direct), 8 (RGB direct) or 12 (RGBA direct) */
   uint8_t e[2][4];   /* the endpoints wanted, RGBA8 (alpha 255 for CEM 8) */
};

/* Everything the writer needs; weights are 0..levels-1 of the weight range. */
struct lm_astc_desc {
   unsigned parts, seed;
   bool dual;              /* alpha (channel 3) on plane 2 */
   unsigned wlevels;       /* 3 or 4 */
   struct lm_astc_part p[2];
   uint8_t w[16], w2[16];  /* per texel, y * 4 + x */
};

static unsigned
lm_unq_weight(unsigned levels, unsigned w)
{
   static const uint8_t q3[3] = {0, 32, 64}, q4[4] = {0, 21, 43, 64};
   return levels == 3 ? q3[w] : q4[w];
}

/* Quantizes an 8-bit endpoint value to a bit-only range (nearest after the
 * decoder's bit replication), returns the code; *unq gets what decodes.
 */
static unsigned
lm_q_color(const struct lm_range *r, unsigned v, unsigned *unq)
{
   unsigned best = 0, bd = ~0u;
   if (r->trit || r->quint)
      abort(); /* none of our layouts lands on one */
   for (unsigned c = 0; c < r->levels; c++) {
      unsigned u = 0;
      for (int sh = 8 - (int)r->bits; sh > -(int)r->bits; sh -= r->bits)
         u |= sh >= 0 ? c << sh : c >> -sh;
      u &= 0xff;
      unsigned d = u > v ? u - v : v - u;
      if (d < bd)
         bd = d, best = c, *unq = u;
   }
   return best;
}

/* What sampling an ASTC LDR UNORM texel returns, rounded to 8 bits: the
 * interpolated 16-bit value C becomes an FP16 (decode mode FP16, the
 * default), here C / 65536 truncated to 11 significant bits (1.0 for 65535).
 * lm_astc_fp16_mode picks a variant (the harness fits them on the GPU):
 * 0 C/65536 toward zero, 1 C/65536 nearest, 2 C/65535 toward zero,
 * 3 C/65535 nearest; with the UNORM8 decode mode (VK_EXT_astc_decode_mode):
 * 4 C >> 8, 5 C * 255 / 65535 rounded.
 */
static int lm_astc_fp16_mode;

static double
lm_astc_fp16(unsigned c, int mode)
{
   if (c == 65535)
      return 1.0;
   double v = mode < 2 ? c / 65536.0 : c / 65535.0;
   if (v == 0)
      return 0;
   int e;
   frexp(v, &e);                   /* v = m * 2^e, m in [0.5, 1) */
   double ulp = ldexp(1.0, e - 11); /* 11 significant bits */
   if (e - 11 < -24)
      ulp = ldexp(1.0, -24);       /* subnormal fp16 */
   return (mode & 1 ? floor(v / ulp + 0.5) : floor(v / ulp)) * ulp;
}

static unsigned
lm_astc_unorm8(unsigned c)
{
   if (lm_astc_fp16_mode == 4)
      return c >> 8;
   if (lm_astc_fp16_mode == 5)
      return (c * 255 + 32767) / 65535;
   return (unsigned)floor(lm_astc_fp16(c, lm_astc_fp16_mode) * 255.0 + 0.5);
}

/* Builds the block from the description; fills model[16][4] with the
 * decoded RGBA8 (UNORM: 16-bit interpolation of e * 257, then rounded to 8
 * bits). Returns false if the description does not fit.
 */
static bool
lm_astc_write(struct lm_astc_desc *d, uint8_t blk[16], uint8_t model[16][4])
{
   memset(blk, 0, 16);
   struct lm_range wr = d->wlevels == 3 ? lm_ranges[1] : lm_ranges[2];
   unsigned nw = d->dual ? 32 : 16, wv[32];
   for (unsigned i = 0; i < 16; i++) {
      if (d->dual)
         wv[2 * i] = d->w[i], wv[2 * i + 1] = d->w2[i];
      else
         wv[i] = d->w[i];
   }
   uint8_t ws[16] = {0};
   unsigned wbits = lm_ise_write(ws, &wr, wv, nw);

   /* block mode: 4x4 grid (layout 00: X = B + 4, Y = A + 2), H = 0 */
   unsigned R = d->wlevels == 3 ? 3 : 4;
   unsigned mode = (2u << 5) | ((R & 1) << 4) | (R >> 1) | (d->dual ? 1u << 10 : 0);
   lm_put(blk, 0, 11, mode);
   lm_put(blk, 11, 2, d->parts - 1);

   unsigned nvals = 0, cpos, extra = 0;
   for (unsigned p = 0; p < d->parts; p++)
      nvals += d->p[p].cem == 4 ? 4 : d->p[p].cem == 8 ? 6 : 8;
   if (d->parts == 1) {
      lm_put(blk, 13, 4, d->p[0].cem);
      cpos = 17;
   } else {
      lm_put(blk, 13, 10, d->seed);
      unsigned field;
      if (d->p[0].cem == d->p[1].cem) {
         field = d->p[0].cem << 2;
      } else {
         /* two classes next to each other: the lower is the base; C bits
          * pick base or base + 1; the M bits (CEM & 3) are 0 for 4, 8, 12
          */
         unsigned base = MIN2(d->p[0].cem, d->p[1].cem) >> 2;
         field = (base + 1) | ((d->p[0].cem >> 2) - base) << 2 | ((d->p[1].cem >> 2) - base) << 3;
         extra = 2; /* M1's two bits, below the weights; they are 0 */
      }
      lm_put(blk, 23, 6, field & 0x3f);
      cpos = 29;
   }
   unsigned below = 128 - wbits - extra - (d->dual ? 2 : 0);
   if (below < cpos)
      return false;
   const struct lm_range *cr = lm_color_range(below - cpos, nvals);
   if (!cr || cr->levels < 6)
      return false;

   /* endpoints, swapped where blue contraction would fire */
   unsigned code[16], n = 0;
   uint8_t ed[2][2][4]; /* decoded endpoints per partition */
   for (unsigned p = 0; p < d->parts; p++) {
      struct lm_astc_part *pp = &d->p[p];
      unsigned nc = pp->cem == 8 ? 3 : 4, u[2][4];
      unsigned c[2][4];
      if (pp->cem == 4) { /* L0, L1, A0, A1; no contraction */
         for (unsigned k = 0; k < 2; k++) {
            c[k][0] = lm_q_color(cr, pp->e[k][0], &u[k][0]);
            c[k][3] = lm_q_color(cr, pp->e[k][3], &u[k][3]);
         }
         code[n++] = c[0][0], code[n++] = c[1][0], code[n++] = c[0][3], code[n++] = c[1][3];
         for (unsigned k = 0; k < 2; k++)
            ed[p][k][0] = ed[p][k][1] = ed[p][k][2] = u[k][0], ed[p][k][3] = u[k][3];
         continue;
      }
      for (unsigned k = 0; k < 2; k++)
         for (unsigned ch = 0; ch < nc; ch++)
            c[k][ch] = lm_q_color(cr, pp->e[k][ch], &u[k][ch]);
      if (u[1][0] + u[1][1] + u[1][2] < u[0][0] + u[0][1] + u[0][2]) {
         /* swap the endpoints, mirror the weights of this partition's texels */
         for (unsigned ch = 0; ch < 4; ch++) {
            unsigned t = c[0][ch];
            c[0][ch] = c[1][ch], c[1][ch] = t;
            t = u[0][ch], u[0][ch] = u[1][ch], u[1][ch] = t;
         }
         for (unsigned i = 0; i < 16; i++)
            if ((d->parts == 1 ? 0 : lm_partition(d->seed, i & 3, i >> 2, 2)) == p) {
               d->w[i] = d->wlevels - 1 - d->w[i];
               if (d->dual)
                  d->w2[i] = d->wlevels - 1 - d->w2[i];
            }
      }
      for (unsigned ch = 0; ch < nc; ch++)
         code[n++] = c[0][ch], code[n++] = c[1][ch];
      for (unsigned k = 0; k < 2; k++) {
         for (unsigned ch = 0; ch < 3; ch++)
            ed[p][k][ch] = u[k][ch];
         ed[p][k][3] = nc == 4 ? u[k][3] : 255;
      }
   }
   /* the weights may have changed: write them again */
   for (unsigned i = 0; i < 16; i++) {
      if (d->dual)
         wv[2 * i] = d->w[i], wv[2 * i + 1] = d->w2[i];
      else
         wv[i] = d->w[i];
   }
   memset(ws, 0, sizeof(ws));
   lm_ise_write(ws, &wr, wv, nw);
   for (unsigned k = 0; k < wbits; k++)
      if (lm_get(ws, k))
         blk[(127 - k) >> 3] |= 1u << ((127 - k) & 7);
   uint8_t cs[16] = {0};
   unsigned cbits = lm_ise_write(cs, cr, code, n);
   for (unsigned k = 0; k < cbits; k++)
      if (lm_get(cs, k))
         blk[(cpos + k) >> 3] |= 1u << ((cpos + k) & 7);
   if (d->dual)
      lm_put(blk, 128 - wbits - extra - 2, 2, 3); /* CCS: alpha */

   for (unsigned i = 0; i < 16; i++) {
      unsigned p = d->parts == 1 ? 0 : lm_partition(d->seed, i & 3, i >> 2, 2);
      for (unsigned ch = 0; ch < 4; ch++) {
         unsigned w = lm_unq_weight(d->wlevels, d->dual && ch == 3 ? d->w2[i] : d->w[i]);
         unsigned c0 = ed[p][0][ch] * 257, c1 = ed[p][1][ch] * 257;
         unsigned c = (c0 * (64 - w) + c1 * w + 32) >> 6;
         model[i][ch] = lm_astc_unorm8(c);
      }
   }
   return true;
}

/* The BC1 palette (RGBA8, as the exact decode gives it) and indices. */
static void
lm_bc1_palette(const uint8_t *b, bool alpha, uint8_t pal[4][4], unsigned idx[16], bool *four)
{
   unsigned c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
   *four = c0 > c1;
   uint8_t fake[8];
   memcpy(fake, b, 4);
   for (unsigned k = 0; k < 4; k++) {
      /* a block whose texel 0 has index k: the reference decodes it */
      uint32_t ind = k;
      memcpy(fake + 4, &ind, 4);
      ref_s3tc_color(fake, 0, false, alpha, pal[k]);
   }
   uint32_t bits = b[4] | b[5] << 8 | b[6] << 16 | (uint32_t)b[7] << 24;
   for (unsigned t = 0; t < 16; t++)
      idx[t] = (bits >> (2 * t)) & 3;
}

static unsigned
lm_err4(const uint8_t a[4], const uint8_t b[4])
{
   unsigned e = 0;
   for (unsigned c = 0; c < 4; c++)
      e += (a[c] - b[c]) * (a[c] - b[c]);
   return e;
}

/* 1: for BC1_RGBA, the RGB of transparent texels does not count (only their
 * alpha), so the dual-plane block wins at cut-out edges; not exact for the
 * spec (BC1 says transparent black), measured as an option
 */
static int lm_bc1_ignore_transparent_rgb;

static unsigned
lm_cand_err(const uint8_t m[4], const uint8_t pal[4][4], unsigned idx, bool alpha)
{
   if (alpha && idx == 3 && lm_bc1_ignore_transparent_rgb && pal[3][3] == 0)
      return (unsigned)m[3] * m[3] * 16;
   return lm_err4(m, pal[idx]);
}

struct lm_stats {
   unsigned long four, three, black_2p, black_cem4, black_dual;
   unsigned last; /* the last block's kind: 0 four, 1 three, 2 2-partition, 3 black alone, 4 dual */
};

/* BC1 (8 bytes) -> ASTC 4x4 (16 bytes); model gets the expected decode. */
static void
lm_bc1_to_astc(const uint8_t *b, bool alpha, uint8_t out[16], uint8_t model[16][4], struct lm_stats *st)
{
   uint8_t pal[4][4];
   unsigned idx[16];
   bool four, has3 = false;
   lm_bc1_palette(b, alpha, pal, idx, &four);
   for (unsigned t = 0; t < 16; t++)
      has3 |= !four && idx[t] == 3;

   struct lm_astc_desc d = {.parts = 1};
   d.p[0].cem = 8;
   memcpy(d.p[0].e[0], pal[0], 4);
   memcpy(d.p[0].e[1], pal[1], 4);
   if (four || !has3) {
      static const uint8_t map4[4] = {0, 3, 1, 2}, map3[4] = {0, 2, 1, 0};
      d.wlevels = four ? 4 : 3;
      for (unsigned t = 0; t < 16; t++)
         d.w[t] = four ? map4[idx[t]] : map3[idx[t]];
      if (!lm_astc_write(&d, out, model))
         abort();
      if (four)
         st->four++, st->last = 0;
      else
         st->three++, st->last = 1;
      return;
   }

   /* Three colours and black: search the 2-partition patterns. Partition L
    * holds the c0-c1 line (indices 0, 2, 1 -> weights 0, 1, 2 of 3); B holds
    * black and one colour X (weights 0, 1, 2 from black to X).
    */
   unsigned best_err = ~0u;
   uint8_t best_blk[16] = {0}, best_model[16][4] = {{0}};
   bool best_dual = false, best_cem4 = false;
   for (unsigned seed = 0; seed < 1024; seed++) {
      for (unsigned bpart = 0; bpart < 2; bpart++) {
         unsigned part[16], cnt[2] = {0};
         for (unsigned t = 0; t < 16; t++)
            part[t] = lm_partition(seed, t & 3, t >> 2, 2), cnt[part[t]]++;
         /* black texels in the line partition: cheap reject first */
         unsigned err = 0;
         for (unsigned t = 0; t < 16 && err < best_err; t++)
            if (part[t] != bpart && idx[t] == 3) {
               unsigned e = ~0u;
               for (unsigned k = 0; k < 3; k++)
                  if (lm_err4(pal[k], pal[3]) < e)
                     e = lm_err4(pal[k], pal[3]);
               err += e;
            }
         if (err >= best_err)
            continue;
         /* B holds only black texels: a constant-black CEM 4 partition
          * leaves more bits to the line's endpoints (7 instead of 5 or 6)
          */
         bool pure = true;
         for (unsigned t = 0; t < 16; t++)
            pure &= part[t] != bpart || idx[t] == 3;
         if (pure) {
            struct lm_astc_desc dd = {.parts = 2, .seed = seed, .wlevels = 3};
            struct lm_astc_part *L = &dd.p[bpart ^ 1], *B = &dd.p[bpart];
            L->cem = 8;
            memcpy(L->e[0], pal[0], 4);
            memcpy(L->e[1], pal[1], 4);
            B->cem = 4;
            memset(B->e, 0, sizeof(B->e));
            B->e[0][3] = B->e[1][3] = pal[3][3];
            static const uint8_t map3[4] = {0, 2, 1, 1};
            unsigned e0 = lm_err4(pal[0], pal[3]), e1 = lm_err4(pal[1], pal[3]), e2 = lm_err4(pal[2], pal[3]);
            unsigned wz = e0 <= e1 && e0 <= e2 ? 0 : e1 <= e2 ? 2 : 1;
            for (unsigned t = 0; t < 16; t++)
               dd.w[t] = part[t] == bpart ? 0 : idx[t] == 3 ? wz : map3[idx[t]];
            uint8_t blk[16], mdl[16][4];
            if (!lm_astc_write(&dd, blk, mdl))
               abort();
            unsigned real = 0;
            for (unsigned t = 0; t < 16; t++)
               real += lm_cand_err(mdl[t], pal, idx[t], alpha);
            if (real < best_err) {
               best_err = real, best_dual = false, best_cem4 = true;
               memcpy(best_blk, blk, 16);
               memcpy(best_model, mdl, sizeof(mdl));
            }
            if (!best_err)
               goto done;
         }
         /* X: the colour that serves B's other texels best */
         unsigned bx = 0, bxe = ~0u;
         for (unsigned x = 0; x < 3; x++) {
            uint8_t mid[4];
            for (unsigned c = 0; c < 4; c++)
               mid[c] = (pal[3][c] + pal[x][c] + 1) / 2;
            unsigned e = 0;
            for (unsigned t = 0; t < 16; t++)
               if (part[t] == bpart && idx[t] != 3) {
                  unsigned a = lm_err4(pal[idx[t]], pal[x]), m = lm_err4(pal[idx[t]], mid), z = lm_err4(pal[idx[t]], pal[3]);
                  e += a < m ? (a < z ? a : z) : (m < z ? m : z);
               }
            if (e < bxe)
               bxe = e, bx = x;
         }
         err += bxe;
         if (err >= best_err)
            continue;
         struct lm_astc_desc dd = {.parts = 2, .seed = seed, .wlevels = 3};
         struct lm_astc_part *L = &dd.p[bpart ^ 1], *B = &dd.p[bpart];
         L->cem = 8;
         memcpy(L->e[0], pal[0], 4);
         memcpy(L->e[1], pal[1], 4);
         B->cem = alpha ? 12 : 8;
         memcpy(B->e[0], pal[3], 4);
         memcpy(B->e[1], pal[bx], 4);
         uint8_t mid[4];
         for (unsigned c = 0; c < 4; c++)
            mid[c] = (pal[3][c] + pal[bx][c] + 1) / 2;
         for (unsigned t = 0; t < 16; t++) {
            if (part[t] != bpart) {
               static const uint8_t map3[4] = {0, 2, 1, 1};
               unsigned w = map3[idx[t]];
               if (idx[t] == 3) { /* nearest line colour */
                  unsigned e0 = lm_err4(pal[0], pal[3]), e1 = lm_err4(pal[1], pal[3]), e2 = lm_err4(pal[2], pal[3]);
                  w = e0 <= e1 && e0 <= e2 ? 0 : e1 <= e2 ? 2 : 1;
               }
               dd.w[t] = w;
            } else {
               unsigned z = lm_err4(pal[idx[t]], pal[3]), m = lm_err4(pal[idx[t]], mid), a = lm_err4(pal[idx[t]], pal[bx]);
               dd.w[t] = z <= m && z <= a ? 0 : m <= a ? 1 : 2;
            }
         }
         uint8_t blk[16], mdl[16][4];
         if (!lm_astc_write(&dd, blk, mdl))
            abort();
         unsigned real = 0;
         for (unsigned t = 0; t < 16; t++)
            real += lm_cand_err(mdl[t], pal, idx[t], alpha);
         if (real < best_err) {
            best_err = real, best_dual = false, best_cem4 = false;
            memcpy(best_blk, blk, 16);
            memcpy(best_model, mdl, sizeof(mdl));
         }
         if (!best_err)
            goto done;
      }
   }
   if (alpha) {
      /* dual plane: RGB on the line, alpha 0 or 1 on its own weights */
      struct lm_astc_desc dd = {.parts = 1, .dual = true, .wlevels = 3};
      dd.p[0].cem = 12;
      memcpy(dd.p[0].e[0], pal[0], 4);
      memcpy(dd.p[0].e[1], pal[1], 4);
      dd.p[0].e[0][3] = 0;
      dd.p[0].e[1][3] = 255;
      static const uint8_t map3[4] = {0, 2, 1, 1};
      unsigned e0 = lm_err4(pal[0], pal[3]), e1 = lm_err4(pal[1], pal[3]), e2 = lm_err4(pal[2], pal[3]);
      unsigned wz = e0 <= e1 && e0 <= e2 ? 0 : e1 <= e2 ? 2 : 1;
      for (unsigned t = 0; t < 16; t++) {
         dd.w[t] = idx[t] == 3 ? wz : map3[idx[t]];
         dd.w2[t] = idx[t] == 3 ? 0 : 2;
      }
      uint8_t blk[16], mdl[16][4];
      if (lm_astc_write(&dd, blk, mdl)) {
         unsigned real = 0;
         for (unsigned t = 0; t < 16; t++)
            real += lm_cand_err(mdl[t], pal, idx[t], alpha);
         if (real < best_err) {
            best_err = real, best_dual = true, best_cem4 = false;
            memcpy(best_blk, blk, 16);
            memcpy(best_model, mdl, sizeof(mdl));
         }
      }
   }
done:
   memcpy(out, best_blk, 16);
   memcpy(model, best_model, sizeof(best_model));
   if (best_dual)
      st->black_dual++, st->last = 4;
   else if (best_cem4)
      st->black_cem4++, st->last = 3;
   else
      st->black_2p++, st->last = 2;
}

/* ---- EAC R11 ----------------------------------------------------------- */

static const int lm_eac_mod[16][8] = {
   {-3, -6, -9, -15, 2, 5, 8, 14}, {-3, -7, -10, -13, 2, 6, 9, 12}, {-2, -5, -8, -13, 1, 4, 7, 12},
   {-2, -4, -6, -13, 1, 3, 5, 12}, {-3, -6, -8, -12, 2, 5, 7, 11}, {-3, -7, -9, -11, 2, 6, 8, 10},
   {-4, -7, -8, -11, 3, 6, 7, 10}, {-3, -5, -8, -11, 2, 4, 7, 10}, {-2, -6, -8, -10, 1, 5, 7, 9},
   {-2, -5, -8, -10, 1, 4, 7, 9},  {-2, -4, -8, -10, 1, 3, 7, 9},  {-2, -5, -7, -10, 1, 4, 6, 9},
   {-3, -4, -7, -10, 2, 3, 6, 9},  {-1, -2, -3, -10, 0, 1, 2, 9},  {-4, -6, -8, -9, 3, 5, 7, 8},
   {-3, -5, -7, -9, 2, 4, 6, 8},
};

/* 1: try every multiplier and more base values (the harness's bound on
 * what a better EAC search could reach)
 */
static int lm_eac_full;

/* The 11-bit value (unsigned 0..2047, signed -1023..1023). */
static int
lm_eac_value(int base, unsigned mult, unsigned table, unsigned k, bool snorm)
{
   int mod = lm_eac_mod[table][k];
   int v = snorm ? base * 8 : base * 8 + 4;
   v += mult ? mod * (int)mult * 8 : mod;
   if (snorm)
      return v < -1023 ? -1023 : v > 1023 ? 1023 : v;
   return v < 0 ? 0 : v > 2047 ? 2047 : v;
}

/* The decoded value as a real number, the way the format defines it. */
static double
lm_eac_real(int v, bool snorm)
{
   return snorm ? v / 1023.0 : v / 2047.0;
}

/* tgt: the 16 exact values in [0,1] or [-1,1], texel y * 4 + x. Writes the
 * 8-byte block; model gets the decoded values.
 */
static void
lm_eac_encode(const double tgt[16], bool snorm, uint8_t out[8], double model[16])
{
   double s = snorm ? 1023.0 : 2047.0, t[16], lo = 1e9, hi = -1e9;
   /* distinct values with their counts (BC4 has at most 8) */
   double uv[16];
   unsigned cnt[16], nu = 0;
   for (unsigned i = 0; i < 16; i++) {
      t[i] = tgt[i] * s;
      lo = t[i] < lo ? t[i] : lo;
      hi = t[i] > hi ? t[i] : hi;
      unsigned j;
      for (j = 0; j < nu && uv[j] != t[i]; j++)
         ;
      if (j == nu)
         uv[nu] = t[i], cnt[nu++] = 0;
      cnt[j]++;
   }
   double range = hi - lo, best = 1e30;
   int bb = 0;
   unsigned bm = 0, bt = 0;
   for (unsigned tb = 0; tb < 16; tb++) {
      int mn = lm_eac_mod[tb][3], mx = lm_eac_mod[tb][7];
      for (unsigned mult = 0; mult < 16; mult++) {
         double sc = mult ? mult * 8.0 : 1.0, span = sc * (mx - mn);
         /* multipliers whose span fits the block's range */
         if (!lm_eac_full && mult > 1 && (span < range * 0.6 || span > range * 1.8 + 16))
            continue;
         double off = snorm ? 0 : 4;
         double cands[3] = {(lo - off - mn * sc) / 8, (hi - off - mx * sc) / 8, 0};
         cands[2] = (cands[0] + cands[1]) / 2;
         int tried[32], nt = 0;
         for (unsigned c = 0; c < 3; c++)
            for (int dlt = lm_eac_full ? -4 : -1; dlt <= (lm_eac_full ? 5 : 2); dlt++) {
               int base = (int)floor(cands[c]) + dlt;
               int bmin = snorm ? -127 : 0, bmax = snorm ? 127 : 255;
               base = base < bmin ? bmin : base > bmax ? bmax : base;
               bool dup = false;
               for (int q = 0; q < nt; q++)
                  dup |= tried[q] == base;
               if (dup)
                  continue;
               tried[nt++] = base;
               int val[8];
               for (unsigned k = 0; k < 8; k++)
                  val[k] = lm_eac_value(base, mult, tb, k, snorm);
               double e = 0;
               for (unsigned j = 0; j < nu && e < best; j++) {
                  double m = 1e30;
                  for (unsigned k = 0; k < 8; k++) {
                     double dd = (uv[j] - val[k]) * (uv[j] - val[k]);
                     m = dd < m ? dd : m;
                  }
                  e += m * cnt[j];
               }
               if (e < best)
                  best = e, bb = base, bm = mult, bt = tb;
            }
      }
   }
   uint64_t ind = 0;
   for (unsigned i = 0; i < 16; i++) {
      unsigned x = i & 3, y = i >> 2, bk = 0;
      double m = 1e30;
      for (unsigned k = 0; k < 8; k++) {
         int v = lm_eac_value(bb, bm, bt, k, snorm);
         double dd = (t[i] - v) * (t[i] - v);
         if (dd < m)
            m = dd, bk = k;
      }
      model[i] = lm_eac_real(lm_eac_value(bb, bm, bt, bk, snorm), snorm);
      ind |= (uint64_t)bk << (45 - 3 * (x * 4 + y)); /* column-major, MSB first */
   }
   out[0] = (uint8_t)bb;
   out[1] = bm << 4 | bt;
   for (unsigned k = 0; k < 6; k++)
      out[2 + k] = ind >> (40 - 8 * k);
}

#endif

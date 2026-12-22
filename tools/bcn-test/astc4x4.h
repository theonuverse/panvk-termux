/*
 * ASTC 4x4, 2D: a block writer and a decoder on the CPU, our own code from
 * the Khronos Data Format spec (chapter "ASTC Compressed Texture Image
 * Formats"). The reference for the low-memory BC paths that store ASTC.
 *
 * Only 4x4 weight grids (one weight per texel, no infill), every partition
 * count, dual plane, every endpoint mode, LDR and HDR.
 *
 * struct a4_layout says where everything is for a combination of these;
 * a4_write() puts codes there, a4_decode() is the inverse up to texels. The
 * bits that belong to nothing (between the endpoint codes and the fields
 * below the weights) are the "spare" bits.
 */

#ifndef ASTC4X4_H
#define ASTC4X4_H

#include <stdbool.h>
#include <stdint.h>
#include <string.h>

/* ---- ranges ----------------------------------------------------------- */

struct a4_range {
   uint16_t levels;
   uint8_t trit, quint, bits;
};
static const struct a4_range a4_ranges[21] = {
   {2, 0, 0, 1},   {3, 1, 0, 0},   {4, 0, 0, 2},   {5, 0, 1, 0},   {6, 1, 0, 1},   {8, 0, 0, 3},   {10, 0, 1, 1},
   {12, 1, 0, 2},  {16, 0, 0, 4},  {20, 0, 1, 2},  {24, 1, 0, 3},  {32, 0, 0, 5},  {40, 0, 1, 3},  {48, 1, 0, 4},
   {64, 0, 0, 6},  {80, 0, 1, 4},  {96, 1, 0, 5},  {128, 0, 0, 7}, {160, 0, 1, 5}, {192, 1, 0, 6}, {256, 0, 0, 8},
};
#define A4_WEIGHT_RANGES 12 /* 2 .. 32 levels */

static inline unsigned
a4_ise_bits(unsigned range, unsigned n)
{
   const struct a4_range *r = &a4_ranges[range];
   return n * r->bits + (r->trit ? (8 * n + 4) / 5 : 0) + (r->quint ? (7 * n + 2) / 3 : 0);
}

/* the largest colour range whose n values fit; -1 below 6 levels (illegal) */
static inline int
a4_color_range(int avail, unsigned n)
{
   for (int i = 20; i >= 4; i--)
      if ((int)a4_ise_bits(i, n) <= avail)
         return i;
   return -1;
}

/* ---- trits, quints ---------------------------------------------------- */

static uint8_t a4_trit_of[256][5], a4_trit_T[243];
static uint8_t a4_quint_of[128][3], a4_quint_Q[125];
/* unquantized value of each code, per range */
static uint8_t a4_unq_w[A4_WEIGHT_RANGES][32];
static uint8_t a4_unq_c[21][256];
/* the code of a level counted from the smallest value up, and back */
static uint8_t a4_rank_w[A4_WEIGHT_RANGES][32];
/* nearest code for an 8-bit value (the lower value on ties) */
static uint8_t a4_near_c[21][256];
/* 2-, 3- and 4-partition patterns: partition of texel t, two bits each */
static uint32_t a4_pat[3][1024];

static inline unsigned
a4_rep(unsigned v, unsigned from, unsigned to)
{
   unsigned u = 0;
   for (int sh = (int)to - (int)from; sh > -(int)from; sh -= from)
      u |= sh >= 0 ? v << sh : v >> -sh;
   return u & ((1u << to) - 1);
}

static unsigned
a4_unquant_weight(unsigned range, unsigned code)
{
   const struct a4_range *r = &a4_ranges[range];
   unsigned D = code >> r->bits, m = code & ((1u << r->bits) - 1), u;
   if (!r->trit && !r->quint) {
      u = a4_rep(m, r->bits, 6);
   } else if (!r->bits) {
      static const uint8_t t3[3] = {0, 32, 63}, q5[5] = {0, 16, 32, 47, 63};
      u = r->trit ? t3[D] : q5[D];
   } else {
      unsigned a = m & 1, b = (m >> 1) & 1, c = (m >> 2) & 1, A = a ? 0x7f : 0, B = 0, C;
      if (r->trit) {
         C = r->bits == 1 ? 50 : r->bits == 2 ? 23 : 11;
         if (r->bits == 2)
            B = b << 6 | b << 2 | b;
         else if (r->bits == 3)
            B = c << 6 | b << 5 | c << 1 | b;
      } else {
         C = r->bits == 1 ? 28 : 13;
         if (r->bits == 2)
            B = b << 6 | b << 1;
      }
      u = D * C + B;
      u ^= A;
      u = (A & 0x20) | (u >> 2);
   }
   return u > 32 ? u + 1 : u;
}

static unsigned
a4_unquant_color(unsigned range, unsigned code)
{
   const struct a4_range *r = &a4_ranges[range];
   unsigned D = code >> r->bits, m = code & ((1u << r->bits) - 1);
   if (!r->trit && !r->quint)
      return a4_rep(m, r->bits, 8);
   unsigned A = m & 1 ? 0x1ff : 0, b = (m >> 1) & 1, c = (m >> 2) & 1, d = (m >> 3) & 1, e = (m >> 4) & 1,
            f = (m >> 5) & 1, B = 0, C = 0;
   if (r->trit) {
      switch (r->bits) {
      case 1: C = 204; break;
      case 2: C = 93, B = b << 8 | b << 4 | b << 2 | b << 1; break;
      case 3: C = 44, B = c << 8 | b << 7 | c << 3 | b << 2 | c << 1 | b; break;
      case 4: C = 22, B = d << 8 | c << 7 | b << 6 | d << 2 | c << 1 | b; break;
      case 5: C = 11, B = e << 8 | d << 7 | c << 6 | b << 5 | e << 1 | d; break;
      case 6: C = 5, B = f << 8 | e << 7 | d << 6 | c << 5 | b << 4 | f; break;
      }
   } else {
      switch (r->bits) {
      case 1: C = 113; break;
      case 2: C = 54, B = b << 8 | b << 3 | b << 2; break;
      case 3: C = 26, B = c << 8 | b << 7 | c << 2 | b << 1 | c; break;
      case 4: C = 13, B = d << 8 | c << 7 | b << 6 | d << 1 | c; break;
      case 5: C = 6, B = e << 8 | d << 7 | c << 6 | b << 5 | e; break;
      }
   }
   unsigned T = D * C + B;
   T ^= A;
   return (A & 0x80) | (T >> 2);
}

static uint32_t
a4_hash52(uint32_t p)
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

/* 2D, 4x4 blocks count as small: the coordinates are doubled */
static unsigned
a4_partition(unsigned seed, unsigned x, unsigned y, unsigned count)
{
   x <<= 1, y <<= 1;
   seed += (count - 1) * 1024;
   uint32_t rnum = a4_hash52(seed);
   uint8_t s[8];
   for (unsigned i = 0; i < 8; i++) {
      s[i] = (rnum >> (4 * i)) & 0xf;
      s[i] *= s[i];
   }
   int sh1, sh2;
   if (seed & 1)
      sh1 = seed & 2 ? 4 : 5, sh2 = count == 3 ? 6 : 5;
   else
      sh1 = count == 3 ? 6 : 5, sh2 = seed & 2 ? 4 : 5;
   for (unsigned i = 0; i < 8; i++)
      s[i] >>= i & 1 ? sh2 : sh1;
   int a = (s[0] * x + s[1] * y + (rnum >> 14)) & 0x3f;
   int b = (s[2] * x + s[3] * y + (rnum >> 10)) & 0x3f;
   int c = (s[4] * x + s[5] * y + (rnum >> 6)) & 0x3f;
   int d = (s[6] * x + s[7] * y + (rnum >> 2)) & 0x3f;
   if (count < 4)
      d = 0;
   if (count < 3)
      c = 0;
   if (a >= b && a >= c && a >= d)
      return 0;
   if (b >= c && b >= d)
      return 1;
   return c >= d ? 2 : 3;
}

static void
a4_init(void)
{
   memset(a4_trit_T, 0xff, sizeof(a4_trit_T));
   bool seen[243] = {0}, qseen[125] = {0};
   for (unsigned T = 0; T < 256; T++) {
      unsigned C, t[5];
      if (((T >> 2) & 7) == 7) {
         C = ((T >> 5) & 7) << 2 | (T & 3);
         t[4] = t[3] = 2;
      } else {
         C = T & 0x1f;
         if (((T >> 5) & 3) == 3)
            t[4] = 2, t[3] = (T >> 7) & 1;
         else
            t[4] = (T >> 7) & 1, t[3] = (T >> 5) & 3;
      }
      if ((C & 3) == 3)
         t[2] = 2, t[1] = (C >> 4) & 1, t[0] = ((C >> 3) & 1) << 1 | ((C >> 2) & ~(C >> 3) & 1);
      else if (((C >> 2) & 3) == 3)
         t[2] = 2, t[1] = 2, t[0] = C & 3;
      else
         t[2] = (C >> 4) & 1, t[1] = (C >> 2) & 3, t[0] = ((C >> 1) & 1) << 1 | (C & ~(C >> 1) & 1);
      unsigned i = 0;
      for (int j = 4; j >= 0; j--)
         i = i * 3 + t[j], a4_trit_of[T][j] = t[j];
      if (!seen[i])
         seen[i] = true, a4_trit_T[i] = T;
   }
   for (unsigned Q = 0; Q < 128; Q++) {
      unsigned q[3], C;
      if (((Q >> 1) & 3) == 3 && !((Q >> 5) & 3)) {
         unsigned n0 = ~Q & 1;
         q[2] = (Q & 1) << 2 | ((Q >> 4) & n0) << 1 | ((Q >> 3) & n0);
         q[1] = q[0] = 4;
      } else {
         if (((Q >> 1) & 3) == 3)
            q[2] = 4, C = ((Q >> 3) & 3) << 3 | (~(Q >> 5) & 3) << 1 | (Q & 1);
         else
            q[2] = (Q >> 5) & 3, C = Q & 0x1f;
         if ((C & 7) == 5)
            q[1] = 4, q[0] = (C >> 3) & 3;
         else
            q[1] = (C >> 3) & 3, q[0] = C & 7;
      }
      unsigned i = q[0] + 5 * q[1] + 25 * q[2];
      for (unsigned j = 0; j < 3; j++)
         a4_quint_of[Q][j] = q[j];
      if (!qseen[i])
         qseen[i] = true, a4_quint_Q[i] = Q;
   }
   for (unsigned r = 0; r < A4_WEIGHT_RANGES; r++) {
      unsigned n = a4_ranges[r].levels;
      for (unsigned c = 0; c < n; c++)
         a4_unq_w[r][c] = a4_unquant_weight(r, c);
      for (unsigned c = 0; c < n; c++) {
         unsigned rank = 0;
         for (unsigned k = 0; k < n; k++)
            rank += a4_unq_w[r][k] < a4_unq_w[r][c];
         a4_rank_w[r][rank] = c;
      }
   }
   for (unsigned r = 0; r < 21; r++) {
      for (unsigned c = 0; c < a4_ranges[r].levels; c++)
         a4_unq_c[r][c] = a4_unquant_color(r, c);
      for (unsigned v = 0; v < 256; v++) {
         unsigned bd = 1000, bu = 1000;
         for (unsigned c = 0; c < a4_ranges[r].levels; c++) {
            unsigned u = a4_unq_c[r][c], dd = u > v ? u - v : v - u;
            if (dd < bd || (dd == bd && u < bu))
               bd = dd, bu = u, a4_near_c[r][v] = c;
         }
      }
   }
   for (unsigned n = 2; n <= 4; n++)
      for (unsigned s = 0; s < 1024; s++) {
         uint32_t m = 0;
         for (unsigned t = 0; t < 16; t++)
            m |= a4_partition(s, t & 3, t >> 2, n) << (2 * t);
         a4_pat[n - 2][s] = m;
      }
}

/* ---- layout ------------------------------------------------------------ */

typedef unsigned __int128 a4_u128;

struct a4_layout {
   uint8_t wrange, parts, dual;
   uint8_t cem[4];
   /* derived */
   uint8_t crange, nvals, nweights;
   uint8_t color_pos, color_bits, weight_bits, extra_bits, spare_pos, spare_bits;
};

static inline unsigned
a4_cem_vals(unsigned cem)
{
   return ((cem >> 2) + 1) * 2;
}

/* Fills in the derived fields; false: not a legal block. */
static bool
a4_layout_init(struct a4_layout *l)
{
   l->nweights = l->dual ? 32 : 16;
   l->weight_bits = a4_ise_bits(l->wrange, l->nweights);
   if (l->weight_bits > 96 || l->weight_bits < 24 || (l->dual && l->parts == 4))
      return false;
   l->nvals = 0;
   bool same = true;
   unsigned lo = 3, hi = 0;
   for (unsigned p = 0; p < l->parts; p++) {
      unsigned c = l->cem[p] >> 2;
      l->nvals += a4_cem_vals(l->cem[p]);
      same &= l->cem[p] == l->cem[0];
      lo = c < lo ? c : lo, hi = c > hi ? c : hi;
   }
   if (l->nvals > 18 || (!same && hi - lo > 1))
      return false;
   l->color_pos = l->parts == 1 ? 17 : 29;
   l->extra_bits = same || l->parts == 1 ? 0 : 3 * l->parts - 4;
   int avail = 128 - l->weight_bits - l->extra_bits - (l->dual ? 2 : 0) - l->color_pos;
   int cr = a4_color_range(avail, l->nvals);
   if (cr < 0)
      return false;
   l->crange = cr;
   l->color_bits = a4_ise_bits(cr, l->nvals);
   l->spare_pos = l->color_pos + l->color_bits;
   l->spare_bits = avail - l->color_bits;
   return true;
}

/* ---- integer sequences ------------------------------------------------- */

static a4_u128
a4_ise_pack(unsigned range, const uint8_t *v, unsigned n)
{
   const struct a4_range *r = &a4_ranges[range];
   unsigned m = r->bits, pos = 0, total = a4_ise_bits(range, n);
   a4_u128 o = 0;
   if (!r->trit && !r->quint) {
      for (unsigned i = 0; i < n; i++)
         o |= (a4_u128)v[i] << (m * i);
      return o;
   }
   unsigned g = r->trit ? 5 : 3;
   static const uint8_t tb[5][2] = {{0, 2}, {2, 2}, {4, 1}, {5, 2}, {7, 1}}, qb[3][2] = {{0, 3}, {3, 2}, {5, 2}};
   for (unsigned i = 0; i < n; i += g) {
      unsigned hi = 0, mul = 1;
      for (unsigned j = 0; j < g; j++) {
         if (i + j < n)
            hi += (v[i + j] >> m) * mul;
         mul *= r->trit ? 3 : 5;
      }
      unsigned T = r->trit ? a4_trit_T[hi] : a4_quint_Q[hi];
      for (unsigned j = 0; j < g; j++) {
         unsigned lo = i + j < n ? v[i + j] & ((1u << m) - 1) : 0;
         o |= (a4_u128)lo << pos, pos += m;
         const uint8_t *f = r->trit ? tb[j] : qb[j];
         o |= (a4_u128)((T >> f[0]) & ((1u << f[1]) - 1)) << pos, pos += f[1];
      }
   }
   return total >= 128 ? o : o & (((a4_u128)1 << total) - 1);
}

static void
a4_ise_unpack(unsigned range, a4_u128 in, uint8_t *v, unsigned n)
{
   const struct a4_range *r = &a4_ranges[range];
   unsigned m = r->bits, pos = 0, mask = (1u << m) - 1, total = a4_ise_bits(range, n);
   /* what a last, partial group does not store reads as zero */
   in &= ((a4_u128)1 << total) - 1;
   if (!r->trit && !r->quint) {
      for (unsigned i = 0; i < n; i++)
         v[i] = (unsigned)(in >> (m * i)) & mask;
      return;
   }
   unsigned g = r->trit ? 5 : 3;
   static const uint8_t tb[5][2] = {{0, 2}, {2, 2}, {4, 1}, {5, 2}, {7, 1}}, qb[3][2] = {{0, 3}, {3, 2}, {5, 2}};
   for (unsigned i = 0; i < n; i += g) {
      unsigned T = 0, lo[5];
      for (unsigned j = 0; j < g; j++) {
         lo[j] = (unsigned)(in >> pos) & mask, pos += m;
         const uint8_t *f = r->trit ? tb[j] : qb[j];
         T |= ((unsigned)(in >> pos) & ((1u << f[1]) - 1)) << f[0], pos += f[1];
      }
      for (unsigned j = 0; j < g && i + j < n; j++)
         v[i + j] = (r->trit ? a4_trit_of[T][j] : a4_quint_of[T][j]) << m | lo[j];
   }
}

static inline a4_u128
a4_reverse(a4_u128 v)
{
   uint64_t p[2] = {(uint64_t)v, (uint64_t)(v >> 64)}, o[2];
   for (unsigned k = 0; k < 2; k++) {
      uint64_t x = __builtin_bswap64(p[k]);
      x = (x >> 4 & 0x0f0f0f0f0f0f0f0full) | (x & 0x0f0f0f0f0f0f0f0full) << 4;
      x = (x >> 2 & 0x3333333333333333ull) | (x & 0x3333333333333333ull) << 2;
      x = (x >> 1 & 0x5555555555555555ull) | (x & 0x5555555555555555ull) << 1;
      o[k] = x;
   }
   return (a4_u128)o[0] << 64 | o[1];
}

/* codes: endpoint values partition by partition; weights: codes, texel by
 * texel (dual: plane 1, plane 2 of texel 0, then of texel 1, ...); spare:
 * the unused bits, bit 0 at spare_pos.
 */
static a4_u128
a4_write(const struct a4_layout *l, unsigned seed, unsigned ccs, const uint8_t *codes, const uint8_t *weights,
         a4_u128 spare)
{
   static const uint8_t R_of[A4_WEIGHT_RANGES][2] = {{2, 0}, {3, 0}, {4, 0}, {5, 0}, {6, 0}, {7, 0},
                                                      {2, 1}, {3, 1}, {4, 1}, {5, 1}, {6, 1}, {7, 1}};
   unsigned R = R_of[l->wrange][0], H = R_of[l->wrange][1];
   a4_u128 b = (R >> 1) | (R & 1) << 4 | 2u << 5 | H << 9 | (unsigned)l->dual << 10;
   b |= (a4_u128)(l->parts - 1) << 11;
   unsigned below = 128 - l->weight_bits;
   if (l->parts == 1) {
      b |= (a4_u128)l->cem[0] << 13;
   } else {
      b |= (a4_u128)seed << 13;
      if (!l->extra_bits) {
         b |= (a4_u128)l->cem[0] << 25;
      } else {
         unsigned base = 3;
         for (unsigned p = 0; p < l->parts; p++)
            base = (l->cem[p] >> 2u) < base ? l->cem[p] >> 2 : base;
         unsigned f = base + 1;
         for (unsigned p = 0; p < l->parts; p++) {
            f |= ((l->cem[p] >> 2) - base) << (2 + p);
            f |= (unsigned)(l->cem[p] & 3) << (2 + l->parts + 2 * p);
         }
         b |= (a4_u128)(f & 63) << 23;
         b |= (a4_u128)(f >> 6) << (below - l->extra_bits);
      }
   }
   if (l->dual)
      b |= (a4_u128)ccs << (below - l->extra_bits - 2);
   b |= a4_ise_pack(l->crange, codes, l->nvals) << l->color_pos;
   b |= a4_reverse(a4_ise_pack(l->wrange, weights, l->nweights));
   if (l->spare_bits)
      b |= (spare & (((a4_u128)1 << l->spare_bits) - 1)) << l->spare_pos;
   return b;
}

/* The block's layout, its codes and weights. False: a void extent, a
 * reserved mode or not a 4x4 grid (none of which our encoders write).
 */
static bool
a4_read(a4_u128 b, struct a4_layout *l, unsigned *seed, unsigned *ccs, uint8_t codes[18], uint8_t weights[32],
        a4_u128 *spare)
{
   unsigned mode = (unsigned)b & 0x7ff;
   if ((mode & 3) == 0 || (mode & 0x1ec) != 2u << 5)
      return false;
   unsigned R = (mode & 3) << 1 | ((mode >> 4) & 1), H = (mode >> 9) & 1;
   memset(l, 0, sizeof(*l));
   l->wrange = R - 2 + 6 * H;
   l->dual = (mode >> 10) & 1;
   l->parts = ((unsigned)(b >> 11) & 3) + 1;
   unsigned below = 128 - a4_ise_bits(l->wrange, l->dual ? 32 : 16);
   *seed = 0;
   if (l->parts == 1) {
      l->cem[0] = (unsigned)(b >> 13) & 15;
   } else {
      *seed = (unsigned)(b >> 13) & 1023;
      unsigned f = (unsigned)(b >> 23) & 63;
      if (!(f & 3)) {
         for (unsigned p = 0; p < l->parts; p++)
            l->cem[p] = f >> 2;
      } else {
         unsigned ex = 3 * l->parts - 4;
         f |= ((unsigned)(b >> (below - ex)) & ((1u << ex) - 1)) << 6;
         for (unsigned p = 0; p < l->parts; p++)
            l->cem[p] = ((f & 3) - 1 + ((f >> (2 + p)) & 1)) << 2 | ((f >> (2 + l->parts + 2 * p)) & 3);
      }
   }
   if (!a4_layout_init(l))
      return false;
   /* equal modes written the long way still use the extra bits: we never do */
   *ccs = l->dual ? (unsigned)(b >> (below - l->extra_bits - 2)) & 3 : 0;
   a4_ise_unpack(l->crange, b >> l->color_pos, codes, l->nvals);
   a4_ise_unpack(l->wrange, a4_reverse(b), weights, l->nweights);
   if (spare)
      *spare = l->spare_bits ? (b >> l->spare_pos) & (((a4_u128)1 << l->spare_bits) - 1) : 0;
   return true;
}

/* ---- endpoints ---------------------------------------------------------- */

static inline int
a4_clamp(int v, int hi)
{
   return v < 0 ? 0 : v > hi ? hi : v;
}

static inline void
a4_bit_transfer(int *a, int *b)
{
   *b = (*b >> 1) | (*a & 0x80);
   *a = (*a >> 1) & 0x3f;
   if (*a & 0x20)
      *a -= 0x40;
}

static inline int
a4_sext(int v, unsigned bits)
{
   return (int)((unsigned)v << (32 - bits)) >> (32 - bits);
}

static inline bool
a4_cem_hdr(unsigned cem)
{
   return cem == 2 || cem == 3 || cem == 7 || cem == 11 || cem >= 14;
}

/* v: unquantized values. LDR modes give 8 bits, HDR modes 12 (alpha of
 * modes 2, 3, 7, 11: 0x780, 1.0; mode 14's alpha is LDR).
 */
static void
a4_endpoints(unsigned cem, const uint8_t *q, int e0[4], int e1[4])
{
   int v[8];
   for (unsigned i = 0; i < a4_cem_vals(cem); i++)
      v[i] = q[i];
#define A4_SET(e, r, g, b, a) (e[0] = (r), e[1] = (g), e[2] = (b), e[3] = (a))
   switch (cem) {
   case 0:
      A4_SET(e0, v[0], v[0], v[0], 255), A4_SET(e1, v[1], v[1], v[1], 255);
      break;
   case 1: {
      int l0 = (v[0] >> 2) | (v[1] & 0xc0), l1 = l0 + (v[1] & 0x3f);
      l1 = l1 > 255 ? 255 : l1;
      A4_SET(e0, l0, l0, l0, 255), A4_SET(e1, l1, l1, l1, 255);
      break;
   }
   case 4:
      A4_SET(e0, v[0], v[0], v[0], v[2]), A4_SET(e1, v[1], v[1], v[1], v[3]);
      break;
   case 5:
      a4_bit_transfer(&v[1], &v[0]), a4_bit_transfer(&v[3], &v[2]);
      A4_SET(e0, v[0], v[0], v[0], v[2]);
      A4_SET(e1, a4_clamp(v[0] + v[1], 255), a4_clamp(v[0] + v[1], 255), a4_clamp(v[0] + v[1], 255),
             a4_clamp(v[2] + v[3], 255));
      break;
   case 6:
   case 10:
      A4_SET(e0, (v[0] * v[3]) >> 8, (v[1] * v[3]) >> 8, (v[2] * v[3]) >> 8, cem == 10 ? v[4] : 255);
      A4_SET(e1, v[0], v[1], v[2], cem == 10 ? v[5] : 255);
      break;
   case 8:
   case 12: {
      int a0 = cem == 12 ? v[6] : 255, a1 = cem == 12 ? v[7] : 255;
      if (v[1] + v[3] + v[5] >= v[0] + v[2] + v[4]) {
         A4_SET(e0, v[0], v[2], v[4], a0), A4_SET(e1, v[1], v[3], v[5], a1);
      } else {
         A4_SET(e0, (v[1] + v[5]) >> 1, (v[3] + v[5]) >> 1, v[5], a1);
         A4_SET(e1, (v[0] + v[4]) >> 1, (v[2] + v[4]) >> 1, v[4], a0);
      }
      break;
   }
   case 9:
   case 13: {
      a4_bit_transfer(&v[1], &v[0]), a4_bit_transfer(&v[3], &v[2]), a4_bit_transfer(&v[5], &v[4]);
      int a0 = 255, a1 = 255;
      if (cem == 13)
         a4_bit_transfer(&v[7], &v[6]), a0 = v[6], a1 = v[6] + v[7];
      int r0 = v[0], g0 = v[2], b0 = v[4], r1 = v[0] + v[1], g1 = v[2] + v[3], b1 = v[4] + v[5];
      if (v[1] + v[3] + v[5] >= 0) {
         A4_SET(e0, r0, g0, b0, a0), A4_SET(e1, r1, g1, b1, a1);
      } else {
         A4_SET(e0, (r1 + b1) >> 1, (g1 + b1) >> 1, b1, a1);
         A4_SET(e1, (r0 + b0) >> 1, (g0 + b0) >> 1, b0, a0);
      }
      for (unsigned c = 0; c < 4; c++)
         e0[c] = a4_clamp(e0[c], 255), e1[c] = a4_clamp(e1[c], 255);
      break;
   }
   case 2: {
      int y0, y1;
      if (v[1] >= v[0])
         y0 = v[0] << 4, y1 = v[1] << 4;
      else
         y0 = (v[1] << 4) + 8, y1 = (v[0] << 4) - 8;
      A4_SET(e0, y0, y0, y0, 0x780), A4_SET(e1, y1, y1, y1, 0x780);
      break;
   }
   case 3: {
      int y0, d;
      if (v[0] & 0x80)
         y0 = (v[1] & 0xe0) << 4 | (v[0] & 0x7f) << 2, d = (v[1] & 0x1f) << 2;
      else
         y0 = (v[1] & 0xf0) << 4 | (v[0] & 0x7f) << 1, d = (v[1] & 0x0f) << 1;
      int y1 = a4_clamp(y0 + d, 0xfff);
      A4_SET(e0, y0, y0, y0, 0x780), A4_SET(e1, y1, y1, y1, 0x780);
      break;
   }
   case 7: {
      int mv = (v[0] & 0xc0) >> 6 | (v[1] & 0x80) >> 5 | (v[2] & 0x80) >> 4, maj, mode;
      if ((mv & 0xc) != 0xc)
         maj = mv >> 2, mode = mv & 3;
      else if (mv != 0xf)
         maj = mv & 3, mode = 4;
      else
         maj = 0, mode = 5;
      int r = v[0] & 0x3f, g = v[1] & 0x1f, b = v[2] & 0x1f, s = v[3] & 0x1f;
      int x0 = (v[1] >> 6) & 1, x1 = (v[1] >> 5) & 1, x2 = (v[2] >> 6) & 1, x3 = (v[2] >> 5) & 1,
          x4 = (v[3] >> 7) & 1, x5 = (v[3] >> 6) & 1, x6 = (v[3] >> 5) & 1, o = 1 << mode;
      if (o & 0x30) g |= x0 << 6;
      if (o & 0x3a) g |= x1 << 5;
      if (o & 0x30) b |= x2 << 6;
      if (o & 0x3a) b |= x3 << 5;
      if (o & 0x3d) s |= x6 << 5;
      if (o & 0x2d) s |= x5 << 6;
      if (o & 0x04) s |= x4 << 7;
      if (o & 0x3b) r |= x4 << 6;
      if (o & 0x04) r |= x3 << 6;
      if (o & 0x10) r |= x5 << 7;
      if (o & 0x0f) r |= x2 << 7;
      if (o & 0x05) r |= x1 << 8;
      if (o & 0x0a) r |= x0 << 8;
      if (o & 0x05) r |= x0 << 9;
      if (o & 0x02) r |= x6 << 9;
      if (o & 0x01) r |= x3 << 10;
      if (o & 0x02) r |= x5 << 10;
      static const uint8_t sh[6] = {1, 1, 2, 3, 4, 5};
      r <<= sh[mode], g <<= sh[mode], b <<= sh[mode], s <<= sh[mode];
      if (mode != 5)
         g = r - g, b = r - b;
      int c[3] = {r, g, b};
      if (maj)
         c[0] = maj == 1 ? g : b, c[maj] = r;
      for (unsigned k = 0; k < 3; k++)
         e1[k] = a4_clamp(c[k], 0xfff), e0[k] = a4_clamp(c[k] - s, 0xfff);
      e0[3] = e1[3] = 0x780;
      break;
   }
   case 11:
   case 14:
   case 15: {
      int maj = (v[4] & 0x80) >> 7 | (v[5] & 0x80) >> 6;
      if (maj == 3) {
         A4_SET(e0, v[0] << 4, v[2] << 4, (v[4] & 0x7f) << 5, 0x780);
         A4_SET(e1, v[1] << 4, v[3] << 4, (v[5] & 0x7f) << 5, 0x780);
      } else {
         int mode = (v[1] & 0x80) >> 7 | (v[2] & 0x80) >> 6 | (v[3] & 0x80) >> 5;
         int va = v[0] | (v[1] & 0x40) << 2, vb0 = v[2] & 0x3f, vb1 = v[3] & 0x3f, vc = v[1] & 0x3f;
         static const uint8_t db[8] = {7, 6, 7, 6, 5, 6, 5, 6};
         int vd0 = a4_sext(v[4] & 0x7f, db[mode]), vd1 = a4_sext(v[5] & 0x7f, db[mode]);
         int x0 = (v[2] >> 6) & 1, x1 = (v[3] >> 6) & 1, x2 = (v[4] >> 6) & 1, x3 = (v[5] >> 6) & 1,
             x4 = (v[4] >> 5) & 1, x5 = (v[5] >> 5) & 1, o = 1 << mode;
         if (o & 0xa4) va |= x0 << 9;
         if (o & 0x08) va |= x2 << 9;
         if (o & 0x50) va |= x4 << 9;
         if (o & 0x50) va |= x5 << 10;
         if (o & 0xa0) va |= x1 << 10;
         if (o & 0xc0) va |= x2 << 11;
         if (o & 0x04) vc |= x1 << 6;
         if (o & 0xe8) vc |= x3 << 6;
         if (o & 0x20) vc |= x2 << 7;
         if (o & 0x5b) vb0 |= x0 << 6, vb1 |= x1 << 6;
         if (o & 0x12) vb0 |= x2 << 7, vb1 |= x3 << 7;
         int sh = (mode >> 1) ^ 3;
         va *= 1 << sh, vb0 *= 1 << sh, vb1 *= 1 << sh, vc *= 1 << sh, vd0 *= 1 << sh, vd1 *= 1 << sh;
         int c1[3] = {va, va - vb0, va - vb1}, c0[3] = {va - vc, va - vb0 - vc - vd0, va - vb1 - vc - vd1};
         if (maj) {
            int t = c1[0];
            c1[0] = c1[maj], c1[maj] = t;
            t = c0[0], c0[0] = c0[maj], c0[maj] = t;
         }
         for (unsigned k = 0; k < 3; k++)
            e0[k] = a4_clamp(c0[k], 0xfff), e1[k] = a4_clamp(c1[k], 0xfff);
      }
      e0[3] = e1[3] = 0x780;
      if (cem == 14)
         e0[3] = v[6], e1[3] = v[7];
      if (cem == 15) {
         int m = ((v[6] >> 7) & 1) | ((v[7] >> 6) & 2);
         int a6 = v[6] & 0x7f, a7 = v[7] & 0x7f;
         if (m == 3) {
            e0[3] = a6 << 5, e1[3] = a7 << 5;
         } else {
            a6 |= (a7 << (m + 1)) & 0x780;
            a7 &= 0x3f >> m;
            a7 ^= 0x20 >> m;
            a7 -= 0x20 >> m;
            a6 <<= 4 - m, a7 *= 1 << (4 - m);
            e0[3] = a6, e1[3] = a4_clamp(a6 + a7, 0xfff);
         }
      }
      break;
   }
   }
#undef A4_SET
}

/* ---- texels --------------------------------------------------------------- */

/* ASTC's 16-bit logarithmic value to the bits of a half float */
static inline unsigned
a4_lns_to_half(unsigned c)
{
   unsigned e = c >> 11, m = c & 0x7ff, mt = m < 512 ? 3 * m : m >= 1536 ? 5 * m - 2048 : 4 * m - 512;
   unsigned h = e << 10 | mt >> 3;
   return h >= 0x7c00 ? 0x7bff : h;
}

enum a4_mode {
   A4_UNORM8, /* UNORM view, decode mode R8G8B8A8_UNORM: 8 bits per channel */
   A4_SRGB,   /* sRGB view: the 8 encoded bits (alpha linear) */
   A4_RAW16,  /* the 16-bit interpolated value: UNORM16, or log for HDR */
};

/* out[t][c]; hdr (may be NULL) gets one bit per channel that is HDR */
static bool
a4_decode(a4_u128 b, enum a4_mode mode, uint16_t out[16][4], unsigned *hdr)
{
   struct a4_layout l;
   unsigned seed, ccs;
   uint8_t code[18], w[32];
   if (!a4_read(b, &l, &seed, &ccs, code, w, NULL))
      return false;
   int e[4][2][4];
   unsigned n = 0;
   for (unsigned p = 0; p < l.parts; p++) {
      uint8_t v[8];
      for (unsigned i = 0; i < a4_cem_vals(l.cem[p]); i++)
         v[i] = a4_unq_c[l.crange][code[n++]];
      a4_endpoints(l.cem[p], v, e[p][0], e[p][1]);
   }
   if (hdr)
      *hdr = a4_cem_hdr(l.cem[0]) ? (l.cem[0] == 14 ? 7 : 15) : 0;
   for (unsigned t = 0; t < 16; t++) {
      unsigned p = l.parts == 1 ? 0 : (a4_pat[l.parts - 2][seed] >> (2 * t)) & 3;
      bool h = a4_cem_hdr(l.cem[p]);
      for (unsigned c = 0; c < 4; c++) {
         unsigned wt = a4_unq_w[l.wrange][l.dual ? w[2 * t + (c == ccs)] : w[t]];
         unsigned c0 = e[p][0][c], c1 = e[p][1][c];
         if (h && !(l.cem[p] == 14 && c == 3))
            c0 <<= 4, c1 <<= 4;
         else if (mode == A4_SRGB && c < 3)
            c0 = c0 << 8 | 0x80, c1 = c1 << 8 | 0x80;
         else
            c0 *= 257, c1 *= 257;
         unsigned v = (c0 * (64 - wt) + c1 * wt + 32) >> 6;
         out[t][c] = mode == A4_RAW16 ? v : mode == A4_SRGB && c < 3 ? v >> 8 : (v * 255 + 32767) / 65535;
      }
   }
   return true;
}

#endif

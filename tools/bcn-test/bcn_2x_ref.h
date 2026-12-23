/*
 * docs/BCN-2X.md: BC1 and BC4 in one ASTC 4x4 block each, from which the BC
 * block can be computed back bit for bit. Our own code; the CPU reference of
 * the shaders in Mesa (src/vulkan/runtime/bcn). Include after astc4x4.h.
 *
 * BC1. The layout of the ASTC block says which case it is:
 *   four colours       1 partition, RGB endpoints, 4 weight levels
 *   three, no black    1 partition, RGB endpoints, 3 weight levels
 *   black only         1 partition, LA endpoints; c0, c1 in the spare bits
 *   black alone        2 partitions, LA (black) and RGB (the line, 7 bits):
 *                      a pattern has exactly the black texels in one of them
 *   black and others   2 partitions, the line and black to X: a pattern with
 *                      every black texel in one partition, next to 1 to 7
 *                      others, which show X. RGBA: RGB endpoints next to RGB
 *                      scale + alpha (48 levels); RGB: RGB twice (64 levels).
 *                      Which colours the others had:
 *                      - all the same: X is that colour, or, if the palette
 *                        is too close to tell, one of three neighbours of it
 *                      - RGB, two colours: they show X and the middle between
 *                        X and black, 3 low bits of X say which two. Black
 *                        may give way a little
 *                      - RGB, three: one shows X, the others the middle; the
 *                        low bits of X say which one, and which the others are
 *                      - RGBA otherwise: X is the mean, its low bits the
 *                        indices
 * So black and alpha are exact in every block with alpha. The endpoint order is free
 * (blue contraction must not fire); which one was c0 follows from the BC1
 * mode (c0 > c1 with four colours, c0 <= c1 with three), the indices from the
 * weights.
 *
 * BC4 has two cases here that the shader (bcn_bc4_astc.comp) does not have:
 * BC4_HIDE and weights with 20 levels. They cost time there and brought
 * nothing on real textures. bcn_shader.h runs the shaders themselves.
 */

#ifndef BCN_2X_REF_H
#define BCN_2X_REF_H

#include <stdlib.h>

enum { W2, W3, W4, W5, W6, W8, W10, W12, W16, W20, W24, W32 }; /* weight ranges */

/* The black partitions the 2-partition patterns offer, smallest first (then
 * by seed, partition 1 before 0), each set once: what the shader gets as a
 * table. bit t of mask: texel t is in the black partition bp of seed.
 */
static struct bcn2x_set {
   uint16_t mask, seed;
   uint8_t bp;
} bcn2x_sets[2048];
static unsigned bcn2x_nsets;
/* the first of them that holds every texel of the mask */
static uint16_t bcn2x_cover[65536];

static struct a4_layout L_bc1_four, L_bc1_three, L_bc1_black, L_bc1_pat[2], L_bc1_cov[2], L_bc1_covo;
static struct a4_layout L_bc4_8, L_bc4_6, L_bc4_24, L_bc4_32, L_bc4_2p;

static void
bcn2x_must(struct a4_layout *l, unsigned wr, unsigned dual, unsigned parts, unsigned c0, unsigned c1)
{
   *l = (struct a4_layout){.wrange = wr, .dual = dual, .parts = parts, .cem = {c0, c1}};
   if (!a4_layout_init(l))
      abort();
}

static inline unsigned
bcn2x_mask2(unsigned seed) /* partition 1 of pattern seed, one bit per texel */
{
   uint32_t p = a4_pat[0][seed];
   unsigned m = 0;
   for (unsigned t = 0; t < 16; t++)
      m |= ((p >> (2 * t)) & 1) << t;
   return m;
}

static void
bcn2x_init(void)
{
   a4_init();
   bcn2x_must(&L_bc1_four, W4, 0, 1, 8, 0);
   bcn2x_must(&L_bc1_three, W3, 0, 1, 8, 0);
   bcn2x_must(&L_bc1_black, W3, 0, 1, 4, 0);
   bcn2x_must(&L_bc1_pat[0], W3, 0, 2, 4, 8); /* partition 0 black */
   bcn2x_must(&L_bc1_pat[1], W3, 0, 2, 8, 4); /* partition 1 black */
   bcn2x_must(&L_bc1_cov[0], W3, 0, 2, 10, 8);
   bcn2x_must(&L_bc1_cov[1], W3, 0, 2, 8, 10);
   bcn2x_must(&L_bc1_covo, W3, 0, 2, 8, 8);
   bcn2x_must(&L_bc4_8, W8, 0, 1, 0, 0);
   bcn2x_must(&L_bc4_6, W20, 0, 1, 0, 0);
   bcn2x_must(&L_bc4_24, W24, 0, 1, 0, 0);
   bcn2x_must(&L_bc4_32, W32, 0, 1, 0, 0);
   bcn2x_must(&L_bc4_2p, W16, 0, 2, 0, 0);
   static bool seen[65536];
   for (unsigned size = 1; size <= 16; size++)
      for (unsigned seed = 0; seed < 1024; seed++)
         for (int bp = 1; bp >= 0; bp--) {
            unsigned m = bcn2x_mask2(seed) ^ (bp ? 0 : 0xffff);
            if (seen[m] || (unsigned)__builtin_popcount(m) != size)
               continue;
            seen[m] = true;
            bcn2x_sets[bcn2x_nsets++] = (struct bcn2x_set){m, seed, bp};
         }
   for (unsigned m = 1; m < 65535; m++)
      while (m & ~bcn2x_sets[bcn2x_cover[m]].mask)
         bcn2x_cover[m]++;
}

/* ---- BC1 ------------------------------------------------------------------- */

static inline void
bc1_565(unsigned c, int rgb[3])
{
   rgb[0] = ((c >> 11) * 255 + 15) / 31, rgb[1] = (((c >> 5) & 63) * 255 + 31) / 63, rgb[2] = ((c & 31) * 255 + 15) / 31;
}

static inline unsigned
bc1_to_565(const int v[3])
{
   return (v[0] * 31 + 127) / 255 << 11 | (v[1] * 63 + 127) / 255 << 5 | (v[2] * 31 + 127) / 255;
}

/* writes endpoints a and b (codes of range cr) for the RGB direct mode at
 * code[0..5]; returns true when they had to change places
 */
static inline bool
bc1_line(unsigned cr, const int a[3], const int b[3], uint8_t *code)
{
   unsigned ca[3], cb[3], sa = 0, sb = 0;
   for (unsigned k = 0; k < 3; k++) {
      ca[k] = a4_near_c[cr][a[k]], cb[k] = a4_near_c[cr][b[k]];
      sa += a4_unq_c[cr][ca[k]], sb += a4_unq_c[cr][cb[k]];
   }
   bool swap = sb < sa;
   for (unsigned k = 0; k < 3; k++)
      code[2 * k] = swap ? cb[k] : ca[k], code[2 * k + 1] = swap ? ca[k] : cb[k];
   return swap;
}

static inline int
sq(int x)
{
   return x * x;
}

#define SQF(x) ((float)(x) * (float)(x))

enum { BC1_FOUR, BC1_THREE, BC1_BLACK, BC1_PATTERN, BC1_COVER, BC1_KINDS };

/* 48 levels: the colour codes in the order of their values */
static inline unsigned
bcn2x_code48(unsigned rank)
{
   unsigned a = rank >= 24, r = a ? 47 - rank : rank;
   return (r % 3) << 4 | (r / 3) << 1 | a;
}
static inline unsigned
bcn2x_rank48(unsigned code)
{
   unsigned r = ((code >> 1) & 7) * 3 + (code >> 4);
   return code & 1 ? 47 - r : r;
}
static inline unsigned
bcn2x_near48(unsigned v)
{
   return (v * 47 + 127) / 255;
}

/* the smallest 6-bit green with this rank; the other one, if any, is + 1 */
static inline unsigned
bcn2x_green48(unsigned rank)
{
   unsigned g = 0;
   while (bcn2x_near48((g * 255 + 31) / 63) != rank)
      g++;
   return g;
}

/* data's bits from `from` up, in blue, red, green order, replace the low bits
 * of the levels x (max levels - 1), `bits` of them in all
 */
static void
bc1_hide(unsigned x[3], unsigned max, unsigned data, unsigned bits)
{
   static const uint8_t ch[3] = {2, 0, 1};
   for (unsigned c = 0; c < 3; c++) {
      unsigned k = (bits + 2 - c) / 3, v = 0;
      for (unsigned i = 0; i < k; i++)
         v |= ((data >> (3 * i + c)) & 1) << i;
      /* the nearest level with these low bits */
      int l = (int)((x[ch[c]] & ~((1u << k) - 1)) | v), step = 1 << k, d = l - (int)x[ch[c]];
      if (2 * d > step && l - step >= 0)
         l -= step;
      else if (2 * d < -step && l + step <= (int)max)
         l += step;
      if (l > (int)max)
         l -= step;
      x[ch[c]] = l;
   }
}

static unsigned
bc1_seek(const unsigned x[3], unsigned bits)
{
   static const uint8_t ch[3] = {2, 0, 1};
   unsigned data = 0;
   for (unsigned c = 0; c < 3; c++)
      for (unsigned i = 0; i < (bits + 2 - c) / 3; i++)
         data |= (x[ch[c]] >> i & 1) << (3 * i + c);
   return data;
}

/* how many low bits of X the indices of m texels need that are not all the
 * same: 3^m - 3 cases
 */
static const uint8_t bc1_xbits[8] = {0, 0, 3, 5, 7, 8, 10, 12};

/* X for others that all have index i, as levels of 0..top: the palette's
 * colour. Must differ for the three; if it does not, they are so close that the
 * middle one and its neighbours in blue do.
 */
static void
bc1_slots(int pal[4][3], unsigned top, unsigned x[3][3])
{
   bool eq[3] = {true, true, true};
   for (unsigned i = 0; i < 3; i++)
      for (unsigned k = 0; k < 3; k++)
         x[i][k] = (pal[i][k] * top + 127) / 255;
   for (unsigned k = 0; k < 3; k++) {
      eq[0] &= x[0][k] == x[1][k], eq[1] &= x[0][k] == x[2][k], eq[2] &= x[1][k] == x[2][k];
   }
   if (eq[0] || eq[1] || eq[2]) {
      unsigned mid = x[2][2] < 1 ? 1 : x[2][2] > top - 1 ? top - 1 : x[2][2];
      for (unsigned i = 0; i < 3; i++) {
         x[i][0] = x[2][0], x[i][1] = x[2][1];
         x[i][2] = i == 0 ? mid - 1 : i == 1 ? mid + 1 : mid;
      }
   }
}

enum { COVER_SAME, COVER_TWO, COVER_MIXED };

/* Of the patterns with every black texel in one partition and at most 7 others
 * there, the one with the least error, and how to store it. first: the index
 * that shows X where COVER_TWO is best.
 */
static const struct bcn2x_set *
bc1_best_cover(uint32_t bits, unsigned blk, int pal[4][3], bool alpha, unsigned *how, unsigned *first)
{
   unsigned is[3] = {0};
   /* COVER_TWO, by index at X, index in the middle: how far black, middle and X
    * are from a line; apart where black would have to become darker
    */
   float dist[3][3] = {{0}}, bend[3][3] = {{0}}, stiff[3][3] = {{0}};
   for (unsigned t = 0; t < 16; t++)
      if (((bits >> (2 * t)) & 3) != 3)
         is[(bits >> (2 * t)) & 3] |= 1u << t;
   for (unsigned i = 0; i < 3; i++)
      for (unsigned j = 0; j < 3; j++)
         for (unsigned k = 0; k < 3; k++) {
            dist[i][j] += SQF(pal[i][k] - pal[j][k]);
            const int r = pal[i][k] - 2 * pal[j][k];
            (r < 0 ? bend : stiff)[i][j] += SQF(r);
         }
   const struct bcn2x_set *best = NULL;
   float beste = 1e30f;
   const float q = SQF(255.0f / (alpha ? 47 : 63)) / 12;
   const int nblack = __builtin_popcount(blk);
   for (unsigned i = bcn2x_cover[blk]; i < bcn2x_nsets; i++) {
      const struct bcn2x_set *s = &bcn2x_sets[i];
      if (blk & ~s->mask)
         continue;
      int n[3], m = 0;
      for (unsigned k = 0; k < 3; k++)
         m += n[k] = __builtin_popcount(s->mask & is[k]);
      if (m > 7)
         continue;
      if (n[0] == m || n[1] == m || n[2] == m) {
         float e = 3 * m * q;
         if (e < beste)
            beste = e, best = s, *how = COVER_SAME;
         continue;
      }
      if (!alpha && (!n[0] || !n[1] || !n[2]))
         for (unsigned a = 0; a < 3; a++)
            for (unsigned b = 0; b < 3; b++) {
               if (a == b || !n[a] || !n[b])
                  continue;
               float s2 = 4.0f / n[b] + 1.0f / n[a], s3 = s2 + 1.0f / nblack;
               float e = bend[a][b] / s3 + stiff[a][b] / s2 + (n[a] + n[b] / 4.0f) * 12 * q;
               if (e < beste)
                  beste = e, best = s, *how = COVER_TWO, *first = a;
            }
      if (!alpha) {
         for (unsigned a = 0; a < 3; a++) {
            const unsigned b = (a + 1) % 3, c = (a + 2) % 3, rest = n[b] + n[c];
            const float wt = n[a] + rest / 4.0f;
            float e = 0;
            for (unsigned k = 0; k < 3; k++) {
               float x = (n[a] * pal[a][k] + (n[b] * pal[b][k] + n[c] * pal[c][k]) / 2.0f) / wt;
               x = x > 255 ? 255 : x;
               e += n[a] * SQF(x - pal[a][k]) + n[b] * SQF(x / 2 - pal[b][k]) + n[c] * SQF(x / 2 - pal[c][k]) +
                    wt * q * SQF(1 << ((rest + 2 + k) / 3));
            }
            if (rest && e < beste)
               beste = e, best = s, *how = COVER_MIXED, *first = a;
         }
         continue;
      }
      /* the sum of squares around the mean */
      float e = (n[0] * n[1] * dist[0][1] + n[0] * n[2] * dist[0][2] + n[1] * n[2] * dist[1][2]) / m;
      for (unsigned c = 0; c < 3; c++)
         e += m * q * SQF(1 << ((bc1_xbits[m] + 2 - c) / 3));
      if (e < beste)
         beste = e, best = s, *how = COVER_MIXED;
   }
   return best;
}

/* Four colours: the ends keep their distance of a third only roughly (21/64),
 * and there are bits to spare: move them by one where that brings the texels
 * closer, channel by channel. They still give the same 565 colour.
 */
static void
bc1_nudge(uint32_t bits, unsigned c0, unsigned c1, const int a[3], const int b[3], int na[3], int nb[3])
{
   int n[4] = {0};
   for (unsigned t = 0; t < 16; t++)
      n[(bits >> (2 * t)) & 3]++;
   for (unsigned k = 0; k < 3; k++) {
      const int shift = k == 0 ? 11 : k == 1 ? 5 : 0, max = k == 1 ? 63 : 31, r0 = c0 >> shift & max, r1 = c1 >> shift & max;
      const int p2 = (2 * 255 * (2 * r0 + r1) + 3 * max) / (6 * max), p3 = (2 * 255 * (r0 + 2 * r1) + 3 * max) / (6 * max);
      int best = 1 << 30;
      for (int i = 0; i < 9; i++) {
         /* 0, -1, 1: not moved wins a tie */
         static const int8_t d[3] = {0, -1, 1};
         int da = d[i % 3], db = d[i / 3];
         int x = a[k] + da, y = b[k] + db;
         if (x < 0 || x > 255 || y < 0 || y > 255)
            continue;
         int v2 = (x * 43 + y * 21 + 32) >> 6, v3 = (x * 21 + y * 43 + 32) >> 6;
         int e = n[0] * da * da + n[1] * db * db + n[2] * (v2 - p2) * (v2 - p2) + n[3] * (v3 - p3) * (v3 - p3);
         if (e < best)
            best = e, na[k] = x, nb[k] = y;
      }
   }
}

static a4_u128
bc1_to_astc(const uint8_t *b, bool alpha, unsigned *kind)
{
   unsigned c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8, blk = 0;
   uint32_t bits = b[4] | b[5] << 8 | b[6] << 16 | (uint32_t)b[7] << 24;
   bool four = c0 > c1;
   int pal[4][3];
   bc1_565(c0, pal[0]), bc1_565(c1, pal[1]);
   for (unsigned t = 0; t < 16; t++) {
      unsigned i = (bits >> (2 * t)) & 3;
      blk |= (unsigned)(i == 3) << t;
   }
   uint8_t code[18], w[32];
   if (four || !blk) {
      static const uint8_t l4[4] = {0, 3, 1, 2}, l3[4] = {0, 2, 1, 1};
      bool swap;
      if (four) {
         int na[3], nb[3];
         bc1_nudge(bits, c0, c1, pal[0], pal[1], na, nb);
         swap = bc1_line(20, na, nb, code);
      } else {
         swap = bc1_line(20, pal[0], pal[1], code);
      }
      for (unsigned t = 0; t < 16; t++) {
         unsigned l = (four ? l4 : l3)[(bits >> (2 * t)) & 3];
         w[t] = swap ? (four ? 3 : 2) - l : l;
      }
      *kind = four ? BC1_FOUR : BC1_THREE;
      return a4_write(four ? &L_bc1_four : &L_bc1_three, 0, 0, code, w, 0);
   }
   static const uint8_t l3[4] = {0, 2, 1, 0};
   if (blk == 0xffff) {
      memset(w, 0, sizeof(w));
      code[0] = code[1] = 0, code[2] = code[3] = alpha ? 0 : 255;
      *kind = BC1_BLACK;
      return a4_write(&L_bc1_black, 0, 0, code, w, c0 | (a4_u128)c1 << 16);
   }
   for (unsigned k = 0; k < 3; k++)
      pal[2][k] = (pal[0][k] + pal[1][k] + 1) >> 1;
   const struct bcn2x_set *set = &bcn2x_sets[bcn2x_cover[blk]];
   unsigned how = COVER_SAME, first = 0;
   if (set->mask != blk)
      set = bc1_best_cover(bits, blk, pal, alpha, &how, &first);
   const unsigned bp = set->bp;
   if (set->mask == blk) {
      uint8_t *blackc = code + (bp ? 6 : 0), *line = code + (bp ? 0 : 4);
      blackc[0] = blackc[1] = 0, blackc[2] = blackc[3] = alpha ? 0 : 127;
      bool swap = bc1_line(17, pal[0], pal[1], line);
      for (unsigned t = 0; t < 16; t++) {
         unsigned i = (bits >> (2 * t)) & 3;
         w[t] = i == 3 ? 0 : swap ? 2 - l3[i] : l3[i];
      }
      *kind = BC1_PATTERN;
      return a4_write(&L_bc1_pat[bp], set->seed, 0, code, w, 0);
   }
   /* the others in the black partition */
   unsigned m = 0, n[3] = {0}, num = 0, mul = 1;
   for (unsigned t = 0; t < 16; t++) {
      unsigned i = (bits >> (2 * t)) & 3;
      if (set->mask >> t & 1 && i != 3)
         n[i]++, num += i * mul, mul *= 3, m++;
   }
   const unsigned top = alpha ? 47 : 63;
   unsigned x[3], dark[3] = {0}, spare;
   if (how == COVER_SAME) {
      unsigned slot[3][3];
      bc1_slots(pal, top, slot);
      memcpy(x, slot[n[0] ? 0 : n[1] ? 1 : 2], sizeof(x));
   } else if (how == COVER_TWO) {
      const unsigned second = n[(first + 1) % 3] ? 1 : 2, j = (first + second) % 3;
      const float s2 = 4.0f / n[j] + 1.0f / n[first], s3 = s2 + 1.0f / __builtin_popcount(blk);
      for (unsigned k = 0; k < 3; k++) {
         int r = pal[first][k] - 2 * pal[j][k];
         float v = pal[first][k] - r / (r < 0 ? s3 : s2) / n[first];
         x[k] = (unsigned)((v > 255 ? 255 : v) * top / 255 + 0.5f);
         if (r < 0)
            dark[k] = (unsigned)(-r / s3 / __builtin_popcount(blk) * top / 255 + 0.5f);
      }
      bc1_hide(x, top, first * 2 + second - 1, 3);
      dark[2] &= ~1u; /* odd: COVER_MIXED */
      if (dark[0] + dark[1] + dark[2] >= x[0] + x[1] + x[2])
         dark[0] = dark[1] = dark[2] = 0;
   } else if (!alpha) {
      /* first shows X, the others the middle: a bit each, + 1 or + 2 */
      unsigned data = first, rest = 0;
      for (unsigned t = 0; t < 16; t++) {
         unsigned i = (bits >> (2 * t)) & 3;
         if (set->mask >> t & 1 && i != 3 && i != first)
            data |= (i != (first + 1) % 3) << (2 + rest++);
      }
      const unsigned i1 = (first + 1) % 3, i2 = (first + 2) % 3;
      for (unsigned k = 0; k < 3; k++) {
         unsigned v = (4 * n[first] * pal[first][k] + 2 * (n[i1] * pal[i1][k] + n[i2] * pal[i2][k])) / (4 * n[first] + rest);
         x[k] = ((v > 255 ? 255 : v) * top + 127) / 255;
      }
      bc1_hide(x, top, data, 2 + rest);
      dark[2] = 1;
   } else {
      for (unsigned k = 0; k < 3; k++)
         x[k] = (2 * (n[0] * pal[0][k] + n[1] * pal[1][k] + n[2] * pal[2][k]) * top + 255 * m) / (2 * 255 * m);
      bc1_hide(x, top, num - (num < mul / 2 ? 1 : 2), bc1_xbits[m]);
   }
   uint8_t *line = code + (bp ? 0 : 6), *black = code + (bp ? 6 : 0);
   bool swap;
   if (alpha) {
      unsigned v[2][3], s2[2] = {0}, low = 0;
      for (unsigned e = 0; e < 2; e++) {
         for (unsigned k = 0; k < 3; k++) {
            v[e][k] = bcn2x_near48(pal[e][k]);
            s2[e] += a4_unq_c[13][bcn2x_code48(v[e][k])];
         }
      }
      swap = s2[1] < s2[0];
      for (unsigned e = 0; e < 2; e++) {
         for (unsigned k = 0; k < 3; k++)
            line[2 * k + (e ^ swap)] = bcn2x_code48(v[e][k]);
         low |= (((e ? c1 : c0) >> 5 & 63) - bcn2x_green48(v[e][1])) << (e ^ swap);
      }
      spare = low | (how == COVER_MIXED) << 2;
      for (unsigned k = 0; k < 3; k++)
         black[k] = bcn2x_code48(x[k]);
      black[3] = 0, black[4] = 0, black[5] = bcn2x_code48(47); /* scale 0, alpha 0 and 255 */
   } else {
      swap = bc1_line(14, pal[0], pal[1], line);
      spare = bp;
      for (unsigned k = 0; k < 3; k++)
         black[2 * k] = dark[k], black[2 * k + 1] = x[k];
   }
   for (unsigned t = 0; t < 16; t++) {
      unsigned i = (bits >> (2 * t)) & 3;
      w[t] = set->mask >> t & 1 ? (i == 3 ? 0 : !alpha && how != COVER_SAME && i != first ? 1 : 2) : swap ? 2 - l3[i] : l3[i];
   }
   *kind = BC1_COVER;
   return a4_write(alpha ? &L_bc1_cov[bp] : &L_bc1_covo, set->seed, 0, code, w, spare);
}

/* the inverse; false: not one of our blocks */
static bool
bc1_from_astc(a4_u128 a, uint8_t *b)
{
   struct a4_layout l;
   unsigned seed, ccs, c0, c1;
   uint8_t code[18], w[32];
   a4_u128 spare;
   if (!a4_read(a, &l, &seed, &ccs, code, w, &spare))
      return false;
   uint32_t bits = 0;
   const uint8_t *line = code;
   unsigned bmask = 0, bp = 0;
   if (l.parts == 1 && l.cem[0] == 4) {
      c0 = (unsigned)spare & 0xffff, c1 = (unsigned)(spare >> 16) & 0xffff;
      bits = 0xffffffff;
      goto out;
   }
   const bool four = l.wrange == W4, alpha = l.cem[0] == 10 || l.cem[1] == 10;
   if (l.parts == 2) {
      const bool cover = l.cem[0] != 4 && l.cem[1] != 4;
      bp = !cover ? l.cem[1] == 4 : alpha ? l.cem[1] == 10 : (unsigned)spare & 1;
      bmask = bcn2x_mask2(seed) ^ (bp ? 0 : 0xffff);
      line = code + (bp ? 0 : cover ? 6 : 4);
   }
   int e[2][3];
   for (unsigned k = 0; k < 3; k++)
      e[0][k] = a4_unq_c[l.crange][line[2 * k]], e[1][k] = a4_unq_c[l.crange][line[2 * k + 1]];
   c0 = bc1_to_565(e[0]), c1 = bc1_to_565(e[1]);
   if (alpha) {
      /* two greens can have the same level: the low bits tell */
      c0 = (c0 & ~0x7e0u) | (bcn2x_green48(bcn2x_rank48(line[2])) + ((unsigned)spare & 1)) << 5;
      c1 = (c1 & ~0x7e0u) | (bcn2x_green48(bcn2x_rank48(line[3])) + ((unsigned)spare >> 1 & 1)) << 5;
   }
   const bool swap = four ? c0 < c1 : c0 > c1;
   if (swap) {
      unsigned t = c0;
      c0 = c1, c1 = t;
   }
   /* the others of the black partition: num's digits; COVER_TWO: of 1s and 2s */
   unsigned m = 0, num = 0, half = 0, base = 3, idx[3] = {0, 1, 2};
   for (unsigned t = 0; t < 16; t++)
      if (bmask >> t & 1 && w[t])
         m++, half += w[t] == 1;
   if (m) {
      const uint8_t *bc = code + (bp ? 6 : 0);
      const unsigned top = alpha ? 47 : 63;
      unsigned x[3], slot[3][3];
      for (unsigned k = 0; k < 3; k++)
         x[k] = alpha ? bcn2x_rank48(bc[k]) : bc[2 * k + 1];
      if (half && !(bc[4] & 1)) {
         unsigned v = bc1_seek(x, 3);
         idx[2] = v >> 1, idx[1] = (idx[2] + 1 + (v & 1)) % 3;
      } else if (!alpha && bc[4] & 1) {
         num = bc1_seek(x, 2 + half);
         idx[2] = num & 3, base = idx[2], num >>= 2;
      } else if (alpha && (unsigned)spare >> 2) {
         unsigned mul = 1;
         for (unsigned i = 0; i < m; i++)
            mul *= 3;
         num = bc1_seek(x, bc1_xbits[m]);
         num += num + 1 < mul / 2 ? 1 : 2;
      } else {
         int pal[4][3];
         bc1_565(c0, pal[0]), bc1_565(c1, pal[1]);
         for (unsigned k = 0; k < 3; k++)
            pal[2][k] = (pal[0][k] + pal[1][k] + 1) >> 1;
         bc1_slots(pal, top, slot);
         unsigned i = 0;
         while (i < 2 && memcmp(slot[i], x, sizeof(x)))
            i++;
         idx[0] = idx[1] = idx[2] = i;
      }
   }
   for (unsigned t = 0; t < 16; t++) {
      static const uint8_t i4[4] = {0, 2, 3, 1}, i3[3] = {0, 2, 1};
      unsigned i;
      if (bmask >> t & 1 && !w[t]) {
         i = 3;
      } else if (bmask >> t & 1) {
         if (base < 3) { /* COVER_MIXED, RGB */
            i = w[t] == 2 ? base : (base + 1 + (num & 1)) % 3;
            num >>= w[t] == 1;
         } else {
            i = idx[half ? w[t] : num % 3], num /= 3;
         }
      } else {
         unsigned lv = swap ? (four ? 3 : 2) - w[t] : w[t];
         i = four ? i4[lv] : i3[lv];
      }
      bits |= (uint32_t)i << (2 * t);
   }
out:
   b[0] = c0, b[1] = c0 >> 8, b[2] = c1, b[3] = c1 >> 8;
   for (unsigned k = 0; k < 4; k++)
      b[4 + k] = bits >> (8 * k);
   return true;
}

/* ---- BC4 -------------------------------------------------------------------
 *
 * Luminance endpoints of 8 bits, so r0 and r1 can be exact. The layout says
 * which case it is:
 *   8 levels    r0 > r1: the eight values, a weight each. A seventh is not a
 *               weight of ASTC, so the ends are fitted to the texels, r0 and r1
 *               are in the spare bits
 *   20 levels   r0 <= r1 and nobody uses the fixed 0 and 1
 *   32 levels   (bit 14 of the spare bits) either of these two: the even weights
 *               have steps of exactly 8 (8 values) or 12 (6 values), when the
 *               line is a bit longer than r0 to r1. The low bits of r0 and r1
 *               are in the spare bits
 *   32 levels   with 0 or 1: one line. From 0 to r1 when nobody uses 1, from r0
 *               to 1 when nobody uses 0; the other one and which indices are
 *               used (only those need a level) in the spare bits. From 0 to 1:
 *               16 bits, 15 spare and the order of the ends
 *   24 levels   from 0 to 1 too, and room to say which indices are used
 *   16 levels   with 0 or 1: two partitions, r0 to r1 (ends in this order) and
 *               the fixed ones (ends the other way round). Either each has a
 *               level for every index: any pattern is reversible, and good when
 *               r0 and r1 are far apart. Or, better when they are close: all
 *               fixed texels are in their partition, the others there show the
 *               nearest level, and which index they had is in the weights of
 *               the partition r0 to r1, which has two levels per index: a digit
 *               of 0..5 each, or which indices there are and a shorter digit
 * The levels of the indices follow from the ends (bc4_levels), so the way back
 * needs nothing else. The view reads red.
 */

/* the indices by value when r0 <= r1 */
static const uint8_t bc4_order[8] = {6, 0, 2, 3, 4, 5, 1, 7};

/* 5 times the value of an index, 0..1275 (r0 <= r1) */
static int
bc4_value5(int r0, int r1, unsigned i)
{
   return i == 0 ? 5 * r0 : i == 1 ? 5 * r1 : i == 6 ? 0 : i == 7 ? 1275 : (int)(6 - i) * r0 + (int)(i - 1) * r1;
}

/* A level of its own, 0..n-1 from lo to hi, for every index in `have`, near its
 * value and in the order of the values.
 */
static void
bc4_levels(unsigned wrange, unsigned n, int lo, int hi, int r0, int r1, unsigned have, uint8_t level[8])
{
   unsigned left = __builtin_popcount(have), next = 0;
   for (unsigned k = 0; k < 8; k++) {
      const unsigned i = bc4_order[k];
      if (!(have >> i & 1))
         continue;
      left--;
      const int v = 64 * bc4_value5(r0, r1, i);
      int best = 1 << 30;
      unsigned l = next;
      for (unsigned j = next; j < n - left; j++) {
         const int w = a4_unq_w[wrange][a4_rank_w[wrange][j]], d = abs(5 * (lo * (64 - w) + hi * w) - v);
         if (d < best)
            best = d, l = j;
      }
      level[i] = l, next = l + 1;
   }
}

enum { BC4_EIGHT, BC4_SIX, BC4_LINE, BC4_TWO, BC4_HIDE, BC4_KINDS };

/* what a level looks like, against the index's value, in 1/320 of 1/255 */
static float
bc4_err(unsigned wrange, int lo, int hi, unsigned level, int r0, int r1, unsigned i)
{
   const int w = a4_unq_w[wrange][a4_rank_w[wrange][level]];
   return SQF(5 * (lo * (64 - w) + hi * w) - 64 * bc4_value5(r0, r1, i)) / (320.0f * 320.0f);
}

/* the range of the partition with the fixed values: up to r1 or down to r0 when
 * only one of them is used, but never a single value
 */
static void
bc4_fixed_range(unsigned used, int r0, int r1, int *lo, int *hi)
{
   *lo = 0, *hi = 255;
   if (!(used >> 7 & 1) && r1 > 0)
      *hi = r1;
   else if (!(used >> 6 & 1) && r0 < 255)
      *lo = r0;
}

/* how many bits m digits of 0..5 need; and one digit of u */
static const uint8_t bc4_digits[6] = {0, 3, 6, 8, 11, 13}, bc4_short[7] = {0, 0, 1, 2, 2, 3, 3};

/* all the bits for m texels with the indices `mask`, the first says which way */
static unsigned
bc4_hidden_bits(unsigned m, unsigned mask, bool *shorter)
{
   const unsigned all = m > 5 ? 99 : 1 + bc4_digits[m], few = 7 + m * bc4_short[__builtin_popcount(mask)];
   *shorter = few < all;
   return few < all ? few : all;
}
/* the two levels of an index in the partition r0 to r1 */
static const uint8_t bc4_pair[6][2] = {{0, 1}, {15, 14}, {3, 4}, {6, 7}, {9, 8}, {12, 11}};

/* the level nearest to an index's value, but not the one of a fixed value */
static unsigned
bc4_nearest(int lo, int hi, int r0, int r1, unsigned i)
{
   unsigned l = 0;
   float best = 1e30f;
   for (unsigned j = lo == 0; j < 16 - (hi == 255); j++) {
      const float e = bc4_err(W16, lo, hi, j, r0, r1, i);
      if (e < best)
         best = e, l = j;
   }
   return l;
}

/* Values that are evenly spaced (n = 8: r0 > r1, n = 6: r0 <= r1): the ends and
 * weights with the least error. Weight k of n is from + k * step of 64.
 */
struct bc4_spaced {
   uint8_t wrange, end[2], off;
   float err;
};

/* the sums over the texels that the error of moved ends needs */
static void
bc4_try(const unsigned count[8], unsigned n, int r0, int r1, unsigned wrange, unsigned off, unsigned step,
        struct bc4_spaced *best)
{
   float a = 0, b = 0, c = 0, x = 0, y = 0, z = 0;
   /* where the ends would have to be, and for W8 and W20 what that leaves */
   const float range = r1 - r0, scale = step ? 64.0f / (step * (n - 1)) : 1;
   const float p0 = r0 - off / 64.0f * scale * range, p1 = p0 + scale * range;
   for (unsigned k = 0; k < n; k++) {
      const float w = (step ? off + k * step : a4_unq_w[wrange][a4_rank_w[wrange][n == 8 ? k : (k * 19 + 2) / 5]]) / 64.0f;
      const float v = 1 - w, d = step ? 0 : (k / (n - 1.0f) - w) * range, t = count[k];
      a += t * v * v, b += t * v * w, c += t * w * w, x += t * v * d, y += t * w * d, z += t * d * d;
   }
   float d0 = 0, d1 = 0;
   const float det = a * c - b * b;
   if (det > 0.01f)
      d0 = (x * c - y * b) / det, d1 = (y * a - x * b) / det;
   for (unsigned k = 0; k < 4; k++) {
      float e0 = floorf(p0 + d0) + (k & 1), e1 = floorf(p1 + d1) + (k >> 1);
      e0 = e0 < 0 ? 0 : e0 > 255 ? 255 : e0, e1 = e1 < 0 ? 0 : e1 > 255 ? 255 : e1;
      const float p = e0 - p0, q = e1 - p1;
      const float e = p * p * a + 2 * p * q * b + q * q * c - 2 * (p * x + q * y) + z;
      /* 0 to 255 with 32 levels is BC4_LINE */
      if (e < best->err && !(step && ((e0 == 0 && e1 == 255) || (e0 == 255 && e1 == 0))))
         *best = (struct bc4_spaced){wrange, {(int)e0, (int)e1}, off, e};
   }
}

/* r0 or r1 of a 32 level line: near where its weight is, with these low bits */
static int
bc4_low3(const uint8_t end[2], unsigned w, unsigned low)
{
   const int v = (end[0] * (64 - w) + end[1] * w + 32) >> 6;
   return v + (int)((low - v + 3) & 7) - 3;
}

static a4_u128
bc4_to_astc(const uint8_t *b, unsigned *kind)
{
   const int r0 = b[0], r1 = b[1];
   uint64_t idx = 0;
   for (unsigned i = 0; i < 6; i++)
      idx |= (uint64_t)b[2 + i] << (8 * i);
   uint8_t code[18] = {r0, r1}, w[32], level[8], level2[4][8];
   unsigned used = 0, is[8] = {0};
   for (unsigned t = 0; t < 16; t++) {
      const unsigned i = (idx >> (3 * t)) & 7;
      used |= 1u << i, is[i] |= 1u << t;
   }
   if (r0 > r1 || !(used >> 6)) {
      const bool eight = r0 > r1;
      const unsigned n = eight ? 8 : 6, step = eight ? 8 : 12, from = eight ? 2 : 0;
      unsigned count[8] = {0};
      for (unsigned i = 0; i < n; i++)
         count[i == 0 ? 0 : i == 1 ? n - 1 : i - 1] = __builtin_popcount(is[i]);
      struct bc4_spaced s = {.err = 1e30f};
      bc4_try(count, n, r0, r1, eight ? W8 : W20, 0, 0, &s);
      for (unsigned off = from; off < from + 6; off += 2)
         bc4_try(count, n, r0, r1, W32, off, step, &s);
      a4_u128 spare = r0 | r1 << 8;
      if (s.wrange == W32) {
         spare = 1 << 14 | eight << 13 | s.off << 6 | (r1 & 7) << 3 | (r0 & 7);
         if (bc4_low3(s.end, s.off, r0 & 7) != r0 || bc4_low3(s.end, s.off + step * (n - 1), r1 & 7) != r1) {
            s.err = 1e30f, spare = r0 | r1 << 8;
            bc4_try(count, n, r0, r1, eight ? W8 : W20, 0, 0, &s);
         }
      }
      code[0] = s.end[0], code[1] = s.end[1];
      for (unsigned t = 0; t < 16; t++) {
         const unsigned i = (idx >> (3 * t)) & 7, k = i == 0 ? 0 : i == 1 ? n - 1 : i - 1;
         unsigned l = k;
         if (s.wrange == W20)
            l = (k * 19 + 2) / 5;
         else if (s.wrange == W32)
            l = s.off + k * step, l = l < 32 ? l / 2 : l / 2 - 1;
         w[t] = a4_rank_w[s.wrange][l];
      }
      *kind = eight ? BC4_EIGHT : BC4_SIX;
      return a4_write(s.wrange == W32 ? &L_bc4_32 : eight ? &L_bc4_8 : &L_bc4_6, 0, 0, code, w, spare);
   }
   /* one line */
   int lo, hi;
   bc4_fixed_range(used, r0, r1, &lo, &hi);
   const unsigned have = 0x3f | (lo == 0) << 6 | (hi == 255) << 7;
   bc4_levels(W32, 32, lo, hi, r0, r1, lo == 0 && hi == 255 ? have : used, level);
   float line = 0;
   for (unsigned i = 0; i < 8; i++)
      if (is[i])
         line += __builtin_popcount(is[i]) * bc4_err(W32, lo, hi, level[i], r0, r1, i);
   unsigned lines = 32;
   if (lo == 0 && hi == 255) {
      uint8_t level24[8];
      float line24 = 0;
      bc4_levels(W24, 24, lo, hi, r0, r1, used | 0xc0, level24);
      for (unsigned i = 0; i < 8; i++)
         if (is[i])
            line24 += __builtin_popcount(is[i]) * bc4_err(W24, lo, hi, level24[i], r0, r1, i);
      if (line24 < line)
         line = line24, lines = 24, memcpy(level, level24, sizeof(level));
   }
   /* two partitions */
   uint8_t fix[8];
   float efix[8] = {0}, evar[4][8] = {{0}}, two = 1e30f;
   bc4_levels(W16, 16, lo, hi, r0, r1, have, fix);
   for (unsigned i = 0; i < 8; i++)
      if (have >> i & 1)
         efix[i] = bc4_err(W16, lo, hi, fix[i], r0, r1, i);
   for (unsigned v = 0; v < 4; v++) {
      bc4_levels(W16, 16, r0, r1, r0, r1, 0x3f | v << 6, level2[v]);
      for (unsigned i = 0; i < 8; i++)
         if ((0x3f | v << 6) >> i & 1)
            evar[v][i] = bc4_err(W16, r0, r1, level2[v][i], r0, r1, i);
   }
   const struct bcn2x_set *best = NULL;
   unsigned bestv = 0;
   for (unsigned k = 0; k < bcn2x_nsets && two > 0; k++) {
      const struct bcn2x_set *s = &bcn2x_sets[k];
      const unsigned v = (is[6] & ~s->mask ? 1 : 0) | (is[7] & ~s->mask ? 2 : 0);
      float e = 0;
      for (unsigned i = 0; i < 8 && e < two; i++)
         e += __builtin_popcount(is[i] & s->mask) * efix[i] + __builtin_popcount(is[i] & ~s->mask) * evar[v][i];
      if (e < two)
         two = e, best = s, bestv = v;
   }
   /* two partitions, close ends */
   const unsigned fixed = is[6] | is[7];
   const struct bcn2x_set *hide = NULL;
   float ehide = 1e30f, near_[8] = {0};
   const float step2 = SQF(4.0f / 64 * (r1 - r0)) / 2;
   for (unsigned i = 0; i < 6; i++) /* roughly: the range is fitted to them below */
      near_[i] = lo == 0 && hi == 255 ? bc4_err(W16, lo, hi, bc4_nearest(lo, hi, r0, r1, i), r0, r1, i)
                                      : SQF((r1 - r0) / 5.0f) / 4;
   for (unsigned k = bcn2x_cover[fixed]; fixed != 0xffff && k < bcn2x_nsets; k++) {
      const struct bcn2x_set *s = &bcn2x_sets[k];
      const unsigned m = __builtin_popcount(s->mask & ~fixed);
      if (fixed & ~s->mask)
         continue;
      unsigned there = 0;
      for (unsigned i = 0; i < 6; i++)
         there |= (is[i] & s->mask ? 1u : 0) << i;
      bool shorter;
      const unsigned need = bc4_hidden_bits(m, there, &shorter);
      if (need > 16u - __builtin_popcount(s->mask) + 2)
         continue;
      float e = need > 2 ? (need - 2) * step2 : 0;
      for (unsigned i = 0; i < 6; i++)
         e += __builtin_popcount(is[i] & s->mask) * near_[i];
      if (e < ehide)
         ehide = e, hide = s;
   }
   if (hide && ehide < line && ehide < two) {
      /* the end that is not fixed: the outermost of the others */
      int zlo = lo, zhi = hi;
      unsigned others = 0, num = 0, mul = 1, m = 0;
      for (unsigned i = 0; i < 6; i++)
         others |= (is[i] & hide->mask ? 1u : 0) << i;
      bool shorter;
      bc4_hidden_bits(__builtin_popcount(hide->mask & ~fixed), others, &shorter);
      const unsigned digit = bc4_short[__builtin_popcount(others)];
      for (unsigned t = 0; t < 16; t++) {
         const unsigned i = (idx >> (3 * t)) & 7;
         if (!(hide->mask >> t & 1) || i > 5)
            continue;
         if (shorter)
            num |= __builtin_popcount(others & ((1u << i) - 1)) << (digit * m);
         else
            num += i * mul, mul *= 6;
         m++;
      }
      num = shorter ? 1 | others << 1 | num << 7 : num << 1;
      for (unsigned k = 1; k < 7 && others; k++) {
         const unsigned i = bc4_order[lo == 0 ? k : 7 - k];
         const int v = (2 * bc4_value5(r0, r1, i) + 5) / 10;
         if (!(others >> i & 1))
            continue;
         if (!(used >> 7 & 1))
            zhi = v < 1 ? 1 : v > 254 ? 254 : v;
         else if (!(used >> 6 & 1))
            zlo = v < 1 ? 1 : v > 254 ? 254 : v;
      }
      uint8_t *f = code + (hide->bp ? 2 : 0), *r = code + (hide->bp ? 0 : 2);
      f[0] = zhi, f[1] = zlo, r[0] = r0, r[1] = r1;
      const unsigned spare = 4 | (num & 3);
      num >>= 2;
      for (unsigned t = 0; t < 16; t++) {
         const unsigned i = (idx >> (3 * t)) & 7;
         unsigned l;
         if (hide->mask >> t & 1)
            l = 15 - (i == 6 ? 0 : i == 7 ? 15 : bc4_nearest(zlo, zhi, r0, r1, i));
         else
            l = bc4_pair[i][num & 1], num >>= 1;
         w[t] = a4_rank_w[W16][l];
      }
      *kind = BC4_HIDE;
      return a4_write(&L_bc4_2p, hide->seed, 0, code, w, spare);
   }
   if (line <= two) {
      a4_u128 spare = 0;
      code[0] = lo, code[1] = hi;
      if (lo == 0 && hi == 255) {
         const unsigned both = r0 | r1 << 8 | (used & 0x3f) << 16, top = lines == 32 ? 15 : 21;
         spare = both & ((1u << top) - 1);
         if (both >> top & 1)
            code[0] = 255, code[1] = 0;
      } else {
         spare = (lo == 0 ? r0 : r1) | (used & 0x3f) << 8;
      }
      for (unsigned t = 0; t < 16; t++) {
         const unsigned l = level[(idx >> (3 * t)) & 7];
         w[t] = a4_rank_w[lines == 32 ? W32 : W24][code[0] > code[1] ? lines - 1 - l : l];
      }
      *kind = BC4_LINE;
      return a4_write(lines == 32 ? &L_bc4_32 : &L_bc4_24, 0, 0, code, w, spare);
   }
   uint8_t *f = code + (best->bp ? 2 : 0), *r = code + (best->bp ? 0 : 2);
   f[0] = hi, f[1] = lo, r[0] = r0, r[1] = r1;
   for (unsigned t = 0; t < 16; t++) {
      const unsigned i = (idx >> (3 * t)) & 7;
      w[t] = a4_rank_w[W16][best->mask >> t & 1 ? 15 - fix[i] : level2[bestv][i]];
   }
   *kind = BC4_TWO;
   return a4_write(&L_bc4_2p, best->seed, 0, code, w, bestv);
}

static bool
bc4_from_astc(a4_u128 a, uint8_t *b)
{
   struct a4_layout l;
   unsigned seed, ccs;
   uint8_t code[18], w[32], level[2][8], n;
   a4_u128 spare;
   if (!a4_read(a, &l, &seed, &ccs, code, w, &spare))
      return false;
   int r0 = code[0], r1 = code[1];
   unsigned have[2] = {0x3f, 0x3f}, mask = 0;
   bool flip[2] = {false, false};
   if (l.wrange == W8) {
      r0 = (unsigned)spare & 255, r1 = (unsigned)(spare >> 8) & 255;
      static const uint8_t lv[8] = {0, 7, 1, 2, 3, 4, 5, 6};
      memcpy(level[0], lv, 8);
      have[0] = 0xff, n = 8;
   } else if (l.wrange == W20) {
      r0 = (unsigned)spare & 255, r1 = (unsigned)(spare >> 8) & 255;
      static const uint8_t lv[8] = {0, 19, 4, 8, 11, 15};
      memcpy(level[0], lv, 8);
      n = 20;
   } else if (l.wrange == W32 && !(code[0] == 0 && code[1] == 255) && !(code[0] == 255 && code[1] == 0) &&
              (unsigned)spare >> 14 & 1) {
      const unsigned s = (unsigned)spare, eight = s >> 13 & 1, off = s >> 6 & 7, step = eight ? 8 : 12, k1 = eight ? 7 : 5;
      r0 = bc4_low3(code, off, s & 7), r1 = bc4_low3(code, off + k1 * step, s >> 3 & 7);
      have[0] = eight ? 0xff : 0x3f, n = 32;
      for (unsigned i = 0; i <= k1; i++) {
         const unsigned v = off + (i == 0 ? 0 : i == 1 ? k1 : i - 1) * step;
         level[0][i] = v < 32 ? v / 2 : v / 2 - 1;
      }
   } else if (l.wrange == W24) {
      flip[0] = code[0] > code[1];
      const unsigned both = (unsigned)spare | flip[0] << 21;
      r0 = both & 255, r1 = both >> 8 & 255, have[0] = both >> 16 | 0xc0;
      bc4_levels(W24, 24, 0, 255, r0, r1, have[0], level[0]);
      n = 24;
   } else if (l.wrange == W32) {
      flip[0] = code[0] > code[1];
      const int lo = flip[0] ? code[1] : code[0], hi = flip[0] ? code[0] : code[1];
      if (lo == 0 && hi == 255) {
         const unsigned both = (unsigned)spare | flip[0] << 15;
         r0 = both & 255, r1 = both >> 8;
      } else {
         const int other = (unsigned)spare & 255;
         r0 = lo == 0 ? other : lo, r1 = lo == 0 ? hi : other;
         have[0] = (unsigned)spare >> 8 & 0x3f;
      }
      have[0] |= (lo == 0) << 6 | (hi == 255) << 7;
      bc4_levels(W32, 32, lo, hi, r0, r1, have[0], level[0]);
      n = 32;
   } else {
      /* partition 1 of the arrays: the fixed ones */
      const unsigned bp = code[2] > code[3];
      const uint8_t *f = code + (bp ? 2 : 0), *r = code + (bp ? 0 : 2);
      mask = bcn2x_mask2(seed) ^ (bp ? 0 : 0xffff);
      r0 = r[0], r1 = r[1], flip[1] = true;
      if ((unsigned)spare & 4) {
         unsigned num = (unsigned)spare & 3, bit = 2;
         uint64_t idx = 0;
         uint8_t lv[16];
         for (unsigned t = 0; t < 16; t++) {
            lv[t] = 0;
            while (a4_rank_w[W16][lv[t]] != w[t])
               lv[t]++;
            if (mask >> t & 1)
               continue;
            for (uint64_t i = 0; i < 6; i++)
               for (unsigned k = 0; k < 2; k++)
                  if (bc4_pair[i][k] == lv[t])
                     idx |= i << (3 * t), num |= k << bit;
            bit++;
         }
         unsigned m = 0;
         for (unsigned t = 0; t < 16; t++)
            m += mask >> t & 1 && !(f[1] == 0 && lv[t] == 15) && !(f[0] == 255 && lv[t] == 0);
         if (!(num & 1))
            num &= (1u << (1 + bc4_digits[m])) - 1; /* what follows is no data */
         const bool shorter = num & 1;
         unsigned others = num >> 1 & 0x3f;
         const unsigned digit = bc4_short[__builtin_popcount(others)];
         num >>= shorter ? 7 : 1;
         for (unsigned t = 0; t < 16; t++) {
            if (!(mask >> t & 1))
               continue;
            uint64_t i = f[1] == 0 && lv[t] == 15 ? 6 : f[0] == 255 && lv[t] == 0 ? 7 : 0;
            if (!i && shorter) {
               unsigned d = num & ((1u << digit) - 1);
               num >>= digit;
               while (!(others >> i & 1) || d--)
                  i++;
            } else if (!i) {
               i = num % 6, num /= 6;
            }
            idx |= i << (3 * t);
         }
         b[0] = r0, b[1] = r1;
         for (unsigned i = 0; i < 6; i++)
            b[2 + i] = idx >> (8 * i);
         return true;
      }
      have[0] |= (unsigned)spare << 6, have[1] |= (f[1] == 0) << 6 | (f[0] == 255) << 7;
      bc4_levels(W16, 16, r0, r1, r0, r1, have[0], level[0]);
      bc4_levels(W16, 16, f[1], f[0], r0, r1, have[1], level[1]);
      n = 16;
   }
   uint64_t idx = 0;
   for (unsigned t = 0; t < 16; t++) {
      const unsigned p = mask >> t & 1;
      unsigned lv = 0, i = 0;
      while (a4_rank_w[l.wrange][lv] != w[t])
         lv++;
      lv = flip[p] ? n - 1 - lv : lv;
      while (i < 7 && !(have[p] >> i & 1 && level[p][i] == lv))
         i++;
      idx |= (uint64_t)i << (3 * t);
   }
   b[0] = r0, b[1] = r1;
   for (unsigned i = 0; i < 6; i++)
      b[2 + i] = idx >> (8 * i);
   return true;
}

#endif

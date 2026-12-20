/*
 * The CPU reference of the BCn tests (bcn_test.c, bcn_upload.c): spec-exact
 * decoders and the steered random blocks.
 *
 *   BC1-BC5: written here from the Khronos Data Format spec in double
 *            precision, rounded to the destination (RGBA8, or 16 bits for
 *            BC4 and BC5); ties (only BC1's 1/2 mix) round up.
 *   BC6H, BC7: Mesa's util/format BPTC decoder (integer, follows the spec).
 *
 * Include after <stdint.h>, <math.h> and "util/format/texcompress_bptc_tmp.h".
 */

#ifndef BCN_REF_H
#define BCN_REF_H

enum kind { BC1_RGB, BC1_RGBA, BC2, BC3, BC4U, BC4S, BC5U, BC5S, BC6U, BC6S, BC7, KINDS };

static unsigned
bcn_ref_block_bytes(enum kind k)
{
   return k == BC1_RGB || k == BC1_RGBA || k == BC4U || k == BC4S ? 8 : 16;
}

/* ---- references ------------------------------------------------------ */

static unsigned
round_half_up(double v)
{
   return (unsigned)floor(v + 0.5);
}

static int
round_away(double v)
{
   return v < 0 ? -(int)floor(-v + 0.5) : (int)floor(v + 0.5);
}

static uint64_t
le64(const uint8_t *p)
{
   uint64_t v = 0;
   for (int i = 7; i >= 0; i--)
      v = v << 8 | p[i];
   return v;
}

/* S3TC colour block (8 bytes) -> RGBA8 of texel t. */
static void
ref_s3tc_color(const uint8_t *b, int t, bool four_always, bool alpha_ok, uint8_t out[4])
{
   unsigned c0 = b[0] | b[1] << 8, c1 = b[2] | b[3] << 8;
   unsigned idx = (le64(b) >> (32 + 2 * t)) & 3;
   bool four = four_always || c0 > c1;
   unsigned shift[3] = {11, 5, 0}, max[3] = {31, 63, 31};

   if (!four && idx == 3) {
      out[0] = out[1] = out[2] = 0;
      out[3] = alpha_ok ? 0 : 255;
      return;
   }
   for (int c = 0; c < 3; c++) {
      double e0 = (double)((c0 >> shift[c]) & max[c]) / max[c];
      double e1 = (double)((c1 >> shift[c]) & max[c]) / max[c];
      double v;
      if (idx == 0)
         v = e0;
      else if (idx == 1)
         v = e1;
      else if (four)
         v = idx == 2 ? (2 * e0 + e1) / 3 : (e0 + 2 * e1) / 3;
      else
         v = (e0 + e1) / 2;
      /* (c0 + c1) / 62 * 255 can be exactly x.5 in real arithmetic; compute
       * that case from integers so double rounding cannot hide the tie.
       */
      if (!four && idx == 2) {
         unsigned s = ((c0 >> shift[c]) & max[c]) + ((c1 >> shift[c]) & max[c]);
         out[c] = (2 * s * 255 + 2 * max[c]) / (4 * max[c]);
      } else {
         out[c] = round_half_up(v * 255);
      }
   }
   out[3] = 255;
}

/* RGTC channel (8 bytes) of texel t as a real number in [0,1] or [-1,1]. */
static double
ref_rgtc(const uint8_t *b, int t, bool is_signed)
{
   int r0 = is_signed ? (int8_t)b[0] : b[0];
   int r1 = is_signed ? (int8_t)b[1] : b[1];
   double s = is_signed ? 127.0 : 255.0;
   double e0 = (r0 < -127 ? -127 : r0) / s, e1 = (r1 < -127 ? -127 : r1) / s;
   int code = (le64(b) >> (16 + 3 * t)) & 7;

   if (code == 0)
      return e0;
   if (code == 1)
      return e1;
   if (r0 > r1)
      return ((8 - code) * e0 + (code - 1) * e1) / 7;
   if (code < 6)
      return ((6 - code) * e0 + (code - 1) * e1) / 5;
   if (code == 6)
      return is_signed ? -1.0 : 0.0;
   return 1.0;
}

static uint16_t
ref_rgtc16(const uint8_t *b, int t, bool is_signed)
{
   double v = ref_rgtc(b, t, is_signed);
   if (is_signed)
      return (uint16_t)(int16_t)round_away(v * 32767);
   return round_half_up(v * 65535);
}

/* The expected destination texel (kinds[k].texel_bytes bytes). */
static void
reference(enum kind k, const uint8_t *b, int t, uint8_t *out)
{
   uint16_t *o16 = (uint16_t *)out;
   switch (k) {
   case BC1_RGB:
   case BC1_RGBA:
      ref_s3tc_color(b, t, false, k == BC1_RGBA, out);
      break;
   case BC2:
      ref_s3tc_color(b + 8, t, true, true, out);
      out[3] = ((le64(b) >> (4 * t)) & 0xf) * 17;
      break;
   case BC3:
      ref_s3tc_color(b + 8, t, true, true, out);
      out[3] = round_half_up(ref_rgtc(b, t, false) * 255);
      break;
   case BC4U:
   case BC4S:
      o16[0] = ref_rgtc16(b, t, k == BC4S);
      break;
   case BC5U:
   case BC5S:
      o16[0] = ref_rgtc16(b, t, k == BC5S);
      o16[1] = ref_rgtc16(b + 8, t, k == BC5S);
      break;
   case BC6U:
   case BC6S: {
      float f[4];
      fetch_rgb_float_from_block(b, f, t, k == BC6S);
      for (int c = 0; c < 4; c++)
         o16[c] = _mesa_float_to_half(f[c]);
      break;
   }
   case BC7:
      fetch_rgba_unorm_from_block(b, out, t);
      break;
   default:
      abort();
   }
}

/* ---- test blocks ----------------------------------------------------- */

static uint64_t rng = 0x9e3779b97f4a7c15ull;

static uint8_t
rnd8(void)
{
   rng ^= rng << 13;
   rng ^= rng >> 7;
   rng ^= rng << 17;
   return rng >> 24;
}

static bool
has_neg_zero(const uint8_t *b)
{
   for (int t = 0; t < 16; t++) {
      float f[4];
      fetch_rgb_float_from_block(b, f, t, true);
      for (int c = 0; c < 3; c++)
         if (f[c] == 0.0f && signbit(f[c]))
            return true;
   }
   return false;
}

/* bench uniform: every BC6H/BC7 block in this mode (BC7: the mode number;
 * BC6H: the low mode bits, 5 of them), as real textures use few modes;
 * negative: random blocks
 */
static int g_force_mode = -1;

/* Random blocks, with every fourth block steered at the cases that matter. */
static void
make_block(enum kind k, unsigned n, uint8_t *b)
{
   for (unsigned i = 0; i < bcn_ref_block_bytes(k); i++)
      b[i] = rnd8();
   if (g_force_mode >= 0) {
      if (k == BC7)
         b[0] = (b[0] & ~((2u << g_force_mode) - 1)) | (1u << g_force_mode);
      else if (k == BC6U || k == BC6S)
         b[0] = (b[0] & ~0x1fu) | g_force_mode;
      return;
   }
   if (n % 4)
      return;
   unsigned sel = (n / 4) % 8;
   switch (k) {
   case BC1_RGB:
   case BC1_RGBA:
      if (sel < 4) { /* three-colour mode, and the 1/2 tie (red 31 = 15 + 16) */
         uint16_t c0 = (b[0] | b[1] << 8) & 0x07ff, c1 = (b[2] | b[3] << 8) | 0x8000;
         if (sel == 0)
            c0 |= 15 << 11, c1 = (c1 & 0x07ff) | 16 << 11;
         b[0] = c0, b[1] = c0 >> 8, b[2] = c1, b[3] = c1 >> 8;
      } else if (sel == 4) {
         b[2] = b[0], b[3] = b[1]; /* c0 == c1 */
      }
      break;
   case BC3:
   case BC4U:
   case BC4S:
   case BC5U:
   case BC5S:
      if (sel == 0)
         b[0] = 0x80, b[1] = 0x81; /* -128 and -127 signed */
      else if (sel == 1)
         b[0] = b[1]; /* equal endpoints: the five-value mode */
      else if (sel == 2)
         b[0] = 0x00, b[1] = 0xff;
      if (k == BC5U || k == BC5S)
         b[8] = b[1], b[9] = b[0];
      break;
   case BC7:
      if (sel == 7)
         b[0] = 0; /* no mode bit: reserved, decodes to zero */
      else
         b[0] = (b[0] & ~((2u << sel) - 1)) | (1u << sel); /* mode sel */
      break;
   case BC6S:
      /* -0.0 (0x8000) must stay -0.0. */
      /* Mode 15 (16-bit endpoints, 4-bit deltas): all-ones endpoints and
       * zero deltas make every channel -1 before finish_unquantize, which
       * is -0.0; the index bits (65 and up) stay random.
       */
      if (sel < 2) {
         uint8_t bits[65];
         for (int i = 0; i < 65; i++)
            bits[i] = i < 5 ? (0x0f >> i) & 1 : !((i >= 35 && i <= 38) || (i >= 45 && i <= 48) || (i >= 55 && i <= 58));
         for (int i = 0; i < 65; i++)
            b[i / 8] = (b[i / 8] & ~(1u << (i % 8))) | bits[i] << (i % 8);
      }
      break;
   default: /* BC6H: the 5 random mode bits already cover reserved modes */
      break;
   }
}

#endif /* BCN_REF_H */

/* The scene, the same in ir_test.c (struct quad, quad_at()): quad p of n is 1 to 3 pixels
 * wide and high, at a quarter pixel plus 1/32, so that no edge meets a sample. Blocks of the
 * image get only early quads (zone 0), only late ones (1), both (2) or none (3): a tile
 * without geometry in one part of a render pass is a case of its own.
 */
layout(push_constant) uniform Push {
   uint n, seed, size, layers;
   uint flags;
} pc;

#define FLAG_LAYERED 1u
#define FLAG_VIEWPORTS 2u
#define FLAG_VIEWS 4u

uint hash(uint x)
{
   x ^= x >> 16; x *= 0x7feb352du;
   x ^= x >> 15; x *= 0x846ca68bu;
   return x ^ (x >> 16);
}

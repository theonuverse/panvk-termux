#version 450
/* Primitive p emits (pattern >> 2p) & 3 primitives (p modulo 16), each of
 * which covers one pixel of its own: 4 pixels per input primitive. With MULTI every
 * quarter of the image is a viewport. */
layout(IN_PRIM) in;
layout(OUT_PRIM, max_vertices = 3 * VERTS) out;
layout(constant_id = 0) const int PRIMS = 1; /* per instance */
layout(location = 0) in flat uint i_pattern[];
layout(location = 0) out flat uint o_value;
#ifdef MULTI
const int SIZE = 128;
#else
const int SIZE = 256;
#endif
void main()
{
   const int p = gl_PrimitiveIDIn + int(gl_in[0].gl_Position.y) * PRIMS;
   const uint n = (i_pattern[0] >> (2 * (gl_PrimitiveIDIn % 16))) & 3u;
   for (int k = 0; k < int(n); k++) {
      const int at = p * 4 + k;
      const vec2 c = vec2(at % SIZE, at % (SIZE * SIZE) / SIZE) + 0.5;
      /* A point on the center; a line from this center to the next, whose
       * last pixel is not drawn; a triangle around the center only. */
      const vec2 off[3] = vec2[3](
#if VERTS == 1
         vec2(0.0), vec2(0.0), vec2(0.0));
#elif VERTS == 2
         vec2(0.0), vec2(1.0, 0.0), vec2(0.0));
#else
         vec2(-0.4, -0.4), vec2(0.9, -0.4), vec2(-0.4, 0.9));
#endif
      for (int v = 0; v < VERTS; v++) {
         o_value = uint(at) + 1u;
         gl_PointSize = 1.0;
         gl_Position = vec4((c + off[v]) / float(SIZE) * 2.0 - 1.0, 0.0, 1.0);
#ifdef MULTI
         gl_ViewportIndex = at / (SIZE * SIZE);
#endif
         EmitVertex();
      }
      EndPrimitive();
   }
}

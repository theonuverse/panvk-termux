#version 460
#extension GL_GOOGLE_include_directive : require
#include "tess_common.glsl"
/* The test replaces these modes */
layout(quads, equal_spacing, ccw, point_mode) in;
layout(location = 0) in uint cid[];
layout(location = 1) in uint cvalue[];
layout(location = 2) in patch uint bad;
layout(xfb_buffer = 0, xfb_offset = 0, xfb_stride = 16, location = 0) out flat uvec4 capture;
layout(location = 1) out vec2 uv;
void main()
{
   uint wrong = bad;
   for (uint i = 0; i < 4; i++)
      if (cid[i] != cid[0] || cvalue[i] != corner(cid[0], 100u + i)) wrong++;
   if (gl_PrimitiveID != (cid[0] - first) % stride) wrong += 1000u;
   capture = uvec4(floatBitsToUint(gl_TessCoord.xy), cid[0], wrong);
   uv = gl_TessCoord.xy;
   gl_Position = vec4((vec2(cid[0] % cells, cid[0] / cells) + uv) / float(cells) * 2.0 - 1.0, .5, 1);
   gl_PointSize = 1.0;
}

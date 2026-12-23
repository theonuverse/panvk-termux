#version 460
#extension GL_GOOGLE_include_directive : require
#extension GL_ARB_shader_viewport_layer_array : require
#include "ir_scene.glsl"

layout(location = 0) flat out uint o_h;
layout(location = 1) flat out uint o_p;
/* Only here to fill the tiler heap */
layout(location = 2) flat out vec4 o_fill[8];
#ifdef XFB
layout(xfb_buffer = 0, xfb_offset = 0, xfb_stride = 8, location = 10) flat out uvec2 o_xfb;
#endif

void main()
{
   const uint p = gl_VertexIndex / 6, c = uint[6](0, 1, 2, 2, 1, 3)[gl_VertexIndex % 6];
   const uint a = hash(p * 2 + pc.seed), b = hash(p * 2 + 1 + pc.seed + 0x9e3779b9u);
   const uint t = p * 5 / pc.n, block = pc.size / 4;
   const uint zone = t < 2 ? (a & 1) * 2 : t == 2 ? 2 : 1 + (a & 1);
   const uint by = (a >> 1) & 3, bx = (zone - 2 * by) & 3;
   const uvec2 at = uvec2(bx, by) * block * 4 + uvec2(a >> 12, b & 0xffff) % ((block - 4) * 4);
   const uvec2 wh = 4 + uvec2(b >> 16, b >> 20) % 9;
   const uint h = hash(a ^ b);
   vec2 xy = vec2(at + wh * uvec2(c & 1, c >> 1)) / 4.0 + 1.0 / 32.0;

   gl_Position = vec4(xy / float(pc.size) * 2.0 - 1.0, float(b >> 24) / 256.0, 1.0);
   if ((pc.flags & FLAG_VIEWPORTS) != 0) {
      const uint v = h & 3;
      /* Viewport v starts at -(384 + 64 v) and is 1024 wide. The geometry shader picks it */
      gl_Position.x = (xy.x + 384.0 + 64.0 * float(v)) / 512.0 - 1.0;
   }
   gl_Layer = (pc.flags & FLAG_LAYERED) != 0 ? int(hash(h) % pc.layers) : 0;
   o_h = h;
   o_p = p;
   for (uint i = 0; i < 8; i++)
      o_fill[i] = vec4(h >> i, p, c, i);
#ifdef XFB
   o_xfb = uvec2(gl_VertexIndex, h);
#endif
}

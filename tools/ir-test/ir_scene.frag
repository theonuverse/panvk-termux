#version 460
#extension GL_GOOGLE_include_directive : require
#extension GL_EXT_multiview : require
#ifdef TILE
#extension GL_EXT_shader_tile_image : require
#endif
#include "ir_scene.glsl"
#include "ir_value.glsl"

layout(constant_id = 0) const bool DISCARD = false;
layout(constant_id = 1) const bool COUNT = false;
layout(set = 0, binding = 1) buffer Counts { uint count[]; };
layout(location = 0) flat in uint i_h;
layout(location = 1) flat in uint i_p;
layout(location = 2) flat in vec4 i_fill[8];
#ifdef TILE
layout(location = 0) tileImageEXT highp uattachmentEXT t_color;
#endif
layout(location = 0) out T o[8];

void main()
{
   uint h = i_h;
   if ((pc.flags & FLAG_VIEWS) != 0)
      h ^= gl_ViewIndex * 0x01000193u;
   /* Never true, but the compiler cannot know */
   vec4 s = vec4(0);
   for (int i = 0; i < 8; i++)
      s += i_fill[i];
   if (s.x + s.y + s.z + s.w < 0.0)
      h = 0;
   if (COUNT)
      atomicAdd(count[uint(gl_FragCoord.y) * pc.size + uint(gl_FragCoord.x)], 1);
   if (DISCARD && (i_h >> 28 & 3) == 0)
      discard;
#ifdef DEPTH
   gl_FragDepth = float(i_h >> 20 & 255) / 256.0;
#endif
   for (uint rt = 0; rt < 8; rt++)
      o[rt] = value(h, rt);
#ifdef TILE
   /* Right only when every quad reads what the ones before it wrote */
   o[0].x = colorAttachmentReadEXT(t_color).x * 3 + h;
#endif
}

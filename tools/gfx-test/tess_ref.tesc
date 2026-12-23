#version 460
#extension GL_GOOGLE_include_directive : require
#include "tess_common.glsl"
layout(vertices = 4) out;
layout(location = 0) in uint id[];
layout(location = 1) in uint value[];
layout(location = 0) out uint cid[];
layout(location = 1) out uint cvalue[];
layout(location = 2) out patch uint bad;
float level(uint id, uint i)
{
   const uint h = hash(id * 8u + i), kind = hash(id) & 15u;
   if (kind < HIGH) return 1.0 + float(h % 1008u) / 16.0;
   if (kind == 13u) return i == (id & 3u) ? (id & 4u) != 0 ? uintBitsToFloat(0x7fc00000u) : -float(h & 1u) : 2.0;
   if (kind == 14u) return 1.0;
   if (kind == 15u) return i == (id & 3u) ? 3.0 : 1.0;
   return 1.0 + float(h % 80u) / 16.0;
}
void main()
{
   cid[gl_InvocationID] = id[0];
   cvalue[gl_InvocationID] = corner(id[0], 100u + gl_InvocationID);
   if (gl_InvocationID == 0) {
      uint wrong = gl_PatchVerticesIn != PATCH ? 1u : 0u;
      for (uint i = 0; i < PATCH; i++)
         if (id[i] != id[0] || value[i] != corner(id[0], i) || gl_in[i].gl_Position != vec4(i, id[0], 0, 1)) wrong++;
      if (gl_PrimitiveID != (id[0] - first) % stride) wrong += 100u;
      bad = wrong;
      for (uint i = 0; i < 4; i++) gl_TessLevelOuter[i] = level(id[0], i);
      for (uint i = 0; i < 2; i++) gl_TessLevelInner[i] = level(id[0], 4u + i);
   }
}

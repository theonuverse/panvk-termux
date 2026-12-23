#version 460
#extension GL_GOOGLE_include_directive : require
/* What is in the images before the render pass: another number in every sample */
#include "ir_scene.glsl"
#include "ir_value.glsl"
layout(location = 0) out T o[8];
void main()
{
   const uint h = hash(uint(gl_FragCoord.x) + uint(gl_FragCoord.y) * 1024 + gl_SampleID * 0x10000000u + gl_Layer * 0x200000u + 0xabcdu);
   gl_FragDepth = float(h >> 24) / 256.0;
   for (uint rt = 0; rt < 8; rt++)
      o[rt] = value(h, rt);
}

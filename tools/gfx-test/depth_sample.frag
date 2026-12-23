#version 460
#extension GL_GOOGLE_include_directive : require

#include "depth_common.glsl"
layout(location = 0) out vec4 o;
void main()
{
   o = vec4(float(1u << draw) / 255.0, 0, 0, alpha());
   if (((rnd(3u) >> gl_SampleID) & 1u) != 0u) discard;
}

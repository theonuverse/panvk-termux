#version 460
#extension GL_GOOGLE_include_directive : require
layout(early_fragment_tests) in;
#include "depth_common.glsl"
layout(location = 0) out vec4 o;
void main()
{
   o = vec4(float(1u << draw) / 255.0, 0, 0, alpha());
   count();
   gl_SampleMask[0] = int(rnd(2u) >> 8);
}

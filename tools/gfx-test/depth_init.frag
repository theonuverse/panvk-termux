#version 460
#extension GL_GOOGLE_include_directive : require
#include "depth_common.glsl"
void main() { gl_FragDepth = z0[pixel() * samples + uint(gl_SampleID)]; }

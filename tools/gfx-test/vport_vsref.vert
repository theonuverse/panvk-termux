#version 460
#extension GL_GOOGLE_include_directive : require
#include "vport_common.glsl"
#include "vport_common_vs.glsl"
void main() { vertex(); place(color.w); }

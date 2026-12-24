#version 460
#extension GL_GOOGLE_include_directive : require
#extension GL_ARB_shader_viewport_layer_array : require
#define WRITE
#include "vport_common.glsl"
#include "vport_common_vs.glsl"
void main() { vertex(); place(color.w); }

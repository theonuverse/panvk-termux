#version 460
#extension GL_GOOGLE_include_directive : require
#include "tess_common.glsl"
layout(location = 0) out uint id;
layout(location = 1) out uint value;
void main()
{
   id = first + gl_VertexIndex / PATCH + gl_InstanceIndex * stride;
   value = corner(id, gl_VertexIndex % PATCH);
   gl_Position = vec4(gl_VertexIndex % PATCH, id, 0, 1);
}

#version 460
layout(binding = 0) readonly buffer I { uint v[]; } src;
layout(location = 0) flat out uvec2 o;
void main()
{
   o = uvec2(gl_VertexIndex, src.v[gl_VertexIndex]);
   gl_Position = vec4((gl_VertexIndex + .5) / 128 - 1, 0, 0, 1);
   gl_PointSize = 1;
}

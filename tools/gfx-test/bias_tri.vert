#version 450
/* A triangle, or lines and points, from push constants. */
layout(push_constant) uniform P { vec4 pos[3]; uint vp; } p;
void main()
{
   gl_Position = p.pos[gl_VertexIndex % 3];
   gl_PointSize = 1.0;
}

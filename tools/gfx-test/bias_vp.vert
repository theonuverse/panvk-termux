#version 450
#extension GL_ARB_shader_viewport_layer_array : require
layout(push_constant) uniform P { vec4 pos[3]; uint vp; } p;
void main()
{
   gl_Position = p.pos[gl_VertexIndex % 3];
   gl_PointSize = 1.0;
   gl_ViewportIndex = int(p.vp);
}

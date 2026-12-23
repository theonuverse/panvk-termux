#version 460
#extension GL_ARB_shader_viewport_layer_array : require
/* One triangle over everything, instance i to layer i */
void main()
{
   gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1);
   gl_Layer = gl_InstanceIndex;
}

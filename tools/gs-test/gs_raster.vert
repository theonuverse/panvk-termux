#version 450
layout(push_constant) uniform P { uint pattern; };
layout(location = 0) out flat uint o_pattern;
void main()
{
   o_pattern = pattern;
   gl_Position = vec4(gl_VertexIndex, gl_InstanceIndex, 0.0, 1.0);
}

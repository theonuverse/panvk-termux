#version 460
layout(push_constant) uniform P { uint draw, w, samples, seed; float z; };
void main() { gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, z, 1); }

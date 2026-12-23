#version 460
/* Draws from pixel column clip on: the rest is clipped. cull: 0 no vertex, 1 all but one, 2 all are outside */
layout(push_constant) uniform P { uint draw, w, samples, seed; float z, clip; uint cull; };
out gl_PerVertex { vec4 gl_Position; float gl_ClipDistance[2]; float gl_CullDistance[1]; };
void main()
{
   gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, z, 1);
   gl_ClipDistance[0] = 1;
   gl_ClipDistance[1] = (gl_Position.x + 1) * w / 2 - clip;
   gl_CullDistance[0] = cull == 2 || cull == 1 && gl_VertexIndex != 1 ? -1 : 1;
}

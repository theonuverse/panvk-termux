#version 450
/* A grid of small triangles, split between the draws; no vertex buffer but
 * the colour, one per instance. */
layout(push_constant) uniform P { uint draw, draws, tris; };
layout(location = 0) in vec4 color;
layout(location = 0) out vec4 o_color;
layout(location = 1) out vec4 o_a;
layout(location = 2) out vec4 o_b;
void main()
{
   uint tri = uint(gl_VertexIndex) / 3u * draws + draw;
   uint side = uint(ceil(sqrt(float(tris * draws))));
   vec2 cell = vec2(tri % side, tri / side);
   vec2 corner = vec2(gl_VertexIndex % 3 == 1, gl_VertexIndex % 3 == 2);
   gl_Position = vec4((cell + corner * 0.9) / float(side) * 2.0 - 1.0, 0.0, 1.0);
   o_color = color;
   o_a = vec4(cell / float(side), corner);
   o_b = vec4(float(gl_VertexIndex));
}

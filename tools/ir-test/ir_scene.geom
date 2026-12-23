#version 460
layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(location = 0) flat in uint i_h[];
layout(location = 1) flat in uint i_p[];
layout(location = 2) flat in vec4 i_fill[][8];
layout(location = 0) flat out uint o_h;
layout(location = 1) flat out uint o_p;
layout(location = 2) flat out vec4 o_fill[8];

void main()
{
   for (int v = 0; v < 3; v++) {
      gl_Position = gl_in[v].gl_Position;
#ifdef VIEWPORTS
      gl_ViewportIndex = int(i_h[v] & 3);
#endif
      o_h = i_h[v];
      o_p = i_p[v];
      o_fill = i_fill[v];
      EmitVertex();
   }
}

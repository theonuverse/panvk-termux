#version 450
layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(location = 0) in vec4 i_color[];
layout(location = 1) in vec4 i_a[];
layout(location = 2) in vec4 i_b[];
layout(location = 0) out vec4 o_color;
void main()
{
   for (int i = 0; i < 3; i++) {
      gl_Position = gl_in[i].gl_Position;
      o_color = i_color[i] * vec4(1.0, 0.5 + 0.5 * i_a[0].x, 0.5 + 0.5 * i_a[0].y, 1.0) + min(i_b[i], 0.0);
      EmitVertex();
   }
   EndPrimitive();
}

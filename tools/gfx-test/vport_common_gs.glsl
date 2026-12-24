layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(location = 0) flat in uvec4 v_color[];
layout(location = 1) in vec2 v_smooth[];
layout(location = 0) flat out uvec4 color;
layout(location = 1) out vec2 smooth_;
void main()
{
   for (int i = 0; i < 3; i++) {
      gl_Position = gl_in[i].gl_Position;
      color = v_color[0];
      smooth_ = v_smooth[i];
      place(color.w);
      EmitVertex();
   }
}

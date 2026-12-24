layout(triangles, equal_spacing, ccw) in;
layout(location = 0) in uvec4 c_color[];
layout(location = 1) in vec2 c_smooth[];
layout(location = 0) flat out uvec4 color;
layout(location = 1) out vec2 smooth_;
void main()
{
   gl_Position = gl_TessCoord.x * gl_in[0].gl_Position + gl_TessCoord.y * gl_in[1].gl_Position + gl_TessCoord.z * gl_in[2].gl_Position;
   smooth_ = gl_TessCoord.x * c_smooth[0] + gl_TessCoord.y * c_smooth[1] + gl_TessCoord.z * c_smooth[2];
   color = c_color[0];
   place(color.w);
}

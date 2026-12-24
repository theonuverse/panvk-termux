#version 460
layout(vertices = 3) out;
layout(location = 0) flat in uvec4 color[];
layout(location = 1) in vec2 smooth_[];
layout(location = 0) out uvec4 c_color[];
layout(location = 1) out vec2 c_smooth[];
void main()
{
   gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
   c_color[gl_InvocationID] = color[gl_InvocationID];
   c_smooth[gl_InvocationID] = smooth_[gl_InvocationID];
   gl_TessLevelOuter[0] = gl_TessLevelOuter[1] = gl_TessLevelOuter[2] = 1 + color[0].x % 3;
   gl_TessLevelInner[0] = 1 + color[0].y % 3;
}

#version 460
/* Reads target 0 and the depth out of the tile buffer, writes both to target 1 */
layout(input_attachment_index = 0, set = 0, binding = 2) uniform usubpassInput i_color;
layout(input_attachment_index = 4, set = 0, binding = 3) uniform subpassInput i_depth;
layout(location = 1) out uvec4 o;
void main()
{
   o = uvec4(subpassLoad(i_color).x, uint(subpassLoad(i_depth).x * 256.0 + 0.5), 0, 0);
}

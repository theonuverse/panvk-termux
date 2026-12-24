#version 460
layout(location = 0) flat in uvec4 color;
layout(location = 1) in vec2 smooth_;
layout(location = 0) out uvec4 o;
void main() { o = uvec4(color.x + 65536 * color.y, color.z, floatBitsToUint(smooth_.x), 1 + gl_ViewportIndex + 16 * gl_Layer); }

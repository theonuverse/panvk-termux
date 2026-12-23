#version 460
#extension GL_EXT_multiview : require
layout(constant_id = 0) const uint MULTI = 0;
layout(push_constant) uniform P { uint view, count; };
layout(location = 0) flat in uvec3 color;
layout(location = 1) in vec2 smooth_;
layout(location = 0) out uvec4 o;
void main() { o = uvec4(color.x + 65536 * color.y, color.z, floatBitsToUint(smooth_.x), 1 + (MULTI != 0 ? gl_ViewIndex : view)); }

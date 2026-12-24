#version 460
layout(push_constant) uniform P { uint only_vp, only_layer; };
layout(location = 0) flat in uvec4 color;
layout(location = 1) in vec2 smooth_;
layout(location = 0) out uvec4 o;
void main() { o = uvec4(color.x + 65536 * color.y, color.z, floatBitsToUint(smooth_.x), 1 + only_vp + 16 * only_layer); }

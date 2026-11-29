#version 450
layout(push_constant) uniform PC { vec4 rect; vec4 uv; vec2 scr; float alpha; } pc;
layout(set = 0, binding = 0) uniform sampler2D tex;
layout(location = 0) in vec2 vuv;
layout(location = 0) out vec4 o;
// the textures are premultiplied: a surface opacity (wp_alpha_modifier) scales every channel
void main() { o = texture(tex, vuv) * pc.alpha; }

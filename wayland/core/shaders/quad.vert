#version 450
layout(push_constant) uniform PC { vec4 rect; vec4 uv; vec2 scr; float alpha; } pc;
layout(location = 0) out vec2 vuv;
void main() {
   vec2 p = vec2(float(gl_VertexIndex & 1), float(gl_VertexIndex >> 1));
   vec2 px = pc.rect.xy + p * pc.rect.zw;
   gl_Position = vec4(px / pc.scr * 2.0 - 1.0, 0.0, 1.0);
   vuv = pc.uv.xy + p * pc.uv.zw;
}

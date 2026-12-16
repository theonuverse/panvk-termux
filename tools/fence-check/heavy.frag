#version 450
layout(push_constant) uniform Push { vec4 color; int iterations; } pc;
layout(location = 0) out vec4 color;
void main() {
    float a = fract(gl_FragCoord.x * 0.013 + gl_FragCoord.y * 0.007);
    for (int i = 0; i < pc.iterations; i++)
        a = fract(a * 1.2113 + 0.1137); // only there to take time
    color = vec4(pc.color.rgb + a * 1e-6, 1.0);
}

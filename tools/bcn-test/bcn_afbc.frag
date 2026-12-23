#version 450
#extension GL_EXT_samplerless_texture_functions : require
layout(binding = 0) uniform texture2D t;
layout(location = 0) out vec4 o;
void main() { o = texelFetch(t, ivec2(gl_FragCoord.xy), 0); }

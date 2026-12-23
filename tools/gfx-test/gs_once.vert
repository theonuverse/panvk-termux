#version 460
layout(location = 0) out flat uint instance;
void main() { instance = gl_InstanceIndex; gl_Position = vec4(0); }

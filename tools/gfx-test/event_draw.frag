#version 460
layout(binding = 0) readonly buffer I { uint v[]; } src;
layout(binding = 1) buffer O { uint v[]; } dst;
layout(push_constant) uniform P { uint from_vertex; };
layout(location = 0) flat in uvec2 i;
void main()
{
   dst.v[i.x] = from_vertex != 0 ? i.y : src.v[i.x];
}

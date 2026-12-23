#version 460
layout(set = 0, binding = 3) buffer Seen { uint seen, bad; };
layout(location = 0) in flat uvec4 d;
layout(location = 0) out vec4 o;
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void main()
{
   o = vec4(1);
   atomicAdd(seen, 1);
   if (d.w != hash(d.x ^ d.y * 7 ^ d.z))
      atomicAdd(bad, 1);
}

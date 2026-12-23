#version 460
/* Counts the pixels whose varyings are not what the vertex shader wrote */
layout(set = 0, binding = 2) buffer Total { uint total, bad, seen; };
layout(location = 0) in vec4 a;
layout(location = 1) in flat uvec2 b;
layout(location = 0) out vec4 o;
layout(constant_id = 0) const uint VARY = 1;
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void main()
{
   o = VARY != 0 ? a : vec4(1);
   if (VARY != 0) {
      atomicAdd(seen, 1);
      if (b.x - hash(b.y) >= (VARY == 2 ? 8 : 1) || any(greaterThan(abs(a.xy - (gl_FragCoord.xy / 256.0 - 1.0)), vec2(.02))))
         atomicAdd(bad, 1);
   }
}

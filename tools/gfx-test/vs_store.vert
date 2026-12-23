#version 460
/* Counts how often it runs for each vertex */
layout(push_constant) uniform P { uint base, stride, group, mode; };
layout(set = 0, binding = 0) buffer Hits { uint hits[]; };
layout(set = 0, binding = 1) writeonly buffer Plain { uvec2 plain[]; };
layout(set = 0, binding = 2) buffer Total { uint total, bad; };
layout(set = 0, binding = 3) buffer Log { uint slot[]; };
layout(constant_id = 0) const uint VARY = 1;  /* 1: varyings, 2: that depend on the result of the atomic */
layout(constant_id = 1) const bool PSIZ = false;
layout(constant_id = 2) const bool PROBE = false; /* for experiments with the driver */
layout(location = 0) out vec4 a;
layout(location = 1) out flat uvec2 b;
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void main()
{
   const uint v = gl_VertexIndex - base + gl_InstanceIndex * stride;
   const uint n = atomicAdd(hits[v], 1);
   plain[v] = uvec2(hash(v), n);
   const uint at = atomicAdd(total, 1);
   if (at < slot.length() / 4)
      slot[at * 4] = v;
   if (PROBE && at < slot.length() / 4) {
      slot[at * 4 + 1] = gl_DrawID;
      slot[at * 4 + 2] = gl_BaseVertex;
      slot[at * 4 + 3] = gl_BaseInstance;
   }
   /* Small primitives: all vertices of a group are close to each other */
   const uint h = hash(v / group), c = v % 3;
   vec2 p = vec2(h & 1023u, h >> 10 & 1023u) / 512.0 - 1.0;
   p += vec2(c == 1 ? .02 : 0, c == 2 ? .02 : 0) + vec2(v % group / 3 & 7u, v % group / 24 & 7u) * .004;
   if (mode == 1) p += 5.0;                  /* outside */
   if (mode == 2) p = vec2(0.1);             /* no area */
   if (mode == 3) p = vec2(uintBitsToFloat(0x7fc00000u));
   gl_Position = vec4(p, .5, 1);
   if (PSIZ)
      gl_PointSize = 2.0;
   a = vec4(p, VARY == 2 ? float(n) : 0, 1);
   b = VARY != 0 ? uvec2(hash(v) + (VARY == 2 ? n : 0), v) : uvec2(0);
}

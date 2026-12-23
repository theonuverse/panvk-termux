#version 460
/* Counts how often it runs for each input primitive, and emits what depends on it */
layout(triangles, invocations = 2) in;
layout(triangle_strip, max_vertices = 6) out;
layout(push_constant) uniform P { uint prims; };
layout(set = 0, binding = 0) buffer Hits { uint hits[]; };
layout(set = 0, binding = 1) writeonly buffer Tickets { uint tickets[]; };
layout(set = 0, binding = 2) buffer Total { uint total; };
layout(constant_id = 0) const uint EMIT = 0;  /* triangles: 0: one, 1: 0 to 2 by the primitive, 2: 1 or 2 by the result of the atomic, 3: none */
layout(location = 0) in flat uint instance[];
layout(xfb_buffer = 0, xfb_offset = 0, xfb_stride = 32, location = 0) out flat uvec4 d;
layout(xfb_buffer = 0, xfb_offset = 16) out gl_PerVertex { vec4 gl_Position; };
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void main()
{
   const uint key = (instance[0] * prims + gl_PrimitiveIDIn) * 2 + gl_InvocationID;
   atomicAdd(hits[key], 1);
   const uint ticket = atomicAdd(total, 1);
   tickets[key] = ticket;
   const uint n = EMIT == 0 ? 1 : EMIT == 1 ? hash(key) % 3 : EMIT == 2 ? 1 + (ticket & 1) : 0;
   const uint h = hash(key);
   for (uint t = 0; t < n; t++) {
      for (uint c = 0; c < 3; c++) {
         const vec2 p = vec2(h & 1023u, h >> 10 & 1023u) / 520.0 - 1.0;
         d = uvec4(key, ticket, t, hash(key ^ ticket * 7 ^ t));
         gl_Position = vec4(p + vec2(c == 1 ? .02 : 0, c == 2 ? .02 : 0) * (1 + t), .5, 1);
         EmitVertex();
      }
      EndPrimitive();
   }
}

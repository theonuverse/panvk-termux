layout(constant_id = 0) const uint STORES = 0;
layout(location = 0) in uint a_vertex;     // 4 * triangle + corner
layout(location = 1) in uint a_instance;   // changes with the instance: firstInstance counts
layout(binding = 0, std430) buffer Hits { uint hits; };
layout(location = 0) flat out uvec4 color;
layout(location = 1) out vec2 smooth_;
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void vertex()
{
   const uint prim = a_vertex / 4 + 1000 * a_instance;
   const uint r = hash(prim), c = hash(4 * prim + a_vertex % 4);
   const vec2 at = vec2(r & 0xffff, r >> 16) / 65535.0 * 2.0 - 1.0, of = vec2(c & 0xffff, c >> 16) / 65535.0 * 2.0 - 1.0;
   gl_Position = vec4(at + 0.5 * of, 0.5, 1.0) * (1.0 + 0.4 * of.x);
   gl_PointSize = 1.0 + float(r % 4);
   color = uvec4(a_vertex, a_instance, gl_VertexIndex + 65536 * gl_InstanceIndex, (r >> 5) % 4 | ((r >> 9) & 1) << 4);
   smooth_ = of;
   if (STORES != 0)
      atomicAdd(hits, 1);
}

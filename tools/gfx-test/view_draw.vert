#version 460
#extension GL_EXT_multiview : require
layout(constant_id = 0) const uint MULTI = 0;   // the view is gl_ViewIndex, else a push constant
layout(constant_id = 1) const uint STORES = 0;
layout(constant_id = 2) const uint BY_VIEW = 0; // the picture depends on the view
layout(push_constant) uniform P { uint view, count; };
layout(binding = 0, std430) buffer Hits { uint hits[]; };
layout(location = 0) flat out uvec3 color;
layout(location = 1) out vec2 smooth_;
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
void main()
{
   const uint v = BY_VIEW == 0 ? 0 : MULTI != 0 ? gl_ViewIndex : view;
   const uint r = hash(gl_VertexIndex + 1000 * gl_InstanceIndex + 100000 * v);
   const vec2 at = vec2(r & 0xffff, r >> 16) / 65535.0 * 2.2 - 1.1;
   const vec2 of = vec2(hash(r) & 0xffff, hash(r) >> 16) / 65535.0;
   gl_Position = vec4(mix(at, of, 0.3), of.x, 1.0) * (0.5 + of.y);
   gl_PointSize = 1.0 + float(r % 5);
   color = uvec3(gl_VertexIndex, gl_InstanceIndex, r);
   smooth_ = at;
   if (STORES != 0)
      atomicAdd(hits[v * count + gl_VertexIndex], 1);
}

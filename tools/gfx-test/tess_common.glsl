/* Shared by the shaders of tess_test.c, which computes the same on the CPU */
layout(constant_id = 0) const uint DOMAIN = 0;   /* 0 triangles, 1 quads, 2 isolines */
layout(constant_id = 1) const uint PATCH = 3;    /* control points */
layout(constant_id = 2) const uint HIGH = 0;     /* how many patches of 16 have levels up to 64 */
layout(push_constant) uniform P { uint cells, cell_px, stride, first; };
uint hash(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
uint corner(uint id, uint i) { return hash(id * 40u + i + 77u); }

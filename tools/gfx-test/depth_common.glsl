/* Shared by the shaders of depth_test.c */
layout(push_constant) uniform P { uint draw, w, samples, seed; float z; };
layout(binding = 0) buffer C { uint runs[]; };
layout(binding = 1) readonly buffer Z { float z0[]; };
layout(binding = 2) readonly buffer F { float zs[]; };

uint hash(uint x)
{
   x ^= x >> 16; x *= 0x7feb352du;
   x ^= x >> 15; x *= 0x846ca68bu;
   return x ^ (x >> 16);
}
uint pixel() { return uint(gl_FragCoord.y) * w + uint(gl_FragCoord.x); }
uint rnd(uint what) { return hash(pixel() * 8u + what + hash(seed)); }
void count() { atomicAdd(runs[draw * 8192u + pixel()], 1u); }
/* For alpha to coverage: all samples or none */
float alpha() { return float(rnd(4u) & 1u); }

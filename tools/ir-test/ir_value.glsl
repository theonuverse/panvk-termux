/* What number h is in render target rt: ir_test.c has the same in value(). */
struct Fmt { uvec4 mask; vec4 scale; vec4 bias; };
layout(set = 0, binding = 0) uniform Formats { Fmt f[8]; };

#if defined(KIND_U)
#define T uvec4
#elif defined(KIND_I)
#define T ivec4
#else
#define T vec4
#endif

T value(uint h, uint rt)
{
   const uvec4 c = (uvec4(h * (2 * rt + 1) + rt) >> uvec4(0, 8, 16, 24)) & f[rt].mask;
#if defined(KIND_U)
   return c;
#elif defined(KIND_I)
   return ivec4(c) + ivec4(f[rt].bias);
#else
   return vec4(c) * f[rt].scale + f[rt].bias;
#endif
}

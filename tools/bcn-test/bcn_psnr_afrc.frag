#version 450
/* bcn_psnr.c "afrc": every texel of the source (the exact BC decode, RGBA8)
 * written to the render target, so an AFRC target holds the AFRC encoding
 * of exactly that image. Sources smaller than the target repeat (timing);
 * the texels just past the edge that AFRC's 4x4 clumps hold (the render
 * area is aligned to them) repeat the edge, as a BC block's own texels
 * would in the driver's decode.
 */
#extension GL_EXT_samplerless_texture_functions : require
layout(set = 0, binding = 0) uniform texture2D u_src;
layout(location = 0) out vec4 o;
void
main()
{
   ivec2 sz = textureSize(u_src, 0), c = ivec2(gl_FragCoord.xy);
   for (int i = 0; i < 2; i++)
      c[i] = c[i] >= sz[i] && c[i] < sz[i] + 4 ? sz[i] - 1 : c[i] % sz[i];
   o = texelFetch(u_src, c, 0);
}

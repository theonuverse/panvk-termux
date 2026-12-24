/* The last stage before the rasterizer calls place(). With WRITE it sends the primitive to
 * its viewport and layer. Without, it keeps only the primitives of the viewport and the layer
 * in the push constants, and the test draws once for each of them. */
layout(push_constant) uniform P { uint only_vp, only_layer; };
void place(uint where)
{
#ifdef WRITE
   gl_ViewportIndex = int(where & 15);
   gl_Layer = int(where >> 4);
#else
   if (where != (only_vp | only_layer << 4))
      gl_Position = vec4(2, 2, 2, 1);
#endif
}

#version 450
/* N vertices in: captures their ids and the primitive id. With DYN, primitive
 * p emits p % 4 points, so the counts are only known at run time. */
layout(IN_PRIM) in;
layout(points, max_vertices = 4) out;
layout(location = 0) in flat uint i_id[];
layout(location = 0, xfb_buffer = 0, xfb_offset = 0, xfb_stride = 32) out uint o_prim;
layout(location = 1, xfb_buffer = 0, xfb_offset = 4) out uint o_copy;
layout(location = 2, xfb_buffer = 0, xfb_offset = 8) out uvec3 o_a;
layout(location = 3, xfb_buffer = 0, xfb_offset = 20) out uvec3 o_b;
void main()
{
#ifdef DYN
   int n = gl_PrimitiveIDIn % 4;
#else
   const int n = 1;
#endif
   uint id[6] = uint[6](~0u, ~0u, ~0u, ~0u, ~0u, ~0u);
   for (int i = 0; i < i_id.length(); i++)
      id[i] = i_id[i];
   for (int c = 0; c < n; c++) {
      o_prim = uint(gl_PrimitiveIDIn);
      o_copy = uint(c);
      o_a = uvec3(id[0], id[1], id[2]);
      o_b = uvec3(id[3], id[4], id[5]);
      gl_Position = vec4(0.0, 0.0, 0.0, 1.0);
      gl_PointSize = 1.0;
      EmitVertex();
      EndPrimitive();
   }
}

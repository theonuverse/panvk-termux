#version 460
/* Vertex and instance in one number, or an unmistakable one where an attribute
 * is not the value of this vertex or instance (see main() of gs_check.c). */
layout(location = 1) in uint a_instance;
layout(location = 2) in uint a_vertex;
layout(location = 4) in uint a_third; /* divisor 3 */
layout(location = 0) out flat uint o_id;
void main()
{
   const uint third = uint(gl_BaseInstance + (gl_InstanceIndex - gl_BaseInstance) / 3);
   o_id = uint(gl_VertexIndex) | uint(gl_InstanceIndex) << 17;
   if (a_vertex != uint(gl_VertexIndex) * 7u + 1u)
      o_id = 0xbad00001u;
   if (a_instance != uint(gl_InstanceIndex) * 11u + 2u)
      o_id = 0xbad00002u;
   if (a_third != third * 13u + 3u)
      o_id = 0xbad00003u;
   gl_Position = vec4(0.0, 0.0, 0.0, 1.0);
}

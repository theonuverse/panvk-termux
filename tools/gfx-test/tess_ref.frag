#version 460
#extension GL_GOOGLE_include_directive : require
#include "tess_common.glsl"
layout(location = 0) in flat uvec4 capture;
layout(location = 1) in vec2 uv;
layout(location = 0) out vec4 o;
/* Added up for each pixel: triangles, wrong ones, and front minus back faces */
void main()
{
   const uvec2 cell = uvec2(gl_FragCoord.xy) / cell_px;
   const vec2 want = fract(gl_FragCoord.xy / float(cell_px));
   const bool ok = capture.z == cell.y * cells + cell.x && capture.w == 0 && all(lessThan(abs(uv - want), vec2(.03)));
   o = vec4(1, ok ? 0 : 1, gl_FrontFacing ? 1 : -1, 0);
}

// Shaders of dxfeat11: a tessellated square, and a vertex shader that counts its runs.
struct P { float4 pos : SV_Position; };
struct C { float2 pos : CORNER; };

static const float2 corners[4] = { float2(-0.75, -0.75), float2(-0.75, 0.75), float2(0.75, -0.75), float2(0.75, 0.75) };

C corner_vs(uint id : SV_VertexID) { C o; o.pos = corners[id & 3]; return o; }

P plain_vs(uint id : SV_VertexID)
{
   static const uint strip[6] = { 0, 1, 2, 2, 1, 3 };
   P o; o.pos = float4(corners[strip[id % 6]], 0, 1); return o;
}

cbuffer Factors : register(b0) { float edge; float inside; };
struct F { float e[4] : SV_TessFactor; float i[2] : SV_InsideTessFactor; };

F patch_hs()
{
   F f;
   f.e[0] = edge; f.e[1] = edge; f.e[2] = edge; f.e[3] = edge;
   f.i[0] = inside; f.i[1] = inside;
   return f;
}

[domain("quad")] [partitioning("fractional_odd")] [outputtopology("triangle_cw")]
[outputcontrolpoints(4)] [patchconstantfunc("patch_hs")] [maxtessfactor(64.0)]
C hs(InputPatch<C, 4> p, uint id : SV_OutputControlPointID) { return p[id]; }

[domain("quad")]
P ds(F f, float2 uv : SV_DomainLocation, const OutputPatch<C, 4> p)
{
   P o;
   o.pos = float4(lerp(lerp(p[0].pos, p[1].pos, uv.y), lerp(p[2].pos, p[3].pos, uv.y), uv.x), 0, 1);
   return o;
}

RWBuffer<uint> runs : register(u1);

P count_vs(uint id : SV_VertexID)
{
   InterlockedAdd(runs[id], 1);
   P o; o.pos = float4(corners[id & 3], 0, 1); return o;
}

float4 one_ps() : SV_Target { return float4(1.0 / 255, 0, 0, 0); }

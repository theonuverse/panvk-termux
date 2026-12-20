// The cube's shaders for D3D10 and D3D11 (compiled to DXBC by build.sh).
// dxcube12 compiles the same text at run time (cube_hlsl in cube.h).
cbuffer C : register(b0) { row_major float4x4 mvp; };
struct VI { float3 pos : POSITION; float4 col : COLOR; };
struct VO { float4 pos : SV_Position; float4 col : COLOR; };
VO vs(VI i) { VO o; o.pos = mul(float4(i.pos, 1.0), mvp); o.col = i.col; return o; }
float4 ps(VO i) : SV_Target { return i.col; }

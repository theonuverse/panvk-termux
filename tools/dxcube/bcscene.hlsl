// The shaders of dxbc11 (compiled to DXBC by build.sh).
// Every draw is a quad over the whole target that shows an endless tilted plane:
// 1/w is linear on the screen, so near texels are large and far ones very
// slanted, which is what trilinear and anisotropic filtering cost most at.
cbuffer C : register(b0) {
   float4 tilt;   // 1/w = tilt.x + tilt.y x + tilt.z y; tilt.w: opacity
   float4 place;  // uv = pos.xy * place.xy + place.zw
};
struct VO { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

VO vs(uint id : SV_VertexID)
{
   VO o;
   float2 p = float2(id & 1u ? 1.0 : -1.0, id & 2u ? 1.0 : -1.0);
   float w = 1.0 / (tilt.x + tilt.y * p.x + tilt.z * p.y);
   o.pos = float4(p * w, 0.5 * w, w);
   o.uv = p * w * place.xy + place.zw;
   return o;
}

Texture2D<float4> t0 : register(t0);
Texture2D<float4> t1 : register(t1);
Texture2D<float4> t2 : register(t2);
Texture2D<float4> t3 : register(t3);
SamplerState aniso : register(s0);
SamplerState trilinear : register(s1);

float4 ps(VO i) : SV_Target
{
   float4 a = t0.Sample(aniso, i.uv), b = t1.Sample(aniso, i.uv * 1.7);
   float4 c = t2.Sample(trilinear, i.uv * 2.3), d = t3.Sample(trilinear, i.uv * 0.6);
   float3 light = saturate(0.4 + b.xyz * 0.6 + c.x * 0.3);
   return float4(a.xyz * light + d.xyz * 0.15 + a.w * 0.01, tilt.w);
}

// one texel per pixel, as it is
float4 show(VO i) : SV_Target
{
   uint w, h, n;
   t0.GetDimensions(0, w, h, n);
   return t0.Load(int3(uint2(i.pos.xy) % uint2(w, h), 0));
}

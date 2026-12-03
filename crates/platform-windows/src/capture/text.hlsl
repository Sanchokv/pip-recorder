Texture2D<float4> signature : register(t0);
cbuffer Placement : register(b0) { float2 origin; float2 padding; };
float4 pixel(float4 position : SV_Position) : SV_Target {
    // Texture stores premultiplied RGBA; blend uses ONE / INV_SRC_ALPHA.
    return signature.Load(int3(position.xy - origin, 0));
}

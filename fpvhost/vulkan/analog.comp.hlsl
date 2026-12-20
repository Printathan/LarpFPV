// PengVIn supplies a scene-linear image before the external upscaler. The
// three passes themselves are shared with the Windows presentation receiver.
#define LARPFPV_COMPUTE
#include "../analog.hlsl"

cbuffer Surface : register(b2) {
    uint2 extent;
    uint white;
};
RWStructuredBuffer<uint> scene : register(u3);
RWStructuredBuffer<uint2> sensorSD : register(u4);
RWStructuredBuffer<uint2> receiverSD : register(u5);

// The frame ABI omits VkFormat. A white clear in the image's own format
// after saving its pixels gives these exact little-endian first words.
static const uint RGBA16F = 0x3c003c00;
static const uint R11G11B10 = 0x781e03c0;
static const uint RGB9E5 = 0x84020100;

float3 unpackScene(uint i) {
    if (white == RGBA16F) {
        uint rg = scene[i*2];
        return f16tof32(uint3(rg,rg >> 16,scene[i*2+1]) & 65535u);
    }
    uint p = scene[i];
    if (white == R11G11B10)
        return f16tof32(uint3((p & 2047u) << 4,((p >> 11) & 2047u) << 4,(p >> 22) << 5));
    return float3(uint3(p,p >> 9,p >> 18) & 511u) * exp2(float(p >> 27)-24.);
}

void packScene(uint i, float3 rgb) {
    if (white == RGBA16F) {
        uint3 h = f32tof16(rgb);
        scene[i*2] = h.r | (h.g << 16);
        // Retain the engine's alpha, including any transparency information.
        scene[i*2+1] = (scene[i*2+1] & 0xffff0000u) | h.b;
    } else if (white == R11G11B10) {
        uint3 h = f32tof16(rgb) + uint3(8,8,16);
        scene[i] = (h.r >> 4) | ((h.g >> 4) << 11) | ((h.b >> 5) << 22);
    } else if (white == RGB9E5) {
        float peak = max(max(rgb.x,rgb.y),rgb.z);
        uint e = uint(max(0,int(asuint(peak) >> 23)-111));
        float scale = exp2(24.-float(e));
        if (peak*scale >= 511.5) { ++e; scale *= .5; }
        uint3 m = uint3(rgb*scale+.5);
        scene[i] = m.r | (m.g << 9) | (m.b << 18) | (e << 27);
    }
}

// The filter expects display values. Use a reversible square-root curve
// with a soft shoulder for HDR highlights and limit noise overshoot.
float3 toCode(float3 rgb) {
    rgb = max(rgb,0.);
    return rgb <= 1. ? .8*sqrt(rgb) : 1.-.2/max(1.,2.*rgb-1.);
}
float3 toLinear(float3 code) {
    return code <= .8 ? code*code/.64 : .5+.1/max(1./315.,1.-code);
}

float3 sampleAt(uint i) {
#if PASS == 0
    return toCode(unpackScene(i));
#elif PASS == 1
    uint2 p = sensorSD[i];
#else
    uint2 p = receiverSD[i];
#endif
#if PASS != 0
    return f16tof32(uint3(p.x,p.x >> 16,p.y) & 65535u);
#endif
}

float3 fetch(float2 uv) {
#if PASS == 0
    uint2 size = extent;
#else
    uint2 size = uint2(720,fieldHeight);
#endif
    float2 at = clamp(uv*float2(size)-.5,0.,float2(size-1u));
    uint2 a = uint2(at), b = min(a+1u,size-1u);
    float2 w = frac(at);
    return lerp(lerp(sampleAt(a.y*size.x+a.x),sampleAt(a.y*size.x+b.x),w.x),
                lerp(sampleAt(b.y*size.x+a.x),sampleAt(b.y*size.x+b.x),w.x),w.y);
}

[numthreads(8,8,1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (white != RGBA16F && white != R11G11B10 && white != RGB9E5) return;
#if PASS == 2
    uint2 size = extent;
#else
    uint2 size = uint2(720,fieldHeight);
#endif
    if (any(id.xy >= size)) return;
    Vertex v;
    v.position = float4(float2(id.xy)+.5,0,1);
    v.uv = v.position.xy / float2(size);
    uint i = id.y*size.x+id.x;
#if PASS == 0
    uint3 h = f32tof16(sensor(v).rgb);
    sensorSD[i] = uint2(h.x | (h.y << 16),h.z);
#elif PASS == 1
    uint3 h = f32tof16(receiver(v).rgb);
    receiverSD[i] = uint2(h.x | (h.y << 16),h.z);
#else
    packScene(i,toLinear(display(v).rgb));
#endif
}

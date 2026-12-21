// LarpFPV analog receiver. Work on display codes, after the title's HDR
// mapping. No SDR conversion, no PQ-to-linear clipping or extra tonemap.
#ifdef LARPFPV_COMPUTE
float3 fetch(float2 uv);
#else
Texture2D<float4> picture : register(t0);
SamplerState bilinear : register(s0);
float3 fetch(float2 uv) { return picture.SampleLevel(bilinear,uv,0).rgb; }
#endif
cbuffer Receiver : register(b0) {
    float activeWidth, fieldHeight, lumaCycles, chromaCycles;
    float sharp, fieldNo, mixAmount, pq;
};
cbuffer Signal : register(b1) {
    uint count;
    float roll, boost, sweep;
    float2 tint;
    float loss, reserved;
    uint4 packedRows[160];
};
struct Vertex { float4 position : SV_Position; float2 uv : TEXCOORD0; };
Vertex vertex(uint i : SV_VertexID) {
    Vertex v;
    v.uv = float2((i << 1) & 2, i & 2);
    v.position = float4(v.uv * float2(2,-2) + float2(-1,1),0,1);
    return v;
}
float noise(float2 p) {
    float3 q = frac(float3(p.xyx) * float3(.1031,.1030,.0973));
    q += dot(q,q.yzx+33.33);
    return frac((q.x+q.y)*q.z)-.5;
}
// Give each field its own seed. Translating a fixed noise texture makes
// individual specks track across the screen between successive fields.
float rfNoise(uint x, uint y, uint field) {
    uint h=(x+1024u*y) ^ (field*0x9e3779b9u);
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return float(h >> 8)*(1./16777216.)-.5;
}
// Integrate over each receiver sample. Do the expensive taps at SD size.
// The narrow 4:3 picture is already pillarboxed by the movie.
float4 sensor(Vertex v) : SV_Target {
    float2 span = float2(activeWidth/720,1/fieldHeight);
    float2 uv = float2(.5+(v.uv.x-.5)*activeWidth,v.uv.y);
    float lineNoise = noise(float2(floor(v.position.y/2),fieldNo));
    uv.x += lineNoise*.46*span.x;
    float3 rgb = 0;
    [unroll] for (int y=-1; y<=1; y++)
        [unroll] for (int x=-1; x<=1; x++)
            rgb += fetch(uv + float2(x,y)*span*.333333);
    rgb /= 9;
    float l = dot(rgb,float3(.299,.587,.114));
    return float4(l,rgb.r-l,rgb.b-l,1);
}
// Separate brightness and color bandwidths. The color trail is delayed
// about one receiver sample relative to the intensity edge.
float4 receiver(Vertex v) : SV_Target {
    float2 uv = v.uv;
    float grain=0, clicks=0, gain=1, strength=1, bias=0, angle=0;
    if (count>0 || loss>0) {
        uint total=count ? count : (fieldHeight>500 ? 313 : 263);
        float drift=roll;
        if(loss>.82 && roll==0) drift=frac(fieldNo*.031)*smoothstep(.82,.97,loss);
        // Undo the field roll including the vertical blanking interval.
        uint index=(uint(floor(v.position.y*.5))+total-uint(round(saturate(drift)*total)))%total;
        uint4 pair=packedRows[index/2];
        uint2 data=(index&1) ? pair.zw : pair.xy;
        if (!count) data=uint2(0xffff0000u,0x80800080u);
        grain=max(0.,(data.x&255)*(.5/255.)-.014);
        clicks=((data.x>>8)&255)/255.;
        clicks*=clicks*clicks;
        gain=((data.x>>16)&255)/255.;
        strength=(data.x>>24)/255.;
        float shift=(((data.y&255)<<8)|((data.y>>8)&255))*(.5/65535.)-.25;
        bias=(float((data.y>>16)&255)-128.)/255.;
        angle=6.283185*((float(data.y>>24)-128.)/255.+sweep*(uv.x-.5));
        if(loss>0) {
            // A burst lasts several fields. Adjacent rows tear together,
            // with a ragged edge and finer timing jitter on individual lines.
            float tick=floor(fieldNo/5.);
            float center=.5+noise(float2(tick,7))+.008*fmod(fieldNo,5.);
            float jitter=noise(float2(index,fieldNo));
            float band=saturate(1.-abs(v.uv.y-center)/(.012+.105*loss)+.24*jitter);
            float burst=band*step(.5+noise(float2(tick,23)),.16+.78*loss);
            float fade=saturate(loss*(.94+.22*noise(float2(tick,11)))+burst*sqrt(loss));
            float tear=smoothstep(.18,.94,fade);
            shift+=jitter*(.003*loss+.021*tear)+noise(float2(tick,19))*.19*burst*loss;
            bias+=jitter*.14*fade;
            grain=max(grain,.15*fade+.12*tear);
            gain*=1.-smoothstep(.32,.81,fade);
            angle+=tear*(jitter+burst*2.);
            strength*=1.-smoothstep(.37,1.,max(fade,loss*loss));
        }
        uv.x-=abs(shift)<.00001 ? 0 : shift;
        uv.y+=(float(index)-floor(v.position.y*.5))*2./fieldHeight;
        if (uv.y>=1 || uv.x<0 || uv.x>1) {
            float blank=rfNoise(uint(v.position.x),uint(v.position.y),uint(fieldNo))+.5;
            return float4((blank*(pq>.5?.5:1.)*(1-strength)).xxx,1);
        }
    }
    float2 dx = float2(1./720,0);
    float3 c = fetch(uv);
    float r = clamp(210./lumaCycles,.65,2.0);
    float avg = .5*(fetch(uv-dx*r).x + fetch(uv+dx*r).x);
    float farAvg = .5*(fetch(uv-2.25*dx*r).x + fetch(uv+2.25*dx*r).x);
    float l = lerp(c.x,avg,.44) + .21*sharp*(avg-farAvg);
    float2 uvC = uv-dx*1.15;
    float2 stepC = dx*clamp(95./chromaCycles,1.0,3.5);
    float2 crcb = .22*fetch(uvC).yz;
    [unroll] for(int k=1;k<=3;k++) {
        float w = (k==1 ? .19 : (k==2 ? .13 : .07));
        crcb += w*(fetch(uvC+k*stepC).yz+fetch(uvC-k*stepC).yz);
    }
    float2 pixel = floor(v.position.xy);
    float n = noise(pixel+float2(fieldNo,13*fieldNo));
    float row = noise(float2(pixel.y,fieldNo));
    float crawl = sin(1.57*pixel.x+3.141593*(pixel.y+fieldNo));
    l += (pq>.5 ? .50 : 1.)*(.032*n+.012*row);
    crcb = 1.12*crcb + float2(1,-.66)*(.09*crawl*(c.x-avg));
    if(count>0 || loss>0) {
        float white=pq>.5 ? .54 : 1.;
        float s,cosa;
        sincos(angle,s,cosa);
        crcb=gain*((1+boost)*float2(cosa*crcb.x-s*crcb.y,s*crcb.x+cosa*crcb.y)
                   +l*float2(.956*tint.x+.621*tint.y,-1.106*tint.x+1.703*tint.y));
        // Slightly band-limit the interference along each scanline. Vary
        // its envelope over short runs and use click density as extra energy.
        uint x=uint(pixel.x)+2u, y=uint(pixel.y), f=uint(fieldNo);
        float a=rfNoise(x,y,f), b=rfNoise(x-1u,y,f), d=rfNoise(x-2u,y,f);
        float patch=rfNoise(x/11u,y,f+8192u);
        float filtered=.79*a+.44*b+.14*d;
        float energy=(grain+.18*sqrt(clicks))*(1.+.88*patch+.36*row);
        l+=white*(bias+energy*(2.65*filtered+.32*row));
        float snow=white*saturate(.5+1.65*a+.25*row);
        l=lerp(snow,l,strength);
        crcb*=strength;
    }
    float3 rgb = l + float3(crcb.x,-.50937*crcb.x-.19421*crcb.y,crcb.y);
    return float4(saturate(rgb),1);
}
// Reconstruct at output size. A 4:3 signal stays inside its existing bars.
float4 display(Vertex v) : SV_Target {
    float2 uv = float2((v.uv.x-.5)/activeWidth+.5,v.uv.y);
    if (uv.x<0 || uv.x>1) return float4(0,0,0,1);
    return float4(fetch(uv),1);
}

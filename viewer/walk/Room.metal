#include <metal_stdlib>
#ifdef ROOM_TRACE
#include <metal_raytracing>
#endif
constexpr metal::sampler linearRepeat(metal::filter::linear,metal::address::repeat);
using namespace metal;
struct Vertex { packed_float3 p; uchar4 color; half4 n,t; float2 uv; };
struct Camera { float4x4 vp, inv, prev; float4 eye, size, lens, storm, sensor; };
struct Light { float4x4 vp; float4 pos, power, source, axis; };
struct Material { float4 base, emissive, factors, extra; float thickness; uint oakFloor, cutPile, window; };
struct Raster { float4 p [[position]]; float3 world,n; float4 t; float2 uv; half3 color; float pressure; };
struct Pixel { half4 hdr [[color(0)]]; half4 normal [[color(1)]]; };

vertex float4 castShadow(device const Vertex *v [[buffer(0)]],constant float4x4 &vp [[buffer(1)]],uint i [[vertex_id]]) {
    return vp*float4(float3(v[i].p),1);
}
vertex Raster transform(device const Vertex *v [[buffer(0)]], constant Camera &cam [[buffer(1)]],
                        constant float4x4 &pose [[buffer(2)]],uint i [[vertex_id]]) {
    Vertex a=v[i];
    float3 pos=(pose*float4(float3(a.p),1)).xyz;
    float3x3 r=float3x3(pose[0].xyz,pose[1].xyz,pose[2].xyz);
    return {cam.vp*float4(pos,1),pos,r*float3(a.n.xyz),float4(r*float3(a.t.xyz),a.t.w),a.uv,half3(a.color.rgb)/255.h,-1.f};
}
// The same spring patch is sampled by the backing and the strand roots.
// Its border is pinned, so deformation fades to the resting drape seamlessly.
struct Cloth {
    float4 center, right, up, normal;
    float4 grid[225];
};
float4 displacement(constant Cloth &c, float2 uv) {
    float2 q=clamp(uv,0.f,13.999f);
    int i=int(q.x)+15*int(q.y);
    float2 s=fract(q);
    return mix(mix(c.grid[i],c.grid[i+1],s.x),mix(c.grid[i+15],c.grid[i+16],s.x),s.y);
}
float deform(constant Cloth &c,thread float3 &pos,thread float3 &n) {
    float pressure=0;
    float3 delta=pos-c.center.xyz;
    if(c.center.w>0 && dot(delta,delta)<.16) {
        float3 u=c.right.xyz,w=c.up.xyz;
        float2 uv=float2(dot(delta,u),dot(delta,w))*c.center.w+7;
        float weight=1-smoothstep(.04,.155,abs(dot(delta,c.normal.xyz)));
        // The notebook pins the cloth under its feet.
        weight*=smoothstep(.17,.25,length(pos.xz-float2(1.87,.252)));
        float4 d=displacement(c,uv)*weight;
        pos+=d.xyz;
        pressure=d.w;
        float3 du=displacement(c,uv+float2(.6,0)).xyz-displacement(c,uv-float2(.6,0)).xyz;
        float3 dw=displacement(c,uv+float2(0,.6)).xyz-displacement(c,uv-float2(0,.6)).xyz;
        n=normalize(n-(u*dot(du,n)+w*dot(dw,n))*(weight*c.center.w/1.2));
    }
    return pressure;
}
vertex Raster loftPile(device const Vertex *v [[buffer(0)]],constant Camera &cam [[buffer(1)]],
                       constant Cloth &c [[buffer(3)]],uint i [[vertex_id]]) {
    Vertex a=v[i];
    float3 pos=float3(a.p), n=float3(a.n.xyz);
    float pressure=deform(c,pos,n);
    return {cam.vp*float4(pos,1),pos,n,float4(a.t),a.uv,half3(a.color.rgb)/255.h,pressure};
}

// Scatter a progressive, repeatable sequence on each *rest* triangle. Changing
// the density adds to the sequence without moving the existing roots.
struct Strand { float4 root; half4 normal, bend, radiance; };
struct Draw { uint vertices; atomic_uint count; uint first, start; };
kernel void resetPile(device Draw &args [[buffer(0)]]) {
    args.vertices=5; args.first=0; args.start=0;
    atomic_store_explicit(&args.count,0u,memory_order_relaxed);
}
uint scramble(uint x) {
    x^=x>>16; x*=0x7feb352du; x^=x>>15; x*=0x846ca68bu;
    return x^(x>>16);
}
float2 randomPair(uint x) { return float2(x&65535,x>>16)/65536.f; }
kernel void plant(device const Vertex *v [[buffer(0)]],device const uint *idx [[buffer(1)]],
                  constant Camera &cam [[buffer(2)]],constant Cloth &c [[buffer(3)]],
                  device Draw &args [[buffer(4)]],device Strand *out [[buffer(5)]],
                  constant uint2 &limits [[buffer(6)]],
                  texture2d<half> light [[texture(0)]],depth2d<float> depth [[texture(1)]],
                  texture2d<half> groom [[texture(2)]],uint id [[thread_position_in_grid]]) {
    uint tri=id/4, i=tri*3;
    device const ushort *shorts=reinterpret_cast<device const ushort *>(idx);
    uint3 ids=limits.x ? uint3(shorts[i],shorts[i+1],shorts[i+2]) : uint3(idx[i],idx[i+1],idx[i+2]);
    Vertex a=v[ids.x],b=v[ids.y],d=v[ids.z];
    float3 p=a.p,q=b.p,r=d.p;
    float3 n=float3(a.n.xyz),m=float3(b.n.xyz),l=float3(d.n.xyz);
    float3 area=cross(q-p,r-p);
    float A=length(area);
    if(A<1e-10) return;
    float3 pressure;
    pressure.x=deform(c,p,n); pressure.y=deform(c,q,m); pressure.z=deform(c,r,l);
    float3 mid=(p+q+r)/3,view=cam.eye.xyz-mid;
    float dist=length(view), facing=dot(cross(q-p,r-p),view)/max(1e-10,A*dist);
    float fade=1-smoothstep(.57,1.32,dist/cam.lens.w);
    if(facing<-.12 || fade<=0) return;
    float4 clip=cam.vp*float4(mid,1);
    float extent=(max(length(p-q),length(p-r))+.007)*(1+cam.lens.z);
    if(any(abs(clip.xy)>clip.w+extent)) return;

    // Limit both projected work and physical root density. The visible side
    // of a crest still needs strands when its projected area tends to zero.
    float pixels=cam.lens.z/(2*cam.size.y*max(.04,clip.w));
    float density=min(32000000.f,min(.34,590000.f*cam.size.x*cam.size.y)*pixels*pixels);
    uint seed=scramble(tri);
    uint count=uint(min(3072.f,.5*A*density*max(.16,facing)*fade+randomPair(seed).x));
    constexpr sampler pointClamp(filter::nearest,address::clamp_to_edge);
    constexpr sampler lit(filter::linear,address::clamp_to_edge);
    constexpr sampler brush(filter::linear,address::repeat,mip_filter::linear);
    for(uint k=id%4;k<count;k+=4) {
        float2 s=fract(randomPair(seed)+float(k)*float2(.754877666,.569840296));
        if(s.x+s.y>1) s=1-s;
        float3 w=float3(1-s.x-s.y,s);
        float3 pos=w.x*p+w.y*q+w.z*r;
        float4 screen=cam.vp*float4(pos,1);
        if(screen.w<=.016 || any(abs(screen.xy)>screen.w)) continue;
        float2 uv=screen.xy/screen.w*float2(.5,-.5)+.5;
        float z=depth.sample(pointClamp,uv,level(0));
        if(screen.z/screen.w-z>.00010/(screen.w*screen.w)) continue;
        uint slot=atomic_fetch_add_explicit(&args.count,1u,memory_order_relaxed);
        if(slot>=limits.y) {
            atomic_fetch_min_explicit(&args.count,limits.y,memory_order_relaxed);
            return;
        }
        float3 N=normalize(w.x*n+w.y*m+w.z*l);
        float press=dot(pressure,w);
        float2 rnd=randomPair(scramble(seed+13*k+51));
        float2 jitter=randomPair(scramble(seed+97*k+11))-.5;
        // A common comb direction, with millimetre-scale variation per lock
        // and a little flyaway curl. Sample in rest space to follow the pull.
        float3 rest=w.x*float3(a.p)+w.y*float3(b.p)+w.z*float3(d.p);
        float2 tile=(rest.xz+rest.y*float2(.27,-.94))/.144;
        float2 flow=float2(groom.sample(brush,tile,level(3.2)).rg)*2-1;
        float3 axis=normalize(cross(N,abs(N.x)<.94?float3(1,0,0):float3(0,0,1)));
        float2 slope=float2(.46,.13)+flow*1.18+jitter*.31;
        float3 bend=axis*slope.x+cross(axis,N)*slope.y;
        float3 brushDir=c.right.xyz*c.right.w+c.up.xyz*c.up.w;
        bend+=press*1.7*(brushDir-N*dot(brushDir,N));
        float len=(.0028+.0016*rnd.x+.0007*flow.x)*fade;
        float width=clamp(.65/pixels,.000035,.0004);
        float3 color=float3(light.sample(lit,uv,level(0)).rgb);
        float sheen=1+.28*(rnd.y-.5)+.21*dot(bend,normalize(view))+.18*flow.y;
        out[slot]={float4(pos,width),half4(half3(N),half(len*(1-.82*press))),
            half4(half3(bend*len),half(press)),half4(half3(color*sheen),half(fade))};
    }
}
// Low, dense cut wool. Every cell has its own progressive sequence, so
// zooming reveals additional tips without sliding the existing tufts.
kernel void tuftRug(constant float4 &low [[buffer(0)]],constant float4 &high [[buffer(1)]],
                    constant Camera &cam [[buffer(2)]],device Draw &args [[buffer(4)]],
                    device Strand *out [[buffer(5)]],constant uint2 &limits [[buffer(6)]],
                    texture2d<half> light [[texture(0)]],depth2d<float> depth [[texture(1)]],
                    texture2d<half> groom [[texture(2)]],uint id [[thread_position_in_grid]]) {
    uint cell=id/8, seed=scramble(cell+9127);
    float2 tile=float2(cell%192,cell/192);
    float2 size=(high.xz-low.xz)/float2(192,136);
    float2 corner=low.xz+tile*size, center=corner+.5*size;
    float3 mid=float3(center.x,high.y,center.y);
    float3 view=cam.eye.xyz-mid;
    float fade=1-smoothstep(.57,1.32,length(view)/cam.lens.w);
    float4 clip=cam.vp*float4(mid,1);
    if(view.y<=0 || fade<=0 || clip.w<.006 || any(abs(clip.xy)>clip.w+.014*(1+cam.lens.z))) return;
    float pixels=cam.lens.z/(2*cam.size.y*max(.016,clip.w));
    float budget=min(.52,625000.f*cam.size.x*cam.size.y);
    float density=min(26500000.f,budget*pixels*pixels*max(.08,view.y/clip.w));
    uint count=uint(size.x*size.y*density*fade+randomPair(seed).y);
    constexpr sampler pixel(filter::nearest,address::clamp_to_edge);
    constexpr sampler lit(filter::linear,address::clamp_to_edge);
    for(uint k=id%8;k<count;k+=8) {
        float2 xz=corner+size*fract(randomPair(seed)+float(k)*float2(.754877666,.569840296));
        float2 margin=min(xz-low.xz,high.xz-xz);
        float edge=min(margin.x,margin.y);
        if(length(max(.009-margin,0.f))>.009) continue;
        float3 pos=float3(xz.x,high.y,xz.y), normal=float3(0,1,0);
        if(edge<.003) {
            // Continue over the 3 mm top radius, down the overcast edge.
            float2 outward=sign(xz-center)*step(margin,margin.yx);
            float angle=1.570796*min(1.f,(.003-edge)/.002);
            normal=float3(outward.x*sin(angle),cos(angle),outward.y*sin(angle));
            pos.xz+=outward*(edge-.003+.003*sin(angle));
            pos.y-=.003*(1-normal.y)+max(0.f,.001-edge)*4;
        }
        float4 screen=cam.vp*float4(pos,1);
        if(screen.w<=.016 || any(abs(screen.xy)>screen.w)) continue;
        float2 uv=screen.xy/screen.w*float2(.5,-.5)+.5;
        float delta=screen.z/screen.w-depth.sample(pixel,uv,level(0));
        if(abs(delta)*screen.w*screen.w>.000065) continue;
        uint slot=atomic_fetch_add_explicit(&args.count,1u,memory_order_relaxed);
        if(slot>=limits.y) {
            atomic_fetch_min_explicit(&args.count,limits.y,memory_order_relaxed);
            return;
        }
        float2 rnd=randomPair(scramble(seed+13*k+51));
        float2 flow=float2(groom.sample(lit,(xz-low.xz)/(high.xz-low.xz),level(1)).xy)*2-1;
        float2 lay=float2(.23,-.09)+flow*2.7+(randomPair(scramble(seed+97*k+11))-.5)*.81;
        float len=(.00068+.00104*rnd.x+.0016*powr(rnd.x,24.f))*fade;
        len*=.48+.52*smoothstep(.001,.004,edge);
        float width=clamp(.65/pixels,.000035,.00032);
        float3 color=float3(light.sample(lit,uv,level(0)).rgb);
        float sheen=max(.2f,.96+.62*(rnd.y-.5)+.31*dot(lay,normalize(view).xz));
        out[slot]={float4(pos,width),half4(half3(normal),half(len)),
            half4(half(lay.x*len),0,half(lay.y*len),0),half4(half3(color*sheen),half(fade))};
    }
}
struct Hair { float4 p [[position]]; half4 color; half3 normal; };
vertex Hair filament(device const Strand *strands [[buffer(0)]],constant Camera &cam [[buffer(1)]],
                     uint id [[vertex_id]],uint index [[instance_id]]) {
    Strand s=strands[index];
    float t=id==4?1.f:(id>=2?.56f:0.f);
    float3 n=float3(s.normal.xyz), b=float3(s.bend.xyz);
    float3 stem=n*float(s.normal.w);
    float3 pos=s.root.xyz+stem*t+b*t*(.24+.76*t);
    float3 side=normalize(cross(cam.eye.xyz-pos,stem+b));
    if(id!=4)pos+=side*((id%2?1.f:-1.f)*s.root.w*(1-.54*t));
    half4 color=s.radiance;
    color.rgb*=half(.72+.78*t);
    color.a*=.88h;
    return {cam.vp*float4(pos,1),color,s.normal.xyz};
}
fragment Pixel fiberLight(Hair in [[stage_in]]) {
    return {in.color,half4(in.normal*.5h+.5h,.91h)};
}
constexpr sampler surface(filter::linear,mip_filter::linear,address::repeat,max_anisotropy(8));
constexpr sampler linearClamp(filter::linear,address::clamp_to_edge,mip_filter::linear);
// Average a small mip in linear light. This keeps fine text from driving
// isolated bright probes while still letting the actual image tint the room.
kernel void displayPower(device Light &lamp [[buffer(0)]], texture2d<half> panel [[texture(0)]]) {
    uint mip=uint(max(0,int(panel.get_num_mip_levels())-5));
    float3 sum=0;
    for(uint y=0;y<panel.get_height(mip);y++)
        for(uint x=0;x<panel.get_width(mip);x++)
            sum+=float3(panel.read(uint2(x,y),mip).rgb);
    lamp.power.rgb*=sum/float(panel.get_width(mip)*panel.get_height(mip));
}
constexpr sampler pcf(filter::linear,address::clamp_to_edge,compare_func::less_equal);
constexpr sampler nearestClamp(filter::nearest,address::clamp_to_edge);
float3 project(float4 p) { return p.xyz/p.w*float3(.5,-.5,1)+float3(.5,.5,0); }
float3 unproject(float2 uv,float z,constant Camera &cam) {
    float4 p=cam.inv*float4(uv*float2(2,-2)+float2(-1,1),z,1);
    return p.xyz/p.w;
}
// Fade a circular beam before it reaches the square shadow projection.
float beam(float2 uv) { return 1-smoothstep(.74f,1.f,length(uv*2-1)); }
// Projected solid angle of a finite Lambertian emitter. The same integral
// drives camera shading and surface radiance gathered by secondary rays.
float3 incidentLight(constant Light &light, float3 L, float d2) {
    float cosine=saturate(dot(-L,light.axis.xyz));
    float range=1-smoothstep(.62f*light.source.y,light.source.y,d2);
    return light.power.xyz*(range*cosine/(d2+light.pos.w));
}

// GGX with a finite-source width. Use the same lobe at visible surfaces
// and on the first reflected hit, including brushed metals seen in mirrors.
float specularLobe(float rough, float width, float NoH, float NoL, float NoV) {
    float a=max(.018f,rough*rough+width);
    float a2=a*a,denom=1+NoH*NoH*(a2-1);
    float k=.5*a;
    return .25*a2/(denom*denom*(NoL*(1-k)+k)*(NoV*(1-k)+k));
}

// Percentage-closer soft shadows. The perspective depth gap is proportional
// to (1 / blocker distance - 1 / receiver distance). Keep the filter narrow
// at contact and widen it according to the physical size of the source.
float shadow(depth2d_array<float> atlas, int i, float3 p, float3 n, float NoL,
             constant Light &light, depth2d_array<float> leaves, float2 rotation) {
    float4 q=light.vp*float4(p+n*(.0007+.0015*(1-NoL)),1);
    if(q.w<=0) return 0;
    float3 t=project(q);
    float falloff=beam(t.xy);
    if(falloff<=0 || t.z>1 || t.z<0) return 0;
    float texel=1.f/float(atlas.get_width());
    float z=t.z-.000003;
    // Shift every reference depth along the receiver plane. Without this,
    // a wide kernel treats the lit side of a sloping wall as a blocker.
    float2 slope=(light.vp*float4(n,0)).xy*float2(1,-1)*
        (light.source.w/max(.06f,dot(n,light.pos.xyz-p)));
    float leaf=leaves.sample(nearestClamp,t.xy,uint(i));
    float reach=clamp(.65f*light.source.x/q.w,texel*2,.031f);
    float sum=0,count=0;
    float2 u=rotation*reach;
    float2 v=float2(-u.y,u.x);
    float2 offsets[]={float2(0),u,-u,v,-v};
    for(int k=0;k<5;k++) {
        float2 delta=offsets[k];
        float depth=atlas.sample(nearestClamp,t.xy+delta,uint(i));
        float gap=z+dot(slope,delta)-depth;
        if(gap>.000007) {
            sum+=min(gap,.055f*light.source.z/light.source.x);
            count+=1;
        }
    }
    if(count==5 && sum>.045f*5*light.source.z/light.source.x) return 0;
    float radius=clamp(max(sum/max(1.f,count),z-leaf)*light.source.x/light.source.z,
                       texel*.8f,.042f);
    if(radius<=texel && leaf>=z)
        return falloff*atlas.sample_compare(pcf,t.xy,uint(i),z);
    float vis=0;
    float2 d=rotation*radius;
    for(int k=0;k<8;k++) {
        float2 delta=d*sqrt((k+.5f)*.125f);
        float ref=z+dot(slope,delta);
        vis+=atlas.sample_compare(pcf,t.xy+delta,uint(i),ref)*
             leaves.sample_compare(pcf,t.xy+delta,uint(i),ref-.000012);
        d=float2(-.73737*d.x-.67549*d.y,.67549*d.x-.73737*d.y);
    }
    return vis*.125*falloff;
}
float3 probeColor(texture2d_array<half> cube,constant float4x4 *faces,float3 p,float3 r,float rough){
#ifdef LIVING_ROOM
    constexpr int room=0;
#else
    bool bedroom=p.z<2.552 && p.x+p.z<.177;
    int room = p.x < -1.72 ? (bedroom ? 3 : (p.x > -3.685 ? 1 :
        (p.z < 4.52 ? 4 : (p.z < 5.36 || p.x < -4.14 ? 2 : 1)))) : (p.z>3.03 ? 5 : 0);
#endif
    const float3 lo[]={{-1.70,0,-.403},{-3.65,0,1.947},{-6.72,0,4.557},
        {-5.95,0,-.393},{-7.10,0,2.587},{-1.70,0,3.06}};
    const float3 hi[]={{3.12,2.71,2.98},{-1.77,2.71,6.259},{-3.65,2.71,6.117},
        {-1.77,2.71,2.517},{-3.72,2.71,4.487},{1.75,2.71,5.62}};
    const float3 centers[]={{.69,1.36,1.37},{-2.71,1.37,4.46},{-5.43,1.32,5.077},
        {-4.1,1.28,1.067},{-5.81,1.34,3.457},{.02,1.27,4.42}};
    float3 s=select(lo[room],hi[room],r>0);
    float3 planes=(s-p)/(r+1e-7);
    float travel=min(planes.x,min(planes.y,planes.z));
    if(room==0 && r.x+r.z < -.0001)
        travel=min(travel,(-1.423-p.x-p.z)/(r.x+r.z));
    if(room==3 && r.x+r.z > .0001)
        travel=min(travel,(.177-p.x-p.z)/(r.x+r.z));
    float3 end=p+r*max(.001,travel);
    float3 dir=end-centers[room];
    float3 a=abs(dir);
    int i=a.x>max(a.y,a.z)?(dir.x>0?0:1):(a.y>a.z?(dir.y>0?2:3):(dir.z>0?4:5));
    i+=room*6;
    float2 uv=project(faces[i]*float4(end,1)).xy;
    float last=max(0.f,float(cube.get_num_mip_levels())-2.f);
    // Match the footprint of a broad reflection to the GGX slope scale.
    // Linear mip selection alone leaves tiny screen and lamp reflections
    // on satin plastic. Retain the sharp mips for glass and clear coat.
    float footprint=.5*float(cube.get_width())*rough*rough;
    float lod=mix(rough*last,min(last,log2(max(1.f,footprint))),smoothstep(.19f,.42f,rough));
    return float3(cube.sample(linearClamp,uv,uint(i),level(lod)).rgb);
}
#include "Storm.metal"

// The lower pleated shade diffuses part of the flash. A softer component
// approximates the light scattered by the clouds and bounced by the room.
float3 skyFill(float3 p,float3 n,uint window,float intensity) {
    if(intensity<=0 || p.x< -1.72 || p.z<-.41 || p.z>2.99 || p.x+p.z< -1.44) return 0;
    float3 d=float3(3.15,1.97,1.29)-p;
    float factor=(.048+.18*saturate(dot(n,normalize(d))))/(1+.18*dot(d,d));
    if(window==2) factor+=.46*(.55+.45*abs(n.y));
    return electric*intensity*factor*2.85;
}
// One cosine-convolved, first-order spherical harmonic field, in world space.
// The probe grid is rebuilt from the live triangles. Transparent surfaces are
// excluded from diffuse transport. A normal offset reduces thin-wall leakage.
#ifdef LIVING_ROOM
// Approximately 8 cm per cell throughout the isolated interior.
constant float3 roomMin(-1.70,0,-.403);
constant float3 roomSpan(4.82,2.71,3.383);
constant float probeBias=.058;
#else
constant float probeBias=.105;
constant float3 roomMin(-7.14,0,-.47);
constant float3 roomSpan(10.34,2.71,7.88);
#endif
float3 irradiance(float3 p,float3 n,float lod,texture3d<half> l0,texture3d<half> lx,
                  texture3d<half> ly,texture3d<half> lz) {
    float3 uv=(p+n*probeBias-roomMin)/roomSpan;
    return max(0.f,float3(l0.sample(linearClamp,uv,level(lod)).rgb)+
        n.x*float3(lx.sample(linearClamp,uv,level(lod)).rgb)+
        n.y*float3(ly.sample(linearClamp,uv,level(lod)).rgb)+
        n.z*float3(lz.sample(linearClamp,uv,level(lod)).rgb));
}
constant float2 deskMin(-1.03,0);
constant float2 deskSpan(2.06,1.9);
float3 wallLight(float3 p,float3 n,texture2d_array<half> area) {
    if(p.z<-.41 || p.z>-.366 || n.z<.85) return 0;
    float2 uv=(p.xy-deskMin)/deskSpan;
    if(any(uv<0) || any(uv>1)) return 0;
    return float3(area.sample(linearClamp,uv,8,level(0)).rgb);
}
// Visibility from the large receivers to finite emitters. Reuse across views.
// Rows cover the floor, ceiling, desk wall, TV wall, side walls and worktops.
constant float3 origins[] = {
    {-1.7,.010,-.403}, {-1.7,2.707,-.403}, {-1.7,0,-.389}, {-1.7,0,2.967},
    {-1.683,0,-.403}, {3.024,0,-.403}, {-1.7,.747,-.38}, {.615,.783,2.43}
};
constant float3 axesU[] = {
    {4.82,0,0},{4.82,0,0},{4.82,0,0},{4.82,0,0},
    {0,0,3.383},{0,0,3.383},{2.42,0,0},{1.81,0,0}
};
constant float3 axesV[] = {
    {0,0,3.383},{0,0,3.383},{0,2.71,0},{0,2.71,0},
    {0,2.71,0},{0,2.71,0},{0,0,1.88},{0,0,.53}
};
constant float3 facing[] = {
    {0,1,0},{0,-1,0},{0,0,1},{0,0,-1},{1,0,0},{-1,0,0},{0,1,0},{0,1,0}
};
int receiver(float3 p,float3 n,thread float2 &uv) {
    if(p.x+p.z < -1.424 || p.x < -1.701 || p.z < -.41 || p.z > 2.985) return -1;
    int i=-1;
    if(n.y>.9 && p.y<.021) i=0;
    else if(n.y<-.9 && p.y>2.695) i=1;
    else if(n.z>.88 && p.z<-.376) i=2;
    else if(n.z<-.88 && p.z>2.947) i=3;
    else if(n.x>.88 && abs(p.x+1.70)<.025) i=4;
    // The recess, blind and outer wall share a diffuse field. Only the
    // blind itself lies on the high-resolution visibility plane.
    else if(n.x<-.52 && p.x>2.95 && p.x<3.19) i=5;
    else if(n.y>.9 && abs(p.y-.743)<.005 && p.x<.709 && p.z<1.486) i=6;
    else if(n.y>.9 && abs(p.y-.78)<.002 && p.z>2.44 && p.x>.623) i=7;
    if(i<0) return -1;
    float3 d=p-origins[i];
    uv=float2(dot(d,axesU[i])/dot(axesU[i],axesU[i]),dot(d,axesV[i])/dot(axesV[i],axesV[i]));
    return i;
}

#ifdef ROOM_TRACE
// Smooth the noisy probe estimate along the surface, keeping the near-wall
// depth fixed. The much sharper direct light and contact shadows stay separate.
kernel void filterReceivers(texture3d<half> l0 [[texture(0)]], texture3d<half> lx [[texture(1)]],
    texture3d<half> ly [[texture(2)]],texture3d<half> lz [[texture(3)]],
    texture2d_array<half,access::write> result [[texture(4)]],uint3 t [[thread_position_in_grid]]) {
    int i=t.z;
    float2 uv=(float2(t.xy)+.5)/float2(result.get_width(),result.get_height());
    float3 p=origins[i]+uv.x*axesU[i]+uv.y*axesV[i];
    float3 n=facing[i];
    float3 sum=0;
    float total=0;
    float spacing=(i==1 || i==5) ? .16f : (i>=6 ? .05f : .10f);
    float2 stride=spacing/float2(length(axesU[i]),length(axesV[i]));
    for(int y=-4;y<=4;y++) for(int x=-4;x<=4;x++) {
        float2 delta=float2(x,y)*stride;
        float2 edge=min(uv+delta,1-(uv+delta))/stride;
        float3 q=p+axesU[i]*delta.x+axesV[i]*delta.y;
        float cover=saturate(.5f+min(min(edge.x,edge.y),(q.x+q.z+1.423f)/spacing));
        if(cover<=0) continue;
        float w=cover*exp(-.20f*float(x*x+y*y));
        sum+=w*irradiance(q,n,1,l0,lx,ly,lz);
        total+=w;
    }
    result.write(half4(half3(sum/max(total,1e-5f)),1),t.xy,i);
}
using namespace raytracing;
struct HitSurface {
    device const Vertex *vertices;
    device const uint *indices;
    texture2d<half> albedo;
    texture2d<half> emission;
    float4 base,glow;
    float roughness;
    uint window;
};
float3 hitLight(primitive_acceleration_structure world, device const HitSurface *table,
                constant Light *lights, depth2d_array<float> atlas, float3 origin, float3 direction,
                uint bounce, texture3d<half> prev0, texture3d<half> prevX,
                texture3d<half> prevY, texture3d<half> prevZ, texture2d_array<half> area,
                texture2d_array<half> filtered,float4 storm) {
    intersector<triangle_data> tracer;
    tracer.assume_geometry_type(geometry_type::triangle);
    tracer.force_opacity(forced_opacity::opaque);
    auto hit=tracer.intersect(ray(origin,direction,.001f,8.f),world);
    if(hit.type==intersection_type::none) return float3(0);
    device const HitSurface &g=table[hit.geometry_id];
    uint first=hit.primitive_id*3;
    uint3 ids;
    if(uint(g.base.w)&1u) {
        device const ushort *shorts=reinterpret_cast<device const ushort *>(g.indices)+first;
        ids=uint3(shorts[0],shorts[1],shorts[2]);
    } else {
        ids=uint3(g.indices[first],g.indices[first+1],g.indices[first+2]);
    }
    Vertex a=g.vertices[ids.x],b=g.vertices[ids.y],c=g.vertices[ids.z];
    float2 bc=hit.triangle_barycentric_coord;
    float3 w=float3(1-bc.x-bc.y,bc);
    float2 uv=a.uv*w.x+b.uv*w.y+c.uv*w.z;
    float3 n=normalize(float3(a.n.xyz)*w.x+float3(b.n.xyz)*w.y+float3(c.n.xyz)*w.z);
    if(dot(n,direction)>0)n=-n;
    float3 p=origin+direction*hit.distance;
    float3 tint=(float3(a.color.rgb)*w.x+float3(b.color.rgb)*w.y+float3(c.color.rgb)*w.z)/255.f;
    float3 base=g.base.xyz*tint*float3(g.albedo.sample(linearRepeat,uv,level(bounce==3 ? 1.f:3.f)).rgb);
    float3 radiance=g.glow.xyz*float3(g.emission.sample(linearRepeat,uv,level(2)).rgb);
    float3 specular=0;
    float3 f0=mix(float3(.04),base,g.glow.w);
    if(g.window==1 && storm.x>=0 && direction.x>0) return stormSky(direction,storm,.002);
    float3 incident=wallLight(p,n,area)+skyFill(p,n,g.window,storm.y);
    if(bounce) {
        float2 st;
        int plane=bounce==3 ? receiver(p,n,st) : -1;
        incident+=plane>=0 ? float3(filtered.sample(linearClamp,st,plane,level(0)).rgb)
                          : irradiance(p,n,0,prev0,prevX,prevY,prevZ);
    }
    for(int i=0;i<int(atlas.get_array_size());i++) {
        if(i==5 && storm.y==0) continue;
        float3 v=lights[i].pos.xyz-p;
        if(dot(v,v)>lights[i].source.y || dot(v,lights[i].axis.xyz)>=0)continue;
        float d2=max(dot(v,v),.0001f);
        float nl=saturate(dot(n,v)*rsqrt(d2));
        if(nl<=0)continue;
        float4 clip=lights[i].vp*float4(p+n*.004,1);
        if(clip.w<=0)continue;
        float3 coord=project(clip);
        float falloff=beam(coord.xy);
        if(falloff<=0 || coord.z<0)continue;
        float vis=atlas.sample_compare(pcf,coord.xy,i,coord.z-.000008,level(0));
        float3 L=v*rsqrt(d2);
        float3 energy=incidentLight(lights[i],L,d2)*nl*vis*falloff;
        if(i==5) energy=flashBeam*(storm.y*nl*vis*falloff);
        incident+=energy;
        if(bounce==3 && vis>0) {
            float3 H=normalize(L-direction);
            float lobe=specularLobe(g.roughness,lights[i].power.w*rsqrt(d2+.03),
                saturate(dot(n,H)),nl,max(.015f,-dot(n,direction)));
            specular+=energy*lobe*(f0+(1-f0)*powr(1-saturate(dot(L,H)),5.f));
        }
    }
    // Secondary camera rays see the emitter itself. The diffuse solve
    // samples the high-power fixtures explicitly at every hit, so exclude
    // their direct emission here to avoid counting the same energy twice.
    if(bounce<3 && g.base.w>=2) radiance=0;
    return min(radiance+specular+base*(1-g.glow.w)*incident,bounce==3 ? 32.f : 5.f);
}

kernel void traceIrradiance(primitive_acceleration_structure world [[buffer(0)]],
    device const HitSurface *table [[buffer(1)]],constant Light *lights [[buffer(2)]],
    depth2d_array<float> atlas [[texture(0)]],
    texture3d<half,access::write> l0 [[texture(1)]], texture3d<half,access::write> lx [[texture(2)]],
    texture3d<half,access::write> ly [[texture(3)]], texture3d<half,access::write> lz [[texture(4)]],
    texture3d<half> prev0 [[texture(5)]],texture3d<half> prevX [[texture(6)]],
    texture3d<half> prevY [[texture(7)]],texture3d<half> prevZ [[texture(8)]],
    texture2d_array<half> area [[texture(9)]],
    constant uint &bounce [[buffer(3)]],
    uint3 cell [[threadgroup_position_in_grid]],uint sampleID [[thread_index_in_threadgroup]],
    uint3 grid [[threadgroups_per_grid]]) {
    float3 p=roomMin+roomSpan*((float3(cell)+.5)/float3(grid));
    float z=(float(sampleID)+.5)/32-1;
    // Rotate each Fibonacci sphere independently to avoid coherent streaks.
    float angle=randomPair(scramble(cell.x+grid.x*(cell.y+grid.y*cell.z))).x;
    float phi=float(sampleID)*2.39996323+6.2831853*angle;
    float r=sqrt(1-z*z);
    float3 d=float3(cos(phi)*r,z,sin(phi)*r);
    // The filtered atlas is only sampled by camera rays (bounce 3).
    // Alias its slot during the three volume passes, before it exists.
    float3 L=hitLight(world,table,lights,atlas,p,d,bounce,prev0,prevX,prevY,prevZ,area,area,float4(-1,0,0,0));
    threadgroup float3 sums[4][64];
    sums[0][sampleID]=L;
    sums[1][sampleID]=L*d.x;
    sums[2][sampleID]=L*d.y;
    sums[3][sampleID]=L*d.z;
    for(uint step=32;step>0;step>>=1) {
        threadgroup_barrier(mem_flags::mem_threadgroup);
        if(sampleID<step) for(uint k=0;k<4;k++) sums[k][sampleID]+=sums[k][sampleID+step];
    }
    if(sampleID==0) {
        l0.write(half4(half3(sums[0][0]/64),1),cell);
        lx.write(half4(half3(sums[1][0]/32),1),cell);
        ly.write(half4(half3(sums[2][0]/32),1),cell);
        lz.write(half4(half3(sums[3][0]/32),1),cell);
    }
}

float visible(primitive_acceleration_structure world, float3 p, float3 q, float skip) {
    float3 d=q-p;
    float l=length(d);
    if(l<skip+.002) return 1;
    intersector<triangle_data> occ;
    occ.assume_geometry_type(geometry_type::triangle);
    occ.force_opacity(forced_opacity::opaque);
    occ.accept_any_intersection(true);
    auto hit=occ.intersect(ray(p,d/l,.0008f,l-skip),world);
    return hit.type==intersection_type::none ? 1.f:0.f;
}
kernel void areaVisibility(primitive_acceleration_structure world [[buffer(0)]],
    constant Light *lights [[buffer(2)]],texture2d_array<half,access::write> visibility [[texture(0)]],
    constant float4 *emitters [[buffer(3)]], uint3 t [[thread_position_in_grid]]) {
    int i=t.z;
    float2 uv=(float2(t.xy)+.5)/float2(visibility.get_width(),visibility.get_height());
    if(i==8) {
        float2 xy=deskMin+uv*deskSpan;
        float3 p=float3(xy,xy.y<.96 ? -.389 : -.402);
        float3 E=0;
        for(int j=0;j<2;j++) {
            float4 center=emitters[j*2], power=emitters[j*2+1];
            if(center.w<=0) continue;
            float radius=center.w-.5*power.w;
            float area=(j==0 ? 2*center.w : 6.2831853*radius)*power.w;
            float sum=0;
            for(int k=0;k<64;k++) {
                float f=(k+.5f)/64;
                float2 offset=j==0 ? float2((2*f-1)*center.w,0)
                    : radius*float2(cos(6.2831853*f),sin(6.2831853*f));
                float3 source=center.xyz+float3(offset,0);
                float3 d=source-p;
                float d2=max(dot(d,d),1e-7f);
                if(d.z<=0 || d2>1) continue;
                sum+=visible(world,p,source,.001)*d.z*d.z/(d2*d2);
            }
            E+=power.rgb*(area*sum/(64*3.14159265));
        }
        visibility.write(half4(half3(E),1),t.xy,i);
        return;
    }
    float3 p=origins[i]+uv.x*axesU[i]+uv.y*axesV[i];
    float3 n=facing[i], u=normalize(axesU[i]),v=normalize(axesV[i]);
    float3 axis=lights[2].axis.xyz;
    float3 rim=normalize(cross(axis,abs(axis.x)<.94?float3(1,0,0):float3(0,0,1)));
    float3 across=cross(axis,rim);
    float4 sum=0;
    float rot=fract(dot(float2(t.xy),float2(.75487766,.56984029)));
    for(int k=0;k<20;k++) {
        float a=(float(k)+rot)/20;
        float phi=(float(k)*.618034+rot)*6.2831853;
        float2 disc=float2(cos(phi),sin(phi))*sqrt(a);
        float3 bulb=lights[2].pos.xyz+axis*.0011+(rim*disc.x+across*disc.y)*lights[2].axis.w;
        sum.g+=visible(world,p,bulb,.002);
        float3 dir=n*sqrt(1-a)+u*disc.x+v*disc.y;
        sum.a+=visible(world,p,p+dir*.325,.001);
    }
    sum/=20;
    // Integrate the visible arc as well as the height of the paper cylinder.
    // A single column projects hard stripes behind blockers. Keep the sample
    // positions fixed across the wall so the falloff has no tiled jitter.
    float3 center=.5*(lights[0].pos.xyz+lights[1].pos.xyz);
    float radius=.5*distance(lights[0].pos.xyz,lights[1].pos.xyz);
    float3 toward=float3(p.x-center.x,0,p.z-center.z);
    float dist=max(.0001f,length(toward));
    float3 radial=toward/dist;
    float arc=acos(saturate(radius/dist));
    // Retain the directional integral before the receiver cosine. This
    // lets the fragment normal tilt the diffuse response without retracing
    // visibility. The fourth component measures the angular spread.
    float4 directions=0;
    constexpr int samples=48;
    for(int k=0;k<samples;k++) {
        float angle=(2*fract((k+.5f)*.618034f)-1)*arc;
        float3 outward=radial*cos(angle)+float3(-radial.z,0,radial.x)*sin(angle);
        float3 lamp=center+outward*radius;
        lamp.y+=((k+.5f)/samples-.5)*lights[0].axis.w/.32;
        float3 delta=lamp-p;
        float d2=max(dot(delta,delta),.0001f);
        float3 L=delta*rsqrt(d2);
        float weight=max(0.f,-dot(outward,L))/(d2+lights[0].pos.w/12);
        if(dot(n,L)>0 && weight>0) directions+=float4(L,1)*(visible(world,p,lamp,.004)*weight);
    }
    directions*=arc/samples;
    sum.r=dot(n,directions.xyz);
    visibility.write(half4(directions),t.xy,i+9);
    visibility.write(half4(sum),t.xy,i);
}
#endif
float4 areaLight(float2 uv,int i,texture2d_array<half> visibility) {
    float4 fine=float4(visibility.sample(linearClamp,uv,i,level(.2f)));
    float4 soft=float4(visibility.sample(linearClamp,uv,i,level(1.45f)));
    return mix(fine,soft,float4(.46,.28,0,.74));
}

fragment Pixel shade(Raster in [[stage_in]],constant Camera &cam [[buffer(1)]],
    constant Material &m [[buffer(2)]],constant Light *lights [[buffer(3)]],constant float4x4 *faces [[buffer(4)]],
    texture2d<half> albedo [[texture(0)]], texture2d<half> normalMap [[texture(1)]],
    texture2d<half> orm [[texture(2)]],texture2d<half> emissive [[texture(3)]],
    depth2d_array<float> atlas [[texture(4)]], texture2d_array<half> probe [[texture(5)]],
    texture3d<half> l0 [[texture(6)]],texture3d<half> lx [[texture(7)]],
    texture3d<half> ly [[texture(8)]],texture3d<half> lz [[texture(9)]], texture2d_array<half> area [[texture(10)]],
    depth2d_array<float> leaves [[texture(11)]],texture2d_array<half> filtered [[texture(12)]],
    texture2d<half> water [[texture(13)]]
#ifdef ROOM_GLOSS
    ,primitive_acceleration_structure world [[buffer(5)]], device const HitSurface *table [[buffer(6)]]
#endif
    ) {
    bool plush=in.pressure>=0;
    float3 P=in.world,V=normalize(cam.eye.xyz-P);
    float3 face=normalize(in.n),N=face, T=normalize(in.t.xyz-dot(in.t.xyz,N)*N);
    float2 uv=in.uv;
    float4 base=m.base*float4(albedo.sample(surface,uv));
    if(base.w<m.factors.w)discard_fragment();
    float3 local=float3(normalMap.sample(surface,uv).xyz)*2-1;
    local.xy*=m.factors.z;
    if(plush) {
        local.xy*=.42*(1-.7*in.pressure);
        base.rgb=mix(float3(.865),base.rgb,.27)*(1-.18*in.pressure);
        base.rgb+=.09*powr(1-saturate(dot(face,V)),3.f);
    }
    N=normalize(T*local.x+cross(N,T)*in.t.w*local.y+N*local.z);
    if(!plush && dot(V,(m.oakFloor || m.cutPile) ? face : N)<0) N=-N;
    float3 masks=float3(orm.sample(surface,in.uv).rgb);
    float rough=clamp(masks.g*m.factors.x,.085,1.0);
    float metal=m.factors.y*masks.b;
    float occlusion=mix(1.f,masks.r,m.emissive.w);
    float NoV=max(.015,dot(N,V));
    float3 color=base.rgb*float3(in.color);
    float eta=(m.extra.y-1)/(m.extra.y+1);
    float3 f0=mix(float3(eta*eta),color,metal);
    float3 diffuse=color*(1-metal);
    float3 bounce=0;
    float4 areaShadow=float4(-1);
    float4 incidentShade=0;
    if(cam.lens.z>0) {
        float2 st;
        int plane=receiver(P,face,st);
        if(plane>=0) {
            if(plane!=5 || abs(P.x-3.032)<.014) {
                areaShadow=areaLight(st,plane,area);
                if(areaShadow.r>0) {
                    incidentShade=mix(float4(area.sample(linearClamp,st,plane+9,level(.2f))),
                              float4(area.sample(linearClamp,st,plane+9,level(1.45f))),.46);
                    areaShadow.r=max(0.f,dot(N,incidentShade.xyz));
                }
            }
            bounce=float3(filtered.sample(linearClamp,st,plane,level(0)).rgb);
        } else {
            float lod=.94;
#ifdef LIVING_ROOM
            if(P.x>2.95) lod+=smoothstep(.85f,1.35f,P.y);
#endif
            bounce=irradiance(P,dot(V,face)<0 ? -face : face,lod,l0,lx,ly,lz);
        }
        if(areaShadow.a>=0) bounce*=.44+.56*areaShadow.a;
        bounce+=wallLight(P,face,area);
        if(areaShadow.r>=0) bounce+=lights[0].power.xyz*(areaShadow.r/.80);
    }
    bounce+=skyFill(P,N,m.window,cam.storm.y);
    // Diffuse sky through the high transom, separate from the direct flash.
    // Approximate the solid angle of the unobstructed 2.3 x .58 m opening.
    if(cam.storm.x>=0 && P.x> -1.70 && P.z<2.99 && P.z>-.41 && !m.window) {
        float3 window=float3(3.14,2.025,1.29)-P;
        float3 L=normalize(window);
        float sky=saturate(L.x)*(.18+.82*saturate(dot(N,L)))/(.45+dot(window,window));
        bounce+=float3(.025,.043,.074)*sky;
    }
    float3 light=bounce*diffuse*occlusion;
    if(areaShadow.a>=0) occlusion*=.40+.60*areaShadow.a;
    float3 reflectance=0;
    if(m.cutPile) {
        // Soft grazing scatter from the unresolved ends between the strands.
        reflectance+=bounce*sqrt(color)*.23*powr(1-saturate(dot(face,V)),2.f);
    }
    if(areaShadow.r>0 && rough>.19) {
        // A wide source spreads the highlight. Its weighted mean direction
        // shortens with angular variance, even near a partially hidden shade.
        // Polished surfaces already see the lamp in the reflected ray.
        float magnitude=max(length(incidentShade.xyz),1e-6f);
        float3 L=incidentShade.xyz/magnitude, H=normalize(V+L);
        float spread=sqrt(saturate(2*(1-magnitude/max(incidentShade.w,1e-6f))));
        float lobe=specularLobe(rough,.55*spread,saturate(dot(N,H)),saturate(dot(N,L)),NoV);
        float3 fresnel=f0+(1-f0)*powr(1-saturate(dot(V,H)),5.f);
        float gloss=smoothstep(.19f,.42f,rough)*lobe;
        reflectance+=lights[0].power.xyz*(areaShadow.r/.80)*fresnel*gloss*occlusion;
    }
    // A rough microfacet surface never forms a grazing-angle mirror.
    float3 F=f0+(max(1-rough,f0)-f0)*powr(1-saturate(NoV),5.f);
    float angle=6.2831853*fract(52.982*fract(dot(in.p.xy,float2(.06711056,.00583715))+cam.size.z));
    float2 rotation=float2(cos(angle),sin(angle));
#ifdef ROOM_GLOSS
    // Nearby slats and lips are finer than a shadow texel. Integrate the
    // projected width and height of the actual shade, with a visibility ray
    // to each stratum. The wider faces already have a baked area integral.
    float3 center=.5*(lights[0].pos.xyz+lights[1].pos.xyz);
    float3 fromLamp=P-center;
    float radialDistance=length(fromLamp.xz);
    float radius=.5*distance(lights[0].pos.xyz,lights[1].pos.xyz);
    float paperWeight=areaShadow.r<0 && radialDistance>radius
        ? 1-smoothstep(1.05f,1.55f,length(fromLamp)) : 0;
    if(paperWeight>0) {
        float3 axis=float3(fromLamp.x,0,fromLamp.z)/radialDistance;
        float3 side=float3(-axis.z,0,axis.x);
        float height=lights[0].axis.w/.32;
        float3 scatter=0;
        constexpr int count=3;
        // Integrate the projected strip at fixed nodes. Jitter visibility
        // alone so an unoccluded surface cannot pulse with the sample phase.
        float3 origin=P+face*(dot(V,face)<0 ? -.00024 : .00024);
        for(int k=0;k<count;k++) {
            float y=height*((float(k)+.5)/count-.5);
            float3 strip=center+float3(0,y,0);
            float3 d=strip-P;
            float d2=max(dot(d,d),1e-6f);
            float3 L=d*rsqrt(d2);
            float cosTheta=dot(N,L);
            // Average max(N.L,0) across the strip at the terminator.
            float halfSpan=max(.0001f, (radius*abs(dot(N,side))+.5*height/count*abs(N.y))*rsqrt(d2));
            if(cosTheta<=-halfSpan) continue;
            float x=cosTheta+halfSpan;
            float nl=cosTheta>halfSpan ? cosTheta : .25*x*x/halfSpan;
            float geometry=nl*radialDistance*rsqrt(d2)/(d2+lights[0].pos.w/12);
            float u=2*fract(angle/6.2831853+float(k)*.381966)-1;
            float3 source=strip+radius*(axis*sqrt(max(0.f,1-u*u))+side*u);
            source.y+=height/count*(fract(rotation.y*.5+k*.618034+.5)-.5);
            if(visible(world,origin,source,.004)==0) continue;
            float3 H=normalize(V+L);
            float3 fresnel=f0+(1-f0)*powr(1-saturate(dot(V,H)),5.f);
            // The polished path already sees the luminous shade in its reflected ray.
            float gloss=smoothstep(.19f,.42f,rough)*specularLobe(rough,radius*.32*rsqrt(d2),saturate(dot(N,H)),nl,NoV);
            scatter+=geometry*(diffuse*(1-fresnel)+fresnel*gloss);
        }
        light+=lights[0].power.rgb*scatter*(paperWeight/(.80*count));
    }
#endif
    for(int i=0;i<int(atlas.get_array_size());i++) {
        if(i==5 && (cam.storm.y==0 || m.window)) continue;
#ifdef ROOM_GLOSS
        bool paper=i<5 && i!=2;
        if(paper && paperWeight>=1) continue;
#endif
        float3 toLight=lights[i].pos.xyz-P;
        float d2=dot(toLight,toLight);
        if(d2>lights[i].source.y || dot(toLight,lights[i].axis.xyz)>=0)continue;
        float3 L=toLight*rsqrt(max(d2,1e-6));
        float NoL=saturate(dot(L,N));
        if(NoL<.001) continue;
        float visibility;
        if(areaShadow.r>=0 && i<5) {
            if(i!=2) continue; // already integrated over the paper shade
            visibility=areaShadow.g;
        } else visibility=shadow(atlas,i,P,dot(V,face)<0 ? -face : face,NoL,lights[i],leaves,rotation);
        if(visibility<=0)continue;
        float3 energy=incidentLight(lights[i],L,d2)*NoL*visibility;

#ifdef ROOM_GLOSS
        if(paper) energy*=1-paperWeight;
#endif
        if(i==5) energy=flashBeam*(cam.storm.y*NoL*visibility);
        float3 H=normalize(L+V);
        float NoH=saturate(dot(N,H)),VoH=saturate(dot(V,H));
        float ggx=specularLobe(rough,lights[i].power.w*rsqrt(d2+.03),NoH,NoL,NoV);
        float3 fresnel=f0+(1-f0)*powr(1-VoH,5.f);
        light+=diffuse*(1-fresnel)*energy;
        reflectance+=fresnel*ggx*energy;
        if(plush) {
            float sheen=powr(saturate(1-NoH*NoH),1.6f);
            reflectance+=energy*sheen*.45*(1-in.pressure);
        }
    }

    if(cam.eye.w>0) {
        float3 r=reflect(-V,N);
        // Fade to the local hemispherical light field as the lobe broadens.
        // Mipmapping a single cube face alone leaves bright, square reflections
        // on matte charcoal and abrupt seams at the boundaries of the faces.
        float blend=smoothstep(.33f,.77f,rough);
        float3 env=bounce;
#ifdef ROOM_GLOSS
        if(m.factors.x<.19) {
            env=hitLight(world,table,lights,atlas,P+N*.001,r,3,l0,lx,ly,lz,area,filtered,cam.storm);
        } else
#endif
        if(blend<1) {
            env=mix(probeColor(probe,faces,P,r,rough),bounce,blend);
        }
        reflectance+=env*F*(1-.64*rough)*occlusion;
        if(m.extra.z>0) {
            float3 coat=m.factors.x<.19 ? env : probeColor(probe,faces,P,r,m.extra.w);
            reflectance+=m.extra.z*.04*coat;
        }
    }
    float3 emission=m.emissive.xyz*float3(emissive.sample(surface,in.uv).rgb);
    float3 hdr=light+reflectance+emission;
    if(m.window==1 && cam.storm.x>=0 && V.x<-.001)
        hdr=reflectance+wetPane(P,V,cam.storm,water,probe,faces,lights);
    float alpha=m.extra.x>0?clamp(1-m.extra.x*(1-F.r),.045,.99):1;
    if(m.extra.x>0) {
        hdr=light*(1-m.extra.x)+reflectance/alpha+emission;
#ifdef ROOM_GLOSS
        // Parallel thin walls restore the original direction on exit. Trace
        // from the displaced point, keeping the raster view for layered glass.
        float3 inside=refract(-V,N,1/max(1.f,m.extra.y));
        float3 exitPoint=P+inside*(m.thickness/max(.18f,-dot(inside,N)));
        float3 background=hitLight(world,table,lights,atlas,exitPoint,-V,3,l0,lx,ly,lz,area,filtered,cam.storm);
        float transmitted=saturate(m.thickness*100.f)*(1-alpha);
        hdr=(hdr*alpha+transmitted*background*color)/(alpha+transmitted);
        alpha+=transmitted;
#endif
    }
    return {half4(half3(min(hdr,32.f)),half(alpha)),half4(half3((plush?face:N)*.5+.5),half(rough))};
}
vertex float4 fullscreen(uint i [[vertex_id]]) {
    return float4(float2((i<<1)&2,i&2)*2-1,0,1);
}

// Reconstruct each bloom radius with a cubic B-spline. Pairing adjacent
// weights turns the 4x4 kernel into four hardware-filtered samples.
float3 halo(texture2d<half> color,float2 uv,uint mip) {
    mip=min(mip,color.get_num_mip_levels()-1);
    float2 size=float2(color.get_width(mip),color.get_height(mip));
    float2 p=uv*size-.5, f=fract(p), g=1-f;
    float2 w0=g*g*g/6, w3=f*f*f/6;
    float2 left=w0+(4+f*f*(3*f-6))/6;
    float2 a=(floor(p)+.5-w0/left)/size;
    float2 b=(floor(p)+1.5+w3/(1-left))/size;
    float3 lo=mix(float3(color.sample(linearClamp,float2(b.x,a.y),level(mip)).rgb),
                  float3(color.sample(linearClamp,a,level(mip)).rgb),left.x);
    float3 hi=mix(float3(color.sample(linearClamp,b,level(mip)).rgb),
                  float3(color.sample(linearClamp,float2(a.x,b.y),level(mip)).rgb),left.x);
    return mix(hi,lo,left.y);
}
float3 integrate(float4 pix,constant Camera &cam,texture2d<half> color,texture2d<half> normal,
                 depth2d<float> depth, thread float3 &p) {
    float2 uv=pix.xy*cam.size.xy;
    float z=depth.sample(nearestClamp,uv);
    p=unproject(uv,z,cam);
    float3 N=normalize(float3(normal.sample(nearestClamp,uv).rgb)*2-1);
    float dist=length(cam.eye.xyz-p);
    float hash=fract(52.982*.999*fract(dot(pix.xy,float2(.06711056,.00583715))+cam.size.z));
    float a=hash*6.283185;
    float2 dir=float2(cos(a),sin(a));
    float occ=0;
    // Keep the contact radius fixed in world space even when zooming.
    float radius=min(135.f,.072*length(transpose(cam.vp)[1].xyz)/(max(dist,.18f)*cam.size.y));
    for(int i=0;i<12;i++){
        float f=(i+.65)/12;
        float2 u=uv+dir*cam.size.xy*(1.5+f*f*radius);
        float3 d=unproject(u,depth.sample(nearestClamp,u),cam)-p;
        float dd=dot(d,d);
        occ+=max(0.f,dot(N,d)*rsqrt(dd+.000004)-.085)*max(0.f,1-dd*45);
        dir=float2(-.73737*dir.x-.67549*dir.y,.67549*dir.x-.73737*dir.y);
    }
    float3 c=float3(color.sample(linearClamp,uv,level(0)).rgb);
    c*=1-min(.56f,occ*.124f);
    float3 glow=mix(halo(color,uv,3),halo(color,uv,5),.55f);
    // A soft luminance threshold keeps warm highlights from acquiring a
    // saturated red rectangle as individual channels cross the cutoff.
    float luma=dot(glow,float3(.2126,.7152,.0722));
    float knee=clamp(luma-.18f,0.f,.6f);
    float bright=max(luma-.48f,knee*knee/1.2f);
    c+=glow*(.047f*bright/max(luma,.0001f));
    return c;
}
#include "Camera.metal"
struct Reconstruction { half4 hdr [[color(0)]]; half2 motion [[color(1)]]; };
fragment Reconstruction resolveFX(float4 pix [[position]],constant Camera &cam [[buffer(0)]],
    texture2d<half> color [[texture(0)]], texture2d<half> normal [[texture(1)]],
    depth2d<float> depth [[texture(2)]]) {
    float3 p;
    float3 c=integrate(pix,cam,color,normal,depth,p);
    float4 old=cam.prev*float4(p,1);
    float2 uv=(pix.xy+cam.lens.xy)*cam.size.xy;
    float2 delta=old.w>.001 ? clamp(project(old).xy-uv,-1.f,1.f) : float2(0);
    return {half4(half3(c),1),half2(delta)};
}
fragment half4 finish(float4 pix [[position]],constant Camera &cam [[buffer(0)]],
    texture2d<half> color [[texture(0)]], texture2d<half> normal [[texture(1)]],
    depth2d<float> depth [[texture(2)]],texture2d<half> previous [[texture(3)]]) {
    float3 p;
    float3 c=integrate(pix,cam,color,normal,depth,p);
    float2 uv=pix.xy*cam.size.xy;
    float z=depth.sample(nearestClamp,uv);
    float4 old=cam.prev*float4(p,1);
    float2 coord=project(old).xy;
    if(cam.size.w<0) {
        c=mix(c,float3(previous.read(uint2(pix.xy)).rgb),-cam.size.w);
    } else if(cam.size.w>0 && old.w>0 && all(coord>0) && all(coord<1)) {
        float4 last=float4(previous.sample(linearClamp,coord));
        if(abs(last.a-old.w)<.008+old.w*.004) {
            float3 tolerance=.075+c*.47;
            c=mix(c,clamp(last.rgb,c-tolerance,c+tolerance),cam.size.w);
        }
    }
    float4 saved=float4(c,1/(cam.inv*float4(uv*float2(2,-2)+float2(-1,1),z,1)).w);
    return half4(saved);
}

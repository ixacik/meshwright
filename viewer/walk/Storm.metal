// Exposed transom, in the coordinates of living/window.mesh. Store the upper
// envelope of the caps so adjoining beads share one continuous wet surface.
struct Cap { float4 position [[position]]; float2 q; float radius, speed; };
vertex Cap beadQuad(device const float4 *drops [[buffer(0)]], uint id [[instance_id]],
                    uint corner [[vertex_id]]) {
    float4 d=drops[id];
    float2 q=float2(corner&1,corner>>1)*2-1;
    q.y-=max(0.f,-q.y)*d.w*2.7;
    float2 mm=d.xy+q*d.z*float2(1-.17*d.w,1+.12*d.w);
    return {float4(mm/float2(1152,-288)+float2(-1,1),0,1),q,d.z,d.w};
}
fragment half waterHeight(Cap in [[stage_in]]) {
    float2 q=in.q;
    float tail=max(0.f,-q.y)*in.speed;
    q.x*=1+tail*(.45+tail*.56);
    q.y/=1+tail*.78;
    float h=max(0.f,sqrt(max(0.f,1.10f-dot(q,q)))-.31623f);
    return half(in.radius*h/(1+tail*.65));
}

float rainHash(float2 cell) {
    uint2 key=as_type<uint2>(int2(cell));
    return randomPair(scramble(key.x*1597334677u ^ key.y*3812015801u)).x;
}
float vapor(float2 p) {
    float2 i=floor(p),f=fract(p);
    f=f*f*(3-2*f);
    return mix(mix(rainHash(i),rainHash(i+float2(1,0)),f.x),
               mix(rainHash(i+float2(0,1)),rainHash(i+1),f.x),f.y);
}
float clouds(float2 p) {
    float sum=0, amplitude=.52;
    for(int i=0;i<6;i++) {
        sum+=amplitude*vapor(p);
        p=float2(1.65*p.x-1.28*p.y,1.28*p.x+1.65*p.y)+17.36;
        amplitude*=.5;
    }
    return sum;
}

// A channel is a sum of piecewise-linear displacements. Branches start
// exactly on the trunk and have their own progressively finer structure.
float channelX(float y,float seed) {
    float x=0,amp=.069;
    float f=y*13;
    for(int i=0;i<6;i++) {
        float a=floor(f);
        x+=amp*(mix(rainHash(float2(a,seed)),rainHash(float2(a+1,seed)),fract(f))-.5);
        amp*=.57;
        f=f*2.13+5.1;
        seed+=31;
    }
    return x;
}
float arcLight(float2 p,float seed,float pixel) {
    float dist=abs(p.x-channelX(p.y,seed));
    float core=.0019;
    float glow=.014/(1+dist*70)+.21*exp(-dist*330);
    for(int i=0;i<9;i++) {
        float joint=.078+float(i)*.041+.039*rainHash(float2(seed,i));
        float fall=joint-p.y;
        float side=rainHash(float2(i,seed))>.5 ? 1.f:-1.f;
        if(fall<0 || fall>.205 || side*p.x<-.055) continue;
        float s=seed+float(i)*57+70;
        float path=channelX(joint,seed)+side*fall*(.47+rainHash(float2(s,11)))+
                   .54*(channelX(fall,s)-channelX(0,s));
        float taper=1-smoothstep(.01,.095+.11*rainHash(float2(s,7)),fall);
        float offset=abs(p.x-path);
        glow+=taper*.066*exp(-offset*460);
        if(offset<dist) { dist=offset; core=.00068*taper; }
    }
    float width=max(pixel*.65,core);
    return glow+min(1.f,core/width)*exp(-dist*dist/(width*width));
}

// Several curtains of wind-blown rain at different distances from the glass.
float downpour(float3 p,float3 ray,float time,float pixel) {
    float wet=0;
    for(int i=0;i<3;i++) {
        float depth=.62+float(i)*1.42;
        float2 at=p.zy+ray.zy*(depth/max(.12f,ray.x));
        at.x+=at.y*(.14+.025*i);
        at.y+=time*(4.46+.76*i);
        float2 grid=at*float2(47,4.7);
        float2 rnd=randomPair(scramble(as_type<uint>(int(floor(grid.x)))+
            as_type<uint>(int(floor(grid.y)))*3917u));
        float2 q=fract(grid)-.16-.68*rnd;
        float width=.022+pixel*depth*28;
        wet+=max(0.f,1-abs(q.x)/width)*max(0.f,1-abs(q.y)/.18)*.025/width*rnd.y;
    }
    return wet;
}
constant float3 electric(.47,.65,1);
constant float3 flashBeam=electric*4.6;
constant float3 sodium(1,.46,.145);
// Two pools of light below the sill. The camera sees their scattered light
// in the rain and the bent image of each source inside the water caps.
float streetLobe(float3 direction,float3 toward) {
    float cosine=saturate(dot(direction,normalize(toward)));
    return .17*powr(cosine,22.f)+1.55*powr(cosine,310.f);
}
float3 stormSky(float3 ray,float4 storm,float pixel) {
    float2 uv=ray.zy/max(.25f,ray.x);
    float2 wind=float2(storm.x*.027,storm.x*.003);
    float2 q=uv*float2(3.6,8.7)-wind+float2(4.2,19.3);
    float bank=clouds(q+1.35*clouds(q*.57+wind*.35));
    float haze=exp(-abs(uv.y-.025)*4.5);
    float silver=smoothstep(.27,.75,bank);
    float3 sky=mix(float3(.00028,.00043,.00078),float3(.0016,.0025,.0048),silver);
    sky+=sodium*(.0032*haze*haze*(.45+.55*silver));
    float2 bolt=uv-float2(storm.w==0 ? .022 : (storm.w-.5)*.49,0);
    float dist=length(bolt-float2(0,.27));
    float3 discharge=0;
    if(storm.y>0) {
        float scatter=.085+.915*exp(-dist*5.7);
        sky+=electric*storm.y*scatter*(.19+1.82*silver);
        if(abs(bolt.x)<.36 && bolt.y>-.08 && bolt.y<.56) {
            float veil=1-smoothstep(.28,.55,bolt.y+bank*.09);
            discharge=float3(.84,.9,1)*storm.z*veil*arcLight(bolt,37+floor(storm.w*1000),pixel)*23;
        }
    }
    // Silhouettes fade into rain haze below the horizon.
    float ridge=.008+.041*vapor(float2(uv.x*9,8))+.015*vapor(float2(uv.x*70,7));
    float land=1-smoothstep(ridge-.003,ridge+.003,uv.y);
    return mix(sky+discharge,sky*.13+float3(.0004,.00032,.00031),land);
}

float3 wetPane(float3 p,float3 v,float4 storm,texture2d<half> water,
               texture2d_array<half> room,constant float4x4 *faces,constant Light *lights) {
    float3 ray=-v;
    float pixel=max(.00013f,length(fwidth(ray))*.63);
    // Offset to the outside of the 8 mm pane using the refracted view ray.
    float3 glass=refract(ray,float3(-1,0,0),1.f/1.52f);
    float3 outside=p+glass*(.008/glass.x);
    float2 uv=(outside.zy-float2(.1365,2.315))/float2(2.304,-.576);
    float2 texel=1.f/float2(4608,1152);
    float h=water.sample(linearClamp,uv,level(0)).r;
    float2 slope=float2(
        float(water.sample(linearClamp,uv+float2(texel.x,0),level(0)).r)-
        float(water.sample(linearClamp,uv-float2(texel.x,0),level(0)).r),
        float(water.sample(linearClamp,uv+float2(0,texel.y),level(0)).r)-
        float(water.sample(linearClamp,uv-float2(0,texel.y),level(0)).r));
    // Resolve submillimetre mist only when the pixel footprint is small
    // enough. Runners displace the fine beads where the film is present.
    float2 mm=uv*float2(2304,576);
    float detail=1-smoothstep(.36,1.35,length(fwidth(mm)));
    if(detail>0 && h<.02) {
        float2 cell=floor(mm/4);
        float2 center=randomPair(scramble(as_type<uint>(int(cell.x))*131u+as_type<uint>(int(cell.y))*4519u));
        float2 q=(fract(mm/4)-.15-.7*center)*4;
        float radius=.09+.39*rainHash(cell);
        float cap=max(0.f,1-dot(q,q)/(radius*radius));
        slope+=detail*float2(-q.x,-q.y)/radius*smoothstep(0.f,.33f,cap);
        h+=detail*radius*sqrt(cap);
    }
    float wet=smoothstep(.025,.31,h);
    float3 n=normalize(float3(-1,-slope.y,slope.x));
    float3 inside=refract(ray,float3(-1,0,0),1.f/1.333f);
    float3 bent=refract(inside,n,1.333f);
    bool internal=dot(bent,bent)<.5 || dot(inside,n)>0;
    float3 transmitted=internal ? ray : normalize(mix(ray,bent,wet));
    float3 sky=stormSky(transmitted,storm,pixel);
    float streak=downpour(outside,transmitted,storm.x,pixel);
    float3 left=float3(10,-1.7,-1.1)-outside;
    float3 right=float3(12,-2.4,4.2)-outside;
    float street=streetLobe(transmitted,left)+.72*streetLobe(transmitted,right);
    float low=exp(-max(0.f,ray.y)*6);
    // A little forward scatter through the rain at the foot of the view.
    float glow=powr(saturate(dot(ray,normalize(left))),9.f)+
               .72*powr(saturate(dot(ray,normalize(right))),9.f);
    sky+=sodium*(.006*glow+(.034*low+street*.16)*streak);
    sky+=electric*(.004+storm.y*.66)*streak;
    if(wet>0) {
        float3 r=reflect(inside,n);
        float3 reflected=probeColor(room,faces,p,r,.085);
        // Broaden sub-pixel room highlights in the meniscus. Use the actual
        // reflected direction so glints slide around the rim with the eye.
        float3 lamp=normalize(.5*(lights[0].pos.xyz+lights[1].pos.xyz)-p);
        float spec=powr(saturate(dot(r,lamp)),165.f);
        reflected+=lights[0].power.xyz*spec*5;
        float fresnel=internal ? 1.f : .021+.979*powr(1-saturate(-dot(bent,n)),5.f);
        // The rough horizon and bright sky form the inverted miniature in each lens.
        float rim=saturate(length(slope));
        float caustic=powr(saturate(-n.y*.91+.18),6.f);
        sky=mix(sky,reflected,wet*fresnel);
        // The lower light catches only the curved meniscus. Clear glass
        // stays dark, even where an out-of-focus bead is smaller than a pixel.
        float edge=powr(saturate(n.y*.93+.17),4.f);
        float pool=.46+.54*saturate(uv.y);
        float amber=pool*(.038*rim+.42*edge)+street*(1-fresnel);
        sky+=wet*(sodium*amber+electric*(.15*rim+2.25*caustic)*storm.y);
    }
    float front=.077+.923*powr(1-saturate(ray.x),5.f);
    return sky*(1-front);
}

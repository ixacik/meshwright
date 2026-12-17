// The meter runs on the HDR pyramid, before the display transform. Use
// geometric means so individual lamp pixels cannot close down the iris.
struct Meter { float4 gain; float focus, velocity, lowLight; };
constant float3 luminance(.2126,.7152,.0722);
kernel void meter(texture2d<half> light [[texture(0)]], depth2d<float> depth [[texture(1)]],
                  device Meter &state [[buffer(0)]], constant Camera &cam [[buffer(1)]],
                  uint lane [[thread_index_in_threadgroup]]) {
    float2 uv=(float2(lane%16,lane/16)+.5)/16;
    float2 d=uv-.5;
    float3 c=float3(light.sample(linearClamp,uv,level(max(0.f,log2(float(light.get_width())/24)))).rgb);
    float y=dot(c,luminance);
    float w=exp(-5*dot(d,d));
    // Suppress very dark pixels and luminous screens in the illuminant estimate.
    float wc=w*smoothstep(.002f,.025f,y)*(1-smoothstep(.25f,.95f,y));
    float z=depth.sample(nearestClamp,uv,level(0));
    float invDepth=(cam.inv*float4(uv*float2(2,-2)+float2(-1,1),z,1)).w;
    float wf=exp(-96*dot(d,d));
    threadgroup float4 sums[256], lens[256];
    sums[lane]=float4(w*log2(clamp(y,.005f,1.5f)),w,wf*min(invDepth,6.f),wf);
    lens[lane]=float4(log2(c+.002)*wc,wc);
    for(uint step=128;step>0;step>>=1) {
        threadgroup_barrier(mem_flags::mem_threadgroup);
        if(lane<step) { sums[lane]+=sums[lane+step]; lens[lane]+=lens[lane+step]; }
    }
    if(lane==0) {
        float4 p=sums[0], q=lens[0];
        float ev=clamp(-2.50f-.65f*p.x/p.y,-.17f,1.03f);
        float3 balance=clamp(exp2(.54*(q.g-q.rgb)/max(q.w,1.f)),float3(.75,.9,.85),float3(1.13,1.1,1.86));
        // Keep the dark living room at night exposure even when the panes
        // occupy the whole metering region. Leave the flash to the lights.
        float night=cam.storm.x>=0 ? smoothstep(-1.72f,-1.35f,cam.eye.x)*
            (1-smoothstep(2.98f,3.06f,cam.eye.z)) : 0.f;
        float4 target=float4(balance/dot(balance,luminance),exp2(ev+1.15-1.6*night));
        bool phone=cam.sensor.w>0;
        float lowLight=1-smoothstep(-6.8f,-2.8f,p.x/p.y);
        float focus=p.z/p.w;
        if(cam.sensor.x<0) {
            state.gain=target;
            state.focus=focus;
            state.velocity=0;
            state.lowLight=lowLight;
        } else {
            // Do not chase individual lightning pulses with the exposure meter.
            float dt=cam.sensor.x;
            float speed=target.w<state.gain.w ? 8.f : 4.f;
            float adapt=cam.storm.y>.01 ? 0.f : 1-exp(-speed*dt);
            if(phone) {
                state.gain.w=mix(state.gain.w,target.w,adapt);
                if(cam.storm.y<=.01) {
                    state.gain.rgb=mix(state.gain.rgb,target.rgb,1-exp(-1.9*dt));
                    state.lowLight=mix(state.lowLight,lowLight,1-exp(-3*dt));
                }
                // Damped lens motor in dioptres. Exact step for a stationary
                // target, including a small overshoot when racking focus.
                float x=state.focus-focus;
                float decay=mix(15.f,9.f,state.lowLight);
                float phase=dt*decay, fade=exp(-phase);
                float b=x+state.velocity/decay;
                state.focus=focus+fade*(x*cos(phase)+b*sin(phase));
                state.velocity=fade*(state.velocity*cos(phase)-decay*(x+b)*sin(phase));
            } else {
                state.gain=mix(state.gain,target,adapt);
                state.focus=mix(state.focus,focus,1-exp(-10*dt));
            }
        }
    }
}

// Low-frequency chroma left by spatial and temporal noise reduction.
float2 colorNoise(float2 p, uint seed) {
    uint2 cell=uint2(p);
    uint k=cell.x+8192u*cell.y+seed;
    float2 f=smoothstep(0.f,1.f,fract(p));
    return mix(mix(randomPair(scramble(k)),randomPair(scramble(k+1)),f.x),
               mix(randomPair(scramble(k+8192)),randomPair(scramble(k+8193)),f.x),f.y)-.5;
}

// Small-sensor lens, finite shutter, local HDR and display transform. Applied
// only after temporal reconstruction so grain never enters the history.
fragment half4 display(float4 pix [[position]], texture2d<half> image [[texture(0)]],
    texture2d<half> pyramid [[texture(1)]],depth2d<float> depth [[texture(2)]],
    constant Camera &cam [[buffer(0)]],constant Meter &metering [[buffer(1)]]) {
    float2 size=float2(image.get_width(),image.get_height());
    float2 uv=pix.xy/size;
    float2 offset=uv-.5;
    float r2=dot(offset,offset);
    bool phone=cam.sensor.w>0;
    float dim=metering.lowLight;
    // Leave room at the edges for row timing and focus breathing.
    float crop=phone ? .021+.003*metering.focus+.036*r2 : .009*r2;
    float2 src=uv-crop*offset;
    float2 sampleUV=src-cam.lens.xy*cam.size.xy;
    float z=depth.sample(nearestClamp,sampleUV);
    float4 point=cam.inv*float4(sampleUV*float2(2,-2)+float2(-1,1),z,1);
    float4 old=cam.prev*point;
    float2 travel=0;
    if(old.w>.001 && cam.sensor.x>0) {
        float2 delta=project(old).xy-src;
        if(phone) {
            // Later rows sample against the direction of apparent motion.
            float2 velocity=delta/max(.001f,cam.sensor.x);
            velocity*=min(1.f,2.1/max(length(velocity),.001f));
            src+=velocity*(offset.y*.010);
            travel=velocity*size*mix(.006f,.023f,dim);
        } else {
            travel=delta*size*cam.sensor.y;
        }
        float limit=phone ? min(24.f,.017*size.y) : 9.f;
        travel*=min(1.f,limit/max(length(travel),.001f));
    }
    // Circle of confusion in pixels, from the difference in dioptres.
    float coc=clamp(abs(point.w-metering.focus)*size.y*.00078*cam.lens.w,0.f,3.8f);
    if(phone) coc=min(5.f,1.35*coc);
    float radius=sqrt(.26+coc*coc+(phone ? .82*r2 : 0));
    float3 center=float3(image.sample(linearClamp,src).rgb);
    float3 surround=0;
    int taps=phone && length(travel)>6 ? 12 : 6;
    for(int k=0;k<taps;k++) {
        float phase=(k+.5)/taps;
        float a=k*2.39996323;
        float2 delta=float2(cos(a),sin(a))*sqrt(phase)*radius+travel*(phase-.5);
        surround+=float3(image.sample(linearClamp,src+delta/size).rgb);
    }
    surround/=taps;
    float blur=smoothstep(.5f,2.f,radius+length(travel));
    float3 c=mix(center,surround,.32+.64*blur);
    // Edge-limited detail recovery on in-focus surfaces, before noise.
    float3 coarse=float3(pyramid.sample(linearClamp,src,level(1.45f)).rgb);
    float3 limit=.12*c;
    c+=clamp(.24*(c-coarse),-limit,limit)*(1-blur);
    // Bound the near-field contrast correction at silhouettes. Strong lights
    // should roll off smoothly without a dark outline around the diffuser.
    float mip=max(1.f,log2((phone ? float(pyramid.get_height()) : size.y)/30.f));
    float3 local=float3(pyramid.sample(linearClamp,src,level(mip)).rgb);
    float3 wide=float3(pyramid.sample(linearClamp,src,level(mip+1.8)).rgb);
    float y=dot(c,luminance);
    float neighborhood=dot(mix(local,wide,.42),luminance);
    if(phone) {
        // Mild lateral color error on high-contrast edges. Let motion wash
        // it out along with the fine detail.
        float2 split=offset*r2*.00165;
        float2 fringe=float2(image.sample(linearClamp,src+split).r,
                             image.sample(linearClamp,src-split).b)-center.rb;
        c.rb+=clamp(fringe,-.18*c.rb,.18*c.rb)*(1-blur);
        // Veiling glare and a faint internal reflection of bright emitters.
        // Read linear light so a white wall cannot cast a green duplicate.
        float2 mirror=.5-1.42*offset;
        float ghost=dot(float3(pyramid.sample(linearClamp,mirror,level(mip+1.6)).rgb),luminance);
        float mask=1-smoothstep(.40f,.5f,max(abs(mirror.x-.5),abs(mirror.y-.5)));
        c+=float3(.00018,.00058,.00047)*mask*smoothstep(.85f,4.f,ghost);
        c+=min(wide,1.5f)*(.026*smoothstep(.045f,.8f,neighborhood));
        // Shadow denoising loses fine color before it loses luma. Limit
        // leakage from bright edges and preserve the original brightness.
        float3 chroma=coarse-c;
        chroma-=dot(chroma,luminance);
        c+=clamp(chroma,-.15*c,.15*c)*dim*(1-smoothstep(.01f,.09f,y))*(1-blur);
        c=max(c,0.f);
        y=dot(c,luminance);
    }
    float gain=clamp(powr((.14+y)/(.14+neighborhood),.13f),.88f,1.16f);
    float3 white=mix(metering.gain.rgb,float3(1),smoothstep(.19f,.86f,y)*.78);
    c=max(c,0.f)*white*(metering.gain.w*gain*(1-.28*r2));
    float luma=dot(c,luminance);
    c=mix(c,float3(luma),.018+.14*(1-smoothstep(0.f,.13f,luma)));
    // Recover low-light detail with a continuous toe. The adjustment
    // decays above the noise floor and preserves zero during blackout.
    c*=1+(phone ? .46 : .98)/(1+46*luma);
    float3 mapped=c*(c+.29)/(c*(c+.76)+.144);
    // Luminance grain in the sensor's read and shot-noise regime.
    uint key=uint(pix.x)+uint(size.x)*uint(pix.y)+uint(cam.sensor.z)*374761393u;
    float2 noise=randomPair(scramble(key));
    float signal=dot(mapped,luminance);
    if(phone) {
        // Read noise, shot noise and residual row offsets in linear display
        // light. Preserve a completely unlit frame, including blackout tests.
        float shadow=1-smoothstep(.015f,.33f,signal);
        float amount=(.00085+.023*sqrt(signal))*(1-signal)*(.48+.92*dim);
        float row=randomPair(scramble(uint(pix.y)+uint(cam.sensor.z)*39341u)).x-.5;
        float2 chroma=colorNoise(pix.xy/max(3.f,size.y*.005),uint(cam.sensor.z/3)*736879u);
        float3 tint=float3(chroma.x,-.3*chroma.x-.1*chroma.y,chroma.y);
        float3 residual=(noise.x+noise.y-1)+shadow*(tint*1.18+row*.12);
        mapped+=residual*amount*smoothstep(0.f,.0018f,signal);
        return half4(half3(saturate(mapped)),1);
    }
    float grain=(noise.x+noise.y-1)*(.00045+.011*sqrt(signal))*(1-signal);
    return half4(half3(saturate(mapped+grain*smoothstep(0.f,.002f,signal))),1);
}

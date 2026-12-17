// Rebuild source maps from the flat's original camera samples (Node + ImageMagick).
// node examples/living/surfaces.mjs rug overhead.jpg
// node examples/living/surfaces.mjs oak floor.jpg
import {execFileSync as run} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const [, , surface, source] = process.argv;
const rug = surface === 'rug';
if (!source || (!rug && surface !== 'oak')) throw Error('Expected rug|oak and the original JPEG');
const photo = run('magick', [source, '-auto-orient', '-depth', '8', 'rgb:-'], {maxBuffer: 80<<20});
if (photo.length !== 5712*4284*3) throw Error('Expected the full resolution camera frame');
const stride = rug ? 4284 : 5712;
const W = rug ? 3840 : 4240, H = rug ? 2720 : 3600;
const rgb = new Uint8ClampedArray(W*H*3), relief = new Float32Array(W*H);
const orm = rug ? null : new Uint8ClampedArray(W*H*3);
function save(data, suffix, width=W, height=H) {
  const name = (rug ? 'garden' : '../setup/boards') + suffix + '.png';
  run('magick', ['-size', width+'x'+height, '-depth','8','rgb:-','-strip','-define','png:compression-level=4',
    'PNG24:'+fileURLToPath(new URL(name,import.meta.url))], {input: data});
}
let seed = 6205;
function noise() {
  seed = (Math.imul(seed,1664525)+1013904223) >>> 0;
  return seed/4294967296-.5;
}
function mix(a,b,t) { return a+(b-a)*t; }
function clamp(t) { return Math.min(1,Math.max(0,t)); }
function channel(x,y,c) {
  const i = ((y|0)*stride+(x|0))*3+c, j = i+stride*3;
  const u = x%1;
  return mix(mix(photo[i],photo[i+3],u),mix(photo[j],photo[j+3],u),y%1);
}

// Layout units measured on a rectified 1200 x 1600 survey grid. Store the
// unobstructed textile repeats only. Fold a half-repeat about its own stem
// when the laundry stand or cat tunnel crosses the other half.
const garden = [
  'arch cedar tree arch', 'vase gold paisley vase', 'vine gold willow vine',
  'arch cedar tree arch', 'vase gold paisley vase', 'vine gold willow vine'
].map(row=>row.split(' '));
const motifs = {
  // left, top, width, height, local ivory reference, use left half
  arch: [291,330,141,146,116],
  cedar: [451,331,138,146,119,true],
  tree: [293,496,140,113,99,true],
  vase: [293,496,140,113,99,true],
  paisley: [606,496,139,142,99,true],
  vine: [767,1128,135,138,132],
  gold: [451,1130,136,139,126],
  willow: [609,1130,134,139,143]
};
function yarn(i,a,b,ivory,border=false) {
  const u=(a-280)/160, v=(b-320)/160, t=v/(7.695-.2825*v);
  const x=(804+242*u+t*(-26+67*u))*5712/3669;
  const y=(1006-5.8*u+t*(1930-6*u))*5712/3669;
  const r=channel(x,y,0), g=channel(x,y,1), blue=channel(x,y,2);
  // Match ivory and the black point across exposures. The dark dyed areas
  // have crushed camera blacks. Recover madder red separately from indigo.
  const light=clamp(g/ivory), dye=clamp((r-g)/ivory*3.1);
  const red=clamp(dye*1.25-light*.83)*clamp((r/ivory-.095)*6);
  const dark=(1-light)**2;
  rgb[i]=15+light*211+red*(border?89:78)+dye*8;
  rgb[i+1]=16+light*184+red*9;
  rgb[i+2]=23+clamp(blue/(ivory*.86))*146+dark*12-red*8;
}
function carpet(x,y,k) {
  // +X points to the basket. The bed is on the left looking that way.
  const i=k*3;
  const a=(1-(x+.5)/W)*1420-710, b=((y+.5)/H)*1192-596;
  const dx=Math.abs(b), dy=Math.abs(a);
  const edge=Math.min(596-dx,710-dy);
  const twist=Math.sin(x*1.05+Math.sin(y*.62)*.68);
  const tuft=.28*twist+.24*Math.cos(y*1.21+twist)+noise()+noise()*.58;
  relief[k]=tuft*.46+.1*Math.sin(.11*x+.8*Math.cos(.17*y));
  if (edge<25) {
    const rib=Math.sin((dy>dx+114?y:x)*1.48);
    relief[k]+=.16*Number(edge<5)*rib;
    rgb[i]=130+rib*4; rgb[i+1]=43; rgb[i+2]=39;
  } else if (dx<320 && dy<480) {
    const col=(b+320)/160,row=(a+480)/160;
    const u=col%1,v=row%1;
    if(Math.min(u,1-u,v,1-v)<.053) {
      // Ivory guard with four flower knots per side.
      const along=Math.abs(u-.5)<Math.abs(v-.5)?b:a;
      const across=160*Math.min(u,1-u,v,1-v);
      yarn(i,447+((along+1600)%160)*.95,1281.5+across*Math.sign(Math.abs(u-.5)<Math.abs(v-.5)?.5-v:.5-u),153);
    } else {
      const [l,h,w,d,white,half]=motifs[garden[row|0][col|0]];
      const s=(u-.053)/.894;
      yarn(i,l+w*(half?Math.min(s,1-s):s),h+d*(v-.053)/.894,white);
    }
  } else {
    // Map both axes into the measured lower-right quadrant. Carry the
    // woven corner continuously around the turn, repeating only straight runs.
    const warp=(p,a,b,c,d,e,f,g,h)=>p<a?e+p-a:
      p<b?mix(e,f,(p-a)/(b-a)):p<c?mix(f,g,(p-b)/(c-b)):mix(g,h,(p-c)/(d-c));
    let u=warp(dx,320,378,520,571,922,974,1116,1171);
    let v=warp(dy,480,535,637,685,1291,1337,1443,1487);
    function repeat(p,center,width) {
      return center + Math.abs((p+1)%2-1)*width;
    }
    if (u>1116 || v>1443) {
      if(u<1100) u=repeat(dx*3/504,598,160);
      else if(v<1434) v=repeat(dy*4/624,1090,153);
    } else if (u>974 || v>1337) {
      if(v<1337 || (u>=1044 && v<1391)) v=repeat(dy*4/586,1079,143);
      else if(u<1044) u=repeat(dx*3/448,596,150);
    } else {
      if(u<908) u=repeat(dx*2/306,555,153);
      else if(v<1276) v=repeat(dy*3/468,1119,152);
    }
    const white=169-Math.max(0,u-725)*.203+Math.max(0,v-1430)*.24;
    yarn(i,u,v,white,true);
  }
  const shade=(.97+tuft*.32+noise()*.15)*(1-.19*Math.exp(-edge*.27));
  for (let c=i;c<i+3;c++) rgb[c]*=shade;
}
function bake() {
  const normals=new Uint8ClampedArray(W*H*3);
  for(let y=0;y<H;y++) for(let x=0;x<W;x++){
    const k=y*W+x,i=k*3;
    const du=(relief[y*W+(x+W-1)%W]-relief[y*W+(x+1)%W])*.5;
    const dv=(relief[((y+H-1)%H)*W+x]-relief[((y+1)%H)*W+x])*.5;
    const scale=127.5/Math.sqrt(1+du*du+dv*dv);
    normals[i]=127.5+du*scale;
    normals[i+1]=127.5+dv*scale;
    normals[i+2]=127.5+scale;
  }
  save(rgb,''); save(normals,'_n');
  if(!rug) save(orm,'_orm');
}
if(rug) {
  for(let y=0;y<H;y++) for(let x=0;x<W;x++) carpet(x,y,y*W+x);
  // Overcast yarn with a diagonal twist and tight loops along the binding.
  const thread=new Uint8ClampedArray(256*1024*3);
  for(let y=0;y<1024;y++) for(let x=0;x<256;x++) {
    const phase=Math.PI*2*(y/16+x/256+.04*Math.sin(y*.19+x*.12));
    const k=(y*256+x)*3;
    const shade=1+.14*Math.sin(phase)+.055*Math.cos(phase*5+x*.49)+noise()*.42;
    thread[k]=136*shade; thread[k+1]=47*shade; thread[k+2]=40*shade;
  }
  save(thread,'_binding',256,1024);
} else boards();
bake();

// Ten 180 mm courses, 0.5 mm per texel. Keep the end joints at the UV
// phase used on the actual plates in room.mesh, including the stagger on
// the larger continuous floors. Values below follow the camera's seams.
function boards() {
  const edges=[[250,218],[793,813],[1353,1428],[1937,2050],[2525,2684]];
  const starts=[798,45,767,45];
  const count=4, width=2592, h=360;
  const scans=[];
  for(let n=0;n<count;n++) {
    // Normalize out the broad pool of light without baking its highlight
    // into the pores. A summed area table retains the fine cross-grain rays.
    const data=new Float32Array(width*h), pitch=width+1;
    const sum=new Float64Array((h+1)*pitch);
    for(let y=0;y<h;y++) {
      let line=0;
      for(let x=0;x<width;x++) {
        const a=starts[n]+x*1.065;
        const seam=j=>mix(...edges[j],a/3669);
        const b=mix(seam(n)+18,seam(n+1)-19,(y+.5)/h);
        const s=5712/3669;
        const value=channel(a*s,b*s,1)*.76+channel(a*s,b*s,0)*.24;
        data[y*width+x]=value;
        line+=value;
        sum[(y+1)*pitch+x+1]=line+sum[y*pitch+x+1];
      }
    }
    for(let y=0;y<h;y++) for(let x=0;x<width;x++) {
      const row=y*width+x;
      const l=Math.max(0,x-125),r=Math.min(width,x+126);
      const a=Math.max(0,y-57),b=Math.min(h,y+58);
      const average=(sum[b*pitch+r]-sum[b*pitch+l]-sum[a*pitch+r]+sum[a*pitch+l])/((r-l)*(b-a));
      data[row]=(data[row]-average)/Math.max(98,average);
    }
    scans.push(data);
  }
  for(let course=0;course<10;course++) {
    const tone=noise()*14;
    const strips=Array.from({length:3},(_,j)=>{
      const sample=scans[(j*3+course+Math.floor(course/3))%count];
      const reverse=noise()>0, flip=noise()>0;
      const start=Math.floor(110+(noise()+.5)*500);
      const scale=.86+(noise()+.5)*.32;
      const wave=noise()*7;
      return (x,y)=>{
        const u=start+Math.floor(scale*x);
        const v=6+y*(h-12)/h+wave*Math.sin(x*.006);
        const iy=Math.floor(v),ix=reverse?width-1-u:u;
        const p=ix+width*(flip?h-1-iy:iy);
        return mix(sample[p],sample[p+(flip?-width:width)],v-iy);
      };
    });
    for(let y=0;y<h;y++) for(let x=0;x<W;x++){
      const k=(course*h+y)*W+x,i=k*3;
      const run=(x+W-Math.round(W*(.37*course%1)))%W;
      const section=run*3/W;
      const t=section%1*W/3;
      let grain=strips[section|0](t,y);
      if(t<90 && section>=1) grain=mix(strips[(section|0)-1](t+W/3,y),grain,t/90);
      const joint=Math.min(y+.5,h-y-.5,1.45*Math.min(run+.5,W-run-.5));
      const groove=Math.exp(-joint*joint*.43);
      const pore=clamp(-grain*4.4);
      const dust=noise();
      const variation=tone+grain*171+dust*5;
      const rim=1-.53*groove;
      rgb[i]=(197+variation)*rim;
      rgb[i+1]=(148+variation*.94)*rim;
      rgb[i+2]=(97+variation*.82)*rim;
      relief[k]=grain*1.12-.13*pore-.86*Math.exp(-joint*.65)+dust*.056;
      orm[i]=255-65*groove-19*pore;
      orm[i+1]=255*(.548+.143*pore+.15*groove+.038*dust-.0014*tone-.135*grain);
      orm[i+2]=0;
    }
  }
}

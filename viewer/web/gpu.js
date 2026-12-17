// Orbit and calibrated cameras. Matrices are column-major, with rigid node transforms.
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const add = (a, b, s = 1) => a.map((v, i) => v + b[i] * s);
const scale = (a, s) => a.map((v) => v * s);

function transform(m, p, w = 1) {
  return [0, 1, 2].map((i) => m[i] * p[0] + m[i + 4] * p[1] + m[i + 8] * p[2] + w * m[i + 12]);
}
function world(parent, { rotation: [x, y, z, w], translation: t }) {
  const cols = [
    [1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)],
    [2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)],
    [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)],
    t,
  ];
  return new Float32Array(
    cols.flatMap((p, i) => {
      const point = Number(i === 3);
      return [...(parent ? transform(parent, p, point) : p), point];
    }),
  );
}

// The viewer samples the same local pivot and axis used in the GLB channels.
// Ping-pong continuously during playback. A stopped clock means authored pose.
function hingePose(node, time) {
  const { axis, pivot, from, to, duration } = node.extras.hinge;
  const phase = 1 - Math.abs(1 - ((time / duration) % 2));
  const half = ((from + phase * (to - from)) * Math.PI) / 360;
  const [a, b, c] = scale(axis, Math.sin(half));
  const d = Math.cos(half);
  const [x, y, z, w] = node.rotation;
  const rotation = [
    w * a + x * d + y * c - z * b,
    w * b - x * c + y * d + z * a,
    w * c + x * b - y * a + z * d,
    w * d - x * a - y * b - z * c,
  ];
  const origin = transform(world(null, node), pivot);
  const moved = transform(world(null, { rotation, translation: [0, 0, 0] }), pivot);
  return { rotation, translation: add(origin, moved, -1) };
}

// Compare loaded model contents, not packet offsets. A skipped revision may
// transfer every resource. Texture indices can shift without changing a finish.
function finishSignature(mat, textures) {
  return JSON.stringify(mat, (key, value) => {
    if (key === 'extras') return undefined;
    if (key.endsWith('Texture') && Number.isInteger(value?.index))
      return { ...value, index: textures?.[value.index] ?? value.index };
    return value;
  });
}

export function changeList(previous, current) {
  if (!previous || previous.lod !== current.lod) return [];
  const before = new Map(previous.parts.map(p => [p.name, p]));
  const edits = [];
  for (const p of current.parts) {
    const old = before.get(p.name), kinds = [];
    if (!old) kinds.push('Added');
    else {
      before.delete(p.name);
      if (old.mesh.key !== p.mesh.key) kinds.push('Geometry');
      if (old.rest.some((v, i) => v !== p.rest[i])) kinds.push('Moved');
      if (old.finish !== p.finish) kinds.push('Finish');
      if (old.motion !== p.motion) kinds.push('Motion');
      if (old.parent?.name !== p.parent?.name) kinds.push('Parent');
    }
    if (kinds.length) edits.push({ name:p.name, kinds, source:p.source });
  }
  for (const p of before.values()) edits.push({ name:p.name, kinds:['Removed'], source:p.source, removed:true });
  return edits;
}

export function scene(info) {
  const finishes = info.materials.map(m => finishSignature(m, info.textures));
  const parts = [],
    seen = new Set();
  const low = [Infinity, Infinity, Infinity],
    high = scale(low, -1);
  function visit(index, parent) {
    if (seen.has(index)) throw Error('Invalid scene hierarchy');
    seen.add(index);
    const node = info.nodes[index],
      matrix = world(parent?.matrix, node);
    const mesh = info.meshes[node.mesh],
      mat = info.materials[mesh.material];
    const corners = Array.from({ length: 8 }, (_, k) => {
      const p = transform(
        matrix,
        mesh.min.map((v, i) => ((k >> i) & 1 ? mesh.max[i] : v)),
      );
      p.forEach((v, i) => {
        low[i] = Math.min(low[i], v);
        high[i] = Math.max(high[i], v);
      });
      return p;
    });
    const center = scale(add(corners[0], corners[7]), 0.5);
    const glass = mat.extensions?.KHR_materials_transmission?.transmissionFactor || 0;
    parts.push({
      id: parts.length + 1,
      name: node.name,
      source: node.extras?.source,
      rest: matrix,
      finish: finishes[mesh.material],
      motion: JSON.stringify([node.extras?.hinge, node.extras?.slide, node.extras?.spinRpm]),
      matrix,
      mesh,
      mat,
      glass,
      corners,
      center,
      parent,
      node,
      quality: node.extras?.quality,
      bottom: Math.min(...corners.map((p) => p[1])),
    });
    const part = parts.at(-1);
    for (const child of node.children || []) visit(child, part);
  }
  info.roots.forEach((i) => visit(i));
  const size = add(high, low, -1),
    span = Math.hypot(...size);
  if (!Number.isFinite(span) || !span) throw Error('Invalid scene bounds');
  function pose(time) {
    for (const part of parts) {
      const node = part.node;
      if (time && node.extras?.slide) {
        const { axis, distance, duration } = node.extras.slide;
        const t = 1 - Math.abs(1 - ((time / duration) % 2));
        const delta = transform(world(null, node), axis, 0);
        part.matrix = world(part.parent?.matrix, {
          rotation: node.rotation, translation: add(node.translation, delta, t * distance),
        });
        continue;
      }
      if (time && node.extras?.hinge) {
        part.matrix = world(part.parent?.matrix, hingePose(node, time));
        continue;
      }
      let rotation = node.rotation;
      if (node.extras?.spinRpm) {
        const a = (time * node.extras.spinRpm * Math.PI) / 60,
          c = Math.cos(a),
          s = Math.sin(a);
        const [x, y, z, w] = rotation;
        rotation = [x * c - z * s, y * c + w * s, z * c + x * s, w * c - y * s];
      }
      part.matrix = world(part.parent?.matrix, { rotation, translation: node.translation });
    }
  }
  return {
    parts,
    shots: info.shots || {},
    strandCount: parts.reduce((n, p) => n + (p.mesh.strands || 0), 0),
    lod: info.lod,
    span,
    size,
    bottom: low[1],
    pose,
    animated: parts.some((p) => p.node.extras?.spinRpm || p.node.extras?.hinge || p.node.extras?.slide),
    center: scale(add(low, high), 0.5),
    opaque: parts.filter((p) => !p.glass).sort((a, b) => a.mesh.material - b.mesh.material),
    glass: parts.filter((p) => p.glass),
    triangles: parts.reduce((n, p) => n + p.mesh.count / 3, 0),
  };
}

// Smooth-wheel utilities can emit the same fractional pixel stream as a
// trackpad. Never change actions mid-gesture based on delta size or frequency.
export class WheelZoom {
  constructor() {
    this.budget = [0.16, 0.16];
    this.at = null;
  }
  ratio({ deltaY, deltaMode, ctrlKey }, now, speed = 100, reverse = false) {
    if (!Number.isFinite(deltaY) || !deltaY || !Number.isFinite(now)) return 1;
    const dt = this.at == null ? 0 : Math.max(0, now - this.at);
    this.at = now;
    // Spend from a separate bucket in each direction so reversing the
    // wheel responds immediately. Drop the excess. Never queue inertia.
    const direction = Number(deltaY > 0);
    this.budget = this.budget.map((b) => Math.min(0.16, b + dt * 0.00165));
    const unit = deltaMode === 1 ? 0.033 : deltaMode === 2 ? 0.11 : ctrlKey ? 0.009 : 0.001;
    const amount = Math.min(Math.abs(deltaY) * unit, 0.13, this.budget[direction]);
    this.budget[direction] -= amount;
    return Math.exp(
      ((reverse ? 1 : -1) * Math.sign(deltaY) * amount * Math.min(200, Math.max(10, speed))) / 100,
    );
  }
}

// Picking and the fragment shader must discard the same side of each section.
export function sectionPlane(model, settings) {
  const axis = settings.sectionAxis ?? 0;
  const sign = settings.reverseCut ? -1 : 1;
  const plane = settings.sectionAt ?? model.center[axis] + ((settings.clip ?? 1) - 0.5) * model.size[axis];
  return {axis, sign, plane};
}

export class Camera {
  constructor() {
    this.yaw = 0.58;
    this.pitch = 0.32;
    this.zoom = 1;
    this.pan = [0, 0];
    this.roll = 0;
  }
  // Cycles uses a horizontal sensor gate, including for portrait shots.
  static fromShot(shot) {
    const c = Camera.fromView({
      position: shot.position, target: shot.target, up: shot.up ?? [0, 1, 0],
      light: shot.lights?.[0]?.offset,
    });
    const w = shot.width ?? 1024, h = shot.height ?? w;
    c.width = c.distance * (shot.sensor ?? 36) / (shot.lens ?? 60);
    c.height = c.width * h / w;
    c.frame = [Math.max(w, h), 0, 0, w, h];
    return c;
  }
  // Match camera::View in the compiler. Crop coordinates refer to the full
  // square, even for an off-centre inspection image. Zoom changes focal length
  // at a fixed eye point so a calibrated perspective stays registered.
  static fromView(view) {
    if (!view || typeof view !== 'object') throw Error('Choose a saved Meshwright camera JSON file.');
    const {
      position,
      target,
      up = [0, 1, 0],
      width = 900,
      projection = 'perspective',
      fov = 45,
      span = 1,
      crop = [0, 0, width, width],
      exposure = 0,
      light = [-0.65, 1.3, 0.8],
    } = view;
    const vector = (v) => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);
    if (![position, target, up, light].every(vector) || !Math.hypot(...light))
      throw Error('Camera needs position, target, up and a nonzero light direction.');
    if (
      !['perspective', 'orthographic'].includes(projection) ||
      ![fov, span, exposure].every(Number.isFinite) ||
      fov < 1 ||
      fov > 170 ||
      span <= 0 ||
      Math.abs(exposure) > 16
    )
      throw Error('Check camera projection, FOV, span and exposure.');
    if (
      !Number.isInteger(width) ||
      width < 64 ||
      width > 1536 ||
      !Array.isArray(crop) ||
      crop.length !== 4 ||
      !crop.every(Number.isInteger)
    )
      throw Error('Camera width must be 64–1536 px. Crop uses [left, top, width, height].');
    const [left, top, w, h] = crop;
    if (left < 0 || top < 0 || w < 1 || h < 1 || left + w > width || top + h > width)
      throw Error('Camera crop must fit inside the full frame.');
    const c = new Camera(),
      d = add(position, target, -1);
    c.distance = Math.hypot(...d);
    if (!Number.isFinite(c.distance) || c.distance < 1e-6)
      throw Error('Camera position and target must differ.');
    c.target = [...target];
    c.yaw = Math.atan2(d[0], d[2]);
    c.pitch = Math.atan2(d[1], Math.hypot(d[0], d[2]));
    const [right, vertical] = c.axes();
    const a = dot(up, right),
      b = dot(up, vertical);
    if (Math.hypot(a, b) < 1e-10 * Math.hypot(...up) || !Math.hypot(a, b))
      throw Error('Camera up must be nonparallel to the viewing direction.');
    c.roll = Math.atan2(-a, b);
    c.perspective = projection === 'perspective';
    const extent = c.perspective ? 2 * c.distance * Math.tan((fov * Math.PI) / 360) : span;
    c.width = (extent * w) / width;
    c.height = (extent * h) / width;
    c.pan = [(width - 2 * left - w) / w, (2 * top + h - width) / h];
    c.frame = [width, ...crop];
    c.key = [...light];
    return c;
  }
  axes() {
    const s = Math.sin(this.yaw),
      c = Math.cos(this.yaw),
      u = Math.cos(this.pitch),
      v = Math.sin(this.pitch);
    const x = [c, 0, -s],
      y = [-s * v, u, -c * v],
      z = [s * u, v, c * u];
    if (!this.roll) return [x, y, z];
    const a = Math.cos(this.roll),
      b = Math.sin(this.roll);
    return [add(scale(x, a), y, b), add(scale(y, a), x, -b), z];
  }
  fit(model, part) {
    this.distance = this.frame = this.key = undefined;
    this.roll = 0;
    const [x, y] = this.axes();
    this.target = part?.center || model.center;
    let dx = 0,
      dy = 0;
    for (const p of part ? [part] : model.parts)
      for (const corner of p.corners) {
        const q = add(corner, this.target, -1);
        dx = Math.max(dx, Math.abs(dot(q, x)));
        dy = Math.max(dy, Math.abs(dot(q, y)));
      }
    this.width = dx * 2.35;
    this.height = dy * 2.35;
    this.pan = [0, 0];
    this.zoom = 1;
  }
  magnify(ratio) {
    // The projected orbit target stays at pan, including for a cropped view.
    if (Number.isFinite(ratio) && ratio > 0) this.zoom = Math.min(8, Math.max(0.25, this.zoom * ratio));
  }
  projection(model, aspect) {
    const [x, y, z] = this.axes();
    const s = (2 * this.zoom) / Math.max(this.width / aspect, this.height);
    const depth = model.span + Math.hypot(...add(this.target, model.center, -1));
    const dist =
      this.distance ??
      (this.perspective ? Math.max(depth * 0.61, 1 / (Math.tan(Math.PI / 8) * s * 0.5)) : 2 * depth);
    this.eye = add(this.target, z, dist);
    // Keep useful depth precision without clipping an imported closeup.
    const nearest = dist - dot(z, add(model.center, this.target, -1)) - model.span * 0.501;
    // Animated nodes can move outside their rest bounds. Use the same depth
    // range as orbit playback for saved views, including close-ups inside a room.
    const near = this.distance && !model.animated
        ? Math.max(dist * 1e-5, nearest)
        : Math.max(0.000001, Math.min(depth, dist) * 0.01, model.animated ? 0 : nearest),
      far = dist + 2 * depth;
    const rows = [scale(x, s / aspect), scale(y, s), scale(z, -0.85 / depth)];
    return new Float32Array(
      [0, 1, 2, 3].flatMap((i) => {
        const d = (r) => (i < 3 ? r[i] : -dot(r, this.target));
        const w = this.perspective ? Number(i === 3) - d(z) / dist : Number(i === 3);
        const clip = this.perspective
          ? ((far + near) * w - (Number(i === 3) * 2 * near * far) / dist) / (far - near)
          : d(rows[2]);
        return [d(rows[0]) + w * this.pan[0], d(rows[1]) + w * this.pan[1], clip, w];
      }),
    );
  }
}
// Flatten an AABB tree in preorder. Each node stores its escape index so
// secondary rays can skip whole subtrees without a stack in the shader.
// Build off the main thread only on entry into Photography.
export function buildTree(tris) {
  const count = tris.length / 12;
  if (!count) return null;
  let cursor = 0;
  const nodes = [];
  const ids = Uint32Array.from({ length: count }, (_, i) => i * 12);
  function split(lo, hi, depth) {
    const min = [Infinity, Infinity, Infinity],
      max = [-Infinity, -Infinity, -Infinity];
    for (let i = lo; i < hi; i++) {
      const o = ids[i];
      for (let d = 0; d < 3; d++) {
        min[d] = Math.min(min[d], tris[o + d], tris[o + d + 4], tris[o + d + 8]);
        max[d] = Math.max(max[d], tris[o + d], tris[o + d + 4], tris[o + d + 8]);
      }
    }
    const here = cursor;
    cursor += 2;
    const leaf = hi - lo <= 6;
    if (leaf) cursor += 3 * (hi - lo);
    else {
      const span = add(max, min, -1),
        d = span.indexOf(Math.max(...span));
      const pivot = (min[d] + max[d]) * 1.5;
      let mid = lo;
      if (depth < 26)
        for (let i = lo; i < hi; i++) {
          const k = ids[i] + d;
          if (tris[k] + tris[k + 4] + tris[k + 8] < pivot) {
            const tmp = ids[i];
            ids[i] = ids[mid];
            ids[mid++] = tmp;
          }
        }
      if (mid === lo || mid === hi) mid = (lo + hi) >> 1;
      split(lo, mid, depth + 1);
      split(mid, hi, depth + 1);
    }
    nodes.push({ here, min, max, end: cursor, lo, hi: leaf ? hi : lo });
  }
  split(0, count, 0);
  const buffer = new Float32Array(Math.ceil(cursor / 2048) * 2048 * 4);
  for (const { here, min, max, end, lo, hi } of nodes) {
    buffer.set([...min, end, ...max, hi - lo], here * 4);
    for (let i = lo; i < hi; i++) {
      const o = ids[i];
      buffer.set(tris.subarray(o, o + 12), here * 4 + 8 + 12 * (i - lo));
    }
  }
  return buffer;
}
if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope) {
  self.onmessage = (e) => {
    const tree = buildTree(e.data);
    self.postMessage(tree, tree ? [tree.buffer] : []);
  };
}

const traceCode = `
uniform highp sampler2D bvh;
uniform float span, seed;
uniform bool tracing;
vec4 atNode(int i){return texelFetch(bvh,ivec2(i%2048,i/2048),0);}
float rand(inout uint x){
  x^=x<<13; x^=x>>17; x^=x<<5;
  return float(x)*2.3283064e-10;
}
vec3 cosineRay(vec3 n,inout uint x){
  float a=6.283185*rand(x), r=sqrt(rand(x));
  vec3 u=normalize(cross(n,abs(n.y)<.9?vec3(0,1,0):vec3(1,0,0)));
  return normalize(u*(cos(a)*r)+cross(n,u)*(sin(a)*r)+n*sqrt(1.-r*r));
}
bool trace(vec3 o,vec3 r,out vec3 albedo,out vec3 normal,out float dist){
  vec3 inv=1./(r+vec3(1.e-12));
  int k=0,end=int(atNode(0).w);
  dist=span*5.;
  bool hit=false;
  while(k<end){
    vec4 low=atNode(k),high=atNode(k+1);
    vec3 a=(low.xyz-o)*inv,b=(high.xyz-o)*inv;
    vec3 lo=min(a,b),hi=max(a,b);
    if(max(0.,max(lo.x,max(lo.y,lo.z)))>min(dist,min(hi.x,min(hi.y,hi.z)))){
      k=int(low.w); continue;
    }
    k+=2;
    for(int i=0;i<int(high.w);i++){
      vec4 v0=atNode(k),v1=atNode(k+1),v2=atNode(k+2);
      k+=3;
      vec3 e=v1.xyz-v0.xyz,f=v2.xyz-v0.xyz,p=cross(r,f),s=o-v0.xyz;
      float det=dot(e,p);
      if(abs(det)<1.e-15) continue;
      float u=dot(s,p)/det;
      if(u<0. || u>1.) continue;
      vec3 q=cross(s,e);
      float v=dot(r,q)/det, t=dot(f,q)/det;
      if(v<0. || v+u>1. || t<=span*1.e-6 || t>=dist) continue;
      dist=t;
      hit=true;
      normal=normalize(cross(e,f))*sign(det);
      albedo=vec3(v0.w,v1.w,v2.w);
    }
  }
  return hit;
}
// Two stochastic bounces from the rasterized primary hit. The secondary
// surface uses a diffuse proxy. Environment radiance is evaluated on escape.
vec3 path(vec3 o,vec3 r,float footprint,inout uint x){
  vec3 throughput=vec3(1.);
  for(int bounce=0;bounce<2;bounce++){
    vec3 c,n;float t;
    if(!trace(o,r,c,n,t))return throughput*environment(r,bounce==0?footprint:.4);
    throughput*=c;
    o+=r*t+n*span*1.e-5;
    r=cosineRay(n,x);
  }
  return throughput*environment(r,.55);
}
`;
const vertex = `#version 300 es
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv0;
layout(location=3) in vec3 color;
layout(location=4) in vec4 tangent;
layout(location=5) in vec2 lightUV;
layout(location=6) in float roughness;
out float fieldRough;
uniform mat4 projection, model;
out vec3 N, dust, pos;
out vec2 uv, atlas;
out vec4 T;
void main(){
  pos=(model*vec4(position,1.)).xyz;
  gl_Position=projection*vec4(pos,1.);
  N=mat3(model)*normal;
  T=vec4(mat3(model)*tangent.xyz,tangent.w);
  uv=uv0; atlas=lightUV;
  fieldRough=roughness;
  dust=color;
}`;

const shadowCode = `
uniform mat4 lightMatrix;
uniform highp sampler2D shadows;
float shade(vec3 pos,float bias) {
  vec3 p=(lightMatrix*vec4(pos,1.)).xyz*.5+.5;
  if(any(greaterThan(abs(p.xy-.5),vec2(.498))))return 1.;
  // Estimate penumbra from the separation of caster and receiver in our
  // orthographic light volume. Keep the kernel tight where surfaces meet.
  vec2 texel=1./vec2(textureSize(shadows,0));
  float gap=0.,blockers=0.;
  float phase=seed*2.399963;
  for(int i=0;i<6;i++){
    float a=phase+float(i)*2.399963;
    vec2 d=vec2(cos(a),sin(a))*float(i);
    float dz=p.z-texture(shadows,p.xy+texel*d).r;
    if(dz>bias){gap+=dz;blockers++;}
  }
  float radius=clamp(gap/max(1.,blockers)*lightRadius*2.26,.75*texel.x,.014);
  float lit=0.;
  for(int i=0;i<12;i++){
    float a=phase+float(i)*2.399963;
    float r=radius*sqrt((float(i)+.5)/12.);
    vec2 q=p.xy+vec2(cos(a),sin(a))*r;
    lit+=step(p.z-bias-min(.002,.25*r),texture(shadows,q).r);
  }
  return lit/12.;
}
`;

// Split-sum image-based lighting. Bake the directional GGX convolution once
// per environment, and the view-dependent Fresnel/visibility terms once per
// context. Rotation, camera motion and material edits only need texture reads.
const reflectionLevels = 6;
const panorama = `
const float PI=3.14159265;
vec2 panoramaUV(vec3 r){
  return vec2(atan(r.z,r.x==0.?1.e-8:r.x)/(2.*PI)+.5,acos(clamp(r.y,-1.,1.))/PI);
}
`;
const prefilter = `#version 300 es
precision highp float;
precision highp int;
in vec2 uv;
out vec4 pixel;
uniform highp sampler2D source;
uniform int preset, samples;
uniform float rough, scale;
${panorama}
vec3 sky(vec3 d){
  if(preset==1){
    vec3 horizon=mix(vec3(.18,.15,.12),vec3(.95,1.05,1.22),smoothstep(-.16,.11,d.y));
    return mix(horizon,vec3(.23,.44,.84),max(d.y,0.))+
      vec3(9.,7.,5.)*smoothstep(.994,.999,dot(d,normalize(vec3(-.5,.9,.52))));
  }
  // Fixed-size light cards. Their solid angle remains constant as materials roughen.
  float strip=(1.-smoothstep(.09,.13,abs(d.y-.24)))*smoothstep(.62,.85,abs(d.x));
  float rim=(1.-smoothstep(.055,.11,abs(d.z+.55)))*smoothstep(.05,.4,d.y);
  if(preset==2)return vec3(.022,.028,.04)+vec3(1.,1.6,3.)*strip+vec3(3.5,1.8,.85)*rim;
  vec3 room=mix(vec3(.12,.13,.15),vec3(.51,.54,.59),smoothstep(-.55,.86,d.y));
  float box=1.-smoothstep(.26,.39,length(vec2(d.x+.46,d.z-.38)*vec2(.72,1.6)));
  return room+1.25*strip+1.35*rim+2.6*box*smoothstep(.0,.4,d.y);
}
vec3 halfVector(int i,float a2){
  // Low discrepancy spiral, sampled in GGX projected area.
  float x=(float(i)+.5)/float(samples), phi=float(i)*2.39996323;
  float z=sqrt((1.-x)/(1.+(a2-1.)*x));
  return vec3(vec2(cos(phi),sin(phi))*sqrt(max(0.,1.-z*z)),z);
}
vec2 integrate(float nv,float a2){
  vec3 v=vec3(sqrt(1.-nv*nv),0.,nv);
  float gv=sqrt(a2+(1.-a2)*nv*nv);
  vec2 result=vec2(0.);
  for(int i=0;i<samples;i++){
    vec3 h=halfVector(i,a2);
    float vh=max(0.,dot(v,h)), nl=2.*vh*h.z-nv;
    if(nl<=0.)continue;
    float gl=sqrt(a2+(1.-a2)*nl*nl);
    float weight=2.*nl*vh/(h.z*(nl*gv+nv*gl));
    float f=pow(clamp(1.-vh,0.,1.),5.);
    result+=weight*vec2(1.-f,f);
  }
  return result/float(samples);
}
void main(){
  if(preset==-2){
    pixel=vec4(integrate(uv.x,pow(uv.y,4.)),0.,1.);
    return;
  }
  float phi=(uv.x-.5)*2.*PI, theta=uv.y*PI;
  vec3 n=vec3(cos(phi)*sin(theta),cos(theta),sin(phi)*sin(theta));
  if(preset>=0){pixel=vec4(sky(n)*scale,1.);return;}
  if(rough==0.){pixel=vec4(texture(source,uv).rgb*scale,1.);return;}
  vec3 t=vec3(-sin(phi),0.,cos(phi)),b=cross(n,t);
  vec2 size=vec2(textureSize(source,0));
  float a2=pow(rough,4.);
  vec4 sum=vec4(0.);
  for(int i=0;i<samples;i++){
    vec3 h=halfVector(i,a2);
    float nl=2.*h.z*h.z-1.;
    if(nl<=0.)continue;
    vec3 l=2.*h.z*(t*h.x+b*h.y)+n*nl;
    // Match sample solid angle to the latitude-dependent texel footprint.
    float d=1.+(a2-1.)*h.z*h.z;
    float pdf=a2/(4.*PI*d*d);
    float area=2.*PI*PI*max(.001,length(l.xz))/(size.x*size.y);
    float lod=max(0.,-.5*log2(float(samples)*pdf*area));
    sum+=vec4(textureLod(source,panoramaUV(l),lod).rgb,1.)*nl;
  }
  // At roughness 1 the GGX PDF is constant, giving cosine irradiance / pi.
  pixel=vec4(sum.rgb*(scale/sum.w),1.);
}`;

const fragment = `#version 300 es
precision highp float;
precision highp int;
in vec3 N,dust,pos;
in float fieldRough;
in vec4 T;
in vec2 uv, atlas;
uniform sampler2D baseMap,maskMap,normalMap,glowMap,coatMap,backplate;
uniform highp sampler2D radiance,brdf;
uniform float radianceRange,lightRadius,keyPower;
uniform sampler2D coatStrength,coatFinish;
${panorama}
uniform vec3 view,base,pick,eye,key;
uniform vec4 surface,emission,optics,volume,finish,sheen;
uniform mat4 projection;
uniform float angle,clipAt,floorY;
uniform vec3 clipNormal;
uniform int mode;
uniform bool perspective;
out vec4 pixel;
float sat(float f){return clamp(f,0.,1.);}
vec3 environment(vec3 r,float rough){
  r.xz=mat2(cos(angle),sin(angle),-sin(angle),cos(angle))*r.xz;
  return textureLod(radiance,panoramaUV(r),pow(clamp(rough,0.,1.),1./1.32)*${reflectionLevels - 1}.).rgb*radianceRange;
}
vec3 envBRDF(vec3 f0,float nv,float rough){
  vec2 ab=texture(brdf,vec2(nv,rough)).rg;
  return clamp(f0*ab.x+ab.y,0.,1.);
}
float filteredRoughness(vec3 n,float rough){
  vec3 x=dFdx(n),y=dFdy(n);
  // Box-filtered normal variance across the pixel's footprint.
  float variance=(dot(x,x)+dot(y,y))/12.;
  return sqrt(sqrt(min(1.,pow(rough,4.)+min(.012,variance))));
}
vec3 safeTangent(vec3 n,vec3 t){
  t-=n*dot(t,n);
  if(dot(t,t)<1.e-8)t=cross(n,abs(n.y)<.9?vec3(0,1,0):vec3(1,0,0));
  return normalize(t);
}
${traceCode}
${shadowCode}
vec3 fresnel(vec3 f,float v){ return f+(1.-f)*pow(1.-sat(v),5.); }
vec3 mapped(vec3 n,vec3 t,vec3 b,vec3 m,float strength){
  m=m*2.-1.;
  return strength==0.?n:normalize(n*m.z+(t*m.x+b*m.y)*strength);
}
// Anisotropic Trowbridge-Reitz distribution with correlated Smith masking.
float ggx(vec3 n,vec3 t,vec3 b,vec3 v,vec3 l,float rough,float anis){
  vec3 h=normalize(v+l);
  float a=max(.003,rough*rough);
  vec2 axes=vec2(mix(a,1.,anis*anis),a);
  float nv=max(.0001,dot(n,v)),nl=max(.0001,dot(n,l));
  vec2 q=vec2(dot(t,h),dot(b,h))/axes;
  float m=dot(q,q)+dot(n,h)*dot(n,h);
  float D=1./(3.141593*axes.x*axes.y*m*m);
  float gv=length(vec3(axes*vec2(dot(t,v),dot(b,v)),nv));
  float gl=length(vec3(axes*vec2(dot(t,l),dot(b,l)),nl));
  return D*.5/max(.0001,nl*gv+nv*gl);
}
// The projected light disk adds variance to the GGX slope distribution.
// Zero source radius preserves the authored lobe, including the clear coat.
float diskRoughness(float rough){
  float slope=rough*rough;
  return sqrt(min(1.,length(vec2(slope,lightRadius*.5))));
}
void main(){
  vec4 albedo=texture(baseMap,uv);
  if(albedo.a<emission.w || dot(pos,clipNormal)>clipAt) discard;
  if(mode==20){
    // Seen from below, the first opaque fragment is closest to the floor.
    float height=max(0.,(pos.y-floorY)/span);
    pixel=vec4(exp(-height*vec3(240.,60.,14.)),1.);
    return;
  }
  if(mode==19){
    // Separate contact, middle and distant casters in the shadow color target.
    float height=max(0.,(pos.y-floorY)/span);
    float mid=smoothstep(.005,.065,height), farWeight=smoothstep(.065,.25,height);
    pixel=vec4(1.-mid,mid-farWeight,farWeight,1.);
    return;
  }
  if(mode==4 || mode==13 || mode==17){pixel=vec4(pick,1.);return;}
  if(mode==3){pixel=vec4(.11,.18,.26,1.);return;}
  vec3 v=perspective?normalize(eye-pos):view;
  vec3 g=normalize(N);
  vec3 t=safeTangent(g,T.xyz),b=cross(g,t)*(T.w<0.?-1.:1.);
  vec3 n=mapped(g,t,b,texture(normalMap,uv).rgb,surface.z);
  vec3 coat=mapped(g,t,b,texture(coatMap,uv).rgb,finish.w);
  if(!gl_FrontFacing){n=-n;g=-g;coat=-coat;}
  vec3 orm=texture(maskMap,uv).rgb;
  float ao=mix(1.,orm.r,surface.w);
  float metal=orm.b*surface.x,rough=surface.y<0.?fieldRough:orm.g*surface.y;
  vec3 c=base*albedo.rgb*dust, glow=emission.rgb*texture(glowMap,uv).rgb;
  if(mode==2){pixel=vec4(n*.5+.5,1.);return;}
  if(mode==5){
    vec3 r=reflect(-v,g);
    float band=smoothstep(-.14,.14,sin(40.*dot(r,vec3(cos(angle),sin(angle),.32))));
    pixel=vec4(vec3(.07+.9*band),1.);return;
  }
  if(mode==6){
    float curvature=span*length(fwidth(g))/max(length(fwidth(pos)),1.e-7);
    pixel=vec4(mix(vec3(.08,.2,.42),vec3(1.,.51,.1),sat(log2(curvature+1.)/6.)),1.);return;
  }
  if(mode==7||mode==18){
    if(mode==18 && all(equal(atlas,vec2(0.)))){pixel=vec4(.34,.36,.38,1.);return;}
    float checker=mod(dot(floor(mode==7?uv*8.:atlas*24.),vec2(1.)),2.);
    pixel=vec4(mix(vec3(.23,.48,.58),vec3(.91,.97,.99),checker),1.);return;
  }
  if(mode==8){pixel=vec4(pow(c,vec3(.4545)),1.);return;}
  if(mode>=9 && mode<=11){pixel=vec4(vec3(mode==9?rough:mode==10?metal:ao),1.);return;}
  if(mode==12){pixel=vec4(glow,1.);return;}
  if(mode==14){pixel=vec4(.12,.14,.17,1.);return;}
  if(mode==1 || mode==15 || mode==16){
    n=g; c=vec3(mode==16?.018:.62);metal=0.;rough=mode==16?.085:.64;glow=vec3(0.);ao=1.;
  }
  float anis=mode==0?finish.y:0.;
  float ior=mode==0?finish.x:1.5;
  float nv=sat(dot(n,v)),nl=sat(dot(n,key));
  float vis=shade(pos,.00015+.00048*(1.-sat(dot(g,key))));
  vec3 axis=t*cos(finish.z)+b*sin(finish.z);
  vec3 bitan=safeTangent(n,cross(n,axis));
  axis=cross(bitan,n);
  // Broaden sub-pixel highlights by the local normal variance.
  rough=filteredRoughness(n,max(.018,rough));
  float coatAmount=optics.y*texture(coatStrength,uv).r;
  float coatRough=filteredRoughness(coat,optics.z*texture(coatFinish,uv).g);
  float dielectric=(ior-1.)/(ior+1.);
  vec3 f0=mix(vec3(dielectric*dielectric),c,metal);
  vec3 h=normalize(v+key);
  vec3 F=fresnel(f0,dot(h,v));
  vec3 bent=mix(n,normalize(n+axis*dot(axis,v)),anis*(1.-rough)*.6);
  vec3 r=reflect(-v,normalize(bent));
  float spread=mix(rough,1.,anis*anis*.4);
  vec3 reflected=environment(r,spread);
  if(anis>.01){
    // Filter the long axis separately, preserving contrast across the grain.
    vec3 lobe=axis*(anis*anis*.42);
    reflected=.48*environment(r,rough)+.26*(
      environment(normalize(r-lobe),spread)+environment(normalize(r+lobe),spread));
  }
  vec3 indirect=environment(n,1.);
  if(tracing && mode==0) {
    uint state=(uint(gl_FragCoord.x)*1973u+uint(gl_FragCoord.y)*9277u+uint(seed)*26699u)|1u;
    vec3 o=pos+g*span*.00001;
    vec3 dir=cosineRay(n,state);
    indirect=path(o,dir,.32,state);
    vec3 glossy=normalize(mix(r,cosineRay(r,state),spread*spread));
    reflected=path(o,glossy,spread*.5,state);
  }
  // Diffuse and specular share the incident energy. AO only affects indirect light.
  vec3 envF=envBRDF(f0,nv,spread);
  vec3 diffuse=c*(1.-metal)*((1.-envF)*indirect*ao+(1.-F)*nl*vis*keyPower);
  float keyRough=diskRoughness(rough);
  vec3 specular=reflected*envF*ao+
    F*ggx(n,axis,bitan,v,key,min(keyRough,1.),anis)*vis*nl*(keyPower*PI);
  if(mode==0 && optics.x>0.){
    vec3 ray=refract(-v,n,1./max(ior,1.));
    vec4 to=projection*vec4(pos+ray*volume.w/max(.15,abs(dot(ray,n))),1.);
    vec2 p=to.xy/to.w*.5+.5;
    vec4 behind=texture(backplate,clamp(p,.001,.999));
    if(any(greaterThan(abs(p-.5),vec2(.5))))behind.a=0.;
    // If the refracted ray leaves the viewport, sample the same backdrop
    // seen by the camera. The HDR room is used for reflected rays.
    vec3 backdrop=mix(vec3(.46,.51,.58),vec3(.87,.9,.95),sat(p.y));
    // Thick curved glass also redirects light from the surrounding room.
    float turn=smoothstep(.0,.08,volume.w/span)*(1.-nv*nv);
    vec3 through=mix(mix(backdrop,environment(ray,rough),turn),behind.rgb,behind.a);
    through*=pow(max(volume.rgb,vec3(.001)),vec3(1./max(.15,nv)));
    diffuse=mix(diffuse,through*(1.-envF)*mix(c,vec3(1.),.85),optics.x);
  }
  vec3 rgb=diffuse+specular;
  if(mode==0){
    // Soft grazing response of cloth fibres, lit by the same panorama.
    float velvet=pow(1.-nv,1.+3.*sheen.w);
    rgb=mix(rgb,indirect*ao+vec3(nl*vis*keyPower),sheen.rgb*velvet);
    if(coatAmount>0.){
      float cv=sat(dot(coat,v)),cl=sat(dot(coat,key));
      vec3 coatF=envBRDF(vec3(.04),cv,coatRough);
      vec3 layer=environment(reflect(-v,coat),coatRough)*coatF*ao;
      vec3 ct=safeTangent(coat,t);
      layer+=fresnel(vec3(.04),dot(h,v))*ggx(coat,ct,cross(coat,ct),v,key,
        diskRoughness(coatRough),0.)*cl*vis*(keyPower*PI);
      rgb=rgb*(1.-coatF*coatAmount)+layer*coatAmount;
    }
  }
  rgb+=glow;
  if(optics.w>1.5){
    vec3 tint=optics.w>2.5?vec3(.03,.38,1.):vec3(1.,.04,.01);
    rgb=mix(rgb,tint,.64);
  } else rgb=mix(rgb,vec3(.05,.46,1.),optics.w*(.14+.4*(1.-nv)));
  pixel=vec4(rgb,1.);
}`;

const screenVertex = `#version 300 es
out vec2 uv;
void main(){
  uv=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
  gl_Position=vec4(uv*2.-1.,0.,1.);
}`;

const post = `#version 300 es
precision highp float;
in vec2 uv;
out vec4 pixel;
uniform highp sampler2D colorMap,depthMap,history,groundMap,contactMap;
uniform mat4 contactMatrix;
uniform float occlusion,shadowStrength;
uniform float exposure,weight,phase,floorY,span;
uniform mat4 inverseView;
uniform bool present,lit,seams;
uniform mat4 lightMatrix;
float groundContact(vec3 ground){
  vec2 p=(contactMatrix*vec4(ground,1.)).xy*.5+.5;
  if(any(greaterThan(abs(p-.5),vec2(.5))))return 0.;
  return .34*textureLod(contactMap,p,2.1).r+.20*textureLod(contactMap,p,4.0).g+
         .14*textureLod(contactMap,p,5.6).b;
}
float groundShadow(vec3 ground){
  vec2 p=(lightMatrix*vec4(ground,1.)).xy*.5+.5;
  if(any(greaterThan(abs(p-.5),vec2(.5))))return 0.;
  // The farther a caster is from the floor, the broader its penumbra.
  float tight=textureLod(groundMap,p,2.4).r;
  float mid=textureLod(groundMap,p,4.7).g;
  vec2 d=vec2(.016,0.);
  float soft=textureLod(groundMap,p+d,6.).b+textureLod(groundMap,p-d,6.).b+
    textureLod(groundMap,p+d.yx,6.).b+textureLod(groundMap,p-d.yx,6.).b;
  return min(.32,.30*tight+.19*mid+.026*soft);
}
vec3 unproject(vec2 p,float d){
  vec4 q=inverseView*vec4(p*2.-1.,d*2.-1.,1.);
  return q.xyz/q.w;
}
vec3 tone(vec3 x){
  x*=exp2(exposure)*.85;
  return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.);
}
// During interaction there is no subpixel history. Smooth staircase corners
// along the local edge without blurring straight strokes or the inspection passes.
vec3 smoothEdge(vec3 c){
  vec2 stepUV=1./vec2(textureSize(colorMap,0));
  vec3 left=texture(colorMap,uv-vec2(stepUV.x,0.)).rgb;
  vec3 right=texture(colorMap,uv+vec2(stepUV.x,0.)).rgb;
  vec3 down=texture(colorMap,uv-vec2(0.,stepUV.y)).rgb;
  vec3 up=texture(colorMap,uv+vec2(0.,stepUV.y)).rgb;
  const vec3 luma=vec3(.2126,.7152,.0722);
  vec2 gradient=abs(vec2(dot(left-right,luma),dot(up-down,luma)));
  float corner=smoothstep(.02,.12,min(gradient.x,gradient.y));
  // Weight taps along the edge more than taps perpendicular to it.
  vec2 w=gradient.yx/max(.0001,gradient.x+gradient.y);
  return mix(c,.5*((left+right)*w.x+(up+down)*w.y),.46*corner);
}
vec3 srgb(vec3 x){
  return mix(12.92*x,1.055*pow(max(x,vec3(0.)),vec3(1./2.4))-.055,step(.0031308,x));
}
void main(){
  vec4 color=texture(colorMap,uv);
  if(present){
    if(lit && weight==1.)color.rgb=smoothEdge(color.rgb);
    pixel=lit?vec4(srgb(color.rgb),1.):color;
    return;
  }
  float depth=texture(depthMap,uv).r;
  vec3 bg=mix(vec3(.77,.8,.84),vec3(.95,.96,.975),smoothstep(0.,.85,uv.y));
  vec3 pos=unproject(uv,depth);
  vec3 n=normalize(cross(dFdx(pos),dFdy(pos)));
  float pixelSpan=max(length(unproject(uv+vec2(1./float(textureSize(depthMap,0).x),0.),depth)-pos),span*1.e-7);
  if(depth==1.){
    if(lit){
      vec3 a=unproject(uv,0.),ray=normalize(pos-a);
      if(ray.y<-.01){
        vec3 ground=a+ray*((floorY-a.y)/ray.y);
        float shade=groundShadow(ground)*min(1.,shadowStrength)+groundContact(ground)*occlusion;
        bg*=1.-min(.82,shade)*smoothstep(.005,.14,-ray.y);
      }
    }
    color=vec4(lit?pow((bg+.055)/1.055,vec3(2.4)):bg,1.);
  } else if(seams) {
    vec2 delta=1./vec2(textureSize(colorMap,0));
    vec3 other=texture(colorMap,uv+vec2(delta.x,0.)).rgb;
    float edge=max(distance(color.rgb,other),distance(color.rgb,texture(colorMap,uv+vec2(0.,delta.y)).rgb));
    color=vec4(mix(vec3(.68,.75,.80)*(.73+.27*abs(n.y)),vec3(.04,.16,.22),step(.001,edge)),1.);
  } else if(lit) {
    // Two radii share a spiral. Sample on actual texel centers so a flat
    // sloped surface does not shadow itself when zoomed into a detail.
    float nearOcc=0.,farOcc=0.;
    vec2 size=vec2(textureSize(depthMap,0));
    float reach=clamp(.067*span/pixelSpan,8.,80.);
    for(int i=0;i<20;i++){
      float a=float(i)*2.399963+phase;
      float t=(float(i)+.5)/20.;
      vec2 p=(floor(uv*size+vec2(cos(a),sin(a))*(1.3+t*t*reach))+.5)/size;
      float z=texture(depthMap,p).r;
      if(z>=1. || any(greaterThan(abs(p-.5),vec2(.5))))continue;
      vec3 d=unproject(p,z)-pos;
      float len=max(length(d),.001*pixelSpan);
      float facing=max(0.,dot(n,d)/len-.06);
      nearOcc+=facing*(1.-smoothstep(.001,.013,len/span));
      farOcc+=facing*(1.-smoothstep(.015,.115,len/span));
    }
    float visibility=exp(-occlusion*(nearOcc*.21+farOcc*.16));
    color=vec4(tone(color.rgb*max(.20,visibility)),1.);
  }
  pixel=weight==1.?color:mix(texture(history,uv),color,weight);
}`;
// Radiance RGBE scanlines, conventional top-down equirectangular orientation.
export function readHDR(bytes) {
  const match = /^#\?(?:RADIANCE|RGBE)[\s\S]*?\n-Y (\d+) \+X (\d+)\r?\n/.exec(
    new TextDecoder('latin1').decode(bytes.subarray(0, 4096)),
  );
  if (!match) throw Error('Expected a Radiance .hdr panorama (-Y +X)');
  const h = Number(match[1]),
    w = Number(match[2]);
  if (!w || !h || w * h > 16777216) throw Error('Use an HDR panorama up to 16 megapixels');
  let i = match[0].length;
  const rgba = new Float32Array(w * h * 4),
    row = new Uint8Array(4 * w);
  for (let y = 0; y < h; y++) {
    if (bytes[i] === 2 && bytes[i + 1] === 2 && ((bytes[i + 2] << 8) | bytes[i + 3]) === w) {
      i += 4;
      for (let j = 0; j < w * 4;) {
        const code = bytes[i++],
          n = code > 128 ? code - 128 : code;
        if (!n || j + n > w * 4) throw Error('Invalid HDR scanline');
        if (code > 128) row.fill(bytes[i++], j, j + n);
        else {
          row.set(bytes.subarray(i, i + n), j);
          i += n;
        }
        j += n;
      }
    } else {
      for (let x = 0; x < w; x++) for (let c = 0; c < 4; c++) row[c * w + x] = bytes[i++];
    }
    if (i > bytes.length) throw Error('Truncated HDR image');
    for (let x = 0; x < w; x++) {
      const factor = 2 ** (row[3 * w + x] - 136),
        start = 4 * (y * w + x);
      for (let c = 0; c < 3; c++) rgba[start + c] = row[c * w + x] * factor;
      rgba[start + 3] = 1;
    }
  }
  return { w, h, rgba };
}

export function balancePanorama(rgba, preset, w, h) {
  const scale = preset === 0 ? 0.62 : 1.08;
  for (let i = 0; i < rgba.length; i += 4) {
    // Roll off the top stops without clipping separate colour channels.
    const peak = Math.max(rgba[i], rgba[i + 1], rgba[i + 2]) * scale;
    const gain = scale / (1 + peak / 48);
    // A bounce card opposite the studio key keeps dark faces readable.
    const latitude = Math.floor(i / (w * 4)) / h;
    const longitude = ((i / 4) % w) / w;
    const bounce = preset === 0 ? 0.065 + 0.28 *
      Math.exp(-(((longitude - 0.87) / 0.074) ** 2 + ((latitude - 0.41) / 0.24) ** 2)) : 0;
    for (let j = 0; j < 3; j++) rgba[i + j] = rgba[i + j] * gain + bounce;
  }
}

function inverse(matrix) {
  const rows = Array.from({ length: 4 }, (_, j) =>
    [0, 1, 2, 3].map((i) => matrix[4 * i + j]).concat([0, 1, 2, 3].map((i) => Number(i === j))),
  );
  for (let j = 0; j < 4; j++) {
    for (let i = j + 1; i < 4; i++)
      if (Math.abs(rows[i][j]) > Math.abs(rows[j][j])) [rows[i], rows[j]] = [rows[j], rows[i]];
    rows[j] = scale(rows[j], 1 / rows[j][j]);
    for (let i = 0; i < 4; i++) if (i !== j) rows[i] = add(rows[i], rows[j], -rows[i][j]);
  }
  return new Float32Array([0, 1, 2, 3].flatMap((i) => rows.map((r) => r[4 + i])));
}
function program(gl, vertex, fragment) {
  const p = gl.createProgram();
  for (const [type, src] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
    gl.attachShader(p, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p));
  gl.useProgram(p);
  const u = { handle: p };
  for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
    const { name } = gl.getActiveUniform(p, i);
    u[name] = gl.getUniformLocation(p, name);
  }

  return u;
}

// Runs are measured in 32-bit words. Negative length means inline literals.
export function restoreGeometry(old, patch, size, copies) {
  if (!old || size%4 || patch.length%4 || size <= 0 || size > 512*1024*1024)
    throw Error('Invalid geometry delta base or size');
  const source = new Uint32Array(old.buffer, old.byteOffset, old.length/4);
  const words = new Int32Array(patch.buffer, patch.byteOffset, patch.length/4);
  const result = new Uint32Array(size/4);
  let at = 0;
  for (let i=0; i<words.length;) {
    const n = words[i++];
    if (!n || at + Math.abs(n) > result.length) throw Error('Invalid geometry delta extent');
    if (n < 0) {
      if (i-n > words.length) throw Error('Truncated geometry delta');
      result.set(words.subarray(i,i-n), at);
      i -= n;
    } else {
      const start = words[i++], shift = words[i++];
      if (i>words.length || start<0 || start+n>source.length) throw Error('Invalid geometry delta range');
      if (shift) for (let j=0; j<n; j++) result[at+j] = source[start+j]+shift;
      else {
        result.set(source.subarray(start,start+n),at);
        if (copies && n >= 256 && copies.length <= 128)
          copies.push([at * 4, start * 4, n * 4]);
      }
    }
    at += Math.abs(n);
  }
  if (at !== result.length) throw Error('Incomplete geometry delta');
  return new Uint8Array(result.buffer);
}

// Upload into new buffers. A failed or cancelled revision must leave the
// displayed model and any instances sharing its resources untouched.
export function geometry(gl, mesh, bytes, prior, copies = []) {
  const split = mesh.vertices * (60 + (mesh.lightUV ? 8 : 0) + (mesh.roughField ? 4 : 0))
    + (mesh.strands || 0) * 72;
  const end = split + mesh.count * 4;
  if (bytes.length !== end) throw Error('Incorrect geometry payload size');
  let uploaded = 0;
  function upload(target, start, stop, base) {
    // Limit GPU commands for highly fragmented remeshes. Attribute buffers
    // and index buffers cannot be crossed in WebGL, even for byte copies.
    const ranges = base && copies.length <= 128 ? copies.filter(([to, from, n]) =>
      to >= start && to + n <= stop && (start === 0 ?
        from + n <= prior.split : from >= prior.split && from + n <= prior.source.length)) : [];
    if (!ranges.length) {
      gl.bufferData(target, bytes.subarray(start, stop), gl.STATIC_DRAW);
      uploaded += stop - start;
      return;
    }
    gl.bufferData(target, stop - start, gl.STATIC_DRAW);
    gl.bindBuffer(gl.COPY_READ_BUFFER, base);
    let cursor = start;
    function writeGap(to) {
      if (cursor < to) {
        gl.bufferSubData(target, cursor - start, bytes.subarray(cursor, to));
        uploaded += to - cursor;
      }
    }
    for (const [to, from, n] of ranges) {
      writeGap(to);
      gl.copyBufferSubData(gl.COPY_READ_BUFFER, target, from - (start ? prior.split : 0), to - start, n);
      cursor = to + n;
    }
    gl.bindBuffer(gl.COPY_READ_BUFFER, null);
    writeGap(stop);
  }
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const attributes = gl.createBuffer(),
    indices = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, attributes);
  upload(gl.ARRAY_BUFFER, 0, split, prior?.attributes);
  let offset = 0;
  [3, 3, 2, 3, 4, mesh.lightUV ? 2 : 0, mesh.roughField ? 1 : 0].forEach((n, i) => {
    if (!n) return;
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, n, gl.FLOAT, false, 0, offset);
    offset += n * mesh.vertices * 4;
  });
  let groom;
  if (mesh.strands) {
    groom = gl.createVertexArray();
    gl.bindVertexArray(groom);
    // Rust emits two interleaved vertices per guide. Keep the same host
    // transform, shader and upload buffer as the skin.
    for (const [j, i] of [0, 1, 3].entries()) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 36, offset + j * 12);
    }
    gl.bindVertexArray(vao);
  }
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
  upload(gl.ELEMENT_ARRAY_BUFFER, split, end, prior?.elements);
  // Allocate line indices only if wireframe is actually used.
  let wire;
  // Keep only this mesh's bytes as a delta base, never the entire update.
  const source = bytes.length >= 65536 ?
    (bytes.byteLength === bytes.buffer.byteLength ? bytes : new Uint8Array(bytes)) : undefined;
  const data = source || bytes;
  const pointsView = new Float32Array(data.buffer, data.byteOffset, mesh.vertices * 3);
  const triangleView = new Uint32Array(data.buffer, data.byteOffset + split, mesh.count);
  const points = source ? pointsView : pointsView.slice();
  const triangles = source ? triangleView : triangleView.slice();
  return {
    source,
    points, attributes, elements: indices, split, uploaded,
    indices: triangles,
    draw(lines, showStrands) {
      gl.bindVertexArray(vao);
      if (lines && !wire) {
        const idx = triangles;
        const pairs = new Uint32Array(mesh.count * 2);
        for (let i = 0; i < idx.length; i += 3) {
          const a = idx[i],
            b = idx[i + 1],
            c = idx[i + 2],
            j = i * 2;
          pairs[j] = a;
          pairs[j + 1] = b;
          pairs[j + 2] = b;
          pairs[j + 3] = c;
          pairs[j + 4] = c;
          pairs[j + 5] = a;
        }
        wire = gl.createBuffer();
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, wire);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, pairs, gl.STATIC_DRAW);
      }
      if (wire) gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, lines ? wire : indices);
      gl.drawElements(lines ? gl.LINES : gl.TRIANGLES, mesh.count * (lines ? 2 : 1), gl.UNSIGNED_INT, 0);
      if (groom && showStrands) {
        gl.bindVertexArray(groom);
        gl.vertexAttrib1f(6, 0.65);
        // A sparse guide can be much thinner than a pixel. Blend its
        // coverage without giving it a solid depth or a screen-space halo.
        gl.enable(gl.BLEND);
        gl.depthMask(false);
        gl.blendColor(0, 0, 0, 0.23);
        gl.blendFuncSeparate(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA, gl.ONE, gl.ZERO);
        gl.drawArrays(gl.LINES, 0, mesh.strands * 2);
        gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        gl.depthMask(true);
        gl.disable(gl.BLEND);
      }
    },
    free() {
      gl.deleteVertexArray(vao);
      if (groom) gl.deleteVertexArray(groom);
      gl.deleteBuffer(attributes);
      gl.deleteBuffer(indices);
      if (wire) gl.deleteBuffer(wire);
    },
  };
}

function texture(gl, image, srgb, filtering) {
  const handle = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, handle);
  if (image) {
    if (filtering) gl.texParameterf(gl.TEXTURE_2D, filtering.param, filtering.value);
    gl.texImage2D(gl.TEXTURE_2D, 0, srgb ? gl.SRGB8_ALPHA8 : gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, image);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  } else {
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array(4).fill(255),
    );
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  }
  return { handle, free: () => gl.deleteTexture(handle) };
}

export function renderer(canvas) {
  const gl = canvas.getContext('webgl2', {
    antialias: false,
    preserveDrawingBuffer: true,
    powerPreference: 'high-performance',
  });
  if (!gl)
    throw Error('WebGL 2 is unavailable. Enable graphics acceleration or try a different browser.');
  const ext = gl.getExtension('EXT_texture_filter_anisotropic');
  const filtering = ext && {
    param: ext.TEXTURE_MAX_ANISOTROPY_EXT,
    value: Math.min(8, gl.getParameter(ext.MAX_TEXTURE_MAX_ANISOTROPY_EXT)),
  };
  const u = program(gl, vertex, fragment),
    screen = program(gl, screenVertex, post),
    white = texture(gl);
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.DITHER);
  gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  let cache = new Map(),
    current;
  async function load(buffer, valid) {
    const size = new DataView(buffer).getUint32(0, true);
    const info = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, size)));
    const model = scene(info),
      next = new Map(),
      images = new Map();
    function bytes(key, copies) {
      const [start, length] = info.offsets[key];
      const raw = new Uint8Array(buffer, 4 + size + start, length);
      const delta = info.deltas?.[key];
      return delta ? restoreGeometry(cache.get(delta[0])?.source, raw, delta[1], copies) : raw;
    }
    function resource(key, make) {
      if (!next.has(key)) next.set(key, cache.get(key) || make());
      return next.get(key);
    }
    const maps = info.materials.map((m) => {
      const p = m.pbrMetallicRoughness;
      return [
        p.baseColorTexture,
        p.metallicRoughnessTexture,
        m.normalTexture,
        m.emissiveTexture,
        m.extensions?.KHR_materials_clearcoat?.clearcoatNormalTexture,
        m.extensions?.KHR_materials_clearcoat?.clearcoatTexture,
        m.extensions?.KHR_materials_clearcoat?.clearcoatRoughnessTexture,
      ].map((map, i) => {
        if (!map) return null;
        const key = info.textures[map.index],
          srgb = i === 0 || i === 3,
          id = key + srgb;
        if (!cache.has(id) && !images.has(key))
          images.set(
            key,
            createImageBitmap(new Blob([bytes(key)], { type: 'image/png' }), {
              premultiplyAlpha: 'none',
              colorSpaceConversion: 'none',
            }),
          );
        return { key, srgb, id };
      });
    });
    let geometryUploadBytes = 0;
    const decoded = new Map();
    try {
      await Promise.allSettled([...images].map(async ([key, p]) => decoded.set(key, await p)));
      if (!valid()) return;
      if (decoded.size !== images.size) throw Error('Could not decode a texture');
      for (const [i, m] of info.materials.entries()) {
        m.maps = maps[i].map((map) =>
          map ? resource(map.id, () => texture(gl, decoded.get(map.key), map.srgb, filtering)) : white,
        );
      }
      for (const mesh of info.meshes)
        mesh.gpu = resource(mesh.key, () => {
          const copies = [], delta = info.deltas?.[mesh.key];
          const block = geometry(gl, mesh, bytes(mesh.key, copies), delta && cache.get(delta[0]), copies);
          geometryUploadBytes += block.uploaded;
          return block;
        });
      if (gl.getError() !== gl.NO_ERROR) throw Error('GPU upload failed');
    } catch (e) {
      for (const [key, item] of next) if (!cache.has(key)) item.free();
      throw e;
    } finally {
      for (const img of decoded.values()) img.close();
    }
    for (const [key, item] of cache) if (!next.has(key)) item.free();
    cache = next;
    // Rotated wheel boxes overestimate ground clearance. Use actual vertices.
    model.bottom = Infinity;
    for (const p of model.parts) {
      const pts = p.mesh.gpu.points,
        m = p.matrix;
      let y = Infinity;
      for (let i = 0; i < pts.length; i += 3)
        y = Math.min(y, m[1] * pts[i] + m[5] * pts[i + 1] + m[9] * pts[i + 2] + m[13]);
      p.bottom = y;
      model.bottom = Math.min(y, model.bottom);
    }
    if (!model.glass.length && baseFrame) {
      baseFrame.free();
      baseFrame = null;
    }
    resetTree();
    shadowKey = null;
    current = model;
    return {
      ...model,
      name: info.name,
      seams: info.seams,
      sculpts: info.sculpts,
      warnings: info.warnings,
      reused: info.reused,
      bakes: info.bakes,
      geometryUploadBytes,
      changed: Object.keys(info.offsets).length,
    };
  }
  function bind(unit, tex) {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
  }
  function sampler(program, names) {
    gl.useProgram(program.handle);
    names.forEach((name, i) => gl.uniform1i(program[name], i));
  }
  sampler(u, [
    'baseMap',
    'maskMap',
    'normalMap',
    'glowMap',
    'coatMap',
    'backplate',
    'shadows',
    'radiance',
    'bvh',
    'brdf',
    'coatStrength',
    'coatFinish',
  ]);
  sampler(screen, ['colorMap', 'depthMap', 'history', 'groundMap', 'contactMap']);
  const fp = gl.getExtension('EXT_color_buffer_float');
  function attachment(w, h, depth = false, high = false) {
    const tex = gl.createTexture();
    bind(0, tex);
    gl.texStorage2D(
      gl.TEXTURE_2D,
      1,
      depth ? gl.DEPTH_COMPONENT24 : high && fp ? gl.RGBA16F : gl.RGBA8,
      w,
      h,
    );
    for (const axis of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
      gl.texParameteri(gl.TEXTURE_2D, axis, gl.CLAMP_TO_EDGE);
    for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
      gl.texParameteri(gl.TEXTURE_2D, filter, gl.NEAREST);
    return tex;
  }
  function target(w, h, depth = true, high = false, levels = 1) {
    const fb = gl.createFramebuffer(),
      color = levels > 1 ? filteredTexture(w, h, levels, false, gl.RGBA8) : attachment(w, h, false, high),
      z = depth ? attachment(w, h, true) : null;
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, color, 0);
    if (z) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, z, 0);
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
      throw Error('Could not allocate render target');
    return {
      fb,
      color,
      z,
      w,
      h,
      free() {
        gl.deleteTexture(color);
        gl.deleteTexture(z);
        gl.deleteFramebuffer(fb);
      },
    };
  }
  // The shadow color attachment also supplies the floor shadow mip chain.
  const shadow = target(2048, 2048, true, false, 7);
  const contact = target(1024, 1024, true, false, 7);
  let frame, baseFrame, prev, next, hdr, worker, tree, treeKey, shadowKey;
  // RGB radiance is linear. Keep headroom on devices without float targets.
  const range = fp ? 1 : 8;
  const bake = program(gl, screenVertex, prefilter);
  const bakeFB = gl.createFramebuffer();
  let lighting, activePreset;
  const panoramas = new Map();
  function filteredTexture(w, h, levels, repeat, format = fp ? gl.RGBA16F : gl.RGBA8) {
    const tex = gl.createTexture();
    bind(0, tex);
    gl.texStorage2D(gl.TEXTURE_2D, levels, format, w, h);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, levels > 1 ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, levels - 1);
    return tex;
  }
  function bakeLevel(tex, level, w, h, preset, samples, factor, input = white.handle) {
    gl.useProgram(bake.handle);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.bindVertexArray(null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, bakeFB);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, level);
    gl.viewport(0, 0, w, h);
    bind(0, input);
    gl.uniform1i(bake.source, 0);
    gl.uniform1i(bake.preset, preset);
    gl.uniform1i(bake.samples, samples);
    gl.uniform1f(bake.scale, factor);
    gl.uniform1f(bake.rough, (level / (reflectionLevels - 1)) ** 1.32);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }
  const brdf = filteredTexture(128, 128, 1, false);
  bakeLevel(brdf, 0, 128, 128, -2, 256, 1);
  function prepareLighting(preset) {
    if (activePreset === preset) return;
    const custom = preset === 3 ? hdr : panoramas.get(preset);
    const source = custom || filteredTexture(1024, 512, 11, true);
    if (!custom) {
      bakeLevel(source, 0, 1024, 512, preset, 1, 1 / range);
      bind(0, source);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    lighting ??= filteredTexture(1024, 512, reflectionLevels, true);
    const taps = [1, 64, 160, 320, 640, 1536];
    for (let i = 0; i < reflectionLevels; i++) {
      bakeLevel(lighting, i, 1024 >> i, 512 >> i, -1, taps[i], custom ? 1 / range : 1, source);
    }
    if (!custom) gl.deleteTexture(source);
    if (gl.getError() !== gl.NO_ERROR) throw Error('Could not filter environment lighting');
    activePreset = preset;
  }
  function environment(bytes, preset = 3) {
    const { w, h, rgba } = readHDR(bytes);
    // Keep uploaded HDR files scene-linear. The supplied panoramas have very
    // different camera exposures, including individual bare-bulb hot pixels.
    if (preset !== 3) balancePanorama(rgba, preset, w, h);
    const uploaded = gl.createTexture();
    bind(7, uploaded);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.FLOAT, rgba);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.generateMipmap(gl.TEXTURE_2D);
    if (gl.getError() !== gl.NO_ERROR) {
      gl.deleteTexture(uploaded);
      throw Error('HDR upload failed');
    }
    if (preset === 3) {
      if (hdr) gl.deleteTexture(hdr);
      hdr = uploaded;
    } else {
      if (panoramas.has(preset)) gl.deleteTexture(panoramas.get(preset));
      panoramas.set(preset, uploaded);
    }
    activePreset = undefined;
  }
  function resetTree() {
    worker?.terminate();
    worker = null;
    if (tree) gl.deleteTexture(tree);
    tree = treeKey = null;
  }
  function trace(isolate, done) {
    const key = isolate || '*';
    if (key === treeKey) return !!tree;
    resetTree();
    treeKey = key;
    const visible = current.opaque.filter((p) => !isolate || isolate === p.name);
    const count = visible.reduce((n, p) => n + p.mesh.count / 3, 0);
    if (!count || count > 1200000) {
      done(false);
      return false;
    }
    const tris = new Float32Array(12 * count);
    let cursor = 0;
    for (const p of visible) {
      const { points, indices } = p.mesh.gpu;
      const c = p.mat.pbrMetallicRoughness.baseColorFactor,
        m = p.matrix;
      for (let j = 0; j < indices.length; j++) {
        const k = indices[j] * 3;
        for (let d = 0; d < 3; d++)
          tris[cursor++] =
            m[d] * points[k] + m[d + 4] * points[k + 1] + m[d + 8] * points[k + 2] + m[d + 12];
        tris[cursor++] = c[j % 3];
      }
    }
    const job = (worker = new Worker('gpu.js', { type: 'module' }));
    job.onerror = () => {
      if (worker === job) {
        job.terminate();
        worker = null;
        done(false);
      }
    };
    job.onmessage = (e) => {
      if (worker !== job) return;
      job.terminate();
      worker = null;
      const h = e.data?.length / 8192;
      if (!h || h > gl.getParameter(gl.MAX_TEXTURE_SIZE)) {
        done(false);
        return;
      }
      tree = gl.createTexture();
      bind(8, tree);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, 2048, h, 0, gl.RGBA, gl.FLOAT, e.data);
      for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
        gl.texParameteri(gl.TEXTURE_2D, filter, gl.NEAREST);
      if (gl.getError() !== gl.NO_ERROR) {
        gl.deleteTexture(tree);
        tree = null;
      }
      done(!!tree);
    };
    job.postMessage(tris, [tris.buffer]);
    return false;
  }
  function draw(camera, mode, isolate, selected, pointer, settings = {}) {
    if (!current || !camera.target) return;
    const w = canvas.width,
      h = canvas.height;
    if (frame?.w !== w || frame?.h !== h) {
      for (const item of [frame, baseFrame, prev, next]) item?.free();
      frame = target(w, h, true, true);
      baseFrame = null;
      prev = target(w, h, false, true);
      next = target(w, h, false, true);
    }
    const { sample = 0, env = 0, angle = 0, exposure = 0, time = 0, photo = false } = settings;
    const lit = [0, 1, 15, 16].includes(mode);
    if (lit && !pointer) prepareLighting(env);
    const aspect = w / h,
      projection = camera.projection(current, aspect);
    const view = camera.axes()[2],
      span = current.span;
    const light = new Camera();
    light.yaw = angle - 0.84;
    light.pitch = env === 1 ? 0.96 : 0.81;
    if (camera.key) {
      const [x, y, z] = camera.key;
      light.yaw = angle + Math.atan2(x, z);
      light.pitch = Math.atan2(y, Math.hypot(x, z));
    }
    light.width = light.height = span * 1.04;
    light.target = current.center;
    const lightMatrix = light.projection(current, 1);
    const key = light.axes()[2];
    const down = new Camera();
    down.yaw = 0;
    down.pitch = -Math.PI / 2;
    down.width = down.height = span * 1.16;
    down.target = current.center;
    const contactMatrix = down.projection(current, 1);
    if (current.animated) current.pose(time);
    if (sample && !pointer) {
      const halton = (i, b) => {
        let x = 0,
          s = 1;
        while (i > 0) {
          s /= b;
          x += s * (i % b);
          i = Math.floor(i / b);
        }
        return x - 0.5;
      };
      for (let j = 0; j < 16; j += 4) {
        projection[j] += (2 * halton(sample, 2) * projection[j + 3]) / w;
        projection[j + 1] += (2 * halton(sample, 3) * projection[j + 3]) / h;
      }
    }
    gl.useProgram(u.handle);
    gl.enable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    const floorY = isolate
      ? (current.parts.find((p) => p.name === isolate)?.bottom ?? current.bottom)
      : current.bottom;
    gl.uniform1f(u.floorY, floorY);
    gl.uniform1f(u.span, span);
    gl.uniform1f(u.angle, angle + (env === 0 && panoramas.has(0) ? 0.86 : 0));
    gl.uniform1f(u.lightRadius, settings.softness ?? 0.055);
    gl.uniform1f(u.keyPower, (env === 2 ? 0.28 : env === 4 ? 0.36 : 0.57) * (settings.keyPower ?? 1));
    gl.uniform1f(u.seed, sample + 1);
    const {axis, sign, plane} = sectionPlane(current, settings);
    gl.uniform3fv(u.clipNormal, [0,1,2].map(i=>i===axis?sign:0));
    gl.uniform1f(u.clipAt, mode === 15 ? sign*plane : 1e20);
    gl.uniform1f(u.radianceRange, range);
    gl.uniform1i(u.tracing, photo && !!tree && treeKey === (isolate || '*') ? 1 : 0);
    gl.uniform1i(u.perspective, camera.perspective ? 1 : 0);
    gl.uniform3fv(u.eye, camera.eye);
    gl.uniform3fv(u.view, view);
    gl.uniform3fv(u.key, key);
    gl.uniformMatrix4fv(u.lightMatrix, false, lightMatrix);
    bind(5, white.handle);
    bind(6, white.handle);
    bind(7, lighting || white.handle);
    bind(9, brdf);
    bind(8, tree || white.handle);
    let last, drawingGuides = false;
    function drawPart(p) {
      if (isolate && p.name !== isolate) return;
      const hit = settings.highlight?.parts.indexOf(p.name) ?? -1;
      if (settings.highlight?.only && hit < 0) return;
      const m = p.mat,
        coat = m.extensions?.KHR_materials_clearcoat;
      if (m !== last) {
        const data = m.pbrMetallicRoughness,
          ext = m.extensions || {};
        const glass = ext.KHR_materials_volume,
          aniso = ext.KHR_materials_anisotropy,
          sheen = ext.KHR_materials_sheen;
        if (m.doubleSided || mode === 3 || mode === 15) gl.disable(gl.CULL_FACE);
        else gl.enable(gl.CULL_FACE);
        gl.uniform3fv(u.base, data.baseColorFactor.slice(0, 3));
        gl.uniform4f(
          u.surface,
          data.metallicFactor,
          m.extras?.mw_rough ? -1 : data.roughnessFactor,
          m.normalTexture ? (m.normalTexture.scale ?? 1) : 0,
          m.occlusionTexture?.strength ?? 0,
        );
        gl.uniform4f(u.emission, ...(m.emissiveFactor || [0, 0, 0]), m.alphaCutoff ?? 0);
        gl.uniform4f(
          u.finish,
          ext.KHR_materials_ior?.ior ?? 1.5,
          aniso?.anisotropyStrength || 0,
          aniso?.anisotropyRotation || 0,
          coat?.clearcoatNormalTexture ? (coat.clearcoatNormalTexture.scale ?? 1) : 0,
        );
        gl.uniform4f(
          u.sheen,
          ...(sheen?.sheenColorFactor || [0, 0, 0]),
          sheen?.sheenRoughnessFactor || 0,
        );
        gl.uniform4f(
          u.volume,
          ...(glass?.attenuationColor || [1, 1, 1]).map(
            (v) => v ** ((glass?.thicknessFactor || 0) / (glass?.attenuationDistance || 1)),
          ),
          glass?.thicknessFactor || 0,
        );
        m.maps.forEach(({ handle }, i) => bind(i < 5 ? i : i + 5, handle));
        last = m;
      }
      gl.uniform4f(
        u.optics,
        p.glass,
        coat?.clearcoatFactor || 0,
        coat?.clearcoatRoughnessFactor ?? 0.1,
        hit >= 0 ? (hit ? 3 : 2) : selected === p.name ? 1 : 0,
      );
      if (pointer || mode === 13 || mode === 17) {
        const id = pointer ? p.id : Math.imul(p.id, 0x9e3779b9);
        gl.uniform3f(u.pick, (id & 255) / 255, ((id >> 8) & 255) / 255, ((id >> 16) & 255) / 255);
      }
      gl.uniformMatrix4fv(u.model, false, p.matrix);
      p.mesh.gpu.draw(mode === 3 && !pointer, drawingGuides);
    }
    function begin(target, proj, pass) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, target.fb);
      gl.viewport(0, 0, target.w, target.h);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.uniformMatrix4fv(u.projection, false, proj);
      gl.uniform1i(u.mode, pass);
      last = null;
    }
    const signature = [isolate, settings.strands, settings.highlight?.only ? settings.highlight.parts : '', angle, env, time, camera.key, mode === 15 ? [axis,sign,plane] : ''].join('/');
    if (!pointer && lit && shadowKey !== signature) {
      begin(shadow, lightMatrix, 19);
      current.opaque.forEach(drawPart);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      bind(0, shadow.color);
      gl.generateMipmap(gl.TEXTURE_2D);
      begin(contact, contactMatrix, 20);
      current.opaque.forEach(drawPart);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      bind(0, contact.color);
      gl.generateMipmap(gl.TEXTURE_2D);
      shadowKey = signature;
    }
    if (pointer) {
      gl.enable(gl.SCISSOR_TEST);
      gl.scissor(...pointer, 1, 1);
    }
    bind(6, shadow.z);
    begin(frame, projection, pointer ? 4 : mode);
    // Keep diagnostic hair samples out of shadow, contact and pick passes.
    drawingGuides = mode === 0 && !pointer && settings.strands !== false;
    if (pointer) {
      gl.viewport(0, 0, w, h);
      current.parts.forEach(drawPart);
      const value = new Uint8Array(4);
      if (fp) {
        const floats = new Float32Array(4);
        gl.readPixels(...pointer, 1, 1, gl.RGBA, gl.FLOAT, floats);
        value.set(floats.map((x) => Math.round(x * 255)));
      } else gl.readPixels(...pointer, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, value);
      gl.disable(gl.SCISSOR_TEST);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      return current.parts[value[0] + value[1] * 256 + value[2] * 65536 - 1];
    }
    current.opaque.forEach(drawPart);
    if (mode === 0 && current.glass.length) {
      if (!baseFrame) {
        baseFrame = target(w, h, false, true);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER, frame.fb);
      }
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, baseFrame.fb);
      gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame.fb);
      bind(5, baseFrame.color);
      current.glass.sort((a, b) => dot(a.center, view) - dot(b.center, view));
    }
    current.glass.forEach(drawPart);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.bindVertexArray(null);
    gl.useProgram(screen.handle);
    gl.bindFramebuffer(gl.FRAMEBUFFER, next.fb);
    bind(0, frame.color);
    bind(1, frame.z);
    bind(2, prev.color);
    bind(3, shadow.color);
    bind(4, contact.color);
    gl.uniformMatrix4fv(screen.contactMatrix, false, contactMatrix);
    gl.uniform1f(screen.occlusion, (settings.ao ?? 1) * (photo && tree ? 0.4 : 1));
    gl.uniform1f(screen.shadowStrength, settings.keyPower ?? 1);
    gl.uniform1i(screen.present, 0);
    gl.uniform1i(screen.seams, mode === 17 ? 1 : 0);
    gl.uniform1i(screen.lit, lit ? 1 : 0);
    gl.uniform1f(screen.weight, 1 / (sample + 1));
    gl.uniform1f(screen.phase, sample * 1.175);
    gl.uniform1f(screen.exposure, exposure);
    gl.uniform1f(screen.span, span);
    gl.uniform1f(screen.floorY, floorY);
    gl.uniformMatrix4fv(screen.inverseView, false, inverse(projection));
    gl.uniformMatrix4fv(screen.lightMatrix, false, lightMatrix);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    bind(0, next.color);
    gl.uniform1i(screen.present, 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    [prev, next] = [next, prev];
  }
  return { load, draw, environment, trace, resetTree };
}

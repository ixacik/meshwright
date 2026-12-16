// Native GT3 RS acceptance benchmark. Build the release executable first.
// node scripts/bench_gt3rs.mjs --runs 30
// Use --runs 0 for geometry only, --live-only to skip the build matrix.
// Each JSON line records a source snapshot, an all-LOD build or a warm edit.
// Timings exclude writing source, the file watcher, network, GPU and browser.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { build, compilerWorker, packet, parseGlb } from '../viewer/web/model.mjs';

const {values} = parseArgs({options: {runs: {type:'string', default:'30'},'live-only':{type:'boolean'}}});
const runs = Number(values.runs);
assert(Number.isInteger(runs) && runs >= 0 && runs <= 100, 'Expected 0–100 warm edits per control');
assert(runs || !values['live-only'], 'Supply at least one edit for a live-only run');
const root = fileURLToPath(new URL('../', import.meta.url));
const examples = join(root, 'examples');
const binary = join(root, 'target/release/meshwright');
const controls = [
  ['shoulder_width', 945, 975],
  ['lamp_station', 320, 340],
  ['blade_count', 3, 4],
];
const hash = data => createHash('sha256').update(data).digest('hex');
const digest = file => hash(readFileSync(file));
const read = file => readFileSync(file, 'utf8');
const emit = row => console.log(JSON.stringify(row));
const round = value => Math.round(value * 100) / 100;
let encoder;
try { encoder = createRequire(import.meta.url)('tiktoken').get_encoding('o200k_base'); }
catch (e) { if (e.code !== 'MODULE_NOT_FOUND') throw e; }
function size(text) {
  return {bytes: Buffer.byteLength(text), tokens: encoder?.encode(text).length};
}
const dir = mkdtempSync(join(tmpdir(), 'bench-gt3rs-'));
const file = join(dir, 'gt3rs-native.mesh');
const output = join(dir, 'export');
const compiler = join(dir, 'meshwright');

// Count the authored source and the shared libraries separately. A temporary
// snapshot keeps the production preview and the user's files untouched.
function snapshot() {
  cpSync(binary,compiler);
  for (const folder of ['materials','rs992']) cpSync(join(examples,folder),join(dir,folder),{recursive:true});
  for (const name of ['gt3rs-native.mesh','gt3rs-native.review.json']) {
    if (existsSync(join(examples,name))) cpSync(join(examples,name),join(dir,name));
  }
  const sources = new Map();
  function visit(path) {
    if (sources.has(path)) return;
    const text = read(path);
    sources.set(path,text);
    for (const [,name] of text.matchAll(/^\s*include\s+"([^"]+)"/gm)) visit(resolve(dirname(path),name));
  }
  visit(file);
  const local = [...sources].filter(([p]) => p === file || dirname(p) === join(dir,'rs992'));
  const all = [...sources.values()].join('\n');
  emit({fixture:'GT3RSNative',sha256:hash(all),compiler:digest(compiler),
    tokenizer:encoder ? 'o200k_base' : null,
    files:Object.fromEntries([...sources].map(([p,t]) => [relative(dir,p),size(t)])),
    authored:size(local.map(([,text]) => text).join('\n')),with_libraries:size(all),
    original_generator:size(read(join(dir,'rs992/author.py'))),
    expanded_legacy:size(read(join(examples,'gt3rs.mesh')))});
  return sources.get(file);
}

function variant(source,mask) {
  let text = source;
  controls.forEach(([key,from,to],i) => {
    const before = key+' = '+from;
    assert.equal(text.split(before).length,2,'Missing or ambiguous control '+key);
    if (mask & (1<<i)) text = text.replace(before,key+' = '+to);
  });
  return text;
}

// Transform each tracked mesh's local bounds midpoint to world millimetres.
// This measures propagation of a part, not distance at a point on the skin.
function positions(doc) {
  const parent = new Map();
  for (const node of doc.nodes) for (const child of node.children ?? []) parent.set(doc.nodes[child],node);
  const cross = ([x,y,z],[u,v,w]) => [y*w-z*v,z*u-x*w,x*v-y*u];
  const centres = {};
  for (const node of doc.nodes) {
    if (node.mesh == null) continue;
    const {min,max} = doc.accessors[doc.meshes[node.mesh].primitives[0].attributes.POSITION];
    let p = min.map((v,i)=>(v+max[i])/2);
    for (let n=node; n; n=parent.get(n)) {
      assert(!n.matrix,'Expected Meshwright TRS nodes');
      const q = n.rotation ?? [0,0,0,1];
      p = p.map((v,i)=>v*(n.scale?.[i] ?? 1));
      const a = cross(q,p), b = cross(q,a);
      p = p.map((v,i)=>v+2*(q[3]*a[i]+b[i])+(n.translation?.[i] ?? 0));
    }
    centres[node.name] = p.map(v=>v*1000);
  }
  return centres;
}

const tracked = ['port_front_tire','haunch1_0','port_wheel_vent_rim','port_wheel_vent_blade_0','port_lamp_rim','barrel_0','optic_0','cover_0'];
function verify(path,mask,reference) {
  const data = readFileSync(path);
  const {doc} = parseGlb(data);
  const centres = positions(doc);
  const count = mask & 4 ? 4 : 3;
  for (const side of ['port','star']) {
    const prefix = side+'_wheel_vent_blade_';
    const blades = doc.nodes.filter(n=>n.name.startsWith(prefix) && /^\d+$/.test(n.name.slice(prefix.length)));
    assert.equal(blades.length,count,side+' blade count');
    for (const blade of blades) {
      assert(blade.extras?.source,'Missing source on '+blade.name);
      for (const mount of ['left','right']) assert(centres[blade.name+'_'+mount],'Missing louver support');
    }
  }
  const delta = {};
  for (const part of tracked) {
    assert(centres[part],'Missing tracked part '+part);
    if (reference) delta[part] = centres[part].map((v,i)=>round(v-reference[part][i]));
  }
  if (reference) {
    assert(Math.hypot(...delta.port_front_tire)<0.05,'Chassis-fixed tyre moved');
    if (mask & 1) {
      assert(delta.haunch1_0[0]>5,'Shoulder failed to widen');
      assert(delta.port_wheel_vent_rim[0]>5,'Vent failed to follow shoulder');
    }
    if (mask & 2) {
      assert(delta.port_lamp_rim[2]<-10,'Lamp rim did not follow aperture');
      for (const part of ['barrel_0','optic_0','cover_0']) assert(delta[part][2]<-10,part+' did not follow aperture');
    }
    if (mask & 4) assert(Math.hypot(...delta.port_wheel_vent_blade_0)>1,'Blade spacing unchanged');
  }
  return {centres, sha:hash(data), bytes:data.length, delta};
}

function measure(source) {
  let baseline;
  for (const mask of [0,1,2,4,3,5,6,7,0]) {
    const text = variant(source,mask);
    writeFileSync(file,text);
    const start = performance.now();
    execFileSync(compiler,['build',file,output,'--strict','--summary','--texture-lod'],{cwd:dir,stdio:['ignore','ignore','pipe']});
    const ms = round(performance.now()-start);
    const report = JSON.parse(read(join(output,'report.json')));
    assert(report.ok);
    assert.equal(report.contact_groups.length,1,'Disconnected assembly');
    const levels = [report,...report.lods];
    for (const level of levels) {
      for (const side of ['port','star']) {
        const check = level.checks.find(c=>c.region===side+'_wheel_vent');
        assert.equal(check?.louvers?.count,mask&4 ? 4 : 3);
      }
    }
    const models = ['model','lod1','lod2'].map((name,i)=>verify(join(output,name+'.glb'),mask,baseline?.models[i].centres));
    const images = ['preview.png','sheet.png'].map(f=>digest(join(output,f)));
    const undo = mask===0 && !!baseline;
    if (undo) {
      assert.deepEqual(images,baseline.images,'Clean undo changed inspection images');
      assert.deepEqual(models.map(m=>m.sha),baseline.models.map(m=>m.sha),'Clean undo changed GLBs');
    }
    baseline ??= {models,images};
    emit({controls:controls.filter((_,i)=>mask&(1<<i)).map(([key])=>key),undo,ms,
      triangles:levels.map(l=>l.triangles),warnings:levels.map(l=>l.warnings.length),
      glb_bytes:models.map(m=>m.bytes),motion_mm:models[0].delta});
  }
}

async function live(source) {
  const worker = compilerWorker(file);
  let previous,original;
  const fingerprints = new Map();
  async function step(mask) {
    writeFileSync(file,variant(source,mask));
    const start = performance.now();
    const {model,error} = await build({file},previous,worker);
    if (error) throw Error(error);
    const bytes = packet(model,previous?.revision).byteLength;
    const ms = performance.now()-start;
    // Ignore transient compilation counters. Include transforms, all material
    // values and content-addressed geometry/texture keys in each comparison.
    const {nodes,meshes,materials,textures,reused} = model.info;
    const key = hash(JSON.stringify([nodes,meshes,materials,textures]));
    if (fingerprints.has(mask)) assert.equal(key,fingerprints.get(mask),'Warm edit or undo diverged');
    fingerprints.set(mask,key);
    previous = model;
    return {ms,bytes,reused,key};
  }
  try {
    original = await step(0);
    emit({cold_ms:round(original.ms),packet_bytes:original.bytes,live_compiler:digest(binary)});
    for (let i=0;i<controls.length;i++) {
      const row = [];
      for (let j=0;j<runs;j++) row.push(await step(j%2 ? 0 : 1<<i));
      if (runs%2) await step(0);
      assert.notEqual(fingerprints.get(1<<i),original.key,'Edit did not change model');
      const percentile = (field,p) => row.map(r=>r[field]).sort((a,b)=>a-b)[Math.max(0,Math.ceil(p*runs)-1)];
      emit({control:controls[i][0],runs,p50_ms:round(percentile('ms',0.5)),p95_ms:round(percentile('ms',0.95)),
        median_bytes:percentile('bytes',0.5),min_reused:percentile('reused',0),undo:true});
    }
  } finally { worker.close(); }
}

try {
  const source = snapshot();
  if (!values['live-only']) measure(source);
  if (runs) await live(source);
} finally {
  encoder?.free();
  rmSync(dir,{recursive:true,force:true});
}

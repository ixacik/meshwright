// Run after cargo build --release --locked with node --test viewer/web/live.test.mjs.
// The actual persistent compiler and watch loop run here. HTTP stays in process.
import test, { after, before } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { Readable } from 'node:stream';
import { EventEmitter } from 'node:events';
import { access, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { serve } from './server.mjs';
import { sightline, testPlan } from './inspection.mjs';
import { parseGlb, indexModel } from './model.mjs';

const binary = fileURLToPath(new URL('../../target/release/meshwright', import.meta.url));
const registry = fileURLToPath(new URL('../../target/live/', import.meta.url));
const host = '127.0.0.1:' + Number(process.env.MW_PORT || 43127);
const cwd = process.cwd();
let scratch;

before(async () => {
  await access(binary);
  await mkdir(registry, {recursive:true, mode:0o700});
  scratch = await mkdtemp(join(tmpdir(), 'meshwright-viewer-'));
  // Keep the review command's default out/ tree inside this fixture.
  process.chdir(scratch);
});

after(async () => {
  process.chdir(cwd);
  if (scratch) await rm(scratch, {recursive:true, force:true});
});

class Response extends EventEmitter {
  headers = {};
  messages = [];
  chunks = [];
  setHeader(key, value) { this.headers[key.toLowerCase()] = value; }
  writeHead(status, headers={}) {
    this.status = status;
    for (const [k,v] of Object.entries(headers)) this.setHeader(k,v);
  }
  write(data) {
    this.chunks.push(Buffer.from(data));
    if (typeof data === 'string' && data.startsWith('data: ')) {
      this.messages.push(JSON.parse(data.slice(6)));
      this.emit('message');
    }
    return true;
  }
  end(data) { if (data !== undefined) this.write(data); }
  get bytes() { return Buffer.concat(this.chunks); }
  get json() { return JSON.parse(this.bytes.toString()); }
  // Match events in order, including ones emitted before serve returned.
  async next(state) {
    return new Promise((resolve, reject) => {
      const finish = (fn, value) => {
        clearTimeout(timeout);
        this.off('message', read);
        fn(value);
      };
      const read = () => {
        while (this.messages.length) {
          const message = this.messages.shift();
          if (message.state === state) return finish(resolve, message);
          if (message.state === 'error') return finish(reject, Error(message.error));
        }
      };
      const timeout = setTimeout(() => finish(reject, Error(
        'Timed out waiting for '+state+': '+this.bytes.toString().slice(-800))), 10000);
      this.on('message', read);
      read();
    });
  }
}

async function request(url, {headers={}, method='GET',body=''}={}) {
  const response = new Response();
  const req = Object.assign(Readable.from([Buffer.from(body)]), {url,method,headers:{host,...headers}});
  await serve(req,response);
  return response;
}

async function session(t, tabs) {
  const key = randomBytes(16).toString('hex');
  const file = join(registry, key+'.json');
  await writeFile(file, JSON.stringify(tabs), {mode:0o600, flag:'wx'});
  t.after(() => rm(file, {force:true}));
  return async (route, options) => {
    const res = await request('/'+key+'/'+route, options);
    if (res.headers['content-type'] === 'text/event-stream') {
      t.after(() => { res.emit('close'); });
    }
    return res;
  };
}

async function save(file, content) {
  const tmp = file+'.new';
  await writeFile(tmp, content);
  await rename(tmp, file);
}

function decode(response) {
  assert.equal(response.status, 200);
  assert.equal(response.headers['content-type'], 'application/octet-stream');
  const bytes = response.bytes;
  assert.equal(bytes.length, response.headers['content-length']);
  const start = 4+bytes.readUInt32LE(0);
  assert.equal(start%4,0);
  const info = JSON.parse(bytes.toString('utf8',4,start));
  let cursor = start;
  for (const [offset,size] of Object.values(info.offsets)) {
    assert.equal(start+offset,cursor);
    assert.ok(size>0 && cursor+size<=bytes.length);
    cursor += Math.ceil(size/4)*4;
  }
  assert.equal(cursor,bytes.length);
  return info;
}

function source(name, radius=0.1) {
  return `asset ${name}:
    include "finish.mesh"
    segments = 96
    wheel = cylinder(${radius},0.1).material(paint).spin(-60)
    support = box(0.1,0.2,0.1).material(paint).offset(x=0.5)
    stud = cylinder(0.03,0.04).material(paint).detail().offset(x=0.45)
`;
}
const finish = color => 'paint = material("'+color+'",0.5,finish="cast",resolution=64)\n';
const data = (revision, base='', tab=0, lod=0) =>
  'data?'+new URLSearchParams({tab,lod,revision,base});
const audit = (revision, tab=0, lod=0) =>
  'review?'+new URLSearchParams({tab,lod,revision});

test('loopback host, origin, methods, route allowlist and tab boundaries', async t => {
  const get = await session(t, [
    {file:join(scratch,'private.mesh'),name:'Body'},
    {file:join(scratch,'private.glb'),name:'Wheel'},
  ]);
  const tabs = await get('tabs', {headers:{origin:'http://'+host}});
  assert.equal(tabs.status,200);
  assert.deepEqual(tabs.json,['Body','Wheel']);
  assert.equal(tabs.headers['x-meshwright-source'],'1,0');
  assert.equal(tabs.headers['x-meshwright-inspection'],'1');
  assert.equal(tabs.headers['x-meshwright-trial'],'1');
  assert.equal(tabs.headers['cache-control'],'no-store');
  assert.equal(tabs.headers['referrer-policy'],'no-referrer');
  assert.equal(tabs.headers['cross-origin-resource-policy'],'same-origin');
  assert.match(tabs.headers['content-security-policy'],/frame-ancestors 'none'/);
  for (const route of ['', 'viewer.js','gpu.js','inspection.mjs','trial.mjs']) assert.equal((await get(route)).status,200);
  assert.equal((await get('tabs',{method:'POST'})).status,403);
  assert.equal((await get('tabs',{headers:{host:'example.org'}})).status,403);
  assert.equal((await get('tabs',{headers:{origin:'https://example.org'}})).status,403);
  for (const route of ['../server.mjs','%2e%2e/server.mjs','private.mesh','server.mjs',
                       'events?tab=2','events?tab=-1','events?tab=0.5']) {
    assert.equal((await get(route)).status,404,route);
  }
  assert.equal((await get('events?lod=3')).status,400);
  assert.equal((await get(data('unknown'))).status,409);
  assert.equal((await request('/'+randomBytes(16).toString('hex')+'/tabs')).status,404);
});

test('six concurrent live views yield a connection and replay the current revision', async t => {
  const file = join(scratch, 'multiplex.mesh');
  await save(file, 'asset Multi:\n    mat=material()\n    body=box(1,1,1).material(mat)\n');
  const get = await session(t, [{file,name:'Multi'}]);
  const first = await get('events');
  const {revision} = await first.next('live');
  for (let i=0; i<4; i++) await get('events');
  assert.doesNotMatch(first.bytes.toString(), /event: yield/);
  const last = await get('events');
  assert.match(first.bytes.toString(), /event: yield/);
  assert.equal((await last.next('live')).revision,revision);
  assert.equal((await (await get('events')).next('live')).revision,revision);
});

test('cold start, missing and edited includes, failed saves, recovery and packet deltas', async t => {
  const code = await readFile(new URL('./gpu.js', import.meta.url));
  const { scene, changeList } = await import('data:text/javascript;base64,' + code.toString('base64'));
  const folder = await mkdtemp(join(scratch,'cold-'));
  const file = join(folder,'draft.mesh');
  const include = join(folder,'finish.mesh');
  const get = await session(t,[{file,name:'Draft'}]);
  const stream = await get('events?tab=0&lod=0');
  assert.equal(stream.status,200);
  assert.equal((await stream.next('waiting')).revision,undefined);
  await save(file,source('Draft'));
  const missing = await stream.next('error');
  assert.match(missing.error,/finish\.mesh/);
  assert.equal(missing.revision,undefined);
  await save(include,finish('#337799'));
  const first = await stream.next('live');
  const frame = decode(await get(data(first.revision)));
  assert.equal(frame.name,'Draft');
  assert.equal(frame.nodes.length,3);
  assert.equal(frame.nodes.find(n=>n.name==='wheel').extras.spinRpm,-60);
  assert.ok(frame.textures.length>0);
  for (const k of [...frame.textures,...frame.meshes.map(m=>m.key)]) assert.ok(frame.offsets[k]);

  const observer = await get('events');
  assert.equal((await observer.next('live')).revision,first.revision);
  await save(file,source('Draft',0.15));
  const second = await stream.next('live');
  assert.equal((await observer.next('live')).revision,second.revision);
  assert.notEqual(second.revision,first.revision);
  assert.equal((await get(data(first.revision))).status,409);
  const delta = decode(await get(data(second.revision,first.revision)));
  assert.equal(delta.reused,2);
  assert.equal(Object.keys(delta.offsets).length,1);
  assert.ok(delta.offsets[delta.meshes[delta.nodes.find(n=>n.name==='wheel').mesh].key]);
  assert.deepEqual(delta.textures,frame.textures);
  const old = scene(frame);
  old.pose(0.25);
  assert.deepEqual(changeList(old,scene(frame)),[]);
  assert.deepEqual(changeList(old,scene(delta)).map(p=>[p.name,p.kinds]),[['wheel',['Geometry']]]);

  await save(file,'asset Draft:\n    wheel = cylinder(\n');
  const error = await stream.next('error');
  assert.equal(error.revision,second.revision);
  assert.ok(error.error);
  assert.deepEqual(decode(await get(data(second.revision))).meshes,delta.meshes);
  await save(file,source('Draft',0.2));
  const repaired = await stream.next('live');
  assert.notEqual(repaired.revision,second.revision);
  const changes = decode(await get(data(repaired.revision,second.revision)));
  assert.equal(Object.keys(changes.offsets).length,1);
  const full = decode(await get(data(repaired.revision,first.revision)));
  assert.deepEqual(full.offsets,decode(await get(data(repaired.revision))).offsets);
  assert.ok(Object.keys(full.offsets).length>1);

  await save(include,finish('#993322'));
  const material = await stream.next('live');
  const paint = decode(await get(data(material.revision,repaired.revision)));
  assert.deepEqual(paint.meshes,full.meshes);
  assert.deepEqual(changeList(scene(delta),scene(full)).map(p=>p.name),['wheel']);
  assert.deepEqual(changeList(scene(full),scene(paint)).map(p=>p.kinds),Array(3).fill(['Finish']));
  assert.deepEqual(changeList(scene(full),scene({...paint,lod:1})),[]);
  const moved = structuredClone(paint);
  moved.nodes.find(n=>n.name==='stud').translation[1] += .02;
  assert.deepEqual(changeList(scene(paint),scene(moved)).map(p=>[p.name,p.kinds]),[['stud',['Moved']]]);
  // Procedural finish color is baked into the base-color map.
  assert.notEqual(paint.textures[0],full.textures[0]);
  assert.deepEqual(Object.keys(paint.offsets), [paint.textures[0]]);
  await rm(file);
  assert.equal((await stream.next('waiting')).revision,material.revision);
  await save(file,source('Draft',0.22));
  assert.notEqual((await stream.next('live')).revision,material.revision);
});

test('independent source tabs, session and LOD revisions, and review plan edits', async t => {
  const folder = await mkdtemp(join(scratch,'levels-'));
  const file = join(folder,'levels.mesh');
  const other = join(folder,'other.mesh');
  await save(join(folder,'finish.mesh'),finish('#224488'));
  await save(file,source('Levels'));
  await save(other,source('Other',0.17));
  const get = await session(t,[{file,name:'Levels'},{file:other,name:'Other'}]);
  const isolated = await session(t,[{file,name:'Independent'}]);
  const stream = await get('events');
  const original = await stream.next('live');
  const base = decode(await get(data(original.revision)));
  const otherTab = await (await get('events?tab=1')).next('live');
  assert.equal(decode(await get(data(otherTab.revision,'',1))).name,'Other');
  assert.equal((await get(data(original.revision,'',1))).status,409);
  assert.equal((await isolated(data(original.revision))).status,409);
  const isolatedRevision = await (await isolated('events')).next('live');
  assert.notEqual(original.revision,isolatedRevision.revision);
  assert.equal((await isolated(data(original.revision))).status,409);
  const triangles = m => m.meshes.reduce((sum,mesh)=>sum+mesh.count/3,0);
  let cost = triangles(base);
  for (const lod of [1,2]) {
    const level = await (await get('events?lod='+lod)).next('live');
    const info = decode(await get(data(level.revision,'',0,lod)));
    assert.equal(info.lod,lod);
    assert.ok(triangles(info)<cost);
    cost = triangles(info);
    assert.equal(info.nodes.some(n=>n.name==='stud'),lod===1);
    assert.equal((await get(data(level.revision))).status,409);
  }
  const clean = await get(audit(original.revision));
  assert.equal(clean.status,200);
  assert.equal(clean.json.ok,true);
  assert.deepEqual((await get(audit(original.revision))).bytes,clean.bytes);
  const zone = {name:'Hub',deny:['wheel'],view:{
    width:65,projection:'orthographic',position:[0,0.05,1],target:[0,0.05,0],crop:[32,32,1,1]
  }};
  const plan = testPlan([
    ...[0,0.01,0.02].map(x => ({
      zone:sightline('support',{origin:[x,0.05,1],direction:[0,0,-1],up:[0,1,0]},1)
    })),
    {pair:['support','wheel']}
  ]);
  plan.zones.unshift(zone);
  await save(join(folder,'levels.review.json'),JSON.stringify(plan));
  const edited = await stream.next('live');
  assert.equal((await get(audit(original.revision))).status,409);
  const report = (await get(audit(edited.revision))).json;
  assert.equal(report.ok,false);
  assert.match(report.review_plan_id,/^[0-9a-f]{64}$/);
  assert.notEqual(report.review_plan_id,clean.json.review_plan_id);
  assert.equal(report.issues[0].part,'wheel');
  assert.equal(report.issues[0].zone,'Hub');
  assert.equal(report.issues.filter(i=>i.kind==='exposure').length,4);
  assert.equal(report.issues[3].part,'wheel');
  assert.ok(report.issues[3].camera);
  assert.equal(report.issues[3].view,undefined);
  assert.deepEqual(decode(await get(data(edited.revision,original.revision))).offsets,{});
});

test('GLB tabs retain the last good model on corrupt input and reload independently', async t => {
  const folder = await mkdtemp(join(scratch,'glb-'));
  await save(join(folder,'finish.mesh'),finish('#446688'));
  const files = [];
  const glbs = [];
  for (const name of ['One','Two']) {
    const sourceFile = join(folder,name+'.mesh');
    await save(sourceFile,source(name));
    const file = join(folder,name+'.glb');
    const bytes = execFileSync(binary,['live-glb',sourceFile],{stdio:['ignore','pipe','pipe']});
    await save(file,bytes);
    files.push({file,name});
    glbs.push(bytes);
  }
  const get = await session(t,files);
  const stream = await get('events');
  const original = await stream.next('live');
  assert.equal(decode(await get(data(original.revision))).name,'One');
  assert.equal((await get(audit(original.revision))).status,400);
  const second = await (await get('events?tab=1')).next('live');
  await save(files[0].file,Buffer.concat(glbs));
  assert.match((await stream.next('error')).error,/incomplete/);
  assert.equal(decode(await get(data(original.revision))).name,'One');
  await save(files[0].file,glbs[1]);
  const repaired = await stream.next('live');
  assert.equal(decode(await get(data(repaired.revision))).name,'Two');
  assert.equal(decode(await get(data(second.revision,'',1))).name,'Two');
  for (const length of [0,8,glbs[0].length-1])
    assert.throws(()=>parseGlb(glbs[0].subarray(0,length)),/incomplete/);
  const tab = parseGlb(await readFile(files[0].file));
  tab.doc.bufferViews[0].byteOffset=tab.binary.length;
  assert.throws(()=>indexModel(tab),/buffer range/);
});

test('older GLBs without normal maps receive orthogonal unit tangents', async () => {
  const file = join(scratch,'plain.mesh');
  await save(file,'asset Plain:\n    paint = material("#FAFAFA")\n    body = box(1,1,1).material(paint)\n');
  const tab = parseGlb(execFileSync(binary,['live-glb',file]));
  const primitive = tab.doc.meshes[0].primitives[0];
  delete primitive.attributes.TANGENT;
  const { info, blocks } = indexModel(tab);
  const [,normals,,,tangents] = blocks.get(info.meshes[0].key);
  for (let i=0; i<info.meshes[0].vertices; i++) {
    const n = [0,4,8].map(j=>normals.readFloatLE(12*i+j));
    const t = [0,4,8].map(j=>tangents.readFloatLE(16*i+j));
    assert.ok(Math.abs(Math.hypot(...t)-1)<1e-6);
    assert.ok(Math.abs(t.reduce((sum,v,j)=>sum+v*n[j],0))<1e-6);
    assert.equal(tangents.readFloatLE(16*i+12),1);
  }
});

test('JSON source tracks a missing, replaced and corrupt external map', async t => {
  const folder = await mkdtemp(join(scratch,'maps-'));
  const file = join(folder,'paint.json');
  const texture = join(folder,'paint.png');
  const plate = await readFile(new URL('../../examples/materials/plate.png',import.meta.url));
  const tread = await readFile(new URL('../../examples/f40/Tread.png',import.meta.url));
  await save(file,JSON.stringify({
    name:'Painted',
    materials:{coat:{color:'#ffffff',roughness:0.5,albedo_map:'paint.png'}},
    parts:[{id:'door',material:'coat',form:{box:{width:1,height:1,depth:0.1}}}],
  }));
  const get = await session(t,[{file,name:'Painted'}]);
  const stream = await get('events');
  assert.match((await stream.next('error')).error,/paint\.png/);
  await save(texture,plate);
  const first = await stream.next('live');
  const initial = decode(await get(data(first.revision)));
  assert.equal(initial.textures.length,1);
  await save(texture,Buffer.from('bad PNG'));
  assert.equal((await stream.next('error')).revision,first.revision);
  await save(texture,tread);
  const second = await stream.next('live');
  const updated = decode(await get(data(second.revision,first.revision)));
  assert.deepEqual(updated.meshes,initial.meshes);
  assert.notDeepEqual(updated.textures,initial.textures);
  assert.deepEqual(Object.keys(updated.offsets),updated.textures);
});

test('hinge previews keep the authored pose until play and carry attached parts', async () => {
  const file = join(scratch, 'hinge.mesh');
  await writeFile(file, `asset Hinge:
    m = material()
    door = box(1,1,1).material(m).pivot([0,1,0]).offset(y=2)
        .hinge("z", 0, 90, duration=2, samples=3)
    handle = box(0.1,0.1,0.1).material(m).attach(door.origin).offset(x=0.25)
`);
  const model = parseGlb(execFileSync(binary, ['live-glb', file]));
  const { info } = indexModel(model);
  const code = await readFile(new URL('./gpu.js', import.meta.url));
  const { scene } = await import('data:text/javascript;base64,' + code.toString('base64'));
  const view = scene(info);
  assert.ok(view.animated);
  assert.equal(view.parts[0].node.extras.spinRpm, null);
  const check = (idx, x, y) => {
    const m = view.parts[idx].matrix;
    assert.ok(Math.abs(m[12] - x) < 1e-6 && Math.abs(m[13] - y) < 1e-6);
  };
  check(0, 0, 1);
  view.pose(2);
  check(0, 1, 2);
  check(1, 1, 2.25);
  view.pose(3);
  check(0, Math.SQRT1_2, 2 - Math.SQRT1_2);
  view.pose(0);
  check(0, 0, 1);
});

test('live satin trackpad keeps planar highlights after UV splitting and tangent export', async () => {
  const file = join(scratch, 'satin.mesh');
  await save(file, `asset Deck:
    satin = material("#97979C",0.47,0.49,grain=0.034,normal_scale=0.11,tile=[25mm,25mm])
    pad = loft([[0,159.96mm,98.54mm,6.04mm],[0.24mm,159.96mm,98.54mm,6.04mm],
        [0.33mm,159.67mm,98.25mm,5.91mm],[0.335mm,159.32mm,97.9mm,5.72mm]]).material(satin)
`);
  const glb = execFileSync(binary, ['live-glb', file], { maxBuffer: 8 << 20 });
  const { info, blocks } = indexModel(parseGlb(glb));
  const mesh = info.meshes[0];
  const material = info.materials[mesh.material];
  assert.ok(material.normalTexture && material.pbrMetallicRoughness.metallicRoughnessTexture);
  const [positions, normals, , , tangents] = blocks.get(mesh.key);
  let samples = 0;
  for (let i = 0; i < mesh.vertices; i++) {
    if (positions.readFloatLE(i * 12 + 4) < mesh.max[1] - 1e-8) continue;
    assert.equal(normals.readFloatLE(i * 12 + 4), 1);
    assert.ok(Math.abs(tangents.readFloatLE(i * 16 + 4)) < 1e-6);
    samples++;
  }
  assert.ok(samples > 4);
});

test('registered sessions serve both calibrated RGBE environments and no arbitrary HDR files', async t => {
  const get = await session(t, [{ file: join(scratch, 'bench.mesh'), name: 'Bench' }]);
  assert.equal((await get('reference.mjs')).status, 200);
  assert.equal((await get('other.hdr')).status, 404);
  assert.equal((await get('light/studio_small_03.hdr')).status, 404);
  const code = await readFile(new URL('./gpu.js', import.meta.url));
  const { readHDR, balancePanorama } = await import('data:text/javascript;base64,' + code.toString('base64'));
  for (const [file, preset] of [['studio_small_03.hdr',0], ['peppermint_powerplant.hdr',4]]) {
    const response = await get(file);
    assert.equal(response.status, 200);
    assert.equal(response.headers['content-type'], 'image/vnd.radiance');
    const {w,h,rgba} = readHDR(response.bytes);
    assert.equal(w, 2*h);
    balancePanorama(rgba,preset,w,h);
    let peak = 0, average = 0;
    for(let i=0;i<rgba.length;i+=4) {
      peak=Math.max(peak,rgba[i+1]);
      average+=rgba[i+1];
    }
    assert.ok(peak>8 && peak<50);
    assert.ok(average/(w*h)>.08 && average/(w*h)<1.5);
  }
});

test('calibration materials and their clearcoat channels reach the live renderer', async () => {
  const file=join(cwd, 'examples', 'Calibration.mesh');
  const {info,blocks}=indexModel(parseGlb(execFileSync(binary, ['live-glb',file],{maxBuffer:64<<20})));
  const byName=Object.fromEntries(info.materials.map(m=>[m.name,m]));
  for (const name of ['chrome','raw','lacquer','rubber','porcelain','glass','brushed_aluminium','leather'])
    assert.ok(byName[name],name);
  assert.ok(byName.chrome.pbrMetallicRoughness.roughnessFactor<0.1);
  const coat=byName.lacquer.extensions.KHR_materials_clearcoat;
  assert.ok(coat.clearcoatFactor>.8);
  assert.equal(coat.clearcoatTexture.index, coat.clearcoatRoughnessTexture.index);
  assert.ok(blocks.has(info.textures[coat.clearcoatTexture.index]));
  assert.ok(!byName.raw.extensions?.KHR_materials_clearcoat);
  assert.ok(byName.glass.extensions.KHR_materials_transmission.transmissionFactor>.95);
});

test('viewer delivers the sculpt stream, matched camera and generated review evidence', async t=>{
  const file=join(cwd, 'examples/StudioRadio.mesh');
  const get=await session(t,[{file,name:'StudioRadio'}]);
  const stream=await get('events');
  const {revision}=await stream.next('live');
  const model=decode(await get(data(revision)));
  assert.equal(model.sculpts[0].part,'strap');
  assert.ok(model.sculpts[0].moved_vertices>0);
  assert.equal(model.sculpts[0].sections.length,2);
  const review=(await get(audit(revision))).json;
  assert.equal(review.ok,true,JSON.stringify(review.error??review.failed_depths));
  assert.equal(review.unchecked,0);
  assert.equal(review.evidence.length,5);
  assert.equal(review.sculpts[0].state,"passed");
  for(const row of review.evidence) {
    assert.equal(row.state,'passed');
    assert.ok(row.camera.position);
    assert.equal(row.images.length,row.kind==='Depth'?3:1);
    assert.match(row.images[0].src,/^data:image\/png;base64,iVBOR/);
  }
  assert.ok(review.evidence.find(r=>r.holdout).worst.error_px<1);
});

test('slide uses the local axis, carries children and returns to the authored pose', async () => {
  const file = join(scratch, 'slide.mesh');
  await writeFile(file, `asset Slide:
    m = material()
    door = box(1,1,1).material(m).rotate(z=90).offset(y=2)
        .slide("x", 3, duration=1, clip="open")
    handle = box(.1,.1,.1).material(m).attach(door.origin).offset(x=.25)
`);
  const model = parseGlb(execFileSync(binary, ['live-glb', file]));
  const { info } = indexModel(model);
  const code = await readFile(new URL('./gpu.js', import.meta.url));
  const { scene } = await import('data:text/javascript;base64,' + code.toString('base64'));
  const view = scene(info);
  assert.ok(view.animated);
  for (const [time, y] of [[0,2],[0.5,3.5],[1,5],[2,2]]) {
    view.pose(time);
    for (const [i, offset] of [0,.25].entries()) {
      const m = view.parts[i].matrix;
      assert.ok(Math.abs(m[12]) < 1e-6 && Math.abs(m[13] - y - offset) < 1e-6);
    }
  }
});

test('live physical review distinguishes leads from fit failures and clears both on repair', async t => {
  const folder = await mkdtemp(join(scratch, 'physical-'));
  const file = join(folder, 'Bearing.mesh');
  const model = (mount, x) => `asset Bearing:
    m = material()
    guard = box(40mm,2mm,25mm,.1mm).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).${mount}.offset(x=${x}mm)
`;
  await save(file, model('attach(guard.top)', 18));
  const get = await session(t, [{file,name:'Bearing'}]);
  const stream = await get('events');
  const next = async () => (await get(audit((await stream.next('live')).revision))).json;
  const lead = await next();
  assert.equal(lead.ok, true, JSON.stringify(lead));
  assert.equal(lead.physical.findings[0].kind, 'partial_bearing');
  const seat = 'seat(guard.top,radius=2.9mm)';
  await save(file, model(seat, 18));
  const bad = await next();
  assert.equal(bad.ok, false, JSON.stringify(bad));
  assert.equal(bad.coverage.fits.failed, 1);
  assert.equal(bad.fit_examples.find(row => !row.ok).part, 'head');
  await save(file, model(seat, 13));
  const fixed = await next();
  assert.equal(fixed.ok, true);
  assert.equal(fixed.coverage.fits.state, 'passed');
  assert.equal(fixed.physical.groups, 0);
});

test('trials are revision-bound, read-only and preserve the protected assembly', async t => {
  const folder = await mkdtemp(join(scratch,"owner's model-"));
  const file = join(folder,'Test.mesh');
  const source = `asset Bearing:
    shift = 12mm
    m = material()
    guard = box(40mm,2mm,25mm,.1mm).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).seat(guard.top,radius=2.9mm).offset(x=shift)
`;
  await save(file,source);
  const get = await session(t,[{file,name:'Bearing'}]);
  const stream = await get('events');
  const {revision} = await stream.next('live');
  const route = 'trial?' + new URLSearchParams({tab:0,lod:0,revision});
  const send = (payload,headers={}) => get(route,{
    method:'POST',headers:{origin:'http://'+host,'content-type':'application/json',...headers},
    body:JSON.stringify(payload),
  });
  const selected={part:'head'};
  assert.equal((await get(route)).status,403);
  assert.equal((await send(selected,{origin:'https://example.org'})).status,403);
  assert.equal((await send(selected,{'content-type':'text/plain'})).status,403);
  assert.equal((await send({...selected,out:'trash'})).status,400);
  assert.equal((await send({...selected,point:[1,'--out',3]})).status,400);
  const point=[0.015,0.002,0];
  const local=(await send({...selected,point})).json;
  assert.ok(local.witness_m.every((v,i)=>Math.abs(v-point[i])<1e-7));
  assert.ok(Number.isFinite(local.controls[0].surface_gap_mm));
  assert.equal((await send({part:'X'.repeat(9000)})).status,400);
  const found=await send(selected);
  assert.equal(found.status,200,found.bytes.toString().slice(0,200));
  const [control]=found.json.controls;
  assert.equal(control.name,'shift');
  assert.equal(control.unit,'mm');
  assert.ok(Math.abs(control.motion_mm-1)<0.001);
  const trial={...selected,point,control:'shift',value:14,protect:['guard']};
  const proposed=(await send(trial)).json;
  assert.equal(proposed.blocked,false,proposed.error);
  assert.match(proposed.sheet,/^data:image\/png;base64,iVBOR/);
  assert.deepEqual(proposed.changed.parts,['head']);
  assert.ok(proposed.command.includes("owner'\\''s model-"));
  assert.ok(proposed.command.includes(proposed.source_revision));
  assert.equal(proposed.committed,false);
  assert.match(proposed.diff,/shift = 14mm/);
  const blocked=(await send({...trial,value:18})).json;
  assert.equal(blocked.blocked,true);
  assert.equal(blocked.command,undefined);
  assert.equal(blocked.failed_fits,1);
  assert.equal((await send({...trial,protect:['head']})).status,400);
  assert.equal((await send({...trial,value:1000})).status,400);
  assert.equal((await send({...trial,control:'unknown'})).status,400);
  assert.equal(await readFile(file,'utf8'),source);
  await save(file,source.replace('12mm','11mm'));
  assert.equal((await send(trial)).status,409);
  await stream.next('live');
  assert.equal((await send(trial)).status,409);
});

test('review separates a missed seat, blocked sightline and acknowledged geometric overlap', async t => {
  const {rankLeads, acknowledgementKey, changeAcknowledgement, compareReviews} =
    await import('./inspection.mjs');
  const code = await readFile(new URL('./gpu.js', import.meta.url));
  const {scene} = await import('data:text/javascript;base64,' + code.toString('base64'));
  const folder = await mkdtemp(join(scratch, 'intent-'));
  const file=join(folder,'Intent.mesh');
  const build=(slide,screen,insert)=>`asset Intent:
    m = material()
    guard = box(40mm,2mm,25mm,.1mm).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).seat(guard.top,radius=2.9mm).offset(x=${slide}mm)
    screen = box(6mm,6mm,3mm).material(m).offset(x=${screen}mm,z=30mm)
    sleeve = box(12mm,10mm,9mm).material(m).offset(x=55mm)
    insert = cylinder(3mm,15mm).material(m).offset(x=${insert}mm)
`;
  await save(file,build(18,0,55));
  const zone={name:'Opening',deny:['screen'],view:{width:65,projection:'orthographic',
    position:[0,0.001,1],target:[0,0.001,0],crop:[32,32,1,1]}};
  await save(join(folder,'Intent.review.json'),JSON.stringify({zones:[zone]}));
  const get=await session(t,[{file,name:'Intent'}]);
  const stream=await get('events');
  const inspect=async previous=>{
    const {revision}=await stream.next('live');
    const model=scene(decode(await get(data(revision))));
    const report=(await get(audit(revision))).json;
    const fits=report.fit_examples.filter(f=>!f.ok);
    const leads=rankLeads(report.physical,[]);
    const history=compareReviews(previous,revision,report,fits,leads);
    const overlap=leads.find(f=>[f.part,f.other].includes('insert') && [f.part,f.other].includes('sleeve'));
    assert.ok(overlap,JSON.stringify(leads.map(f=>[f.part,f.kind,f.other])));
    const key=acknowledgementKey(overlap,new Map(model.parts.map(p=>[p.name,p])),0);
    assert.ok(key);
    return {key,history,first:[...fits,...report.issues,...leads].slice(0,5),report};
  };
  const broken=await inspect();
  assert.ok(broken.first.some(f=>f.part==='head' && f.missing>0));
  assert.ok(broken.first.some(f=>f.part==='screen' && f.camera));
  const notes=changeAcknowledgement(new Map(),broken.key,'Insert passes through sleeve');
  assert.equal(broken.report.ok,false);
  await save(file,build(12,9,55));
  const fixed=await inspect(broken.history);
  assert.equal(fixed.report.ok,true);
  assert.equal(fixed.history.missing.filter(g=>g.state==='Resolved').length,2);
  assert.ok(notes.has(fixed.key));
  await save(file,build(12,9,56));
  assert.equal(notes.has((await inspect(fixed.history)).key),false);
});

// Run from any directory after cargo build --release --locked.
// Optional: --baseline /path/to/old/meshwright --runs 3. Outputs one JSON object per line.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { build, compilerWorker, packet } from '../viewer/web/model.mjs';

const { values } = parseArgs({options: {baseline: {type:'string'}, runs: {type:'string', default:'3'}}});
const runs = Number(values.runs);
if (!Number.isInteger(runs) || runs < 1 || runs > 100) throw Error('Expected 1–100 runs');
const root = fileURLToPath(new URL('../', import.meta.url));
const examples = join(root, 'examples');
const binary = join(root, 'target/release/meshwright');
const baseline = values.baseline && resolve(values.baseline);
const fixtures = [
  ['motor', 'length = 312mm', 'length = 342mm', true],
  ['macbook-pro-16-m1-pro', null, null, true],
  ['macbook-compact', 'opening = 105deg', 'opening = 116deg'],
  ['ribbon-chair', 'seat_width = 580mm', 'seat_width = 600mm'],
  ['gt3rs', 'material("#08080A",0.56', 'material("#08080A",0.45', true],
];
let encoder;
try { encoder = createRequire(import.meta.url)('tiktoken').get_encoding('o200k_base'); }
catch (e) { if (e.code !== 'MODULE_NOT_FOUND') throw e; }
const size = (text) => ({bytes:Buffer.byteLength(text), tokens:encoder?.encode(text).length});
const median = (a) => {
  a.sort((x,y) => x-y);
  return Math.round((a[Math.floor(a.length/2)] + a[Math.floor((a.length-1)/2)])/2);
};
const digest = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const dir = mkdtempSync(join(root, 'target', 'bench-authoring-'));
function measure(cli, name, file) {
  const output = join(dir, name);
  const timed = (args) => {
    const start = performance.now();
    execFileSync(cli, args, {cwd:dir, stdio:['ignore','ignore','pipe']});
    return performance.now() - start;
  };
  const check = timed(['check', file]);
  const full = timed(['build', file, output, '--all-lods']);
  const report = JSON.parse(readFileSync(join(output,'report.json')));
  const glbs = ['model','lod1','lod2'].map(stem => statSync(join(output,stem+'.glb')).size);
  return {check,full,glbs, triangles:[report.triangles,...report.lods.map(l=>l.triangles)],
    warnings:report.warnings.length, groups:report.contact_groups.length,
    images:['preview.png','sheet.png'].map(f=>digest(join(output,f)))};
}
async function edit(file, source, before, after) {
  const edited = source.replace(before,after);
  if (edited === source) throw Error('Missing fixture control '+before);
  const worker = compilerWorker(file);
  let previous, reused, bytes;
  const times = [];
  try {
    for(let i=0;i<=runs*2;i++) {
      writeFileSync(file,i%2 ? edited : source);
      const start = performance.now();
      const {model,error} = await build({file},previous,worker);
      if (error) throw Error(error);
      bytes = packet(model,previous?.revision).byteLength;
      if(i) times.push(performance.now()-start);
      reused = model.info.reused;
      previous = model;
    }
  } finally { worker.close(); }
  return {before,after,...size(after),attempts:times.length,median_ms:median(times),reused,packet_bytes:bytes};
}
try {
  for(const entry of readdirSync(examples,{withFileTypes:true}))
    if(entry.isDirectory()) symlinkSync(join(examples,entry.name),join(dir,entry.name),'dir');
  for(const [name,before,after,compatible] of fixtures) {
    const file = join(dir,name+'.mesh');
    const source = readFileSync(join(examples,name+'.mesh'),'utf8');
    writeFileSync(file,source);
    const result = {name,runs,sha256:digest(file),source:size(source)};
    if(name === 'macbook-compact') result.with_libraries = size(source.replace(/include "([^"]+)"/g,(_,f)=>readFileSync(join(examples,f),'utf8')));
    if(name === 'macbook-pro-16-m1-pro') result.python_geometry = size(readFileSync(join(examples,'macbook','author.py'),'utf8'));
    const order = [['current',binary]];
    if(baseline && compatible) order.unshift(['previous',baseline]);
    const samples = {};
    for(let i=0;i<runs;i++) {
      for(const [id,cli] of order) (samples[id] ??= []).push(measure(cli,id,file));
      order.reverse();
    }
    for(const [id,rows] of Object.entries(samples)) {
      const {glbs,triangles,groups,warnings} = rows[0];
      result[id] = {check_ms:median(rows.map(r=>r.check)),build_ms:median(rows.map(r=>r.full)),glbs,triangles,groups,warnings};
    }
    if(samples.previous) result.equal_images = samples.current[0].images.map((v,i)=>v===samples.previous[0].images[i]);
    if(before) result.live_edit = await edit(file,source,before,after);
    console.log(JSON.stringify(result));
  }
} finally {
  encoder?.free();
  rmSync(dir,{recursive:true,force:true});
}

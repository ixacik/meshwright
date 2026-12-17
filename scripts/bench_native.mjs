// Replay the local edit from a clean directory, with no sidecars. No network.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { compilerWorker, build, packet } from '../viewer/web/model.mjs';
import { count } from './source.mjs';

const root=fileURLToPath(new URL('../',import.meta.url));
const src=resolve(root,'examples/ScottishFoldNative.mesh');
const tmp=mkdtempSync(resolve(root,'target/native-edit-'));
const file=join(tmp,'Fold.mesh');
const original=readFileSync(src,'utf8');
const changed=original.replace('upper_left = 0mm','upper_left = 1mm');
assert.notEqual(changed,original);
const gpu=readFileSync(join(root,'viewer/web/gpu.js'));
const {restoreGeometry}=await import('data:text/javascript;base64,'+gpu.toString('base64'));
function strandStats(dir) {
  mkdirSync(dir);
  const job=spawnSync(join(root,'target/release/meshwright'),['live-glb',file,'--groom',dir,'1'],
    {stdio:['ignore','ignore','pipe']});
  assert.equal(job.status,0,job.stderr.toString());
  const {grooms:[batch]}=JSON.parse(job.stderr);
  const data=readFileSync(join(dir,batch.file));
  assert.equal(data.length,batch.count*80);
  const hash=createHash('sha256');
  let protectedCount=0, start=0;
  // Include all four control points, radii and linear RGBA for every
  // protected strand, preserving generation order.
  for(let i=0;i<data.length;i+=80) {
    const x=data.readFloatLE(i), y=data.readFloatLE(i+4), z=data.readFloatLE(i+8);
    if(y<.285 || z<.100 || x<.010 || x>.070) protectedCount++;
    else {
      if(start<i)hash.update(data.subarray(start,i));
      start=i+80;
    }
  }
  hash.update(data.subarray(start));
  return {strands:batch.count,protectedCount,sha256:hash.digest('hex')};
}
let worker;
async function frame(source,previous) {
  writeFileSync(file,source);
  worker??=compilerWorker(file);
  const t=performance.now();
  const result=await build({file},previous,worker);
  assert.ifError(result.error);
  assert.deepEqual(result.dependencies,[file]);
  return {model:result.model,ms:Math.round(performance.now()-t)};
}
try {
  const a=await frame(original);
  const b=await frame(changed,a.model);
  const full=packet(b.model);
  const delta=packet(b.model,a.model.revision);
  const header=delta.readUInt32LE(0)+4;
  const meta=JSON.parse(delta.toString('utf8',4,header));
  const parts=[];
  for(const [key,arrays] of b.model.blocks) {
    const d=meta.deltas[key];
    const off=meta.offsets[key];
    if(!off) {
      assert.deepEqual(a.model.blocks.get(key),arrays);
      continue;
    }
    const raw=delta.subarray(header+off[0],header+off[0]+off[1]);
    const exact=d?Buffer.from(restoreGeometry(Buffer.concat(a.model.blocks.get(d[0])),raw,d[1])):raw;
    assert.ok(exact.equals(Buffer.concat(arrays)),'Reconstructed resource differs from full snapshot');
    const names=meta.nodes.filter(n=>meta.meshes[n.mesh]?.key===key).map(n=>n.name);
    parts.push({names,bytes:raw.length,full:exact.length});
  }
  assert.deepEqual(packet(b.model,'stale'),full);
  const result={cold_ms:a.ms,edit_ms:b.ms,full:full.length,delta:delta.length,
    fraction:delta.length/full.length,header,parts};
  console.log(JSON.stringify(result));
  assert.ok(result.fraction<.1,'Edit exceeded ten percent of a full snapshot');
  const restored=await frame(original,b.model);
  assert.deepEqual(restored.model.info.meshes,a.model.info.meshes);
  worker.close();
  if(!process.argv.includes('--packet-only')){
    const before=strandStats(join(tmp,'before'));
    writeFileSync(file,changed);
    const after=strandStats(join(tmp,'after'));
    console.log(JSON.stringify({before,after}));
    assert.ok(before.protectedCount>1800000);
    assert.equal(before.protectedCount,after.protectedCount);
    assert.equal(before.sha256,after.sha256);
    console.log(JSON.stringify(count(src)));
  }
} finally {
  worker?.close();
  rmSync(tmp,{recursive:true,force:true});
}

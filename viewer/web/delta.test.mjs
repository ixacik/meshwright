import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { difference } from './delta.mjs';
import { packet } from './model.mjs';
const code = await readFile(new URL('./gpu.js', import.meta.url));
const { restoreGeometry } = await import('data:text/javascript;base64,' + code.toString('base64'));

test('local remesh with shifted indices is bit exact and stale bases get full snapshots', () => {
  const block = n=>Buffer.from(Uint32Array.from({length:n},(_,i)=>Math.imul(i,1234567)).buffer);
  const a = block(34000), b = block(17000);
  const old = [a,b];
  const next = [Buffer.concat([a.subarray(0,5312),block(9),a.subarray(5312)]), Buffer.from(b)];
  for(let i=4120;i<b.length;i+=4) next[1].writeUInt32LE((b.readUInt32LE(i)+3)>>>0,i);
  const data = difference(old,next);
  const expected = Buffer.concat(next);
  assert.ok(data.length < expected.length/10);
  assert.deepEqual(Buffer.from(restoreGeometry(Buffer.concat(old),data,expected.length)), expected);
  const model = { info:{}, base:'A', prior:new Set(['old']), blocks:new Map([['new',next]]),
    patches:new Map([['new',{key:'old',data}]]) };
  const full = packet(model);
  assert.deepEqual(packet(model,'stale'),full);
  assert.ok(packet(model,'A').length < full.length/10);
  assert.throws(()=>restoreGeometry(Buffer.concat(old),data.subarray(0,-4),expected.length));
  assert.equal(difference([block(42)],[a]),undefined);
});

test('mixed literal and copied runs restore discontinuities including negative shifts',()=>{
  let h=48737;
  const rand=()=>h=Math.imul(h,1664525)+1013904223>>>0;
  for(let trial=0;trial<20;trial++){
    const a=Uint32Array.from({length:22000},rand);
    const b=a.slice();
    for(let i=0;i<46;i++){
      const start=rand()%20000;
      b.fill(rand(),start,start+rand()%128);
    }
    const indices=Uint32Array.from(a,x=>x-36);
    const old=[Buffer.from(a.buffer),Buffer.from(a.buffer)];
    const next=[Buffer.from(b.buffer),Buffer.from(indices.buffer)];
    const delta=difference(old,next);
    const expected=Buffer.concat(next);
    assert.deepEqual(Buffer.from(restoreGeometry(Buffer.concat(old),delta,expected.length)),expected);
  }
});

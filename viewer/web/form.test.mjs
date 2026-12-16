import test from 'node:test';
import assert from 'node:assert/strict';
import { sliceParts, profileLines } from './form.mjs';
import { matchPlan } from './reference.mjs';

test('section coordinates follow a rotated and translated part regardless of materials', () => {
  const part = {
    corners:[[3,5,7],[5,7,9]],
    matrix:[0,1,0,0,-1,0,0,0,0,0,1,0,5,5,7,1],
    mesh:{gpu:{points:[0,0,0,2,0,0,0,2,2],indices:[0,1,2]}},
  };
  assert.deepEqual(sliceParts([part],0,4).lines,[[[8,6],[8,5]]]);
  assert.deepEqual(sliceParts([part],1,6).lines,[[[5,7],[4,8]]]);
  assert.deepEqual(sliceParts([part],2,8).lines,[[[4,6],[4,5]]]);
  assert.deepEqual(sliceParts([part],0,1).lines,[]);
  assert.deepEqual(sliceParts([{...part,mat:{texture:1}}],0,4),sliceParts([part],0,4));
});
test('local section plots leave gaps where samples were missing',()=>{
  const vals=Array(33).fill(null);
  vals[0]=1; vals[1]=0; vals[3]=3;
  const lines=profileLines({center:[0,0,9],radii:[1,1,8]}, {axis:'z',before:vals},'before');
  assert.deepEqual(lines,[[[1,1],[1.5,0]]]);
});
test('captured views retain aligned photos, fixed landmarks, limits and a holdout',()=>{
  const a={name:'face',photo_png:'ABCD',camera:{landmarks:[{anchor:'face.top',pixel:[55,70]}]}};
  const b={...a,name:'test',holdout:true};
  assert.deepEqual(matchPlan([a,b],1,4,true),{target_px:1,max_landmark_px:4,require_holdout:true,views:[a,b]});
  assert.throws(()=>matchPlan([b],1,4,true),/fitting view/);
  assert.throws(()=>matchPlan([a],1,4,true),/holdout/);
  assert.throws(()=>matchPlan([a,{...b,name:'FACE'}],1,4,true),/distinct/);
  assert.throws(()=>matchPlan([a],NaN,4,false),/limits/);
  assert.throws(()=>matchPlan([{...a,camera:{}}],0,0,false),/landmark/);
});

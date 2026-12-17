import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { finishSummary, dragAxis, dragValue, trialRequest, previewSummary, trialTools } from './trial.mjs';

const selection = {tab:2,lod:0,revision:'v+5',part:'outlet_wall',parts:[{name:'window_cover'}]};
const control = {name:'vent',center_shift_mm:[1,0,0],value:0.08,min:-0.08,max:0.24,step:0.0008,unit:'',via:['outlet'],motion_mm:0.96,changed:5};
const result = {ok:true,control:'vent',from:0.08,to:0.12,unit:'',changed:{count:5,parts:['outlet_wall']},
  diff:'- vent = .08\n+ vent = 0.12',sheet:'data:image/png;base64,IA==',status:'discovery_only',
  review_failures:0,failed_fits:0,blocked:false,command:'./mw history model.mesh prepare'};

test('trial requests bind to the selected revision, use native units and enforce bounds', () => {
  const discovery = trialRequest(selection);
  assert.equal(discovery.url,'trial?tab=2&lod=0&revision=v%2B5');
  assert.deepEqual(JSON.parse(discovery.options.body),{part:'outlet_wall'});
  const hit = {...selection,point:[0.02,0.03,-0.01]};
  assert.deepEqual(JSON.parse(trialRequest(hit).options.body).point, hit.point);
  assert.deepEqual(JSON.parse(trialRequest(hit,control,0.1).options.body).point, hit.point);
  const trial = trialRequest(selection,control,0.12,['window_cover']);
  assert.equal(trial.options.method,'POST');
  assert.deepEqual(JSON.parse(trial.options.body),
    {part:'outlet_wall',control:'vent',value:0.12,protect:['window_cover']});
  for (const n of [NaN,Infinity,-0.081,0.25,control.value]) {
    assert.throws(()=>trialRequest(selection,control,n));
  }
  assert.throws(()=>trialRequest(selection,control,0.1,Array(17).fill('id')));
  assert.match(previewSummary(result),/Preview only · discovery only/);
  assert.match(previewSummary({...result,blocked:true}),/Blocked/);
});

const view = {
  matrix:[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1], center:[0,0,0], width:1000, height:800,
};

test('projected handle follows the probe direction, ignores perpendicular motion and stays bounded', () => {
  const horizontal = dragAxis(view,control);
  assert.deepEqual(horizontal.origin,[500,400]);
  assert.equal(dragValue(horizontal,control,25,170),0.12);
  assert.equal(dragValue(horizontal,control,-1000,0),control.min);
  assert.equal(dragValue(horizontal,control,1000,0),control.max);
  const up = dragAxis(view,{...control,center_shift_mm:[0,1,0]});
  assert.equal(dragValue(up,control,99,-20),0.12);
  assert.equal(dragAxis(view,{...control,center_shift_mm:[0,0,1]}),null);
  assert.equal(dragAxis({...view,center:[0,0,-2]},control),null);
  assert.equal(dragAxis(null,control),null);
});

test('finish display preserves scale, warnings and zero values', () => {
  const f = {brush:{implicit:true,spacing_um:80,depth_um:1.5,direction_deg:0},
    tile_m:[0.0320000015,0.00256],roughness_range:[0,0.3],peak_slope:0,warnings:['wide_roughness_range']};
  assert.equal(finishSummary(f), [
    'Nominal brush 80 µm pitch · 1.5 µm deep · 0°','Tile 32 × 2.56 mm',
    'Roughness 0 – 0.3','Peak normal slope 0','Check wide roughness range'
  ].join('\n'));
  assert.equal(finishSummary({tile_m:[],brush:null}),'');
  assert.equal(finishSummary(null),'');
});

test('changing selection cancels an outstanding trial and hides stale command and image', async t => {
  const html = await readFile(new URL('./index.html',import.meta.url),'utf8');
  const fields = Object.fromEntries([...html.matchAll(/id="(trial\w+|openTrial)"/g)].map(([,id])=>[id,{
    hidden:true,dataset:{},style:{},setAttribute(){},setPointerCapture(){},hasPointerCapture(){return false;},selectedOptions:[], selectedIndex:0, replaceChildren(){}, removeAttribute(k){delete this[k];},
  }]));
  const previous = {document:globalThis.document,Option:globalThis.Option,fetch:globalThis.fetch};
  t.after(() => {
    for (const [k,v] of Object.entries(previous)) {
      if (v === undefined) delete globalThis[k];
      else globalThis[k] = v;
    }
  });
  globalThis.document = {getElementById:id=>fields[id]};
  globalThis.Option = class {};
  let frame = view;
  const tool = trialTools(()=>frame);
  const reply = v => ({ok:true,text:async()=>JSON.stringify(v)});
  const discover = async () => {
    globalThis.fetch = async()=>reply({ok:true,controls:[control]});
    await fields.trialDiscover.onclick();
    fields.trialValue.valueAsNumber = 0.12;
  };
  tool.refresh({...selection,part:'wall',parts:[{name:'wall',mat:{name:'satin',
    extras:{meshwright:{finish:{tile_m:[0.032,0.00256]}}}}}]});
  assert.equal(fields.trialFinish.hidden,false);
  globalThis.fetch = async()=>reply({ok:true,controls:[],material_source:{
    source:'metal.mesh:2',operations:['material','brushing'],parameters:[{name:'pitch',literal:'80um'}]}});
  await fields.trialDiscover.onclick();
  assert.match(fields.trialMaterial.textContent,/metal.mesh:2.*pitch = 80um/s);
  tool.refresh(selection);
  assert.equal(fields.trialFinish.hidden,true);
  assert.equal(fields.trialMaterial.textContent,'');
  await discover();
  assert.equal(fields.trialEditor.hidden,false);
  globalThis.fetch = async()=>reply(result);
  await fields.trialPreview.onclick();
  assert.equal(fields.trialResult.hidden,false);
  assert.equal(fields.trialImage.src,result.sheet);
  assert.equal(fields.trialDiff.textContent,result.diff);
  assert.equal(fields.trialCopy.hidden,false);
  fields.trialSlider.valueAsNumber=0.13251;
  fields.trialSlider.oninput();
  assert.equal(fields.trialValue.value,0.1328);
  assert.equal(fields.trialResult.hidden,true);
  globalThis.fetch = async()=>reply({...result,blocked:true});
  await fields.trialPreview.onclick();
  assert.equal(fields.trialCopy.hidden,true);
  let deliver, signal;
  globalThis.fetch = (_,options) => new Promise(resolve => {deliver=resolve;signal=options.signal;});
  const pending = fields.trialPreview.onclick();
  tool.refresh({...selection,revision:'v+6'});
  assert.equal(signal.aborted,true);
  deliver(reply(result));
  await pending;
  assert.equal(fields.trialEditor.hidden,true);
  assert.equal(fields.trialImage.src,undefined);
  assert.equal(fields.trialResult.hidden,true);
  await discover();
  Object.defineProperty(fields.trialValue,'valueAsNumber',{get(){return Number(this.value);}});
  const sent = [];
  globalThis.fetch = async (_, options) => {sent.push(JSON.parse(options.body)); return reply(result);};
  const {trialGrip:grip,trialArm:arm} = fields;
  const start = {pointerId:3,button:0,clientX:500,clientY:400};
  const end = {...start,clientX:525};
  arm.onclick();
  assert.equal(grip.hidden,false);
  grip.onpointerdown(start);
  grip.onpointermove(end);
  assert.equal(fields.trialValue.value,0.12);
  assert.equal(tool.stopDrag(),true);
  assert.equal(fields.trialValue.value,control.value);
  grip.onpointerup(end);
  assert.equal(sent.length,0);
  arm.onclick();
  grip.onpointerdown(start);
  frame = {...view,width:880};
  grip.onpointerup(end);
  assert.equal(grip.hidden,true);
  assert.equal(sent.length,0);
  frame = view;
  arm.onclick();
  grip.onpointerdown(start);
  grip.onpointermove(end);
  assert.equal(sent.length,0);
  grip.onpointerup(end);
  assert.equal(sent.length,1);
  assert.equal(sent[0].value,0.12);
  assert.equal(grip.hidden,true);
  fields.trialCancel.onclick();
  assert.equal(fields.trialEditor.hidden,true);
  assert.equal(fields.trialDiscover.hidden,false);
  tool.refresh(null);
  assert.equal(fields.trialPanel.hidden,true);
});

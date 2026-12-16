'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { frame, pixel, controls, feature, validate } = require('./trace.js');

test('reference coordinates include centering and inverse pan and zoom', () => {
  assert.deepEqual(frame(2000,1000,800),[0,200,800,400]);
  assert.deepEqual(frame(1000,2000,800),[200,0,400,800]);
  assert.deepEqual(pixel(350,175,{left:-50,top:-25,width:1600,height:1600},800),[200,100]);
});

test('plan format and invalid measurements', () => {
  const {views} = require('../examples/f40_corner/match.json');
  validate(views);
  assert.throws(()=>validate([views.at(-1)]), /fitting view/);
  assert.throws(()=>validate([{...views[0],fit_camera:true}]), /perspective/);
  assert.throws(()=>controls('width 8 4'),/minimum/);
  assert.throws(()=>feature('line','ridge','a.top\nb.top',[[0,1]]), /two/);
  assert.deepEqual(feature('datum','axle','0,0.12,1',[[7,8]]),{name:'axle',world:[0,0.12,1],pixel:[7,8]});
  assert.deepEqual(controls('/parts/0/offset/0 -1 1'),[{name:'/parts/0/offset/0',min:-1,max:1}]);
});

test('create two views, trace a curve, undo a point, add a landmark and export', async () => {
  const html = fs.readFileSync(path.join(__dirname,'trace.html'),'utf8');
  const js = fs.readFileSync(path.join(__dirname,'trace.js'),'utf8');
  const noop=()=>{};
  let exported;
  class Element {
    constructor(){this.value='';this.style={};this.children=[];}
    replaceChildren(...elements){this.children=elements;this.options=elements;}
    append(...elements){this.children.push(...elements);}
    setAttribute(){}
    click(){}
    getContext(){return new Proxy({},{get:()=>noop});}
    getBoundingClientRect(){return {left:20,top:50,width:450,height:450};}
  }
  const elements=Object.fromEntries([...html.matchAll(/ id="(\w+)"/g)].map(([,id])=>[id,new Element()]));
  const canvas = new Element();
  canvas.width=1536;
  const document={getElementById:id=>elements[id],querySelector:()=>canvas,createElement:()=>new Element()};
  elements.tool.value='point';
  vm.runInNewContext(js, {
    document, Option:Element, window:{addEventListener:noop}, setTimeout:noop,
    createImageBitmap:async()=>({width:2000,height:1000}),
    Blob, URL:{createObjectURL:blob=>{exported=blob;}},
  });
  async function photo(name) {
    await elements.image.onclick();
    elements.file.files=[{name}];
    await elements.file.onchange();
  }
  const click=(clientX,clientY)=>canvas.onpointerdown({button:0,clientX,clientY});
  await photo('a.png');
  elements.name.value='center';
  elements.anchor.value='rim.center';
  click(245,275);
  await elements.commit.onclick();
  await elements.add.onclick();
  await photo('b.png');
  elements.holdout.checked=true;
  elements.tool.value='line';
  elements.tool.onchange();
  elements.name.value='boundary';
  elements.anchor.value='skin.surface(0,0.5)\nskin.surface(1,0.5)';
  click(120,200); click(200,100);
  elements.undo.onclick(); click(320,200);
  await elements.commit.onclick();
  elements.controls.value='crown 600 700';
  await elements.save.onclick();
  assert.ok(exported,elements.message.textContent);
  const plan=JSON.parse(await exported.text());
  validate(plan.views);
  assert.equal(plan.views.length,2);
  assert.equal(plan.views[0].photo,'a.png');
  assert.deepEqual(plan.views[0].camera.landmarks,[{name:'center',anchor:'rim.center',pixel:[450,450]}]);
  assert.equal(plan.views[1].holdout,true);
  assert.deepEqual(plan.views[1].curves[0].pixels,[[200,300],[600,300]]);
  assert.deepEqual(plan.controls,[{name:'crown',min:600,max:700}]);
});

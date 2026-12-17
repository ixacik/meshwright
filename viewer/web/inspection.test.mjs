import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { project, pickRay, hitPoint, measure, sightline, finding } from './inspection.mjs';

const code = await readFile(new URL('./gpu.js', import.meta.url));
const { Camera, sectionPlane } = await import('data:text/javascript;base64,' + code.toString('base64'));
const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-4, a + ' ≠ ' + b);
for (const projection of ['perspective', 'orthographic']) {
  test(projection + ' rolled and panned pixel centre survives first-hit plan export', () => {
    const model = { span: 4, center: [0, 0, 0] };
    const cam = Camera.fromView({
      position: [1, 1, 3],
      target: [0, 0, 0],
      up: [0.4, 1, 0],
      projection,
      span: 3,
      width: 800,
      crop: [220, 340, 371, 213],
    });
    cam.magnify(1.7);
    const ray = pickRay(cam, model, 860, 500, [333, 202]);
    const point = ray.direction.map((d, i) => ray.origin[i] + d * 3);
    const p = project(cam.projection(model, 860 / 500), point, 860, 500);
    close(p[0], 333.5);
    close(p[1], 500 - 202.5);
    const exported = Camera.fromView(sightline('panel', ray, 4).view);
    const again = pickRay(exported, model, 1, 1, [0, 0]);
    for (let i = 0; i < 3; i++) {
      close(again.origin[i], ray.origin[i]);
      close(again.direction[i], ray.direction[i]);
    }
  });
}

test('rotated and translated part picks the closest triangle, respecting the cut plane', () => {
  const part = {
    matrix: new Float32Array([0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 3, 2, 1, 1]),
    mesh: {
      gpu: {
        points: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 1, 0, 1, 1],
        indices: [0, 1, 2, 3, 4, 5],
      },
    },
  };
  const ray = { origin: [5, 2.25, 0.75], direction: [-1, 0, 0] };
  assert.deepEqual(hitPoint(part, ray), [4, 2.25, 0.75]);
  assert.deepEqual(hitPoint(part, ray, { plane: 3.5 }), [3, 2.25, 0.75]);
  assert.equal(hitPoint(part, ray, { plane: 2 }), null);
  assert.equal(hitPoint(part, ray, { axis: 1, plane: 2.5, sign: -1 }), null);
  const cut = sectionPlane(
    { center: [0, 0, 0], size: [1, 1, 1] },
    { sectionAxis: 2, reverseCut: true, clip: 1 },
  );
  assert.deepEqual(hitPoint(part, ray, cut), [4, 2.25, 0.75]);
  const reverse = { origin: [2, 2.25, 0.75], direction: [1, 0, 0] };
  assert.equal(hitPoint(part, reverse, { cull: true }), null);
});

test('ruler reports world deltas, chord length and sag without dividing by a zero chord', () => {
  const points = [
    [1, 3, 1],
    [4, 7, 1],
    [1, 8, 1],
  ];
  assert.deepEqual(measure(points), {
    delta: [3, 4, 0],
    distance: 5,
    chord: 5,
    foot: [1, 7, 1],
    sag: 3,
  });
  points[2] = points[0];
  assert.deepEqual(measure(points), { delta: [3, 4, 0], distance: 5 });
});

test('issue focus highlights the current parts once and preserves profile samples', () => {
  const points = [
    [0, 1, 2],
    [1, 2, 3],
  ];
  const issue = {
    kind: 'profile',
    part: 'screen',
    related: [{ part: 'rim' }, { part: 'missing' }],
    measurement: { parts: ['rim'], points },
  };
  assert.deepEqual(finding(issue, { parts: [{ name: 'rim' }, { name: 'screen' }] }), {
    kind: 'profile',
    parts: ['screen', 'rim'],
    points,
    position: points[0],
  });
});

test('review leads touching the last edit rank first, including peer examples', async () => {
  const {rankLeads} = await import('./inspection.mjs');
  const scan = {findings:[
    {part:'cap',other:'seal'},
    {part:'pin_a',examples:[['pin_b','plate']]},
    {part:'wheel',other:'axle'},
    {part:'body'},
  ]};
  const ranked = rankLeads(scan, [{name:'axle'}, {name:'pin_b'}]);
  assert.deepEqual(ranked.map(row=>row.part), ['pin_a','wheel','cap','body']);
  assert.deepEqual(ranked.map(row=>row.touchesEdit), [true,true,false,false]);
  assert.deepEqual(ranked[1].related, [{part:'axle'}]);
  assert.equal(scan.findings[0].part,'cap');
});

const reviewFixture = {
  review_plan_id: 'lens-A',
  views: [],
  coverage: {fits:{tested:2,failed:1},visibility:{tested:1}},
  physical:{scan_truncated:false,omitted_groups:0},
};

test('review compares group identities across revisions and keeps the same result on replay', async () => {
  const {compareReviews} = await import('./inspection.mjs');
  const issue = {part:'cap',zone:'vent',kind:'exposure',pixels:2};
  const fit = {part:'bolt',host:'frame',kind:'seat'};
  const scan = {part:'arm',other:'pin',kind:'crossing'};
  const initial = compareReviews(null,'v1',{...reviewFixture,issues:[issue,issue]},[fit],[scan]);
  assert.equal(initial.groups.size,3);
  assert.equal(initial.summary,'First review');
  const moved = {...issue,pixels:5};
  const second = compareReviews(initial,'v2',{...reviewFixture,issues:[moved]},[{...fit,part:'nut'}],[scan]);
  assert.equal(second.status('fit',{...fit,part:'nut'}),'New');
  assert.equal(second.status('issue',moved),'Persistent');
  assert.equal(second.status('lead',scan),'Persistent');
  assert.deepEqual(second.missing,[{state:'Resolved',label:'seat · bolt · frame'}]);
  assert.equal(compareReviews(second,'v2',reviewFixture,[],[]),second);
  const plan = compareReviews(second,'v3',{...reviewFixture,review_plan_id:'new plan'},[],[]);
  assert.equal(plan.summary,'Review baseline reset');
  assert.deepEqual(plan.missing,[]);
});

test('missing samples, removed fit tests and incomplete scans cannot establish a fix', async () => {
  const {compareReviews} = await import('./inspection.mjs');
  const fit = {part:'head',kind:'seat'};
  const issue = {part:'body',kind:'clearance'};
  const scan = {part:'rim',other:'case',kind:'partial_bearing'};
  const initial = compareReviews(null,'1',{...reviewFixture,issues:[issue]},[fit],[scan]);
  const limited = compareReviews(initial,'2',{
    ...reviewFixture, omitted:2, physical:{scan_truncated:true},
    coverage:{fits:{tested:1,failed:0},visibility:{tested:1}},
  },[],[]);
  assert.deepEqual(limited.missing.map(row=>row.state),['Unconfirmed','Unconfirmed','Unconfirmed']);
  const third = compareReviews(limited,'3',{...reviewFixture,issues:[issue]},[fit],[scan]);
  assert.equal(third.status('lead',scan),'First seen');
  assert.equal(third.status('issue',issue),'First seen');
  const gone = compareReviews(third,'4',{...reviewFixture,issues:[issue]},[fit],[]);
  assert.deepEqual(gone.missing,[{state:'No longer listed',label:'partial bearing · rim · case'}]);
  const incompleteFits = compareReviews(third,'5',reviewFixture,[],[]);
  assert.equal(incompleteFits.missing.find(x=>x.label.includes('seat')).state,'Unconfirmed');
});

test('advisory notes require all grouped surfaces, exact poses, evidence, detail level and a reason', async () => {
  const {acknowledgementKey,changeAcknowledgement} = await import('./inspection.mjs');
  const parts = new Map(['rim','seat','tab','arm'].map(name =>
    [name,{name,rest:new Float32Array(16),mesh:{key:'geometry-'+name},motion:'idle'}]));
  const lead = {state:'candidate',kind:'crossing',part:'rim',other:'seat',
    position:[1,2,3],pairs:2,affected:2,instances:2,examples:[['rim','seat'],['tab','arm']]};
  const key = (f = lead,lod = 0) => acknowledgementKey({measurement:f},parts,lod);
  const original = key();
  assert.ok(original);
  const data = changeAcknowledgement(new Map(),original,'  Intentional overlap  ');
  assert.equal(data.get(original),'Intentional overlap');
  assert.equal(key({...lead,source:'model.mesh:42'}),original);
  assert.throws(()=>changeAcknowledgement(data,original,'  '));
  assert.throws(()=>changeAcknowledgement(data,null,'Ignore'));
  assert.equal(changeAcknowledgement(data,original,null).size,0);
  assert.equal(data.has(key(lead,1)),false);
  assert.equal(data.has(key({...lead,position:[1,2,3.001]})),false);
  parts.get('arm').rest[12]=.004;
  assert.equal(data.has(key()),false);
  parts.get('arm').rest[12]=0;
  parts.get('seat').mesh.key='new-geometry';
  assert.equal(data.has(key()),false);
  for (const patch of [{state:'failed'},{kind:'seat'},{pairs:3},{instances:5},
      {examples:[['rim','seat'],['rim','seat']]},{examples:[]},{part:'unknown'}])
    assert.equal(key({...lead,...patch}),null);
  const bearing = {...lead,kind:'partial_bearing',pairs:undefined, fraction_supported:.7};
  assert.ok(key(bearing));
  assert.notEqual(key(bearing),key({...bearing,fraction_supported:.8}));
  parts.delete('tab');
  assert.equal(key(),null);
});

test('lead notes survive reload for the same tab, stay inspectable and can be reopened', async t => {
  const {showLeads} = await import('./inspection.mjs');
  const storage = new Map();
  function element(tag) {
    return {tag,children:[],append(...items){this.children.push(...items);},replaceChildren(){this.children=[];}};
  }
  const descriptors = new Map();
  const root = element('div');
  const globals = {
    document:{createElement:element,getElementById:()=>root},
    localStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v)},
    location:{pathname:'/sample-session/'},prompt:()=> 'Threaded insertion',
  };
  t.after(()=> {
    for (const [k,v] of descriptors) {
      if (v) Object.defineProperty(globalThis,k,v);
      else delete globalThis[k];
    }
  });
  for (const [k,v] of Object.entries(globals)) {
    descriptors.set(k,Object.getOwnPropertyDescriptor(globalThis,k));
    Object.defineProperty(globalThis,k,{configurable:true,value:v});
  }
  const lead = {state:'candidate',kind:'crossing',part:'a',other:'b',position:[1,1,1],
    pairs:1,instances:1,affected:1,examples:[['a','b']]};
  const parts = ['a','b'].map(name=>({name,rest:new Float32Array(16),mesh:{key:name}}));
  const refresh = (tabIndex=0) => {
    root.replaceChildren();
    showLeads({leads:[{measurement:lead}],model:{parts},lod:0,tabIndex,
      buttonFor:()=>element('witness'),current:()=>true});
    return root.children[0].children;
  };
  refresh()[1].onclick();
  assert.equal(refresh(1)[0].tag,'witness');
  const [known] = refresh();
  assert.equal(known.tag,'details');
  assert.equal(known.children[1].tag,'witness');
  assert.equal(known.children[2].textContent,'Threaded insertion');
  known.children[3].onclick();
  assert.equal(refresh()[0].tag,'witness');
});

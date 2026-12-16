'use strict';

function frame(width, height, size) {
  const scale = size / Math.max(width, height);
  return [(size-width*scale)/2, (size-height*scale)/2, width*scale, height*scale];
}

function pixel(x, y, rect, size) {
  const round = v => Math.round(size * v * 1000) / 1000;
  return [round((x-rect.left)/rect.width), round((y-rect.top)/rect.height)];
}

function controls(text) {
  if (!text.trim()) return [];
  return text.trim().split(/\n+/).map(line => {
    const [name, lo, hi, more] = line.trim().split(/\s+/);
    const min = Number(lo), max = Number(hi);
    if (!name || more || !Number.isFinite(min) || !Number.isFinite(max) || min >= max)
      throw Error('Each control needs a name, minimum and maximum.');
    return {name, min, max};
  });
}

function feature(tool, label, model, pixels) {
  const name = label.trim();
  if (!name || !model.trim() || !pixels.length) throw Error('Name the feature, supply its model coordinates and click the image.');
  const anchors = model.trim().split(/\n+/).map(line => line.trim());
  if (tool === 'line') {
    if (anchors.length < 2 || pixels.length < 2 || anchors.some(a => !a.includes('.')))
      throw Error('Add two or more model anchors on separate lines, then trace at least two points.');
    return {name, anchors, pixels};
  }
  if (tool === 'datum') {
    const world = model.trim().split(/[,\s]+/).map(Number);
    if (world.length !== 3 || !world.every(Number.isFinite)) throw Error('Enter X, Y and Z in metres.');
    return {name, world, pixel:pixels[0]};
  }
  if (anchors.length !== 1 || !anchors[0].includes('.')) throw Error('Enter a single model anchor such as wheel.center.');
  return {name, anchor:anchors[0], pixel:pixels[0]};
}

function validateCamera(camera, name) {
    if (!camera || typeof camera !== 'object') throw Error('Open plans with inline cameras. Use Load camera JSON for a separate camera file.');
    const {position, target, width = 900} = camera;
    if (![position,target].every(p => Array.isArray(p) && p.length === 3 && p.every(Number.isFinite)) ||
        !Number.isInteger(width) || width < 64 || width > 1536) throw Error('Check the camera position, target and width for ' + name + '.');
  if (camera.landmarks !== undefined && !Array.isArray(camera.landmarks)) throw Error('Expected an array of landmarks.');
}

function validate(views) {
  if (!Array.isArray(views) || views.length > 64) throw Error('A plan needs 1 to 64 views.');
  const names = new Set();
  for (const v of views) {
    if (typeof v.name !== 'string' || !/^[a-z0-9_-]+$/i.test(v.name) || names.has(v.name.toLowerCase()))
      throw Error('Use unique view names with letters, digits, underscores or hyphens.');
    names.add(v.name.toLowerCase());
    const camera = v.camera;
    validateCamera(camera, v.name);
    const {landmarks = [], fit_fov} = camera;
    if (!Array.isArray(v.curves ?? [])) throw Error('Expected an array of curves.');
    if (v.fit_camera && (camera.projection === 'orthographic' || landmarks.length < (fit_fov ? 6 : 4)))
      throw Error(v.name + ' needs a perspective camera with ' + (fit_fov ? 6 : 4) + ' or more landmarks for calibration.');
    if (!v.mask && !v.curves?.length && !landmarks.some(m => m.anchor))
      throw Error('Add a model landmark or curve for ' + v.name + '.');
    const points = [...landmarks.map(m => m.pixel), ...(v.curves ?? []).flatMap(c => c.pixels)];
    if (!points.every(p => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite))) throw Error('Check pixel pairs for ' + v.name + '.');
  }
  if (!views.some(v => !v.holdout)) throw Error('Keep at least one fitting view.');
}

if (typeof module !== 'undefined') module.exports = {frame, pixel, controls, feature, validate};
if (typeof document !== 'undefined') trace();

function trace() {
  const $ = id => document.getElementById(id);
  const canvas = document.querySelector('canvas'), ctx = canvas.getContext('2d');
  const fresh = name => ({name, camera:{position:[0,0.5,3],target:[0,0.5,0],width:900,fov:45,landmarks:[]},curves:[]});
  const images = new WeakMap();
  let plan = {views:[fresh('front')]}, active = plan.views[0], draft = [], editing = null;
  let panX=0, panY=0, zoom=1, drag;
  const message = (s, error=false) => {
    $('message').textContent = s;
    $('message').className = error ? 'error' : '';
  };
  const guard = action => async event => {
    try { await action(event); } catch (e) { message(e.message, true); }
  };
  const size = () => active.camera.width ?? 900;
  const tool = () => $('tool').value;
  const reset = () => { zoom=1; panX=panY=0; transform(); };
  function transform() {
    canvas.style.transform = 'translate('+panX+'px,'+panY+'px) scale('+zoom+')';
    draw();
  }
  function draw() {
    const n = size(), u = n / canvas.getBoundingClientRect().width;
    ctx.setTransform(canvas.width/n,0,0,canvas.height/n,0,0);
    ctx.fillStyle = '#fff';
    ctx.fillRect(0,0,n,n);
    const image = images.get(active);
    if (image) ctx.drawImage(image,...frame(image.width,image.height,n));
    $('empty').hidden = !!image;
    function tracePoints(points, color) {
      ctx.lineWidth = 2*u;
      ctx.strokeStyle = ctx.fillStyle = color;
      ctx.beginPath();
      points.forEach(([x,y]) => ctx.lineTo(x,y));
      ctx.stroke();
      for (const [x,y] of points) {
        ctx.beginPath(); ctx.arc(x,y,3.8*u,0,2*Math.PI);
        ctx.strokeStyle='#142328'; ctx.stroke(); ctx.fill();
      }
    }
    for (const m of active.camera.landmarks) if (m !== editing) tracePoints([m.pixel], '#3be2fb');
    for (const c of active.curves) if (c !== editing) tracePoints(c.pixels, '#ffb32b');
    tracePoints(draft, '#56f4b9');
    $('count').textContent = draft.length + (draft.length === 1 ? ' point' : ' points');
    $('undo').disabled = !draft.length;
    $('commit').textContent = editing ? 'Update' : 'Add';
  }
  function clearDraft() {
    editing = null; draft = [];
    $('anchor').value = $('name').value = '';
    draw();
  }
  function noDraft() {
    if (editing || draft.length) throw Error('Add or clear the current feature first.');
  }
  function showTool() {
    const line = tool()==='line', world = tool()==='datum';
    $('anchor').rows = line ? 4 : 2;
    $('anchor').placeholder = line ? 'bonnet.surface(0,0.5)\nbonnet.surface(0.5,0.5)\nbonnet.surface(1,0.5)' : world ? '0, 0.4, 1.5' : 'wheel.center';
    $('help').textContent = line ? 'One anchor per line. Click along the feature, then press Add.' : world ? 'Enter X, Y and Z in metres. Click the datum in the photo.' : 'Enter a model anchor. Click the matching point in the photo.';
  }
  function items() {
    $('items').replaceChildren();
    for (const group of [active.camera.landmarks, active.curves]) for (const entry of group) {
      const row=document.createElement('li'), edit=document.createElement('button'), remove=document.createElement('button');
      edit.textContent = (entry.pixels ? 'Curve' : entry.world ? 'Datum' : 'Point')+' · '+entry.name;
      edit.onclick = guard(() => {
        noDraft();
        editing = entry; draft = entry.pixels ? [...entry.pixels] : [entry.pixel];
        $('name').value = entry.name;
        $('anchor').value = entry.anchors?.join('\n') ?? entry.anchor ?? entry.world.join(', ');
        $('tool').value = entry.pixels ? 'line' : entry.world ? 'datum' : 'point';
        showTool(); draw();
      });
      remove.textContent = '×';
      remove.setAttribute('aria-label','Delete '+entry.name);
      remove.onclick = guard(() => { noDraft(); group.splice(group.indexOf(entry),1); items(); draw(); });
      row.append(edit,remove); $('items').append(row);
    }
  }
  function showView() {
    active.curves ??= [];
    active.camera.landmarks ??= [];
    $('views').replaceChildren(...plan.views.map((v,i)=>new Option(v.name, i, false, v===active)));
    $('viewName').value = active.name;
    $('fit').checked = !!active.fit_camera;
    $('holdout').checked = !!active.holdout;
    $('remove').disabled = plan.views.length===1;
    const {landmarks, ...pose}=active.camera;
    $('pose').value=JSON.stringify(pose,null,2);
    $('photoName').textContent = active.photo ?? 'No image selected';
    clearDraft(); reset(); items();
  }
  function sync() {
    const pose = JSON.parse($('pose').value);
    validateCamera(pose, active.name);
    const n=pose.width ?? 900;
    if (n!==size() && (active.curves.length || active.camera.landmarks.length || draft.length))
      throw Error('Clear all marks before changing frame width.');
    active.camera={...pose,landmarks:active.camera.landmarks};
    active.name=$('viewName').value.trim();
    active.holdout=$('holdout').checked;
    active.fit_camera=$('fit').checked;
    $('views').options[plan.views.indexOf(active)].textContent=active.name;
  }
  function load(accept, action) {
    $('file').value=''; $('file').accept=accept;
    $('file').onchange=guard(async()=>{const file=$('file').files[0]; if(file) await action(file);});
    $('file').click();
  }
  $('choose').onclick=$('image').onclick=guard(()=>{
    sync();
    load('image/png', async file=>{
      if(!/\.png$/i.test(file.name)) throw Error('Choose a PNG.');
      const image=await createImageBitmap(file);
      images.get(active)?.close();
      active.photo=file.name; images.set(active,image);
      $('photoName').textContent=file.name+' · '+image.width+' × '+image.height;
      reset(); message('Image aligned to a '+size()+' px square.');
    });
  });
  $('load').onclick=guard(()=>{
    noDraft();
    load('.json',async file=>{
      const next=JSON.parse(await file.text());
      validate(next.views);
      if (plan.views.some(v=>v.camera.landmarks?.length||v.curves?.length) && !confirm('Replace the current plan?')) return;
      plan.views.forEach(v=>images.get(v)?.close());
      plan=next; active=plan.views[0];
      $('controls').value=(plan.controls??[]).map(c=>[c.name,c.min,c.max].join(' ')).join('\n');
      showView(); message('Select the corresponding PNG for each view to resume tracing.');
    });
  });
  $('camera').onclick=guard(()=>{
    sync(); noDraft();
    load('.json',async file=>{
      const camera=JSON.parse(await file.text());
      validateCamera(camera, active.name);
      if ((camera.width??900)!==size() && active.curves.length) throw Error('Existing curves require the same camera width.');
      if (active.camera.landmarks.length && !confirm('Replace the current camera and its landmarks?')) return;
      active.camera=camera; showView();
    });
  });
  $('save').onclick=guard(()=>{
    sync(); noDraft(); validate(plan.views);
    plan.controls=controls($('controls').value);
    const a=document.createElement('a');
    a.href=URL.createObjectURL(new Blob([JSON.stringify(plan,null,2)+'\n'],{type:'application/json'}));
    a.download='match.json'; a.click(); setTimeout(()=>URL.revokeObjectURL(a.href),1000);
    message('Keep match.json beside the selected PNG files.');
  });
  $('views').onchange=guard(()=>{
    const next=plan.views[$('views').selectedIndex];
    $('views').selectedIndex=plan.views.indexOf(active);
    sync(); noDraft(); active=next; showView();
  });
  $('add').onclick=guard(()=>{
    sync(); noDraft(); active=fresh('view'+(plan.views.length+1)); plan.views.push(active); showView();
  });
  $('remove').onclick=guard(()=>{
    if (plan.views.length>1 && confirm('Remove this view and all its marks?')) {
      images.get(active)?.close(); plan.views.splice(plan.views.indexOf(active),1); active=plan.views[0]; showView();
    }
  });
  $('viewName').onchange=$('pose').onchange=guard(()=>{sync(); draw();});
  $('tool').onchange=()=>{clearDraft(); showTool();};
  $('undo').onclick=()=>{draft.pop();draw();};
  $('clear').onclick=clearDraft;
  $('commit').onclick=guard(()=>{
    sync();
    const f=feature(tool(),$('name').value,$('anchor').value,draft);
    const group=f.pixels ? active.curves : active.camera.landmarks;
    if (editing) group[group.indexOf(editing)]=f; else group.push(f);
    clearDraft();items();message('Saved '+f.name+' to this plan.');
  });
  $('reset').onclick=reset;
  canvas.onpointerdown=e=>{
    if (e.shiftKey || e.button===1) {
      drag=[e.clientX-panX,e.clientY-panY]; canvas.setPointerCapture(e.pointerId); return;
    }
    if (!images.has(active) || e.button!==0) return;
    const pair=pixel(e.clientX,e.clientY,canvas.getBoundingClientRect(),size());
    if (tool()==='line') draft.push(pair); else draft=[pair];
    draw();
  };
  canvas.onpointermove=e=>{
    if (drag) {panX=e.clientX-drag[0];panY=e.clientY-drag[1];transform();}
    $('pixel').textContent=pixel(e.clientX,e.clientY,canvas.getBoundingClientRect(),size()).map(x=>x.toFixed(1)).join(', ')+' px';
  };
  canvas.onlostpointercapture=canvas.onpointerup=canvas.onpointercancel=()=>{drag=null;};
  canvas.onwheel=e=>{
    e.preventDefault();
    const rect=canvas.getBoundingClientRect(), prev=zoom;
    zoom=Math.min(8,Math.max(1,zoom*Math.exp(-e.deltaY*0.003)));
    panX+=(e.clientX-rect.left-rect.width/2)*(1-zoom/prev);
    panY+=(e.clientY-rect.top-rect.height/2)*(1-zoom/prev);
    if (zoom===1) reset(); else transform();
  };
  window.addEventListener('resize',draw);
  showView();showTool();
}

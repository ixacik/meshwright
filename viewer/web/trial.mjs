import { project } from './inspection.mjs';

// The server owns validation and compilation. A trial never writes the model.
// Bind every request to both the selected part and the exact displayed build.
export function trialRequest(selection, control, value, protect = []) {
  const {tab, lod, revision, part} = selection;
  const body = {part};
  if (selection.point) body.point = Array.from(selection.point);
  if (control) {
    if (!Number.isFinite(value) || value < control.min || value > control.max)
      throw Error('Enter a value between ' + control.min + ' and ' + control.max + '.');
    if (value === control.value) throw Error('Change the value to preview an edit.');
    if (protect.length > 16) throw Error('Protect up to 16 parts.');
    Object.assign(body, {control:control.name, value, protect});
  }
  return {
    url:'trial?' + new URLSearchParams({tab, lod, revision}),
    options:{method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)},
  };
}

export function previewSummary(result) {
  const unit = result.unit || '';
  const count = result.changed.count;
  return [
    result.control + ' · ' + result.from + unit + ' → ' + result.to + unit,
    count + (count === 1 ? ' changed part' : ' changed parts'),
    [result.blocked ? 'Blocked' : 'Preview only', result.status.replaceAll('_', ' ')].join(' · '),
    result.failed_fits + ' failed fits · ' + result.review_failures + ' review failures',
  ].join('\n');
}

// A positive scalar probe gives a local derivative in screen pixels. It is
// only a guide. The final image always comes from a fresh compilation.
export function dragAxis(frame, control) {
  const shift = control.center_shift_mm;
  if (!frame || !shift || !(control.step > 0)) return null;
  const {matrix, center, width, height} = frame;
  const origin = project(matrix, center, width, height);
  const end = project(matrix, center.map((v,i)=>v + shift[i]/1000), width, height);
  if (!origin || !end || origin[0] < 0 || origin[0] > width || origin[1] < 0 || origin[1] > height) return null;
  const dx = (end[0]-origin[0])/control.step, dy = (end[1]-origin[1])/control.step;
  if (!(Math.hypot(dx,dy)*(control.max-control.min) >= 6)) return null;
  return {origin,dx,dy};
}

export function dragValue({dx,dy}, control, x, y) {
  const change = (x*dx+y*dy)/(dx*dx+dy*dy);
  const value = control.value + control.step * Math.round(change / control.step);
  return Math.max(control.min, Math.min(control.max, Number(value.toPrecision(12))));
}

// Exported map statistics describe the material, independent of the current
// view, filtered texel or lighting. Source metadata arrives from handles.
export function finishSummary(f) {
  if (!f || typeof f !== 'object') return '';
  const n = v => Number(v.toPrecision(4));
  const pair = a => Array.isArray(a) && a.length === 2 && a.every(Number.isFinite);
  const b = f.brush;
  return [
    b && [b.spacing_um,b.depth_um,b.direction_deg].every(Number.isFinite) &&
      (b.implicit ? 'Nominal brush ' : 'Brush ') + n(b.spacing_um) + ' µm pitch · ' +
      n(b.depth_um) + ' µm deep · ' + n(b.direction_deg) + '°',
    pair(f.tile_m) && 'Tile ' + f.tile_m.map(v => n(v*1000)).join(' × ') + ' mm',
    pair(f.roughness_range) && 'Roughness ' + f.roughness_range.map(n).join(' – '),
    Number.isFinite(f.peak_slope) && 'Peak normal slope ' + n(f.peak_slope),
    ...(Array.isArray(f.warnings) ? f.warnings.filter(w => typeof w === 'string')
      .map(w => 'Check ' + w.replaceAll('_',' ')) : []),
  ].filter(Boolean).join('\n');
}

function materialOrigin(m) {
  if (!m?.source) return '';
  const params = (m.parameters || []).slice(0,6)
    .map(p => p.name + (p.literal == null ? '' : ' = ' + p.literal));
  return [m.source, m.operations?.join(' → '), params.join(' · ')].filter(Boolean).join('\n');
}

export function trialTools(cameraFrame, send = (...args) => fetch(...args)) {
  const $ = id => document.getElementById(id);
  const panel = $('trialPanel'), controls = $('trialControls'), field = $('trialValue'),
    slider = $('trialSlider'), status = $('trialStatus'), result = $('trialResult'),
    protect = $('trialProtect'), dialog = $('trialDialog'), editor = $('trialEditor');
  let selection, request, choices = [], command = '';
  const chosen = () => choices[controls.selectedIndex];

  function message(text, error = false) {
    status.hidden = !text;
    status.textContent = text;
    status.dataset.error = error;
  }

  const grip = $('trialGrip'), arm = $('trialArm');
  let drag;
  function stopDrag(restore = true) {
    if (!drag) return false;
    const prev = drag;
    drag = null;
    if (prev.pointer != null && grip.hasPointerCapture(prev.pointer)) grip.releasePointerCapture(prev.pointer);
    grip.hidden = true;
    arm.setAttribute('aria-pressed','false');
    arm.textContent = 'Drag in view';
    if (restore) {
      field.value = prev.saved;
      slider.value = prev.saved;
    }
    message('');
    return true;
  }
  function checkCamera() {
    if (!drag) return;
    const frame = cameraFrame();
    if (!frame || frame.width !== drag.width || frame.height !== drag.height ||
        frame.matrix.some((v,i)=>v !== drag.matrix[i])) stopDrag();
  }
  function moveGrip(value) {
    const {origin,dx,dy,control} = drag;
    const change = value-control.value;
    grip.style.left = (origin[0]+change*dx) + 'px';
    grip.style.top = (origin[1]+change*dy) + 'px';
    $('trialDelta').textContent = (control.label || control.name) + ' · ' + value + (control.unit || '');
  }
  arm.onclick = () => {
    if (stopDrag()) return;
    invalidate();
    const frame = cameraFrame(), control = chosen();
    const axis = dragAxis(frame,control);
    if (!axis) return message(frame ? 'No visible centre movement. Try another view or use Value.'
      : 'Pause motion before dragging.', true);
    drag = {...frame,...axis,control,saved:field.value};
    arm.setAttribute('aria-pressed','true');
    arm.textContent = 'Stop dragging';
    grip.hidden = false;
    $('trialAxis').style.transform = 'rotate(' + Math.atan2(axis.dy,axis.dx) + 'rad)';
    moveGrip(control.value);
    message('Drag the green handle from the saved position. Release to preview. Esc cancels.');
  };
  grip.onpointerdown = e => {
    if (!drag || e.button !== 0 || drag.pointer != null) return;
    grip.setPointerCapture(e.pointerId);
    Object.assign(drag,{pointer:e.pointerId,x:e.clientX,y:e.clientY});
  };
  grip.onpointermove = e => {
    if (drag?.pointer !== e.pointerId) return;
    const value = dragValue(drag,drag.control,e.clientX-drag.x,e.clientY-drag.y);
    field.value = slider.value = value;
    moveGrip(value);
  };
  grip.onpointerup = e => {
    checkCamera();
    if (drag?.pointer !== e.pointerId) return;
    grip.onpointermove(e);
    const changed = Number(field.value) !== drag.control.value;
    stopDrag(!changed);
    if (changed) run(false);
  };
  grip.onlostpointercapture = grip.onpointercancel = e => {
    if (drag?.pointer === e.pointerId) stopDrag();
  };

  function invalidate() {
    stopDrag(false);
    request?.abort();
    request = null;
    arm.disabled = $('trialDiscover').disabled = $('trialPreview').disabled = false;
    result.hidden = true;
    command = '';
    if (dialog.open) dialog.close();
    $('trialImage').removeAttribute('src');
    $('trialLarge').removeAttribute('src');
    message('');
  }

  function cancel() {
    invalidate();
    editor.hidden = $('trialCancel').hidden = true;
    $('trialDiscover').hidden = false;
    choices = [];
    controls.replaceChildren();
    protect.replaceChildren();
  }

  function refresh(next) {
    if (next && selection && ['tab','lod','revision','part','point'].every(k => next[k] === selection[k])) return;
    if (!next && !selection) return;
    cancel();
    selection = next;
    $('openTrial').hidden = panel.hidden = !next;
    $('trialPart').textContent = next?.part || '';
    const mat = next?.parts.find(p => p.name === next.part)?.mat;
    const finish = mat?.extras?.meshwright?.finish;
    const info = finishSummary(finish);
    $('trialFinish').hidden = !info;
    $('trialFinishInfo').textContent = info;
    $('trialFinishInfo').dataset.warning = Boolean(finish?.warnings?.length);
    $('trialMatName').textContent = info ? [mat.name, finish.kind].filter(Boolean).join(' · ') : '';
    $('trialMaterial').textContent = info ? 'Find controls to trace the material.' : '';
  }

  function selectControl() {
    invalidate();
    const c = chosen();
    const via = [c.label || c.name, ...(c.via || []).map(x => x.name || x), selection.part].join(' → ');
    const movement = c.surface_gap_mm != null ? c.surface_gap_mm.toFixed(3) + ' mm at selection'
      : c.motion_mm != null ? c.motion_mm.toFixed(3) + ' mm peak displacement'
      : c.bounds_motion_mm != null ? c.bounds_motion_mm.toFixed(3) + ' mm bounds movement' : '';
    const effect = c.rejected || [movement,
      c.changed != null && c.changed + (c.changed === 1 ? ' part changed' : ' parts changed'),
    ].filter(Boolean).join(' · ');
    $('trialPath').textContent = [c.source, via, effect && 'Probe +' + c.step + (c.unit || '') + ' · ' + effect,
      c.topology_changed && 'Probe changed topology.'].filter(Boolean).join('\n');
    $('trialUnit').textContent = c.unit || '';
    $('trialRange').textContent = c.min + ' – ' + c.max;
    for (const input of [slider, field]) {
      input.min = c.min;
      input.max = c.max;
      input.value = c.value;
    }
  }

  function listChoices(data) {
    choices = data.controls;
    $('trialMaterial').textContent = materialOrigin(data.material_source) || 'Material source unavailable.';
    if (!choices.length) {
      cancel();
      message(data.note || 'No editable root controls found for this part.');
      return;
    }
    $('trialDiscover').hidden = true;
    controls.replaceChildren(...choices.map(c => new Option((c.label || c.name) + ' · ' + c.value + (c.unit || ''), c.name)));
    const options = selection.parts.map(p => new Option(p.name, p.name));
    protect.replaceChildren(...options);
    const names = data.field?.contributors?.filter(c => c.lines || c.stations)
      .slice(0,4).map(c => c.name + (c.stations ? ' [' + c.stations.join('–') + ']' : ''));
    $('trialOrigin').textContent = [data.note, names?.join(' · '), data.field?.unavailable,
      (data.truncated || data.field?.truncated) && 'Partial source trace'].filter(Boolean).join('\n');
    editor.hidden = false;
    selectControl();
  }

  function showResult(data) {
    $('trialSummary').textContent = previewSummary(data);
    $('trialSummary').dataset.blocked = data.blocked;
    $('trialDiff').textContent = data.diff;
    $('trialChanges').textContent = data.changed.parts.join(' · ') +
      (data.changed.parts.length < data.changed.count ? ' …' : '');
    $('trialImage').src = data.sheet;
    const hint = data.priorities?.find(p => p.state === 'failed') || data.priorities?.[0];
    $('trialFinding').textContent = hint ? [hint.state, hint.part, hint.kind?.replaceAll('_',' '),
      hint.repair].filter(Boolean).join(' · ') : '';
    command = data.blocked ? '' : data.command;
    $('trialCopy').hidden = !command;
    $('trialCopy').textContent = 'Copy prepare command';
    result.hidden = false;
  }

  async function run(discover) {
    invalidate();
    const controller = request = new AbortController();
    try {
      const {url, options} = trialRequest(selection, discover ? null : chosen(),
        field.valueAsNumber, Array.from(protect.selectedOptions, o => o.value));
      $('trialCancel').hidden = false;
      arm.disabled = $('trialDiscover').disabled = $('trialPreview').disabled = true;
      message(discover ? 'Testing controls…' : 'Checking trial geometry…');
      const response = await send(url, {...options, signal:controller.signal});
      const raw = await response.text();
      if (request !== controller) return;
      let data;
      try { data = JSON.parse(raw); } catch { throw Error(raw || 'Trial unavailable.'); }
      if (!response.ok || !data.ok) throw Error(data.error || 'Trial unavailable.');
      message('');
      if (discover) listChoices(data);
      else showResult(data);
    } catch (e) {
      if (request === controller) message(e.message, true);
    } finally {
      if (request === controller) {
        request = null;
        arm.disabled = $('trialDiscover').disabled = $('trialPreview').disabled = false;
      }
    }
  }

  $('trialDiscover').onclick = () => run(true);
  $('trialPreview').onclick = () => run(false);
  $('trialCancel').onclick = cancel;
  controls.onchange = selectControl;
  protect.onchange = invalidate;
  slider.oninput = () => {
    invalidate();
    const c = chosen();
    const n = Math.round((slider.valueAsNumber - c.value) / c.step);
    const v = Number((c.value + n * c.step).toPrecision(12));
    field.value = Math.max(c.min, Math.min(c.max, v));
  };
  field.oninput = () => {
    invalidate();
    if (Number.isFinite(field.valueAsNumber)) slider.value = field.value;
  };
  field.onkeydown = e => {
    if (e.key === 'Enter' && !$('trialPreview').disabled) run(false);
  };
  $('trialZoom').onclick = () => {
    $('trialLarge').src = $('trialImage').src;
    dialog.showModal();
  };
  $('trialCopy').onclick = async () => {
    const text = command;
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      if (command === text) $('trialCopy').textContent = 'Copied';
    } catch {
      if (command === text) prompt('Copy prepare command', text);
    }
  };
  return {refresh,checkCamera,stopDrag};
}

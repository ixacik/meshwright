import { cyclesView, referenceTools } from './reference.mjs';
import { Camera, changeList, renderer, sectionPlane, WheelZoom } from './gpu.js';

const $ = (selector) => document.querySelector(selector);
const canvas = $('canvas'),
  nav = $('nav'),
  angles = $('#angles'),
  notice = $('#notice');
const status = $('#status'),
  stats = $('#stats'),
  detail = $('#detail');
const modes = [...document.querySelectorAll('#modes button')];
const presets = [
  [0.58, 0.32],
  [0, 0],
  [Math.PI / 2, 0],
  [Math.PI, 0],
  [-Math.PI / 2, 0],
  [0, Math.PI / 2],
  null,
  [0, -Math.PI / 2],
];
const tabs = [];
let form, showEvidence, formsAvailable, sweeping=false;
let rankLeads, compareReviews, showLeads, trial, inspection,
  inspectionAvailable,
  reference,
  gpu,
  tab,
  index,
  mode = 0,
  events,
  request,
  pending,
  frame,
  last,
  online = false;
function message(s, kind = 'waiting', text = '') {
  status.textContent = s;
  status.dataset.kind = kind;
  notice.className = kind;
  notice.hidden = !text;
  notice.textContent = text;
}
function error(e) {
  message('Error', 'error', e.message);
}
const progress = $('#progress'),
  inspector = $('aside');
let reviewMode = 0,
  motion = false,
  motionStart = 0,
  sample = 0,
  settle,
  fallback = false;
function settings() {
  return {
    env: $('#environment').selectedIndex,
    keyPower: Number($('#keyPower').value),
    softness: Number($('#softness').value),
    ao: Number($('#ao').value),
    angle: (Number($('#rotation').value) * Math.PI) / 180,
    exposure: Number($('#exposure').value),
    strands: $('#strandPreview').checked,
    clip: Number($('#cut').value),
    ...form?.settings(Number($('#cut').value)),
    time: motion ? (performance.now() - motionStart) / 1000 : 0,
    photo: reviewMode === 2 && !motion,
    highlight: motion ? null : inspection?.highlight(),
    sample,
  };
}
function paint() {
  frame = 0;
  if (!tab?.model) return;
  const opts = settings();
  if (sweeping) opts.angle += performance.now() / 1750;
  try {
    gpu.draw(tab.cam, mode, tab.isolated, tab.selected, null, opts);
    if (!sample) trial?.checkCamera();
    if (!sample) inspection?.draw(motion);
    if (!sample) form?.draw(mode,opts,motion);
    if (tab.load) {
      const load = tab.load,
        owner = tab;
      delete tab.load;
      requestAnimationFrame(() => {
        if (owner !== tab || load.revision !== tab.revision) return;
        let timing = load.ms + ' ms compile · ' + (load.bytes / 1048576).toFixed(2) + ' MB received';
        if (load.saved && load.fresh) {
          tab.latency.push(Date.now() - load.saved);
          if (tab.latency.length > 50) tab.latency.shift();
          const t = [...tab.latency].sort((a, b) => a - b);
          timing +=
            '\nSave to frame (' +
            t.length +
            ') · ' +
            t[Math.floor((t.length - 1) / 2)] +
            ' ms median · ' +
            t[Math.ceil(0.95 * t.length) - 1] +
            ' ms p95';
        }
        if (tab.model.reused != null)
          timing +=
            '\n' +
            tab.model.reused +
            ' instances reused · ' +
            (tab.model.bakes ?? 0) +
            ' bakes reused · ' +
            tab.model.changed +
            ' blocks sent · ' + tab.model.geometryUploadBytes.toLocaleString() + ' geometry bytes uploaded';
        $('#info').textContent = stats.title + '\n' + timing;
      });
    }
    const limit = opts.photo ? 64 : mode === 0 ? 8 : 4;
    if (motion || sweeping) {
      progress.textContent = sweeping?'Sweeping light':'Playing';
      frame = requestAnimationFrame(paint);
      return;
    }
    if (
      opts.photo &&
      sample > 0 &&
      !fallback &&
      !gpu.trace(tab.isolated, (ok) => {
        fallback = !ok;
        redraw();
      })
    ) {
      progress.textContent = 'Preparing rays…';
      return;
    }
    progress.textContent = opts.photo
      ? (fallback ? 'Raster · ' : sample ? 'Tracing · ' : 'Refining · ') + (sample + 1) + ' / ' + limit
      : '';
    if (sample + 1 < limit) {
      const more = () => {
        sample++;
        frame = requestAnimationFrame(paint);
      };
      if (!sample) settle = setTimeout(more, 150);
      else more();
    }
  } catch (e) {
    error(e);
  }
}
function redraw() {
  clearTimeout(settle);
  sample = 0;
  if (!frame) frame = requestAnimationFrame(paint);
}
function sweep(value) {
  sweeping=value;
  $('#sweepLight').setAttribute('aria-pressed',String(value));
  $('#sweepLight').textContent=value?'Stop light':'Sweep light';
  redraw();
}
function changeMode(i) {
  if(sweeping) sweep(false);
  reviewMode = i;
  modes.forEach((b, j) => b.setAttribute('aria-pressed', String(j === i)));
  $('#passes').hidden = i !== 1;
  mode = i === 1 ? Number($('#pass').value) : 0;
  $('#cut').hidden = mode !== 15;
  if (i === 2) setMotion(false);
  else gpu.resetTree();
  fallback = false;
  redraw();
}
function setMotion(value) {
  if (value && !motion) motionStart = performance.now();
  motion = value;
  $('#spin').textContent = motion ? 'Stop motion' : 'Play motion';
  redraw();
}
// Only deliberate clicks change the camera. Diff against the last model this
// tab actually displayed, including on recovery after one or more failed saves.
function listEdits(edits) {
  $('#editPanel').hidden = !edits.length;
  const list = $('#editList');
  list.replaceChildren();
  $('#editSummary').textContent = 'Last edit · ' + edits.length +
    (edits.length === 1 ? ' part' : ' parts');
  let at = 0;
  function page() {
    for (const edit of edits.slice(at, at + 32)) {
      const row = document.createElement('button');
      row.textContent = edit.name;
      row.disabled = !!edit.removed;
      row.title = [edit.removed ? 'Removed' : 'Frame in assembly', edit.source].filter(Boolean).join(' · ');
      const reason = document.createElement('small');
      reason.textContent = edit.kinds.join(' · ');
      row.append(reason);
      row.onclick = () => {
        setMotion(false);
        clear();
        inspection?.selectSurface(null);
        tab.selected = edit.name;
        tab.cam.fit(tab.model, selected());
        refresh();
      };
      list.append(row);
      at++;
    }
    $('#moreEdits').hidden = at >= edits.length;
  }
  $('#moreEdits').onclick = page;
  page();
}
function listParts() {
  const q = $('#find').value.trim().toLowerCase();
  const list = $('#parts');
  list.replaceChildren();
  if (!tab?.model) return;
  for (const p of tab.model.parts) {
    if (!(p.name + ' ' + p.mat.name).toLowerCase().includes(q)) continue;
    const b = document.createElement('button');
    b.textContent = p.name;
    b.title = p.mat.name + ' · ' + p.mesh.count / 3 + ' triangles';
    b.setAttribute('aria-pressed', String(tab.selected === p.name));
    b.onclick = () => {
      if (tab.isolated) clear();
      inspection?.selectSurface(null);
      tab.selected = p.name;
      refresh();
    };
    list.append(b);
  }
}
function toggle(open) {
  inspector.hidden = !open;
  if (!open) reference.orbit();
  $('#inspect').setAttribute('aria-pressed', String(open));
  if (open) listParts();
}
// Match the exact calibrated gate, including off-centre inspection crops.
// A reference image is always centered in the original full square.
function framing() {
  const gate = $('#framing'),
    crop = tab.cam.frame;
  const [size, x, y, w, h] = crop || [1, 0, 0, 1, 1];
  gate.style.width = crop ? 'min(100%, ' + (100 * w) / h + 'cqh)' : '';
  gate.style.height = crop ? 'min(100%, ' + (100 * h) / w + 'cqw)' : '';
  reference.draw();
}
function loadView(view, part = null, cam = Camera.fromView(view)) {
  if (tab.isolated) clear();
  tab.cam = cam;
  tab.angle = 6;
  tab.selected = part;
  if (!selected()) tab.selected = null;
  $('#lens').selectedIndex = cam.perspective ? 1 : 0;
  $('#exposure').value = view.exposure ?? 0;
  $('#ev').textContent = $('#exposure').value + ' EV';
  $('#rotation').value = 0;
  if (last) showState();
  refresh();
}
function authoredViews(model) {
  angles.querySelector('optgroup')?.remove();
  const shots = Object.keys(model?.shots || {});
  if (shots.length) {
    const group = document.createElement('optgroup');
    group.label = 'Authored shots';
    for (const name of shots) group.append(new Option(name, name));
    angles.append(group);
  }
  $('#shotHint').hidden = !shots.length;
  $('#strandControl').hidden = !model?.strandCount;
}
function snapshot() {
  const { yaw, pitch, pan, target, width, height, zoom, perspective } = tab.cam;
  const { distance, roll, frame, key } = tab.cam;
  return {
    index,
    lod: tab.lod,
    distance,
    roll,
    frame,
    key,
    yaw,
    pitch,
    pan: [...pan],
    target,
    width,
    height,
    zoom,
    perspective,
    angle: tab.angle,
    isolated: tab.isolated,
    selected: tab.selected,
    reviewMode,
    pass: $('#pass').value,
    env: $('#environment').selectedIndex,
    keyPower: Number($('#keyPower').value),
    softness: Number($('#softness').value),
    ao: Number($('#ao').value),
    rotation: $('#rotation').value,
    exposure: $('#exposure').value,
    clip: $('#cut').value,
    axis: $('#sliceAxis').selectedIndex, reverse: $('#flipCut').checked,
  };
}
function restore(v) {
  if (
    !v ||
    ![v.yaw, v.pitch, v.width, v.height, v.zoom, ...(v.target || []), ...(v.pan || [])].every(
      Number.isFinite,
    ) ||
    v.pan?.length !== 2 ||
    v.target?.length !== 3 ||
    v.zoom <= 0 ||
    Math.max(v.width, v.height) <= 0
  )
    return;
  const { yaw, pitch, pan, target, width, height, zoom, perspective } = v;
  if (tab.isolated) clear();
  if (v.isolated) tab.saved = { cam: tab.cam, angle: tab.angle };
  tab.cam = Object.assign(new Camera(), {
    yaw,
    pitch,
    pan: [...pan],
    target,
    width,
    height,
    zoom: Math.min(8, Math.max(0.25, zoom)),
    perspective,
  });
  if (
    Array.isArray(v.frame) &&
    v.frame.length === 5 &&
    v.frame.every(Number.isInteger) &&
    Number.isFinite(v.distance) &&
    v.distance > 0 &&
    Number.isFinite(v.roll) &&
    Array.isArray(v.key) &&
    v.key.length === 3 &&
    v.key.every(Number.isFinite)
  ) {
    const [n, x, y, w, h] = v.frame;
    if (n >= 64 && n <= 16384 && x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= n && y + h <= n)
      Object.assign(tab.cam, { frame: v.frame, distance: v.distance, roll: v.roll, key: v.key });
  }
  tab.angle = presets[v.angle] ? v.angle : 6;
  tab.selected = v.selected;
  if (!selected()) tab.selected = null;
  tab.isolated = v.isolated && selected() ? v.selected : null;
  $('#lens').selectedIndex = perspective ? 1 : 0;
  $('#environment').selectedIndex = $('#environment').options[v.env]?.disabled === false ? v.env : 0;
  $('#keyPower').value = v.keyPower ?? 1;
  $('#softness').value = v.softness ?? 0.055;
  $('#ao').value = v.ao ?? 1;
  updateLighting();
  $('#rotation').value = v.rotation;
  $('#exposure').value = v.exposure;
  $('#ev').textContent = $('#exposure').value + ' EV';
  $('#cut').value = v.clip;
  $('#sliceAxis').selectedIndex = [1,2].includes(v.axis)?v.axis:0;
  $('#flipCut').checked = !!v.reverse;
  $('#pass').value = v.pass;
  if (!$('#pass').value) $('#pass').value = '1';
  changeMode(modes[v.reviewMode] ? v.reviewMode : 0);
  refresh();
}
function viewLink() {
  return location.href.split('#')[0] + '#' + encodeURIComponent(JSON.stringify(snapshot()));
}
function renderPins() {
  const list = $('#pins');
  list.replaceChildren();
  $('#notes').hidden = !tab.pins.length;
  for (const pin of tab.pins) {
    const b = document.createElement('button');
    const missing = !tab.model?.parts.some((p) => p.name === pin.view.selected);
    b.textContent = (missing ? 'Unresolved · ' : '') + pin.view.selected + ' · ' + pin.text;
    if (missing) b.className = 'missing';
    b.onclick = () => {
      inspection?.invalidate();
      restore(pin.view);
      if (pin.issue && !missing && inspection) inspection.openIssue(pin.issue);
      if (pin.mark && !missing && inspection) {
        inspection.restoreMark(pin.mark);
        $('#testEditor').open = true;
        revealInspection();
      }
    };
    list.append(b);
  }
}
function savePins() {
  try {
    localStorage.setItem(location.pathname + index, JSON.stringify(tab.pins));
  } catch {}
  renderPins();
}
function checks() {
  const model = tab.model;
  $('#issues').replaceChildren();
  $('#reviewDelta').hidden = $('#reviewMissing').hidden = true;
  $('#coverage').textContent = '';
  $('#evidence').replaceChildren();
  form?.refresh();
  $('#checks').textContent = model?.warnings?.join('\n') || '';
  if (!model) return;
  const seams = model.seams || [];
  if (!seams.length) $('#checks').textContent += '\nNo measured seams in this stream.';
  for (const seam of seams) {
    const b = document.createElement('button');
    const check = seam.continuity_check;
    const label = [
      seam.from + ' → ' + seam.to,
      check?.order,
      check?.passed === false ? 'continuity failed' : seam.status,
    ];
    if (Number.isFinite(seam.max_gap_mm)) label.push(seam.max_gap_mm.toFixed(3) + ' mm gap');
    if (Number.isFinite(check?.max_tangent_angle_deg))
      label.push(check.max_tangent_angle_deg.toFixed(3) + '° tangent');
    if (check?.order === 'G2' && Number.isFinite(check.max_bend_delta_per_m))
      label.push(check.max_bend_delta_per_m.toFixed(3) + '/m bend difference');
    b.textContent = label.filter(Boolean).join(' · ');
    if (seam.status === 'complete' && check?.passed !== false) {
      b.style.background = '#def2ea';
      b.style.color = '#006449';
    }
    b.onclick = () => {
      clear();
      tab.selected = seam.from.split('.')[0];
      $('#pass').value = '17';
      changeMode(1);
      refresh();
    };
    $('#issues').append(b);
  }
}
// Combine bursts of saves and serialize expensive checks. A stale response
// must never replace a newer build's status, even on a different LOD.
let auditTimer, auditing = false, queuedAudit;
function scheduleReview() {
  clearTimeout(auditTimer);
  queuedAudit = null;
  if (!tab?.autoReview || !tab.source || !tab.revision) return;
  auditTimer = setTimeout(audit, 450);
}
async function audit() {
  clearTimeout(auditTimer);
  if (auditing) { queuedAudit = tab; return; }
  const owner = tab, lod = owner.lod;
  const current = () => owner === tab && rev === tab.revision && lod === tab.lod && !pending
    && last?.state === 'live' && last.revision === rev;
  const rev = tab.revision;
  if (!rev) return;
  auditing = true;
  const button = $('#audit');
  button.disabled = true;
  button.textContent = 'Reviewing…';
  try {
    const res = await fetchLive('review?' + new URLSearchParams({ tab: index, lod: tab.lod, revision: rev }));
    if (!res.ok) throw Error('Review unavailable for this revision');
    const report = await res.json();
    if (!current()) return;
    if (report.error) throw Error(report.error);
    checks();
    $('#checks').textContent += '\n' + report.failures + ' failures · '+ (report.unchecked??0)+' unchecked';
    const strokes = (report.sculpts || []).map(s=>({...s,kind:'Sculpt',images:[]}));
    showEvidence?.([...(report.evidence||[]), ...strokes],view=>{setMotion(false);changeMode(0);loadView(view);});
    const coverage = Object.entries(report.coverage || {});
    const tested = coverage.filter(([, count]) => count.tested || count.unchecked);
    const skipped = coverage.filter(([, count]) => !count.tested && !count.unchecked);
    $('#coverage').textContent = [
      ...tested.map(([name, count]) => [
        name.replaceAll('_', ' '),
        count.tested && (count.tested - count.failed) + '/' + count.tested + ' passed',
        count.failed && count.failed + ' failed',
        count.unchecked && count.unchecked + ' unchecked',
      ].filter(Boolean).join(' · ')),
      skipped.length && 'Untested · ' + skipped.map(([k]) => k.replaceAll('_', ' ')).join(', '),
      report.omitted && report.omitted + ' more issues in the CLI report.',
    ].filter(Boolean).join('\n');
    for (const section of report.sections || []) {
      const gap = section.gap_mm;
      const distance = Number.isFinite(gap)
        ? Math.abs(gap).toFixed(2) + (gap < 0 ? ' mm overlap' : ' mm gap')
        : 'unmeasured';
      $('#checks').textContent +=
        '\n' +
        section.upper +
        ' / ' +
        section.lower +
        ' · ' +
        section.plane +
        '=' +
        section.at_mm +
        ' mm · ' +
        distance;
    }
    for (const note of report.warnings || []) $('#checks').textContent += '\n' + note;
    const scan = report.physical;
    if (scan) {
      $('#checks').textContent += '\n' + scan.groups + ' physical leads' +
        (scan.scan_truncated ? ' · partial scan' : '') +
        (scan.omitted_groups ? ' · ' + scan.omitted_groups + ' omitted' : '');
    }
    const leads = rankLeads?.(scan, tab.edits) || [];
    const failed = (report.fit_examples || []).filter(f => f.ok === false).map(f => ({
      ...f, state:'failed', kind:f.kind || 'fit', measurement:f,
      related:f.host ? [{part:f.host}] : [],
    }));
    const history = compareReviews?.(tab.reviews[lod], rev, report, failed, leads);
    if (history) {
      tab.reviews[lod] = history;
      $('#reviewDelta').hidden = false;
      $('#reviewDelta').textContent = 'Finding groups · ' + history.summary;
      $('#reviewMissing').hidden = !history.missing.length;
      $('#reviewMissing p').textContent = history.missing.map(
        ({state, label}) => state + ' · ' + label,
      ).join('\n');
    }
    function issueButton(issue, scope) {
      const b = document.createElement('button');
      b.textContent = [history?.status(scope, issue), issue.touchesEdit && 'Last edit', issue.state, issue.zone, issue.kind.replaceAll('_', ' '), issue.part,
        ...issue.related?.map(r => r.part) || [],
        issue.kind === 'contract' && issue.measurement && [
          issue.measurement.name, issue.measurement.measure,
          Number(issue.measurement.value).toFixed(3) + ' ' + issue.measurement.unit,
          issue.measurement.relation.replaceAll('_',' ') + ' ' + issue.measurement.target,
        ].join(' · '),
        Number.isFinite(issue.fraction_supported) && Math.round(100 * issue.fraction_supported) + '% supported',
        issue.repair].filter(Boolean).join(' · ');
      b.onclick = () => {
        setMotion(false);
        $('#pass').value = '1';
        changeMode(1);
        const camera = issue.camera ?? report.views?.find((v) => v.zone === issue.zone)?.view;
        const primary = tab.model.parts.some(p => p.name === issue.part)
          ? issue.part : issue.related?.[0]?.part;
        if (camera) {
          try {
            loadView(camera, primary);
          } catch (e) {
            error(e);
          }
        } else {
          clear();
          tab.selected = primary;
          if (selected()) {
            tab.cam.fit(tab.model, selected());
            if (issue.position?.length === 3 && issue.position.every(Number.isFinite)) {
              tab.cam.target = issue.position;
              tab.cam.width = tab.cam.height = Math.min(tab.model.span * 0.3,
                Math.max(tab.model.span * 0.035, tab.cam.width, tab.cam.height));
            }
          }
          refresh();
        }
        inspection?.openIssue(issue);
      };
      return b;
    }
    failed.forEach(item => $('#issues').append(issueButton(item, 'fit')));
    (report.issues || []).forEach(item => $('#issues').append(issueButton(item, 'issue')));
    showLeads?.({leads, model:tab.model, lod, tabIndex:index, current,
      buttonFor:item=>issueButton(item,'lead')});
  } catch (e) {
    if (current()) $('#checks').textContent = e.message;
  } finally {
    button.disabled = false;
    button.textContent = 'Review exterior';
    auditing = false;
    const next = queuedAudit;
    queuedAudit = null;
    if (next === tab) scheduleReview();
  }
}
// Only load a bundled panorama the first time its preset is selected.
const loaded = new Map();
function updateLighting() {
  const { env, keyPower, softness, ao } = settings();
  $('#keyValue').textContent = Math.round(keyPower * 100) + '%';
  $('#radiusValue').textContent = (softness * 180 / Math.PI).toFixed(1) + '°';
  $('#aoValue').textContent = Math.round(ao * 100) + '%';
  const file = { 0: 'studio_small_03.hdr', 4: 'peppermint_powerplant.hdr' }[env];
  const label = $('#hdrStatus');
  label.hidden = true;
  if (file && !loaded.has(env)) {
    loaded.set(env, fetch(file)
      .then(async (res) => {
        if (!res.ok) throw Error('HDR unavailable');
        gpu.environment(new Uint8Array(await res.arrayBuffer()), env);
        redraw();
      })
      .catch(() => {
        loaded.delete(env);
        if ($('#environment').selectedIndex === env) {
          label.hidden = false;
          label.textContent = 'Using classic studio. Restart the local server to load bundled HDRs.';
        }
      }));
  }
  redraw();
}
function revealInspection() {
  toggle(true);
  $('#inspection').scrollIntoView({ block: 'nearest' });
}
async function tools() {
  $('#inspect').onclick = () => toggle(inspector.hidden);
  $('#close').onclick = () => toggle(false);
  $('#find').oninput = listParts;
  $('#spin').onclick = () => {
    if (reviewMode === 2) changeMode(0);
    setMotion(!motion);
  };
  $('#lens').onchange = (e) => {
    tab.cam.perspective = !!e.target.selectedIndex;
    redraw();
  };
  $('#fit').onclick = fit;
  $('#camera').onclick = () => $('#cameraFile').click();
  $('#strandPreview').onchange = redraw;
  $('#cameraFile').onchange = async (e) => {
    const file = e.target.files[0],
      owner = tab;
    if (!file) return;
    e.target.value = '';
    try {
      const data = JSON.parse(await file.text());
      if (tab === owner) loadView(data);
    } catch (e) {
      if (tab === owner) error(e);
    }
  };
  $('#lod').onchange = (e) => {
    tab.lod = e.target.selectedIndex;
    activate(index, true);
  };
  $('#audit').onclick = audit;
  $('#reviewOnSave').onchange = (e) => {
    tab.autoReview = e.target.checked;
    scheduleReview();
  };
  $('#pass').onchange = () => changeMode(1);
  $('#cut').oninput = $('#rotation').oninput = redraw;
  $('#environment').onchange = $('#keyPower').oninput = $('#softness').oninput =
    $('#ao').oninput = updateLighting;
  $('#resetLight').onclick = () => {
    $('#environment').selectedIndex = 0;
    for (const id of ['rotation', 'keyPower', 'softness', 'ao', 'exposure']) {
      const field = $('#' + id);
      field.value = field.defaultValue;
    }
    $('#ev').textContent = '0 EV';
    updateLighting();
  };
  $('#exposure').oninput = (e) => {
    $('#ev').textContent = e.target.value + ' EV';
    redraw();
  };
  $('#addHDR').onclick = () => $('#hdr').click();
  $('#hdr').onchange = async (e) => {
    if (!e.target.files.length) return;
    try {
      gpu.environment(new Uint8Array(await e.target.files[0].arrayBuffer()));
      $('#environment').options[3].disabled = false;
      $('#environment').selectedIndex = 3;
      updateLighting();
      showState();
      redraw();
    } catch (e) {
      error(e);
    }
  };
  reference = referenceTools(() => tab, error);
  if(formsAvailable) {
    const module=await import('./form.mjs');
    showEvidence=module.showEvidence;
    $('#formReview').hidden=false;
    const pass=n=>{ setMotion(false); $('#pass').value=String(n); changeMode(1); };
    form=module.formTools({owner:()=>tab,redraw,pass,select:name=>{
      clear();
      tab.saved={cam:tab.cam,angle:tab.angle};
      tab.cam=Object.assign(new Camera(),tab.cam);
      tab.selected=tab.isolated=name;
      angle(0);
    }});
    $('#sweepLight').onclick=()=>{if(sweeping) sweep(false); else {pass(16);sweep(true);}};
  }
  if (inspectionAvailable) {
    const tools = await import('./inspection.mjs');
    const { inspectionTools } = tools;
    rankLeads = tools.rankLeads;
    compareReviews = tools.compareReviews;
    showLeads = tools.showLeads;
    inspection = inspectionTools({
      owner: () => tab, canvas, selected, redraw, snapshot, restore, reveal: revealInspection,
      curvature: () => {
        $('#pass').value = '6';
        changeMode(1);
      },
    });
  } else $('#upgrade').hidden = false;
  $('#pin').onclick = () => {
    if (!selected()) return;
    const text = prompt('What should stay in view after an edit?', 'Check this part');
    if (text === null) return;
    tab.pins.push({ text, view: snapshot(), mark: inspection?.mark(), issue: inspection?.issue() });
    savePins();
    toggle(true);
    $('#notes').scrollIntoView({ block: 'nearest' });
  };
  $('#removePins').onclick = () => {
    tab.pins = [];
    savePins();
  };
  $('#share').onclick = async () => {
    if (!tab.model) return;
    const url = viewLink();
    try {
      await navigator.clipboard.writeText(url);
      $('#share span').textContent = 'Copied';
      setTimeout(() => ($('#share span').textContent = 'Copy view'), 1400);
    } catch {
      prompt('Copy view link', url);
    }
  };
  $('#cyclesView').onclick = () => {
    if (!tab.model) return;
    try {
      const shot = cyclesView(tab.cam, tab.model, canvas.width, canvas.height, Number($('#exposure').value));
      const a = document.createElement('a');
      a.download = tab.name + '.cycles.json';
      a.href = 'data:application/json;charset=utf-8,' + encodeURIComponent(JSON.stringify(shot, null, 2));
      a.click();
    } catch (e) { error(e); }
  };
  $('#save').onclick = () => {
    if (!tab.model) return;
    const a = document.createElement('a');
    a.download = tab.model.name + '.png';
    a.href = canvas.toDataURL();
    a.click();
  };
}
function selected() {
  return tab.model?.parts.find((p) => p.name === tab.selected);
}
function refreshTrial() {
  if (!trial) return;
  const live = online && !pending && last?.state === 'live' && last.revision === tab.revision;
  const mark = inspection?.mark();
  const point = mark?.revision === tab.revision && mark?.name === tab.selected ? mark?.point : undefined;
  trial.refresh(live && tab.source && selected()
    ? {tab:index, lod:tab.lod, revision:tab.revision, part:tab.selected, parts:tab.model.parts, point}
    : null);
}
function refresh() {
  framing();
  refreshTrial();
  const part = selected();
  detail.hidden = !part;
  if (part) {
    $('#detail span').textContent = [
      tab.isolated ? 'Isolated' : null,
      part.name,
      part.mat.name,
      part.source,
    ]
      .filter(Boolean)
      .join('  ·  ');
    $('#copy').textContent = 'Copy details';
  }
  $('#selection').textContent = part
    ? [
        part.name,
        part.mat.name,
        part.quality,
        part.source,
        part.mesh.count / 3 + ' triangles',
        part.mat.extras?.meshwright?.source,
      ]
        .filter(Boolean)
        .join(' · ')
    : '';
  if (!inspector.hidden) listParts();
  inspection?.refresh();
  angles.selectedIndex = tab.angle;
  redraw();
}
function fit() {
  if (tab.model) tab.cam.fit(tab.model, tab.isolated ? selected() : null);
  framing();
  redraw();
}
function clear() {
  if (tab.isolated && tab.saved) {
    tab.cam = tab.saved.cam;
    tab.angle = tab.saved.angle;
  }
  inspection?.resetIssue();
  tab.selected = tab.isolated = null;
  refresh();
}
function angle(i) {
  tab.angle = i;
  [tab.cam.yaw, tab.cam.pitch] = presets[i];
  fit();
  refresh();
}

function showState() {
  refreshTrial();
  const hasModel = !!tab.model;
  if (!online) return message('Reconnecting', 'waiting', hasModel ? '' : 'Waiting for the local server…');
  if (last.state === 'error')
    return message(
      'Build failed',
      'error',
      (hasModel ? 'Showing the last successful build.\n' : '') + last.error,
    );
  if (last.state === 'waiting')
    return message(
      'Waiting',
      'waiting',
      hasModel
        ? ''
        : 'Waiting for ' + tab.name + '\nThe model will appear here on the first successful build.',
    );
  if (last.state === 'building' || pending)
    return message('Updating', 'waiting', hasModel ? '' : 'Loading ' + tab.name + '…');
  message('Live', 'live');
  status.title = 'Compiled and indexed in ' + last.ms + ' ms';
}

// A busy HTTP/1 connection pool can queue fetch behind long-lived event
// streams. Yield our slot once and queue the replacement behind the request.
// Never interrupt another model's subscription after switching tabs.
async function fetchLive(url, options) {
  const owner = events;
  const release = setTimeout(() => {
    if (!owner || owner !== events || options?.signal?.aborted) return;
    disconnect();
    subscribe();
  }, 1200);
  try {
    return await fetch(url, options);
  } finally {
    clearTimeout(release);
  }
}

async function update(revision) {
  request?.abort();
  const controller = (request = new AbortController());
  pending = revision;
  showState();
  const query = new URLSearchParams({ tab: index, lod: tab.lod, revision, base: tab.revision || '' });
  try {
    const res = await fetchLive('data?' + query, { signal: controller.signal });
    if (res.status === 409) return; // A newer build is on the event stream.
    if (!res.ok) throw Error('Could not load the latest model');
    const data = await res.arrayBuffer();
    if (controller.signal.aborted) return;
    const model = await gpu.load(data, () => !controller.signal.aborted);
    if (!model || controller.signal.aborted) return;
    tab.load = { revision, bytes: data.byteLength, ms: last.ms, saved: last.saved, fresh: !!tab.model };
    inspection?.invalidate();
    tab.edits = changeList(tab.model, model);
    listEdits(tab.edits);
    tab.model = model;
    authoredViews(model);
    fallback = false;
    $('#spin').hidden = !model.animated;
    if (!model.animated) setMotion(false);
    checks();
    renderPins();
    tab.revision = revision;
    pending = null;
    scheduleReview();
    tab.button.textContent = model.name;
    document.title = model.name + ' · Meshwright';
    if (tab.selected && !selected()) clear();
    if (!tab.cam.target) fit();
    if (tab.restore) {
      restore(tab.restore);
      delete tab.restore;
    }
    stats.textContent =
      model.parts.length.toLocaleString() +
      (model.parts.length === 1 ? ' part · ' : ' parts · ') +
      model.triangles.toLocaleString() +
      ' triangles' +
      (model.strandCount ? ' · ' + model.strandCount.toLocaleString() + ' preview guides' : '');
    stats.title = model.size.map((v) => (v * 1000).toFixed(1)).join(' × ') + ' mm';
    refresh();
    showState();
    if (document.hidden) disconnect();
  } catch (e) {
    if (!controller.signal.aborted) {
      pending = null;
      error(e);
    }
  }
}
function activate(i, reload = false) {
  if (i === index && !reload) return;
  if(sweeping) sweep(false);
  setMotion(false);
  gpu.resetTree();
  disconnect();
  request?.abort();
  trial?.refresh(null);
  if (tab) {
    tab.button.setAttribute('aria-pressed', 'false');
    if (!reload) tab.model = tab.revision = null;
  }
  index = i;
  tab = tabs[i];
  authoredViews(tab.model);
  inspection?.invalidate();
  reference.refresh();
  framing();
  tab.button.setAttribute('aria-pressed', 'true');
  tab.button.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  pending = null;
  $('#lens').selectedIndex = tab.cam.perspective ? 1 : 0;
  $('#lod').selectedIndex = tab.lod;
  clearTimeout(auditTimer);
  queuedAudit = null;
  $('#reviewOnSave').checked = !!tab.autoReview;
  $('#autoCheck').hidden = $('#level').hidden = $('#audit').hidden = !tab.source;
  if (!reload) {
    stats.textContent = progress.textContent = $('#selection').textContent = $('#info').textContent = '';
    $('#spin').hidden = true;
    listEdits([]);
    listParts();
    inspection?.refresh();
    checks();
    renderPins();
    detail.hidden = true;
    const gl = canvas.getContext('webgl2');
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    message('Connecting', 'waiting', 'Loading ' + tab.name + '…');
  }
  subscribe();
}

function disconnect() {
  events?.close();
  events = null;
}

function subscribe() {
  if (events || !tab) return;
  const stream = (events = new EventSource('events?tab=' + index + '&lod=' + tab.lod));
  stream.addEventListener('yield', () => {
    if (events !== stream) return;
    disconnect();
    const owner = tab;
    setTimeout(() => {
      if (tab === owner && (!document.hidden || !tab.model || pending)) subscribe();
    }, 1000);
  });
  stream.onmessage = (e) => {
    if (stream !== events) return;
    online = true;
    last = JSON.parse(e.data);
    if (last.revision && last.revision !== tab.revision && last.revision !== pending)
      update(last.revision);
    else showState();
  };
  stream.onerror = () => {
    if (stream === events) {
      online = false;
      showState();
    }
  };
}

// Preserve the camera and GPU resources. Rejoining replays the latest revision.
document.addEventListener('visibilitychange', () => {
  if (document.hidden) {
    if (tab?.model && !pending) disconnect();
  } else subscribe();
});

function controls() {
  const points = new Map();
  let dragged = false;
  function orbit(dx, dy) {
    tab.cam.yaw -= dx * 0.008;
    tab.cam.pitch = Math.min(Math.PI / 2, Math.max(-Math.PI / 2, tab.cam.pitch + dy * 0.008));
    angles.selectedIndex = tab.angle = 6;
    redraw();
  }
  function pan(dx, dy) {
    tab.cam.pan[0] += (2 * dx) / canvas.clientWidth;
    tab.cam.pan[1] -= (2 * dy) / canvas.clientHeight;
    redraw();
  }
  function zoom(ratio) {
    tab.cam.magnify(ratio);
    redraw();
  }
  function pick(e, record = false) {
    const r = canvas.getBoundingClientRect();
    const x = Math.floor(((e.clientX - r.left) * canvas.width) / r.width);
    const y = canvas.height - 1 - Math.floor(((e.clientY - r.top) * canvas.height) / r.height);
    const options = settings();
    const part = gpu.draw(tab.cam, mode, tab.isolated, null, [x, y], options);
    if (record && inspection) {
      const cut = mode === 15 ? sectionPlane(tab.model, options) : {};
      cut.cull = part && !part.mat.doubleSided && mode !== 3 && mode !== 15;
      inspection.selectSurface(motion ? null : part, [x, y], cut);
    }
    return part;
  }
  canvas.oncontextmenu = (e) => e.preventDefault();
  canvas.onpointerdown = (e) => {
    if (!tab?.model) return;
    canvas.setPointerCapture(e.pointerId);
    dragged = points.size > 0;
    points.set(e.pointerId, e);
  };
  canvas.onpointermove = (e) => {
    const old = points.get(e.pointerId);
    if (!old || !tab.model) return;
    const dx = e.clientX - old.clientX,
      dy = e.clientY - old.clientY;
    if (!dragged && Math.hypot(dx, dy) < 3) return;
    dragged = true;
    if (points.size === 2) {
      const other = [...points.values()].find((p) => p !== old);
      const distance = (p) =>
        Math.max(1, Math.hypot(p.clientX - other.clientX, p.clientY - other.clientY));
      zoom(distance(e) / distance(old));
    } else if (e.shiftKey || e.altKey || e.buttons !== 1) pan(dx, dy);
    else orbit(dx, dy);
    points.set(e.pointerId, e);
  };
  canvas.onlostpointercapture = (e) => points.delete(e.pointerId);
  canvas.onpointerup = (e) => {
    if (points.delete(e.pointerId) && !dragged && tab.model && e.button === 0) {
      tab.selected = pick(e, true)?.name || tab.isolated;
      refresh();
    }
  };
  canvas.ondblclick = (e) => {
    if (!tab.model || inspection?.isMeasuring()) return;
    if (tab.isolated) return clear();
    const part = pick(e);
    if (part) {
      tab.saved = { cam: tab.cam, angle: tab.angle };
      tab.cam = Object.assign(new Camera(), tab.cam);
      tab.selected = tab.isolated = part.name;
      fit();
    }
    refresh();
  };
  const speed = $('#wheelSpeed'),
    reverse = $('#wheelReverse'),
    action = $('#wheelAction');
  const pref = 'meshwright.navigation';
  try {
    const saved = JSON.parse(localStorage.getItem(pref));
    if (Number.isFinite(saved?.speed)) speed.value = saved.speed;
    reverse.checked = saved?.reverse === true;
    if (saved?.action === 'orbit') action.value = 'orbit';
  } catch {}
  const label = () => ($('#speedLabel').textContent = speed.value + '%');
  label();
  for (const control of [speed, reverse, action])
    control.oninput = () => {
      label();
      try {
        localStorage.setItem(
          pref,
          JSON.stringify({ speed: speed.valueAsNumber, reverse: reverse.checked, action: action.value }),
        );
      } catch {}
    };
  const wheel = new WheelZoom();
  let scale = null;
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      if (!tab?.model || scale != null) return;
      if (e.shiftKey || e.altKey) pan(-e.deltaX, -e.deltaY);
      else if (!e.ctrlKey && action.value === 'orbit') orbit(e.deltaX, e.deltaY);
      else {
        const ratio = wheel.ratio(
          e,
          performance.now(),
          e.ctrlKey ? 100 : speed.valueAsNumber,
          !e.ctrlKey && reverse.checked,
        );
        if (ratio !== 1) zoom(ratio);
      }
    },
    { passive: false },
  );
  canvas.addEventListener('gesturestart', (e) => {
    e.preventDefault();
    scale = 1;
  });
  canvas.addEventListener('gesturechange', (e) => {
    e.preventDefault();
    if (scale && tab?.model && e.scale > 0) {
      zoom(e.scale / scale);
      scale = e.scale;
    }
  });
  const endGesture = () => {
    scale = null;
  };
  canvas.addEventListener('gestureend', endGesture);
  window.addEventListener('blur', endGesture);
  modes.forEach((b, i) => (b.onclick = () => changeMode(i)));
  angles.onchange = () => {
    if (angles.selectedIndex < presets.length) return angle(angles.selectedIndex);
    try {
      const shot = tab.model.shots[angles.value];
      loadView(shot, null, Camera.fromShot(shot));
    } catch (e) {
      error(e);
    }
  };
  $('#reset').onclick = () => {
    clear();
    angle(0);
  };
  $('#clear').onclick = clear;
  $('#copy').onclick = async () => {
    const p = selected(),
      c = tab.cam;
    const text = [
      tab.model.name,
      p.name,
      p.mat.name,
      p.source,
      trial && !$('#trialPanel').hidden && !$('#trialFinish').hidden &&
        [$('#trialFinishInfo').textContent, $('#trialMaterial').textContent].join(' · '),
      'revision ' + tab.revision,
      inspection?.issue() && JSON.stringify(inspection.issue()),
      inspection?.mark() && JSON.stringify(inspection.mark().zone),
      modes[reviewMode].textContent,
      viewLink(),
      'yaw ' +
        Math.round((c.yaw * 180) / Math.PI) +
        '°, pitch ' +
        Math.round((c.pitch * 180) / Math.PI) +
        '°',
    ]
      .filter(Boolean)
      .join(' · ');
    try {
      await navigator.clipboard.writeText(text);
      $('#copy').textContent = 'Copied';
    } catch {
      window.prompt('Copy part details', text);
    }
  };
  if (document.fullscreenEnabled) {
    $('#expand').hidden = false;
    $('#expand').onclick = () =>
      document.fullscreenElement
        ? document.exitFullscreen()
        : document.documentElement.requestFullscreen();
  }
  window.onkeydown = (e) => {
    if (e.key === 'Escape' && trial?.stopDrag()) return;
    if (e.metaKey || e.altKey || e.ctrlKey || e.target.matches('input,select,textarea') || e.target.closest('dialog')) return;
    switch (e.key.toLowerCase()) {
      case '+':
      case '=':
      case '-': {
        if (tab?.model) zoom(e.key === '-' ? 1 / 1.2 : 1.2);
        break;
      }
      case 'escape':
        reference.orbit();
        clear();
        break;
      case 'r':
        $('#reset').click();
        break;
      case 'f':
        fit();
        break;
      case 'i':
        toggle(inspector.hidden);
        break;
      case 'arrowright':
        activate((index + 1) % tabs.length);
        break;
      case 'arrowleft':
        activate((index + tabs.length - 1) % tabs.length);
        break;
    }
  };
  new ResizeObserver(() => {
    const dpr = Math.min(devicePixelRatio, 2);
    canvas.width = Math.max(1, Math.round(canvas.clientWidth * dpr));
    canvas.height = Math.max(1, Math.round(canvas.clientHeight * dpr));
    redraw();
  }).observe(canvas);
}
async function start() {
  gpu = renderer(canvas);
  canvas.onwebglcontextlost = (e) => {
    e.preventDefault();
    message('Paused', 'error', 'Waiting for the GPU to recover…');
  };
  canvas.onwebglcontextrestored = () => location.reload();
  const response = await fetch('tabs');
  if (!response.ok) throw Error('Review unavailable. Run ./mw preview again.');
  const sources = response.headers.get('X-Meshwright-Source')?.split(',') || [];
  $('#trace').hidden = !sources.length;
  const names = await response.json();
  names.forEach((name, i) => {
    const button = document.createElement('button');
    button.textContent = name;
    button.onclick = () => activate(i);
    nav.append(button);
    let pins = [];
    try {
      pins = JSON.parse(localStorage.getItem(location.pathname + i)) || [];
    } catch {}
    tabs.push({
      name,
      button,
      cam: new Camera(),
      angle: 0,
      lod: 0,
      source: sources[i] === '1',
      reviews: [],
      pins,
      latency: [],
    });
  });
  formsAvailable=response.headers.get('X-Meshwright-Form')==='1';
  inspectionAvailable = response.headers.get('X-Meshwright-Inspection') === '1';
  if (response.headers.get('X-Meshwright-Trial') === '1') {
    const { trialTools } = await import('./trial.mjs');
    trial = trialTools(() => {
      if (motion || !selected()) return null;
      const matrix = tab.cam.projection(tab.model, canvas.width / canvas.height);
      return {matrix, center:selected().center, width:canvas.clientWidth, height:canvas.clientHeight};
    }, fetchLive);
    window.addEventListener('blur', () => trial.stopDrag());
    for (const button of document.querySelectorAll('[data-finish]')) {
      button.onclick = () => {
        setMotion(false);
        const pass = button.dataset.finish;
        if (pass !== '0') $('#pass').value = pass;
        changeMode(pass === '0' ? 0 : 1);
      };
    }
    $('#openTrial').onclick = () => {
      toggle(true);
      $('#trialPanel').scrollIntoView({block:'start'});
      if (!$('#trialDiscover').hidden) $('#trialDiscover').click();
    };
  }
  await tools();
  controls();
  let view;
  try {
    view = JSON.parse(decodeURIComponent(location.hash.slice(1)));
  } catch {}
  const i = Number.isInteger(view?.index) && tabs[view.index] ? view.index : 0;
  if (view) {
    tabs[i].restore = view;
    if (tabs[i].source && [0, 1, 2].includes(view.lod)) tabs[i].lod = view.lod;
  }
  activate(i);
  updateLighting();
}
start().catch(error);

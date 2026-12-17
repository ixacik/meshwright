// Distances use scene metres. Rays go through the centre of the actual GPU pick pixel.
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const add = (a, b, s = 1) => a.map((v, i) => v + b[i] * s);
const norm = (v) => Math.hypot(...v);
const unit = (v) => v.map((x) => x / norm(v));
const vector = (v) => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);
const mm = (v) => (v * 1000).toFixed(2);
const xyz = (v) => v.map(mm).join(' / ') + ' mm';

export function project(m, p, w, h) {
  const component = (i) => m[i] * p[0] + m[i + 4] * p[1] + m[i + 8] * p[2] + m[i + 12];
  const d = component(3);
  if (!(d > 0) || Math.abs(component(2)) > d) return null;
  return [((1 + component(0) / d) * w) / 2, ((1 - component(1) / d) * h) / 2];
}

export function pickRay(cam, model, w, h, [x, y]) {
  cam.projection(model, w / h);
  const [right, up, back] = cam.axes();
  const pitch = Math.max(cam.width / w, cam.height / h) / cam.zoom;
  const dx = (x + 0.5 - ((1 + cam.pan[0]) * w) / 2) * pitch;
  const dy = (y + 0.5 - ((1 + cam.pan[1]) * h) / 2) * pitch;
  const target = add(add(cam.target, right, dx), up, dy);
  const origin = cam.perspective ? cam.eye : add(target, back, norm(add(cam.eye, cam.target, -1)));
  return { origin, direction: unit(add(target, origin, -1)), up };
}

// Intersect the clicked part only. Transform the ray into the rigid node's
// local frame so triangle work doesn't depend on assembly size or scene origin.
export function hitPoint(part, ray, { axis = 0, sign = 1, plane = Infinity, cull = false } = {}) {
  const { points: p, indices } = part.mesh.gpu;
  const m = part.matrix;
  const local = (a) => [0, 4, 8].map((i) => m[i] * a[0] + m[i + 1] * a[1] + m[i + 2] * a[2]);
  const [x, y, z] = local(add(ray.origin, m.subarray(12, 15), -1));
  const [dx, dy, dz] = local(ray.direction);
  let nearest = Infinity;
  for (let i = 0; i < indices.length; i += 3) {
    const a = 3 * indices[i],
      b = 3 * indices[i + 1],
      c = 3 * indices[i + 2];
    const ux = p[b] - p[a],
      uy = p[b + 1] - p[a + 1],
      uz = p[b + 2] - p[a + 2];
    const vx = p[c] - p[a],
      vy = p[c + 1] - p[a + 1],
      vz = p[c + 2] - p[a + 2];
    const rx = dy * vz - dz * vy,
      ry = dz * vx - dx * vz,
      rz = dx * vy - dy * vx;
    const det = ux * rx + uy * ry + uz * rz;
    if ((cull ? det : Math.abs(det)) < 1e-18) continue;
    const ax = x - p[a],
      ay = y - p[a + 1],
      az = z - p[a + 2];
    const u = (ax * rx + ay * ry + az * rz) / det;
    if (u < -1e-6 || u > 1 + 1e-6) continue;
    const sx = ay * uz - az * uy,
      sy = az * ux - ax * uz,
      sz = ax * uy - ay * ux;
    const v = (dx * sx + dy * sy + dz * sz) / det;
    if (v < -1e-6 || u + v > 1 + 1e-6) continue;
    const t = (vx * sx + vy * sy + vz * sz) / det;
    if (t > 0 && t < nearest && sign * (ray.origin[axis] + t * ray.direction[axis] - plane) <= 0)
      nearest = t;
  }
  return Number.isFinite(nearest) ? add(ray.origin, ray.direction, nearest) : null;
}

export function measure([a, b, c]) {
  const ab = add(b, a, -1);
  const result = { delta: ab, distance: norm(ab) };
  if (!c) return result;
  const ac = add(c, a, -1);
  if (norm(ac) < 1e-9) return result;
  const along = unit(ac);
  const foot = add(a, along, dot(ab, along));
  return { ...result, foot, sag: norm(add(b, foot, -1)), chord: norm(ac) };
}

// A one-pixel camera avoids rounding to the wrong sample after a pan, zoom
// or cropped perspective view. It tests the exact sightline in the assembly.
export function sightline(name, ray, span) {
  const view = {
    position: ray.origin,
    target: add(ray.origin, ray.direction, span),
    projection: 'orthographic',
    up: ray.up,
    span,
    width: 301,
    crop: [150, 150, 1, 1],
  };
  return { name: 'Visible · ' + name, view, allow: [name], related: [name] };
}

export function testPlan(rules) {
  const zones = [],
    clearance_groups = [];
  for (const { zone, pair } of rules) {
    if (zone) zones.push({ ...zone, name: zones.length + 1 + ' · ' + zone.name });
    if (pair)
      clearance_groups.push({
        name: 'Clear ' + (clearance_groups.length + 1) + ' · ' + pair.join(' / '),
        parts: [pair[0]],
        against: [pair[1]],
      });
  }
  return { zones, clearance_groups };
}

export function finding(issue, model) {
  const names = [
    issue.part,
    ...(issue.related || []).map((x) => x.part),
    ...(issue.measurement?.parts || []),
  ].filter((name) => model.parts.some((p) => p.name === name));
  const parts = [...new Set(names)];
  const points = Array.isArray(issue.measurement?.points)
    ? issue.measurement.points.filter(vector)
    : [];
  const position = vector(issue.position) ? issue.position : points[0];
  return { parts, points, position, kind: issue.kind };
}

const teal = '#007455',
  blue = '#115fbd',
  red = '#d13b29';
function drawOverlay(canvas, tab, part, datum, guides, samples, focus, w, h) {
  const ctx = canvas.getContext('2d');
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const matrix = tab.cam.projection(tab.model, w / h);
  const ratio = w / canvas.clientWidth;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.clearRect(0, 0, w / ratio, h / ratio);
  const screen = (p) => project(matrix, p, w / ratio, h / ratio);
  function stroke(color, dash = false) {
    ctx.strokeStyle = '#ffffffb8';
    ctx.lineWidth = 3;
    ctx.stroke();
    ctx.strokeStyle = color;
    ctx.lineWidth = 1.5;
    if (dash) ctx.setLineDash([4, 3]);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  function line(a, b, color, dash) {
    if (!a || !b) return;
    ctx.beginPath();
    ctx.moveTo(...a);
    ctx.lineTo(...b);
    stroke(color, dash);
  }
  function label(p, text, color) {
    if (!p) return;
    ctx.font = '600 11px system-ui';
    const width = ctx.measureText(text).width + 14;
    const x = Math.max(2, Math.min(p[0] + 9, w / ratio - width - 2));
    const y = Math.max(2, Math.min(p[1] - 25, h / ratio - 21));
    ctx.fillStyle = color;
    ctx.fillRect(x, y, width, 19);
    ctx.fillStyle = 'white';
    ctx.fillText(text, x + 7, y + 13);
  }
  function marker(p, color, r = 4) {
    if (!p) return;
    ctx.beginPath();
    ctx.arc(...p, r, 0, Math.PI * 2);
    stroke(color);
  }
  function bounds(item, color) {
    if (!item) return;
    const pts = item.corners.map(screen);
    for (let i = 0; i < 8; i++)
      for (const bit of [1, 2, 4]) {
        if (!(i & bit)) line(pts[i], pts[i | bit], color);
      }
    const p = screen(item.center);
    if (!p) return;
    line([0, p[1]], [w / ratio, p[1]], color, true);
    line([p[0], 0], [p[0], h / ratio], color, true);
    marker(p, color);
  }
  if (guides) {
    bounds(datum, teal);
    bounds(part, blue);
    if (datum && part && part !== datum) {
      const a = screen(datum.center),
        b = screen(part.center);
      line(a, b, teal);
      label(b, mm(norm(add(part.center, datum.center, -1))) + ' mm', teal);
    }
  }
  if (samples.length) {
    const [a, b, c] = samples.map(screen);
    line(a, b, blue);
    line(b, c, blue);
    line(c, a, teal, true);
    if (b) {
      const { distance, foot, sag } = measure(samples);
      if (foot) line(b, screen(foot), teal);
      label(b, foot ? 'Sag ' + mm(sag) + ' mm' : mm(distance) + ' mm', blue);
    }
    samples.forEach((p) => marker(screen(p), blue));
  }
  if (focus) {
    const pts = focus.points.map(screen);
    pts.forEach((p, i) => {
      if (i) line(pts[i - 1], p, teal);
      marker(p, teal);
    });
    if (focus.position) {
      const p = screen(focus.position);
      marker(p, red, 9);
      marker(p, red, 2);
      label(p, focus.kind.replaceAll('_', ' '), red);
    }
  }
}

export function inspectionTools({
  owner,
  canvas,
  selected,
  redraw,
  snapshot,
  restore,
  reveal,
  curvature,
}) {
  const $ = (id) => document.getElementById(id);
  const overlay = $('guides'),
    before = $('before'),
    wipe = $('wipe');
  let guides = false,
    measuring = false,
    focus,
    only = false,
    mark,
    samples = [],
    baseline;
  const datum = () => owner()?.model?.parts.find((p) => p.name === owner().datum);
  const rules = () => (owner().rules ??= []);
  const pressed = (id, on) => $(id).setAttribute('aria-pressed', String(on));
  const say = (s) => ($('measureError').textContent = s);
  function resetIssue() {
    focus = null;
    only = false;
    $('witness').hidden = true;
  }
  function invalidate() {
    mark = null;
    resetIssue();
    samples = [];
    overlay.hidden = true;
    before.hidden = wipe.hidden = true;
    say('');
  }
  function refresh() {
    const tab = owner(),
      ready = !!tab.model;
    const part = ready && selected(),
      base = datum();
    if (mark && mark.name !== part?.name) mark = null;
    if (focus && focus.active !== tab.selected) resetIssue();
    pressed('bounds', guides);
    pressed('ruler', measuring);
    pressed('focusOnly', only);
    $('hold').disabled = !part;
    $('dropDatum').disabled = !tab.datum;
    $('dimensions').textContent = part
      ? part.name + '\nLocal X / Y / Z · ' + xyz(add(part.mesh.max, part.mesh.min, -1))
      : 'Select a part to inspect its size or set a datum.';
    let alignment = tab.datum ? 'Datum · ' + tab.datum + (base ? '' : ' (missing)') : '';
    if (base && part && part !== base) {
      const delta = add(part.center, base.center, -1);
      alignment += '\nCentre distance · ' + mm(norm(delta)) + ' mm\nWorld ΔX / Y / Z · ' + xyz(delta);
    }
    $('alignment').textContent = alignment;
    let readout = '';
    if (measuring) {
      readout = [
        'Click a surface to start the ruler.',
        'Choose the next surface.',
        'Choose an endpoint to measure the middle point’s distance from the chord.',
        'Click to start again.',
      ][samples.length];
      if (samples.length > 1) {
        const { distance, delta, chord, sag } = measure(samples);
        readout += '\nA–B · ' + mm(distance) + ' mm\nWorld ΔX / Y / Z · ' + xyz(delta);
        if (chord) readout += '\nA–C · ' + mm(chord) + ' mm\nSag at B · ' + mm(sag) + ' mm';
      }
    }
    $('readout').textContent = readout;
    $('see').disabled = !mark || !part;
    $('testHint').textContent = mark
      ? 'Saved ray · ' + mark.name + '\nWorld X / Y / Z · ' + xyz(mark.point)
      : 'Click a surface to test the first hit along that ray.';
    $('separate').disabled = !base || !part || part === base;
    $('testList').textContent = rules()
      .map(({ zone, pair }, i) => i + 1 + '. ' + (zone?.name ?? 'Clear · ' + pair.join(' / ')))
      .join('\n');
    $('planPreview').hidden = $('undoRule').disabled = $('downloadPlan').disabled = !rules().length;
    if ($('planPreview').open) $('planJson').textContent = draft();
    $('capture').disabled = !ready;
    $('forget').disabled = !baseline;
    $('realign').disabled = baseline?.tab !== tab;
    if (!ready) return;
    redraw();
  }
  function selectSurface(part, pixel, clip) {
    const tab = owner();
    mark = null;
    resetIssue();
    if (!part || !pixel) return;
    const ray = pickRay(tab.cam, tab.model, canvas.width, canvas.height, pixel);
    const point = hitPoint(part, ray, clip);
    if (!point) return;
    mark = { name: part.name, zone: sightline(part.name, ray, tab.model.span), point, revision: tab.revision };
    if (measuring) {
      if (samples.length === 3) samples = [];
      samples.push(point);
    }
  }
  function saveRule(rule) {
    if (!rule) return;
    const test = rule.zone ? 'zone' : 'pair';
    if (rules().filter((r) => r[test]).length >= 64)
      return say('Export this plan before adding more tests.');
    if (rules().some((r) => JSON.stringify(r) === JSON.stringify(rule)))
      return say('Test already in this plan.');
    rules().push(rule);
    say('');
    $('testEditor').open = true;
    refresh();
  }
  $('bounds').onclick = () => {
    guides = !guides;
    refresh();
  };
  $('ruler').onclick = () => {
    measuring = !measuring;
    samples = [];
    refresh();
  };
  $('hold').onclick = () => {
    owner().datum = selected()?.name;
    guides = true;
    refresh();
  };
  $('dropDatum').onclick = () => {
    owner().datum = null;
    refresh();
  };
  $('curvature').onclick = curvature;
  $('focusOnly').onclick = () => {
    only = !only;
    refresh();
  };
  $('unfocus').onclick = () => {
    resetIssue();
    refresh();
  };
  $('see').onclick = () => saveRule({ zone: mark.zone });
  $('separate').onclick = () => saveRule({ pair: [datum().name, selected().name] });
  $('undoRule').onclick = () => {
    rules().pop();
    say('');
    refresh();
  };
  const draft = () => JSON.stringify(testPlan(rules()), null, 2);
  $('planPreview').ontoggle = () => {
    if ($('planPreview').open) $('planJson').textContent = draft();
  };
  $('downloadPlan').onclick = () => {
    const a = document.createElement('a');
    a.download = owner().name + '.review.json';
    a.href = 'data:application/json;charset=utf-8,' + encodeURIComponent(draft());
    a.click();
  };
  function openIssue(issue) {
    const tab = owner();
    mark = null;
    samples = [];
    focus = {
      ...finding(issue, tab.model),
      active: tab.selected,
      issue: { ...issue, revision: issue.revision ?? tab.revision },
    };
    only = false;
    const witness = focus.position;
    const numbers = Object.entries(issue.measurement || {})
      .filter(([k, v]) => Number.isFinite(v) && /_(mm|deg)$/.test(k))
      .map(([k, v]) => k.replaceAll('_', ' ') + ' ' + v.toFixed(3));
    $('failure').textContent = [
      [issue.state, issue.kind.replaceAll('_', ' '), focus.issue.revision.slice(0, 8)]
        .filter(Boolean)
        .join(' · '),
      focus.issue.revision !== tab.revision &&
        'Pinned from an earlier revision. Run review again to verify.',
      ...focus.parts.map(
        (name, i) =>
          (i ? 'Blue' : 'Red') +
          ' · ' +
          name +
          ' · ' +
          (tab.model.parts.find((p) => p.name === name).source || ''),
      ),
      witness ? 'World X / Y / Z · ' + xyz(witness) : '',
      ...numbers,
      issue.repair,
    ]
      .filter(Boolean)
      .join('\n');
    $('witness').hidden = false;
    $('focusOnly').disabled = !focus.parts.length;
    refresh();
    reveal();
  }
  function split(value) {
    const n = Math.max(0, Math.min(100, value));
    before.style.clipPath = 'inset(0 ' + (100 - n) + '% 0 0)';
    wipe.style.left = n + '%';
    wipe.setAttribute('aria-valuenow', String(Math.round(n)));
  }
  function slide(e) {
    const { x, width } = before.getBoundingClientRect();
    split(((e.clientX - x) * 100) / width);
  }
  wipe.onpointerdown = (e) => {
    wipe.setPointerCapture(e.pointerId);
    slide(e);
  };
  wipe.onpointermove = (e) => {
    if (wipe.hasPointerCapture(e.pointerId)) slide(e);
  };
  wipe.onkeydown = (e) => {
    if (!['ArrowLeft', 'ArrowRight'].includes(e.key)) return;
    e.stopPropagation();
    e.preventDefault();
    split(+wipe.getAttribute('aria-valuenow') + (e.key === 'ArrowLeft' ? -5 : 5));
  };
  const divide = (tab) =>
    JSON.stringify([
      tab.cam.yaw,
      tab.cam.pitch,
      tab.cam.roll,
      tab.cam.target,
      tab.cam.width,
      tab.cam.height,
      tab.cam.zoom,
      tab.cam.pan,
      !!tab.cam.perspective,
      tab.cam.frame,
      tab.isolated,
      canvas.width,
      canvas.height,
    ]);
  $('capture').onclick = () => {
    const tab = owner();
    if (!tab.cam.eye) return say('Wait for a complete frame before capturing.');
    before.width = canvas.width;
    before.height = canvas.height;
    before.getContext('2d').drawImage(canvas, 0, 0);
    baseline = {
      tab,
      view: snapshot(),
      projection: divide(tab),
      revision: tab.revision,
      distance: norm(add(tab.cam.eye, tab.cam.target, -1)),
    };
    split(50);
    refresh();
  };
  $('forget').onclick = () => {
    baseline = null;
    before.width = before.height = 1;
    before.hidden = wipe.hidden = true;
    $('compareInfo').textContent =
      'Capture the current view before editing. Drag the divider to compare.';
    refresh();
  };
  $('realign').onclick = () => {
    restore(baseline.view);
    // Keep the eye fixed when a live edit changes the model's overall span.
    if (baseline.view.perspective) owner().cam.distance = baseline.distance;
    redraw();
  };
  function draw(motion) {
    const tab = owner(),
      part = selected();
    overlay.hidden = motion || !(samples.length || focus || (guides && (part || datum())));
    if (!overlay.hidden)
      drawOverlay(overlay, tab, part, datum(), guides, samples, focus, canvas.width, canvas.height);
    if (!baseline) return;
    const same = baseline.tab === tab;
    const matches =
      same &&
      baseline.projection === divide(tab) &&
      (!tab.cam.perspective ||
        Math.abs(norm(add(tab.cam.eye, tab.cam.target, -1)) - baseline.distance) < 1e-8);
    before.hidden = wipe.hidden = !matches;
    const label = 'Before · ' + baseline.tab.name + ' · ' + baseline.revision.slice(0, 8);
    $('compareInfo').textContent =
      label +
      '\n' +
      (!same
        ? 'Return to this tab to compare.'
        : matches
          ? 'Drag the divider to compare. Picks use the live model.'
          : before.width !== canvas.width || before.height !== canvas.height
            ? 'Restore the original viewport size.'
            : 'View changed. Match view to compare.');
  }
  $('inspection').hidden = $('measure').hidden = false;
  $('measure').onclick = () => {
    guides = true;
    refresh();
    reveal();
  };
  return {
    draw,
    refresh,
    invalidate,
    selectSurface,
    openIssue,
    issue: () => focus?.issue,
    mark: () => mark,
    restoreMark: (m) => {
      mark = m;
      refresh();
    },
    highlight: () => focus && { parts: focus.parts, only },
    resetIssue,
    isMeasuring: () => measuring,
  };
}

// A grouped finding can name an unchanged representative while another
// example in that same group has just moved. Retain the compiler order on ties.
export function rankLeads(scan, edits) {
  const changed = new Set((edits || []).map(e => e.name));
  return (scan?.findings || []).map(f => ({
    ...f,
    touchesEdit: [f.part, f.other, ...(f.examples || []).flat()].some(id => changed.has(id)),
    related: f.other ? [{part:f.other}] : [],
    measurement:f,
  })).sort((a,b) => Number(b.touchesEdit) - Number(a.touchesEdit));
}

// Compare groups of evidence. A change to the camera crop or sampled witness
// need not mean that a different constraint failed. Pixel islands in one zone
// can merge or split, so they share a key and a single count.
function reviewIdentity(scope, issue) {
  const m = issue.measurement || {};
  const pair = scope === 'lead'
    ? [issue.part, issue.other].filter(Boolean).sort()
    : [issue.part, issue.host, ...(m.parts || [])];
  return JSON.stringify([scope, issue.kind, issue.zone, pair,
    m.group, m.name, m.measure, m.from, m.to]);
}

// Retain just a small identity and label per group, never screenshots or
// report objects. The viewer keeps separate snapshots by tab and LOD.
export function compareReviews(previous, revision, report, fits, leads) {
  if (previous?.revision === revision) return previous;
  const scan = report.physical;
  const fitCount = report.coverage?.fits;
  const partial = {
    fit: !fitCount || fitCount.failed > fits.length,
    issue: !!(report.omitted || report.unchecked || !report.views),
    lead: !scan || !!(scan.scan_truncated || scan.omitted_groups),
  };
  const coverage = Object.fromEntries(Object.entries(report.coverage || {}).map(
    ([name, data]) => [name, data.tested],
  ));
  const plan = report.review_plan_id;
  const baseline = !previous || plan == null || plan !== previous.plan;
  const groups = new Map(), missing = [];
  for (const [scope, entries] of [['fit', fits], ['issue', report.issues || []], ['lead', leads]]) {
    for (const issue of entries) {
      const key = reviewIdentity(scope, issue);
      const label = [issue.kind.replaceAll('_', ' '), issue.zone, issue.part,
        issue.host || issue.other, issue.measurement?.name].filter(Boolean).join(' · ');
      const state = baseline ? '' : previous.groups.has(key) ? 'Persistent'
        : previous.partial[scope] ? 'First seen' : 'New';
      const advisory = scope === 'lead' || issue.state === 'candidate' || issue.kind.startsWith('possible_');
      groups.set(key, {scope, label, state, advisory});
    }
  }
  if (!baseline) {
    for (const [key, group] of previous.groups) {
      if (groups.has(key)) continue;
      const {scope, label} = group;
      const reduced = Object.entries(previous.coverage).some(([name, count]) =>
        (scope === 'fit') === (name === 'fits') && (coverage[name] ?? 0) < count);
      // A disappearing heuristic is never proof of a repair.
      const state = partial[scope] || reduced ? 'Unconfirmed'
        : group.advisory ? 'No longer listed' : 'Resolved';
      missing.push({label, state});
    }
  }
  const counts = new Map();
  for (const {state} of [...groups.values(), ...missing]) {
    if (state) counts.set(state, (counts.get(state) || 0) + 1);
  }
  const summary = baseline ? (previous ? 'Review baseline reset' : 'First review')
    : [...counts].map(([s,n]) => n + ' ' + s.toLowerCase()).join(' · ') || 'No findings in either review';
  return {revision, plan, partial, coverage, groups, missing, summary,
    status: (scope, issue) => groups.get(reviewIdentity(scope, issue))?.state};
}

// Acknowledgements are local notes on measured advisory contacts. Do not
// transfer a note to similar-looking parts, an abbreviated group or a
// declared check. Mesh keys hash the complete geometry buffers.
export function acknowledgementKey(finding, parts, lod) {
  const f = finding.measurement;
  if (!f || f.state !== 'candidate' || !f.part || !f.other || !vector(f.position)) return null;
  let pairs;
  if (['crossing','possible_enclosure','near_gap'].includes(f.kind)) pairs = f.pairs;
  else if (['partial_bearing','missed_bearing','mount_gap'].includes(f.kind)) pairs = f.affected;
  else return null;
  if (!Number.isInteger(pairs) || pairs < 1 || pairs !== f.examples?.length ||
      !Number.isInteger(f.instances) || f.instances !== f.affected || f.typical) return null;
  const ids = new Set();
  const unique = new Set();
  for (const pair of f.examples) {
    if (!Array.isArray(pair) || pair.length !== 2) return null;
    unique.add(JSON.stringify([...pair].sort()));
    pair.forEach(id => ids.add(id));
  }
  if (unique.size !== pairs || !unique.has(JSON.stringify([f.part,f.other].sort()))) return null;
  const geometry = [];
  for (const id of [...ids].sort()) {
    const p = parts.get(id);
    if (!p?.mesh.key || p.rest?.length !== 16 || !p.rest.every(Number.isFinite)) return null;
    geometry.push([id, p.mesh.key, [...p.rest], p.motion]);
  }
  // Moving a declaration in its file can change its line without changing
  // any physical evidence. Names, peer counts and measurements stay in the key.
  const {source, other_source, priority, repair, ...evidence} = f;
  return JSON.stringify([lod, geometry, evidence]);
}

export function changeAcknowledgement(notes, key, reason) {
  if (!key) throw Error('This lead has incomplete evidence.');
  const next = new Map(notes);
  if (reason === null) next.delete(key);
  else {
    const text = reason.trim();
    if (!text || text.length > 300) throw Error('Enter a reason of 1–300 characters.');
    next.set(key,text);
  }
  return next;
}

export function showLeads({leads, model, lod, tabIndex, buttonFor, current}) {
  if (!leads.length) return;
  const root = document.createElement('div');
  document.getElementById('issues').append(root);
  const storageKey = 'mw-leads-v1:' + location.pathname + ':' + tabIndex;
  const parts = new Map(model.parts.map(p=>[p.name,p]));
  const rows = leads.map(item => ({item, key:acknowledgementKey(item,parts,lod)}));
  let notes = new Map(), limit = 8;
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) || '[]');
    notes = new Map(saved.filter(([k,v])=>typeof k === 'string' && typeof v === 'string' && v.trim()));
  } catch {}
  function update(key, reason) {
    if (!current()) return;
    try {
      const next = changeAcknowledgement(notes,key,reason);
      localStorage.setItem(storageKey,JSON.stringify([...next]));
      notes = next;
      render(true);
    } catch (e) {
      alert('Could not save this local note. ' + e.message);
    }
  }
  function entry(parent, {item,key}) {
    parent.append(buttonFor(item));
    if (!key) return;
    const active = notes.has(key);
    if (active) {
      const reason = document.createElement('p');
      reason.textContent = notes.get(key);
      parent.append(reason);
    }
    const edit = document.createElement('button');
    edit.className = 'leadNote';
    edit.textContent = active ? 'Reopen lead' : 'Acknowledge with reason';
    edit.onclick = () => {
      if (active) return update(key,null);
      const text = prompt('Why is this contact intentional? Saved locally for this geometry.');
      if (text !== null) update(key,text);
    };
    parent.append(edit);
  }
  function render(expand) {
    root.replaceChildren();
    const active = rows.filter(row=>!notes.has(row.key));
    const known = rows.filter(row=>notes.has(row.key));
    if (known.length) {
      const details = document.createElement('details');
      details.className = 'knownLeads';
      details.open = expand;
      const title = document.createElement('summary');
      title.textContent = 'Acknowledged physical leads · ' + known.length;
      details.append(title);
      for (const row of known) entry(details,row);
      root.append(details);
    }
    for (const row of active.slice(0,limit)) entry(root,row);
    if (active.length > limit) {
      const more = document.createElement('button');
      more.textContent = 'Show more physical leads (' + (active.length - limit) + ' remaining)';
      more.onclick = () => { limit += 8; render(false); };
      root.append(more);
    }
  }
  render(false);
}

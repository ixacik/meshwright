import { project } from './inspection.mjs';

const axes = 'XYZ';
const mm = (x) => (x * 1000).toFixed(2);
const world = (m, x, y, z) =>
  [0, 1, 2].map((i) => m[i] * x + m[i + 4] * y + m[i + 8] * z + m[i + 12]);

// Intersect the actual triangles, including accumulated parent transforms.
// Store only the section, so a pinned curve survives an edit without retaining a mesh.
export function sliceParts(parts, axis, at) {
  const horizontal = axis === 0 ? 2 : 0,
    vertical = axis === 1 ? 2 : 1;
  const lines = [];
  for (const p of parts) {
    if (p.corners.every((c) => c[axis] < at) || p.corners.every((c) => c[axis] > at)) continue;
    const { points, indices } = p.mesh.gpu,
      m = p.matrix;
    const depth = (i) =>
      m[axis] * points[i] +
      m[axis + 4] * points[i + 1] +
      m[axis + 8] * points[i + 2] +
      m[axis + 12] -
      at;
    const cross = (a, b, u, v) => {
      const t = u / (u - v);
      const coord = (k) => points[a + k] + t * (points[b + k] - points[a + k]);
      const vec = world(m, coord(0), coord(1), coord(2));
      return [vec[horizontal], vec[vertical]];
    };
    for (let i = 0; i < indices.length; i += 3) {
      const a = 3 * indices[i],
        b = 3 * indices[i + 1],
        c = 3 * indices[i + 2];
      const u = depth(a),
        v = depth(b),
        w = depth(c);
      if (u < 0 === v < 0 && v < 0 === w < 0) continue;
      const segment = [];
      if (u < 0 !== v < 0) segment.push(cross(a, b, u, v));
      if (v < 0 !== w < 0) segment.push(cross(b, c, v, w));
      if (w < 0 !== u < 0) segment.push(cross(c, a, w, u));
      lines.push(segment);
    }
  }
  return { axis, at, lines, label: axes[horizontal] + ' × ' + axes[vertical] };
}

function plot(canvas, now, prior = []) {
  const w = canvas.width,
    h = canvas.height,
    ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, w, h);
  let minX = Infinity,
    maxX = -Infinity,
    minY = Infinity,
    maxY = -Infinity;
  for (const set of [now, prior])
    for (const line of set)
      for (const [x, y] of line) {
        minX = Math.min(minX, x);
        maxX = Math.max(maxX, x);
        minY = Math.min(minY, y);
        maxY = Math.max(maxY, y);
      }
  if (!Number.isFinite(minX)) return 'No intersection';
  const scale = Math.min((w - 42) / (maxX - minX || 1e-8), (h - 38) / (maxY - minY || 1e-8));
  for (const lines of [prior, now]) {
    ctx.beginPath();
    for (const line of lines)
      for (const [i, [x, y]] of line.entries())
        ctx[i ? 'lineTo' : 'moveTo'](
          w / 2 + (x - (minX + maxX) / 2) * scale,
          h / 2 - (y - (minY + maxY) / 2) * scale,
        );
    ctx.strokeStyle = lines === prior ? '#ed9a50' : '#52e0cc';
    ctx.lineWidth = lines === prior ? 6 : 3;
    ctx.stroke();
  }
  return mm(maxX - minX) + ' × ' + mm(maxY - minY) + ' mm';
}

export function profileLines(stroke, section, key) {
  const dim = 'xyz'.indexOf(section.axis);
  const pts = section[key].map((v, i) => [
    stroke.center[dim] + stroke.radii[dim] * (i / 16 - 1),
    v,
  ]);
  return pts.slice(1).flatMap((p, i) => (p[1] == null || pts[i][1] == null ? [] : [[pts[i], p]]));
}

export function formTools({ owner, redraw, pass, select }) {
  const $ = (id) => document.getElementById(id);
  const axis = $('sliceAxis'),
    flip = $('flipCut'),
    marker = $('sculptPoints');
  const chart = $('sectionChart'),
    hint = $('sectionHint'),
    picker = $('strokeSelect');
  let stroke, cache;
  const parts = (tab) =>
    tab.isolated ? tab.model.parts.filter((p) => p.name === tab.isolated) : tab.model.parts;
  function settings(clip) {
    const tab = owner(),
      model = tab?.model;
    const k = axis.selectedIndex;
    const p = tab?.isolated && model?.parts.find((p) => p.name === tab.isolated);
    const sectionAt = p
      ? p.center[k] +
        (clip - 0.5) *
          (Math.max(...p.corners.map((c) => c[k])) - Math.min(...p.corners.map((c) => c[k])))
      : undefined;
    return { sectionAxis: k, reverseCut: flip.checked, sectionAt };
  }
  const station = (model, opts) =>
    opts.sectionAt ??
    model.center[opts.sectionAxis] + (opts.clip - 0.5) * model.size[opts.sectionAxis];
  function draw(mode, opts, playing) {
    const tab = owner(),
      model = tab.model;
    const cutting = mode === 15;
    $('sectionPlot').hidden = !cutting;
    if (cutting && !playing) {
      const at = station(model, opts),
        k = opts.sectionAxis;
      const key = [tab.revision, k, at, tab.isolated].join('/');
      if (cache?.key !== key) {
        const slice = sliceParts(parts(tab), k, at);
        cache = { ...slice, key };
        const pinned = tab.pinnedSlice?.axis === k ? tab.pinnedSlice : null;
        const bounds = plot(chart, slice.lines, pinned?.lines);
        hint.textContent =
          axes[k] +
          ' = ' +
          mm(at) +
          ' mm · ' +
          slice.label +
          ' · ' +
          bounds +
          (pinned ? '\nAmber · ' + mm(pinned.at) + ' mm at LOD ' + pinned.lod : '');
        $('pinSlice').disabled = !slice.lines.length;
        $('clearSlice').disabled = !tab.pinnedSlice;
      }
    }
    marker.hidden = playing || !stroke || !$('witnessToggle').checked;
    if (marker.hidden) return;
    const part = model.parts.find((p) => p.name === stroke.part);
    if (!part) return;
    const w = (marker.width = marker.clientWidth * 2),
      h = (marker.height = marker.clientHeight * 2);
    const m = tab.cam.projection(model, w / h),
      ctx = marker.getContext('2d');
    for (const { before, after } of stroke.witnesses) {
      const a = project(m, world(part.matrix, ...before), w, h),
        b = project(m, world(part.matrix, ...after), w, h);
      if (!a || !b) continue;
      ctx.strokeStyle = '#cd731c';
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.moveTo(...a);
      ctx.lineTo(...b);
      ctx.stroke();
      ctx.fillStyle = '#23e0c3';
      ctx.strokeStyle = '#103934';
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(...b, 5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
  }
  function showStroke() {
    stroke = owner()?.model?.sculpts?.[picker.selectedIndex];
    $('strokeInfo').hidden = !stroke;
    if (!stroke) return;
    $('strokeCount').textContent =
      stroke.moved_vertices +
      ' moved · ' +
      stroke.added_vertices +
      ' added · ' +
      stroke.max_displacement_mm.toFixed(2) +
      ' mm peak' +
      (stroke.final_shape ? '' : ' · intermediate shape');
    const plots = $('profiles');
    plots.replaceChildren();
    for (const s of stroke.sections || []) {
      const c = document.createElement('canvas'),
        label = document.createElement('small');
      c.width = 560;
      c.height = 166;
      label.textContent =
        (s.axis + ' × ' + s.height).toUpperCase() +
        ' · ' +
        plot(c, profileLines(stroke, s, 'after'), profileLines(stroke, s, 'before'));
      plots.append(c, label);
    }
  }
  function refresh() {
    const prev = picker.value;
    picker.replaceChildren();
    for (const row of owner()?.model?.sculpts || []) {
      const option = document.createElement('option');
      option.textContent = row.part + ' · stroke ' + row.stroke;
      picker.append(option);
      if (option.value === prev) option.selected = true;
    }
    cache = null;
    showStroke();
  }
  $('openSlice').onclick = () => pass(15);
  axis.onchange = flip.onchange = () => pass(15);
  $('clayStudy').onclick = () => pass(1);
  $('pinSlice').onclick = () => {
    if (!cache) return;
    owner().pinnedSlice = { ...cache, lod: owner().lod };
    cache = null;
    redraw();
  };
  $('clearSlice').onclick = () => {
    delete owner().pinnedSlice;
    cache = null;
    redraw();
  };
  picker.onchange = () => {
    showStroke();
    redraw();
  };
  $('witnessToggle').onchange = redraw;
  $('focusStroke').onclick = () => {
    if (stroke) {
      select(stroke.part);
      pass(1);
    }
  };
  return { settings, draw, refresh };
}

// The server returns only diagnostics generated by this revision. No local
// source paths can be requested by clicking a review card.
export function showEvidence(rows, open) {
  const panel = document.getElementById('evidence');
  panel.replaceChildren();
  for (const row of rows ?? []) {
    const card = document.createElement('details'),
      head = document.createElement('summary');
    head.textContent = row.name + ' · ' + row.state;
    card.dataset.state = row.state;
    card.open = row.state !== 'passed';
    card.append(head);
    const text = document.createElement('p');
    const fmt = (n) => n.toFixed(2);
    text.textContent = [
      row.holdout ? 'Holdout' : row.kind,
      Number.isFinite(row.rms_px) && 'RMS ' + fmt(row.rms_px) + ' / ' + fmt(row.target_px) + ' px',
      row.worst &&
        'Worst · ' +
          row.worst.name +
          ' ' +
          fmt(row.worst.error_px) +
          ' px' +
          (row.max_landmark_px != null ? ' (limit ' + row.max_landmark_px + ' px)' : ''),
      row.moved_vertices != null && row.moved_vertices + ' vertices · ' + fmt(row.max_displacement_mm) + ' mm peak',
      row.rise_mm != null && 'Rise ' + fmt(row.rise_mm) + ' mm toward ' + row.toward,
      row.expected && 'Cyan expected · amber measured',
      row.first_hit && 'First hit · ' + row.first_hit,
      row.depth_mm != null && fmt(row.depth_mm) + ' mm',
      row.reason,
    ]
      .filter(Boolean)
      .join('\n');
    card.append(text);
    if (row.camera) {
      const btn = document.createElement('button');
      btn.textContent = 'Inspect view';
      btn.onclick = () => open(row.camera);
      card.append(btn);
    }
    for (const image of row.images) {
      const button = document.createElement('button');
      button.className = 'proofImage';
      const img = document.createElement('img');
      img.alt = image.title;
      img.src = image.src;
      button.append(img, image.title);
      button.onclick = () => {
        const dialog = document.getElementById('proofDialog');
        dialog.querySelector('img').src = img.src;
        dialog.querySelector('p').textContent =
          head.textContent + ' · ' + image.title + '\n' + text.textContent;
        dialog.showModal();
      };
      card.append(button);
    }
    panel.append(card);
  }
}

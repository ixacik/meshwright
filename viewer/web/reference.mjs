// Store marks in the photograph's own coordinates. They move with it during
// alignment. Camera pixels always refer to the full, uncropped square.
export function gate(cam, w, h) {
  if (cam.frame) {
    const [size, x, y, cw, ch] = cam.frame;
    const unit = Math.min(w / cw, h / ch);
    return { side: size * unit, x: (size / 2 - x) * unit, y: (size / 2 - y) * unit };
  }
  return { side: Math.max(w, h), x: w / 2, y: h / 2 };
}

export function projectPhoto(photo, [x, y], inverse = false) {
  const a = (photo.angle * Math.PI) / 180;
  const c = Math.cos(a),
    s = Math.sin(a);
  if (inverse) {
    x -= photo.x;
    y -= photo.y;
    return [(x * c + y * s) / photo.scale, (y * c - x * s) / photo.scale];
  }
  return [photo.x + (x * c - y * s) * photo.scale, photo.y + (x * s + y * c) * photo.scale];
}

// Recover the camera's optical centre even after panning. A square export
// pads the longer viewport axis and the photo identically to the CLI.
export function registration(cam, model, photo, w, h, exposure) {
  const g = gate(cam, w, h);
  const width = cam.frame?.[0] ?? 1200;
  cam.projection(model, w / h);
  const distance = Math.hypot(...cam.eye.map((x, i) => x - cam.target[i]));
  const span = (Math.max(cam.width / w, cam.height / h) * g.side) / cam.zoom;
  const fov = (360 / Math.PI) * Math.atan(span / (2 * distance));
  if (cam.perspective && (fov < 1 || fov > 170))
    throw Error('Zoom closer to a standard lens before exporting.');
  const center = [
    width * (0.5 + (g.x - w * (1 + cam.pan[0]) * 0.5) / g.side),
    width * (0.5 + (g.y - h * (1 - cam.pan[1]) * 0.5) / g.side),
  ];
  const landmarks = photo.marks.map(({ point, ...mark }) => {
    const pixel = projectPhoto(photo, point).map(
      (value, i) => Math.round((value * width + center[i]) * 1000) / 1000,
    );
    return { ...mark, pixel };
  });
  const view = {
    position: cam.eye,
    target: cam.target,
    up: cam.axes()[1],
    width,
    exposure,
    projection: cam.perspective ? 'perspective' : 'orthographic',
    ...(cam.perspective ? { fov } : { span }),
    ...(cam.key ? { light: cam.key } : {}),
    landmarks,
  };
  return { view, center };
}

// Only captured views are exported. Subsequent camera changes must not
// silently move the target when the user is checking another angle.
export function matchPlan(views, rms, peak, requireHeld) {
  if (!views.length || views.length > 64) throw Error('Capture 1–64 views first.');
  if (![rms, peak].every((v) => Number.isFinite(v) && v >= 0))
    throw Error('Set both error limits to nonnegative pixel values.');
  const names = new Set();
  for (const v of views) {
    if (!/^[A-Za-z0-9_-]{1,64}$/.test(v.name) || names.has(v.name.toLowerCase()))
      throw Error('Choose a distinct name with letters, digits, hyphens or underscores.');
    names.add(v.name.toLowerCase());
    if (!v.camera.landmarks?.some((m) => m.anchor)) throw Error('Add a model landmark first.');
    if (!v.photo_png || v.photo_png.length > 33554432) throw Error('Choose a smaller photograph.');
  }
  if (requireHeld && !views.some((v) => v.holdout)) throw Error('Capture a holdout view.');
  if (views.every((v) => v.holdout)) throw Error('Capture a fitting view as well.');
  return { target_px: rms, max_landmark_px: peak, require_holdout: requireHeld, views };
}

const defaults = { x: 0, y: 0, scale: 1, angle: 0 };
export function referenceTools(owner, reportError) {
  const $ = (id) => document.getElementById(id);
  const ref = $('reference'),
    panel = $('overlay'),
    tool = $('photoTool'),
    anchor = $('anchor');
  let drag;
  const current = () => owner()?.photo;
  function paintImage(ctx, photo, x, y, side) {
    const { image } = photo;
    ctx.save();
    ctx.translate(x + side * photo.x, y + side * photo.y);
    ctx.rotate((photo.angle * Math.PI) / 180);
    const scale = (photo.scale * side) / Math.max(image.width, image.height);
    ctx.scale(scale, scale);
    ctx.drawImage(image, -image.width / 2, -image.height / 2);
    ctx.restore();
  }
  function draw() {
    const photo = current();
    if (!photo || ref.hidden) return;
    const w = ref.clientWidth,
      h = ref.clientHeight;
    if (!w || !h) return;
    const ratio = Math.min(devicePixelRatio, 2);
    ref.width = Math.round(w * ratio);
    ref.height = Math.round(h * ratio);
    const ctx = ref.getContext('2d');
    ctx.scale(ratio, ratio);
    const g = gate(owner().cam, w, h);
    ctx.globalAlpha = photo.opacity;
    paintImage(ctx, photo, g.x, g.y, g.side);
    ctx.globalAlpha = 1;
    ctx.font = 'bold 12px system-ui';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const [i, m] of photo.marks.entries()) {
      const [x, y] = projectPhoto(photo, m.point);
      ctx.beginPath();
      ctx.arc(g.x + x * g.side, g.y + y * g.side, 10, 0, Math.PI * 2);
      ctx.fillStyle = i === photo.selected ? '#ab4312' : '#005b53';
      ctx.fill();
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = ctx.fillStyle = '#fff';
      ctx.stroke();
      ctx.fillText(String(i + 1), g.x + x * g.side, g.y + y * g.side);
    }
  }
  function mode(value) {
    tool.value = value;
    drag = null;
    ref.style.pointerEvents = value === 'orbit' ? 'none' : 'auto';
    ref.style.cursor = value === 'pan' ? 'move' : 'crosshair';
    $('photoHint').textContent = {
      orbit: 'Drag the model. Select a part to suggest its center.',
      pan: 'Drag the photograph. Marks stay attached to it.',
      mark: 'Enter an anchor and click the photo. Drag a mark to edit it.',
    }[value];
  }
  function list() {
    const photo = current();
    const items = $('marks');
    items.replaceChildren();
    photo.marks.forEach((m, i) => {
      const button = document.createElement('button');
      button.textContent = i + 1 + ' · ' + (m.anchor || m.name);
      button.setAttribute('aria-pressed', String(i === photo.selected));
      button.onclick = () => {
        photo.selected = i;
        anchor.value = m.anchor ?? '';
        list();
        draw();
      };
      items.append(button);
    });
    $('dropMark').disabled = photo.selected < 0;
    $('updateMark').disabled = photo.selected < 0;
  }
  function refresh() {
    drag = null;
    const photo = current();
    panel.hidden = ref.hidden = !photo;
    if (!photo) return;
    mode('orbit');
    anchor.value = '';
    const tab = owner();
    tab.comparisons ??= [];
    $('rmsLimit').value = tab.rmsLimit ?? 2;
    $('peakLimit').value = tab.peakLimit ?? 4;
    $('requireHeld').checked = !!tab.requireHeld;
    $('holdout').checked = false;
    $('referenceName').value = '';
    renderViews();
    $('opacity').value = photo.opacity;
    $('photoSize').value = photo.scale;
    $('photoRoll').value = photo.angle;
    list();
    draw();
  }
  const point = (e) => {
    const r = ref.getBoundingClientRect(),
      g = gate(owner().cam, r.width, r.height);
    return [(e.clientX - r.left - g.x) / g.side, (e.clientY - r.top - g.y) / g.side];
  };
  function readAnchor() {
    const name = anchor.value.trim();
    if (!name.includes('.') || name.startsWith('.') || name.endsWith('.')) {
      anchor.setCustomValidity('Enter an anchor such as body.center.');
      anchor.reportValidity();
      return null;
    }
    anchor.setCustomValidity('');
    return name;
  }
  anchor.oninput = () => anchor.setCustomValidity('');
  tool.onchange = () => {
    mode(tool.value);
    if (tool.value === 'mark' && owner().selected && !anchor.value)
      anchor.value = owner().selected + '.center';
  };
  ref.onpointerdown = (e) => {
    const photo = current();
    if (!photo || drag || e.button !== 0) return;
    const [x, y] = point(e);
    const pan = tool.value === 'pan';
    if (!pan) {
      const radius = 13 / gate(owner().cam, ref.clientWidth, ref.clientHeight).side;
      const i = photo.marks.findIndex((m) => {
        const [u, v] = projectPhoto(photo, m.point);
        return Math.hypot(u - x, v - y) < radius;
      });
      if (i < 0) {
        const name = readAnchor();
        if (!name || photo.marks.length >= 4096) return;
        photo.selected = photo.marks.length;
        photo.marks.push({ anchor: name, name, point: projectPhoto(photo, [x, y], true) });
        anchor.value = '';
      } else {
        photo.selected = i;
        anchor.value = photo.marks[i].anchor ?? '';
      }
      list();
      draw();
    }
    drag = { id: e.pointerId, x, y, pan };
    ref.setPointerCapture(e.pointerId);
  };
  ref.onpointermove = (e) => {
    if (!drag || drag.id !== e.pointerId) return;
    const photo = current(),
      [x, y] = point(e);
    if (drag.pan) {
      photo.x += x - drag.x;
      photo.y += y - drag.y;
      drag.x = x;
      drag.y = y;
    } else photo.marks[photo.selected].point = projectPhoto(photo, [x, y], true);
    draw();
  };
  ref.onlostpointercapture = () => {
    drag = null;
  };
  for (const [id, k] of [
    ['photoSize', 'scale'],
    ['photoRoll', 'angle'],
    ['opacity', 'opacity'],
  ])
    $(id).oninput = (e) => {
      current()[k] = e.target.valueAsNumber;
      draw();
    };
  $('resetPhoto').onclick = () => {
    Object.assign(current(), defaults);
    refresh();
  };
  $('removePhoto').onclick = () => {
    current().image.close();
    delete owner().photo;
    refresh();
  };
  $('dropMark').onclick = () => {
    const photo = current();
    photo.marks.splice(photo.selected, 1);
    photo.selected = -1;
    anchor.value = '';
    list();
    draw();
  };
  $('updateMark').onclick = () => {
    const name = readAnchor();
    if (!name) return;
    const photo = current(),
      mark = photo.marks[photo.selected];
    delete mark.world;
    mark.anchor = mark.name = name;
    list();
  };
  $('addImage').onclick = () => $('image').click();
  $('image').onchange = async (e) => {
    const tab = owner(),
      file = e.target.files[0];
    e.target.value = '';
    if (!file) return;
    try {
      const image = await createImageBitmap(file);
      if (tab !== owner()) {
        image.close();
        return;
      }
      tab.photo?.image.close();
      tab.photo = { ...defaults, image, marks: [], selected: -1, opacity: 0.45 };
      refresh();
      mode('pan');
    } catch {
      reportError(Error('Choose a readable photograph.'));
    }
  };
  function renderViews() {
    const tab = owner(),
      list = $('capturedViews');
    list.replaceChildren();
    for (const v of tab.comparisons) {
      const row = document.createElement('div'),
        remove = document.createElement('button');
      row.className = 'row';
      row.textContent =
        v.name + ' · ' + (v.holdout ? 'holdout' : 'fit') + ' · ' + v.camera.landmarks.length;
      remove.textContent = 'Remove';
      remove.onclick = () => {
        tab.comparisons.splice(tab.comparisons.indexOf(v), 1);
        renderViews();
      };
      row.append(remove);
      list.append(row);
    }
    $('exportMatch').disabled = !tab.comparisons.length;
    $('matchHint').textContent =
      'Save ' + tab.name + '.match.json beside the source. Captures include the aligned image.';
  }
  for (const key of ['rmsLimit', 'peakLimit', 'requireHeld'])
    $(key).oninput = () => {
      owner()[key] = key === 'requireHeld' ? $(key).checked : $(key).value;
    };
  $('captureReference').onclick = () => {
    try {
      const tab = owner(),
        photo = current(),
        name = $('referenceName').value.trim();
      const { view, center } = registration(
        tab.cam,
        tab.model,
        photo,
        ref.clientWidth,
        ref.clientHeight,
        $('exposure').valueAsNumber,
      );
      const entry = {
        name,
        holdout: $('holdout').checked,
        camera: view,
        photo_png: aligned(photo, view, center).split(',')[1],
      };
      // It is valid to capture the holdout before its training view.
      matchPlan([...tab.comparisons, { ...entry, holdout: false }], 0, 0, false);
      tab.comparisons.push(entry);
      $('referenceName').value = '';
      $('holdout').checked = false;
      renderViews();
    } catch (e) {
      $('matchHint').textContent = e.message;
    }
  };
  $('exportMatch').onclick = () => {
    try {
      const tab = owner();
      const plan = matchPlan(
        tab.comparisons,
        $('rmsLimit').valueAsNumber,
        $('peakLimit').valueAsNumber,
        $('requireHeld').checked,
      );
      const a = document.createElement('a');
      a.download = tab.name + '.match.json';
      a.href = URL.createObjectURL(
        new Blob([JSON.stringify(plan, null, 2)], { type: 'application/json' }),
      );
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
    } catch (e) {
      $('matchHint').textContent = e.message;
    }
  };
  function aligned(photo, view, center) {
    const copy = document.createElement('canvas');
    copy.width = copy.height = view.width;
    paintImage(copy.getContext('2d'), photo, ...center, view.width);
    return copy.toDataURL();
  }
  function download(asImage) {
    const tab = owner(),
      photo = current();
    if (!tab.model || !photo) return;
    try {
      const { view, center } = registration(
        tab.cam,
        tab.model,
        photo,
        ref.clientWidth,
        ref.clientHeight,
        $('exposure').valueAsNumber,
      );
      const a = document.createElement('a');
      a.download = tab.name + '-reference.' + (asImage ? 'png' : 'json');
      if (asImage) {
        a.href = aligned(photo, view, center);
      } else
        a.href =
          'data:application/json;charset=utf-8,' +
          encodeURIComponent(JSON.stringify(view, null, 2));
      a.click();
    } catch (e) {
      reportError(e);
    }
  }
  $('savePhoto').onclick = () => download(true);
  $('saveMarks').onclick = () => download(false);
  new ResizeObserver(draw).observe(ref);
  return { refresh, draw, orbit: () => mode('orbit') };
}

// Cycles uses a horizontal sensor gate. Keep the viewport aspect and pan
// separately so perspective views retain their off-axis projection.
export function cyclesView(cam, model, width, height, exposure) {
  if (![width, height].every(v => Number.isInteger(v) && v >= 64 && v <= 16384))
    throw Error('Use a viewport between 64 and 16384 pixels per side.');
  cam.projection(model, width / height);
  const span = Math.max(cam.width, cam.height * width / height) / cam.zoom;
  const distance = Math.hypot(...cam.eye.map((x, i) => x - cam.target[i]));
  const fov = (360 / Math.PI) * Math.atan(span / (2 * distance));
  if (cam.perspective && !(fov >= 1 && fov <= 170))
    throw Error('Use a horizontal field of view between 1 and 170 degrees.');
  return {
    position: [...cam.eye], target: [...cam.target], up: [...cam.axes()[1]],
    width, exposure, viewport: { height, pan: [...cam.pan] },
    projection: cam.perspective ? 'perspective' : 'orthographic',
    ...(cam.perspective ? { fov } : { span }),
  };
}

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

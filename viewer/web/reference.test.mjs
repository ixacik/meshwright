import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { gate, projectPhoto, registration } from './reference.mjs';
const code = await readFile(new URL('./gpu.js', import.meta.url));
const { Camera } = await import('data:text/javascript;base64,' + code.toString('base64'));
const model = { center: [0, 0, 0], span: 1 };
const photo = {
  x: 0.12,
  y: -0.04,
  scale: 1.75,
  angle: 17,
  marks: [{ point: [0, 0], name: 'a', anchor: 'a.center' }],
};
function near(a, b) {
  assert.ok(Math.abs(a - b) < 1e-6, a + ' vs ' + b);
}
test('photo to screen transform round-trips with drag, scale and roll', () => {
  const xy = [-0.29, 0.46];
  const p = projectPhoto(photo, xy);
  const q = projectPhoto(photo, p, true);
  near(xy[0], q[0]);
  near(xy[1], q[1]);
});
test('camera crop keeps photo and anchor pixels in the original square', () => {
  const c = Camera.fromView({
    position: [0, 0, 2],
    target: [0, 0, 0],
    width: 900,
    crop: [270, 90, 540, 270],
    fov: 36,
  });
  assert.deepEqual(gate(c, 1080, 540), { side: 1800, x: 360, y: 720 });
  const { view, center } = registration(c, model, photo, 1080, 540, 0);
  near(view.fov, 36);
  near(center[0], 450);
  near(center[1], 450);
  assert.deepEqual(view.landmarks, [{ name: 'a', anchor: 'a.center', pixel: [558, 414] }]);
  Camera.fromView(view);
});
test('panned and zoomed camera matches the exported square with both projections', () => {
  for (const perspective of [true, false]) {
    const cam = Object.assign(new Camera(), {
      target: model.center,
      width: 1.3,
      height: 0.6,
      pan: [0.3, -0.25],
      zoom: 1.7,
      perspective,
    });
    const { view, center } = registration(cam, model, photo, 1200, 600, 0);
    near(center[0], 420);
    near(center[1], 525);
    const original = cam.projection(model, 2);
    const copy = Camera.fromView(view).projection(model, 1);
    const xy = [0.1, 0.08, 0.07, 1];
    const project = (m, i) => xy.reduce((a, x, j) => a + x * m[4 * j + i], 0);
    for (const i of [0, 1]) {
      const expected = (project(original, i) / project(original, 3) - cam.pan[i]) / (i === 0 ? 1 : 2);
      near(project(copy, i) / project(copy, 3), expected);
    }
  }
});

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
test('named shots preserve the horizontal sensor gate in portrait and landscape', () => {
  for (const [width, height] of [[1200, 900], [800, 1400]]) {
    const camera = Camera.fromShot({
      position: [0, 0, 2], target: [0, 0, 0], up: null, lens: 90, sensor: 36,
      width, height, lights: [{offset: [-1, 1, 1]}],
    });
    near(camera.width, 0.8);
    near(camera.height, 0.8 * height / width);
    assert.deepEqual(camera.key, [-1, 1, 1]);
    assert.deepEqual(camera.frame.slice(3), [width, height]);
    const projection = camera.projection(model, width / height);
    near(projection[0] * 0.4, 1);
    near(projection[5] * 0.4 * height / width, 1);
  }
});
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

test('Cycles camera preserves off-centre framing and horizontal gate across aspect ratios', async () => {
  const {cyclesView} = await import('./reference.mjs');
  for (const [w,h] of [[1440,900],[750,1200]]) {
    for (const perspective of [true,false]) {
      const cam = Object.assign(new Camera(), {
        target:[0.3,-0.5,0.2], width:1.3, height:0.9, pan:[0.3,-0.25], zoom:1.7, perspective,
      });
      const shot = cyclesView(cam,model,w,h,0.5);
      const distance = Math.hypot(...shot.position.map((v,i)=>v-shot.target[i]));
      const gate = perspective ? 2 * distance * Math.tan(shot.fov * Math.PI / 360) : shot.span;
      near(gate,Math.max(1.3,0.9*w/h)/1.7);
      assert.deepEqual(shot.viewport,{height:h,pan:[0.3,-0.25]});
      assert.equal(shot.width,w);
      assert.equal(shot.exposure,0.5);
      assert.deepEqual(shot.up,cam.axes()[1]);
      cam.pan[0] = 0;
      assert.equal(shot.viewport.pan[0],0.3);
    }
  }
});

import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
// Load the browser module without requiring a package.json or a DOM.
const code = await readFile(new URL('./gpu.js', import.meta.url));
const { WheelZoom, Camera } = await import('data:text/javascript;base64,' + code.toString('base64'));

test('pixel streams and discrete ticks retain direction and total travel', () => {
  const wheel = new WheelZoom();
  const tick = wheel.ratio({ deltaMode: 0, deltaY: -100 }, 0);
  assert.ok(tick > 1.1 && tick < 1.11);
  const smooth = new WheelZoom();
  let total = 1;
  for (let i = 0; i < 200; i++) total *= smooth.ratio({ deltaMode: 0, deltaY: -0.5 }, i);
  assert.ok(Math.abs(total - tick) < 1e-12);
  for (const [mode, delta] of [
    [1, -3],
    [2, -1],
    [0, -1],
  ])
    assert.ok(new WheelZoom().ratio({ deltaMode: mode, deltaY: delta }, 0) > 1);
});

test('amplified bursts are bounded across event rates and stop without momentum', () => {
  for (const dt of [0, 1, 4, 8, 16]) {
    const wheel = new WheelZoom();
    let ratio = 1;
    for (let i = 0; i < 40; i++) ratio *= wheel.ratio({ deltaY: -1e8, deltaMode: 0 }, i * dt);
    assert.ok(Math.log(ratio) <= 0.160001 + 39 * dt * 0.00165);
    assert.equal(wheel.ratio({ deltaY: 0 }, 40 * dt), 1);
    assert.ok(wheel.ratio({ deltaY: 100 }, 40 * dt) < 1);
    assert.ok(wheel.ratio({ deltaY: -100 }, 40 * dt + 100) > 1.1);
  }
});

test('fine control and reversal work even on extreme deltas', () => {
  const event = { deltaY: 1e6, deltaMode: 0 };
  const ratio = (speed, reverse) => new WheelZoom().ratio(event, 0, speed, reverse);
  assert.ok(ratio(10) > 0.985 && ratio(10) < 1);
  assert.ok(Math.abs(ratio(100) * ratio(100, true) - 1) < 1e-12);
  assert.ok(ratio(200) < ratio(100));
});

test('orbit target stays fixed through zoom, reversal, and rotation in both projections', () => {
  const model = { center: [0.5, 0.4, 1.7], span: 2 };
  for (const perspective of [true, false])
    for (const pan of [
      [0, 0],
      [0.25, -0.3],
    ]) {
      const cam = Object.assign(new Camera(), {
        target: [0.8, 0.7, 1.6],
        pan: [...pan],
        width: 1,
        height: 0.6,
        perspective,
      });
      for (const ratio of [100, 0.00001, 1.15, 2, 1 / 2, 1 / 0.25]) {
        cam.magnify(ratio);
        cam.yaw += 0.7;
        const m = cam.projection(model, 1.6);
        const project = (i) => [...cam.target, 1].reduce((sum, x, j) => sum + m[i + 4 * j] * x, 0);
        for (let k = 0; k < 2; k++) assert.ok(Math.abs(project(k) / project(3) - pan[k]) < 1e-5);
        assert.ok(cam.zoom >= 0.25 && cam.zoom <= 8);
      }
    }
});

test('a saved fan close-up separates the grille from the blades inside an animated room', () => {
  const model = { center: [0, 0, 0], span: 14, animated: true };
  const cam = Camera.fromView({ position: [0, 0, 0.7], target: model.center });
  const m = cam.projection(model, 1);
  const depth = z => .5 + .5 * (m[10] * z + m[14]) / (m[11] * z + m[15]);
  assert.ok(depth(.68) > 0 && depth(-6) < 1);
  assert.ok((depth(0) - depth(.0001)) * 2 ** 24 > 4);
});

test('perspective inspection reserves depth precision for thin surface details', () => {
  const model = { center: [0, 0, 0], span: 1 };
  const cam = Object.assign(new Camera(), {
    target: model.center, yaw: 0, pitch: 0, width: 1, height: 1, perspective: true,
  });
  for (const zoom of [0.25, 1, 8]) {
    cam.zoom = zoom;
    const m = cam.projection(model, 1);
    const depth = z => .5 + .5 * (m[10] * z + m[14]) / (m[11] * z + m[15]);
    assert.ok(depth(.5) >= 0 && depth(-.5) <= 1);
    assert.ok((depth(0) - depth(.00002)) * 2 ** 24 > 4);
  }
});

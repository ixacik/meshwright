// Run after a release build. Measures compiler, resource hashing and packet
// assembly. The in-browser inspector measures the actual save-to-frame time.
import { mkdtemp, copyFile, readFile, writeFile, rm, symlink } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, compilerWorker, packet } from '../viewer/web/model.mjs';
const root = fileURLToPath(new URL('../', import.meta.url));
const dir = await mkdtemp(join(root, 'target', 'bench-live-'));
const file = join(dir, 'FrontQuarter.mesh');
const worker = compilerWorker(file);
try {
  const corner = join(root, 'examples', 'f40_corner');
  for (const name of ['wheel', 'optics', 'nose'])
    await copyFile(join(corner, name + '.mesh'), join(dir, name + '.mesh'));
  const original = await readFile(join(corner, 'FrontQuarter.mesh'), 'utf8');
  for (const name of ['materials', 'f40']) await symlink(join(root, 'examples', name), join(dir, name));
  const source = original.replaceAll('../materials/', './materials/');
  for (const name of ['optics', 'wheel']) {
    const path = join(dir, name + '.mesh');
    await writeFile(path, (await readFile(path, 'utf8')).replaceAll('../f40/', './f40/'));
  }
  let previous;
  const rows = [];
  for (let i = 0; i < 13; i++) {
    const current = i % 2 ? source.replace('lamp_tip = 0.705', 'lamp_tip = 0.741') : source;
    if (i % 2 && current === source) throw Error('Missing fixture control');
    await writeFile(file, current);
    const start = performance.now();
    const { model, error } = await build({ file }, previous, worker);
    if (error) throw Error(error);
    const bytes = packet(model, previous?.revision).byteLength;
    const ms = Math.round(performance.now() - start);
    rows.push({ ms, bytes, reused: model.info.reused });
    previous = model;
  }
  const [cold, ...warm] = rows;
  const sorted = warm.map((r) => r.ms).sort((a, b) => a - b);
  console.log(JSON.stringify({ cold, warm, median_ms: (sorted[5] + sorted[6]) / 2, p95_ms: sorted[11] }));
} finally {
  worker.close();
  await rm(dir, { recursive: true, force: true });
}

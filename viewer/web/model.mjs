import { difference } from './delta.mjs';
// The compiler emits tightly packed, non-interleaved Meshwright GLBs.
// Index their immutable resources once per edit so clients can keep GPU objects.
import { createHash, randomUUID } from 'node:crypto';
import { spawn } from 'node:child_process';
import { readFile, stat } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const compiler = fileURLToPath(new URL('../../target/release/meshwright', import.meta.url));

export function parseGlb(bytes) {
  if (
    bytes.length < 28 ||
    bytes.toString('latin1', 0, 4) !== 'glTF' ||
    bytes.readUInt32LE(4) !== 2 ||
    bytes.readUInt32LE(8) !== bytes.length ||
    bytes.toString('latin1', 16, 20) !== 'JSON'
  )
    throw Error('Invalid or incomplete GLB');
  const bin = 20 + bytes.readUInt32LE(12);
  if (
    bin + 8 > bytes.length ||
    bytes.readUInt32LE(bin) + bin + 8 !== bytes.length ||
    bytes.toString('latin1', bin + 4, bin + 8) !== 'BIN\0'
  )
    throw Error('Invalid or incomplete GLB');
  const doc = JSON.parse(bytes.toString('utf8', 20, bin));
  if (doc.asset?.generator !== 'Meshwright' || !doc.nodes?.length)
    throw Error('Expected a Meshwright export');
  return { doc, binary: bytes.subarray(bin + 8) };
}

// Older Meshwright GLBs without normal maps predate the tangent attribute.
// Supply a perpendicular unit vector to keep the WebGL vertex layout uniform.
function fallbackTangents(normals) {
  const values = Buffer.alloc((normals.length / 12) * 16);
  for (let i = 0, j = 0; i < normals.length; i += 12, j += 16) {
    const x = normals.readFloatLE(i);
    const y = normals.readFloatLE(i + 4);
    const z = normals.readFloatLE(i + 8);
    const [a, b, c] = Math.abs(x) > Math.abs(z) ? [-y, x, 0] : [0, -z, y];
    const length = Math.hypot(a, b, c);
    if (!length || !Number.isFinite(length)) throw Error('Invalid GLB normal');
    values.writeFloatLE(a / length, j);
    values.writeFloatLE(b / length, j + 4);
    values.writeFloatLE(c / length, j + 8);
    values.writeFloatLE(1, j + 12);
  }
  return values;
}

export function indexModel({ doc, binary }, previous, priorFrame) {
  const blocks = new Map();
  function view(i) {
    const { byteOffset: start, byteLength: size } = doc.bufferViews[i];
    if (
      !Number.isSafeInteger(start) ||
      start < 0 ||
      !Number.isSafeInteger(size) ||
      size <= 0 ||
      start + size > binary.length
    )
      throw Error('Invalid GLB buffer range');
    return binary.subarray(start, start + size);
  }
  function block(kind, arrays) {
    const hash = createHash('sha256').update(kind);
    for (const data of arrays) hash.update(String(data.length) + ':').update(data);
    const key = hash.digest('base64url');
    // A single unchanged triangle must not keep an old full-scene packet alive.
    blocks.set(key, previous?.blocks.get(key) || arrays.map((a) => Buffer.from(a)));
    return key;
  }
  const meshes = doc.meshes.map(({ primitives: [p] }) => {
    if (p.reuse != null && priorFrame) {
      const mesh = priorFrame.info.meshes[p.reuse];
      blocks.set(mesh.key, priorFrame.blocks.get(mesh.key));
      return { ...mesh, material: p.material };
    }
    const { POSITION, NORMAL, TEXCOORD_0, COLOR_0, TANGENT, TEXCOORD_1 } = p.attributes;
    const pos = doc.accessors[POSITION];
    const arrays = [POSITION, NORMAL, TEXCOORD_0, COLOR_0, TANGENT, p.indices].map((id, i) => {
      if (i === 4 && id == null && !doc.materials[p.material].normalTexture)
        return fallbackTangents(view(doc.accessors[NORMAL].bufferView));
      const a = doc.accessors[id];
      if (!a) throw Error('Missing Meshwright accessor');
      const data = view(a.bufferView);
      const n = [3, 3, 2, 3, 4, 1][i];
      if (
        a.componentType !== (i === 5 ? 5125 : 5126) ||
        data.length !== a.count * 4 * n ||
        (i !== 5 && pos.count !== a.count)
      )
        throw Error('Unsupported Meshwright accessor');
      return data;
    });
    if (TEXCOORD_1 != null) {
      const a = doc.accessors[TEXCOORD_1],
        uv = view(a.bufferView);
      if (a.componentType !== 5126 || a.count !== pos.count || uv.length !== pos.count * 8)
        throw Error('Unsupported lightmap UV');
      arrays.splice(5, 0, uv);
    }
    const roughField = p.attributes._MW_ROUGH != null;
    if (roughField) {
      const a = doc.accessors[p.attributes._MW_ROUGH], rough = view(a.bufferView);
      if (a.componentType !== 5126 || a.count !== pos.count || rough.length !== pos.count * 4)
        throw Error('Unsupported roughness field');
      arrays.splice(-1, 0, rough);
    }
    const guides = p.extras?.mw_strands == null ? null : view(p.extras.mw_strands);
    if (guides) {
      if (guides.length % 72) throw Error('Invalid strand preview');
      arrays.splice(-1, 0, guides);
    }
    return {
      key: block('geometry', arrays),
      lightUV: TEXCOORD_1 != null,
      roughField,
      strands: guides ? guides.length / 72 : 0,
      min: pos.min,
      max: pos.max,
      material: p.material,
      vertices: pos.count,
      count: doc.accessors[p.indices].count,
    };
  });
  const textures = (doc.textures || []).map(({ source }) => {
    const image = doc.images[source];
    if (image.reuse != null && priorFrame) {
      const key = priorFrame.info.textures[image.reuse];
      blocks.set(key, priorFrame.blocks.get(key));
      return key;
    }
    return block('png', [view(image.bufferView)]);
  });
  const { name, nodes: roots } = doc.scenes[0];
  // Older exports encode spin only in four quarter-turn keyframes.
  for (const clip of doc.animations || []) {
    const { target, sampler } = clip.channels[0];
    const { input, output } = clip.samplers[sampler];
    const node = doc.nodes[target.node];
    if (node.extras?.spinRpm || node.extras?.hinge || target.path !== 'rotation') continue;
    const frame = view(doc.accessors[output].bufferView);
    const [x, y, z, w] = node.rotation;
    const sign = Math.sign(
      w * frame.readFloatLE(20) -
        y * frame.readFloatLE(28) +
        x * frame.readFloatLE(24) -
        z * frame.readFloatLE(16),
    );
    node.extras = { ...node.extras, spinRpm: (sign * 60) / doc.accessors[input].max[0] };
  }
  const info = { name, roots, nodes: doc.nodes, meshes, textures, materials: doc.materials };
  if (doc.extras?.mw_shots) info.shots = doc.extras.mw_shots;
  const patches = new Map();
  if (previous) for (const [i, mesh] of meshes.entries()) {
    if (previous.blocks.has(mesh.key) || patches.has(mesh.key)) continue;
    const key = previous.info.meshes[i]?.key;
    const data = difference(previous.blocks.get(key), blocks.get(mesh.key));
    if (data) patches.set(mesh.key, { key, data });
  }
  return {
    patches,
    info,
    blocks,
    revision: randomUUID(),
    base: previous?.revision,
    prior: new Set(previous?.blocks.keys()),
  };
}

// One request per frame. A stale base (e.g. after skipping several edits)
// automatically gets a complete snapshot. Only the latest GLB stays resident.
export function packet(model, base) {
  const parts = [],
    offsets = {}, deltas = {};
  let offset = 0;
  for (const [key, arrays] of model.blocks) {
    if (base && base === model.base && model.prior.has(key)) continue;
    const size = arrays.reduce((n, a) => n + a.length, 0);
    const patch = base && base === model.base && model.patches?.get(key);
    if (patch) {
      deltas[key] = [patch.key, size];
      offsets[key] = [offset, patch.data.length];
      parts.push(patch.data);
      offset += patch.data.length;
      continue;
    }
    offsets[key] = [offset, size];
    parts.push(...arrays);
    const padding = (4 - (size % 4)) % 4;
    if (padding) parts.push(Buffer.alloc(padding));
    offset += size + padding;
  }
  const json = Buffer.from(JSON.stringify({ ...model.info, offsets, deltas }));
  const header = Buffer.alloc(4 + Math.ceil(json.length / 4) * 4, 32);
  header.writeUInt32LE(header.length - 4);
  json.copy(header, 4);
  return Buffer.concat([header, ...parts], header.length + offset);
}

// One persistent compiler per watched source + LOD. A single pipe request is
// outstanding at a time, so no response can overtake a later save.
export function compilerWorker(file) {
  let process, pending;
  function launch() {
    const child = spawn(compiler, ['live-worker', file], { stdio: ['pipe', 'pipe', 'pipe'] });
    process = child;
    let header = Buffer.alloc(0),
      log = '',
      report,
      bytes,
      offset;
    function fail(reason) {
      if (child !== process) return;
      process = null;
      child.kill();
      pending?.reject(Error(log.trim().slice(-800) || reason.message || 'Compiler stopped'));
      pending = null;
    }
    child.on('error', fail).on('close', () => fail(Error('Compiler stopped unexpectedly')));
    child.stdin.on('error', fail);
    child.stderr.setEncoding('utf8').on('data', (s) => (log = (log + s).slice(-2000)));
    child.stdout.on('data', (data) => {
      if (child !== process) return;
      try {
        if (!report) {
          const newline = data.indexOf(10);
          if (newline < 0) {
            header = Buffer.concat([header, data]);
            return;
          }
          report = JSON.parse(Buffer.concat([header, data.subarray(0, newline)]));
          header = Buffer.alloc(0);
          data = data.subarray(newline + 1);
          bytes = Buffer.allocUnsafe(report.bytes);
          offset = 0;
        }
        if (offset + data.length > bytes.length) throw Error('Invalid compiler response');
        offset += data.copy(bytes, offset);
        if (offset === bytes.length) {
          pending.resolve({ bytes, report });
          pending = bytes = report = null;
        }
      } catch (e) {
        fail(e);
      }
    });
  }
  return {
    run(lod) {
      if (pending) throw Error('Compiler busy');
      if (!process) launch();
      return new Promise((resolve, reject) => {
        pending = { resolve, reject };
        process.stdin.write(lod + '\n');
      });
    },
    close() {
      process?.kill();
    },
  };
}

export async function build({ file, lod = 0 }, previous, worker) {
  let dependencies = [file],
    report = {};
  try {
    let bytes;
    if (/\.glb$/i.test(file)) bytes = await readFile(file);
    else {
      const job = worker || compilerWorker(file);
      try {
        ({ bytes, report } = await job.run(lod));
      } finally {
        if (!worker) job.close();
      }
      dependencies = [...new Set([file, ...report.dependencies])];
      if (report.error) throw Error(report.error);
    }
    const model = indexModel(parseGlb(bytes), previous, worker?.priorFrame);
    if (worker) worker.priorFrame = model;
    Object.assign(model.info, {
      lod,
      warnings: report.warnings,
      seams: report.seams,
      sculpts: report.sculpts,
      reused: report.reused,
      bakes: report.bakes,
    });
    return { dependencies, model };
  } catch (e) {
    return { dependencies, error: e.message };
  }
}
async function stamps(files) {
  return Promise.all(
    files.map(async (file) => {
      try {
        const { mtimeMs, ctimeMs, ino, size } = await stat(file);
        return [mtimeMs, ctimeMs, ino, size];
      } catch {
        return null;
      }
    }),
  );
}

// Only active tabs watch files. Stat survives atomic editor renames, missing
// files, and new directories. Serialize compiles and coalesce rapid edits.
export function watch(tab, notify) {
  const source = /\.(mesh|json)$/i.test(tab.file);
  let worker = source ? compilerWorker(tab.file) : null;
  let files = [tab.file],
    last = '',
    stopped = false,
    timer,
    model;
  async function check() {
    const before = await stamps(files);
    if (stopped) return;
    if (JSON.stringify(before) !== last) {
      if (!before[0]) {
        last = JSON.stringify(before);
        notify({ state: 'waiting' }, model);
      } else {
        notify({ state: 'building' }, model);
        const start = Date.now();
        if (
          source &&
          last &&
          files.includes(compiler) &&
          JSON.stringify(before[files.indexOf(compiler)]) !==
            JSON.stringify(JSON.parse(last)[files.indexOf(compiler)])
        ) {
          worker.close();
          worker = compilerWorker(tab.file);
        }
        const result = await build(tab, model, worker);
        if (source)
          result.dependencies.push(compiler, ...['.review.json', '.match.json'].map(ext => tab.file.replace(/\.(mesh|json)$/i, ext)));
        if (stopped) return;
        const next = result.error
          ? [...new Set([...files, ...result.dependencies])]
          : result.dependencies;
        const after = await stamps(next);
        if (stopped) return;
        const changed = next.some((file, i) => {
          const j = files.indexOf(file);
          return j < 0 ? after[i]?.[1] >= start : JSON.stringify(before[j]) !== JSON.stringify(after[i]);
        });
        files = next;
        last = changed ? '' : JSON.stringify(after);
        if (!changed) {
          model = result.model || model;
          if (result.model) {
            // Close the watcher's polling gap before and after read-only trials.
            const built = JSON.stringify(after);
            model.current = async () => JSON.stringify(await stamps(next)) === built;
          }
          notify(
            {
              state: result.error ? 'error' : 'live',
              error: result.error,
              ms: Date.now() - start,
              saved: Math.max(...after.filter(Boolean).map((s) => s[1])),
            },
            model,
          );
        }
      }
    }
    if (!stopped) timer = setTimeout(check, last ? 45 : 10);
  }
  check();
  return () => {
    stopped = true;
    clearTimeout(timer);
    worker?.close();
  };
}

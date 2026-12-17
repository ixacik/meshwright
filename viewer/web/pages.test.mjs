import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { indexModel, packet } from './model.mjs';

const code = await readFile(new URL('./gpu.js', import.meta.url));
const { geometry, restoreGeometry } = await import('data:text/javascript;base64,' + code.toString('base64'));

// Exercise the real network encoder and client update path against byte buffers.
function gpu() {
  const bound = {};
  return {
    ARRAY_BUFFER: 1, ELEMENT_ARRAY_BUFFER: 2, COPY_READ_BUFFER: 3,
    createVertexArray() {}, bindVertexArray() {}, enableVertexAttribArray() {}, vertexAttribPointer() {},
    createBuffer() { return {}; },
    bindBuffer(t, b) { bound[t] = b; },
    bufferData(t, bytes) { bound[t].data = new Uint8Array(bytes); },
    copyBufferSubData(from, to, start, dst, size) {
      bound[to].data.set(bound[from].data.subarray(start, start + size), dst);
    },
    bufferSubData(t, p, bytes) { bound[t].data.set(bytes, p); },
  };
}

function fixture(previous, vertices = 12000, light = false, change = () => {}, appearance = false) {
  const widths = [3, 3, 2, 3, 4, 1, ...(light ? [2] : []), ...(appearance ? [1, 18] : [])];
  let size = 0;
  const bufferViews = widths.map(w => {
    const byteOffset = size, byteLength = vertices * 4 * w;
    size += byteLength;
    return { byteOffset, byteLength };
  });
  const doc = {
    scenes: [{ nodes: [0] }], nodes: [{ name: 'surface', mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0, NORMAL: 1, TEXCOORD_0: 2,
      COLOR_0: 3, TANGENT: 4, TEXCOORD_1: light ? 6 : undefined }, indices: 5 }] }],
    bufferViews,
    accessors: widths.map((_, i) => ({ bufferView: i, count: vertices, componentType: i === 5 ? 5125 : 5126 })),
  };
  const binary = Buffer.alloc(size);
  if (appearance) {
    const primitive = doc.meshes[0].primitives[0];
    primitive.attributes._MW_ROUGH = widths.length - 2;
    primitive.extras = {mw_strands: widths.length - 1};
    doc.extras = {mw_shots: {front: {lens: 60}}};
  }
  change(binary, bufferViews);
  return indexModel({ doc, binary }, previous);
}
test('strand and roughness edits preserve the complete vertex and index layout', () => {
  for (const light of [false, true]) {
    const base = fixture(null, 1200, light, undefined, true);
    const edited = fixture(base, 1200, light, (b, views) => {
      b.writeFloatLE(0.65, views.at(-2).byteOffset + 432);
      b.writeFloatLE(0.004, views.at(-1).byteOffset + 4000);
      b.writeUInt32LE(36, views[5].byteOffset);
    }, true);
    assert.equal(edited.info.shots.front.lens, 60);
    assert.equal(edited.info.meshes[0].strands, 1200);
    assert.equal(edited.info.meshes[0].roughField, true);
    const delta = packet(edited, base.revision);
    const full = packet(edited);
    assert.ok(delta.length < full.length * 0.04);
    const page = decode(delta, decode(packet(base)));
    assert.deepEqual(page.attributes, decode(full).attributes);
    assert.equal(page.indices[0], 36);
    assert.equal(page.split, 1200 * (light ? 144 : 136));
  }
});

function decode(bytes, prior) {
  const n = bytes.readUInt32LE(0);
  const info = JSON.parse(bytes.toString('utf8', 4, 4 + n));
  const mesh = info.meshes[0], patch = info.deltas?.[mesh.key];
  const [offset, size] = info.offsets[mesh.key];
  const raw = bytes.subarray(4 + n + offset, 4 + n + offset + size), copies = [];
  const block = patch ? restoreGeometry(prior?.source, raw, patch[1], copies) : raw;
  return geometry(gpu(), mesh, block, prior, copies);
}

for (const light of [false, true]) {
  test('sparse page uploads match full geometry and preserve the old frame, lightmap ' + light, () => {
    const base = fixture(null, 12000, light);
    const changed = fixture(base, 12000, light, (b, views) => {
      b.writeFloatLE(0.73, 4092);
      b.writeFloatLE(-0.2, 4096);
      for (const { byteOffset, byteLength } of views) b.writeUInt32LE(42, byteOffset + byteLength - 4);
    });
    const first = decode(packet(base));
    const full = packet(changed);
    const delta = packet(changed, base.revision);
    assert.ok(delta.length < full.length * 0.04);
    assert.throws(() => decode(delta), /delta base/);
    const a = decode(delta, first), b = decode(full);
    for (const key of ['attributes', 'elements', 'points', 'indices']) {
      assert.deepEqual(a[key], b[key]);
      assert.deepEqual(first[key], decode(packet(base))[key]);
    }
    assert.ok(a.uploaded < b.uploaded * 0.04);
    assert.deepEqual(decode(packet(changed, 'stale', true)).attributes, b.attributes);
    if (!light) console.log('Sparse geometry bytes', delta.length, 'full', full.length, 'GPU uploaded', a.uploaded, 'of', b.uploaded);
  });
}

test('resizing and dense edits reconstruct the right buffers', () => {
  const base = fixture();
  for (const model of [fixture(base, 13000), fixture(base, 12000, false, b => b.fill(1))]) {
    const update = packet(model, base.revision);
    const recovered = decode(update, decode(packet(base)));
    const full = decode(packet(model));
    assert.deepEqual(recovered.attributes, full.attributes);
    assert.deepEqual(recovered.elements, full.elements);
  }
});

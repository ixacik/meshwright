import { readFile } from 'node:fs/promises';
import { indexModel, parseGlb } from '../viewer/web/model.mjs';

const files = process.argv.slice(2);
if (!files.length) throw Error('Expected at least one Meshwright GLB');
for (const file of files) {
  const { info } = indexModel(parseGlb(await readFile(file)));
  console.log(file, info.name, info.meshes.length, 'meshes', info.textures.length, 'textures');
}

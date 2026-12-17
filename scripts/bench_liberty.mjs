// End-to-end editing costs, portable source and repeatable before/after crops.
// Run after cargo build --release --locked. Token counts use optional tiktoken.
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const input = join(root, 'examples');
const source = readFileSync(join(input, 'liberty-compact.mesh'), 'utf8');
let encoder;
try { encoder = createRequire(import.meta.url)('tiktoken').get_encoding('o200k_base'); }
catch (error) { if (error.code !== 'MODULE_NOT_FOUND') throw error; }
const size = text => ({ bytes:Buffer.byteLength(text), tokens:encoder?.encode(text).length });
const cost = file => size(readFileSync(join(input, file), 'utf8'));
const trials = [
  ['eyelid', 'portrait', [['eyelid_depth = 6cm', 'eyelid_depth = 9cm']]],
  ['lift', 'grip_1', [['torch_lift = 0cm', 'torch_lift = 20cm']]],
  ['pleats', 'himation', [['fold_count = 10','fold_count = 13'],['fold_depth = 25cm','fold_depth = 32cm']]],
  ['rain', 'throat', [['rain = 0.22', 'rain = 0.83']]],
  ['masonry', 'sidewall_0_quoin_1', [['stone_spread = 0.14','stone_spread = 0.28']]],
];
const folder = mkdtempSync(join(root, 'target', 'bench-liberty-'));
const file = join(folder, 'trial.mesh');
symlinkSync(join(input,'liberty'),join(folder,'liberty'),'dir');
const worker = spawn(join(root, 'target/release/meshwright'), ['agent', file],
  {cwd:folder, stdio:['pipe','pipe','inherit']});
const reader = createInterface({input:worker.stdout})[Symbol.asyncIterator]();
let revision = 0;
async function query(op) {
  worker.stdin.write(JSON.stringify({...op, revision})+'\n');
  const {value, done} = await reader.next();
  if (done) throw Error('Agent stopped during '+JSON.stringify(op));
  const result = JSON.parse(value);
  if (!result.ok) throw Error(value);
  revision = result.revision;
  return result;
}
async function reload(text) {
  writeFileSync(file,text);
  return query({op:'reload',compact:true});
}
const hash = path => createHash('sha256').update(readFileSync(path)).digest('hex');
try {
  const baseline = await reload(source);
  const neckline = await query({op:'feedback',part:'neckline',min_visible:0.55});
  console.log(JSON.stringify({folder, source:size(source),expanded:cost('statue-of-liberty.mesh'),
    generator:cost('liberty/author.py'),baseline,neckline:neckline.closeups[0]}));
  for (const [name,part,edits] of trials) {
    const original = join(name,'original');
    const changed = join(name,'changed');
    const probe = {op:'feedback',part,angle:name==='rain'?[24,-12]:[0,0]};
    await query({...probe,out:original});
    let text=source;
    for(const [before,after] of edits) {
      if(text.split(before).length!==2) throw Error('Expected one control '+before);
      text=text.replace(before,after);
    }
    const edit = await reload(text);
    const feedback = await query({...probe,out:changed});
    const diff = key => hash(join(folder,original,'crop-1',key))!==hash(join(folder,changed,'crop-1',key));
    const result = {name, edit:size(edits.map(e=>e[1]).join('\n')),reply:size(JSON.stringify(feedback)),
      reload_ms:edit.elapsed_ms,feedback_ms:feedback.elapsed_ms,changed:feedback.changed,
      reused:edit.reused,assembly_changed:diff('assembly.png'),isolated_changed:diff('isolated.png'),
      warnings:feedback.warnings};
    console.log(JSON.stringify(result));
    if (!feedback.changed || (name==='eyelid' && feedback.changed!==1) || !result.isolated_changed)
      throw Error('Inspect '+name+' in '+folder);
    await reload(source);
  }
} finally {
  worker.stdin.end();
  encoder?.free();
  rmSync(file,{force:true});
  rmSync(join(folder,'liberty'),{force:true});
}

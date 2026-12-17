// Cost accounting follows the compiler's dependencies. A bundle is accepted
// only after comparing the compiled scene with the original entry point.
import { readFileSync, writeFileSync, realpathSync, statSync, rmSync, existsSync } from 'node:fs';
import { dirname, relative, resolve, extname } from 'node:path';
import { createRequire } from 'node:module';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { parseGlb } from '../viewer/web/model.mjs';
const binary = fileURLToPath(new URL('../target/release/meshwright',import.meta.url));
const require = createRequire(import.meta.url);
function compile(path) {
  const cmd=spawnSync(binary,['live-glb',path],{maxBuffer:1024**3});
  if(cmd.error)throw cmd.error;
  if(cmd.status)throw Error(cmd.stderr.toString().slice(-1500));
  const dependencies = [...new Set(JSON.parse(cmd.stderr).dependencies.map(p=>realpathSync(p)))];
  return {dependencies, bytes:cmd.stdout};
}

export function count(source) {
  let tokens;
  for(const name of ['tiktoken','../target/realism-metrics/node_modules/tiktoken']) {
    try { tokens = require(name).get_encoding('o200k_base'); break; } catch {}
  }
  const { dependencies, bytes }=compile(source);
  const files=[], resources=[];
  let total=0;
  for(const path of dependencies) {
    const row={path:relative(process.cwd(),path),bytes:statSync(path).size};
    if(path===source || extname(path)==='.mesh') {
      if(tokens) {row.tokens=tokens.encode(readFileSync(path,'utf8'),[],[]).length; total+=row.tokens;}
      files.push(row);
    } else resources.push(row);
  }
  tokens?.free();
  const sum=rows=>rows.reduce((n,r)=>n+r.bytes,0);
  const {doc}=parseGlb(bytes);
  const entry=files.find(f=>f.path===relative(process.cwd(),source));
  return {source:entry?.path,encoding:tokens?'o200k_base':null,
    ...(tokens ? {entry_tokens:entry.tokens,included_tokens:total-entry.tokens,total_tokens:total}
       : {hint:'Install tiktoken with npm install --prefix target/realism-metrics tiktoken@1.0.22 to add exact counts.'}),
    authored_bytes:sum(files),files,resource_bytes:sum(resources),resources,
    live_glb_bytes:bytes.length,parts:doc.nodes.filter(n=>n.mesh!=null).length,shots:Object.keys(doc.extras?.mw_shots || {})};
}

function bundle(source,out) {
  if(extname(out)!=='.mesh'||extname(source)!=='.mesh')throw Error('Use .mesh for both paths');
  const before=compile(source);
  const seen=new Set(), allowed=new Set(before.dependencies);
  function expand(path,prefix) {
    if(!allowed.has(path)||seen.has(path))throw Error('Unexpected or duplicate include '+path);
    seen.add(path);
    const dir=dirname(path);
    return readFileSync(path,'utf8').split(/\r?\n/).map(line=>{
      const match=/^( *)include\s+("(?:[^"\\]|\\.)*")\s*(?:#.*)?$/.exec(line);
      if(match){
        const child=realpathSync(resolve(dir,JSON.parse(match[2])));
        const indent=prefix+match[1];
        return indent+'# module '+JSON.stringify(relative(dirname(source),child))+'\n'+expand(child,indent);
      }
      if(/^\s*include\b/.test(line))throw Error('Bundle needs literal one-line include paths');
      return prefix+line.replace(/"(?:[^"\\]|\\.)*"|#.*/g,lit=>{
        if(lit.startsWith('#'))return lit;
        const text=JSON.parse(lit);
        if(!/\.[a-zA-Z0-9]+$/.test(text))return lit;
        const resource=resolve(dir,text);
        return existsSync(resource)&&allowed.has(realpathSync(resource))
          ? JSON.stringify(relative(dirname(out),resource)):lit;
      }).trimEnd();
    }).join('\n').trimEnd();
  }
  const data=expand(source,'')+'\n';
  if(before.dependencies.some(p=>extname(p)==='.mesh'&&!seen.has(p))) throw Error('Could not inline every source module');
  writeFileSync(out,data,{flag:'wx'});
  try {
    const after=compile(out);
    const a=parseGlb(before.bytes),b=parseGlb(after.bytes);
    // Source paths and line numbers necessarily change when modules are inlined.
    for(const doc of [a.doc,b.doc])for(const n of doc.nodes)if(n.extras)delete n.extras.source;
    if(!a.binary.equals(b.binary)||JSON.stringify(a.doc.extras)!==JSON.stringify(b.doc.extras)
      ||JSON.stringify(a.doc.nodes)!==JSON.stringify(b.doc.nodes)||JSON.stringify(a.doc.materials)!==JSON.stringify(b.doc.materials))
      throw Error('Bundled scene differs. Check relative resources or computed paths');
    return {ok:true,path:out,modules:seen.size,bytes:Buffer.byteLength(data),resources:after.dependencies.filter(f=>f!==realpathSync(out))};
  } catch(e) {rmSync(out);throw e;}
}
if(process.argv[1]===fileURLToPath(import.meta.url)) {
  try {
    const [cmd,file,out,...rest]=process.argv.slice(2);
    if(!file || (cmd==='bundle')!==Boolean(out)||rest.length)
      throw Error('Usage: ./mw cost FILE or ./mw bundle ENTRY.mesh NEW.mesh');
    const src=realpathSync(file);
    console.log(JSON.stringify(cmd==='bundle'?bundle(src,resolve(out)):count(src)));
  } catch(e) { console.error(e.message);process.exitCode=1; }
}

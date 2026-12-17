// Run from any directory after cargo build --release --locked.
// Mutate a temporary copy. Leave the live asset and its review baseline alone.
import {spawnSync} from 'node:child_process';
import {cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';

const root=fileURLToPath(new URL('../',import.meta.url));
const binary=join(root,'target/release/meshwright');
const output=join(root,'target/stratocaster-benchmark');
mkdirSync(output,{recursive:true});
const work=mkdtempSync(join(output,'run-'));
const model='stratocaster.mesh';
const folder='stratocaster';
const read=p=>readFileSync(p,'utf8');
let encoder;
for(const name of ['tiktoken','../target/realism-metrics/node_modules/tiktoken']){
    try {encoder=createRequire(import.meta.url)(name).get_encoding('o200k_base');break;}
    catch(e){if(e.code!=='MODULE_NOT_FOUND')throw e;}
}
function measure(s){return {bytes:Buffer.byteLength(s),tokens:encoder?.encode(s).length??null};}
function run(...args){
    const r=spawnSync(binary,args,{cwd:work,encoding:'utf8'});
    if (r.error) throw r.error;
    const value=JSON.parse(r.stdout);
    if(value.error || (r.status!==0 && !(args[0]==='check' && value.ok===false && value.instances))) throw Error(r.stdout+r.stderr);
    return {value,output:r.stdout};
}
const cases=[
    ['control','heel',model,'heel_half = 27.85mm','heel_half = 27.85mm',null],
    ['wider','heel',model,'heel_half = 27.85mm','heel_half = 28.35mm',null],
    ['abrupt','side','stratocaster/neck.mesh','flow(u,1210,1340)','flow(u,1302,1340)','W317'],
    ['tilted','horn','stratocaster/body.mesh','attach(alder.side(114.4deg,.5))','attach(alder.side(114.4deg,.5)).rotate(z=14deg)','fit'],
    ['clipped','saddles','stratocaster/tremolo.mesh','offset=[-3.28mm,1.56mm]','offset=[0mm,1.56mm]','W314']
];
const rows=[];
function render(view,name){
    const path=join(output,name+'.png');
    run('render',model,path,'--view',join(folder,'views',view+'.json'));
    const bytes=readFileSync(path);
    return {bytes:bytes.length,pixels:bytes.readUInt32BE(16)*bytes.readUInt32BE(20)};
}
try{
    for(const file of [model,folder,'materials','stratocaster.review.json']){
        cpSync(join(root,'examples',file),join(work,file),{recursive:true});
    }
    const originals=new Map(cases.map(([,,path])=>[path,read(join(work,path))]));
    for(const view of new Set(cases.map(c=>c[1])))render(view,view+'-before');
    for(const [name,view,path,before,after,expected] of cases){
        const src=originals.get(path);
        if(src.split(before).length!==2)throw Error('Ambiguous edit in '+path);
        writeFileSync(join(work,path),src.replace(before,after));
        const start=performance.now();
        const {value:v,output:raw}=run('check',model,'--agent','--brief','--strict');
        const elapsed=Math.round(performance.now()-start);
        const summary=run('check',model,'--summary','--strict');
        if(summary.value.ok!==v.ok || summary.value.audit.failed_fits!==v.failed_fits)throw Error('Check disagreement on '+name);
        const alerts=Object.keys(v.issues??{});
        if(v.failed_fits)alerts.unshift('fit');
        const found=alerts.join(', ')||null;
        const missed=!!expected&&!alerts.includes(expected);
        const extra=alerts.filter(alert=>alert!==expected);
        if(v.ok!==!v.failed_fits)throw Error('Unexpected strict result on '+name);
        let builds=2;
        if(!expected){
            const build=run('build',model,join(work,'verify'),'--strict','--summary');
            builds++;
            if(!build.value.ok)throw Error('Expected a clean review on '+name+' '+build.output);
        }
        const image=render(view,name);
        rows.push({name,view,expected,found,missed,extra,pass:!missed&&!extra.length,check_ms:elapsed,builds,author:measure(name==='control'?'':after),tool:measure(raw),summary:measure(summary.output),image});
        writeFileSync(join(work,path),src);
    }
    const data={encoding:encoder?'o200k_base':null,missed:rows.filter(r=>r.missed).length,
        falseAlarms:rows.reduce((n,r)=>n+r.extra.length,0),rows};
    writeFileSync(join(output,'results.json'),JSON.stringify(data,null,2));
    const links=[...read(join(work,folder,'README.md')).matchAll(/\[([^\]]+)\]\((https:\/\/www.fmicassets.com\/[^)]+\.jpg)\)/g)];
    const gallery=rows.map(r=>`<section><h2>${r.name} · ${r.found??'clean'}</h2><img alt="Before" src="${r.view}-before.png"> <img alt="Edit" src="${r.name}.png"></section>`).join('');
    writeFileSync(join(output,'index.html'),`<!doctype html><meta charset="utf-8"><title>Stratocaster review</title>
<style>body{background:#16191c;color:#eee;font:16px system-ui;max-width:1120px;margin:32px auto}a{color:#ffd584}img{width:49%;max-height:560px;object-fit:contain}</style>
<h1>Stratocaster · original and edit</h1>Fender references · ${links.map(([,label,url])=>`<a href="${url}">${label}</a>`).join(' · ')}${gallery}`);
    console.log(JSON.stringify(data));
    if(data.missed||data.falseAlarms)process.exitCode=1;
} finally {
    encoder?.free();
    rmSync(work,{recursive:true,force:true});
}

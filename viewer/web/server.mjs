import http from 'node:http';
import { spawn, execFile } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { mkdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { basename, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { packet, watch } from './model.mjs';

const port = Number(process.env.MW_PORT || 43127);
const host = '127.0.0.1';
const origin = 'http://' + host + ':' + port;
const dir = fileURLToPath(new URL('../../target/live/', import.meta.url));
const heartbeat = join(dir, port + '.running');
const id = () => randomBytes(16).toString('hex');
const assets = new Map([
  ['index.html', 'text/html'],
  ['viewer.js', 'text/javascript'],
  ['gpu.js', 'text/javascript'],
  ['reference.mjs', 'text/javascript'],
  ['form.mjs', 'text/javascript'],
  ['trial.mjs', 'text/javascript'],
  ['inspection.mjs', 'text/javascript'],
  ['studio_small_03.hdr', 'image/vnd.radiance'],
  ['peppermint_powerplant.hdr', 'image/vnd.radiance'],
  ['trace.html', 'text/html'],
  ['trace.js', 'text/javascript'],
]);

async function register(inputs) {
  const tabs = [];
  for (const input of inputs) {
    if (input.startsWith('-')) throw Error('Expected model paths');
    let file = resolve(input);
    if ((await stat(file).catch(() => null))?.isDirectory()) file = join(file, 'model.glb');
    if (!/\.(mesh|json|glb)$/i.test(file))
      throw Error('Expected .mesh, .json, .glb or a build directory');
    const stem = basename(file, extname(file));
    let name = stem === 'model' ? basename(resolve(file, '..')) : stem;
    if (stem === 'model' && ['before', 'after', 'edited'].includes(name))
      name = basename(resolve(file, '../..')) + ' ' + name;
    tabs.push({ file, name });
  }
  const key = id();
  await writeFile(join(dir, key + '.json'), JSON.stringify(tabs), { mode: 0o600, flag: 'wx' });
  return { viewer: origin + '/' + key + '/', tabs: tabs.map((t) => t.name) };
}

const streams = new Map();
// A sixth open HTTP/1 event stream can prevent even the viewer HTML from
// loading. Rotate the oldest listener and replay its revision on reconnect.
const listeners = new Set();
function expireIdle(key, stream) {
  if (!stream.clients.size && !stream.inFlight)
    stream.expire = setTimeout(() => {
      stream.stop();
      streams.delete(key);
    }, 5000);
}

function subscribe(key, tab, res) {
  let stream = streams.get(key);
  if (!stream) {
    stream = { clients: new Set(), inFlight: 0 };
    streams.set(key, stream);
    stream.stop = watch(tab, (status, model) => {
      stream.model = model;
      stream.state = status.state;
      stream.message = 'data: ' + JSON.stringify({ ...status, revision: model?.revision }) + '\n\n';
      for (const client of stream.clients) client.write(stream.message);
    });
  }
  clearTimeout(stream.expire);
  res.writeHead(200, { 'Content-Type': 'text/event-stream', Connection: 'keep-alive' });
  res.write('retry: 1000\n\n');
  stream.clients.add(res);
  listeners.add(res);
  if (stream.message) res.write(stream.message);
  res.on('close', () => {
    listeners.delete(res);
    stream.clients.delete(res);
    expireIdle(key, stream);
  });
  if (listeners.size >= 6) {
    const oldest = listeners.values().next().value;
    listeners.delete(oldest);
    oldest.end('event: yield\ndata: {}\n\n');
  }
}

// A browser may yield its event connection while waiting for a long probe.
// Retain the worker and revision until the response and a short rejoin window.
async function withRevision(key, work) {
  const stream = streams.get(key);
  clearTimeout(stream.expire);
  stream.inFlight++;
  try {
    return await work(stream);
  } finally {
    stream.inFlight--;
    expireIdle(key, stream);
  }
}

let lastUse = Date.now();
export async function serve(req, res) {
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('X-Content-Type-Options', 'nosniff');
  res.setHeader('Referrer-Policy', 'no-referrer');
  res.setHeader('Cross-Origin-Resource-Policy', 'same-origin');
  res.setHeader(
    'Content-Security-Policy',
    "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
  );
  function fail(status, reason) {
    res.writeHead(status);
    res.end(reason);
  }
  if (
    !['GET','POST'].includes(req.method) ||
    req.headers.host !== host + ':' + port ||
    (req.headers.origin && req.headers.origin !== origin)
  )
    return fail(403, 'Forbidden');
  const match =
    /^\/([a-f0-9]{32})\/(|tabs|viewer\.js|gpu\.js|reference\.mjs|form\.mjs|trial\.mjs|trial|inspection\.mjs|studio_small_03\.hdr|peppermint_powerplant\.hdr|trace\.(?:html|js)|events|data|review)(\?.*)?$/.exec(
      req.url,
    );
  if (!match) return fail(404, 'Open the full Meshwright review URL.');
  const [, key, route, query] = match;
  if (route === 'trial') {
    if (req.method !== 'POST' || req.headers.origin !== origin ||
        req.headers['content-type']?.split(';')[0] !== 'application/json')
      return fail(403, 'Use same-origin JSON');
  } else if (req.method !== 'GET') return fail(403,'Forbidden');
  const tabs = await readFile(join(dir, key + '.json'), 'utf8')
    .then(JSON.parse)
    .catch(() => null);
  if (!tabs) return fail(404, 'Review unavailable. Run ./mw preview again.');
  lastUse = Date.now();
  const asset = route || 'index.html';
  if (assets.has(asset)) {
    const hdr = asset.endsWith('.hdr');
    const location = hdr ? 'light/' + asset : asset.startsWith('trace.') ? '../../scripts/' + asset : asset;
    const content = await readFile(new URL(location, import.meta.url));
    res.writeHead(200, { 'Content-Type': assets.get(asset) + (hdr ? '' : '; charset=utf-8') });
    return res.end(content);
  }
  if (route === 'tabs') {
    res.setHeader('X-Meshwright-Inspection', '1');
    res.setHeader('X-Meshwright-Form', '1');
    res.setHeader('X-Meshwright-Trial', '1');
    res.setHeader(
      'X-Meshwright-Source',
      tabs.map((t) => (/\.(mesh|json)$/i.test(t.file) ? 1 : 0)).join(','),
    );
    res.writeHead(200, { 'Content-Type': 'application/json' });
    return res.end(JSON.stringify(tabs.map((t) => t.name)));
  }
  const params = new URLSearchParams(query);
  const index = Number(params.get('tab'));
  if (!Number.isInteger(index) || !tabs[index]) return fail(404, 'Unknown tab');
  const lod = Number(params.get('lod'));
  if (![0, 1, 2].includes(lod)) return fail(400, 'Unknown LOD');
  const channel = key + '/' + index + '/' + lod;
  if (route === 'events') return subscribe(channel, { ...tabs[index], lod }, res);
  const model = streams.get(channel)?.model;
  if (!model || params.get('revision') !== model.revision) return fail(409, 'Model updated');
  if (route === 'trial') return withRevision(channel, async stream => {
    if (!/\.(mesh|json)$/i.test(tabs[index].file)) return fail(400,'Source required');
    const fresh = async () => stream.state === 'live' && stream.model === model && await model.current();
    if (stream.trying) return fail(409, 'Wait for the current trial');
    stream.trying = true;
    try {
      const input = await trialInput(req);
      if (!await fresh()) return fail(409, 'Wait for a successful build');
      const result = await trial(tabs[index].file, lod, input);
      if (!await fresh()) return fail(409, 'Model updated');
      res.writeHead(200, {'Content-Type':'application/json'});
      return res.end(JSON.stringify(result));
    } catch (e) {
      res.writeHead(400, {'Content-Type':'application/json'});
      return res.end(JSON.stringify({error:e.message}));
    } finally {
      stream.trying = false;
    }
  });
  if (route === 'review') return withRevision(channel, async stream => {
    if (!/\.(mesh|json)$/i.test(tabs[index].file)) return fail(400, 'Source required');
    if (stream.state !== 'live') return fail(409, 'Wait for a successful build');
    if (!stream.audit || stream.audit.revision !== model.revision) {
      stream.audit = { revision: model.revision, output: audit(tabs[index].file, lod) };
    }
    const result = await stream.audit.output;
    if (stream.state !== 'live' || stream.model !== model || !await model.current()) return fail(409, 'Model updated');
    res.writeHead(200, { 'Content-Type': 'application/json' });
    return res.end(JSON.stringify(result));
  });
  const data = packet(model, params.get('base'));
  res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': data.length });
  res.end(data);
}

// Keep generated diagnostics out of both the checkout and the user’s builds.
// Only the named issue cameras are returned. This is not a generic file route.
async function collectEvidence(full, folder) {
  const rows = [];
  let remaining = 12 << 20;
  const sets = [
    ['Reference',full.reference_views], ['Direction',full.bends], ['Depth',full.depths],
  ];
  for (const [kind,checks] of sets) for (const check of checks || []) {
    const {name,state,reason,rms_px,target_px,max_landmark_px,holdout,worst,rise_mm,toward,
      expected,first_hit,depth_mm} = check;
    const row={kind,name,state,reason,rms_px,target_px,max_landmark_px,holdout,worst,
      rise_mm,toward,expected,first_hit,depth_mm,images:[]};
    if (check.camera) {
      const {landmarks, ...camera}=check.camera;
      row.camera=camera;
    } else if (check.view && /^(bend|depth)-[0-9]+\.json$/.test(basename(check.view))) {
      row.camera=JSON.parse(await readFile(join(folder,basename(check.view)),'utf8'));
    }
    for (const [field,title] of [['overlay','Reference and projection'],['crop',kind==='Depth'?'First hit':'Direction'],['oblique','Oblique'],['section','Section']]) {
      const filename = basename(check[field] || '');
      if(!/^(reference-[a-zA-Z0-9_-]+|bend-[0-9]+|depth-[0-9]+(-section|-oblique)?)\.png$/.test(filename)) continue;
      const path=join(folder,filename);
      const {size}=await stat(path);
      if (size>remaining) continue;
      remaining-=size;
      row.images.push({title,src:'data:image/png;base64,'+await readFile(path,'base64')});
    }
    rows.push(row);
  }
  return rows.sort((a,b)=>Number(a.state==='passed')-Number(b.state==='passed'));
}

// The inspector can preview an edit, never select a path or write a source.
// Resolve CLI arguments from the registered tab and a bounded JSON object.
async function trialInput(req) {
  const chunks = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > 8192) throw Error('Request too large');
    chunks.push(chunk);
  }
  const input = JSON.parse(Buffer.concat(chunks).toString('utf8'));
  const name = s => typeof s === 'string' && s.length > 0 && s.length <= 512 &&
    !s.startsWith('-') && !/[\x00-\x1f=]/.test(s);
  if (!input || !name(input.part)) throw Error('Select one part');
  if ('point' in input && (!Array.isArray(input.point) || input.point.length !== 3 ||
      !input.point.every(Number.isFinite))) throw Error('Expected three finite coordinates');
  if (Object.keys(input).every(k => ['part','point'].includes(k))) return input;
  if (Object.keys(input).some(k => !['part','control','value','protect','point'].includes(k)) ||
      !name(input.control) || !Number.isFinite(input.value) ||
      ('protect' in input && (!Array.isArray(input.protect) || input.protect.length > 16 ||
        !input.protect.every(name)))) throw Error('Invalid bounded trial');
  return input;
}

function prepareCommand(args) {
  // The compiler's receipt location is in temporary storage. Give the
  // copied command its own new receipt in the local working directory.
  const argv = [...args];
  argv[3] = 'trial-' + id().slice(0,12) + '.json';
  const quote = s => "'" + s.replaceAll("'", "'\\''") + "'";
  return './mw history ' + argv.slice(1).map(quote).join(' ');
}

async function trial(file, lod, input) {
  const temp = join(dir, 'trial-' + id());
  await mkdir(temp, {mode:0o700});
  try {
    const protect = (input.protect || []).flatMap(p => ['--protect', p]);
    const edit = input.control + '=' + input.value;
    const args = input.control
      ? ['trial',file,input.part,edit,'--out','result',...protect]
      : ['handles',file,input.part];
    if (input.point) args.push('--point',...input.point.map(String));
    const raw = await new Promise((ok,fail) => execFile(
      join(dir, '../release/meshwright'), [...args,'--lod',String(lod)],
      { cwd:temp, maxBuffer:2 << 20, timeout:60000 },
      (err,out,stderr) => {
        if (!err) return ok(out);
        let reason = 'Trial could not be completed';
        try { reason = JSON.parse(stderr).error || reason; } catch {}
        fail(Error(reason.slice(0,600)));
      },
    ));
    const result = JSON.parse(raw);
    if (input.control) {
      const png = await readFile(join(temp,'result','lod'+lod,'survey.png'));
      result.sheet = 'data:image/png;base64,' + png.toString('base64');
      delete result.observation;
      if (!result.blocked && result.prepare_args)
        result.command = prepareCommand(result.prepare_args);
      delete result.prepare_args;
      for (const finding of result.priorities || []) {
        delete finding.crop;
        delete finding.view;
      }
    }
    return result;
  } finally {
    await rm(temp,{recursive:true,force:true});
  }
}

async function planId(file) {
  const hash = createHash('sha256');
  for (const suffix of ['.review.json','.match.json']) {
    const path = file.replace(/\.(mesh|json)$/i, suffix);
    const bytes = await readFile(path).catch(e => {
      if (e.code !== 'ENOENT') throw e;
      return null;
    });
    hash.update(suffix + ':' + (bytes?.length ?? -1) + ':');
    if (bytes) hash.update(bytes);
  }
  return hash.digest('hex');
}

async function audit(file, lod) {
  const temp = join(dir, 'review-' + id());
  try {
    await mkdir(temp, { mode: 0o700 });
    const result = await new Promise((ok, fail) =>
      execFile(
        join(dir, '../release/meshwright'),
        ['review', file, '--physical', '--lod', String(lod)],
        { cwd: temp, maxBuffer: 8 << 20, timeout: 60000 },
        (err, stdout, stderr) => (err ? fail(Error(stderr.slice(-600) || err.message)) : ok(stdout)),
      ),
    );
    const report = JSON.parse(result);
    report.review_plan_id = await planId(file);
    if (!/^[a-zA-Z0-9_-]+$/.test(report.name)) throw Error('Invalid review name');
    const folder = join(temp, 'out', report.name, 'review-lod' + lod);
    // CLI stdout limits issues to three. Pull only the bounded findings and
    // named cameras, never serve arbitrary files from caller-supplied paths.
    const path = join(folder, 'review.json');
    if ((await stat(path)).size <= 32 << 20) {
      const full = JSON.parse(await readFile(path, 'utf8'));
      if (full.physical) report.physical = full.physical;
      report.evidence = await collectEvidence(full, folder);
      report.issues = full.issues.slice(0, 128);
      report.omitted = full.issues.length - report.issues.length;
      report.views = full.views.map(({zone, view}) => ({zone, view}));
    }
    for (const issue of report.issues) {
      const name = basename(issue.view || '');
      if (/^issue-\d+\.json$/.test(name))
        issue.camera = JSON.parse(await readFile(join(folder, name), 'utf8'));
      delete issue.view;
      delete issue.crop;
    }
    delete report.report;
    for (const item of report.sections) delete item.section;
    return report;
  } catch (e) {
    return { error: e.message };
  } finally {
    await rm(temp, { recursive: true, force: true });
  }
}

async function start(detached) {
  const server = http.createServer((req, res) =>
    serve(req, res).catch((e) => {
      if (!res.headersSent) res.writeHead(500);
      res.end('Could not serve review');
      console.error(e);
    }),
  );
  await new Promise((ok, fail) => server.once('error', fail).listen(port, host, ok));
  const token = 'live4-' + id();
  async function beat() {
    await writeFile(heartbeat + '.tmp', token);
    await rename(heartbeat + '.tmp', heartbeat);
  }
  await beat();
  const exit = async () => {
    server.close();
    await rm(heartbeat, { force: true });
    process.exit();
  };
  process.on('SIGINT', exit);
  process.on('SIGTERM', exit);
  let ticks = 0;
  setInterval(async () => {
    if (detached && !streams.size && Date.now() - lastUse > 3600000) return exit();
    if (++ticks % 10 === 0)
      for (const stream of streams.values()) {
        for (const client of stream.clients) client.write(': ping\n\n');
      }
    try {
      if ((await readFile(heartbeat + '.stop', 'utf8').catch(() => null)) === token) {
        await rm(heartbeat + '.stop');
        return exit();
      }
      await beat();
    } catch {
      process.exit(1);
    }
  }, 1000);
}
async function running() {
  const s = await stat(heartbeat).catch(() => null);
  return !!s && Date.now() - s.mtimeMs < 3000;
}
async function ensureServer() {
  if (await running()) return;
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), '--server'], {
    detached: true,
    stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
  });
  const result = await new Promise((ok, fail) => {
    child
      .once('error', fail)
      .once('message', ok)
      .once('exit', () => ok('Viewer stopped at startup'));
  });
  child.unref();
  if (result && !(await running())) throw Error(result);
}
async function main([command, ...inputs]) {
  if (!Number.isInteger(port) || port < 1 || port > 65535) throw Error('Invalid MW_PORT');
  await mkdir(dir, { recursive: true, mode: 0o700 });
  if (command === '--server') {
    try {
      await start(true);
      process.send(null);
    } catch (e) {
      process.send(e.message);
      process.exitCode = 1;
    }
    process.disconnect();
    return;
  }
  if (command === 'live' && ['--restart', '--stop'].includes(inputs[0])) {
    const action = inputs.shift();
    if (action === '--stop' && inputs.length) throw Error('Usage: ./mw live --stop');
    if (await running()) {
      await writeFile(heartbeat + '.stop', await readFile(heartbeat));
      for (let i = 0; i < 50 && (await running()); i++) await new Promise((ok) => setTimeout(ok, 100));
      if (await running()) throw Error('Viewer did not stop');
    }
    if (action === '--stop') {
      console.log(JSON.stringify({ ok: true, stopped: origin }));
      return;
    }
  }
  if (!inputs.length && command !== 'live') throw Error('Usage: ./mw preview FILE...');
  const review = inputs.length ? await register(inputs) : {};
  try {
    if (command === 'live' && !(await running())) await start(false);
    else await ensureServer();
    const current = (await readFile(heartbeat, 'utf8')).startsWith('live4-');
    const upgrade = current
      ? undefined
      : 'Previous server active. Run ./mw live --restart from a local terminal and refresh to enable measurements, comparisons and review tests.';
    console.log(JSON.stringify({ ok: true, server: origin, ...review, upgrade }));
  } catch (e) {
    console.error(
      JSON.stringify({
        ok: false,
        ...review,
        error: e.message,
        action: 'Run ./mw live in a local terminal in this checkout, then open the same review URL.',
      }),
    );
    process.exitCode = 1;
  }
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(JSON.stringify({ ok: false, error: e.message }));
    process.exitCode = 1;
  });
}

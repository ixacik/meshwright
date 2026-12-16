// The same persistent compiler, file graph, and change packets as the browser.
// Each little-endian length prefixes a status line and an optional scene delta.
import { watch, packet } from '../web/model.mjs';
import { resolve } from 'node:path';
let revision;
const stop = watch({file:resolve(process.argv[2])}, (status,model) => {
  const header = Buffer.from(JSON.stringify(status)+'\n');
  const body = status.state === 'live' ? packet(model, revision) : null;
  const length = Buffer.alloc(4);
  length.writeUInt32LE(header.length+(body?.length||0));
  process.stdout.write(length);
  process.stdout.write(header);
  if (body) { process.stdout.write(body); revision = model.revision; }
});
function close() { stop(); process.exit(0); }
process.stdin.on('end',close).resume();
process.stdout.on('error',close);
process.on('SIGTERM',close);

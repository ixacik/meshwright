// Fixed-width attributes often shift after local remeshing. Encode maximal
// runs of identical words, or indices displaced by one constant. A candidate
// hash only finds a start -- every copied word must match exactly.
export const threshold = 65536;
export function difference(before, after) {
  const size = after.reduce((n, a) => n + a.length, 0);
  if (size < threshold || before?.length !== after.length || before.reduce((n,a)=>n+a.length,0) < threshold) return;
  const chunks = [];
  let length = 0, base = 0;
  function emit(data) {
    chunks.push(data);
    length += data.length;
  }
  function command(n, start, shift) {
    const cmd = Buffer.allocUnsafe(start == null ? 4 : 12);
    cmd.writeInt32LE(start == null ? -n : n);
    if (start != null) {
      cmd.writeUInt32LE(start, 4);
      cmd.writeInt32LE(shift, 8);
    }
    emit(cmd);
  }
  for (let k = 0; k < after.length; k++) {
    const view = b => new Uint32Array(b.buffer, b.byteOffset, b.length / 4);
    const a = view(before[k]), b = view(after[k]), indices = k === after.length - 1;
    const stride = 24;
    const signature = (a, i) => {
      const o = indices ? a[i] : 0;
      return Math.imul(a[i+1]-o, 0x9e3779b1) ^ Math.imul(a[i+5]-o, 0x85ebca6b)
        ^ Math.imul(a[i+8]-o, 0xc2b2ae35) ^ (a[i+11]-o);
    };
    let table;
    let end = 0, offset = 0;
    for (let j = 0; j + 12 <= b.length;) {
      const hash = signature(b,j);
      let i = j + offset;
      if (i < 0 || i + 12 > a.length || signature(a,i) !== hash) {
        if (!table) {
          table = new Map();
          for (let s = 0; s+12 <= a.length; s+=stride) table.set(signature(a,s),s);
        }
        i = table.get(hash);
        if (i == null) { j++; continue; }
      }
      const shift = indices ? (b[j]-a[i])|0 : 0;
      let n = 0;
      while (i+n < a.length && j+n < b.length && ((b[j+n]-a[i+n])|0) === shift) n++;
      if (n < 12) { j++; continue; }
      let back = 0;
      while (i > back && j-back > end && ((b[j-back-1]-a[i-back-1])|0) === shift) back++;
      if (j-back > end) {
        command(j-back-end);
        emit(after[k].subarray(end*4, (j-back)*4));
      }
      command(n+back, base+i-back, shift);
      offset = i-j;
      end = j += n;
      if (length >= size * 0.8 || chunks.length > 200000) return;
    }
    if (end < b.length) {
      command(b.length-end);
      emit(after[k].subarray(end*4));
    }
    base += a.length;
  }
  if (length < size * 0.8) return Buffer.concat(chunks, length);
}

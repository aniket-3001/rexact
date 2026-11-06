'use strict';
// Rexact for JavaScript: the same analyses as the command line, compiled to
// WebAssembly. No network access, no dependencies.
const fs = require('fs');
const path = require('path');

let inst = null;
function load(bytes) {
  const module = new WebAssembly.Module(bytes || fs.readFileSync(path.join(__dirname, 'rexact.wasm')));
  inst = new WebAssembly.Instance(module, {}).exports;
  return inst;
}

/** Run one request object and return the parsed result. Errors are thrown as objects with code, message, span, remedy. */
function call(request) {
  const ex = inst || load();
  const bytes = Buffer.from(typeof request === 'string' ? request : JSON.stringify(request), 'utf8');
  const p = ex.rx_alloc(bytes.length);
  new Uint8Array(ex.memory.buffer, p, bytes.length).set(bytes);
  const out = ex.rx_call(p, bytes.length);
  ex.rx_free(p, bytes.length);
  const len = new DataView(ex.memory.buffer).getUint32(out, true);
  const text = Buffer.from(new Uint8Array(ex.memory.buffer, out + 4, len)).toString('utf8');
  ex.rx_free(out, 4 + len);
  return text;
}

function parsed(request) {
  const r = JSON.parse(call(request));
  if (r.error) throw r.error;
  return r;
}

const wrap = (fn) => (a, b, opts) => parsed({ fn, a, b, ...(opts || {}) });
module.exports = {
  load,
  callRaw: call,
  equiv: wrap('equiv'),
  compare: wrap('compare'),
  redos: (a, opts) => parsed({ fn: 'redos', a, ...(opts || {}) }),
  lint: (a, opts) => parsed({ fn: 'lint', a, ...(opts || {}) }),
};

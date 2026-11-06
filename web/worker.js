// Runs the WebAssembly build off the main thread so a slow analysis never freezes the page.
let ex = null;
const ready = fetch('rexact.wasm')
  .then((r) => r.arrayBuffer())
  .then((b) => WebAssembly.instantiate(b, {}))
  .then((m) => { ex = m.instance.exports; });
function call(text) {
  const bytes = new TextEncoder().encode(text);
  const p = ex.rx_alloc(bytes.length);
  new Uint8Array(ex.memory.buffer, p, bytes.length).set(bytes);
  const out = ex.rx_call(p, bytes.length);
  ex.rx_free(p, bytes.length);
  const len = new DataView(ex.memory.buffer).getUint32(out, true);
  const s = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, out + 4, len));
  ex.rx_free(out, 4 + len);
  return s;
}
onmessage = async (e) => {
  await ready;
  postMessage({ id: e.data.id, result: call(JSON.stringify(e.data.request)) });
};

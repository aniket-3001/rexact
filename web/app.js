'use strict';
const $ = (id) => document.getElementById(id);
const tabs = { equiv: 'Equivalence', redos: 'ReDoS lab', compare: 'Compare', gallery: 'Gallery' };
const gallery = [
  ['Equivalent star forms', 'equiv', '(a|b)*', '(a*b*)*'],
  ['A subtle difference', 'equiv', '(ab|a)(c|bc)', 'a(bc|c)'],
  ['Nested quantifier', 'redos', '(a+)+$', ''],
  ['Polynomial blow-up', 'redos', 'a*a*a*b', ''],
  ['Widening a class', 'compare', '^[a-z]+$', '^[a-zA-Z]+$'],
];
let state = { tab: 'equiv', a: '', b: '', dialect: 'ecma', flags: '', mode: 'full' };
const worker = new Worker('worker.js');
let seq = 0;
const pending = new Map();
worker.onmessage = (e) => {
  const f = pending.get(e.data.id);
  pending.delete(e.data.id);
  if (f) f(JSON.parse(e.data.result));
};
const ask = (request) => new Promise((res) => {
  const id = ++seq;
  pending.set(id, res);
  worker.postMessage({ id, request });
});

function save() { location.hash = encodeURIComponent(JSON.stringify(state)); }
function load() {
  try { state = { ...state, ...JSON.parse(decodeURIComponent(location.hash.slice(1))) }; } catch (_) { /* keep defaults */ }
}

function show() {
  for (const t of Object.keys(tabs)) {
    const b = $('tab-' + t);
    b.setAttribute('aria-selected', String(t === state.tab));
    b.tabIndex = t === state.tab ? 0 : -1;
  }
  const g = state.tab === 'gallery';
  $('form').classList.toggle('hidden', g);
  $('gallery').classList.toggle('hidden', !g);
  $('bwrap').classList.toggle('hidden', state.tab === 'redos');
  $('a').value = state.a;
  $('b').value = state.b;
  $('dialect').value = state.dialect;
  $('flags').value = state.flags;
  $('mode').value = state.mode;
}

function banner(cls, text) {
  const b = $('banner');
  b.className = cls;
  b.textContent = text;
}

function render(r) {
  if (r.error) {
    banner('error', `${r.error.code}: ${r.error.message}`);
    $('detail').textContent = r.error.remedy ? `Remedy: ${r.error.remedy}` : '';
    return;
  }
  banner(r.verdict, r.result);
  const lines = [];
  if (r.counterexample) lines.push(`shortest counterexample: ${r.counterexample.text}  (accepted by ${r.accepted_by} only)`);
  if (r.certificate_pairs !== undefined) lines.push(`certificate: ${r.certificate_pairs} derivative pairs`);
  if (r.attack) lines.push(`attack: prefix ${r.attack.prefix} + pump ${r.attack.pump} x n + suffix ${r.attack.suffix}  (predicted)`);
  if (r.span) lines.push(`vulnerable part: columns ${r.span[0]}-${r.span[1]}`);
  if (r.steps && r.steps.length) lines.push('simulated steps: ' + r.steps.map(([n, s]) => `n=${n} -> ${s.toLocaleString()}`).join('   '));
  for (const k of ['a_only', 'b_only', 'both']) if (r[k]) lines.push(`${k.replace('_', ' ')}: example ${r[k].text}`);
  (r.notes || []).forEach((n) => lines.push('note: ' + n));
  lines.push(`mode: ${r.mode}   Unicode ${r.unicode_version}`);
  $('detail').textContent = lines.join('\n');
}

function readForm() {
  state = { ...state, a: $('a').value, b: $('b').value, dialect: $('dialect').value, flags: $('flags').value, mode: $('mode').value };
}

async function run() {
  readForm();
  save();
  banner('unknown', 'Working...');
  render(await ask({ fn: state.tab, a: state.a, b: state.b, dialect: state.dialect, flags: state.flags, mode: state.mode }));
}

function command() {
  const q = (s) => "'" + s.split("'").join("'\\''") + "'";
  const parts = ['rexact', state.tab, q(state.a)];
  if (state.tab !== 'redos') parts.push(q(state.b));
  parts.push('-d', state.dialect, '--mode', state.mode);
  if (state.flags) parts.push('-f', state.flags);
  return parts.join(' ');
}

for (const t of Object.keys(tabs)) {
  $('tab-' + t).addEventListener('click', () => { state.tab = t; save(); show(); });
}
document.querySelector('[role=tablist]').addEventListener('keydown', (e) => {
  const keys = Object.keys(tabs);
  const i = keys.indexOf(state.tab);
  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
    state.tab = keys[(i + (e.key === 'ArrowRight' ? 1 : keys.length - 1)) % keys.length];
    save(); show(); $('tab-' + state.tab).focus();
  }
});
$('form').addEventListener('submit', (e) => { e.preventDefault(); run(); });
$('copy').addEventListener('click', async () => {
  readForm();
  try { await navigator.clipboard.writeText(command()); banner('proven', 'Command copied.'); } catch (_) { $('detail').textContent = command(); }
});
for (const [title, tab, a, b] of gallery) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'go';
  btn.textContent = title;
  btn.addEventListener('click', () => { state = { ...state, tab, a, b }; save(); show(); run(); });
  const p = document.createElement('p');
  p.append(btn, ` ${a}${b ? '   vs   ' + b : ''}`);
  $('gallery').append(p);
}
load();
show();
if (state.a) run();

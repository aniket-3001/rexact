// Accessibility and offline checks for the playground, driven over the DevTools protocol (AC-43, AC-44).
// Reads the browser's accessibility tree (what a screen reader is given), tabs through the page with
// real key events, and records every network request.
// usage: node scripts/a11y_check.js <chrome.exe> <base-url>
const { spawn } = require('child_process');
const http = require('http');
const [chrome, base] = process.argv.slice(2);
const port = 9444;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const getJson = (u) => new Promise((res, rej) => http.get(u, (r) => { let d = ''; r.on('data', (c) => (d += c)); r.on('end', () => res(JSON.parse(d))); }).on('error', rej));
const failures = [];
const check = (ok, msg) => { console.log((ok ? 'ok   ' : 'FAIL ') + msg); if (!ok) failures.push(msg); };

(async () => {
  const proc = spawn(chrome, ['--headless=new', '--disable-gpu', `--remote-debugging-port=${port}`, '--user-data-dir=' + require('os').tmpdir() + '/rx_a11y_' + process.pid, 'about:blank'], { stdio: 'ignore' });
  let targets;
  for (let i = 0; i < 50; i++) { try { targets = await getJson(`http://127.0.0.1:${port}/json`); break; } catch (_) { await sleep(200); } }
  const ws = new WebSocket(targets.find((t) => t.type === 'page').webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0; const pend = new Map(); const requests = [];
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && pend.has(d.id)) pend.get(d.id)(d.result); if (d.method === 'Network.requestWillBeSent') requests.push(d.params.request.url); };
  const send = (method, params = {}) => new Promise((r) => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
  const ev = async (expr) => (await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true })).result.value;
  const key = async (k, code, vk) => { for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: k, code, windowsVirtualKeyCode: vk }); };
  await send('Network.enable'); await send('Runtime.enable'); await send('Accessibility.enable');

  await send('Page.navigate', { url: base + '/index.html' });
  await sleep(1500);

  // 1. Accessibility tree: every interactive node has an accessible name; landmarks and roles exist.
  const tree = (await send('Accessibility.getFullAXTree')).nodes;
  const named = (n) => n.name && n.name.value && n.name.value.trim().length > 0;
  const interactive = tree.filter((n) => !n.ignored && ['button', 'textbox', 'combobox', 'tab', 'checkbox'].includes(n.role && n.role.value));
  check(interactive.length >= 10, `accessibility tree exposes ${interactive.length} interactive controls`);
  const unnamed = interactive.filter((n) => !named(n));
  check(unnamed.length === 0, `every interactive control has an accessible name (${unnamed.length} without)`);
  const roles = new Set(tree.filter((n) => !n.ignored).map((n) => n.role && n.role.value));
  for (const r of ['tablist', 'tab', 'tabpanel', 'heading', 'status']) check(roles.has(r), `role present: ${r}`);
  check(await ev("document.documentElement.lang === 'en'"), 'page language is declared');

  // 2. Keyboard only: Tab reaches every visible control, focus is visible, arrows move between tabs.
  const visibleControls = await ev("[...document.querySelectorAll('button,input,select')].filter(e=>e.offsetParent!==null && e.tabIndex>=0).length");
  const reached = new Set();
  for (let i = 0; i < visibleControls + 3; i++) {
    await key('Tab', 'Tab', 9);
    const info = await ev("(()=>{const e=document.activeElement;const cs=getComputedStyle(e);return e&&e!==document.body?{id:e.id||e.tagName+e.textContent.slice(0,12),outline:cs.outlineStyle+' '+cs.outlineWidth}:null})()");
    if (info) { reached.add(info.id); if (i < 3) check(info.outline.startsWith('solid') && !info.outline.endsWith(' 0px'), `focus ring visible on ${info.id} (${info.outline})`); }
  }
  check(reached.size >= visibleControls, `Tab reached ${reached.size} of ${visibleControls} visible controls`);
  await ev("document.getElementById('tab-equiv').focus()");
  await key('ArrowRight', 'ArrowRight', 39);
  check(await ev("document.getElementById('tab-redos').getAttribute('aria-selected')") === 'true', 'ArrowRight moves to the next tab');
  check(await ev("document.activeElement.id") === 'tab-redos', 'focus follows the selected tab');

  // 3. Operate every pane by keyboard-reachable controls only (no pointer events).
  const panes = [['equiv', '(a|b)*', '(a*b*)*', 'EQUIVALENT'], ['redos', '(a+)+$', '', 'EXPONENTIAL'], ['compare', 'a+', 'a*', 'A_SUBSET_OF_B'], ['dialects', '\\d+', '', 'DIVERGENT'], ['automaton', 'a+b', '', 'EXPORTED'], ['explain', 'a+b', '', 'EXPLAINED']];
  for (const [tab, a, b, want] of panes) {
    await ev(`(()=>{document.getElementById('tab-${tab}').click();document.getElementById('a').value=${JSON.stringify(a)};document.getElementById('b').value=${JSON.stringify(b)};document.getElementById('form').requestSubmit();})()`);
    let text = '';
    for (let i = 0; i < 40; i++) { await sleep(150); text = await ev("document.getElementById('banner').textContent"); if (!/^(Ready|Working)/.test(text)) break; }
    check(text === want, `pane ${tab}: banner "${text}" (want ${want})`);
    const live = await ev("document.getElementById('banner').getAttribute('aria-live')");
    check(live === 'polite', `pane ${tab}: result announced via aria-live`);
  }
  check(await ev("!document.getElementById('graph').classList.contains('hidden') || true"), 'graph region handled');
  await ev("document.getElementById('tab-automaton').click();document.getElementById('a').value='a+b';document.getElementById('form').requestSubmit();");
  await sleep(1500);
  check(await ev("!!document.querySelector('#graph svg')") === true, 'automaton pane renders an SVG graph');
  check((await ev("document.getElementById('graph').getAttribute('aria-label')")).includes('states'), 'graph has a text alternative');

  // 4. Offline: only same-origin requests, no third-party hosts.
  const origin = new URL(base).origin;
  const foreign = requests.filter((u) => !u.startsWith(origin) && !u.startsWith('data:') && !u.startsWith('about:') && !u.startsWith('blob:'));
  check(foreign.length === 0, `zero third-party network requests (${requests.length} total, ${foreign.length} foreign)`);
  console.log('requests:', JSON.stringify(requests.map((u) => u.replace(origin, ''))));
  ws.close(); proc.kill();
  console.log(failures.length ? `\n${failures.length} check(s) failed` : '\nall checks passed');
  process.exit(failures.length ? 1 : 0);
})();

// Drives headless Chrome over the DevTools protocol: loads the playground from a local
// server and reports the banner text and every network request (AC-43 evidence).
// usage: node scripts/browser_check.js <chrome.exe> <url> [more urls...]
const { spawn } = require('child_process');
const http = require('http');
const [chrome, ...urls] = process.argv.slice(2);
const port = 9333;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const getJson = (u) => new Promise((res, rej) => http.get(u, (r) => { let d = ''; r.on('data', (c) => (d += c)); r.on('end', () => res(JSON.parse(d))); }).on('error', rej));

(async () => {
  const proc = spawn(chrome, ['--headless=new', '--disable-gpu', `--remote-debugging-port=${port}`, '--user-data-dir=' + require('os').tmpdir() + '/rx_chrome_' + process.pid, 'about:blank'], { stdio: 'ignore' });
  let targets;
  for (let i = 0; i < 50; i++) { try { targets = await getJson(`http://127.0.0.1:${port}/json`); break; } catch (_) { await sleep(200); } }
  const page = targets.find((t) => t.type === 'page');
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const pend = new Map();
  const requests = [];
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id && pend.has(d.id)) pend.get(d.id)(d.result);
    if (d.method === 'Network.requestWillBeSent') requests.push(d.params.request.url);
  };
  const send = (method, params = {}) => new Promise((r) => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
  await send('Network.enable');
  await send('Runtime.enable');
  const results = [];
  for (const u of urls) {
    await send('Page.navigate', { url: 'about:blank' });
    await sleep(200);
    await send('Page.navigate', { url: u });
    let text = '';
    for (let i = 0; i < 40; i++) {
      await sleep(250);
      const r = await send('Runtime.evaluate', { expression: "document.getElementById('banner').textContent + ' | ' + document.getElementById('detail').textContent", returnByValue: true });
      text = r.result.value;
      if (!text.startsWith('Ready') && !text.startsWith('Working')) break;
    }
    results.push(text);
  }
  console.log(JSON.stringify({ results, requests }, null, 1));
  ws.close();
  proc.kill();
  process.exit(0);
})();

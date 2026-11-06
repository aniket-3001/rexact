// Reads one request per stdin line, prints one response per line (used by the parity test).
const r = require('./index.js');
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(Boolean);
process.stdout.write(lines.map((l) => r.callRaw(l)).join('\n') + '\n');

'use strict';
// Runs without VS Code: node vscode/test.js  (needs a built rexact: set REXACT_BIN or build target/debug)
const assert = require('assert');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync, spawnSync } = require('child_process');
const { scanArgs, sarifToDiagnostics } = require('./lib');

assert.deepStrictEqual(scanArgs('a.js', ''), ['scan', 'a.js', '--format', 'sarif']);
assert.deepStrictEqual(scanArgs('a.js', 'p.toml'), ['scan', 'a.js', '--format', 'sarif', '--policy', 'p.toml']);

const root = path.join(__dirname, '..');
const bin = process.env.REXACT_BIN || [path.join(root, 'target/debug/rexact.exe'), path.join(root, 'target/debug/rexact')].find(fs.existsSync);
assert.ok(bin, 'build rexact first');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rx-vsc-'));
const file = path.join(dir, 'a.js');
fs.writeFileSync(file, 'const ok = /^a+$/;\nconst bad = /(a+)+$/;\n');
const r = spawnSync(bin, scanArgs(file, ''), { encoding: 'utf8' });
assert.strictEqual(r.status, 1, r.stderr);
const d = sarifToDiagnostics(r.stdout);
assert.strictEqual(d.length, 1);
assert.strictEqual(d[0].line, 1);
assert.strictEqual(d[0].column, 13);
assert.strictEqual(d[0].endColumn, 13 + '(a+)+$'.length);
assert.strictEqual(d[0].severity, 'error');
assert.ok(d[0].message.includes('EXPONENTIAL') && d[0].message.includes('attack:'));
assert.strictEqual(d[0].code, 'RXR-001');
assert.deepStrictEqual(sarifToDiagnostics('{"runs":[]}'), []);
console.log('vscode helpers: ok');

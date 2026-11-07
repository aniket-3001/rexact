'use strict';
// Pure helpers (no VS Code API) so they can be tested with plain Node.

/** Arguments for `rexact scan` on one file. */
function scanArgs(file, policy) {
  const a = ['scan', file, '--format', 'sarif'];
  if (policy) a.push('--policy', policy);
  return a;
}

/**
 * Turn rexact's SARIF output into diagnostics: { line, column, endColumn, severity, message, code }.
 * Lines and columns are 0-based. `patternLength` is not in SARIF, so the range covers the
 * pattern text recorded in the finding's properties (or one character).
 */
function sarifToDiagnostics(text) {
  const doc = JSON.parse(text);
  const out = [];
  for (const run of doc.runs || []) {
    for (const r of run.results || []) {
      const loc = ((r.locations || [])[0] || {}).physicalLocation || {};
      const region = loc.region || {};
      const props = r.properties || {};
      const len = typeof props.pattern === 'string' ? Math.max(1, [...props.pattern].length) : 1;
      let message = r.message && r.message.text ? r.message.text : String(r.ruleId);
      if (props.attack) message += `\nattack: ${props.attack} (predicted)`;
      out.push({
        line: Math.max(0, (region.startLine || 1) - 1),
        column: Math.max(0, (region.startColumn || 1) - 1),
        endColumn: Math.max(0, (region.startColumn || 1) - 1) + len,
        severity: r.level === 'error' ? 'error' : r.level === 'note' ? 'information' : 'warning',
        message,
        code: r.ruleId,
      });
    }
  }
  return out;
}

module.exports = { scanArgs, sarifToDiagnostics };

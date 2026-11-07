'use strict';
const vscode = require('vscode');
const { execFile } = require('child_process');
const { scanArgs, sarifToDiagnostics } = require('./lib');

const SEVERITY = {
  error: vscode.DiagnosticSeverity.Error,
  warning: vscode.DiagnosticSeverity.Warning,
  information: vscode.DiagnosticSeverity.Information,
};

function scan(doc, collection) {
  if (doc.uri.scheme !== 'file') return;
  const cfg = vscode.workspace.getConfiguration('rexact');
  // The file on disk is scanned; rexact reads source as text and never runs it.
  execFile(cfg.get('path') || 'rexact', scanArgs(doc.fileName, cfg.get('policy')), { maxBuffer: 16 << 20, timeout: 60000 }, (err, stdout, stderr) => {
    // Exit 1 means findings over the policy; the SARIF is still on stdout.
    if (!stdout) {
      if (err && err.code === 'ENOENT') {
        vscode.window.showWarningMessage('Rexact: executable not found. Install it (cargo install rexact-cli) or set rexact.path.');
      }
      collection.delete(doc.uri);
      return;
    }
    try {
      const diags = sarifToDiagnostics(stdout).map((d) => {
        const r = new vscode.Range(d.line, d.column, d.line, d.endColumn);
        const x = new vscode.Diagnostic(r, d.message, SEVERITY[d.severity]);
        x.source = 'rexact';
        x.code = d.code;
        return x;
      });
      collection.set(doc.uri, diags);
    } catch (e) {
      collection.delete(doc.uri);
    }
  });
}

function activate(context) {
  const collection = vscode.languages.createDiagnosticCollection('rexact');
  context.subscriptions.push(collection);
  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((d) => {
      if (vscode.workspace.getConfiguration('rexact').get('scanOnSave')) scan(d, collection);
    }),
    vscode.workspace.onDidCloseTextDocument((d) => collection.delete(d.uri)),
    vscode.commands.registerCommand('rexact.scanFile', () => {
      const ed = vscode.window.activeTextEditor;
      if (ed) scan(ed.document, collection);
    })
  );
}

function deactivate() {}

module.exports = { activate, deactivate };

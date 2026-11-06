#!/usr/bin/env python3
"""Confirm Rexact counterexamples in the REAL engines (docs/08 section 3.2).

Input file, one case per line: dialect <TAB> pattern A hex <TAB> pattern B hex
<TAB> string hex ('E' = empty) <TAB> side ('A' or 'B': who should accept).
Prints one line per engine: 'OK <engine> <n>' or 'FAIL <engine> <details>';
'SKIPPED <engine>' when the engine is not installed (never silently green).
"""
import json
import re
import subprocess
import sys
import warnings

warnings.simplefilter("ignore")


def dec(h, utf16):
    if h == "E":
        return ""
    cps = [int(x, 16) for x in h.split()]
    if utf16:  # code units, possibly lone surrogates: build via UTF-16 and keep as JS-style list
        return cps
    return "".join(chr(c) for c in cps)


JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = inp.cases.map(c => { try {
  const s = String.fromCharCode(...c.s);
  const a = new RegExp('^(?:' + c.pa + ')$').test(s);
  const b = new RegExp('^(?:' + c.pb + ')$').test(s);
  return [a, b]; } catch (e) { return null; } });
process.stdout.write(JSON.stringify(out));
"""


def main():
    cases = [l.rstrip("\n").split("\t") for l in open(sys.argv[1], encoding="utf-8") if l.strip()]
    py_bad, js_bad, py_n, js_n = [], [], 0, 0
    js_cases = []
    for d, pa, pb, s, side in cases:
        A = "".join(chr(int(x, 16)) for x in pa.split()) if pa != "E" else ""
        B = "".join(chr(int(x, 16)) for x in pb.split()) if pb != "E" else ""
        if d == "python":
            string = dec(s, False)
            try:
                a = re.fullmatch(A, string) is not None
                b = re.fullmatch(B, string) is not None
            except Exception as e:
                py_bad.append(f"{A!r} {B!r}: {e}")
                continue
            py_n += 1
            if not (a != b and a == (side == "A")):
                py_bad.append(f"{A!r} vs {B!r} on {string!r}: python says A={a} B={b}, expected side {side}")
        else:
            js_cases.append({"pa": A, "pb": B, "s": dec(s, True) if s != "E" else [], "side": side})
    if js_cases:
        try:
            r = subprocess.run(["node", "-e", JS], input=json.dumps({"cases": js_cases}), capture_output=True,
                               text=True, check=True, encoding="utf-8")
            for c, res in zip(js_cases, json.loads(r.stdout)):
                if res is None:
                    js_bad.append(f"{c['pa']!r} {c['pb']!r}: node rejected the pattern")
                    continue
                js_n += 1
                a, b = res
                if not (a != b and a == (c["side"] == "A")):
                    js_bad.append(f"{c['pa']!r} vs {c['pb']!r} on {c['s']}: node says A={a} B={b}, expected side {c['side']}")
        except FileNotFoundError:
            print("SKIPPED node")
    print(("FAIL python " + "; ".join(py_bad[:5])) if py_bad else f"OK python {py_n}")
    if js_cases:
        print(("FAIL node " + "; ".join(js_bad[:5])) if js_bad else f"OK node {js_n}")


main()

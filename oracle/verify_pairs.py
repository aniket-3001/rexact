#!/usr/bin/env python3
"""Check, in the REAL engines, that pairs of patterns accept the same strings.

Input file: one pair per line, `dialect<TAB>pattern A (hex)<TAB>pattern B (hex)`.
Every string up to length 4 over a small alphabet is tried. Output: `OK <engine>
<pairs>` or `FAIL <engine> <details>`; `SKIPPED <engine>` when unavailable.
"""
import itertools
import json
import re
import subprocess
import sys
import warnings

warnings.simplefilter("ignore")
SYMS = ["a", "b", "c", "\n", "é", "1", " "]


def strings():
    out = [""]
    for n in range(1, 5):
        out += ["".join(t) for t in itertools.product(SYMS, repeat=n)]
    return out


STRS = strings()
JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = inp.pairs.map(([a, b]) => { try {
  const ra = new RegExp('(?:' + a + ')(?![\\s\\S])', 'uy'), rb = new RegExp('(?:' + b + ')(?![\\s\\S])', 'uy');
  for (const s of inp.strs) { ra.lastIndex = 0; rb.lastIndex = 0; if (ra.test(s) !== rb.test(s)) return JSON.stringify(s); }
  return null; } catch (e) { return 'error: ' + e.message; } });
process.stdout.write(JSON.stringify(out));
"""


def dec(h):
    return "".join(chr(int(x, 16)) for x in h.split()) if h != "E" else ""


def main():
    rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1], encoding="utf-8") if l.strip()]
    py = [(dec(a), dec(b)) for d, a, b in rows if d == "python"]
    es = [(dec(a), dec(b)) for d, a, b in rows if d == "ecma"]
    bad = []
    for a, b in py:
        try:
            ra, rb = re.compile(a), re.compile(b)
        except Exception as e:  # noqa: BLE001
            bad.append(f"python rejects {a!r} / {b!r}: {e}")
            continue
        for s in STRS:
            if bool(ra.fullmatch(s)) != bool(rb.fullmatch(s)):
                bad.append(f"python {a!r} vs {b!r} differ on {s!r}")
                break
    print(f"FAIL python {bad[:3]}" if bad else f"OK python {len(py)}")
    if es:
        try:
            r = subprocess.run(["node", "-e", JS], input=json.dumps({"pairs": es, "strs": STRS}), capture_output=True,
                               text=True, check=True, encoding="utf-8")
            res = json.loads(r.stdout)
            bad = [f"{p}: {x}" for p, x in zip(es, res) if x is not None]
            print(f"FAIL node {bad[:3]}" if bad else f"OK node {len(es)}")
        except FileNotFoundError:
            print("SKIPPED node")


main()

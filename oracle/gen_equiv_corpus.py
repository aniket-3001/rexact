#!/usr/bin/env python3
"""Generate corpus/equiv_pairs.tsv from the REAL engines (RULE-13, layer L2).

Random pattern pairs over a small alphabet (plus equivalence-preserving
rewrites, so many pairs are truly equal). For every pair the real engine
(Python `re` / Node `RegExp`) decides membership of EVERY string up to length 6
over {a, b, c, d}; the row records the shortlex-first string on which the two
patterns disagree, or '-' when there is none.

Row: dialect, pattern A (hex code points), pattern B (hex), first difference
(hex code points; empty string = 'E') or '-'.
"""
import itertools
import json
import pathlib
import random
import re
import subprocess
import sys
import warnings

warnings.simplefilter("ignore")
root = pathlib.Path(__file__).resolve().parent.parent
rng = random.Random(20240607)
ALPHA = "abcd"
MAXLEN = 6


# --------------------------------------------------------------- pattern AST
# ('lit', c) ('set', chars, neg) ('any',) ('cat', [..]) ('alt', [..])
# ('star', x) ('plus', x) ('opt', x) ('rep', x, lo, hi) ('grp', x)

def gen(depth):
    if depth == 0 or rng.random() < 0.25:
        k = rng.random()
        if k < 0.6:
            return ("lit", rng.choice("abc"))
        if k < 0.85:
            chars = "".join(sorted(set(rng.choice("abcd") for _ in range(rng.randint(1, 3)))))
            return ("set", chars, rng.random() < 0.25)
        return ("any",)
    k = rng.random()
    if k < 0.3:
        return ("cat", [gen(depth - 1) for _ in range(rng.randint(2, 3))])
    if k < 0.5:
        return ("alt", [gen(depth - 1) for _ in range(rng.randint(2, 3))])
    if k < 0.6:
        return ("star", gen(depth - 1))
    if k < 0.7:
        return ("plus", gen(depth - 1))
    if k < 0.78:
        return ("opt", gen(depth - 1))
    if k < 0.88:
        lo = rng.randint(0, 2)
        return ("rep", gen(depth - 1), lo, lo + rng.randint(0, 2))
    return ("grp", gen(depth - 1))


def render(n, ctx=0):
    """ctx: 0 top/alt level, 1 inside cat, 2 operand of a quantifier."""
    t = n[0]
    if t == "lit":
        return n[1]
    if t == "set":
        return "[" + ("^" if n[2] else "") + n[1] + "]"
    if t == "any":
        return "."
    if t == "grp":
        return "(" + render(n[1]) + ")"
    if t == "cat":
        s = "".join(render(x, 1) for x in n[1])
        return "(?:" + s + ")" if ctx == 2 else s
    if t == "alt":
        s = "|".join(render(x, 0) for x in n[1])
        return "(?:" + s + ")" if ctx >= 1 else s
    inner = render(n[1], 2)
    if n[1][0] in ("star", "plus", "opt", "rep"):
        inner = "(?:" + inner + ")"
    if t == "star":
        return inner + "*"
    if t == "plus":
        return inner + "+"
    if t == "opt":
        return inner + "?"
    if t == "rep":
        lo, hi = n[2], n[3]
        return inner + ("{%d}" % lo if lo == hi else "{%d,%d}" % (lo, hi))
    raise AssertionError(t)


def rewrite(n):
    """One random equivalence-preserving (or occasionally mutating) rewrite."""
    t = n[0]
    if t in ("cat", "alt"):
        kids = [rewrite(k) for k in n[1]]
        if t == "alt" and rng.random() < 0.4:
            rng.shuffle(kids)
        return (t, kids)
    if t in ("star", "plus", "opt", "grp"):
        inner = rewrite(n[1])
        r = rng.random()
        if t == "plus" and r < 0.5:
            return ("cat", [inner, ("star", inner)])
        if t == "opt" and r < 0.5:
            return ("alt", [inner, ("cat", [])])
        if t == "star" and r < 0.3:
            return ("star", ("star", inner))
        if t == "star" and r < 0.6 and inner[0] == "alt":
            return ("star", ("cat", [("star", k) for k in inner[1]]))
        return (t, inner)
    if t == "rep":
        inner = rewrite(n[1])
        lo, hi = n[2], n[3]
        if lo == hi and 0 < lo <= 3 and rng.random() < 0.5:
            return ("cat", [inner] * lo)
        return ("rep", inner, lo, hi)
    if t == "set" and rng.random() < 0.3 and len(n[1]) > 1 and not n[2]:
        return ("alt", [("lit", c) for c in n[1]])
    return n


def mutate(n):
    t = n[0]
    if t == "lit":
        return ("lit", rng.choice("abc"))
    if t == "set":
        return ("set", n[1], not n[2]) if rng.random() < 0.5 else ("set", "".join(sorted(set(n[1] + rng.choice("abcd")))), n[2])
    if t in ("cat", "alt"):
        kids = list(n[1])
        if not kids:
            return n
        i = rng.randrange(len(kids))
        kids[i] = mutate(kids[i])
        return (t, kids)
    if t in ("star", "plus", "opt"):
        return (rng.choice(["star", "plus", "opt"]), n[1]) if rng.random() < 0.5 else (t, mutate(n[1]))
    if t == "grp":
        return ("grp", mutate(n[1]))
    if t == "rep":
        return ("rep", n[1], n[2], n[3] + 1) if rng.random() < 0.5 else ("rep", mutate(n[1]), n[2], n[3])
    return n


def strings():
    out = [""]
    for n in range(1, MAXLEN + 1):
        out += ["".join(t) for t in itertools.product(ALPHA, repeat=n)]
    return out


STRS = strings()

JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = inp.pats.map(p => { let re; try { re = new RegExp('^(?:' + p + ')$'); } catch (e) { return null; }
  return inp.strs.map(s => re.test(s) ? 1 : 0); });
process.stdout.write(JSON.stringify(out));
"""


def js_tables(pats):
    r = subprocess.run(["node", "-e", JS], input=json.dumps({"pats": pats, "strs": STRS}), capture_output=True,
                       text=True, check=True, encoding="utf-8")
    return json.loads(r.stdout)


def py_table(p):
    try:
        rx = re.compile(p)
    except Exception:
        return None
    return [1 if rx.fullmatch(s) else 0 for s in STRS]


def hexs(p):
    return " ".join(f"{ord(c):X}" for c in p) if p else "E"


def main():
    pairs = []
    while len(pairs) < 350:
        a = gen(rng.randint(1, 4))
        r = rng.random()
        if r < 0.45:
            b = rewrite(a)
        elif r < 0.7:
            b = mutate(rewrite(a))
        else:
            b = gen(rng.randint(1, 4))
        pairs.append((render(a), render(b)))
    flat = sorted({p for pr in pairs for p in pr})
    js = dict(zip(flat, js_tables(flat)))
    rows = []
    for dialect in ("ecma", "python"):
        for pa, pb in pairs:
            ta = js[pa] if dialect == "ecma" else py_table(pa)
            tb = js[pb] if dialect == "ecma" else py_table(pb)
            if ta is None or tb is None:
                continue
            diff = next((i for i in range(len(STRS)) if ta[i] != tb[i]), None)
            rows.append(f"{dialect}\t{hexs(pa)}\t{hexs(pb)}\t{'-' if diff is None else hexs(STRS[diff])}")
    node = subprocess.run(["node", "-v"], capture_output=True, text=True).stdout.strip()
    hdr = f"# generated by oracle/gen_equiv_corpus.py; Python {sys.version.split()[0]}, Node {node}; columns: dialect, A, B, first difference\n"
    (root / "corpus" / "equiv_pairs.tsv").write_text(hdr + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    equal = sum(1 for r in rows if r.endswith("\t-"))
    print(len(rows), "rows,", equal, "with no difference up to length", MAXLEN)


main()

#!/usr/bin/env python3
"""Generate corpus/match_corpus.tsv from the REAL engines (RULE-13, layers L2/L3).

For each (set, dialect, flags, pattern) the engine decides full-match
membership of EVERY string up to a set-specific length over the set's symbols.
Row: set, dialect, flags, pattern as hex code points, membership bitmap as hex
bytes (string i = bit i, LSB first), or '-' when the engine rejects the
pattern. The Rust test enumerates strings in the same order (by length, then
lexicographically by symbol index) and must use the same SETS.
"""
import itertools
import json
import pathlib
import re
import subprocess
import sys
import warnings

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import engines  # noqa: E402

warnings.simplefilter("ignore")
root = pathlib.Path(__file__).resolve().parent.parent

# "gen" is a general alphabet. "edge" sits on the boundaries of \d \w \s and
# '.' (neighbours of 0-9, A-Z, _, a-z, NBSP, BOM, line terminators) so a wrong
# range end is visible.
SETS = {
    "gen": (["a", "b", "c", "é", "\n", "1", " ", "\U0001F600"], 4),
    "edge": (["0", "9", "/", ":", "_", "A", "@", "[", "z", "`", " ", "\r", " ", " ", "\u0085", "﻿"], 3),
}

PATTERNS = r"""
a
ab
a|b
(a|b)*
(a*b*)*
a+
a*
a?
a{2}
a{2,3}
a{2,}
a{0}
a{0,2}
(ab){1,2}
[ab]{2,3}
[ab][ab][ab]?
(a+)+
(a|ab)(c|bc)
a(bc|c)
(ab|a)(c|bc)
()
(|a)
a||b
.
.*
..
.+
\d
\d+
\D
\w+
\W
\s
\S+
[a-c]{2}
[^a]
[^a-c]*
[\d\s]
[\w-]
é
[é-ü]
😀
[😀]
.{2}
\n
a\nb
\x61
a
[\b]
x*y*z*
(?:a|b)+c
(a|b)(c|d)
((a))
a{1,3}?
a*?
(?:)
[a-c]
\t
\0
[^\n]
\s*a\s*
1|11|111
(1|11)*
(a{2}){2}
(a{1,2}){2}
a{3}b{2}
(a|b|c){3}
(ab|ba)*
((a|b)c)*
[abc]{0,3}1?
.*a.{2}
(.)(.)
[^]
[]
\cJ
\u{1F600}
(?P<n>a)b
a{,2}
(?s).
[\s\S]
[^\s]
\W+
(\w\s)+
b*a?
(a|b)*abb
(0|1)*
[ab]*c[ab]*
(ab)*(ba)*
a.c
a.*c
\D\d
[\d\D]
""".strip("\n").split("\n")

EDGE_PATTERNS = r"""
\d
\D
\w
\W
\s
\S
.
[\d]
[^\d]
[\w]
[\s]
[^\s]
[\W\d]
[0-9]
[A-Z_]
[/-:]
[@-[]
\d\w
\s.
.\S
[ \r]
\d+\s*
""".strip("\n").split("\n")

CONFIGS = [("ecma", ""), ("ecma", "u"), ("ecma", "s"), ("ecma", "us"), ("python", "a"), ("python", "as"),
           ("go", ""), ("go", "s"), ("rust", ""), ("rust", "s"), ("rust", "a"),
           ("pcre2", ""), ("pcre2", "s"), ("pcre2", "u"), ("pcre2", "us")]


ANCHOR_PATTERNS = r"""
^
$
^$
^a
a$
^a$
^a|b$
(^a|b)c
a(^b)?
.^
$.
^.
.$
^.*$
^a*$
\b
\B
\ba
a\b
\Ba
a\B
\ba\b
\bé
é\b
\w\b\w
\b\w+\b
\b\W
\W\b
\Ba\B
^\n
\n$
^\n$
.\n.
(?m)^a$
(?m)a$
(?m)^$
(?m)^.
(?m).$
(?-m)^a$
\Aa
a\z
a\Z
\Aa\z
\A
\z
\Z
a\Z\n
\<a
a\>
\b{start}a
\b{end}
(?=a)a
(?!a).
(?=ab)a.
a(?=b)
a(?=b)b
a(?!b)
a(?!b).?
(?=a)
(?!a)
(?=.)b
(?<=a)b
(?<!a)b
(?<=a)
(?<=ab)c
(?<!ab)c
(?<=a|bc)d
(?<=a)(?<=a)b
(?<!^)a
(?<=^)a
(?<=\b)a
(?<!\w)a
(a(?=b))*b
(a(?=b))+b
(?:a(?=b)|c)b
(?:(?=a)|b)c
(?:(?=a)|b)a
(?=a|b)[ab]
(?=(?=a)a)a
(?!(?!a)).
a(?=\n)
a(?=\n?$)
a(?=\n?\z)
(?=.*b)a
(?=.*b).*
(?!.*b).*
^(?=.*a)(?=.*b).*$
^(?!.*ab).*$
.*(?<=a)
.*(?<!a)
(?:^|b)a
(?:a|$)
(a|^)b
""".strip("\n").split("\n")

ANCHOR_CONFIGS = [("ecma", ""), ("ecma", "m"), ("ecma", "u"), ("python", "a"), ("python", "am"), ("python", ""),
                  ("go", ""), ("go", "m"), ("rust", ""), ("rust", "m"), ("rust", "a"),
                  ("pcre2", ""), ("pcre2", "m"), ("pcre2", "u"), ("pcre2", "um")]


def strings(symbols, maxlen):
    out = [""]
    for n in range(1, maxlen + 1):
        out += ["".join(t) for t in itertools.product(symbols, repeat=n)]
    return out


def to_hex_bytes(bits):
    b = bytearray((len(bits) + 7) // 8)
    for i, v in enumerate(bits):
        if v:
            b[i // 8] |= 1 << (i % 8)
    return b.hex()


JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
let re;
// Sticky match plus "no character follows": a full match even under the m flag.
try { re = new RegExp('(?:' + inp.p + ')(?![\\s\\S])', inp.f + 'y'); } catch (e) { process.stdout.write('null'); process.exit(0); }
process.stdout.write(JSON.stringify(inp.strs.map(s => { re.lastIndex = 0; return re.test(s) ? 1 : 0; })));
"""


def js_bits(p, flags, strs):
    r = subprocess.run(["node", "-e", JS], input=json.dumps({"p": p, "f": flags, "strs": strs}),
                       capture_output=True, text=True, check=True, encoding="utf-8")
    return json.loads(r.stdout)


def py_bits(p, flags, strs):
    f = 0
    if "a" in flags:
        f |= re.ASCII
    if "s" in flags:
        f |= re.DOTALL
    try:
        rx = re.compile(p, f)
    except Exception:
        return None
    return [1 if rx.fullmatch(s) else 0 for s in strs]


def hexs(p):
    return " ".join(f"{ord(c):X}" for c in p)


def main():
    rows = []
    for name, pats, configs in (("gen", PATTERNS, CONFIGS), ("edge", EDGE_PATTERNS, CONFIGS), ("gen", ANCHOR_PATTERNS, ANCHOR_CONFIGS)):
        symbols, maxlen = SETS[name]
        strs = strings(symbols, maxlen)
        for dialect, flags in configs:
            for p in pats:
                if dialect == "ecma":
                    bits = js_bits(p, flags, strs)
                elif dialect == "python":
                    bits = py_bits(p, flags, strs)
                else:
                    bits = engines.ENGINES[dialect]([{"p": p, "flags": flags, "strs": strs}])[0]
                rows.append(f"{name}\t{dialect}\t{flags}\t{hexs(p)}\t{'-' if bits is None else to_hex_bytes(bits)}")
    node = subprocess.run(["node", "-v"], capture_output=True, text=True).stdout.strip()
    hdr = f"# generated by oracle/gen_match_corpus.py; Python {sys.version.split()[0]}, Node {node}; columns: set, dialect, flags, pattern, bitmap\n"
    (root / "corpus" / "match_corpus.tsv").write_text(hdr + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print(len(rows), "rows")


main()

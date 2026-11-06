#!/usr/bin/env python3
"""Generate corpus/charset.tsv from the REAL engines (RULE-13).

For each (dialect, flags, one-character pattern) the engine decides, for EVERY
code point, whether the pattern fully matches that single character. The row
stores the matching code points as hex ranges. Code points that are unassigned
in Unicode 14.0 (general category Cn) are excluded from both sides of the
comparison, because engines ship different Unicode versions.

Row: dialect, flags, pattern (hex code points), ranges ("lo-hi lo ..." in hex)
     or '-' when the engine rejects the pattern.
ECMAScript without `u` is tested over UTF-16 code units 0..FFFF (including
lone surrogates), everything else over scalar values.
"""
import json
import pathlib
import re
import subprocess
import sys
import unicodedata
import warnings

warnings.simplefilter("ignore")
root = pathlib.Path(__file__).resolve().parent.parent

SHORTHANDS = [r"\d", r"\D", r"\w", r"\W", r"\s", r"\S", r"[\d\s]", r"[^\w]", r"[\w-]", r"[^\D]", r"[\s\S]", r"[^\s\S]",
              r"[\d-z]" ]

PROPS = [r"\p{Lu}", r"\p{L}", r"\p{Letter}", r"\p{gc=Lu}", r"\p{General_Category=Decimal_Number}", r"\p{Nd}",
         r"\p{Script=Greek}", r"\p{sc=Grek}", r"\p{scx=Greek}", r"\p{Script_Extensions=Latin}", r"\p{Alphabetic}",
         r"\p{Alpha}", r"\p{ASCII}", r"\p{Any}", r"\p{Assigned}", r"\P{L}", r"\p{Emoji}", r"\p{White_Space}",
         r"\p{Han}", r"\p{Script=Han}", r"\p{Foo}", r"\p{Lu", r"\p", r"\p{sc=Foo}", r"\p{ID_Start}", r"\p{Uppercase}",
         r"[\p{L}\d]", r"[^\p{L}]", r"[\p{Lu}\p{Nd}]", r"\p{Cn}", r"\p{Zs}", r"\p{Extended_Pictographic}",
         r"\p{Bidi_Mirrored}", r"\p{Script=Unknown}", r"\p{Lowercase_Letter}", r"\p{Cased_Letter}", r"\p{LC}"]

CASE_LITS = ["a", "A", "k", "K", "K", "s", "S", "ſ", "ß", "σ", "ς", "Σ", "µ", "μ",
             "Μ", "i", "I", "İ", "ı", "ǅ", "ǆ", "Ǆ", "ẞ", "é", "É", "ͅ",
             "ι", "ι", "Ω", "ω", "ÿ", "Ÿ", "ṡ", "ẛ", "z", "1", "ა", "Ა",
             "\U00010400", "\U00010428", "ǰ", "ŉ", "ﬀ", "ΐ", "ᾀ"]
CASE_CLASSES = [r"[a-z]", r"[A-Z]", r"[^a]", r"[^A-Z]", r"[a-zA-Z]", "[à-ÿ]", "[α-ω]", "[Ā-ſ]",
                r"[k-s]", r"[\w]", r"[\W]", r"[\wé]", "[^\\wé]", r"[0-9]", r"[^0-9]", "[K]", "[ſ]",
                "[σ]", "[aß]", r"[\d\w]", "[ẞ]", "[\\u0130]"]

ES_CONFIGS = [("ecma", ""), ("ecma", "u"), ("ecma", "i"), ("ecma", "iu")]
PY_CONFIGS = [("python", ""), ("python", "a"), ("python", "i"), ("python", "ia")]


def patterns_for(dialect, flags):
    pats = list(SHORTHANDS)
    if dialect == "ecma" and "u" in flags:
        pats += PROPS
    if "i" in flags:
        pats += [re.escape(c) if c in "\\^$.|?*+()[]{}" else c for c in CASE_LITS] + CASE_CLASSES
    return pats


def py_set(pattern, flags):
    f = 0
    if "a" in flags:
        f |= re.ASCII
    if "i" in flags:
        f |= re.IGNORECASE
    try:
        rx = re.compile(pattern, f)
    except Exception:
        return None
    out = []
    for c in range(0x110000):
        if 0xD800 <= c < 0xE000 or unicodedata.category(chr(c)) == "Cn":
            continue
        if rx.fullmatch(chr(c)):
            out.append(c)
    return out


JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const unassigned = new Set(inp.cn);
const res = inp.pats.map(p => {
  let re; try { re = new RegExp('^(?:' + p + ')$', inp.flags); } catch (e) { return null; }
  const out = [];
  if (inp.flags.includes('u')) {
    for (let c = 0; c <= 0x10FFFF; c++) {
      if (c >= 0xD800 && c < 0xE000) continue;
      if (unassigned.has(c)) continue;
      if (re.test(String.fromCodePoint(c))) out.push(c);
    }
  } else {
    for (let c = 0; c <= 0xFFFF; c++) {
      if (unassigned.has(c)) continue;
      if (re.test(String.fromCharCode(c))) out.push(c);
    }
  }
  return out;
});
process.stdout.write(JSON.stringify(res));
"""


def ranges_of(cps):
    out = []
    for c in cps:
        if out and out[-1][1] + 1 == c:
            out[-1][1] = c
        else:
            out.append([c, c])
    return " ".join(f"{a:X}" if a == b else f"{a:X}-{b:X}" for a, b in out)


def hexs(p):
    return " ".join(f"{ord(c):X}" for c in p)


def main():
    cn = [c for c in range(0x110000) if not (0xD800 <= c < 0xE000) and unicodedata.category(chr(c)) == "Cn"]
    rows = []
    for dialect, flags in ES_CONFIGS:
        pats = patterns_for(dialect, flags)
        r = subprocess.run(["node", "-e", JS], input=json.dumps({"pats": pats, "flags": flags, "cn": cn}),
                           capture_output=True, text=True, check=True, encoding="utf-8")
        for p, s in zip(pats, json.loads(r.stdout)):
            rows.append(f"{dialect}\t{flags}\t{hexs(p)}\t{'-' if s is None else ranges_of(s)}")
    for dialect, flags in PY_CONFIGS:
        for p in patterns_for(dialect, flags):
            s = py_set(p, flags)
            rows.append(f"{dialect}\t{flags}\t{hexs(p)}\t{'-' if s is None else ranges_of(s)}")
    node = subprocess.run(["node", "-v"], capture_output=True, text=True).stdout.strip()
    hdr = f"# generated by oracle/gen_charset_corpus.py; Python {sys.version.split()[0]}, Node {node}; Unicode 14.0 unassigned code points excluded; columns: dialect, flags, pattern, matching code points\n"
    (root / "corpus" / "charset.tsv").write_text(hdr + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print(len(rows), "rows")


main()

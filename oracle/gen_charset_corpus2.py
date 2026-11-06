#!/usr/bin/env python3
"""Generate corpus/charset_re2.tsv: for each one-character pattern, EVERY code
point that the real Go / Rust-regex / PCRE2 engine matches (RULE-13).
Row: dialect, flags, pattern (hex code points), ranges ("lo-hi lo ..." hex) or '-'
when the engine rejects the pattern. PCRE2 without `u` is tested on bytes 0..255.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import engines  # noqa: E402

root = pathlib.Path(__file__).resolve().parent.parent

COMMON = [r"\d", r"\D", r"\w", r"\W", r"\s", r"\S", r"[\d\s]", r"[^\w]", r"[\w-]", r"[^\D]", r"[\s\S]", r"[0-9]", r"[^0-9]",
          r"[a-z]", r"[^a-z]", r".", r"\x41", r"\x{1F600}", r"\a", r"\f", r"\v", r"\n", r"\.", r"[.]", r"[\\]", r"[a\-z]",
          r"[[:alpha:]]", r"[[:^alpha:]]", r"[[:word:]]", r"[[:upper:]]", r"[[:punct:]]", r"[[:space:]]", r"[[:blank:]]",
          r"[[:cntrl:]]", r"[[:graph:]]", r"[[:print:]]", r"[[:xdigit:]]", r"[[:ascii:]]", r"[[:digit:]]", r"[[:lower:]]",
          r"[[:alnum:]]", r"[^[:alpha:]]"]
GO_ONLY = [r"\101", r"\012", r"\0", r"\pL", r"\p{L}", r"\pN", r"\PL", r"\p{Greek}", r"\p{^Greek}", r"\p{Lu}", r"\p{Latin}",
           r"\p{Any}", r"\p{ASCII}", r"\p{Letter}", r"[\pL\d]", r"[^\pL]", r"\p{Han}", r"\p{Cn}", r"\p{LC}", r"\P{^L}",
           r"[\p{Lu}\p{Nd}]", r"\p{lu}", r"\Q.\E", r"\Qab\E"]
RUST_ONLY = [r"\pL", r"\p{L}", r"\pN", r"\PL", r"\p{Greek}", r"\p{Script=Greek}", r"\p{scx=Greek}", r"\p{Script_Extensions=Latin}",
             r"\p{Alphabetic}", r"\p{White_Space}", r"\p{gc=Lu}", r"\p{Emoji}", r"\p{Lu}", r"\p{Any}", r"\p{ASCII}", r"\p{Assigned}",
             r"[\pL\d]", r"[^\pL]", r"\p{Han}", r"\p{Cn}", r"\p{LC}", r"\p{lu}", r"\u{41}", r"\U00000041", r"A",
             r"[a-z&&[^aeiou]]", r"[\p{L}--\p{Lu}]", r"[[a-z][0-9]]", r"[a-z~~d-m]", r"[^a-z&&[^k]]", r"[\w&&\p{L}]",
             r"[[:alpha:]&&[:^upper:]]", r"[a-z--[k-m]]", r"[[^a]&&[^b]]", r"[\d--[5]]", r"[^[a-c]]", r"[a-c[x-z]]",
             r"\<", r"[\<]", r"[\x00-\x7F]", r"[^\x00-\x7F]", r"\x7F", r"[\--\/]"]
CASE_LITS = ["a", "A", "k", "K", "K", "s", "S", "ſ", "ß", "σ", "ς", "Σ", "µ", "μ",
             "Μ", "i", "I", "İ", "ı", "ǅ", "ǆ", "Ǆ", "ẞ", "é", "É", "ͅ",
             "ι", "ι", "Ω", "ω", "ÿ", "Ÿ", "z", "1", "\U00010400", "\U00010428", "ŉ"]
CASE_CLASSES = [r"[a-z]", r"[A-Z]", r"[^a]", r"[^A-Z]", r"[a-zA-Z]", "[à-ÿ]", "[α-ω]", r"[k-s]", r"\w", r"\W",
                r"[\wé]", "[^\\wé]", r"[0-9]", "[K]", "[ſ]", "[aß]", r"\d", r"\s", r"[[:upper:]]",
                r"[[:lower:]]", r"[[:alpha:]]", r"[[:^upper:]]"]
PCRE_ONLY = [r"\h", r"\H", r"\v", r"\V", r"\N", r"\e", r"\cA", r"\c[", r"\o{101}", r"\101", r"\0", r"\012", r"\x4", r"\x{41}", r"\xE9",
             r"\pL", r"\p{L}", r"\PL", r"\p{Lu}", r"\p{Greek}", r"\p{^Greek}", r"\p{L&}", r"\p{Any}", r"\p{Alphabetic}", r"\p{Han}", r"[\pL\d]",
             r"[^\pL]", r"\Q.\E", r"[\h]", r"[\v]", r"[\H]", r"[\N]", r"[\Q]\E]", r"[\b]", r"(?i)a", r"(?i:a)b", r"(?s).", r"(?s-i:a)", r"(?i)(?-i)a",
             r"[[:alpha:]]", r"[[:^alpha:]]", r"[[:word:]]", r"[[:upper:]]", r"[[:lower:]]", r"[[:alnum:]]", r"[[:digit:]]", r"[[:space:]]", r"[[:blank:]]",
             r"[[:cntrl:]]", r"[[:xdigit:]]", r"[[:ascii:]]", r"[[:punct:]]", r"[[:graph:]]", r"[[:print:]]", r"(?x) a", r"(?x)\ ", r"(?x)[ a]", r"\x{E9}",
             "é", "[é]", "é+"]
PCRE_UTF = [r"\x{100}", r"\x{1F600}", r"\pN", r"\p{Nd}", r"\p{Script=Greek}", r"\p{scx=Greek}", r"\p{Emoji}"]
CASE_RUST = [r"\p{Lu}", r"\p{Ll}", r"\p{L}", r"[\p{Lu}&&[^A]]", r"[a-z&&[^k]]", r"[[:upper:]&&[^A-C]]", r"\P{Lu}", r"[^\p{Lu}]"]
CASE_GO = [r"\p{Lu}", r"\p{Ll}", r"\p{L}", r"\P{Lu}", r"[^\p{Lu}]", r"\p{Greek}"]
RUST_FLAGS_INLINE = [r"(?i)a", r"(?i:a)b", r"(?i)k", r"(?-u)\w", r"(?-u)\d", r"(?-u)\s", r"(?-u)[a-z]", r"(?-u)(?i)k", r"(?-u)\xFF",
                     r"(?-u)[^a]", r"(?-u).", r"(?s).", r"(?s-i:a)", r"(?i)(?-i)a", r"(?-i)a", r"(?x) a", r"(?x)\ ", r"(?x)[ a]"]
GO_FLAGS_INLINE = [r"(?i)a", r"(?i:a)b", r"(?i)k", r"(?s).", r"(?s-i:a)", r"(?i)(?-i)a", r"(?U)a", r"(?i-s)a"]

CONFIGS = {
    "go": [("", COMMON + GO_ONLY + GO_FLAGS_INLINE), ("i", COMMON + CASE_LITS + CASE_CLASSES + CASE_GO), ("s", [r".", r"[^a]"])],
    "pcre2": [("", COMMON + PCRE_ONLY), ("i", COMMON + CASE_LITS + CASE_CLASSES + [r"\p{Lu}", r"\P{Lu}"]),
              ("u", COMMON + PCRE_ONLY + PCRE_UTF), ("ui", COMMON + CASE_LITS + CASE_CLASSES + [r"\p{Lu}", r"\P{Lu}", r"\p{Ll}"]),
              ("s", [r".", r"[^a]"])],
    "rust": [("", COMMON + RUST_ONLY + RUST_FLAGS_INLINE), ("i", COMMON + CASE_LITS + CASE_CLASSES + CASE_RUST),
             ("a", [r"\w", r"\d", r"\s", r"\b", r"[a-z]", r"[^a]", r".", r"\W", r"\p{L}", r"k"]), ("ai", [r"k", r"[a-z]", r"\w"]), ("s", [r".", r"[^a]"])],
}


def hexs(p):
    return " ".join(f"{ord(c):X}" for c in p)


def fmt(ranges):
    return " ".join(f"{a:X}" if a == b else f"{a:X}-{b:X}" for a, b in ranges)


def main():
    rows = []
    for dialect, cfgs in CONFIGS.items():
        for flags, pats in cfgs:
            pats = list(dict.fromkeys(pats))
            reqs = [{"p": p, "flags": flags, "strs": [], "charset": True} for p in pats]
            for p, res in zip(pats, engines.ENGINES[dialect](reqs)):
                rows.append(f"{dialect}\t{flags}\t{hexs(p)}\t{'-' if res is None else fmt(res)}")
    hdr = "# generated by oracle/gen_charset_corpus2.py (Go regexp, Rust regex crate); columns: dialect, flags, pattern, matching code points\n"
    (root / "corpus" / "charset_re2.tsv").write_text(hdr + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print(len(rows), "rows")


main()

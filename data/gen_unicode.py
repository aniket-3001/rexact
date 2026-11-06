#!/usr/bin/env python3
"""Generate crates/rexact-unicode/src/tables.rs from the pinned UCD files
(NFR-C04, RULE-20). Nothing in the output is typed by hand.

Inputs: data/ucd-14.0.0/*.txt (downloaded from unicode.org/Public/14.0.0/ucd)
        and, for Python-specific semantics, the Python 3.11 interpreter that
        ships Unicode 14.0.0 (checked at run time).

Usage: python data/gen_unicode.py [--check]   (--check fails if the committed
       file differs from a fresh generation: the drift check).
"""
import pathlib
import re
import sys
import unicodedata

root = pathlib.Path(__file__).resolve().parent.parent
ucd = root / "data" / "ucd-14.0.0"
out_path = root / "crates" / "rexact-unicode" / "src" / "tables.rs"
VERSION = "14.0.0"
MAXCP = 0x10FFFF

if unicodedata.unidata_version != VERSION:
    sys.exit(f"Python's Unicode data is {unicodedata.unidata_version}, expected {VERSION}")


def read(name):
    return (ucd / name).read_text(encoding="utf-8").splitlines()


def ranges_of(cps):
    """Sorted iterable of code points -> list of inclusive ranges."""
    out = []
    for c in cps:
        if out and out[-1][1] + 1 == c:
            out[-1][1] = c
        else:
            out.append([c, c])
    return [tuple(r) for r in out]


def parse_range(field):
    field = field.strip()
    if ".." in field:
        a, b = field.split("..")
        return int(a, 16), int(b, 16)
    return int(field, 16), int(field, 16)


# ------------------------------------------------------------ UnicodeData
gc = {}
lower_simple = {}
mirrored = set()
pending_first = None
for line in read("UnicodeData.txt"):
    f = line.split(";")
    cp, name, cat = int(f[0], 16), f[1], f[2]
    if name.endswith(", First>"):
        pending_first = cp
        continue
    lo = pending_first if name.endswith(", Last>") else cp
    if name.endswith(", Last>"):
        pending_first = None
    for c in range(lo, cp + 1):
        gc[c] = cat
    if f[13]:
        lower_simple[cp] = int(f[13], 16)
    if f[9] == "Y":
        mirrored.add(cp)
CATS = ["Cc", "Cf", "Cn", "Co", "Cs", "Ll", "Lm", "Lo", "Lt", "Lu", "Mc", "Me", "Mn", "Nd", "Nl", "No", "Pc", "Pd",
        "Pe", "Pf", "Pi", "Po", "Ps", "Sc", "Sk", "Sm", "So", "Zl", "Zp", "Zs"]
by_cat = {c: [] for c in CATS}
for c in range(MAXCP + 1):
    by_cat[gc.get(c, "Cn")].append(c)
assigned = {c for c in range(MAXCP + 1) if gc.get(c, "Cn") != "Cn"}

# cross-check against the interpreter's own Unicode database
for c in range(0x110000):
    if (0xD800 <= c < 0xE000):
        continue
    assert unicodedata.category(chr(c)) == gc.get(c, "Cn"), hex(c)

# --------------------------------------------------- property aliases
sc_alias = {}  # short -> long
sc_extra = {}  # long -> additional aliases
gc_alias = []  # (short, long, extras)
for line in read("PropertyValueAliases.txt"):
    line = line.split("#")[0].strip()
    if not line:
        continue
    f = [x.strip() for x in line.split(";")]
    if f[0] == "sc":
        sc_alias[f[1]] = f[2]
        sc_extra[f[2]] = f[3:]
    elif f[0] == "gc":
        gc_alias.append((f[1], f[2], f[3:]))
bin_alias = {}  # long -> [other names]
for line in read("PropertyAliases.txt"):
    line = line.split("#")[0].strip()
    if not line:
        continue
    f = [x.strip() for x in line.split(";")]
    if len(f) >= 2:
        bin_alias[f[1]] = [x for x in [f[0]] + f[2:] if x and x != f[1]]

# ------------------------------------------------------------- scripts
sc_of = {}
for line in read("Scripts.txt"):
    line = line.split("#")[0].strip()
    if not line:
        continue
    r, s = [x.strip() for x in line.split(";")]
    a, b = parse_range(r)
    for c in range(a, b + 1):
        sc_of[c] = s
scripts = {}
for c in range(MAXCP + 1):
    scripts.setdefault(sc_of.get(c, "Unknown"), []).append(c)
scx_of = {}
for line in read("ScriptExtensions.txt"):
    line = line.split("#")[0].strip()
    if not line:
        continue
    r, s = [x.strip() for x in line.split(";")]
    a, b = parse_range(r)
    names = [sc_alias.get(x, x) for x in s.split()]
    for c in range(a, b + 1):
        scx_of[c] = names
scx = {}
for c in range(MAXCP + 1):
    for s in scx_of.get(c, [sc_of.get(c, "Unknown")]):
        scx.setdefault(s, []).append(c)

# ---------------------------------------------------- binary properties
binary = {}
for fname in ("PropList.txt", "DerivedCoreProperties.txt", "emoji_emoji-data.txt"):
    for line in read(fname):
        line = line.split("#")[0].strip()
        if not line:
            continue
        r, p = [x.strip() for x in line.split(";")][:2]
        if fname == "DerivedCoreProperties.txt" and p in ("InCB", "Indic_Conjunct_Break"):
            continue
        a, b = parse_range(r)
        binary.setdefault(p, set()).update(range(a, b + 1))
# Properties that are not in the files above.
binary["ASCII"] = set(range(0x80))
binary["Any"] = set(range(MAXCP + 1))
binary["Assigned"] = assigned
binary["Bidi_Mirrored"] = mirrored
bin_names = sorted(binary)

# ------------------------------------------------------- case folding
simple_fold = {}
for line in read("CaseFolding.txt"):
    line = line.split("#")[0].strip()
    if not line:
        continue
    f = [x.strip() for x in line.split(";")]
    if f[1] in ("C", "S"):
        simple_fold[int(f[0], 16)] = int(f[2], 16)

# ECMAScript toUpperCase (single-character results only), Canonicalize in non-Unicode mode.
upper_single = {}
for c in range(0x110000):
    if 0xD800 <= c < 0xE000:
        continue
    u = chr(c).upper()
    if len(u) == 1 and ord(u) != c:
        upper_single[c] = ord(u)
# astral too (needed in Unicode mode for nothing, but harmless for completeness)

# ------------------------------------------------ Python semantics
import re as _re

py_digit = [c for c in range(MAXCP + 1) if chr(c).isdecimal()]
py_word = [c for c in range(MAXCP + 1) if chr(c).isalnum() or c == 0x5F]
py_space = [c for c in range(MAXCP + 1) if chr(c).isspace()]
# The interpreter's regex engine must agree with those str predicates.
for c in range(0x110000):
    if 0xD800 <= c < 0xE000:
        continue
    ch = chr(c)
    assert bool(_re.fullmatch(r"\d", ch)) == ch.isdecimal(), hex(c)
    assert bool(_re.fullmatch(r"\w", ch)) == (ch.isalnum() or ch == "_"), hex(c)
    assert bool(_re.fullmatch(r"\s", ch)) == ch.isspace(), hex(c)

# re.IGNORECASE equivalences, found by brute force over the cased characters.
cased = sorted(
    c
    for c in range(0x110000)
    if not (0xD800 <= c < 0xE000)
    and (chr(c).lower() != chr(c) or chr(c).upper() != chr(c) or chr(c).casefold() != chr(c) or chr(c).title() != chr(c))
)
cased_set = set(cased)


def py_lower(c):
    return lower_simple.get(c, c)


extra_keys = {}  # lower(p) -> set of additional keys
for p in cased:
    rx = _re.compile(_re.escape(chr(p)), _re.I)
    keys = {py_lower(d) for d in cased if rx.fullmatch(chr(d))}
    keys.add(py_lower(p))
    extra = keys - {py_lower(p)}
    if extra:
        extra_keys.setdefault(py_lower(p), set()).update(extra)
# Sanity: the model "x matches p iff lower(x) in keys(p)" must reproduce re.I exactly.
def model(p, d):
    k = {py_lower(p)} | extra_keys.get(py_lower(p), set())
    return py_lower(d) in k


for p in cased[:: max(1, len(cased) // 150)]:
    rx = _re.compile(_re.escape(chr(p)), _re.I)
    for d in cased:
        assert bool(rx.fullmatch(chr(d))) == model(p, d), (hex(p), hex(d))

# ------------------------------------------------------------- emission
def fmt_ranges(rs):
    return "&[" + ",".join(f"({a},{b})" for a, b in rs) + "]"


def emit_table(name, mapping):
    items = ",\n    ".join(f'("{k}", {fmt_ranges(ranges_of(sorted(v)))})' for k, v in mapping)
    return f"pub static {name}: &[(&str, &[(u32, u32)])] = &[\n    {items},\n];\n"


lines = []
lines.append("// @generated by data/gen_unicode.py from the Unicode 14.0.0 data files. DO NOT EDIT.\n")
lines.append("// Regenerate with `python data/gen_unicode.py`; `--check` fails on drift.\n")
lines.append("#![allow(clippy::all)]\n")
lines.append(f'/// The Unicode version of every table in this crate.\npub const UNICODE_VERSION: &str = "{VERSION}";\n')
lines.append(emit_table("GENERAL_CATEGORY", [(c, by_cat[c]) for c in CATS]))
lines.append(emit_table("SCRIPT", sorted(scripts.items())))
lines.append(emit_table("SCRIPT_EXTENSIONS", sorted(scx.items())))
lines.append(emit_table("BINARY", [(p, binary[p]) for p in bin_names]))
def pairs(items):
    return "&[" + ",".join(f'("{a}","{b}")' for a, b in items) + "]"


gc_pairs = []
for sh, lo, extra in gc_alias:
    for n in [sh, lo] + extra:
        gc_pairs.append((n, sh))
sc_pairs = []
for sh, lo in sorted(sc_alias.items()):
    for n in [lo, sh] + sc_extra.get(lo, []):
        sc_pairs.append((n, lo))
bin_pairs = []
for p in bin_names:
    for n in [p] + bin_alias.get(p, []):
        bin_pairs.append((n, p))
lines.append("pub static GC_ALIASES: &[(&str, &str)] = " + pairs(gc_pairs) + ";\n")
lines.append("pub static SCRIPT_ALIASES: &[(&str, &str)] = " + pairs(sc_pairs) + ";\n")
lines.append("pub static BINARY_ALIASES: &[(&str, &str)] = " + pairs(bin_pairs) + ";\n")
lines.append("pub static SIMPLE_FOLD: &[(u32, u32)] = &[" + ",".join(f"({k},{v})" for k, v in sorted(simple_fold.items())) + "];\n")
lines.append("pub static UPPER_SINGLE: &[(u32, u32)] = &[" + ",".join(f"({k},{v})" for k, v in sorted(upper_single.items())) + "];\n")
lines.append("pub static LOWER_SIMPLE: &[(u32, u32)] = &[" + ",".join(f"({k},{v})" for k, v in sorted(lower_simple.items())) + "];\n")
lines.append("pub static PY_LOWER_EXTRA: &[(u32, &[u32])] = &[" + ",".join(f"({k},&[{','.join(str(x) for x in sorted(v))}])" for k, v in sorted(extra_keys.items())) + "];\n")
lines.append("pub static PY_DIGIT: &[(u32, u32)] = " + fmt_ranges(ranges_of(py_digit)) + ";\n")
lines.append("pub static PY_WORD: &[(u32, u32)] = " + fmt_ranges(ranges_of(py_word)) + ";\n")
lines.append("pub static PY_SPACE: &[(u32, u32)] = " + fmt_ranges(ranges_of(py_space)) + ";\n")
text = "".join(lines)

if "--check" in sys.argv:
    if not out_path.exists() or out_path.read_text(encoding="utf-8") != text:
        sys.exit("DRIFT: crates/rexact-unicode/src/tables.rs differs from a fresh generation")
    print("unicode tables up to date")
else:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {out_path} ({len(text)//1024} KiB): {len(CATS)} categories, {len(scripts)} scripts, "
          f"{len(binary)} binary properties, {len(simple_fold)} simple folds, {len(extra_keys)} python case extras")

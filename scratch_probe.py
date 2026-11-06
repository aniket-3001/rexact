import re
import sys

sys.path.insert(0, "oracle")
import engines as e

src = open("crates/rexact-unicode/src/tables.rs", encoding="utf-8").read()
part = src.split("pub static BINARY:")[1].split("pub static GC_ALIASES")[0]
bins = re.findall(r'\("([A-Za-z_]+)", &\[\(', part)
extra = ["Cn", "LC", "L&", "Zzzz", "Unknown", "Latn", "Grek", "Qaai", "Inherited", "punct", "Punct", "Combining_Mark",
         "Lowercase_Letter", "lowercaseletter", "lowercase-letter", "Lo", "LO", "Common", "Zyyy", "any", "ascii", "Assigned",
         "assigned", "L", "l", "Lu", "lu", "Greek", "greek", "GREEK", "Old_Italic", "OldItalic", "old italic", "Nd", "Decimal_Number", "digit"]
names = bins + extra
reqs = [{"p": "\\p{" + n + "}", "flags": "", "strs": []} for n in names]
g = e.go(reqs)
r = e.rust(reqs)
p = e.pcre2(reqs)
print("GO accepts:", [n for n, x in zip(names, g) if x is not None])
print()
print("PCRE2 accepts:", [n for n, x in zip(names, p) if x is not None])
print()
print("RUST rejects:", [n for n, x in zip(names, r) if x is None])

#!/usr/bin/env python3
"""Claims registry check (docs/08 section 8). Fails if a claim has no test."""
import pathlib
import re
import sys
import tomllib

root = pathlib.Path(__file__).resolve().parent.parent
claims = tomllib.loads((root / "docs" / "claims.toml").read_text(encoding="utf-8"))["claim"]
sources = "\n".join(
    p.read_text(encoding="utf-8", errors="replace")
    for p in (root / "crates").rglob("*.rs")
)
bad = []
for c in claims:
    for key in ("id", "text", "test"):
        if not c.get(key):
            bad.append(f"{c.get('id', '?')}: missing '{key}'")
    if not re.search(r"\bfn\s+" + re.escape(c.get("test", "")) + r"\b", sources):
        bad.append(f"{c.get('id')}: test '{c.get('test')}' not found")
    if "number" in c and str(c["number"]) not in c["text"]:
        bad.append(f"{c['id']}: number {c['number']} not in claim text")
    if "number" in c and str(c.get("asserts")) != str(c["number"]):
        bad.append(f"{c['id']}: asserted value differs from documented number")
if bad:
    print("claims check FAILED:\n  " + "\n  ".join(bad))
    sys.exit(1)
print(f"claims check ok ({len(claims)} claims)")

#!/usr/bin/env python3
"""rexact-check must not depend on any other project crate (NFR-M01)."""
import pathlib
import sys
import tomllib

root = pathlib.Path(__file__).resolve().parent.parent
m = tomllib.loads((root / "crates" / "rexact-check" / "Cargo.toml").read_text(encoding="utf-8"))
deps = {}
for sec in ("dependencies", "dev-dependencies", "build-dependencies"):
    deps.update(m.get(sec, {}))
bad = [d for d in deps if d.startswith("rexact")]
if bad:
    print(f"independence check FAILED: rexact-check depends on {bad}")
    sys.exit(1)
print("independence check ok")

"""Uniform access to the reference engines used as test oracles (never part of
the product, RULE-18). Each function takes requests of the form
{"p": pattern, "flags": letters, "strs": [strings]} and returns, per request,
None when the engine rejects the pattern, else a list of 0/1 (whole-string
match) per string.

Engines: python (re), node (RegExp), go (regexp), rust (regex crate),
pcre2 (the C library, via the pcre2 crate). Missing engines raise
EngineUnavailable so callers can report them as skipped.
"""
import json
import pathlib
import re
import subprocess
import warnings

warnings.simplefilter("ignore")
ROOT = pathlib.Path(__file__).resolve().parent
RUST_BIN = ROOT / "rust-oracle" / "target" / "release" / "rexact-rust-oracle.exe"
RUST_BIN_ALT = ROOT / "rust-oracle" / "target" / "release" / "rexact-rust-oracle"
GO_BIN = ROOT / "go-oracle" / "go-oracle.exe"
GO_BIN_ALT = ROOT / "go-oracle" / "go-oracle"


class EngineUnavailable(Exception):
    pass


def _rust_bin():
    for p in (RUST_BIN, RUST_BIN_ALT):
        if p.exists():
            return p
    try:
        subprocess.run(["cargo", "build", "--release", "--manifest-path", str(ROOT / "rust-oracle" / "Cargo.toml")],
                       check=True, capture_output=True)
    except Exception as e:  # noqa: BLE001
        raise EngineUnavailable(f"rust/pcre2 oracle could not be built: {e}")
    return _rust_bin()


def _go_bin():
    for p in (GO_BIN, GO_BIN_ALT):
        if p.exists():
            return p
    try:
        subprocess.run(["go", "build", "-o", str(GO_BIN), "main.go"], cwd=ROOT / "go-oracle", check=True,
                       capture_output=True)
    except Exception as e:  # noqa: BLE001
        raise EngineUnavailable(f"go oracle could not be built: {e}")
    return _go_bin()


def _run(cmd, payload):
    r = subprocess.run(cmd, input=json.dumps(payload), capture_output=True, text=True, encoding="utf-8", check=True)
    return json.loads(r.stdout)


def rust(reqs):
    return _run([str(_rust_bin())], {"engine": "rust", "reqs": reqs})


def pcre2(reqs):
    return _run([str(_rust_bin())], {"engine": "pcre2", "reqs": reqs})


def go(reqs):
    return _run([str(_go_bin())], {"reqs": reqs})


def python(reqs):
    out = []
    for r in reqs:
        f = 0
        for c in r.get("flags", ""):
            f |= {"i": re.I, "m": re.M, "s": re.S, "x": re.X, "a": re.A}.get(c, 0)
        try:
            rx = re.compile(r["p"], f)
        except Exception:  # noqa: BLE001
            out.append(None)
            continue
        out.append([1 if rx.fullmatch(s) else 0 for s in r.get("strs", [])])
    return out


JS = r"""
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = inp.reqs.map(r => {
  let re; try { re = new RegExp('^(?:' + r.p + ')$', r.flags || ''); } catch (e) { return null; }
  return (r.strs || []).map(s => re.test(s) ? 1 : 0); });
process.stdout.write(JSON.stringify(out));
"""


def node(reqs):
    try:
        return _run(["node", "-e", JS], {"reqs": reqs})
    except FileNotFoundError:
        raise EngineUnavailable("node is not installed")


ENGINES = {"python": python, "ecma": node, "go": go, "rust": rust, "pcre2": pcre2}

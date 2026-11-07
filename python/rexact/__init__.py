"""Python bindings for Rexact.

A thin, dependency-free wrapper around the ``rexact`` command-line program: every
call runs ``rexact ... --format json`` and returns the parsed result, so the
answers are identical to the command line's (same engine, same evidence).

    >>> import rexact
    >>> rexact.equiv("(a|b)*", "(a*b*)*")["result"]          # doctest: +SKIP
    'EQUIVALENT'

The binary is found through the ``REXACT_BIN`` environment variable, then ``PATH``.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
from typing import Any, Dict, List, Optional

__all__ = [
    "RexactError", "binary", "run", "equiv", "compare", "subset", "disjoint", "witness",
    "redos", "match_diff", "dialects", "explain", "lint", "scan", "review", "batch",
]

__version__ = "0.2.0"


class RexactError(Exception):
    """Raised for usage errors, syntax errors and other failures (exit codes 3-6, 70)."""

    def __init__(self, code: str, message: str, detail: Optional[str] = None, exit_code: int = 0):
        super().__init__(f"{code}: {message}" + (f" ({detail})" if detail else ""))
        self.code = code
        self.message = message
        self.detail = detail
        self.exit_code = exit_code


def binary() -> str:
    """Path of the rexact executable."""
    p = os.environ.get("REXACT_BIN") or shutil.which("rexact")
    if not p:
        raise RexactError("RX-I001", "rexact executable not found", "set REXACT_BIN or put rexact on PATH")
    return p


def run(args: List[str], stdin: Optional[str] = None, timeout: Optional[float] = None) -> Dict[str, Any]:
    """Run ``rexact <args> --format json`` and return the parsed JSON document.

    Verdict exit codes 0, 1 and 2 are normal results (the verdict is in the document);
    anything else raises :class:`RexactError`.
    """
    proc = subprocess.run([binary(), *args, "--format", "json"], input=stdin, capture_output=True,
                          text=True, encoding="utf-8", timeout=timeout)
    try:
        doc = json.loads(proc.stdout)
    except ValueError:
        raise RexactError("RX-X001", "no JSON output", proc.stderr.strip()[:300], proc.returncode)
    if doc.get("verdict") == "error" or proc.returncode not in (0, 1, 2):
        e = doc.get("error", {})
        raise RexactError(e.get("code", "RX-X001"), e.get("message", "failed"), e.get("detail"), proc.returncode)
    doc["exit_code"] = proc.returncode
    return doc


def _opts(dialect: str = "ecma", flags: str = "", mode: Optional[str] = None, **extra: Any) -> List[str]:
    out = ["--dialect", dialect]
    if flags:
        out += ["--flags", flags]
    if mode:
        out += ["--mode", mode]
    for k, v in extra.items():
        if v is True:
            out.append("--" + k.replace("_", "-"))
        elif v not in (None, False):
            out += ["--" + k.replace("_", "-"), str(v)]
    return out


def equiv(a: str, b: str, **o: Any) -> Dict[str, Any]:
    """Are two patterns equivalent? ``result`` is EQUIVALENT, NOT_EQUIVALENT or UNKNOWN."""
    return run(["equiv", a, b, *_opts(**o)])


def compare(a: str, b: str, **o: Any) -> Dict[str, Any]:
    """Relationship of two patterns with a witness per region."""
    return run(["compare", a, b, *_opts(**o)])


def subset(a: str, b: str, **o: Any) -> Dict[str, Any]:
    """Is every string matched by ``a`` also matched by ``b``?"""
    return run(["subset", a, b, *_opts(**o)])


def disjoint(a: str, b: str, **o: Any) -> Dict[str, Any]:
    """Do the two patterns share no string?"""
    return run(["disjoint", a, b, *_opts(**o)])


def witness(a: str, **o: Any) -> Dict[str, Any]:
    """Shortest matching strings of a pattern."""
    return run(["witness", a, *_opts(**o)])


def redos(a: str, verify: bool = False, **o: Any) -> Dict[str, Any]:
    """Classify catastrophic backtracking; ``verify=True`` also times the installed engines."""
    return run(["redos", a, *_opts(**o), *(["--verify"] if verify else [])])


def match_diff(a: str, b: Optional[str] = None, **o: Any) -> Dict[str, Any]:
    """Find an input on which two engine behaviours report different match spans."""
    return run(["match-diff", a, *([b] if b is not None else []), *_opts(**o)])


def dialects(a: str, **o: Any) -> Dict[str, Any]:
    """How the same pattern text reads in every dialect."""
    return run(["dialects", a, *_opts(**o)])


def explain(a: str, **o: Any) -> Dict[str, Any]:
    """Plain-language description and automaton statistics."""
    return run(["explain", a, *_opts(**o)])


def lint(a: str, **o: Any) -> Dict[str, Any]:
    """Dialect pitfalls that do not change the language."""
    return run(["lint", a, *_opts(**o)])


def scan(path: str, policy: Optional[str] = None) -> Dict[str, Any]:
    """Report every regular expression in a source tree with its ReDoS class."""
    return run(["scan", path, *(["--policy", policy] if policy else [])])


def review(base: str, head: str, policy: Optional[str] = None) -> Dict[str, Any]:
    """Compare the patterns of two revisions, directories or files."""
    return run(["review", base, head, *(["--policy", policy] if policy else [])])


def batch(commands: List[str]) -> List[Dict[str, Any]]:
    """Run many command lines (as in ``rexact batch FILE``), one JSON result each."""
    import tempfile

    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False, encoding="utf-8") as f:
        f.write("\n".join(commands) + "\n")
        name = f.name
    try:
        proc = subprocess.run([binary(), "batch", name], capture_output=True, text=True, encoding="utf-8")
    finally:
        os.unlink(name)
    return [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]

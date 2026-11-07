import os
import pathlib
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))
for cand in (ROOT / "target" / "debug" / "rexact.exe", ROOT / "target" / "debug" / "rexact"):
    if cand.exists() and "REXACT_BIN" not in os.environ:
        os.environ["REXACT_BIN"] = str(cand)

import rexact  # noqa: E402


class Bindings(unittest.TestCase):
    def test_equiv_both_ways(self):
        self.assertEqual(rexact.equiv("(a|b)*", "(a*b*)*")["result"], "EQUIVALENT")
        r = rexact.equiv("(ab|a)(c|bc)", "a(bc|c)")
        self.assertEqual(r["result"], "NOT_EQUIVALENT")
        self.assertEqual(r["evidence"]["counterexample"]["escaped"], '"abbc"')

    def test_dialect_and_flags(self):
        self.assertEqual(rexact.equiv(r"\d+", "[0-9]+", dialect="go")["result"], "EQUIVALENT")
        self.assertEqual(rexact.equiv(r"\d+", "[0-9]+", dialect="rust", flags="u")["result"], "NOT_EQUIVALENT")

    def test_redos_and_match_diff(self):
        self.assertEqual(rexact.redos("(a+)+$")["result"], "EXPONENTIAL")
        self.assertEqual(rexact.match_diff("a|ab")["result"], "SPANS_DIFFER")

    def test_errors_are_exceptions(self):
        with self.assertRaises(rexact.RexactError) as cm:
            rexact.equiv("[", "a")
        self.assertEqual(cm.exception.code, "RX-P007")
        self.assertEqual(cm.exception.exit_code, 3)

    def test_batch(self):
        out = rexact.batch(["equiv a a", "equiv a b"])
        self.assertEqual([o["result"] for o in out], ["EQUIVALENT", "NOT_EQUIVALENT"])

    def test_scan(self):
        with tempfile.TemporaryDirectory() as d:
            pathlib.Path(d, "a.js").write_text("const r = /(a+)+$/;\n")
            self.assertEqual(rexact.scan(d)["result"], "FINDINGS")


if __name__ == "__main__":
    unittest.main()

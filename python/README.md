# rexact (Python)

Thin bindings over the `rexact` command-line program (install the binary from the
GitHub release and put it on `PATH`, or set `REXACT_BIN`).

```python
import rexact
rexact.equiv("(a|b)*", "(a*b*)*")["result"]      # 'EQUIVALENT'
rexact.redos("(a+)+$")["result"]                  # 'EXPONENTIAL'
rexact.match_diff("a|ab")["result"]               # 'SPANS_DIFFER'
```

Errors raise `rexact.RexactError` with the catalogue `code`.

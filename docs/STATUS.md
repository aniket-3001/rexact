# Implementation status

Verified by `scripts/gate.ps1` (fmt, clippy, Unicode drift, claims, independence, 231 tests) and CI on Linux, macOS and Windows.

## Done and tested
- Parsers for ECMAScript, Python, Go, Rust, PCRE2 (differentially tested against the real engines).
- Equivalence, comparison, subset/disjoint/empty/universal, witnesses, diff, simplify, dialect divergence, explain, trace, automaton export, lint, certificates checked by the independent `rexact-check`.
- ReDoS: classification, attack synthesis, simulator validated against engines, real-engine timing (Node, Python), budgets, proven repairs.
- `scan` and `review` (JS/TS, Python, Go, Rust, Java), policy file, SARIF/Markdown/JSON, git revisions.
- WebAssembly build with native/wasm byte parity, npm wrapper, offline playground (checked in headless Chrome, zero external requests), completions and man page, GitHub Action, pre-commit hook, release workflow.

## Known gaps (not done)
- `--cross-check`, `batch`, `repl` commands; `max_input_length` policy option; DOT/Mermaid/SVG are limited to what `automaton` already emits.
- Java is analysed as PCRE2 (approximation). Reference-engine timing needs Node/Python installed; Go/Rust/PCRE2 timing is not implemented.
- Playground lacks the automaton graph, dialect and explain/trace panes; accessibility was checked by construction (roles, focus styles, keyboard tabs), not with a screen reader.
- Equivalence of very large counted repetitions can return UNKNOWN (RX-L003) when the certificate would be too big to check independently.
- Not done: mutation-testing campaign, coverage report, benchmarks, cargo-fuzz targets (a seeded random test exists), npm publish, crates.io publish, release tags (the release workflow has never run successfully).

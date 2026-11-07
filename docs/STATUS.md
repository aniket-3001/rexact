# Implementation status

Verified by `scripts/gate.ps1` (fmt, clippy, Unicode drift, claims, independence, 241 tests) and CI on Linux, macOS and Windows.

## Done and tested
- Parsers for ECMAScript, Python, Go, Rust, PCRE2, differentially tested against the real engines.
- equiv, compare, subset/disjoint/empty/universal, witness, diff, simplify, dialects, explain, trace, automaton (dot/mermaid/svg/json), lint, redos (with repair), review, scan, batch, repl, check-cert, selftest, info, completions and man page.
- `--cross-check` against Node, Python, Go, Rust regex and PCRE2 (Go/Rust/PCRE2 via helper programs built from `oracle/`); `redos --verify` times all backtracking engines and shows the linear ones staying flat.
- Policy file including `max_input_length`; SARIF, Markdown, JSON, NDJSON output; GitHub Action, pre-commit hook, release workflow.
- WebAssembly build with native/wasm byte parity; npm package; offline playground with Equivalence, ReDoS, Compare, Dialects, Automaton, Explain & trace and Gallery panes. `scripts/a11y_check.js` checks the browser accessibility tree, keyboard-only operation, focus rings and zero third-party requests in headless Chrome.
- Coverage (cargo-llvm-cov, workspace): about 92% lines. Benchmarks: `crates/rexact-analysis/tests/bench.rs`.
- Fuzzing: four cargo-fuzz targets (`fuzz/`), run on Linux by `.github/workflows/fuzz.yml` (a 2-minute run per target passed). They cannot link on this Windows machine (no ASAN runtime).
- Mutation testing (cargo-mutants) of `rexact-check`: first run 141 caught / 158 missed; after adding fixture, tamper and syntax tests (and excluding two justified equivalent mutants in `.cargo/mutants.toml`) 237 caught / 94 missed / 6 timeouts / 32 unviable. The remaining misses are mostly position arithmetic in the checker's term/JSON parsers.

## Known gaps
- Mutation testing covers only `rexact-check`; many checker mutants are still missed.
- The error catalogue, syntax matrix and command reference are generated from the program's data (`rexact gendoc`, files in `docs/generated/`, drift-tested). The hand-written docs/07 and docs/13 remain as prose and are still cross-checked.
- Java is analysed as PCRE2 (approximation). Go/Rust/PCRE2 timing includes process start-up, which is subtracted.
- Release v0.1.0 is tagged; the release workflow ran and published binaries, wasm and checksums for Linux, macOS and Windows.
- Not published: npm and crates.io (needs your account credentials).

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

## Added in 0.2.0
- Java dialect (`-d java`), differentially tested against java.util.regex (1,416 rows incl. line terminators); Kotlin source extraction (uses the Java dialect); `--cross-check` against the JVM.
- `match-diff` (leftmost-first vs leftmost-longest spans, validated against Go's `regexp` and `Longest()`).
- Python bindings (`python/`, tested in the gate and CI); packaging metadata and licence files for all crates; npm package `rexact-regex`; `publish` workflow; see docs/PUBLISHING.md.

## Known gaps
- Mutation testing covers only `rexact-check`; many checker mutants are still missed.
- The error catalogue, syntax matrix and command reference are generated from the program's data (`rexact gendoc`, files in `docs/generated/`, drift-tested). The hand-written docs/07 and docs/13 remain as prose and are still cross-checked.
- Java: patterns are read as Unicode code points (lone surrogates are outside the model); nested classes, `&&`, `\b{..}` are rejected. The JDK memoises nested group loops, so the ReDoS models do not include Java (docs/09). Go/Rust/PCRE2 timing includes process start-up, which is subtracted.
- Release v0.1.0 is tagged; the release workflow ran and published binaries, wasm and checksums for Linux, macOS and Windows.
- Not published to crates.io, npm and PyPI: needs your account tokens (docs/PUBLISHING.md).
- M14 not done: counter-aware repetition (it needs a new term kind in the engine and a matching operator in the independent checker; the current expansion limit RX-L004 stays), table-driven fast path (the lazy DFA already caches transitions per class), extractors beyond Kotlin (C#, PHP, Ruby need dialects Rexact does not have).

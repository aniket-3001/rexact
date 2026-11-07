# Changelog

## 0.2.0
- Java dialect (`-d java`), differentially tested against `java.util.regex`; Kotlin source extraction.
- `match-diff`: shortest input on which leftmost-first and leftmost-longest (or two patterns) report different spans.
- `--cross-check`, `batch`, `repl`, `gendoc`; `max_input_length` in the policy file; `--format dot|mermaid|svg|ndjson`.
- Go, Rust `regex`, PCRE2 and Java reference engines for `--cross-check` and `redos --verify` (helper bundle in releases).
- Suggested, proven fixes in `scan` and `review` output.
- Playground panes for dialects, automaton, explain and trace; accessibility checks.
- WebAssembly build and npm package `rexact-regex`; Python bindings `rexact`; VS Code extension sources.
- Packaging metadata, licences, publish workflow; crates on crates.io.

## 0.1.0
- First release: parsers for ECMAScript, Python, Go, Rust and PCRE2; equivalence with certificates checked by an independent
  checker; comparison, witnesses, diff, simplify, dialect divergence, explain, trace, automaton export, lint; ReDoS analysis,
  attack synthesis, repair; `scan` and `review` with policy, SARIF and Markdown; WebAssembly playground; GitHub Action and hooks.

# 11 · Delivery plan

The plan is ordered by dependency and by value. Each milestone ends with an exit check that is run, not asserted. No milestone depends on a later one; the product is usable and verifiable after every one.

## 1. Repository layout
```
rexact/
  Cargo.toml                 workspace
  crates/
    rexact-syntax/           dialect parsers, flags, support-matrix data
    rexact-core/             classes, terms, derivatives, automata, matching
    rexact-analysis/         equiv, compare, witness, diff, simplify, dialects, redos, repair
    rexact-print/            term → pattern text per dialect
    rexact-extract/          literal extraction per source language
    rexact-review/           pairing, classification, policy
    rexact-report/           output formats and schemas
    rexact-check/            independent certificate and witness checker (no project dependencies)
    rexact-engines/          isolated reference-engine runner
    rexact-cli/              command line
    rexact-wasm/             WebAssembly bindings
  web/                       playground (TypeScript, no framework)
  oracle/                    independent reference scripts (Python, Node, Go, PCRE2)
  corpus/                    known-answer pairs, ReDoS corpus, source fixtures
  data/                      pinned Unicode data and generation scripts
  fuzz/                      fuzz targets and committed corpora
  docs/                      this documentation; claims.toml
  action/                    GitHub Action
  Makefile                   test, test-full, oracle, fuzz, mutate, bench, claims
```

## 2. Milestones

| # | Milestone | Content | Exit check |
|---|---|---|---|
| M0 | Foundations | Workspace, lint and format gates, error catalogue as data, limits manager, claims-registry script, CI skeleton | `make test` runs and fails on a seeded defect |
| M1 | Syntax | `rexact-syntax` for `ecma` and `python` including flags, classes, quantifiers, groups; error positions; support-matrix data and generator | Parser corpus passes; every unsupported element yields its code |
| M2 | Core engine | Symbol classes, terms, derivatives, matching, minimisation, fingerprint | Matching agrees with reference engines on the enumeration corpus |
| M3 | Evidence | Independent checker, certificates, witness re-check, enumeration oracle, differential test harness | Corrupted evidence is rejected; random differential test passes at full counts |
| M4 | Decisions | `equiv`, `compare`, `subset`, `disjoint`, `empty`, `universal`, shortlex witnesses | Known-answer corpus green; shortest-witness property verified |
| M5 | Remaining dialects | `go`, `rust`, `pcre2` parsers; per-dialect semantics; alphabet modes; Unicode data and case folding | Dialect corpus green against each reference engine |
| M6 | Assertions and lookaround | Anchors, multiline, word boundary, restricted lookaround | Anchor and boundary corpus green in full and search modes |
| M7 | Analyses | `diff`, `simplify`, printer, `witness` variants, `dialects`, `explain`, `trace`, `automaton`, `lint` | Printer round-trip property and simplification proofs green |
| M8 | ReDoS | Ambiguity analysis, classification, attack synthesis, step simulator, `--verify`, budgets | Classification corpus and growth-fit tests green on real engines |
| M9 | Repair | Rewrite rules, synthesis, proof of equivalence, strict improvement | Every offered repair proven and better; no repair is offered for patterns with none |
| M10 | Review and scan | Extractors, pairing, classification, policy, SARIF, Markdown, ignore handling | Synthetic repository scenario green |
| M11 | Interfaces | Library docs and examples, WebAssembly, npm package, playground, REPL, completions | Parity of native and WebAssembly on the corpus; playground tests green |
| M12 | Integration | GitHub Action, pre-commit hook, packaging, installers, checksums | A fresh pull request scenario runs end to end |
| M13 | Hardening | Fuzzing campaigns, mutation testing to threshold, coverage floors, benchmark baselines, documentation claims complete | Release gate in the [verification plan](08-verification-plan.md) |
| M14 | Optional extensions | Counter-aware repetition, table-driven fast path, `match-diff`, Python bindings, further extractors | Each extension passes the same corpus with identical results |

## 3. Definition of done (per requirement)
A requirement is done when: it is implemented; each applicable verification layer has a passing test that cites the requirement identifier; documentation generated from the program's data describes it; its errors are in the catalogue with tests; and, if user-visible, it appears in the acceptance scenarios.

## 4. Quality gates on every change
Formatting, lint with warnings as errors, unit and integration tests, error-catalogue consistency check, claims check, and a fresh-build check of the documented commands.

## 5. Risk register
| Risk | Effect | Mitigation |
|---|---|---|
| State explosion on large counted repetition or many classes | Unknown verdicts on realistic patterns | Counter-aware representation (M14), clear limits, class-count minimisation |
| Dialect semantics subtleties (case folding, line terminators, word definitions) | Divergence from reference engines | Per-dialect test tables derived from each reference engine, not from documentation |
| Engine optimisations change real backtracking cost | Predicted growth differs from measured | Label predictions; `--verify` measures; model documented per engine |
| Lookaround complexity | Incorrect or slow handling | Restrict to regular bodies, nesting limit, extensive differential tests, reject outside |
| Unicode data size and drift | Large binary, wrong version | Compact range tables, pinned and generated data, drift check |
| Reference engines unavailable on a machine | Reduced assurance | Skipped engines are listed in every run; release gate requires none skipped |
| Scope too wide to finish | Incomplete features | Priority order MUST then SHOULD then COULD; milestones deliver value incrementally |
| Playground performance on large automata | Unresponsive page | Worker thread, truncation notice, limits identical to native |

## 6. Suggested order of dependency for a small team
- **Engine track:** M1 → M2 → M3 → M4 → M6 → M7 → M8 → M9.
- **Surface track (starts once M4 exists):** M10 → M11 → M12.
- **Assurance track (continuous from M2):** enumeration oracle, corpora, fuzz targets, mutation runs, claims registry.

# 05 · Architecture

## 1. Technology stack
| Concern | Choice | Reason |
|---|---|---|
| Core language | Rust, stable toolchain, `#![forbid(unsafe_code)]` in all crates except an isolated, justified exception crate if ever needed | Memory safety, no runtime, compiles to WebAssembly and to a single binary |
| Parsing | Hand-written recursive-descent parsers, one per dialect | Exact error positions, dialect-specific rules, no generator magic |
| Big integers / sets | Standard library plus a small interval-set type owned by the project | Character classes are sets of ranges; no external dependency needed |
| CLI | `clap` for arguments, `serde`/`serde_json` for output | Standard, small, well maintained |
| Parallelism (scan) | `rayon` | Deterministic output is restored by sorting |
| WebAssembly | `wasm-bindgen`, `wasm-pack`; the playground is plain TypeScript with no framework | Small payload, no supply-chain surface |
| Property tests | `proptest` | Shrinking counterexamples |
| Fuzzing | `cargo-fuzz` | Coverage-guided input generation |
| Mutation testing | `cargo-mutants` | Measures whether tests detect wrong code |
| Coverage | `cargo-llvm-cov` | Line and branch coverage reports |
| Reference engines (tests only) | Python `re`, Node `RegExp`, Go `regexp`, Rust `regex`, PCRE2 | Independent oracles; never linked into the product |
| Reference language models (tests only) | Python scripts that enumerate strings and call the engines | Independent of the Rust code |

## 2. Component overview

```
              ┌────────────┐    ┌──────────────┐
  pattern ───▶│ rexact-    │───▶│ rexact-core  │──┬──▶ rexact-analysis ──▶ results
  + dialect   │ syntax     │AST │ (derivatives,│  │      (equiv, diff, witness,
              │ (parsers)  │    │  classes,    │  │       simplify, dialects,
              └────────────┘    │  automata)   │  │       redos, repair)
                                └──────────────┘  │
   source files ─▶ rexact-extract ─▶ patterns ────┤
                                                  ├──▶ rexact-print  (back to dialect text)
                                                  ├──▶ rexact-report (text, JSON, SARIF, md, DOT, SVG)
                                                  └──▶ evidence ─▶ rexact-check (independent)
```

| Component | Responsibility | Depends on |
|---|---|---|
| `rexact-syntax` | Dialect parsers; flags; support matrix data; error positions | none |
| `rexact-core` | Symbol classes, extended-regex terms, derivatives, automata, minimisation, canonical form, matching | syntax |
| `rexact-analysis` | Equivalence, relations, witnesses, difference synthesis, simplification, dialect divergence, explanation, trace, ambiguity analysis, attack synthesis, step simulator, repair, budgets | core |
| `rexact-print` | Print terms as patterns in a chosen dialect, with round-trip guarantees | core |
| `rexact-extract` | Locate and decode regex literals in source files | none |
| `rexact-review` | Pairing, classification of changes, policy evaluation | analysis, extract |
| `rexact-report` | All output formats and the JSON/SARIF schemas | analysis |
| `rexact-check` | **Independent checker** for certificates and witnesses. Own term type, own derivative code, own matcher. | **none** |
| `rexact-engines` | Runs reference engines as isolated child processes for `--verify` and `--cross-check` | none |
| `rexact-cli` | Command-line interface, configuration, exit codes | all of the above |
| `rexact-wasm` | WebAssembly bindings | analysis, print, report |
| `web/` | Playground | `rexact-wasm` |
| `oracle/` (tests) | Reference scripts for Python, Node, Go and PCRE2 | none |

**Independence rule.** `rexact-check` must not import any other project crate. It consumes a documented serialisation and implements its own derivatives and matcher in a deliberately simple, unoptimised style, so a bug in the engine cannot also appear in the checker.

## 3. Core data model

- **Alphabet.** An alphabet mode (Unicode scalars, UTF-16 units, bytes) determines the universe. Characters are grouped into **symbol classes** by refining every class that appears in a pattern into the coarsest partition that no pattern distinguishes. Derivatives are computed per class, not per character.
- **Term.** `Empty | Epsilon | Class(set) | Concat | Union | Star | Inter | Not | Assertion(kind)`. Smart constructors keep terms normalised: unions are flattened, sorted and de-duplicated; `Empty` and `Epsilon` are absorbed; `Star(Star(x)) = Star(x)`; intersections and complements are simplified where exact.
- **Assertions.** Start/end anchors, line anchors and word boundaries depend on neighbouring characters. They are handled by carrying a one-character context (previous class kind) in the derivative state, so the construction stays exact and finite.
- **Lookaround.** Lookahead of a regular body is compiled to an intersection at the point of use; lookbehind of a regular body is compiled using reversed derivatives or an equivalent context filter. Nesting depth and body size are limited.
- **Counted repetition.** `x{n,m}` expands to a bounded structure; beyond the expansion limit the tool reports `RX-L004`. A counter-aware representation is a later optimisation and must produce identical results.

## 4. Key algorithms

1. **Derivative automaton.** Starting from the term, compute `d(term, class)` for each class, normalise, intern, and continue until no new terms appear or a limit is hit. States are interned terms; acceptance is `nullable(term)` under the end-of-input context.
2. **Equivalence.** Explore the product of two derivative automata breadth-first from the pair of start terms. The first pair with differing acceptance yields the counterexample; because exploration is breadth-first and classes are ordered by smallest code point, the first witness is the shortest and, among equals, the smallest in code-point order. If exploration closes, the explored pair set is the certificate.
3. **Minimisation and fingerprint.** Partition refinement over the explored automaton, renumber states in a canonical order, hash the transition table and class partition.
4. **Difference synthesis.** Build the automaton for `A ∩ ¬B`, then recover a pattern by state elimination with simplification at each step, under a size cap.
5. **Witness generation.** Shortlex enumeration by breadth-first search over the minimal automaton; random sampling by counting accepted strings per length (dynamic programming) and sampling uniformly; near-miss strings by single-edit perturbation of accepted strings followed by an acceptance test.
6. **Ambiguity analysis.** Build a position (Glushkov) automaton that preserves the engine's choice order. Exponential ambiguity is present if some state can reach itself along a word in two distinct ways; polynomial ambiguity of degree *d* corresponds to a chain of *d+1* distinct state-pair loops over a common word. Both are detected as strongly connected components in the product of the automaton with itself (two copies for exponential, three for the polynomial chain). The loop words give the pump; a shortest path from the start gives the prefix, and a path to a failing exit gives the suffix.
7. **Step simulator.** A backtracking matcher instrumented to count steps, following the engine model's rules (greedy and lazy quantifiers, alternation order, and the documented optimisations of each engine). Used to predict growth and compared against measured engine times.
8. **Repair.** Candidate rewrites come from a rule set (merging nested quantifiers, factoring alternation prefixes, making loops deterministic by character-class partition) and from automaton-to-pattern synthesis. Each candidate is proven equivalent by algorithm 2 and re-classified by algorithm 6; only strictly better candidates are offered.
9. **Dialect divergence.** Parse the same text under each dialect, build languages, and run algorithm 2 pairwise. The cause is attributed by re-running with one semantic switch at a time (digit definition, word definition, newline handling, case folding, end-anchor rule, alphabet mode).
10. **Review.** Pair patterns, run algorithm 2 on each pair, then classify: equal → `EQUIVALENT`; A∩¬B empty → `WIDENED`; B∩¬A empty → `NARROWED`; otherwise `DIFFERENT`; risk class transitions yield `NEW_RISK` or `FIXED_RISK`.

## 5. Evidence formats
- **Certificate.** JSON with: format version, alphabet mode and class partition, the two start terms in a documented canonical serialisation, and the list of derivative pairs reached. The checker recomputes each pair's derivatives for every class, confirms each result is in the list, and confirms acceptance agrees on every pair.
- **Witness.** The string as code points, its escaped display form, and which side accepts it. Verified by the independent matcher before output.
- **Attack record.** Prefix, pump, suffix, engine model, predicted steps for several repeat counts, and, when verified, measured times.

## 6. Limits manager
A single object carries all limits, is passed explicitly to every computation, and records which limit stopped a run. Time is checked cooperatively at loop boundaries; memory is estimated from interned-term and table sizes.

## 7. Playground design
- The analysis runs in a web worker; the main thread renders results.
- All state (patterns, dialects, flags, mode, selected tab) is encoded into the URL fragment so a link reproduces a session.
- The step-growth chart is drawn from the simulator's predicted counts and, where the browser's own engine is the target, from timed runs with a visible time cap.

## 8. Error handling
All fallible functions return a typed error enum whose variants correspond one-to-one to the codes in the [error catalogue](07-error-catalogue.md). The command line maps errors to exit codes; the library never prints.

## 9. Concurrency
Scanning and batch evaluation use a thread pool. Per-item results are collected and sorted by input order before output. Each worker owns its caches; there is no shared mutable state in the analysis.

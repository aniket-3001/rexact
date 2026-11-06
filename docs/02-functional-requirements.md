# 02 · Functional requirements

Priority: **M** = MUST, **S** = SHOULD, **C** = COULD. Identifiers are stable and are referenced by the verification plan and the acceptance matrix.

## A. Pattern input and dialects

| ID | P | Requirement |
|---|---|---|
| FR-A01 | M | Accept patterns as command-line arguments, from files (one per line, or whole file as one pattern), from standard input, and as strings through the library. |
| FR-A02 | M | Support the dialects `ecma`, `python`, `go`, `rust` and `pcre2`. Each pattern, and each side of a comparison, may use a different dialect. |
| FR-A03 | M | Support dialect flags: case-insensitive, multiline, dot-matches-newline, Unicode, extended/verbose (with comments and whitespace), and ASCII-only where the dialect defines it. Flags are accepted inline, via options, and in `/body/flags` literal form. |
| FR-A04 | M | Parse every syntax element marked Supported or Restricted in the [support matrix](13-syntax-support-matrix.md) according to the chosen dialect's rules, including its escape sequences, class syntax, quantifier syntax and group syntax. |
| FR-A05 | M | For every element marked Unsupported, fail with a dedicated error code that names the feature, its source position and the reason it is not supported (FR-A12). |
| FR-A06 | M | Parse errors use the chosen dialect's own wording where practical, with the line, column and a caret under the offending character. |
| FR-A07 | M | Support three alphabet modes: Unicode scalar values (default), UTF-16 code units (the ECMAScript behaviour without the Unicode flag), and bytes. The mode is reported with every result. |
| FR-A08 | M | Pin the Unicode version used for properties, case folding and category tables; report it in `--version` output and in JSON results. |
| FR-A09 | M | Support Unicode general categories, scripts and common binary properties through the dialect's property syntax, and the dialect-specific definitions of `\d`, `\w`, `\s` and word boundaries. |
| FR-A10 | M | Support simple case folding in all dialects that define it, and full case folding where a dialect defines it. Differences are documented and tested. |
| FR-A11 | M | Support two matching modes: **full** (the pattern must match the entire input) and **search** (the pattern may match any substring). Anchors are interpreted per dialect in both modes. |
| FR-A12 | M | Reject unsupported constructs: backreferences, recursion and subroutine calls, conditionals, atomic groups, possessive quantifiers, callouts, embedded code, and lookaround forms outside the restrictions in the matrix. Each has its own error code. |
| FR-A13 | S | Accept patterns embedded in source text via a marker (`--literal`, or a named extractor) without manual unescaping. |
| FR-A14 | S | Provide a `lint` command listing dialect pitfalls in a pattern that do not change its language (for example, an unescaped dot, a class that contains a range spanning unintended characters, redundant groups). |

## B. Language engine

| ID | P | Requirement |
|---|---|---|
| FR-B01 | M | Represent patterns as extended regular expressions supporting union, concatenation, Kleene star, intersection and complement, normalised by associativity, commutativity and idempotence so that equal expressions have one representation. |
| FR-B02 | M | Compute derivatives over symbol classes: the alphabet is partitioned into the minimum set of classes that the pattern distinguishes, so Unicode patterns do not enumerate individual characters. |
| FR-B03 | M | Build deterministic automata on demand by exploring derivatives, with configurable state, time and memory limits. |
| FR-B04 | M | Minimise automata and expose a canonical form and a stable **language fingerprint**: two patterns have the same fingerprint if and only if their languages are equal under the same alphabet mode. |
| FR-B05 | M | Match in time linear in the input length per pattern after construction, with transitions cached. No input may cause super-linear matching. |
| FR-B06 | M | Handle counted repetition `{n,m}` without unbounded expansion: expand up to a configurable bound, and report a limit error beyond it rather than exhausting memory. |
| FR-B07 | M | Support zero-width assertions: start and end of input, start and end of line (multiline), end before trailing newline (per dialect), word boundary and non-boundary. |
| FR-B08 | S | Support lookahead and lookbehind whose bodies are regular and, for lookbehind, bounded or regular per the matrix. Nesting is limited by a configurable depth. |
| FR-B09 | S | Provide a leftmost-first reference matcher that reproduces the span reported by backtracking dialects, used for span-difference analysis (FR-C10) and for engine cross-checks. |
| FR-B10 | C | Provide a bit-parallel or table-driven fast path for large inputs, with identical results to the reference path. |

## C. Analyses

| ID | P | Requirement |
|---|---|---|
| FR-C01 | M | **Equivalence** (`equiv`). Return one of: `EQUIVALENT` with a certificate, `NOT_EQUIVALENT` with a shortest counterexample (shortest by length, then by code-point order) and the side that accepts it, or `UNKNOWN` with the reason and the limit that was hit. |
| FR-C02 | M | **Relationship** (`compare`). Classify two patterns as equal, A strictly contained in B, B strictly contained in A, overlapping, or disjoint, with a witness for each non-empty region (A only, B only, both). |
| FR-C03 | M | **Decision queries**: `subset`, `disjoint`, `empty`, `universal`, each with the same three-valued verdict and evidence. |
| FR-C04 | M | **Witnesses** (`witness`). Produce the shortest matching string, the k shortest in order, seeded uniform random strings of a given length, shortest non-matching strings, and one-edit-away strings (a matching string with one insertion, deletion or substitution that makes it fail, and the reverse). |
| FR-C05 | M | **Difference synthesis** (`diff`). Produce example strings for A minus B and B minus A, and a synthesised pattern for each, subject to a size cap with the cap reported when hit. |
| FR-C06 | M | **Simplification** (`simplify`). Produce a smaller or more readable equivalent pattern in a chosen dialect, with the equivalence proven by FR-C01 before it is shown. If no improvement is found, say so. |
| FR-C07 | M | **Dialect divergence** (`dialects`). Interpret one pattern text under every dialect and flag combination requested, compare the resulting languages pairwise, and list each divergence with the shortest distinguishing input and the cause (for example, `\d` Unicode versus ASCII). |
| FR-C08 | M | **Explain** (`explain`). Produce a structured plain-language description, a token table, and the automaton statistics (states, classes, minimal states). |
| FR-C09 | M | **Trace** (`trace`). For one input, show each derivative step and the point of acceptance or failure. |
| FR-C10 | C | **Span difference** (`match-diff`). Find an input on which two engine behaviours (for example leftmost-first versus leftmost-longest) report different match spans, by bounded search over witnesses with reference matchers. |
| FR-C11 | M | **Automaton export** in DOT, Mermaid, SVG and JSON, with a state cap and a note when the picture is truncated. |
| FR-C12 | S | **Set expressions.** Allow comparing combinations such as `A & !B` and `(A | B)` directly from the command line without writing the combined pattern. |
| FR-C13 | S | **Batch mode.** Evaluate many queries from a file, one result per line, in a single run, reusing caches. |
| FR-C14 | S | **Redundancy report.** Within a list of patterns, report patterns whose language is contained in another's or equal to another's. |

## D. Denial-of-service analysis

| ID | P | Requirement |
|---|---|---|
| FR-D01 | M | Model engines: `backtracking-ecma`, `backtracking-python`, `backtracking-pcre2` (superlinear-capable) and `go`, `rust`, `re2` (guaranteed linear, reported as immune with the reason). |
| FR-D02 | M | Detect exponential and polynomial backtracking by ambiguity analysis of the pattern's automaton, per engine model, in both full and search modes. |
| FR-D03 | M | Classify each pattern as `LINEAR`, `POLYNOMIAL(degree)`, `EXPONENTIAL` or `UNKNOWN`, with the degree for polynomial cases. |
| FR-D04 | M | Identify the vulnerable sub-expression and highlight its span in the original text. |
| FR-D05 | M | Synthesise an attack input of the form prefix, repeated pump, suffix, using the shortest pump and shortest prefix and suffix that trigger the behaviour. |
| FR-D06 | M | Predict backtracking step counts for a series of repeat counts using a step-counting simulator, and report the growth class. |
| FR-D07 | M | With `--verify`, run the attack input in the real engine in an isolated subprocess with a timeout, and report measured times alongside predicted growth. Skipped engines are listed, not silently dropped. |
| FR-D08 | M | **Budget analysis.** Given a maximum input length and a step budget, report whether the worst case fits. |
| FR-D09 | M | **Repair.** Propose ranked rewrites that are proven equivalent (FR-C01) and fall in a strictly better class for the target engine. Offer dialect-specific constructs only when the equivalence still holds for the intended matching mode, and flag any change to reported spans. If no repair is found, say so and explain. |
| FR-D10 | S | Report the first input length at which the predicted cost exceeds a user-supplied budget, as a threshold for input-length limits. |
| FR-D11 | C | Emit a hardened wrapper recommendation (input-length cap, timeout, linear engine) when no equivalent repair exists. |

## E. Change review and scanning

| ID | P | Requirement |
|---|---|---|
| FR-E01 | M | **Revision comparison** (`review`). Given two revisions, two directories or two files, find regex literals that changed, pair them, and classify each change as `EQUIVALENT`, `WIDENED`, `NARROWED`, `DIFFERENT`, `NEW_RISK`, `FIXED_RISK`, `ADDED` or `REMOVED`, with example inputs for non-equivalent changes. |
| FR-E02 | M | Extract patterns from JavaScript, TypeScript, Python, Go, Rust and Java sources, including literal syntax and constructor calls, resolving simple string concatenation and raw/verbatim strings, and reporting the source location of each. |
| FR-E03 | M | Pair changed patterns by location and similarity; allow explicit pairing with an annotation comment. |
| FR-E04 | M | **Scan** (`scan`). Walk a source tree and report every extracted pattern with its dialect, class, and finding, ranked by severity, respecting ignore files. |
| FR-E05 | M | A **policy file** controls the maximum allowed risk class, the maximum input length assumed, which change classes are permitted per path, and ignore entries that require a written reason. |
| FR-E06 | M | Emit SARIF, Markdown suitable for a pull-request comment, JSON and plain text. |
| FR-E07 | M | Provide a GitHub Action and a pre-commit hook with documented inputs and outputs, plus instructions for other CI systems. |
| FR-E08 | S | Patterns that cannot be resolved statically (built from variables) are listed as `UNRESOLVED` with their location, never skipped silently. |
| FR-E09 | S | Detect and report the dialect from the file type and call, overridable by configuration. |

## F. Interfaces

| ID | P | Requirement |
|---|---|---|
| FR-F01 | M | A single self-contained command-line executable for Linux, macOS and Windows. |
| FR-F02 | M | A documented Rust library exposing every analysis with typed results, error codes and limit configuration. |
| FR-F03 | M | A WebAssembly build and an npm package exposing the same analyses. |
| FR-F04 | M | A browser playground that runs entirely on the client with no network requests after load, containing: an equivalence pane (two patterns, verdict, counterexample), a ReDoS lab (attack builder with a live step-growth chart), a dialect divergence table, an automaton viewer, an explain/trace panel, an example gallery, and shareable state encoded in the URL. |
| FR-F05 | M | The playground is keyboard-operable, usable with a screen reader, and works at narrow widths. |
| FR-F06 | S | An interactive REPL with history, completion and the same commands. |
| FR-F07 | S | Shell completion scripts and a manual page. |
| FR-F08 | M | Output formats: coloured text (auto-detected), JSON with a versioned schema, newline-delimited JSON for batch, SARIF, Markdown, DOT, Mermaid, SVG. |
| FR-F09 | C | Python bindings exposing the library. |
| FR-F10 | S | A stable machine-readable list of all rules, error codes and syntax-support entries (`rexact info --json`). |

## G. Evidence and self-checking

| ID | P | Requirement |
|---|---|---|
| FR-G01 | M | Every `EQUIVALENT` result carries a **certificate**: a canonical serialisation of the set of derivative pairs that closes under all symbol classes with matching acceptance. `rexact check-cert` verifies a certificate using a separate checker that shares no code with the analysis engine. |
| FR-G02 | M | Every counterexample is re-verified before it is reported by an independent simple matcher (automaton simulation); a disagreement aborts with error `RX-X001`. |
| FR-G03 | M | `--cross-check` runs counterexamples and sampled inputs through every reference engine installed on the machine and reports agreement or divergence per engine, listing engines that were unavailable. |
| FR-G04 | M | Results are deterministic: identical inputs and options give byte-identical output. Randomness uses an explicit, reported seed. |
| FR-G05 | M | All limits (states, time, memory, repetition expansion, pattern length, nesting depth, enumeration count) are configurable, reported in results, and produce `UNKNOWN` or a limit error when reached. |
| FR-G06 | M | `rexact selftest` runs an embedded known-answer suite and a certificate round trip, and exits non-zero on any failure. |
| FR-G07 | S | `--stats` reports automaton sizes, cache hit rates and time per phase. |

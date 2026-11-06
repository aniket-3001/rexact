# 03 · Non-functional requirements

## 1. Correctness
| ID | Requirement |
|---|---|
| NFR-C01 | No verdict of `EQUIVALENT` or `NOT_EQUIVALENT` may be wrong. When correctness cannot be established within limits, the verdict is `UNKNOWN`. |
| NFR-C02 | Language semantics must match the reference engines for the supported syntax. Where engines disagree with each other, the disagreement is a documented dialect difference, not an ambiguity in Rexact. |
| NFR-C03 | The engine must agree with exhaustive enumeration: for every random pattern pair in the verification corpus, equality on all strings up to a stated length over a small alphabet is consistent with the verdict. |
| NFR-C04 | Unicode data (properties, scripts, case folding) must be generated from the pinned data files by a reproducible script, never typed by hand. |
| NFR-C05 | Numeric limits (repetition counts, class sizes) must never overflow or wrap; arithmetic is checked. |

## 2. Reliability
| ID | Requirement |
|---|---|
| NFR-R01 | No input may cause a crash or panic. Invalid or hostile input yields an error code and a message. |
| NFR-R02 | No input may cause an unbounded loop or unbounded memory use. Every loop that depends on input size is bounded by a configured limit. |
| NFR-R03 | The process exits within the configured time limit plus a small grace period, even on adversarial patterns such as deeply nested groups, huge counted repetition, or classes containing millions of characters. |
| NFR-R04 | A failing item in batch mode, scan mode or review mode is reported and does not abort the remaining items. |
| NFR-R05 | Output is written atomically where files are produced (temporary file then rename). |

## 3. Performance (targets)
Measured on a typical developer laptop with a release build. Targets are budgets that the benchmark suite guards against regression; they are not promises for pathological inputs, which fall back to limit errors.

| ID | Target |
|---|---|
| NFR-P01 | Process start to first result for a trivial query: under 50 ms. |
| NFR-P02 | Equivalence of two typical patterns (under 200 characters, no large counted repetition): under 50 ms. |
| NFR-P03 | Equivalence where the minimal automaton has up to 10,000 states: under 2 s. |
| NFR-P04 | ReDoS classification of a typical pattern: under 100 ms. |
| NFR-P05 | Scanning 10,000 source files with a few hundred patterns: under 60 s, parallelised across cores. |
| NFR-P06 | Memory: default limit of 1 GiB, configurable, enforced with a clear error rather than operating-system termination. |
| NFR-P07 | WebAssembly package: compressed size under 1.5 MiB; the playground answers typical queries in under 100 ms and never blocks the main thread (work in a worker). |
| NFR-P08 | Matching throughput after construction: at least 100 MB/s on simple patterns in the table-driven path. |

## 4. Security
| ID | Requirement |
|---|---|
| NFR-S01 | The core is written without `unsafe` code; the build enforces it. Any exception is isolated in a separate crate with a written justification. |
| NFR-S02 | The tool performs no network access. The playground makes no network requests after the initial load and contains no telemetry. |
| NFR-S03 | `--verify` and `--cross-check` execute reference engines only as child processes with a timeout, a memory ceiling where the platform allows, no inherited secrets in the environment, and no shell interpretation of arguments. |
| NFR-S04 | The scanner never executes the code it scans. |
| NFR-S05 | Dependencies are audited for known vulnerabilities and licences in the build; the dependency list is small and justified in the documentation. |
| NFR-S06 | Untrusted patterns from any source are a supported input. They cannot cause code execution, file access beyond declared inputs, or unbounded resource use. |

## 5. Portability and compatibility
| ID | Requirement |
|---|---|
| NFR-X01 | Builds and passes the full test suite on Linux, macOS and Windows. |
| NFR-X02 | WebAssembly build passes the same known-answer corpus as the native build and produces identical results. |
| NFR-X03 | Output formats and JSON schemas are versioned. Backwards-incompatible changes require a new schema version and a documented migration. |
| NFR-X04 | Command-line options and exit codes are stable within a major version. |
| NFR-X05 | Results do not depend on locale, time zone, hash-map iteration order, thread count or platform. |

## 6. Usability
| ID | Requirement |
|---|---|
| NFR-U01 | Every error includes a code, a human sentence, the position in the pattern where applicable, and a suggested remedy. |
| NFR-U02 | `--help` for each command shows a runnable example. |
| NFR-U03 | Text output is understandable without reading the manual: verdict first, evidence second, statistics last. |
| NFR-U04 | Colour is disabled automatically when output is not a terminal, and by the standard no-colour environment variable. |
| NFR-U05 | Counterexamples are displayed with non-printable and non-ASCII characters escaped, and also as code points, so they can be pasted and understood. |
| NFR-U06 | The playground meets WCAG 2.1 AA for contrast, focus visibility, labelling and keyboard operation. |
| NFR-U07 | The README headline scenarios work verbatim when copied into a terminal. |

## 6a. Documentation
| ID | Requirement |
|---|---|
| NFR-D01 | Every claim in the README and the guides that states a behaviour or a number is registered in a claims file with the identifier of the test that proves it; the build fails if a claim has no passing test. |
| NFR-D02 | The syntax-support matrix, error catalogue and command reference are generated from the same data the program uses, so documentation cannot drift from behaviour. |
| NFR-D03 | A "Known limitations" section is kept current and each limitation links to the error code or behaviour users will see. |
| NFR-D04 | Every public library function has documentation with an example that is compiled and run as a test. |

## 7. Maintainability
| ID | Requirement |
|---|---|
| NFR-M01 | The analysis engine, the independent checker, the parsers, the printers and the interfaces are separate modules with one-directional dependencies; the checker depends on none of the others. |
| NFR-M02 | Formatting and lint checks pass with warnings treated as errors. |
| NFR-M03 | Public types are documented; invariants of the core data structures are stated in comments and enforced by constructors. |
| NFR-M04 | Comments explain why, not what. |
| NFR-M05 | Each module has a short design note at its top stating its contract, invariants and failure modes. |
| NFR-M06 | A contributor can build, test and run every command from a clean checkout using only the documented commands. |

## 8. Observability
| ID | Requirement |
|---|---|
| NFR-O01 | `--verbose` prints the phases performed, limits applied and cache behaviour to standard error. |
| NFR-O02 | `--trace-limits` explains which limit stopped a computation and how to raise it. |

## 9. Licensing and supply chain
| ID | Requirement |
|---|---|
| NFR-L01 | The project is released under a permissive open-source licence; every dependency's licence is compatible and recorded. |
| NFR-L02 | Release binaries are reproducible from the tagged source with documented commands and are accompanied by checksums. |

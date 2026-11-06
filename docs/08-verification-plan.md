# 08 · Verification plan

The point of the tool is that its answers can be trusted, so verification is a product feature, not a side activity. Expected values never come from the code under test (RULE-13).

## 1. Layers of evidence

| Layer | What it establishes | Tooling |
|---|---|---|
| L1 Known-answer tests | Hand-verified examples behave as documented | Rust tests, data files |
| L2 Exhaustive enumeration | Verdicts agree with brute-force comparison of every string up to a length over a small alphabet | Independent Python enumerator |
| L3 Reference-engine differential | Language semantics agree with real engines | Python `re`, Node `RegExp`, Go `regexp`, Rust `regex`, PCRE2 |
| L4 Property tests | Algebraic laws and invariants hold for generated patterns | `proptest` |
| L5 Certificates and witnesses | Every positive or negative verdict re-validates independently | `rexact-check` |
| L6 Fuzzing | No crash, hang or invariant violation on arbitrary input | `cargo-fuzz` |
| L7 Mutation testing | The tests actually detect wrong code | `cargo-mutants` |
| L8 Performance guards | Time and memory budgets hold | Benchmark suite with thresholds |
| L9 Documentation claims | Every documented claim has a passing test | Claims registry |
| L10 Cross-platform parity | Native and WebAssembly builds give identical results | Same corpus in both |

## 2. Independent oracles
- **Enumerator (L2).** A Python program that, for a small alphabet (for example `a b c` plus one non-ASCII character and one newline) and every string up to length *N*, evaluates each pattern with a reference engine and compares the accepted sets. It shares no code or data structures with the Rust implementation.
- **Reference engines (L3).** A thin wrapper per engine exposing "does this pattern fully match this string". The wrappers run as separate processes. Differences between engines are recorded in a table of known dialect differences; unexplained differences fail the build.
- **Mathematical identities (L4).** Used where no engine can serve as oracle, for example complement and intersection.

## 3. Test families

### 3.1 Known-answer corpus
A versioned data file of pattern pairs with expected relationship and the expected shortest counterexample, authored by hand and justified in a comment. Includes: classic equivalences (`(a|b)*` and `(a*b*)*`, `(a+)+` and `a+`, `[ab]{2,3}` and `[ab][ab][ab]?`), classic non-equivalences (`(ab|a)(c|bc)` and `a(bc|c)`), empty and universal languages, anchors in both modes, multiline behaviour, case folding, Unicode categories, counted repetition boundaries, and every dialect difference listed in the support matrix.

### 3.2 Random differential tests
Random pattern generators for each dialect produce patterns within the supported syntax. For each generated pattern pair:
1. Compute the verdict.
2. Compare against exhaustive enumeration (L2) up to length 6 over the small alphabet.
3. If not equivalent, confirm the counterexample in at least two reference engines.
4. If equivalent, confirm the certificate with the independent checker.
At least one million (pattern, string) evaluations are run on every full test run, and ten million in the extended run.

### 3.3 Algebraic and metamorphic properties
For generated patterns `A`, `B`, `C`:
`A ≡ A|A`, `A|B ≡ B|A`, `(A|B)|C ≡ A|(B|C)`, `A* ≡ (A*)*`, `A ≡ A·ε`, `A·∅ ≡ ∅`, `¬¬A ≡ A`, `A ∩ B ≡ ¬(¬A | ¬B)`, `A ⊆ A|B`, `A∩B ⊆ A`, and the fingerprint of equivalent patterns is equal while the fingerprint of non-equivalent patterns differs. Printing then re-parsing a term in any dialect yields an equivalent pattern.

### 3.4 Witness tests
Shortest witness: no shorter string is accepted (checked by enumeration). k-shortest ordering is strictly shortlex. Random witnesses are accepted and uniformly distributed (chi-squared test with a fixed seed). Near-miss strings are exactly one edit from an accepted string and are rejected.

### 3.5 Dialect tests
For each documented divergence, an input is stored that each reference engine classifies as the table states. Examples: `\d` on non-ASCII digits, `\w` and `\b` on accented letters, `.` and newline, `$` before a trailing newline, `^` in multiline mode, case folding of special characters, and UTF-16 surrogate handling without the Unicode flag.

### 3.6 ReDoS tests
- **Classification corpus:** patterns with known classes (exponential, polynomial of each degree up to 4, linear) with the expected class and the expected vulnerable span.
- **Attack validation:** for each vulnerable pattern, the synthesised input is run in the real engine at increasing sizes; the measured growth is fitted and must match the predicted class (exponential growth: each increment multiplies time by a constant above 1.5; polynomial: log-log slope within 0.5 of the degree).
- **False-positive control:** a corpus of safe patterns (including ones that look dangerous but are deterministic) must classify as `LINEAR`.
- **Repair validity:** every offered repair is proven equivalent and re-classified in a strictly better class; each is also checked by enumeration.
- **Step simulator fidelity:** predicted step counts are compared with the instrumented real engine where an instrumentation hook exists, and with timing otherwise.

### 3.7 Review and extraction tests
A synthetic repository with scripted commits covering each change class. Extractor tests cover literal and constructor forms in each language, raw strings, concatenation, escaped delimiters, comments containing patterns (ignored), and unresolved patterns (listed).

### 3.8 Error and limit tests
One test per error code that triggers it and checks code, position and remedy. Limit tests confirm each limit stops the computation, is reported, and yields `UNKNOWN` or the documented error. Hostile inputs include `(a{1000}){1000}`, 100,000 nested groups, a class with every Unicode character, a pattern 10 MB long, and invalid UTF-8.

### 3.9 Evidence tests
Corrupt certificates (drop a pair, flip acceptance, alter a start term) must be rejected. Corrupt witnesses (change one code point) must be rejected. A deliberately buggy engine build (see mutation testing) must be caught by the checker.

### 3.10 Interface tests
Command-line tests for each command, exit codes and formats (JSON validated against its schema; text output checked for the presence of required fields, not byte-for-byte). Playground tests run in a headless browser through the same known-answer corpus and verify keyboard operation and that no network request is made after load.

## 4. Fuzzing
Targets: each dialect parser; the printer round trip (`parse(print(parse(x)))` equivalent to `parse(x)`); the engine (random terms, random inputs); the checker (random certificates); the extractor (random source text). Fuzz corpora are committed; every crash becomes a regression test (RULE-15). A time-boxed fuzz run is part of the extended test command.

## 5. Mutation testing
Run on the core, analysis and checker crates. Target: at least **85 %** of mutants killed in the core and analysis crates and **95 %** in the checker. Surviving mutants are listed with a written justification (for example an equivalent mutant) or a new test.

## 6. Coverage
Targets: line coverage at least 90 % and branch coverage at least 80 % in core, analysis and checker. Coverage is a floor, not a goal; mutation score is the stronger signal.

## 7. Performance guards
A benchmark suite covers the targets in NFR-P. CI fails on a regression beyond a stated tolerance against the stored baseline.

## 8. Documentation claims
`docs/claims.toml` lists each claim in the README and guides (for example "agrees with Python `re` on N checks", "attack string grows exponentially") with a test identifier and, where numeric, the threshold. A script fails the build if a claim lacks a test, the test is missing, or the number in the text differs from the number the test asserts.

## 9. Commands
| Command | What it runs | Expected duration |
|---|---|---|
| `make test` | L1, L3 (available engines), L4 (reduced cases), L5, error and limit tests, lint | under 2 minutes |
| `make test-full` | Everything above at full case counts, L2 enumeration, interface tests, coverage | under 20 minutes |
| `make oracle` | The reference-engine differential with a count of skipped engines | under 5 minutes |
| `make fuzz` | Time-boxed fuzzing of all targets | configurable |
| `make mutate` | Mutation testing and score check | long; run before releases |
| `make bench` | Performance guards | under 5 minutes |
| `make claims` | Claims registry check | seconds |

`make test` must work on a clean checkout with only the language toolchain installed. Tests that need an unavailable reference engine are reported as **skipped with the engine name** in the summary; a run with skipped oracle tests is never reported as fully green.

## 10. Release gate
A release requires: `make test-full` green with zero skipped oracle engines, mutation score thresholds met, claims check green, benchmarks within tolerance, native and WebAssembly parity, and a fresh-checkout build following only the README on all three operating systems.

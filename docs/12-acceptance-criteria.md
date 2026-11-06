# 12 · Acceptance criteria

## 1. Scenarios
Each scenario is executable. "Check" lines are asserted by tests.

### Equivalence and difference
| ID | Scenario | Check |
|---|---|---|
| AC-01 | `rexact equiv '(a\|b)*' '(a*b*)*'` | Verdict `EQUIVALENT`; exit 0; certificate present; `check-cert` accepts it |
| AC-02 | `rexact equiv '(ab\|a)(c\|bc)' 'a(bc\|c)'` | Verdict `NOT EQUIVALENT`; counterexample `abbc`; accepted by the first only; exit 1; independent matcher confirms |
| AC-03 | `rexact equiv '(a+)+' 'a+'` | `EQUIVALENT` |
| AC-04 | `rexact equiv '[ab]{2,3}' '[ab][ab][ab]?'` | `EQUIVALENT` |
| AC-05 | `rexact compare 'a*' 'a+'` | A contains B strictly; witness for A only is the empty string; no B-only region |
| AC-06 | `rexact empty '(a&!a)'` using set expressions | Language empty, proven |
| AC-07 | `rexact equiv '\d+' '[0-9]+' --dialect-a python --dialect-b ecma` | `NOT EQUIVALENT` in Unicode mode (Python's `\d` is Unicode); counterexample is a non-ASCII digit; with `--flags-a a` on the Python side, `EQUIVALENT` |
| AC-08 | Pattern pair whose exploration exceeds `--limit-states 10` | Verdict `UNKNOWN`, exit 2, error `RX-L001` shown with remedy |
| AC-09 | Any `EQUIVALENT` result with a modified certificate | `check-cert` rejects it with `RX-E001`, exit 5 |

### Witnesses and explanation
| ID | Scenario | Check |
|---|---|---|
| AC-10 | `rexact witness '[a-c]{2}x' --shortest` | Output `aax`; no shorter match exists |
| AC-11 | `rexact witness '[a-c]{2}x' --k 5` | Five strings in shortlex order, all matching |
| AC-12 | `rexact witness '[a-c]{2}x' --near-miss 5` | Five strings each one edit from a match and rejected |
| AC-13 | `rexact witness '[a-z]{8}' --random 3 --seed 7` twice | Identical output both times; all accepted |
| AC-14 | `rexact explain '^[A-Z][a-z]+(?: [A-Z][a-z]+)*$'` | Plain-language description naming each part; automaton statistics shown |
| AC-15 | `rexact trace 'ab*c' 'abbd'` | Steps for each character; failure reported at the fourth character |

### Dialect divergence
| ID | Scenario | Check |
|---|---|---|
| AC-16 | `rexact dialects '^\w+$'` | Divergences listed between ECMAScript (ASCII word) and Python/Rust (Unicode word), each with a distinguishing input |
| AC-17 | `rexact dialects 'a.b'` | Divergence on newline handling is reported only when the dot-all flag is not set, with input `a\nb` |
| AC-18 | `rexact dialects 'foo$'` | Python/PCRE2 accept a trailing newline, ECMAScript and Go do not; input `foo\n` shown |
| AC-19 | `rexact dialects '^.$' --dialect ecma` without Unicode flag, input `😀` | Not a single match under UTF-16 mode; matches under Unicode mode; divergence shown |

### Denial of service
| ID | Scenario | Check |
|---|---|---|
| AC-20 | `rexact redos '(a+)+$'` | Class `EXPONENTIAL` for backtracking engines; vulnerable span `(a+)+`; linear engines reported immune |
| AC-21 | `rexact redos '(a+)+$' --verify` | Measured time grows exponentially with the repeat count in at least one installed engine; unavailable engines listed |
| AC-22 | `rexact redos '(\w+\s?)*$'` | Classified `EXPONENTIAL`; attack input synthesised |
| AC-23 | `rexact redos 'a*a*a*b'` (search mode) and `--mode full` | Class `POLYNOMIAL(4)` in search mode and `POLYNOMIAL(3)` in full mode for backtracking engines. *Amended:* the original text said `POLYNOMIAL(3)` in search mode; measurement in Node 22 and Python 3.11 shows quartic growth (about 15x per doubling of n), so the criterion was corrected to the measured behaviour |
| AC-24 | `rexact redos '^[a-z]+@[a-z]+\.com$'` | Class `LINEAR` |
| AC-25 | `rexact redos '(a+)+$'` repair output | In full mode the offered repair (`a+` or `a+$`) is proven equivalent and `LINEAR`. *Amended:* in search mode the best equivalent repair is `a+$`, which is honestly `POLYNOMIAL(2)` (every start position rescans the run of `a`); a `LINEAR` search-mode repair would need an anchor, which changes the language |
| AC-26 | `rexact redos '(x+x+)+y' --budget-length 4096 --budget-steps 1000000` | Reports the smallest input length that exceeds the budget |
| AC-27 | Pattern with no equivalent repair in the rule set | States that no repair was found and why; offers the hardened-wrapper recommendation if enabled |

### Review and scan
| ID | Scenario | Check |
|---|---|---|
| AC-28 | Synthetic repository where a commit replaces `[0-9]+` with `\d+` in JavaScript | Change classed `EQUIVALENT` (ASCII mode in the dialect) with no example |
| AC-29 | Commit widening `^[a-z]+$` to `^[a-zA-Z]+$` | `WIDENED`, example `A`; policy that forbids widening exits 1 |
| AC-30 | Commit adding a vulnerable pattern | `NEW_RISK` with attack input; SARIF contains the finding at the right file and line |
| AC-31 | Commit that fixes a vulnerable pattern | `FIXED_RISK` |
| AC-32 | Pattern built from a variable | Listed as `UNRESOLVED` with location |
| AC-33 | Ignore entry without a reason | Configuration load fails with `RX-C002` |
| AC-34 | `rexact scan` over a fixture tree containing each supported source language | Every literal and constructor form found with correct line and column |

### Errors and limits
| ID | Scenario | Check |
|---|---|---|
| AC-35 | `rexact equiv '(a)\1' 'a'` | `RX-U001`, exit 4, position of the backreference |
| AC-36 | `rexact equiv '(?>a+)b' 'a+b'` | `RX-U004` |
| AC-37 | `rexact equiv '(a{1000}){1000}' 'a'` | `RX-L004` or `UNKNOWN`, completes within the time limit, no crash |
| AC-38 | Pattern of 100,000 nested groups | `RX-L006`, no stack overflow |
| AC-39 | `rexact equiv '[' 'a'` | `RX-P007` with caret under the opener |
| AC-40 | `rexact equiv '\p{Foo}' 'a'` | `RX-P008` with nearest property suggestions |

### Interfaces
| ID | Scenario | Check |
|---|---|---|
| AC-41 | All results with `--format json` | Validate against the published schema; `verdict` is one of three values |
| AC-42 | `rexact info --json` | Lists all dialects, error codes, support-matrix entries, and the pinned Unicode version |
| AC-43 | Playground loaded with network disabled after load | All panes work; zero network requests |
| AC-44 | Playground keyboard-only session | Every control reachable and operable; focus visible |
| AC-45 | Native and WebAssembly results on the known-answer corpus | Byte-identical JSON |
| AC-46 | `rexact selftest` | Exit 0 with a summary; exit non-zero when a deliberately broken build is used |
| AC-47 | Running the same command twice, and on two operating systems | Identical output |

## 2. Requirement-to-verification matrix

| Requirement group | Verified by |
|---|---|
| FR-A (input, dialects, parsing) | Parser corpus, per-dialect fuzz, error-code tests, AC-07, AC-16–19, AC-35–40 |
| FR-B (engine) | Enumeration oracle (L2), reference-engine differential (L3), properties (L4), performance guards |
| FR-C01–C03 (decisions) | Known-answer corpus, L2, L5, AC-01–09 |
| FR-C04 (witnesses) | Witness tests (§3.4 of the verification plan), AC-10–13 |
| FR-C05, C06 (diff, simplify) | Enumeration of the difference sets, equivalence proof of every simplification, printer round trip |
| FR-C07 (dialects) | Dialect tests (§3.5), AC-16–19 |
| FR-C08, C09, C11 (explain, trace, export) | Interface tests, AC-14–15, export schema validation |
| FR-C10 (span difference) | Reference matcher comparison |
| FR-D (ReDoS) | Classification corpus, growth fitting on real engines, false-positive corpus, repair validity, AC-20–27 |
| FR-E (review, scan) | Synthetic repository tests, extractor tests, SARIF validation, AC-28–34 |
| FR-F (interfaces) | Interface tests, WebAssembly parity, headless browser tests, AC-41–45 |
| FR-G (evidence, self-check) | Evidence tests (§3.9), AC-09, AC-46, AC-47 |
| NFR-C (correctness) | L2, L3, L4, L5, L7 |
| NFR-R (reliability) | Fuzzing, hostile-input tests, AC-37–38 |
| NFR-P (performance) | Benchmark guards |
| NFR-S (security) | Dependency audit, unsafe-code gate, child-process tests, network-request test (AC-43) |
| NFR-X (portability) | Three-platform CI, native/WebAssembly parity |
| NFR-U, NFR-D (usability, documentation) | Error-quality tests, accessibility checks, claims registry |
| NFR-M (maintainability) | Lint gates, dependency rules enforced by the build |

## 3. Release acceptance
All MUST requirements verified, every AC scenario passing, the release gate in the verification plan satisfied, and a reviewer who has not seen the project able to reproduce AC-01, AC-02, AC-20 and AC-25 from the README in under two minutes.

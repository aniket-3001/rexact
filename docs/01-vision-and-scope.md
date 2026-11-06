# 01 · Vision and scope

## 1. Problem
Regular expressions are everywhere and are routinely wrong in ways that testing does not reveal:

- **Refactors change meaning silently.** A "simplified" pattern accepts or rejects inputs the original did not. Unit tests cover a handful of strings, not the infinite set a pattern describes.
- **Some patterns are denial-of-service weapons.** Backtracking engines can take exponential or polynomial time on crafted input. The vulnerable shape is often invisible to a reader, such as `(a+)+$` or `(\w+\s?)*$`.
- **The same text means different things in different languages.** `\d`, `\w`, `.`, `$`, case folding and the handling of non-BMP characters differ between dialects. A pattern validated in one language is trusted in another.
- **Review has no signal.** A pull request that touches a regex looks like a one-line change; reviewers cannot tell whether it widened, narrowed or broke the pattern.

## 2. Vision
A regular expression should be as reviewable as a type signature. Given two patterns, the tool states whether they are equivalent and, when they are not, shows the smallest input that proves it. Given one pattern, it states how it behaves under hostile input and how to fix it. All of this is backed by evidence that can be checked independently of the tool.

## 3. Goals
| ID | Goal |
|---|---|
| G1 | Decide language equivalence, inclusion, intersection and emptiness for the supported syntax, exactly and with evidence. |
| G2 | Detect super-linear backtracking, classify it, synthesise a concrete attack input and propose a proven-equivalent fix. |
| G3 | Make dialect differences visible, with concrete inputs. |
| G4 | Fit into the daily workflow: command line, library, browser, continuous integration. |
| G5 | Make every claim checkable: certificates for "equal", witnesses for "different", reproducible commands for "slow". |
| G6 | Fail loudly. Anything outside the supported language is rejected with a precise error, never approximated. |

## 4. Personas
| Persona | Need | Primary features |
|---|---|---|
| **Reviewer** | Know whether a regex change is safe to merge | revision comparison, equivalence verdict, witnesses |
| **Security engineer** | Find and fix hang-prone patterns across a codebase | scan, ReDoS classification, attack strings, verified rewrite |
| **Library author** | Ship one pattern that behaves identically in several languages | dialect divergence report |
| **Learner** | Understand what a pattern accepts and why | explain, trace, automaton viewer, witness generator |
| **Tool builder** | Embed the analysis in another tool | library API, stable JSON schema, WASM package |

## 5. Primary use cases
- **UC1 Refactor check.** Replace a complicated pattern with a simpler one and confirm they are equivalent.
- **UC2 Change review.** In a pull request, list every regex that changed and how, with example inputs.
- **UC3 Hang hunt.** Scan a repository and report patterns that can run super-linearly, ranked by severity.
- **UC4 Fix a vulnerable pattern.** Get a rewrite proven equivalent and no longer vulnerable.
- **UC5 Cross-language port.** Move a pattern from one language to another and learn where the meaning shifts.
- **UC6 Test-input generation.** Produce matching, non-matching and one-edit-away strings for a pattern.
- **UC7 Understand a pattern.** Read a plain-language explanation and step through a match.
- **UC8 Teach.** Explore automata and derivatives interactively in the browser.

## 6. Scope

### In scope
- Regular expressions whose language is **regular**: literals, character classes, alternation, concatenation, repetition (including counted), groups (capturing status is irrelevant to the language), anchors, word boundaries, and lookaround whose body is regular, within stated restrictions (see the syntax matrix).
- Dialects: ECMAScript, Python, Go/RE2, Rust, PCRE2.
- Analyses: equivalence, inclusion, disjointness, emptiness, universality, difference synthesis, witness generation, simplification, canonical form, dialect divergence, explanation, tracing, ReDoS classification and repair.
- Source scanning and revision comparison for JavaScript/TypeScript, Python, Go, Rust and Java.
- Interfaces: command line, Rust library, WebAssembly package, browser playground, GitHub Action, pre-commit hook.

### Out of scope
See [09-limitations-and-non-goals](09-limitations-and-non-goals.md). In short: constructs that exceed regular languages (backreferences, recursion, conditionals, atomic groups, possessive quantifiers, callouts) are detected and rejected with a clear error; matching engines for production use; capture-group extraction semantics beyond the optional span-difference analysis.

## 7. Success criteria
1. For every supported pattern pair, the verdict agrees with exhaustive checking of all strings up to a stated length and with independent reference engines.
2. Every "not equivalent" result includes a counterexample accepted by an independent matcher and by at least one real engine when available.
3. Every "equivalent" result includes a certificate accepted by an independent checker that shares no code with the analyser.
4. For a curated corpus of known problematic patterns, the classification is correct and each synthesised attack input demonstrably slows the corresponding real engine as predicted.
5. A reviewer who has never seen the tool can run the headline scenarios from the README in under two minutes.

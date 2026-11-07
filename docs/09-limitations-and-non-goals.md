# 09 · Limitations and non-goals

## Non-goals
- **A production regex engine.** Rexact analyses patterns; it does not replace the engine an application uses.
- **Full coverage of every dialect feature.** The support matrix states exactly what is supported; everything else is rejected loudly.
- **Capture-group semantics.** The language of a pattern does not depend on which text a group captures. The optional span-difference analysis addresses reported match positions only for the documented engine behaviours.
- **Analysing non-regular constructs.** Backreferences, recursion and conditionals make the language non-regular or the problem undecidable in general; they are rejected, not approximated.
- **Fixing application logic.** Rexact does not decide whether a pattern is the right pattern for a business rule.
- **Executing or tracing arbitrary applications.** Dynamic patterns built at run time can be reported as unresolved but not analysed.

## Known limitations (to be kept current)
| Area | Limitation | What the user sees |
|---|---|---|
| Backreferences and recursion | Not regular; not analysed | `RX-U001`, `RX-U002` |
| Atomic groups, possessive quantifiers | They change which match is found, not only which strings match | `RX-U004` |
| Lookaround | Supported only for regular bodies within a nesting limit; unbounded lookbehind restricted | `RX-U005` |
| Large counted repetition | Expanded up to a limit | `RX-L004` |
| Very large automata | Exploration is bounded | `RX-L001`, verdict `UNKNOWN` |
| ReDoS prediction | A model of each engine's behaviour; engines apply their own optimisations that can change real behaviour | Predicted figures are labelled, `--verify` measures |
| Java dialect | Patterns are read as Unicode code points (strings with lone surrogates are outside the model); nested character classes (`[a[bc]]`), `&&` intersection, `{...}` and `(?P` are rejected; the `u` flag stands for `UNICODE_CASE` plus `UNICODE_CHARACTER_CLASS` | `RX-U007`, `RX-P00x` |
| Java ReDoS | The JDK (9 and later) memoises nested group loops, so classic patterns such as `(a+)+$` do not blow up there; the prediction models do not include Java | `redos --verify` prints a note |
| Engine versions | Behaviour of reference engines changes between versions | Versions are recorded in every measurement |
| Extraction | Patterns assembled at run time cannot be resolved | Listed as `UNRESOLVED` |
| Unicode | Results are for the pinned Unicode version | Version shown in every result |
| Span semantics | Equivalence is about the set of accepted strings; two equivalent patterns can report different spans in a search | Stated in `equiv` output in search mode; `match-diff` available |
| Time and memory | Hard problems can exceed limits | `UNKNOWN` with the limit named |

## Honesty about what "equivalent" means
Equivalence is language equivalence for a given dialect, flags, alphabet mode and matching mode. Two patterns can be equivalent as languages and still differ in capture contents, reported spans or run time. The output states the mode and, in search mode, reminds the user of the span caveat.

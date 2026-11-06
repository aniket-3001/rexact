# 07 · Error catalogue

Every error has a stable code, a message, a position when the error relates to a pattern, and a remedy. The program, the JSON output and the documentation all take this list from one data source.

| Code | Exit | Meaning | Remedy shown |
|---|---|---|---|
| **Pattern syntax** | | | |
| RX-P001 | 3 | Syntax error in the pattern for the chosen dialect | Position and caret; the expected construct |
| RX-P002 | 3 | Unknown dialect name | List of valid dialects |
| RX-P003 | 3 | Flag not valid for the dialect, or conflicting flags | Valid flags for the dialect |
| RX-P004 | 3 | Invalid escape sequence for the dialect | The dialect's valid escapes |
| RX-P005 | 3 | Invalid quantifier (nothing to repeat, reversed bounds, bound out of range) | Corrected form |
| RX-P006 | 3 | Invalid character class (empty or reversed range, unknown class name) | Corrected form |
| RX-P007 | 3 | Unbalanced group or class | Position of the opener |
| RX-P008 | 3 | Unknown Unicode property or script for the pinned Unicode version | Nearest valid names |
| RX-P009 | 3 | Invalid group name or duplicate name where the dialect forbids it | Rename |
| RX-P010 | 3 | Invalid `/body/flags` literal | Expected literal shape |
| **Unsupported constructs** | | | |
| RX-U001 | 4 | Backreference (language is not regular) | Rewrite without the backreference, or analyse the parts separately |
| RX-U002 | 4 | Recursion or subroutine call | Not supported |
| RX-U003 | 4 | Conditional group | Rewrite as alternation where equivalent |
| RX-U004 | 4 | Atomic group or possessive quantifier (changes matching semantics, not only the language) | Remove, or use the analysis on the underlying pattern with a stated caveat |
| RX-U005 | 4 | Lookaround form outside the restrictions (for example unbounded lookbehind with a non-regular body, or nesting beyond the limit) | Simplify or raise the nesting limit |
| RX-U006 | 4 | Callout or embedded code | Remove |
| RX-U007 | 4 | Dialect feature recognised but not yet supported | Listed in the support matrix |
| **Resource limits** | | | |
| RX-L001 | 2 | State limit reached | Raise `--limit-states` or simplify |
| RX-L002 | 2 | Time limit reached | Raise `--limit-time` |
| RX-L003 | 2 | Memory limit reached | Raise `--limit-memory` |
| RX-L004 | 2 | Repetition expansion limit reached | Raise `--limit-repeat` or reduce the counts |
| RX-L005 | 3 | Pattern too long | Raise `--limit-length` |
| RX-L006 | 3 | Nesting too deep | Raise `--limit-depth` |
| RX-L007 | 2 | Enumeration limit reached (witness or difference synthesis) | Raise `--limit-enumerate` |
| RX-L008 | 2 | Synthesised pattern size cap reached | Raise the cap; examples are still shown |
| **Input and environment** | | | |
| RX-I001 | 6 | File not found or unreadable | Path |
| RX-I002 | 3 | Input is not valid UTF-8 where text is required | Use `--alphabet bytes` or fix encoding |
| RX-I003 | 6 | Not a git repository or unknown revision (`review`) | Valid revisions |
| RX-I004 | 6 | Reference engine required but unavailable (`--require-engines`) | Install, or drop the requirement |
| RX-I005 | 3 | Unknown source language for extraction | Supported languages |
| **Configuration** | | | |
| RX-C001 | 3 | Malformed configuration file | Position |
| RX-C002 | 3 | Ignore entry without a reason | Add `reason` |
| RX-C003 | 3 | Unknown option or value in configuration | Valid names |
| **Evidence** | | | |
| RX-E001 | 5 | Certificate rejected by the independent checker | Report the case; includes the failing pair |
| RX-E002 | 5 | Counterexample rejected by the independent matcher | Report the case |
| RX-E003 | 5 | Reference engine disagrees with the verdict (`--cross-check`) | Shows the engine, version and input; recorded as a dialect difference or a defect |
| RX-E004 | 5 | Certificate malformed or of an unknown version | Regenerate |
| **Internal** | | | |
| RX-X001 | 70 | Internal invariant violated | Asks for a report; includes version, command and a minimal pattern |

## Rules for errors
1. Messages are written for the user, not for the implementer.
2. Positions are given as line and column in the original text, counting Unicode scalar values.
3. Where a nearest valid alternative exists (for example a property name), it is suggested.
4. An error never leaves partial output on standard output; diagnostics go to standard error and structured errors appear in the JSON `error` object.
5. New errors require a catalogue entry, a test that triggers them, and a documentation line generated from the entry.

# 13 · Syntax support matrix

This file is the human-readable form of the data in `rexact-syntax`; the program generates it. Status values: **S** Supported · **R** Supported with restrictions (see notes) · **U** Unsupported (rejected with the code shown) · **–** Not part of the dialect.

Dialect columns: **ES** ECMAScript · **PY** Python · **GO** Go/RE2 · **RS** Rust · **PC** PCRE2.

## 1. Basic syntax
| Element | ES | PY | GO | RS | PC | Notes |
|---|---|---|---|---|---|---|
| Literal characters, escapes (`\n`, `\t`, `\xHH`, `\uHHHH`, `\u{…}`) | S | S | S | S | S | Escape forms differ per dialect and are parsed per dialect |
| Any character `.` | S | S | S | S | S | Newline behaviour depends on the dot-all flag |
| Concatenation, alternation `\|` | S | S | S | S | S | |
| Character classes `[…]`, negated `[^…]`, ranges | S | S | S | S | S | |
| Class escapes `\d \D \w \W \s \S` | S | S | S | S | S | Meaning differs per dialect and alphabet mode |
| POSIX classes `[[:alpha:]]` | – | – | S | S | S | |
| Class set operations (`&&`, `--`, `~~`) | – | – | – | S | – | |
| Unicode properties `\p{…}`, `\P{…}` | R | – | S | S | S | ES requires the Unicode flag and exact names; Python `re` has no `\p` and rejects it (`RX-P004`) |
| Unicode code point escapes beyond the BMP | R | S | S | S | S | ES requires the Unicode flag |

## 2. Quantifiers
| Element | ES | PY | GO | RS | PC | Notes |
|---|---|---|---|---|---|---|
| `*`, `+`, `?` greedy and lazy | S | S | S | S | S | Greedy and lazy have the same language; the difference is reported in span analysis only |
| `{n}`, `{n,}`, `{n,m}` | S | S | S | S | S | Expansion limit applies (`RX-L004`) |
| Possessive quantifiers `*+`, `++`, `?+` | – | S in recent versions | – | – | U | `RX-U004` |

## 3. Groups
| Element | ES | PY | GO | RS | PC | Notes |
|---|---|---|---|---|---|---|
| Capturing and non-capturing groups | S | S | S | S | S | Capture status does not affect the language |
| Named groups | S | S | S | S | S | Duplicate-name rule per dialect (`RX-P009`) |
| Inline flag groups `(?i)`, `(?i:…)` | – | S | S | S | S | Scope applied per dialect rules |
| Atomic groups `(?>…)` | – | S in recent versions | – | – | U | `RX-U004` |
| Conditional groups `(?(1)…\|…)` | – | U | – | – | U | `RX-U003` |
| Branch reset `(?\|…)` | – | – | – | – | U | `RX-U007` |
| Recursion and subroutine calls | – | – | – | – | U | `RX-U002` |
| Callouts and embedded code | – | – | – | – | U | `RX-U006` |

## 4. Assertions
| Element | ES | PY | GO | RS | PC | Notes |
|---|---|---|---|---|---|---|
| `^`, `$` (with and without multiline) | S | S | S | S | S | `$` before a trailing newline: Python and PCRE2 yes; ECMAScript, Go and Rust no |
| `\A`, `\z`, `\Z` | – | S | S | S | S | Per dialect |
| `\b`, `\B` | R | R | R | R | R | Supported through context-carrying derivatives; definition of "word" is per dialect |
| Lookahead `(?=…)`, `(?!…)` | R | R | – | – | R | Regular body only; nesting limited |
| Lookbehind `(?<=…)`, `(?<!…)` | R | R | – | – | R | Regular body; bounded length or regular reversal; nesting limited; `RX-U005` otherwise |
| Backreferences `\1`, `\k<name>` | U | U | – | – | U | `RX-U001` |

## 5. Flags
| Flag | ES | PY | GO | RS | PC | Effect |
|---|---|---|---|---|---|---|
| `i` case-insensitive | S | S | S | S | S | Simple case folding; full where the dialect defines it |
| `m` multiline | S | S | S | S | S | `^` and `$` at line boundaries; line terminators per dialect |
| `s` dot-all | S | S | S | S | S | `.` matches line terminators |
| `u` Unicode | S | implicit | implicit | implicit | S | Selects alphabet mode and Unicode semantics where the dialect uses a flag |
| `x` extended | – | S | – | S | S | Whitespace and comments ignored per dialect rules |
| `a` ASCII-only classes | – | S | – | S | – | `\d`, `\w`, `\s` and `\b` restricted to ASCII; for Rust it is the option form of `(?-u)` |
| `g`, `y`, `d`, `v` | R | – | – | – | – | `g`, `y`, `d` are accepted and ignored with a note (they do not change the language); `v` (set notation) supported where the dialect defines it, otherwise `RX-U007` |

## 6. Alphabet modes
| Mode | When used | Notes |
|---|---|---|
| Unicode scalar values | Default; ES with `u`; PY, GO, RS for text | |
| UTF-16 code units | ES without `u` | `.` matches half of a non-BMP character; surrogate pairs are two symbols |
| Bytes | `--alphabet bytes`; Go/Rust byte patterns | Classes operate on byte values; invalid UTF-8 inputs are allowed |

## 7. Divergence catalogue (starting set, extended during development)
Each entry has a stored distinguishing input and a verification against each reference engine.

| ID | Divergence | Example input |
|---|---|---|
| DV-01 | `\d` Unicode vs ASCII | `٣` (Arabic-Indic digit three) |
| DV-02 | `\w` and `\b` Unicode vs ASCII | `é` |
| DV-03 | `\s` set differences (for example U+00A0, U+FEFF, U+2028) | ` ` |
| DV-04 | `.` and line terminators (`\n`, `\r`, U+2028, U+2029, U+0085) | ` ` |
| DV-05 | `$` before a trailing newline | `foo\n` |
| DV-06 | `^` and `$` under multiline with different line-terminator sets | `a\rb` |
| DV-07 | Case folding of special characters (for example `ſ`, `K` Kelvin sign) | `ſ` |
| DV-08 | UTF-16 surrogates without the Unicode flag | `😀` |
| DV-09 | Class range semantics with case-insensitivity | `[Z-a]` with `i` |
| DV-10 | Escape differences (`\v`, `\h`, `\e`, `\Z`) | `\x0b` |
| DV-11 | Empty alternation and empty class handling | `[]` |
| DV-12 | Counted repetition limits per dialect | `a{70000}` |

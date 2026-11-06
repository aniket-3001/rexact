# 10 · Glossary

| Term | Meaning |
|---|---|
| **Alphabet mode** | The universe of symbols: Unicode scalar values, UTF-16 code units, or bytes. |
| **Ambiguity (of an automaton)** | A string with more than one accepting path. Exponential or polynomial growth in the number of paths underlies super-linear backtracking. |
| **Anchor** | A zero-width assertion about position (start, end, line start, line end). |
| **Attack input** | A string made of prefix, repeated pump and suffix that triggers worst-case behaviour. |
| **Backtracking engine** | A matcher that tries alternatives in order and returns to earlier choices on failure; can take super-linear time. |
| **Brzozowski derivative** | For a pattern `r` and a symbol `a`, the pattern describing the strings `w` such that `a·w` matches `r`. |
| **Canonical form** | The unique minimal automaton (up to numbering) for a language; basis of the fingerprint. |
| **Certificate** | Evidence that two patterns are equivalent: the set of derivative pairs closed under every symbol class with agreeing acceptance. |
| **Counterexample** | A string accepted by exactly one of two patterns. |
| **Dialect** | A particular regex syntax and semantics (ECMAScript, Python, Go, Rust, PCRE2). |
| **Divergence** | An input on which one pattern text, read under two dialects or flag sets, gives different results. |
| **Fingerprint** | A hash of the canonical form; equal exactly when languages are equal in the same alphabet mode. |
| **Full mode** | The whole input must match the pattern. |
| **Language (of a pattern)** | The set of strings the pattern matches in full mode. |
| **Leftmost-first / leftmost-longest** | Two rules for choosing which match to report when several start at the same place. |
| **Minterm / symbol class** | A set of characters that no pattern in the query can tell apart. |
| **Pump** | The repeated section of an attack input. |
| **ReDoS** | Denial of service by making a backtracking engine take excessive time. |
| **Search mode** | The pattern may match any substring of the input. |
| **Shortlex order** | Order by length, then by code points; the "shortest" counterexample is the first in this order. |
| **Step simulator** | An instrumented backtracking matcher that counts steps according to an engine model. |
| **Three-valued verdict** | Proven, refuted with evidence, or unknown with a reason. |
| **Witness** | A string demonstrating a property: matching, non-matching, or in one region of a comparison. |

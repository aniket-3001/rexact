# 06 · Interfaces

## 1. Command line

`rexact <command> [arguments] [options]`

### Commands
| Command | Purpose | Requirements |
|---|---|---|
| `equiv A B` | Are two patterns equivalent? | FR-C01 |
| `compare A B` | Relationship with witnesses for each region | FR-C02 |
| `subset A B`, `disjoint A B`, `empty A`, `universal A` | Decision queries | FR-C03 |
| `witness A` | Matching, non-matching, random and near-miss strings | FR-C04 |
| `diff A B` | Synthesised A−B and B−A with examples | FR-C05 |
| `simplify A` | Smaller equivalent pattern | FR-C06 |
| `dialects A` | Divergence across dialects and flags | FR-C07 |
| `explain A` | Plain-language description | FR-C08 |
| `trace A INPUT` | Derivative trace for one input | FR-C09 |
| `match-diff A B` | Span-difference search | FR-C10 |
| `automaton A` | Export automaton (`--format dot\|mermaid\|svg\|json`) | FR-C11 |
| `redos A` | Classification, attack, budget, repair | FR-D01–D11 |
| `review BASE HEAD` | Compare regexes between two revisions or paths | FR-E01–E03, E05, E06 |
| `scan PATH` | Report patterns in a source tree | FR-E04, E08 |
| `lint A` | Dialect pitfalls | FR-A14 |
| `check-cert FILE` | Verify a certificate independently | FR-G01 |
| `batch FILE` | Run many queries | FR-C13 |
| `repl` | Interactive mode | FR-F06 |
| `selftest` | Embedded known-answer suite | FR-G06 |
| `info` | Dialects, rules, error codes, support matrix (`--json`) | FR-F10 |

### Common options
| Option | Meaning |
|---|---|
| `-d, --dialect <ecma\|python\|go\|rust\|pcre2>` | Dialect for all patterns (default `ecma`) |
| `--dialect-a`, `--dialect-b` | Per-side dialect for two-pattern commands |
| `-f, --flags <letters>` | Flags: `i`, `m`, `s`, `u`, `x`, `a` |
| `--mode <full\|search>` | Matching mode (default `full`) |
| `--alphabet <unicode\|utf16\|bytes>` | Alphabet mode (default `unicode`; `utf16` is implied for `ecma` without `u`) |
| `--literal` | Treat arguments as `/body/flags` literals |
| `--file <path>` | Read patterns from file |
| `--limit-states`, `--limit-time`, `--limit-memory`, `--limit-repeat`, `--limit-length`, `--limit-depth`, `--limit-enumerate` | Resource limits |
| `--format <text\|json\|ndjson\|sarif\|markdown\|dot\|mermaid\|svg>` | Output format |
| `--seed <n>` | Seed for randomised features |
| `--cross-check` | Check evidence against installed reference engines |
| `--verify` | (`redos`) run attack inputs in real engines |
| `--engine <name>` | (`redos`) target engine model |
| `--budget-length`, `--budget-steps` | (`redos`) budget analysis |
| `--policy <file>` | (`review`, `scan`) policy file |
| `--stats`, `--verbose`, `--trace-limits` | Diagnostics |
| `--color <auto\|always\|never>` | Colour control |

### Exit codes
| Code | Meaning |
|---|---|
| 0 | Success: proven, equivalent, safe, or no findings under the policy |
| 1 | Negative verdict: not equivalent, vulnerable, widened/narrowed beyond policy, policy violation |
| 2 | Unknown: a limit was reached before a verdict |
| 3 | Usage or pattern syntax error |
| 4 | Unsupported construct |
| 5 | Evidence failure (certificate invalid, witness rejected, engine disagreement) |
| 6 | Environment error (file not found, unreadable, engine unavailable when `--require-engines`) |
| 70 | Internal error (a defect; the message asks for a report) |

### Example sessions
```
$ rexact equiv '(a|b)*' '(a*b*)*'
EQUIVALENT
  alphabet: unicode (Unicode <pinned version>)   mode: full
  certificate: 4 derivative pairs   (rexact check-cert verifies it)

$ rexact equiv '(ab|a)(c|bc)' 'a(bc|c)'
NOT EQUIVALENT
  shortest counterexample: "abbc"  U+0061 U+0062 U+0062 U+0063
  accepted by: first pattern only
  independent matcher: confirmed

$ rexact redos '(a+)+$' --verify
EXPONENTIAL (backtracking-ecma, backtracking-python, backtracking-pcre2)
  vulnerable part: (a+)+   columns 1–5
  attack: prefix "" + pump "a" × n + suffix "!"
  predicted steps: n=10 → 2,0xx   n=20 → 2,09x,xxx   n=30 → ...
  measured: node 0.4 s at n=24 ... (measured, node vX)
  linear engines (go, rust, re2): immune
  repair: a+$     proven equivalent; class LINEAR
```
(Numbers in the sample are placeholders for layout; real output reports exact figures.)

## 2. Library (Rust)

```rust
let a = Pattern::parse("(a|b)*", Dialect::Ecma, Flags::none())?;
let b = Pattern::parse("(a*b*)*", Dialect::Ecma, Flags::none())?;
match equiv(&a, &b, &Limits::default())? {
    Verdict::Equivalent { certificate } => { /* … */ }
    Verdict::NotEquivalent { counterexample, accepted_by } => { /* … */ }
    Verdict::Unknown { reason } => { /* … */ }
}
```
Requirements: all analyses are functions returning typed results; `Limits` is explicit; errors are `RexactError` with a `code()` method; no function prints; every public item has a doc example that compiles and runs.

## 3. WebAssembly and npm
The npm package exposes the same functions with JSON-serialisable arguments and results (`equiv`, `compare`, `witness`, `diff`, `simplify`, `dialects`, `explain`, `trace`, `redos`, `automaton`). Errors are thrown as objects with `code`, `message`, `span` and `remedy`.

## 4. Playground
| Pane | Content |
|---|---|
| **Equivalence** | Two pattern editors with dialect and flag selectors; verdict banner; counterexample with escapes; certificate download; "copy command" button |
| **ReDoS lab** | Pattern editor; classification; highlighted vulnerable span; attack builder (prefix, pump, suffix editable); step-growth chart; repair suggestions with equivalence badge |
| **Dialects** | Table of divergences with the distinguishing input and the cause |
| **Automaton** | Interactive state graph with minimised/unminimised toggle and truncation notice |
| **Explain & trace** | Plain-language description and step-through of a match |
| **Gallery** | Curated examples that each demonstrate one idea |
| **Share** | URL fragment holds all state; no server involved |

## 5. Output formats

### JSON (versioned)
Every result has: `schema` (version string), `command`, `verdict` (`proven`, `refuted`, `unknown`) plus a command-specific `result` (for example `EQUIVALENT`), `evidence` (certificate, counterexample or attack), `alphabet`, `mode`, `unicode_version`, `limits` (configured values and which, if any, was hit), `engine_models`, `seed`, `stats` when requested, and `warnings`. Strings that are not valid text are represented as arrays of code points.

### SARIF
One result per finding with rule identifiers `RXR-001…` (ReDoS classes, change classes, unresolved patterns), a physical location from the extractor, and the evidence in `properties`.

### Markdown
A table of changed patterns with change class, example input and risk class; suited to a pull-request comment.

### Text
Verdict first, then evidence, then statistics; escapes for non-printable characters; no colour when not a terminal.

## 6. Configuration file `rexact.toml`
```toml
[defaults]
dialect = "ecma"
mode = "search"

[limits]
states = 200000
time_ms = 5000
memory_mb = 1024

[review]
allow = ["EQUIVALENT", "NARROWED"]      # permitted change classes
max_class = "POLYNOMIAL"                  # worst permitted ReDoS class
max_input_length = 4096

[[ignore]]
path = "vendor/**"
reason = "third-party code, not owned"

[[ignore]]
pattern_id = "src/mail.rs:128"
reason = "input is bounded to 256 characters by the caller"
```
Every `ignore` entry **must** have a non-empty reason; otherwise configuration loading fails with `RX-C002`.

## 7. Source annotations
`// rexact: id=mail-local-part dialect=rust mode=full` before a pattern pairs it across revisions and fixes its dialect and mode. `// rexact: ignore reason="…"` suppresses findings for the next pattern and requires a reason.

## 8. GitHub Action and hooks
- **Action inputs:** `base`, `policy`, `format`, `fail-on`, `paths`. **Outputs:** `verdict`, `report-path`, `changed`, `new-risk`.
- **Pre-commit hook:** runs `review` on staged files against `HEAD`.
- **Other CI:** a documented command sequence and exit-code table.

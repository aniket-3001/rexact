# Rexact

**Prove, compare and stress-test regular expressions.**

Rexact answers four questions that developers ask about regular expressions every day and that sampling or eyeballing cannot answer reliably:

1. **Are these two patterns the same?** If yes, a checkable proof is produced. If no, the shortest input on which they disagree is produced.
2. **Can this pattern be made to hang my program?** If yes, an exact attack input and a predicted step count are produced, and a proven-equivalent safer rewrite is offered.
3. **Does this pattern mean the same thing in every language I run it in?** Where it does not, the first input that exposes the difference is produced.
4. **Did this change to a regex change its behaviour?** Run on two versions of a codebase, it classifies each changed pattern as equivalent, widened, narrowed or different, with example inputs.

Every verdict is one of three values: **proven**, **refuted with evidence**, or **unknown with a stated reason**. Rexact never guesses.

## Try it
**In the browser (nothing leaves your machine):** serve the `web/` folder with any static server after running `scripts/build-web.ps1`, for example `python -m http.server --directory web`, and open http://localhost:8000.

**Install**
```
cargo install rexact-cli            # the `rexact` program
npm install rexact-regex            # WebAssembly build for Node
pip install rexact                  # Python bindings (needs the binary on PATH)
```
Prebuilt binaries, WebAssembly modules, checksums and a bundle with the reference-engine helpers are on the
[releases page](https://github.com/aniket-3001/rexact/releases). More ways (Homebrew, Scoop, winget): [docs/INSTALL.md](docs/INSTALL.md).

**Examples**
```
$ rexact equiv '(ab|a)(c|bc)' 'a(bc|c)'
NOT EQUIVALENT
  shortest counterexample: "abbc"  U+0061 U+0062 U+0062 U+0063
  accepted by: first pattern only
  independent matcher: confirmed

$ rexact equiv '(a|b)*' '(a*b*)*' --cert proof.json && rexact check-cert proof.json
EQUIVALENT
VALID

$ rexact redos '(a+)+$' --verify
EXPONENTIAL (backtracking-ecma, backtracking-python, backtracking-pcre2)
  attack: prefix "" + pump "a" x n + suffix "b"
  repair: a+$  proven equivalent; class POLYNOMIAL(2)

$ rexact dialects '\d+'            # how each dialect reads the same text
$ rexact match-diff 'a|ab'         # leftmost-first vs leftmost-longest differ on "ab"
$ rexact review main HEAD          # classify regex changes in a pull request
$ rexact scan src/ --format sarif  # find risky patterns in a source tree
```
Dialects: `ecma`, `python`, `go`, `rust`, `pcre2`, `java`. Every command takes `--format json`; exit codes are in
[docs/06-interfaces.md](docs/06-interfaces.md). Current state and known gaps: [docs/STATUS.md](docs/STATUS.md).

## Who it is for
- Engineers refactoring or reviewing regular expressions.
- Security and platform engineers hunting for denial-of-service patterns.
- Teams that run the "same" pattern in several languages.
- Students and educators who want to see why a pattern behaves as it does.

## Documentation map
| File | Contents |
|---|---|
| [docs/01-vision-and-scope.md](docs/01-vision-and-scope.md) | Problem, goals, personas, use cases, scope boundaries |
| [docs/02-functional-requirements.md](docs/02-functional-requirements.md) | Every functional requirement, with identifiers and priorities |
| [docs/03-non-functional-requirements.md](docs/03-non-functional-requirements.md) | Correctness, performance, security, portability, usability, maintainability |
| [docs/04-project-rules.md](docs/04-project-rules.md) | The invariants the project must never violate |
| [docs/05-architecture.md](docs/05-architecture.md) | Components, data flow, algorithms, technology stack |
| [docs/06-interfaces.md](docs/06-interfaces.md) | Command line, library, web playground, output formats, exit codes |
| [docs/07-error-catalogue.md](docs/07-error-catalogue.md) | Every error code, its meaning and its remedy |
| [docs/08-verification-plan.md](docs/08-verification-plan.md) | How correctness is established and kept |
| [docs/09-limitations-and-non-goals.md](docs/09-limitations-and-non-goals.md) | What Rexact deliberately does not do |
| [docs/10-glossary.md](docs/10-glossary.md) | Terms used across the documents |
| [docs/11-delivery-plan.md](docs/11-delivery-plan.md) | Milestones, repository layout, definition of done, risks |
| [docs/12-acceptance-criteria.md](docs/12-acceptance-criteria.md) | Concrete scenarios and the requirement-to-verification matrix |
| [docs/13-syntax-support-matrix.md](docs/13-syntax-support-matrix.md) | Which syntax is supported in which dialect |

## Priority vocabulary
Requirements use **MUST**, **SHOULD** and **COULD**. A release is complete when every MUST is met and verified; SHOULD items are expected unless a documented reason exists; COULD items are optional extensions.

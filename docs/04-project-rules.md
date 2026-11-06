# 04 · Project rules

These are the invariants of the project. They apply to the code, the tests, the documentation and every release. A change that breaks a rule is a defect, regardless of what else it improves.

## Truthfulness

**RULE-01 · Three-valued verdicts.** Every decision has exactly three possible outcomes: proven, refuted with evidence, or unknown with a stated reason. There is no fourth "probably". When a limit is reached, the answer is unknown.

**RULE-02 · Evidence travels with the verdict.** A positive equivalence verdict carries a certificate. A negative one carries a counterexample. A vulnerability finding carries an attack input and a predicted growth. A verdict without its evidence is not emitted.

**RULE-03 · Evidence is re-checked.** Counterexamples are verified by an independent matcher before display. Certificates are verifiable by a checker that shares no code with the engine. A failed re-check is a hard error, never a warning.

**RULE-04 · Unknown is never promoted.** Unknown must not be converted to "equivalent" or "safe" by any downstream component, option or output format. Exit codes and machine formats keep the distinction.

**RULE-05 · No silent approximation.** If a construct cannot be handled exactly, the tool rejects it with an error code. It does not ignore it, treat it as something similar, or drop it.

**RULE-06 · Predictions are labelled.** Any number that is predicted rather than measured (step counts, growth classes) is labelled as predicted. Measured values are labelled as measured, with the engine and version.

## Behaviour

**RULE-07 · Fail loudly.** Invalid input, unsupported syntax and exceeded limits produce an error with a code, a position where applicable and a remedy. Nothing fails silently or with a generic message.

**RULE-08 · Bounded resources.** Every computation that depends on input size runs under explicit limits for states, time, memory, repetition expansion, pattern length and nesting depth. The limits are visible in the output.

**RULE-09 · Deterministic output.** The same input and options produce identical output on every platform and run. Randomness requires a reported seed. Ordering never depends on hash iteration or thread scheduling.

**RULE-10 · Dialect fidelity.** A pattern is interpreted by the rules of the dialect it was written for. Similar-looking constructs are not unified across dialects; differences are surfaced by the divergence analysis, not hidden.

**RULE-11 · Never execute scanned code.** Source files are parsed as text. No scanned content is evaluated, imported or run.

**RULE-12 · Offline and private.** The tool and the playground do not contact the network and do not collect telemetry. Patterns provided by users stay on their machine.

## Quality

**RULE-13 · Expected values come from outside the program.** Test expectations derive from reference engines, exhaustive enumeration, mathematical identities or hand-verified examples. They are never produced by running the code under test and recording the result. Recorded output is used only to guard the formatting of messages, never numeric or logical results.

**RULE-14 · Every claim has a test.** A statement in the documentation about behaviour, performance or coverage is registered with the test that proves it. Unproven statements are removed.

**RULE-15 · Every defect becomes a test.** A bug found by any means is reproduced by a new test before it is fixed, and the test stays.

**RULE-16 · Safe code only.** The core is free of unsafe code. Panics are treated as defects; fallible operations return errors.

**RULE-17 · One source of truth.** The support matrix, error catalogue and command reference are generated from the data structures the program uses.

**RULE-18 · Small, sharp dependencies.** A dependency is added only when its function is not part of the project's own value. The language-theory core (parsing, derivatives, automata, analysis, checking) is implemented in the project.

**RULE-19 · Stable contracts.** Exit codes, error codes, option names and JSON schemas change only with a version change and a documented migration.

**RULE-20 · Reproducible builds and data.** Generated tables (Unicode, support matrix) are produced by scripts stored in the repository and checked for drift in the build.

# Checker against interpreter on generated programs

Test: `checker_agrees_with_the_interpreter_on_generated_programs` in
`crates/unitlang/tests/checker.rs`. Run on 2026-12-17 with `cargo test --test checker`
(debug build, Apple Silicon Mac).

Each case is a straight-line program from a fixed-seed generator: five typed globals,
then three `let` or assignment statements built from literals, variables and every
operator. Half the cases are fully random; the other half are built to type-check,
with one node in 25 replaced by a random expression.

| Measure | Value |
|---|---|
| Programs | 3000 |
| Accepted by the checker | 1023 |
| Rejected by the checker | 1977 |
| Accepted programs that failed with a type or unit error at run time | 0 |
| Rejected programs without `&&`/`||` that ran cleanly | 0 |
| Test time | 0.16 s |

Accepted programs may still fail with division by zero, which the checker does not
look for (ADR 0005). The test fails if either side has 500 programs or fewer, so a
generator change cannot quietly stop exercising one direction.

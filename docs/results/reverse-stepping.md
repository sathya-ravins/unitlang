# Reverse stepping

Tests: `crates/unitlang/tests/stepper.rs`. Run on 2026-12-17 with `cargo test` (debug
build, Apple Silicon Mac).

For each program the test steps forwards to the end, saving a snapshot (frames with
their locals, stack, defined globals, output) after every instruction. It checks that
the final output and result match `vm::run`, then steps back one instruction at a
time and compares each snapshot with the one saved before that step. Finally it steps
forwards again and requires the same snapshots and the same final status.

| Measure | Value |
|---|---|
| Generated straight-line programs | 500 |
| Hand-written programs (each kind of state change, errors, recursion 300 deep), plus the example | 30 |
| Programs where a step back or the replay differed | 0 |
| Endless loop stopped at the step limit | 100,000 instructions |
| `stepper` test binary time (6 tests) | 3.73 s |

The first run failed on a generated program where `(-4) ^ 0.5` is NaN: the snapshots
matched, but `NaN != NaN` under `PartialEq`. The test now compares snapshots as debug
text (ADR 0007).

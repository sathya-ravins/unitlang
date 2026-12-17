# Bytecode VM against the interpreter

Tests: `crates/unitlang/tests/vm.rs`. Run on 2026-12-17 with `cargo test` (debug
build, Apple Silicon Mac).

Each program is parsed once and run by both `vm::run` and `interpreter::run`. The test
compares the printed output and the full result, including the error message, label
and span.

| Measure | Value |
|---|---|
| Generated straight-line programs (same generator as the checker test) | 3000 |
| Hand-written programs (scopes, loops, functions, errors), plus the example | 34 |
| Programs where output or error differed | 0 |
| Deepest recursion run by the VM in the tests | 9000 calls |
| Interpreter on the same 5000-call program | stops at 100 calls |
| `vm` test binary time (9 tests) | 0.74 s |

One hand-written case was dropped from the comparison because it differs on purpose:
unbounded recursion stops at 100 calls in the interpreter and 10,000 in the VM. It is
tested on its own in `runaway_recursion_stops_at_the_depth_limit`.

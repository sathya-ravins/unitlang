# Rust line coverage

Run on 2026-12-17 with `make coverage` (cargo-llvm-cov 0.9.4, rustc 1.100.1, debug
build, Apple Silicon Mac). It runs every test in the `unitlang` crate and fails if line
coverage drops below 80%.

`src/main.rs` (argument handling for the `check` and `run` commands, 34 lines) is left
out: no test runs the binary. The `unitlang-wasm` crate is not measured here; the
playground's Vitest suite covers it through the JavaScript bindings (`make web-test`).

| File | Lines | Missed | Line coverage |
|---|---|---|---|
| ast.rs | 98 | 9 | 90.82% |
| checker.rs | 449 | 60 | 86.64% |
| diagnostics.rs | 41 | 6 | 85.37% |
| interpreter.rs | 274 | 1 | 99.64% |
| lexer.rs | 39 | 0 | 100.00% |
| parser.rs | 422 | 6 | 98.58% |
| units.rs | 126 | 10 | 92.06% |
| value.rs | 148 | 9 | 93.92% |
| vm/mod.rs | 524 | 3 | 99.43% |
| vm/stepper.rs | 196 | 0 | 100.00% |
| **Total** | **2317** | **104** | **95.51%** |

Region coverage is 93.47% and function coverage 98.07% (203 of 207).

With `main.rs` included the totals are 94.13% of lines and 91.93% of regions.

## Gaps

The checker is the weakest file. Most of its 60 missed lines are diagnostics no test
triggers: assigning to an undeclared variable, defining a function twice, `unit` inside
a block, a call with the wrong number of arguments, and the two "unit power out of
range" overflow errors. Each needs one small test with a program that should be
rejected; the overflow cases need an exponent past `i32`.

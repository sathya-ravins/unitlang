# 4. Unit checks at run time in the tree-walking interpreter

Date: 2026-12-16

## Status

Accepted

## Context

The interpreter (milestone 3) comes before the static unit checker (milestone 4).
Without units the interpreter would happily print `5` for `3[m] + 2[s]`, and the
checker would then have nothing to be compared against.

The interpreter also recurses in Rust for every unitlang call, so deep recursion in a
program can overflow the host stack. The playground will run in WebAssembly, where the
default stack is about 1 MB.

## Decision

- Every number carries a `Dimension`: an exponent per base unit (`m/s^2` is
  `{m: 1, s: -2}`). `+`, `-` and comparisons need equal dimensions; `*` and `/` add
  and subtract exponents; `^` needs a dimensionless exponent, and a whole number when
  the base has a unit. A mismatch stops the program with a diagnostic at the operator.
- The seven SI base units (`m`, `s`, `kg`, `A`, `K`, `mol`, `cd`) are built in. Any
  other unit needs `unit name;` before it is used.
- Annotations (`let v: [m/s]`, parameter and return types) are checked when the value
  is bound. A variable keeps the type of its first value; assigning another unit fails.
- Functions see their own locals and the globals only (no closures, ADR 0002).
- Calls are limited to a depth of 100. 200 overflowed a 2 MB test thread in a debug
  build; 100 passes there and in a release build with a 1 MB stack.

## Consequences

- The static checker's tests can run each program through the interpreter as well: a
  program the checker accepts must not hit a unit error at run time.
- `sqrt` of an area cannot be written yet, since `[m^2] ^ 0.5` is rejected. Half powers
  would need rational exponents; left out with the rest of the frozen feature list.
- Recursion is shallow. The bytecode VM (milestone 5) keeps its call stack on the heap,
  which removes the Rust-stack limit for the playground.
- Division by zero is an error rather than `inf`, so a bad input shows where it happened.

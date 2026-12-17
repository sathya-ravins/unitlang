# 5. A static checker that is stricter than the interpreter

Date: 2026-12-17

## Status

Accepted

## Context

Milestone 4 adds a checker that runs before the interpreter. ADR 0004 set its target:
a program the checker accepts must not hit a type or unit error at run time. The
interpreter is dynamic in ways a single pass over the syntax tree cannot follow:
functions and units exist only once their declaration has run, functions read globals
when they are called rather than when they are declared, and a top-level `let` can
give an existing global a new type.

Doing flow analysis to track all of this would cost more code than the rest of the
checker and would be hard to explain in the playground.

## Decision

The checker walks the program once, in source order, and keeps the same scopes as the
interpreter. Where the order of execution matters it is stricter than the interpreter:

- `fn` and `unit` declarations must be at the top level. A function can call itself
  and any function declared above it, not one declared below.
- A function body is checked where it is declared, against the globals declared
  above it. A top-level `let` cannot change the type of an existing global.
- A function with a return type must end in `return` on every path. A `return`
  inside `while` does not count, because the loop may not run.
- The power of a quantity with a unit must be a whole number written in the source
  (`x ^ 2`, `x ^ -1`), since the result's unit depends on it. Dimensionless bases take
  any dimensionless power.
- Both sides of `&&` and `||` are checked, although the interpreter may skip the right.

It reports every error it finds, not only the first. An expression whose type cannot
be worked out after an error is marked unknown, and checks that meet an unknown type
stay quiet, so one mistake gives one diagnostic.

`unitlang run` checks before running; `unitlang check` only checks.

## Consequences

- A checked program can still stop at run time, but only for division by zero or
  recursion deeper than 100 calls. Both depend on values, not types.
- Mutual recursion is not possible. Allowing it would need function signatures
  collected before bodies are checked, plus a proof that the callee is declared by the
  time the call runs.
- The tests compare the two stages on 3000 generated programs (docs/results). For
  straight-line programs without `&&` or `||` the checker is also complete: everything
  it rejects fails in the interpreter too.
- The interpreter keeps its run-time checks. They cost little and still cover
  programs run without the checker, such as the interpreter's own tests.

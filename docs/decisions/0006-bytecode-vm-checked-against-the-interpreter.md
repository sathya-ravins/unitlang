# 6. A bytecode VM checked against the interpreter

Date: 2026-12-17

## Status

Accepted

## Context

The tree-walking interpreter recurses in Rust for every unitlang call, so recursion
stops at 100 calls (ADR 0004). The playground will run in WebAssembly with about 1 MB
of stack, and milestone 6 (reverse stepping) needs execution that can be paused and
inspected between small steps, which a recursive walker does not give.

The interpreter's scoping is decided while it runs: `let` at the top level defines a
global, inside a block it defines a local, and `fn` and `unit` statements only take
effect when they are reached. A VM that resolved everything ahead of time would reject
or accept programs the interpreter treats differently.

## Decision

- Compile each function body to a flat list of stack-machine instructions. A call
  pushes a `Frame` (function, instruction pointer, base of its local slots) onto a heap
  `Vec`; nothing recurses in Rust. Calls are capped at 10,000 to stop runaway recursion.
- Resolve locals at compile time to frame slots, by where their `let` sits in the
  source. Block scopes in the source are lexical, so this gives the same answer as the
  interpreter's run-time scope stack. Slots of a finished block are reused.
- Keep globals, functions and units as run-time lookups by an index into a name table,
  because their definitions are statements. Number literals resolve their unit when
  they run, for the same reason.
- Move `Value` and the operator rules into `value.rs`, used by both the interpreter
  and the VM.
- `unitlang run` uses the VM. The interpreter stays as the reference: the VM tests run
  every program through both and require the same output, the same error message and
  the same span.

## Consequences

- The only intended difference is the depth limit. Recursion 9,000 calls deep that
  the checker accepts now runs.
- The checker's generator moved to `tests/common` so both test binaries use it.
- The VM still clones a `Dimension` (a `BTreeMap`) for most arithmetic. That is fine
  for the playground; interning dimensions would be the first change if speed mattered.
- The generated programs are straight-line, so calls and scopes are covered only by
  hand-written cases. A generator for functions and blocks would widen the comparison.

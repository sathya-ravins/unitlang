# 8. Line steps from instruction spans, and a JSON boundary for the playground

Date: 2026-12-17

## Status

Accepted

## Context

The playground steps through a program in the browser. One VM instruction is too
small a step for a reader: `let d = range(v, 1.0);` is eight instructions. Stepping
should move one source line at a time, forwards and backwards (ADR 0007), with
single instructions still available.

Only some instructions carried a span (those that can fail), so there was no way to
tell which line an arbitrary instruction came from.

The Rust state also has to reach JavaScript. wasm-bindgen can export a class per
value type, or the Rust side can serialise the whole state for each redraw.

## Decision

- Every compiled `Function` has `spans`, parallel to `code`: the span of the
  statement each instruction came from. `if` and `while` headers use the condition's
  span, so a multi-line `if` does not put its jumps on its first line. Jumps that end
  a block (the jump over an `else`, the jump back to a `while` header) and a
  function's implicit return use the block's closing `}`. `Halt` sits just after the
  last statement.
- `Stepper::step_line` runs until the next instruction is on another line or in
  another call frame. The key is (frame depth, line), so entering a call stops on the
  callee's first line ("step into") and a recursive call on one line is still a new
  stop. A whole one-line loop is one step.
- `Stepper::step_back_line` undoes to the first instruction of the previous line run.
  Each undo record already holds the frame that was on top before its instruction ran,
  so the line of each earlier position is known without stepping forwards again.
  Because forward stops are exactly the starts of runs of equal keys, stepping back
  by line retraces the forward stops in reverse; the tests check this on the example
  and 200 generated programs.
- A separate crate, `unitlang-wasm`, wraps `Stepper` in one exported `Session` class.
  Its `state()` returns JSON (status, error, line, frames, stack, globals, output).
  Parse and checker errors are thrown as a JSON array. The playground redraws the
  whole panel after each step, so one `JSON.parse` per step is the only cost, and the
  JSON shape is the whole contract between the two sides.
- The session logic is ordinary Rust (`Session::open`, `Session::state`), tested
  natively with `cargo test`; the wasm-bindgen methods only convert to JSON.
- wasm-bindgen is pinned exactly (`=0.2.130`) because the CLI that writes the
  JavaScript glue refuses a different crate version.

## Consequences

- The stop on the `}` before an `else` is visible: after the taken branch, one line
  step shows the closing brace, then the line after the `if`. Debuggers commonly do
  the same; it shows where control leaves the block.
- Locals are shown by slot, without names: `Position` does not carry them. Adding
  names means recording each slot's name in the compiler, which is a later change.
- The release wasm is 448 KB before any size optimisation (no `wasm-opt` run yet).

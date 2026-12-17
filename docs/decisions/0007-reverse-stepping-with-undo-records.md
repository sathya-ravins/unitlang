# 7. Reverse stepping with per-instruction undo records

Date: 2026-12-17

## Status

Accepted

## Context

The playground should step backwards as well as forwards through a running program.
The bytecode VM (ADR 0006) already runs in small steps with all of its state in plain
`Vec`s and sets, so the question is what to keep so a step can be undone.

Two options: save a full snapshot of the machine before every instruction, or save
only what the next instruction can change. A snapshot costs as much as the whole
state (every local, global and the output so far) on every instruction; a delta costs
what one instruction touches.

## Decision

- Split the VM's loop into `step`, which runs one instruction. `vm::run` calls it in a
  loop and records nothing, so ordinary runs pay no cost for stepping.
- `Stepper` takes an `Undo` record before each instruction and keeps them in a `Vec`.
  The record is worked out from the instruction alone, before it runs: the top frame,
  the stack values it may pop, the local slot or global it may write, the output
  length, and any function or unit it defines. `Call` records the locals length;
  `Return` saves the returning frame's locals.
- Because the record is taken before the instruction runs, undoing a step that failed
  halfway (for example a `Binary` that popped both operands and then found a unit
  mismatch) restores the machine exactly. The playground can step back out of an error.
- Cap the history at 100,000 instructions. At the cap `Stepper` stops with
  `Status::StepLimit`, so an endless loop in the playground stops instead of using up
  browser memory. Stepping back from the cap works.
- The VM now owns its bytecode (`Rc<Bytecode>`) and output `String`, so a `Stepper`
  can be held across calls from JavaScript without borrowing.

## Consequences

- Tests walk each program forwards to the end, then back to the start, and require
  every step back to restore the snapshot taken before that step. A second forward
  walk must repeat the first, which checks state the snapshot does not show (declared
  units, defined functions).
- Snapshots are compared as debug text in the tests, because a quantity can be NaN
  and NaN is not equal to itself.
- `Return` is the one instruction whose record grows with the program: it copies the
  frame's locals. Deep recursion that is stepped through therefore holds one copy of
  each frame's locals per return.
- Stepping is per instruction, not per source line. Grouping instructions into source
  steps is left to the playground, which can use the spans already on the instructions.

# unitlang

A small language where units of measure are part of the type system, with a browser playground that can step backwards through execution.

**Status:** built and tested locally. It has a lexer, parser, tree-walking interpreter, type and unit
checker, bytecode VM, reverse stepping, WASM playground. The plan is in
[docs/spec.yaml](docs/spec.yaml).

```
let g = 9.81[m/s^2];

fn range(speed: [m/s], launch_sin2: []) -> [m] {
    return speed * speed * launch_sin2 / g;
}
```

Units go in brackets after a number; [ADR 0002](docs/decisions/0002-bracketed-units-and-one-number-type.md)
explains why and lists the frozen feature set.

## Running locally

Needs Rust 1.85 or later (Homebrew `rustup` is keg-only, so the Makefile puts it on `PATH`).

```bash
make lint   # rustfmt, clippy (pedantic), style check
make test   # unit and snapshot tests
make coverage  # line coverage of the language crate, fails under 80% (cargo-llvm-cov)
make check  # lint, test, gitleaks, trivy
```

Check a program, or check and then run it on the bytecode VM:

```bash
cargo run -q -- check examples/projectile.ul
cargo run -q -- run examples/projectile.ul   # past the fence: 40.77471967380224 m
```

The checker rejects `3[m] + 2[s]` before anything runs, even in a branch that never
executes, and reports every error rather than the first. To do that without flow
analysis it is stricter than the interpreter in a few places: functions and units are
declared at the top level and above their first use, and a power of a quantity with a
unit is a number written in the source. [ADR 0005](docs/decisions/0005-static-checker-stricter-than-the-interpreter.md)
lists the rules. On 3000 generated programs, none that the checker accepted hit a type
or unit error at run time ([results](docs/results/checker-agreement.md)).

Units are checked again as the program runs. The tree-walking interpreter recurses in
Rust and stops at 100 nested calls ([ADR 0004](docs/decisions/0004-runtime-unit-checks-in-the-interpreter.md)).
`run` uses a bytecode VM instead: calls push frames onto a heap `Vec`, so recursion
goes 10,000 calls deep. The interpreter stays as the reference the VM is tested
against; on 3000 generated programs and 33 hand-written ones they print the same
output and stop with the same error at the same span
([results](docs/results/vm-agreement.md), [ADR 0006](docs/decisions/0006-bytecode-vm-checked-against-the-interpreter.md)).

`vm::Stepper` runs the same VM one instruction at a time and keeps an undo record per
instruction, so execution can step backwards, including out of an error. Each record
holds only what that instruction can change. On 500 generated programs and 30
hand-written ones, stepping back to the start restored every earlier state and a replay
matched the first run ([results](docs/results/reverse-stepping.md),
[ADR 0007](docs/decisions/0007-reverse-stepping-with-undo-records.md)). History stops
at 100,000 instructions, so an endless loop ends with a step-limit status.

## Playground

**Try it:** <https://sathya-ravins.github.io/unitlang/>. CI publishes it to GitHub Pages after
every green push to `main`.

`web/` is a single page in strict TypeScript with no framework. The `unitlang-wasm`
crate compiles the checker and the stepping VM to WebAssembly, and the page draws
everything from one JSON state per step ([ADR 0008](docs/decisions/0008-line-steps-and-a-json-boundary-for-the-playground.md)).
It rechecks the program 250 ms after typing stops and underlines each problem in
the source; the line that runs next is highlighted. Buttons step forwards or back by
line or by instruction, run to the end, or rewind. Panels show the call frames (locals
by slot number, since the VM does not record their names yet), the operand stack,
globals and printed output.

```bash
brew install wasm-bindgen   # must match the crate's pinned 0.2.130
make web-test               # builds the wasm module, then ESLint, tsc and Vitest
make web-e2e                # Playwright in Chromium against the production build
make web-dev                # serves the playground on localhost:5173
```

![The playground paused inside range(), with its frame, the operand stack and globals](docs/images/playground.png)

The Vitest suite tests the JSON decoders, the editor's highlight layout and the panel
text, and drives the real wasm module through the decoders in Node. Five Playwright
tests load the production build in Chromium: run the example to the end and rewind,
step into `range` and back out by line, type a unit error and see it underlined, use
the buttons from the keyboard, and check the page with axe against WCAG 2.2 AA. The
first axe run found the source textarea had no accessible name; it now has one. The
screenshot above comes from the same suite (`UPDATE_SCREENSHOT=1 npx playwright test`).
The editor does not wrap long lines, so the example's first comment is cut off at
this width. The release build is 418 KB of wasm (143 KB gzipped) and 10 KB of JavaScript.

Snapshot tests use [insta](https://insta.rs). After an intended change to output,
rerun with `INSTA_UPDATE=always` and review the diff in `tests/snapshots/` before
committing.

## What I learned

### Technical

### Design decisions I'd revisit

### What surprised me

# unitlang

A small language where units of measure are part of the type system, with a browser playground that can step backwards through execution.

**Status:** building. Done: lexer. Next: parser, interpreter, unit checker,
bytecode VM, reverse stepping, WASM playground. The plan is in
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
make check  # lint, test, gitleaks, trivy
```

Snapshot tests use [insta](https://insta.rs). After an intended change to output,
rerun with `INSTA_UPDATE=always` and review the diff in `tests/snapshots/` before
committing.

## What I learned

### Technical

### Design decisions I'd revisit

### What surprised me

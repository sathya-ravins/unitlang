//! Reverse stepping is tested by walking each program forwards to the end, then back
//! to the start: every step back must restore exactly the snapshot taken before that
//! step. A second forward walk must then repeat the first one, which also catches
//! state the snapshot does not show, such as declared units and defined functions.

use unitlang::diagnostics::Diagnostic;
use unitlang::parser::parse;
use unitlang::vm::{self, MAX_RECORDED_STEPS, Status, Stepper};

mod common;
use common::{XorShift, random_program};

/// Snapshots are compared as their debug text: a quantity can be NaN (`(-4) ^ 0.5`),
/// and NaN is never equal to itself under `PartialEq`.
fn seen(stepper: &Stepper) -> String {
    format!("{:?}", stepper.snapshot())
}

fn walk_forward(stepper: &mut Stepper) -> Vec<String> {
    let mut snapshots = vec![seen(stepper)];
    while *stepper.status() == Status::Running {
        stepper.step();
        snapshots.push(seen(stepper));
    }
    snapshots
}

fn assert_rewinds(source: &str) {
    let program = parse(source).unwrap_or_else(|_| panic!("source should parse:\n{source}"));
    let mut stepper = Stepper::new(&program);
    let forward = walk_forward(&mut stepper);
    let stopped = stepper.status().clone();

    // Stepping must end where an uninterrupted run ends.
    let mut out = String::new();
    let run_result = vm::run(&program, &mut out);
    let step_result: Result<(), Diagnostic> = match &stopped {
        Status::Halted => Ok(()),
        Status::Failed(diagnostic) => Err(diagnostic.clone()),
        other => panic!("{other:?} while stepping:\n{source}"),
    };
    assert_eq!(
        step_result, run_result,
        "stepping and running differ:\n{source}"
    );
    assert_eq!(stepper.snapshot().output, out);

    for (back, expected) in forward.iter().rev().skip(1).enumerate() {
        assert!(stepper.step_back(), "step back {back} refused:\n{source}");
        assert_eq!(
            &seen(&stepper),
            expected,
            "step back {back} differs:\n{source}"
        );
        assert_eq!(*stepper.status(), Status::Running);
    }
    assert!(
        !stepper.step_back(),
        "stepped back past the start:\n{source}"
    );

    assert_eq!(
        walk_forward(&mut stepper),
        forward,
        "replay differs:\n{source}"
    );
    assert_eq!(*stepper.status(), stopped);
}

#[test]
fn example_program_rewinds() {
    assert_rewinds(include_str!("../../../examples/projectile.ul"));
}

#[test]
fn generated_programs_rewind() {
    let mut rng = XorShift::seeded();
    for case in 0..500 {
        assert_rewinds(&random_program(&mut rng, case % 2 == 0));
    }
}

/// Each source exercises one kind of state an instruction can change, including
/// instructions that fail after they have already popped their operands.
#[test]
fn every_kind_of_state_change_rewinds() {
    for source in [
        "let x = 1[m];\nx = 2[m];\nprint(x);",
        "let x = 1[m];\nif true {\n    let x = true;\n    let y = x;\n    print(y);\n}\nprint(x);",
        "let i = 0;\nwhile i < 4 {\n    let sq = i * i;\n    print(sq);\n    i = i + 1;\n}",
        "print(false && 1, true || 1);",
        "print(1[m] + 2[s]);",
        "print(-true);",
        "if 1 {\n}",
        "let n = 1[m];\nn = 2[s];",
        "if true {\n    let n = 1[m];\n    n = true;\n}",
        "m = 3;",
        "unit apple;\nprint(3[apple] * 2[apple/s]);",
        "unit apple;\nunit apple;",
        "unit m;",
        "print(1[pear]);",
        "let x = print(1);",
        "let v: [m/s] = 3[m];",
        "return 1[m];",
        "fn fact(n: []) -> [] {\n    if n <= 1 {\n        return 1;\n    }\n    return n * fact(n - 1);\n}\nprint(fact(10));",
        "fn bump() {\n    total = total + 1[m];\n}\nlet total = 0[m];\nbump();\nbump();\nprint(total);",
        "fn shadow(x: [m]) -> [m] {\n    let x = x * 2;\n    return x;\n}\nprint(shadow(1[m]));",
        "fn outer() {\n    fn inner() -> [] {\n        return 7;\n    }\n}\nouter();\nprint(inner());",
        "fn outer() {\n}\nfn outer() {\n}",
        "fn print() {\n}",
        "later();\nfn later() {\n}",
        "fn two(a: [], b: []) {\n}\ntwo(1);",
        "fn speed(d: [m], t: [s]) -> [m/s] {\n    return d / t;\n}\nprint(speed(2[s], 1[s]));",
        "fn f() -> [m] {\n    return 1[s];\n}\nf();",
        "fn f() -> [m] {\n}\nf();",
        "fn down(n: []) -> [] {\n    if n == 0 {\n        return 0;\n    }\n    return 1 + down(n - 1);\n}\nprint(down(300));",
    ] {
        assert_rewinds(source);
    }
}

#[test]
fn snapshot_shows_each_frame_with_its_locals() {
    let source = "fn twice(d: [m]) -> [m] {\n    let doubled = d * 2;\n    return doubled;\n}\nlet total = twice(3[m]);";
    let mut stepper = Stepper::new(&parse(source).expect("parses"));
    while stepper.snapshot().frames.len() < 2 {
        stepper.step();
    }
    let inside = stepper.snapshot();
    assert_eq!(inside.frames[0].function, None);
    assert_eq!(inside.frames[1].function.as_deref(), Some("twice"));
    assert_eq!(inside.frames[1].ip, 0);
    assert_eq!(inside.frames[1].locals.len(), 2, "parameter and one `let`");

    while *stepper.status() == Status::Running {
        stepper.step();
    }
    let done = stepper.snapshot();
    assert_eq!(done.frames.len(), 1);
    assert_eq!(done.globals.len(), 1);
    assert_eq!(done.globals[0].0, "total");
    assert_eq!(done.globals[0].1.to_string(), "6 m");
}

#[test]
fn endless_loop_stops_at_the_step_limit_and_can_step_back() {
    let mut stepper = Stepper::new(&parse("while true {\n}").expect("parses"));
    while *stepper.status() == Status::Running {
        stepper.step();
    }
    assert_eq!(*stepper.status(), Status::StepLimit);
    assert_eq!(stepper.steps_taken(), MAX_RECORDED_STEPS);

    assert!(stepper.step_back());
    assert_eq!(*stepper.status(), Status::Running);
    assert_eq!(*stepper.step(), Status::Running);
    assert_eq!(*stepper.step(), Status::StepLimit);
}

#[test]
fn stepping_after_the_end_changes_nothing() {
    let mut stepper = Stepper::new(&parse("print(1);").expect("parses"));
    while *stepper.status() == Status::Running {
        stepper.step();
    }
    let (steps, snapshot) = (stepper.steps_taken(), stepper.snapshot());
    assert_eq!(*stepper.step(), Status::Halted);
    assert_eq!(stepper.steps_taken(), steps);
    assert_eq!(stepper.snapshot(), snapshot);
}

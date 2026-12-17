//! Stepping by source line, as the playground's Step and Back buttons do. Going
//! forwards and then backwards by line must stop at the same places in reverse.

use unitlang::parser::parse;
use unitlang::vm::{LineIndex, Status, Stepper, compile};

mod common;
use common::{XorShift, random_program};

const PROJECTILE: &str = include_str!("../../../examples/projectile.ul");

/// Where each line step stops: the line about to run and the visible state.
fn line_stops(stepper: &mut Stepper, lines: &LineIndex) -> Vec<(usize, String)> {
    let stop = |stepper: &Stepper| {
        (
            lines.line(stepper.current_span().start),
            format!("{:?}", stepper.snapshot()),
        )
    };
    let mut stops = vec![stop(stepper)];
    while *stepper.status() == Status::Running {
        stepper.step_line(lines);
        stops.push(stop(stepper));
    }
    let mut back = vec![stops.last().expect("at least the start").clone()];
    while stepper.step_back_line(lines) {
        back.push(stop(stepper));
    }
    back.reverse();
    assert_eq!(
        back, stops,
        "stepping back by line must retrace the way forward"
    );
    stops
}

#[test]
fn line_index_maps_offsets_to_lines() {
    let lines = LineIndex::new("ab\ncd\n\nef");
    let found: Vec<usize> = [0, 2, 3, 5, 6, 7, 9, 40]
        .into_iter()
        .map(|offset| lines.line(offset))
        .collect();
    assert_eq!(found, [0, 0, 1, 1, 2, 3, 3, 3]);
}

#[test]
fn projectile_steps_through_the_call_and_the_taken_branch() {
    let program = parse(PROJECTILE).expect("example parses");
    let lines = LineIndex::new(PROJECTILE);
    let stops = line_stops(&mut Stepper::new(&program), &lines);
    let visited: Vec<usize> = stops.iter().map(|(line, _)| *line).collect();
    // 0-based: `let g`, `fn range`, `let v`, `let d` (calls into line 4 and comes
    // back to store the result), the `if`, the taken `print`, the `}` that jumps
    // over the else branch, and the end of the program, once before `Halt` runs and
    // once after.
    assert_eq!(visited, [1, 3, 7, 8, 4, 8, 9, 10, 11, 13, 13]);
}

#[test]
fn a_one_line_loop_is_one_step() {
    let source = "let i = 0;\nwhile i < 5 { i = i + 1; }\nprint(i);";
    let lines = LineIndex::new(source);
    let stops = line_stops(&mut Stepper::new(&parse(source).expect("parses")), &lines);
    let visited: Vec<usize> = stops.iter().map(|(line, _)| *line).collect();
    assert_eq!(visited, [0, 1, 2, 2]);
}

#[test]
fn recursion_on_one_line_stops_at_each_call() {
    let source = "fn down(n: []) -> [] { if n > 0 { return down(n - 1); } return n; }\ndown(2);";
    let lines = LineIndex::new(source);
    let stops = line_stops(&mut Stepper::new(&parse(source).expect("parses")), &lines);
    let entered = stops
        .windows(2)
        .filter(|pair| pair[0].0 != pair[1].0)
        .count();
    // Line 0 runs at three call depths, so stepping enters and leaves it each time
    // rather than treating the whole recursion as one line.
    assert!(stops.len() > 6, "only {} stops: {stops:?}", stops.len());
    assert!(entered >= 2);
}

#[test]
fn generated_programs_retrace_by_line_and_have_a_span_per_instruction() {
    let mut rng = XorShift::seeded();
    for _ in 0..200 {
        let source = random_program(&mut rng, false);
        let program = parse(&source).unwrap_or_else(|_| panic!("parses:\n{source}"));
        for function in compile(&program).functions {
            assert_eq!(function.code.len(), function.spans.len());
        }
        line_stops(&mut Stepper::new(&program), &LineIndex::new(&source));
    }
}

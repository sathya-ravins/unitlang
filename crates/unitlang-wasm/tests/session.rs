//! The playground session, tested natively: the wasm-bindgen wrappers only turn
//! these results into JSON or a thrown string.

use unitlang_wasm::Session;

const PROJECTILE: &str = include_str!("../../../examples/projectile.ul");

fn open(source: &str) -> Session {
    Session::open(source).unwrap_or_else(|problems| panic!("{problems:?}"))
}

#[test]
fn a_unit_error_is_reported_before_anything_runs() {
    let Err(problems) = Session::open("let x = 1[m] + 2[s];") else {
        panic!("adding metres to seconds should not check");
    };
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 0);
    assert!(problems[0].rendered.contains("playground.ul"));
    assert!(problems[0].start < problems[0].end);
}

#[test]
fn every_parse_error_is_reported() {
    let Err(problems) = Session::open("let = 1;\nlet y = ;") else {
        panic!("should not parse");
    };
    assert_eq!(
        problems.iter().map(|p| p.line).collect::<Vec<_>>(),
        [0, 1],
        "{problems:?}"
    );
}

#[test]
fn running_to_the_end_prints_and_rewinding_returns_to_the_start() {
    let mut session = open(PROJECTILE);
    let start = session.state_json();
    session.run_to_end();
    let done = session.state();
    assert_eq!(done.status, "halted");
    assert!(
        done.output.starts_with("past the fence: 40.7"),
        "{}",
        done.output
    );
    assert_eq!(done.globals.len(), 3, "g, v and d");
    assert!(done.steps > 20);

    session.rewind();
    assert_eq!(session.state_json(), start);
    assert!(
        !session.step_back_line(),
        "nothing before the first instruction"
    );
}

#[test]
fn line_steps_show_the_call_frame() {
    let mut session = open(PROJECTILE);
    let mut lines = vec![session.state().line];
    let mut deepest = 0;
    while session.state().status == "running" {
        session.step_line();
        let state = session.state();
        deepest = deepest.max(state.frames.len());
        lines.push(state.line);
    }
    assert_eq!(lines[..5], [1, 3, 7, 8, 4]);
    assert_eq!(deepest, 2, "`range` runs in its own frame");
}

#[test]
fn a_run_time_failure_is_a_problem_with_a_line() {
    // Unbounded recursion checks, then passes the call depth limit at run time.
    let mut session = open("fn f(n: []) -> [] { return f(n + 1); }\nf(0);");
    session.run_to_end();
    let state = session.state();
    assert_eq!(state.status, "failed");
    let error = state.error.expect("a failed run carries its error");
    assert_eq!(error.line, 0);

    let json: serde_json::Value = serde_json::from_str(&session.state_json()).expect("JSON");
    assert_eq!(json["status"], "failed");
    assert!(json["error"]["message"].is_string());
    assert!(
        json["frames"]
            .as_array()
            .is_some_and(|frames| frames.len() > 1)
    );
}

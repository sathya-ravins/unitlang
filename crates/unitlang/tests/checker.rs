use unitlang::checker::check;
use unitlang::diagnostics::Diagnostic;
use unitlang::interpreter::run;
use unitlang::parser::parse;

mod common;
use common::{XorShift, random_program};

/// Run-time errors a checked program may still hit (ADR 0005).
const ALLOWED_RUN_TIME_ERRORS: [&str; 2] = ["division by zero", "recursion deeper than 100 calls"];

fn errors(source: &str) -> Vec<Diagnostic> {
    let program = parse(source).expect("source should parse");
    check(&program).expect_err("checker should reject the program")
}

fn messages(source: &str) -> Vec<String> {
    errors(source).into_iter().map(|d| d.message).collect()
}

fn accepts(source: &str) -> bool {
    check(&parse(source).expect("source should parse")).is_ok()
}

#[test]
fn example_program_is_accepted() {
    assert!(accepts(include_str!("../../../examples/projectile.ul")));
}

#[test]
fn adding_metres_to_seconds_is_rejected_before_it_runs() {
    let source = "let d = 3[m];\nlet t = 2[s];\nprint(d + t);\n";
    let rendered: Vec<String> = errors(source)
        .iter()
        .map(|d| d.render("input.ul", source))
        .collect();
    insta::assert_snapshot!(rendered.join(""));
}

#[test]
fn errors_in_branches_that_never_run_are_found() {
    // The interpreter never reaches this line; the checker still rejects it.
    let source = "if false {\n    print(1[m] + 1[s]);\n}";
    let mut out = String::new();
    assert!(run(&parse(source).unwrap(), &mut out).is_ok());
    assert_eq!(messages(source), ["cannot add [m] and [s]"]);
}

#[test]
fn every_error_is_reported_once() {
    let source = "\
let x = 1[m] + 1[s];
let y = x * 2;
print(y + 1[kg]);
let v: [m/s] = 3[m];
print(undefined_name);
";
    assert_eq!(
        messages(source),
        [
            "cannot add [m] and [s]",
            "`v` is declared [m/s] but given [m]",
            "undefined variable `undefined_name`",
        ]
    );
}

#[test]
fn units_flow_through_functions() {
    assert!(accepts(
        "fn speed(d: [m], t: [s]) -> [m/s] {\n    return d / t;\n}\nlet v: [m/s] = speed(10[m], 2[s]);\nprint(v * 3[s] + 1[m]);"
    ));
    assert_eq!(
        messages(
            "fn speed(d: [m], t: [s]) -> [m/s] {\n    return d / t;\n}\nprint(speed(2[s], 1[s]));"
        ),
        ["argument `d` of `speed` must be [m], found [s]"]
    );
    assert_eq!(
        messages("fn f() -> [m] {\n    return 1[s];\n}"),
        ["`f` must return [m], but this returns [s]"]
    );
}

#[test]
fn every_path_must_return_a_declared_type() {
    assert!(accepts(
        "fn sign(x: []) -> [] {\n    if x < 0 {\n        return -1;\n    } else {\n        return 1;\n    }\n}"
    ));
    assert_eq!(
        messages("fn sign(x: []) -> [] {\n    if x < 0 {\n        return -1;\n    }\n}"),
        ["`sign` can reach its end without returning []"]
    );
    assert_eq!(
        messages("fn f() -> bool {\n    while true {\n        return true;\n    }\n}"),
        ["`f` can reach its end without returning bool"]
    );
}

#[test]
fn recursion_and_loops_are_accepted() {
    let source = "\
fn fact(n: []) -> [] {
    if n <= 1 {
        return 1;
    }
    return n * fact(n - 1);
}
let i = 0;
let total = 0[m];
while i < 4 {
    total = total + 1.5[m];
    i = i + 1;
}
print(total, \" \", fact(5));
";
    assert!(accepts(source));
}

#[test]
fn powers_of_units_need_a_whole_number_literal() {
    assert!(accepts(
        "let area = 3[m] ^ 2;\nlet rate = 2[s] ^ -1;\nprint(area * rate);"
    ));
    assert!(accepts("let n = 0.5;\nprint(2 ^ n);"));
    assert_eq!(
        messages("print(4[m^2] ^ 0.5);"),
        ["cannot raise [m^2] to the power 0.5"]
    );
    assert_eq!(
        messages("let n = 2;\nprint(3[m] ^ n);"),
        ["the power of [m] must be a number written in the source"]
    );
    assert_eq!(
        messages("print(2 ^ 1[s]);"),
        ["a power must be dimensionless, found [s]"]
    );
}

#[test]
fn stricter_than_the_interpreter_where_order_matters() {
    // Each of these runs in the interpreter, but proving it safe would need flow analysis.
    assert_eq!(
        messages("if true {\n    fn f() {\n    }\n}"),
        ["`fn` must be at the top level"]
    );
    assert_eq!(
        messages("fn a() {\n    b();\n}\nfn b() {\n}\na();"),
        ["undefined function `b`"]
    );
    assert_eq!(
        messages("let g = 1[m];\nlet g = 1[s];"),
        ["global `g` already holds [m]; this `let` gives it [s]"]
    );
}

#[test]
fn a_global_retyped_after_a_function_would_break_it() {
    // Why the rule above exists: without it, `f` was checked against `g: [m]`.
    let source = "let g = 1[m];\nfn f() -> [m] {\n    return g;\n}\nlet g = true;\nprint(f());";
    let mut out = String::new();
    assert!(run(&parse(source).unwrap(), &mut out).is_err());
    assert!(!accepts(source));
}

#[test]
fn names_follow_the_interpreter_scopes() {
    assert_eq!(
        messages("fn peek() -> [m] {\n    return hidden;\n}"),
        ["undefined variable `hidden`"]
    );
    assert_eq!(
        messages("if true {\n    let inner = 1;\n}\nprint(inner);"),
        ["undefined variable `inner`"]
    );
    assert_eq!(
        messages("unit apple;\nunit apple;\nprint(1[pear]);"),
        ["unit `apple` is already defined", "unknown unit `pear`"]
    );
    assert_eq!(messages("return 1;"), ["`return` outside a function"]);
    assert_eq!(
        messages("fn f() {\n}\nlet x = f();\nprint(x);"),
        ["`x` would hold no value"]
    );
}

/// Straight-line programs from a fixed-seed generator, run through both stages.
///
/// Soundness: if the checker accepts, the interpreter may only fail with an allowed
/// error. Completeness: every statement runs, so if the checker rejects, the
/// interpreter must fail too, unless `&&` or `||` skipped the bad operand.
#[test]
fn checker_agrees_with_the_interpreter_on_generated_programs() {
    let mut rng = XorShift::seeded();
    let (mut accepted, mut rejected) = (0, 0);
    for case in 0..3000 {
        // Fully random programs are mostly ill-typed; typed ones are mostly accepted.
        let source = random_program(&mut rng, case % 2 == 0);
        let program = parse(&source).unwrap_or_else(|_| panic!("generated bad syntax:\n{source}"));
        let mut out = String::new();
        let ran = run(&program, &mut out);
        if check(&program).is_ok() {
            accepted += 1;
            if let Err(error) = ran {
                assert!(
                    ALLOWED_RUN_TIME_ERRORS.contains(&error.message.as_str()),
                    "checked program failed with `{}`:\n{source}",
                    error.message
                );
            }
        } else {
            rejected += 1;
            let short_circuits = source.contains("&&") || source.contains("||");
            assert!(
                ran.is_err() || short_circuits,
                "rejected program ran cleanly:\n{source}"
            );
        }
    }
    // Both sides of the property must be exercised for the test to mean anything.
    assert!(
        accepted > 500 && rejected > 500,
        "{accepted} accepted, {rejected} rejected"
    );
}

use unitlang::diagnostics::Diagnostic;
use unitlang::interpreter::run;
use unitlang::parser::parse;

fn output(source: &str) -> String {
    let program = parse(source).expect("source should parse");
    let mut out = String::new();
    run(&program, &mut out).unwrap_or_else(|d| panic!("run failed: {}", d.message));
    out
}

fn run_error(source: &str) -> Diagnostic {
    let program = parse(source).expect("source should parse");
    let mut out = String::new();
    run(&program, &mut out).expect_err("program should fail at run time")
}

fn rendered_error(source: &str) -> String {
    run_error(source).render("input.ul", source)
}

#[test]
fn example_program_prints_the_range() {
    let source = include_str!("../../../examples/projectile.ul");
    insta::assert_snapshot!(output(source));
}

#[test]
fn units_combine_through_multiplication_and_division() {
    assert_eq!(output("print(3[m] * 2[m]);"), "6 m^2\n");
    assert_eq!(output("print(10[m] / 2[s]);"), "5 m/s\n");
    assert_eq!(output("print(2[m/s] * 3[s]);"), "6 m\n");
    assert_eq!(output("print(6[m] / 2[m]);"), "3\n");
    assert_eq!(output("print(2[kg] * 9.81[m/s^2]);"), "19.62 kg*m/s^2\n");
}

#[test]
fn powers_scale_unit_exponents() {
    assert_eq!(output("print(3[m] ^ 2);"), "9 m^2\n");
    assert_eq!(output("print(2[s] ^ -1);"), "0.5 1/s\n");
    assert_eq!(output("print(2 ^ 0.5 > 1.41);"), "true\n");
}

#[test]
fn adding_metres_to_seconds_is_an_error() {
    insta::assert_snapshot!(rendered_error(
        "let d = 3[m];\nlet t = 2[s];\nprint(d + t);\n"
    ));
}

#[test]
fn comparison_needs_matching_units() {
    let error = run_error("print(1[m] < 1[s]);");
    assert_eq!(error.message, "cannot compare [m] and [s]");
}

#[test]
fn fractional_power_of_a_unit_is_an_error() {
    let error = run_error("print(4[m^2] ^ 0.5);");
    assert_eq!(error.message, "cannot raise [m^2] to the power 0.5");
}

#[test]
fn declared_units_work_and_unknown_units_fail() {
    assert_eq!(
        output("unit apple;\nlet basket = 3[apple] + 2[apple];\nprint(basket);"),
        "5 apple\n"
    );
    let error = run_error("print(3[apple]);");
    assert_eq!(error.message, "unknown unit `apple`");
    assert_eq!(
        error.note.as_deref(),
        Some("declare it first with `unit apple;`")
    );
}

#[test]
fn annotations_are_checked_when_values_are_bound() {
    let error = run_error("let v: [m/s] = 3[m];");
    assert_eq!(error.message, "`v` is declared [m/s] but given [m]");

    insta::assert_snapshot!(rendered_error(
        "fn speed(d: [m], t: [s]) -> [m/s] {\n    return d / t;\n}\nprint(speed(2[s], 1[s]));\n"
    ));

    let error = run_error("fn f() -> [m] {\n    return 1[s];\n}\nlet x = f();");
    assert_eq!(error.message, "`f` must return [m], but returned [s]");
}

#[test]
fn a_variable_keeps_its_unit_on_assignment() {
    assert_eq!(output("let x = 1[m];\nx = x + 2[m];\nprint(x);"), "3 m\n");
    let error = run_error("let x = 1[m];\nx = 1[s];");
    assert_eq!(error.message, "cannot assign [s] to `x`, which holds [m]");
}

#[test]
fn while_loops_and_recursion_run() {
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
    assert_eq!(output(source), "6 m 120\n");
}

#[test]
fn else_if_chains_pick_the_first_true_branch() {
    let source = "\
fn size(x: [m]) -> str {
    if x < 1[m] {
        return \"small\";
    } else if x < 10[m] {
        return \"medium\";
    } else {
        return \"large\";
    }
}
print(size(0.5[m]), \" \", size(5[m]), \" \", size(50[m]));
";
    assert_eq!(output(source), "small medium large\n");
}

#[test]
fn logical_operators_short_circuit() {
    // The right side would divide by zero if it ran.
    assert_eq!(output("print(false && 1 / 0 > 0);"), "false\n");
    assert_eq!(output("print(true || 1 / 0 > 0);"), "true\n");
    assert_eq!(run_error("print(1 / 0);").message, "division by zero");
}

#[test]
fn functions_cannot_see_the_callers_locals() {
    let source = "\
fn peek() -> [m] {
    return hidden;
}
fn outer() {
    let hidden = 1[m];
    print(peek());
}
outer();
";
    assert_eq!(run_error(source).message, "undefined variable `hidden`");
}

#[test]
fn block_scopes_end_with_the_block() {
    let source = "if true {\n    let inner = 1;\n}\nprint(inner);";
    assert_eq!(run_error(source).message, "undefined variable `inner`");
    assert_eq!(
        output("let x = 1;\nif true {\n    x = 2;\n}\nprint(x);"),
        "2\n"
    );
}

#[test]
fn deep_recursion_stops_with_a_diagnostic() {
    let error = run_error("fn down(n: []) -> [] {\n    return down(n + 1);\n}\nlet x = down(0);");
    assert_eq!(error.message, "recursion deeper than 100 calls");
}

#[test]
fn call_errors_name_the_function() {
    assert_eq!(
        run_error("fn f(a: []) {\n}\nf(1, 2);").message,
        "`f` takes 1 argument(s) but was given 2"
    );
    assert_eq!(run_error("g();").message, "undefined function `g`");
    assert_eq!(
        run_error("fn f() {\n}\nlet x = f();").message,
        "`x` would hold no value"
    );
    assert_eq!(
        run_error("return 1;").message,
        "`return` outside a function"
    );
}

#[test]
fn output_before_an_error_is_kept() {
    let program = parse("print(\"before\");\nprint(1[m] + 1[s]);").unwrap();
    let mut out = String::new();
    assert!(run(&program, &mut out).is_err());
    assert_eq!(out, "before\n");
}

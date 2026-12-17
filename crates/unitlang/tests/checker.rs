use std::fmt::Write;

use unitlang::checker::check;
use unitlang::diagnostics::Diagnostic;
use unitlang::interpreter::run;
use unitlang::parser::parse;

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
    let mut rng = XorShift(0x2545_f491_4f6c_dd1d);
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

struct XorShift(u64);

impl XorShift {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).expect("n fits in usize")
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const VARIABLES: [&str; 5] = ["a", "b", "c", "d", "p"];

fn random_program(rng: &mut XorShift, typed: bool) -> String {
    let mut source =
        String::from("let a = 2[m];\nlet b = 3[s];\nlet c = 4;\nlet d = 0.5[m];\nlet p = true;\n");
    for i in 0..3 {
        let ty = rng.pick(&["m", "s", "", "bool"]);
        let expr = if typed {
            typed_expr(rng, ty, 3)
        } else {
            random_expr(rng, 3)
        };
        let target = match (typed, ty) {
            (false, _) => rng.pick(&VARIABLES),
            (true, "m") => "a",
            (true, "s") => "b",
            (true, "bool") => "p",
            (true, _) => "c",
        };
        if rng.below(4) == 0 {
            writeln!(source, "{target} = {expr};").unwrap();
        } else {
            writeln!(source, "let r{i} = {expr};\nprint(r{i});").unwrap();
        }
    }
    source
}

fn random_expr(rng: &mut XorShift, depth: u32) -> String {
    if depth == 0 || rng.below(3) == 0 {
        return if rng.below(2) == 0 {
            rng.pick(&VARIABLES).to_owned()
        } else {
            rng.pick(&["1[m]", "2[s]", "2", "0", "true", "\"x\"", "1.5[m/s]"])
                .to_owned()
        };
    }
    match rng.below(8) {
        0 => format!("-{}", random_expr(rng, depth - 1)),
        1 => format!("!{}", random_expr(rng, depth - 1)),
        2 => {
            // Literal powers only: a computed power is one place the checker is
            // stricter than the interpreter on purpose.
            let power = rng.pick(&["2", "-1", "0.5", "1[s]"]);
            format!("({} ^ {power})", random_expr(rng, depth - 1))
        }
        _ => {
            let op = rng.pick(&["+", "-", "*", "/", "==", "!=", "<", ">=", "&&", "||"]);
            format!(
                "({} {op} {})",
                random_expr(rng, depth - 1),
                random_expr(rng, depth - 1)
            )
        }
    }
}

/// An expression meant to have type `ty`: `m`, `s`, `bool`, or an empty string for
/// dimensionless. One node in 25 is fully random, so some mistakes still get in.
fn typed_expr(rng: &mut XorShift, ty: &str, depth: u32) -> String {
    if rng.below(25) == 0 {
        return random_expr(rng, depth);
    }
    let leaf = depth == 0 || rng.below(3) == 0;
    let sub = |rng: &mut XorShift, ty| typed_expr(rng, ty, depth.saturating_sub(1));
    match (ty, leaf) {
        ("m", true) => rng.pick(&["a", "d", "1[m]"]).to_owned(),
        ("s", true) => rng.pick(&["b", "2[s]"]).to_owned(),
        ("bool", true) => rng.pick(&["p", "true"]).to_owned(),
        (_, true) => rng.pick(&["c", "2", "0"]).to_owned(),
        ("bool", false) => match rng.below(4) {
            0 => format!("!{}", sub(rng, "bool")),
            1 => format!("({} && {})", sub(rng, "bool"), sub(rng, "bool")),
            2 => format!("({} < {})", sub(rng, "m"), sub(rng, "m")),
            _ => format!("({} == {})", sub(rng, "s"), sub(rng, "s")),
        },
        ("", false) => match rng.below(4) {
            0 => format!("({} / {})", sub(rng, "m"), sub(rng, "m")),
            1 => format!("({} ^ 0.5)", sub(rng, "")),
            2 => format!("({} * {})", sub(rng, ""), sub(rng, "")),
            _ => format!("({} - {})", sub(rng, ""), sub(rng, "")),
        },
        (unit, false) => match rng.below(4) {
            0 => format!("({} + {})", sub(rng, unit), sub(rng, unit)),
            1 => format!("({} * {})", sub(rng, ""), sub(rng, unit)),
            2 => format!("-{}", sub(rng, unit)),
            _ => format!("(({} ^ 2) / {})", sub(rng, unit), sub(rng, unit)),
        },
    }
}

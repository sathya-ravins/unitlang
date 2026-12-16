use unitlang::ast::{ExprKind, StmtKind};
use unitlang::diagnostics::Diagnostic;
use unitlang::parser::parse;

fn sexpr(source: &str) -> String {
    parse(source).expect("source should parse").to_string()
}

/// Parses `source` as the single expression statement `source;`.
fn expr(source: &str) -> String {
    sexpr(&format!("{source};"))
}

fn errors(source: &str) -> Vec<Diagnostic> {
    parse(source).expect_err("source should fail to parse")
}

fn render_all(source: &str) -> String {
    errors(source)
        .iter()
        .map(|d| d.render("input.ul", source))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(expr("1 + 2 * 3"), "(+ 1 (* 2 3))");
    assert_eq!(expr("1 * 2 + 3"), "(+ (* 1 2) 3)");
}

#[test]
fn same_level_operators_associate_left() {
    assert_eq!(expr("a - b - c"), "(- (- a b) c)");
    assert_eq!(expr("a / b * c"), "(* (/ a b) c)");
}

#[test]
fn power_associates_right_and_binds_tighter_than_negation() {
    assert_eq!(expr("a ^ b ^ c"), "(^ a (^ b c))");
    assert_eq!(expr("-x ^ 2"), "(- (^ x 2))");
    assert_eq!(expr("-a * b"), "(* (- a) b)");
    assert_eq!(expr("2 ^ -1"), "(^ 2 (- 1))");
}

#[test]
fn logical_operators_bind_looser_than_comparisons() {
    assert_eq!(
        expr("a < b && b < c || !done"),
        "(|| (&& (< a b) (< b c)) (! done))"
    );
}

#[test]
fn parentheses_override_precedence() {
    assert_eq!(expr("(1 + 2) * 3"), "(* (+ 1 2) 3)");
}

#[test]
fn quantities_carry_unit_expressions() {
    assert_eq!(expr("9.81[m/s^2]"), "9.81[(/ m (^ s 2))]");
    assert_eq!(expr("1[kg*m/s^2]"), "1[(/ (* kg m) (^ s 2))]");
    assert_eq!(expr("3[1/s]"), "3[(/ 1 s)]");
    assert_eq!(expr("2[kg/(m*s)]"), "2[(/ kg (* m s))]");
    assert_eq!(expr("5[m^-1]"), "5[(^ m -1)]");
    assert_eq!(expr("0.5[]"), "0.5[1]");
}

#[test]
fn calls_take_any_number_of_arguments() {
    assert_eq!(expr("now()"), "(call now)");
    assert_eq!(expr("f(1, g(x),)"), "(call f 1 (call g x))");
}

#[test]
fn statements() {
    assert_eq!(sexpr("let x = 1;"), "(let x 1)");
    assert_eq!(sexpr("let t: [s] = 2[s];"), "(let t: [s] 2[s])");
    assert_eq!(sexpr("x = x + 1;"), "(set x (+ x 1))");
    assert_eq!(sexpr("unit apple;"), "(unit apple)");
    assert_eq!(sexpr("return;"), "(return)");
    assert_eq!(
        sexpr("while i < 3 { i = i + 1; }"),
        "(while (< i 3) (block\n  (set i (+ i 1))))"
    );
}

#[test]
fn else_if_nests_as_a_statement() {
    assert_eq!(
        sexpr("if a { 1; } else if b { 2; } else { 3; }"),
        "(if a (block\n  1) (if b (block\n  2) (block\n  3)))"
    );
}

#[test]
fn function_with_typed_parameters_and_return() {
    assert_eq!(
        sexpr("fn speed(d: [m], t: [s], loud: bool) -> [m/s] { return d / t; }"),
        "(fn speed (d: [m] t: [s] loud: bool) -> [(/ m s)] (block\n  (return (/ d t))))"
    );
}

#[test]
fn spans_cover_the_source_text() {
    let source = "let v = (20[m/s]) * 2;";
    let program = parse(source).expect("source should parse");
    let stmt = &program.stmts[0];
    assert_eq!(&source[stmt.span.clone()], source);
    let StmtKind::Let { value, .. } = &stmt.kind else {
        panic!("expected a let statement");
    };
    assert_eq!(&source[value.span.clone()], "(20[m/s]) * 2");
    let ExprKind::Binary { lhs, .. } = &value.kind else {
        panic!("expected a binary expression");
    };
    assert_eq!(&source[lhs.span.clone()], "(20[m/s])");
}

#[test]
fn chained_comparisons_are_rejected() {
    let found = errors("a < b < c;");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].message, "comparisons cannot be chained");
    assert_eq!(found[0].span, 2..7);
}

#[test]
fn only_variables_can_be_assigned() {
    assert_eq!(
        errors("f(x) = 2;")[0].message,
        "only a variable can be assigned to"
    );
}

#[test]
fn unit_powers_must_be_whole_numbers() {
    assert_eq!(
        errors("1[m^0.5];")[0].message,
        "unit powers must be small whole numbers"
    );
}

#[test]
fn recovery_reports_every_bad_statement() {
    let found = errors("let = 1;\nlet ok = 2;\nlet y = ;\nfn f() { let z = ; }\nprint(ok);");
    let messages: Vec<_> = found.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "expected a variable name after `let`, found `=`",
            "expected an expression, found `;`",
            "expected an expression, found `;`",
        ]
    );
}

#[test]
fn stray_closing_brace_at_top_level_does_not_hang() {
    assert_eq!(errors("}").len(), 1);
}

#[test]
fn lexer_errors_come_through_as_diagnostics() {
    let found = errors("let x = 1 # 2;");
    assert_eq!(found[0].message, "unexpected character");
    assert_eq!(found[0].span, 10..11);
}

#[test]
fn example_program_parses() {
    let source = include_str!("../../../examples/projectile.ul");
    insta::assert_snapshot!(sexpr(source));
}

#[test]
fn missing_semicolon_diagnostic() {
    insta::assert_snapshot!(render_all("let g = 9.81[m/s^2]\nlet v = 20[m/s];"));
}

#[test]
fn bad_type_diagnostic() {
    insta::assert_snapshot!(render_all("fn f(x: metres) { return x; }"));
}

#[test]
fn unclosed_block_diagnostic() {
    insta::assert_snapshot!(render_all("while t < 10[s] {\n  t = t + 1[s];\n"));
}

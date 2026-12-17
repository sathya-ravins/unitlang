//! The VM is tested against the tree-walking interpreter: for every program both must
//! print the same text and stop with the same error at the same span.

use unitlang::ast::Program;
use unitlang::diagnostics::Diagnostic;
use unitlang::parser::parse;
use unitlang::vm::{self, MAX_CALL_DEPTH, Op};
use unitlang::{checker, interpreter};

mod common;
use common::{XorShift, random_program};

fn outcome(
    run: fn(&Program, &mut String) -> Result<(), Diagnostic>,
    program: &Program,
) -> (String, Result<(), Diagnostic>) {
    let mut out = String::new();
    let result = run(program, &mut out);
    (out, result)
}

fn assert_same_as_interpreter(source: &str) {
    let program = parse(source).unwrap_or_else(|_| panic!("source should parse:\n{source}"));
    assert_eq!(
        outcome(vm::run, &program),
        outcome(interpreter::run, &program),
        "VM and interpreter differ on:\n{source}"
    );
}

fn vm_output(source: &str) -> Result<String, String> {
    let program = parse(source).expect("source should parse");
    let (out, result) = outcome(vm::run, &program);
    result.map(|()| out).map_err(|d| d.message)
}

#[test]
fn example_program_matches_the_interpreter() {
    assert_same_as_interpreter(include_str!("../../../examples/projectile.ul"));
}

#[test]
fn generated_programs_match_the_interpreter() {
    let mut rng = XorShift::seeded();
    for case in 0..3000 {
        assert_same_as_interpreter(&random_program(&mut rng, case % 2 == 0));
    }
}

/// Programs the checker would reject run too: the VM must fail where the
/// interpreter fails, not earlier, so errors here are part of what is compared.
#[test]
fn scopes_and_control_flow_match_the_interpreter() {
    for source in [
        // A block's locals end with the block; the global is visible again.
        "let x = 1[m];\nif true {\n    let x = true;\n    print(x);\n}\nprint(x);",
        "if true {\n    let y = 1;\n}\nprint(y);",
        // The right-hand side of `let` sees the outer `x`.
        "let x = 2[m];\nif true {\n    let x = x * 3;\n    print(x);\n}",
        // Each loop iteration starts a fresh block.
        "let i = 0;\nwhile i < 3 {\n    let sq = i * i;\n    print(sq);\n    i = i + 1;\n}",
        "let i = 0;\nwhile i < 2 {\n    if i == 1 {\n        print(t);\n    }\n    let t = i;\n    i = i + 1;\n}",
        "if 1[m] < 2[m] {\n    print(\"a\");\n} else if false {\n    print(\"b\");\n} else {\n    print(\"c\");\n}",
        "let n = 1[m];\nn = 2[s];",
        "m = 3;",
        "if 1 {\n}",
        "print(true && 1);",
        "print(false && 1, true || 1);",
        "unit apple;\nprint(3[apple] * 2[apple/s]);",
        "unit m;",
        "print(1[pear]);",
        "return 1[m];",
        "while true {\n    return;\n}",
        "let x = print(1);",
        "let v: [m/s] = 3[m];",
    ] {
        assert_same_as_interpreter(source);
    }
}

#[test]
fn functions_match_the_interpreter() {
    for source in [
        "fn fact(n: []) -> [] {\n    if n <= 1 {\n        return 1;\n    }\n    return n * fact(n - 1);\n}\nprint(fact(10));",
        // Functions see globals defined after them, but never the caller's locals.
        "fn show() {\n    print(g);\n}\nlet g = 4[s];\nshow();",
        "fn show() {\n    print(hidden);\n}\nif true {\n    let hidden = 1;\n    show();\n}",
        "fn bump() {\n    total = total + 1[m];\n}\nlet total = 0[m];\nbump();\nbump();\nprint(total);",
        "fn shadow(x: [m]) -> [m] {\n    let x = x * 2;\n    return x;\n}\nprint(shadow(1[m]));",
        "fn early(x: []) -> bool {\n    while true {\n        if x > 2 {\n            return true;\n        }\n        x = x + 1;\n    }\n}\nprint(early(0));",
        "fn outer() {\n    fn inner() -> [] {\n        return 7;\n    }\n}\nouter();\nprint(inner());",
        "fn outer() {\n}\nfn outer() {\n}",
        "fn print() {\n}",
        "later();\nfn later() {\n}",
        "fn two(a: [], b: []) {\n}\ntwo(1);",
        "fn speed(d: [m], t: [s]) -> [m/s] {\n    return d / t;\n}\nprint(speed(2[s], 1[s]));",
        "fn f() -> [m] {\n    return 1[s];\n}\nf();",
        "fn f() -> [m] {\n}\nf();",
        "fn f() {\n}\nprint(1 + f());",
    ] {
        assert_same_as_interpreter(source);
    }
}

#[test]
fn recursion_goes_past_the_interpreter_limit() {
    let source = "fn down(n: []) -> [] {\n    if n == 0 {\n        return 0;\n    }\n    return 1 + down(n - 1);\n}\nprint(down(5000));";
    assert_eq!(vm_output(source), Ok("5000\n".to_owned()));

    let mut out = String::new();
    let interpreted = interpreter::run(&parse(source).expect("parses"), &mut out);
    assert_eq!(
        interpreted.map_err(|d| d.message),
        Err("recursion deeper than 100 calls".to_owned())
    );
}

#[test]
fn runaway_recursion_stops_at_the_depth_limit() {
    let source = "fn forever(n: []) -> [] {\n    return forever(n + 1);\n}\nforever(0);";
    assert_eq!(
        vm_output(source),
        Err(format!("recursion deeper than {MAX_CALL_DEPTH} calls"))
    );
}

#[test]
fn checked_programs_with_deep_recursion_run_cleanly() {
    let source = "fn sum(n: []) -> [m] {\n    if n == 0 {\n        return 0[m];\n    }\n    return 1[m] + sum(n - 1);\n}\nprint(sum(9000));";
    let program = parse(source).expect("parses");
    assert!(checker::check(&program).is_ok());
    assert_eq!(vm_output(source), Ok("9000 m\n".to_owned()));
}

#[test]
fn function_locals_compile_to_slots_and_globals_to_names() {
    let program = parse("let g = 1;\nfn f(a: []) -> [] {\n    let b = a + g;\n    return b;\n}")
        .expect("parses");
    let bytecode = vm::compile(&program);
    let body = &bytecode.functions[1];
    assert_eq!(body.slots, 2, "one parameter and one local");
    assert!(body.code.contains(&Op::LoadLocal(0)));
    assert!(
        body.code
            .iter()
            .any(|op| matches!(op, Op::LoadGlobal { global: 0, .. }))
    );
    assert_eq!(bytecode.globals, ["g"]);
}

#[test]
fn sibling_blocks_reuse_slots() {
    let program =
        parse("if true {\n    let a = 1;\n}\nif true {\n    let b = 2;\n}").expect("parses");
    assert_eq!(vm::compile(&program).functions[0].slots, 1);
}

//! `unitlang check <file>` checks a program's types and units without running it.
//! `unitlang run <file>` checks it, then runs it on the bytecode VM and prints its output.

use std::process::ExitCode;

use unitlang::diagnostics::Diagnostic;
use unitlang::{checker, parser, vm};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, command, path] = args.as_slice() else {
        eprintln!("usage: unitlang check|run <file.ul>");
        return ExitCode::from(2);
    };
    if command != "run" && command != "check" {
        eprintln!("unknown command `{command}`; use `check` or `run`");
        return ExitCode::from(2);
    }
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let report = |diagnostics: &[Diagnostic]| {
        for diagnostic in diagnostics {
            eprint!("{}", diagnostic.render(path, &source));
        }
        ExitCode::FAILURE
    };

    let program = match parser::parse(&source) {
        Ok(program) => program,
        Err(diagnostics) => return report(&diagnostics),
    };
    if let Err(diagnostics) = checker::check(&program) {
        return report(&diagnostics);
    }
    if command == "check" {
        return ExitCode::SUCCESS;
    }

    let mut output = String::new();
    let result = vm::run(&program, &mut output);
    print!("{output}");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(diagnostic) => report(&[diagnostic]),
    }
}

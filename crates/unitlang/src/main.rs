//! `unitlang run <file>`: parse a program, run it, and print its output.

use std::process::ExitCode;

use unitlang::{interpreter, parser};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, command, path] = args.as_slice() else {
        eprintln!("usage: unitlang run <file.ul>");
        return ExitCode::from(2);
    };
    if command != "run" {
        eprintln!("unknown command `{command}`; the only command is `run`");
        return ExitCode::from(2);
    }
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            return ExitCode::from(2);
        }
    };

    let program = match parser::parse(&source) {
        Ok(program) => program,
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(path, &source));
            }
            return ExitCode::FAILURE;
        }
    };
    let mut output = String::new();
    let result = interpreter::run(&program, &mut output);
    print!("{output}");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(path, &source));
            ExitCode::FAILURE
        }
    }
}

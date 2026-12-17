//! The playground's view of a unitlang program: check it, then step it forwards and
//! backwards by line or by instruction.
//!
//! The JavaScript side gets plain JSON strings rather than bound classes for each
//! value. The state is redrawn whole after every step, so one `JSON.parse` per step
//! is all the boundary costs, and the shapes below are the whole contract.

use serde::Serialize;
use unitlang::diagnostics::Diagnostic;
use unitlang::vm::{LineIndex, Status, Stepper};
use unitlang::{checker, parser};
use wasm_bindgen::prelude::*;

/// Name shown in rendered error reports.
const SOURCE_NAME: &str = "playground.ul";

/// A parse, check or run-time error, ready to underline in the editor.
#[derive(Debug, Serialize)]
pub struct Problem {
    pub message: String,
    pub label: String,
    pub note: Option<String>,
    /// Byte offsets into the source.
    pub start: usize,
    pub end: usize,
    /// Zero-based line of `start`.
    pub line: usize,
    /// The report as the command line prints it.
    pub rendered: String,
}

#[derive(Debug, Serialize)]
pub struct FrameView {
    /// `None` for the top-level program.
    pub function: Option<String>,
    pub ip: usize,
    pub locals: Vec<String>,
}

/// Everything the playground draws between two steps.
#[derive(Debug, Serialize)]
pub struct State {
    /// `running`, `halted`, `failed` or `step_limit`.
    pub status: &'static str,
    pub error: Option<Problem>,
    /// Zero-based line of the instruction that runs next.
    pub line: usize,
    pub span: (usize, usize),
    pub steps: usize,
    /// Outermost frame first.
    pub frames: Vec<FrameView>,
    pub stack: Vec<String>,
    pub globals: Vec<(String, String)>,
    pub output: String,
}

#[wasm_bindgen]
pub struct Session {
    source: String,
    lines: LineIndex,
    stepper: Stepper,
}

impl Session {
    /// Parses and checks `source`, ready to step from its first instruction.
    ///
    /// # Errors
    ///
    /// Every parse error, or else every checker error; a program that fails either
    /// never runs.
    pub fn open(source: &str) -> Result<Self, Vec<Problem>> {
        let lines = LineIndex::new(source);
        let problems = |diagnostics: Vec<Diagnostic>| {
            diagnostics
                .iter()
                .map(|diagnostic| problem(diagnostic, source, &lines))
                .collect::<Vec<_>>()
        };
        let program = parser::parse(source).map_err(problems)?;
        checker::check(&program).map_err(problems)?;
        Ok(Self {
            source: source.to_owned(),
            stepper: Stepper::new(&program),
            lines,
        })
    }

    #[must_use]
    pub fn state(&self) -> State {
        let (status, error) = match self.stepper.status() {
            Status::Running => ("running", None),
            Status::Halted => ("halted", None),
            Status::StepLimit => ("step_limit", None),
            Status::Failed(diagnostic) => (
                "failed",
                Some(problem(diagnostic, &self.source, &self.lines)),
            ),
        };
        let span = self.stepper.current_span();
        let snapshot = self.stepper.snapshot();
        State {
            status,
            error,
            line: self.lines.line(span.start),
            span: (span.start, span.end),
            steps: self.stepper.steps_taken(),
            frames: snapshot
                .frames
                .into_iter()
                .map(|frame| FrameView {
                    function: frame.function,
                    ip: frame.ip,
                    locals: frame.locals.iter().map(ToString::to_string).collect(),
                })
                .collect(),
            stack: snapshot.stack.iter().map(ToString::to_string).collect(),
            globals: snapshot
                .globals
                .into_iter()
                .map(|(name, value)| (name, value.to_string()))
                .collect(),
            output: snapshot.output,
        }
    }
}

#[wasm_bindgen]
impl Session {
    /// Throws a JSON array of problems when the program does not parse or check.
    ///
    /// # Errors
    ///
    /// See `Session::open`.
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str) -> Result<Session, JsValue> {
        Self::open(source).map_err(|problems| JsValue::from_str(&to_json(&problems)))
    }

    /// The current state as JSON in the shape of `State`.
    #[wasm_bindgen(js_name = state)]
    #[must_use]
    pub fn state_json(&self) -> String {
        to_json(&self.state())
    }

    pub fn step(&mut self) {
        self.stepper.step();
    }

    /// Returns false at the start of the program.
    #[wasm_bindgen(js_name = stepBack)]
    pub fn step_back(&mut self) -> bool {
        self.stepper.step_back()
    }

    #[wasm_bindgen(js_name = stepLine)]
    pub fn step_line(&mut self) {
        self.stepper.step_line(&self.lines);
    }

    /// Returns false at the start of the program.
    #[wasm_bindgen(js_name = stepBackLine)]
    pub fn step_back_line(&mut self) -> bool {
        self.stepper.step_back_line(&self.lines)
    }

    /// Runs until the program halts, fails or reaches the step limit.
    #[wasm_bindgen(js_name = runToEnd)]
    pub fn run_to_end(&mut self) {
        while *self.stepper.step() == Status::Running {}
    }

    /// Steps back to the first instruction.
    pub fn rewind(&mut self) {
        while self.stepper.step_back() {}
    }
}

fn problem(diagnostic: &Diagnostic, source: &str, lines: &LineIndex) -> Problem {
    Problem {
        message: diagnostic.message.clone(),
        label: diagnostic.label.clone(),
        note: diagnostic.note.clone(),
        start: diagnostic.span.start,
        end: diagnostic.span.end,
        line: lines.line(diagnostic.span.start),
        rendered: diagnostic.render(SOURCE_NAME, source),
    }
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("the state types serialize without fallible parts")
}

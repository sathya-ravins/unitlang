//! Stepping through a program one instruction at a time, forwards and backwards.
//!
//! Before each instruction runs, `Undo` records the parts of the machine that the
//! instruction may change, as they were. Stepping back applies the newest record.
//! The record is taken from the instruction alone, before it runs, so it is also
//! correct for an instruction that failed halfway, such as a `Binary` that popped
//! both operands and then found their units did not match.
//!
//! Recording deltas rather than whole snapshots keeps one step's cost independent of
//! how much state the program holds. The one exception is `Return`, which saves the
//! returning frame's locals.

use std::rc::Rc;

use crate::ast::Program;
use crate::diagnostics::Diagnostic;
use crate::lexer::Span;
use crate::value::Value;

use super::{Frame, Op, Vm, compile};

/// History is capped so an endless loop in the playground stops instead of filling
/// the browser's memory. Stepping back from the cap works as usual.
pub const MAX_RECORDED_STEPS: usize = 100_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Running,
    Halted,
    Failed(Diagnostic),
    /// `MAX_RECORDED_STEPS` instructions have run and the program has not halted.
    StepLimit,
}

/// One call frame as the playground shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    /// `None` for the top-level program.
    pub function: Option<String>,
    /// Index of the next instruction this frame runs.
    pub ip: usize,
    pub locals: Vec<Value>,
}

/// The visible state of the machine between two steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// Outermost frame first.
    pub frames: Vec<Position>,
    pub stack: Vec<Value>,
    /// Globals that have been defined, in the order the compiler first saw them.
    pub globals: Vec<(String, Value)>,
    pub output: String,
}

enum LocalsUndo {
    Unchanged,
    Slot { index: usize, held: Value },
    Truncate(usize),
    Restore { base: usize, tail: Vec<Value> },
}

enum DefinitionUndo {
    Unchanged,
    Function {
        name: String,
        /// The `defined` entry the `fn` filled, with what it held before.
        called: Option<(usize, Option<usize>)>,
    },
    Unit(String),
}

struct Undo {
    frames: usize,
    top: Frame,
    /// Stack length once the values the instruction may pop are gone.
    stack: usize,
    consumed: Vec<Value>,
    locals: LocalsUndo,
    global: Option<(usize, Option<Value>)>,
    output: usize,
    definition: DefinitionUndo,
}

impl Vm {
    /// How many values `op` may pop from the stack, counting from the top.
    fn consumes(&self, op: &Op) -> usize {
        match op {
            Op::StoreLocal(_)
            | Op::DefineGlobal(_)
            | Op::AssignLocal { .. }
            | Op::AssignGlobal { .. }
            | Op::Pop
            | Op::Unary { .. }
            | Op::ShortCircuit { .. }
            | Op::JumpUnless { .. }
            | Op::Return { .. } => 1,
            Op::Binary { .. } => 2,
            Op::Print { args } => *args,
            Op::Call { site } => self.bytecode.call_sites[*site].arg_spans.len(),
            _ => 0,
        }
    }

    fn undo_record(&self) -> Undo {
        let op = self.current_op();
        let top = *self.frames.last().expect("main frame is never popped");
        let stack = self.stack.len() - self.consumes(op);
        let locals = match op {
            Op::StoreLocal(slot) | Op::AssignLocal { slot, .. } => {
                let index = top.base + slot;
                LocalsUndo::Slot {
                    index,
                    held: self.locals[index].clone(),
                }
            }
            Op::Call { .. } => LocalsUndo::Truncate(self.locals.len()),
            Op::Return { .. } => LocalsUndo::Restore {
                base: top.base,
                tail: self.locals[top.base..].to_vec(),
            },
            _ => LocalsUndo::Unchanged,
        };
        let global = match op {
            Op::DefineGlobal(global) | Op::AssignGlobal { global, .. } => {
                Some((*global, self.globals[*global].clone()))
            }
            _ => None,
        };
        Undo {
            frames: self.frames.len(),
            top,
            stack,
            consumed: self.stack[stack..].to_vec(),
            locals,
            global,
            output: self.out.len(),
            definition: self.definition_undo(op),
        }
    }

    fn definition_undo(&self, op: &Op) -> DefinitionUndo {
        match op {
            Op::DefineFn(index) => {
                let decl = self.bytecode.functions[*index]
                    .decl
                    .as_ref()
                    .expect("only function bodies are defined by `fn`");
                let name = &decl.name.name;
                // A redefinition fails without changing anything.
                if name == "print" || self.defined_names.contains(name) {
                    return DefinitionUndo::Unchanged;
                }
                let called = self
                    .bytecode
                    .function_names
                    .iter()
                    .position(|n| n == name)
                    .map(|called| (called, self.defined[called]));
                DefinitionUndo::Function {
                    name: name.clone(),
                    called,
                }
            }
            Op::DeclareUnit(name) if !self.units.contains(&name.name) => {
                DefinitionUndo::Unit(name.name.clone())
            }
            _ => DefinitionUndo::Unchanged,
        }
    }

    fn apply(&mut self, undo: Undo) {
        // Truncating below the saved length removes a frame that `Call` pushed; a
        // frame that `Return` popped is put back by the push.
        self.frames.truncate(undo.frames - 1);
        self.frames.push(undo.top);
        self.stack.truncate(undo.stack);
        self.stack.extend(undo.consumed);
        match undo.locals {
            LocalsUndo::Unchanged => {}
            LocalsUndo::Slot { index, held } => self.locals[index] = held,
            LocalsUndo::Truncate(len) => self.locals.truncate(len),
            LocalsUndo::Restore { base, tail } => {
                self.locals.truncate(base);
                self.locals.extend(tail);
            }
        }
        if let Some((global, held)) = undo.global {
            self.globals[global] = held;
        }
        self.out.truncate(undo.output);
        match undo.definition {
            DefinitionUndo::Unchanged => {}
            DefinitionUndo::Function { name, called } => {
                self.defined_names.remove(&name);
                if let Some((called, held)) = called {
                    self.defined[called] = held;
                }
            }
            DefinitionUndo::Unit(name) => {
                self.units.remove(&name);
            }
        }
    }
}

/// Runs a program on the VM one instruction at a time, keeping the history needed to
/// step backwards to any earlier instruction.
pub struct Stepper {
    vm: Vm,
    history: Vec<Undo>,
    status: Status,
}

impl Stepper {
    #[must_use]
    pub fn new(program: &Program) -> Self {
        Self {
            vm: Vm::new(Rc::new(compile(program))),
            history: Vec::new(),
            status: Status::Running,
        }
    }

    #[must_use]
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Instructions run so far, which is also how far back `step_back` can go.
    #[must_use]
    pub fn steps_taken(&self) -> usize {
        self.history.len()
    }

    /// Runs the next instruction, unless the program has already stopped.
    pub fn step(&mut self) -> &Status {
        if self.status != Status::Running {
            return &self.status;
        }
        if self.history.len() == MAX_RECORDED_STEPS {
            self.status = Status::StepLimit;
            return &self.status;
        }
        let undo = self.vm.undo_record();
        let result = self.vm.step();
        self.history.push(undo);
        self.status = match result {
            Ok(true) => Status::Halted,
            Ok(false) => Status::Running,
            Err(diagnostic) => Status::Failed(diagnostic),
        };
        &self.status
    }

    /// Undoes the last instruction. Returns false at the start of the program.
    pub fn step_back(&mut self) -> bool {
        let Some(undo) = self.history.pop() else {
            return false;
        };
        self.vm.apply(undo);
        self.status = Status::Running;
        true
    }

    /// Source span of the instruction that runs next.
    #[must_use]
    pub fn current_span(&self) -> Span {
        self.span_at(self.top_frame())
    }

    /// Runs instructions until the next one belongs to a different source line or
    /// call frame, or the program stops. Entering a call stops on the callee's first
    /// line, so this is "step into".
    pub fn step_line(&mut self, lines: &LineIndex) -> &Status {
        let start = self.line_key(self.vm.frames.len(), self.top_frame(), lines);
        while self.step() == &Status::Running
            && self.line_key(self.vm.frames.len(), self.top_frame(), lines) == start
        {}
        &self.status
    }

    /// Undoes instructions back to the first one of the previous source line, the
    /// mirror of `step_line`. Returns false at the start of the program.
    pub fn step_back_line(&mut self, lines: &LineIndex) -> bool {
        if !self.step_back() {
            return false;
        }
        let line = self.line_key(self.vm.frames.len(), self.top_frame(), lines);
        // Each undo record holds the frame that was on top before its instruction
        // ran, which is where undoing it leaves the machine.
        while self
            .history
            .last()
            .is_some_and(|undo| self.line_key(undo.frames, &undo.top, lines) == line)
        {
            self.step_back();
        }
        true
    }

    fn top_frame(&self) -> &Frame {
        self.vm.frames.last().expect("main frame is never popped")
    }

    fn span_at(&self, frame: &Frame) -> Span {
        let spans = &self.vm.bytecode.functions[frame.function].spans;
        // Once `Halt` has run, `ip` is one past the end; show the `Halt` itself.
        spans[frame.ip.min(spans.len() - 1)].clone()
    }

    /// Two positions are on the same line only within the same call frame, so a
    /// recursive call to a one-line function still counts as a new line.
    fn line_key(&self, depth: usize, frame: &Frame, lines: &LineIndex) -> (usize, usize) {
        (depth, lines.line(self.span_at(frame).start))
    }

    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let vm = &self.vm;
        let frames = vm
            .frames
            .iter()
            .enumerate()
            .map(|(depth, frame)| {
                let end = vm
                    .frames
                    .get(depth + 1)
                    .map_or(vm.locals.len(), |callee| callee.base);
                Position {
                    function: vm.bytecode.functions[frame.function]
                        .decl
                        .as_ref()
                        .map(|decl| decl.name.name.clone()),
                    ip: frame.ip,
                    locals: vm.locals[frame.base..end].to_vec(),
                }
            })
            .collect();
        let globals = vm
            .bytecode
            .globals
            .iter()
            .zip(&vm.globals)
            .filter_map(|(name, value)| Some((name.clone(), value.clone()?)))
            .collect();
        Snapshot {
            frames,
            stack: vm.stack.clone(),
            globals,
            output: vm.out.clone(),
        }
    }
}

/// Maps byte offsets in a source text to zero-based line numbers.
pub struct LineIndex {
    /// Byte offset where each line starts; the first is always 0.
    starts: Vec<usize>,
}

impl LineIndex {
    #[must_use]
    pub fn new(source: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self { starts }
    }

    /// The line holding byte `offset`. An offset past the end is on the last line.
    #[must_use]
    pub fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|&start| start <= offset) - 1
    }
}

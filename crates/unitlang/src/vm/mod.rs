//! Bytecode compiler and stack VM.
//!
//! The tree-walking interpreter recurses in Rust for every unitlang call, which caps
//! recursion at 100 calls (ADR 0004). Here a call pushes a `Frame` onto a `Vec`, so
//! the depth limit is a choice rather than the size of the host stack, and the
//! playground can run deep recursion inside WebAssembly's 1 MB stack.
//!
//! The VM must behave exactly like the interpreter: the same output and the same first
//! error, with the same span. The operators themselves live in `value.rs` and are
//! shared. What the compiler adds is name resolution: a local becomes a slot in its
//! frame, chosen by where its `let` sits in the source. Globals, functions and units are
//! still defined when their statement runs, so they are looked up at run time by an
//! index into a name table.
//!
//! `Stepper` (in `stepper.rs`) runs the same machine one instruction at a time and
//! keeps an undo record per instruction, so the playground can step backwards.

use std::collections::HashSet;
use std::rc::Rc;

use crate::ast::{
    BinaryOp, Block, ElseBranch, Expr, ExprKind, FnDecl, Ident, Program, Stmt, StmtKind, Type,
    UnaryOp, UnitExpr,
};
use crate::diagnostics::Diagnostic;
use crate::lexer::Span;
use crate::units::{self, Dimension, SI_BASE_UNITS};
use crate::value::{self, Value, ValueType};

mod stepper;
pub use stepper::{LineIndex, MAX_RECORDED_STEPS, Position, Snapshot, Status, Stepper};

/// Frames live on the heap, so this limit only guards against runaway recursion.
pub const MAX_CALL_DEPTH: usize = 10_000;

/// One instruction. Spans are kept on the instructions that can fail, so a run-time
/// error points at the same source text as the interpreter's.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// A number literal. A unit is resolved when the literal runs, because `unit`
    /// declarations are statements and may not have run yet.
    Number {
        value: f64,
        unit: Option<UnitExpr>,
    },
    Bool(bool),
    Str(Rc<str>),
    Nothing,
    LoadLocal(usize),
    LoadGlobal {
        global: usize,
        span: Span,
    },
    /// Checks the value on top of the stack before a `let` binds it.
    CheckLet {
        name: String,
        ty: Option<Type>,
        span: Span,
    },
    StoreLocal(usize),
    DefineGlobal(usize),
    AssignLocal {
        slot: usize,
        name: String,
        span: Span,
    },
    AssignGlobal {
        global: usize,
        name_span: Span,
        span: Span,
    },
    Pop,
    Unary {
        op: UnaryOp,
        operand_span: Span,
    },
    Binary {
        op: BinaryOp,
        span: Span,
        rhs_span: Span,
    },
    /// Checks that one side of `&&` or `||` is a bool, leaving it on the stack.
    BoolOperand {
        op: BinaryOp,
        span: Span,
    },
    /// For `&&` (`when: false`) and `||` (`when: true`): if the left side already
    /// decides the result, keep it and jump past the right side; otherwise drop it.
    ShortCircuit {
        when: bool,
        target: usize,
    },
    /// Pops a condition and jumps if it is false.
    JumpUnless {
        target: usize,
        span: Span,
    },
    Jump(usize),
    Print {
        args: usize,
    },
    Call {
        site: usize,
    },
    Return {
        span: Span,
    },
    ReturnOutsideFunction {
        span: Span,
    },
    DefineFn(usize),
    DeclareUnit(Ident),
    Halt,
}

/// What a call needs for its error messages besides the callee's name.
#[derive(Debug, Clone, PartialEq)]
pub struct CallSite {
    pub function: usize,
    pub callee: Ident,
    pub span: Span,
    pub arg_spans: Vec<Span>,
}

/// A compiled function. Index 0 of `Bytecode::functions` is the top-level program.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub decl: Option<Rc<FnDecl>>,
    pub code: Vec<Op>,
    /// Source span each instruction was compiled from, parallel to `code`. The
    /// playground steps by the line a span starts on.
    pub spans: Vec<Span>,
    /// Local slots the function needs, parameters first.
    pub slots: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bytecode {
    pub functions: Vec<Function>,
    pub call_sites: Vec<CallSite>,
    /// Names of global variables; `LoadGlobal` and friends index into it.
    pub globals: Vec<String>,
    /// Names called as functions; `CallSite::function` indexes into it.
    pub function_names: Vec<String>,
}

/// Compiles `program`. Compiling cannot fail: every name or unit error the
/// interpreter can hit is left for run time, so the VM reports it at the same moment.
#[must_use]
pub fn compile(program: &Program) -> Bytecode {
    let mut bytecode = Bytecode {
        functions: vec![Function {
            decl: None,
            code: Vec::new(),
            spans: Vec::new(),
            slots: 0,
        }],
        call_sites: Vec::new(),
        globals: Vec::new(),
        function_names: Vec::new(),
    };
    let mut main = FunctionCompiler::new(&mut bytecode, false);
    for stmt in &program.stmts {
        main.stmt(stmt);
    }
    let end = program.stmts.last().map_or(0, |stmt| stmt.span.end);
    main.span = end..end;
    main.emit(Op::Halt);
    let (code, spans, slots) = main.finish();
    let top_level = &mut bytecode.functions[0];
    top_level.code = code;
    top_level.spans = spans;
    top_level.slots = slots;
    bytecode
}

/// Compiles and runs `program`, appending everything it prints to `out`.
///
/// # Errors
///
/// The first run-time error, as `interpreter::run` would report it, except that
/// recursion may go `MAX_CALL_DEPTH` calls deep.
pub fn run(program: &Program, out: &mut String) -> Result<(), Diagnostic> {
    let mut vm = Vm::new(Rc::new(compile(program)));
    let result = vm.run();
    out.push_str(&vm.out);
    result
}

/// The `}` that ends `block`, where falling off its end is shown.
fn closing_brace(block: &Block) -> Span {
    block.span.end - 1..block.span.end
}

struct FunctionCompiler<'b> {
    bytecode: &'b mut Bytecode,
    in_function: bool,
    code: Vec<Op>,
    spans: Vec<Span>,
    /// Span recorded for the next emitted instruction.
    span: Span,
    /// Visible locals, one list per block, innermost last. At the top level this is
    /// empty outside `if` and `while` blocks, where `let` defines a global.
    scopes: Vec<Vec<(String, usize)>>,
    next_slot: usize,
    max_slots: usize,
}

impl<'b> FunctionCompiler<'b> {
    fn new(bytecode: &'b mut Bytecode, in_function: bool) -> Self {
        Self {
            bytecode,
            in_function,
            code: Vec::new(),
            spans: Vec::new(),
            span: 0..0,
            scopes: Vec::new(),
            next_slot: 0,
            max_slots: 0,
        }
    }

    fn finish(self) -> (Vec<Op>, Vec<Span>, usize) {
        (self.code, self.spans, self.max_slots)
    }

    fn emit(&mut self, op: Op) -> usize {
        self.code.push(op);
        self.spans.push(self.span.clone());
        self.code.len() - 1
    }

    /// Points the jump at `at` to the next instruction to be emitted.
    fn patch(&mut self, at: usize) {
        let here = self.code.len();
        match &mut self.code[at] {
            Op::ShortCircuit { target, .. } | Op::JumpUnless { target, .. } | Op::Jump(target) => {
                *target = here;
            }
            other => unreachable!("patched a non-jump {other:?}"),
        }
    }

    fn declare_local(&mut self, name: &str) -> usize {
        let slot = self.next_slot;
        self.next_slot += 1;
        self.max_slots = self.max_slots.max(self.next_slot);
        self.scopes
            .last_mut()
            .expect("locals are only declared inside a scope")
            .push((name.to_owned(), slot));
        slot
    }

    fn resolve_local(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|scope| {
            scope
                .iter()
                .rev()
                .find(|(local, _)| local == name)
                .map(|&(_, slot)| slot)
        })
    }

    fn global(&mut self, name: &str) -> usize {
        intern(&mut self.bytecode.globals, name)
    }

    fn block(&mut self, block: &Block) {
        self.scopes.push(Vec::new());
        let first_slot = self.next_slot;
        for stmt in &block.stmts {
            self.stmt(stmt);
        }
        // Slots of a finished block are reused by the next one.
        self.next_slot = first_slot;
        self.scopes.pop();
    }

    fn stmt(&mut self, stmt: &Stmt) {
        let outer = std::mem::replace(&mut self.span, stmt.span.clone());
        self.stmt_ops(stmt);
        self.span = outer;
    }

    fn stmt_ops(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let { name, ty, value } => {
                self.expr(value);
                self.emit(Op::CheckLet {
                    name: name.name.clone(),
                    ty: ty.clone(),
                    span: stmt.span.clone(),
                });
                if self.scopes.is_empty() {
                    let global = self.global(&name.name);
                    self.emit(Op::DefineGlobal(global));
                } else {
                    let slot = self.declare_local(&name.name);
                    self.emit(Op::StoreLocal(slot));
                }
            }
            StmtKind::Assign { name, value } => {
                self.expr(value);
                let op = match self.resolve_local(&name.name) {
                    Some(slot) => Op::AssignLocal {
                        slot,
                        name: name.name.clone(),
                        span: stmt.span.clone(),
                    },
                    None => Op::AssignGlobal {
                        global: self.global(&name.name),
                        name_span: name.span.clone(),
                        span: stmt.span.clone(),
                    },
                };
                self.emit(op);
            }
            StmtKind::Fn(decl) => {
                let index = self.function(decl);
                self.emit(Op::DefineFn(index));
            }
            StmtKind::Unit(name) => {
                self.emit(Op::DeclareUnit(name.clone()));
            }
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                // A multi-line `if` would otherwise put every header instruction on
                // its first line, which is right, but also its jumps, which are not.
                self.span = cond.span.clone();
                self.expr(cond);
                let skip_then = self.emit(Op::JumpUnless {
                    target: 0,
                    span: cond.span.clone(),
                });
                self.block(then_block);
                match else_branch {
                    None => self.patch(skip_then),
                    Some(branch) => {
                        self.span = closing_brace(then_block);
                        let skip_else = self.emit(Op::Jump(0));
                        self.patch(skip_then);
                        match branch {
                            ElseBranch::Block(block) => self.block(block),
                            ElseBranch::If(nested) => self.stmt(nested),
                        }
                        self.patch(skip_else);
                    }
                }
            }
            StmtKind::While { cond, body } => {
                let top = self.code.len();
                self.span = cond.span.clone();
                self.expr(cond);
                let exit = self.emit(Op::JumpUnless {
                    target: 0,
                    span: cond.span.clone(),
                });
                self.block(body);
                self.span = closing_brace(body);
                self.emit(Op::Jump(top));
                self.patch(exit);
            }
            StmtKind::Return(value) => {
                match value {
                    Some(expr) => self.expr(expr),
                    None => {
                        self.emit(Op::Nothing);
                    }
                }
                let span = stmt.span.clone();
                if self.in_function {
                    self.emit(Op::Return { span });
                } else {
                    self.emit(Op::ReturnOutsideFunction { span });
                }
            }
            StmtKind::Expr(expr) => {
                self.expr(expr);
                self.emit(Op::Pop);
            }
        }
    }

    /// Compiles a function body into its own `Function` and returns its index.
    fn function(&mut self, decl: &FnDecl) -> usize {
        let index = self.bytecode.functions.len();
        // Reserve the index first: nested `fn` statements in the body come after it.
        self.bytecode.functions.push(Function {
            decl: Some(Rc::new(decl.clone())),
            code: Vec::new(),
            spans: Vec::new(),
            slots: 0,
        });
        let mut body = FunctionCompiler::new(self.bytecode, true);
        body.scopes.push(Vec::new());
        for param in &decl.params {
            body.declare_local(&param.name.name);
        }
        body.block(&decl.body);
        body.span = closing_brace(&decl.body);
        body.emit(Op::Nothing);
        body.emit(Op::Return {
            span: decl.body.span.clone(),
        });
        let (code, spans, slots) = body.finish();
        let function = &mut self.bytecode.functions[index];
        function.code = code;
        function.spans = spans;
        function.slots = slots;
        index
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Number { value, unit } => {
                self.emit(Op::Number {
                    value: *value,
                    unit: unit.clone(),
                });
            }
            ExprKind::Bool(b) => {
                self.emit(Op::Bool(*b));
            }
            ExprKind::Str(text) => {
                self.emit(Op::Str(Rc::from(text.as_str())));
            }
            ExprKind::Var(name) => {
                let op = match self.resolve_local(name) {
                    Some(slot) => Op::LoadLocal(slot),
                    None => Op::LoadGlobal {
                        global: self.global(name),
                        span: expr.span.clone(),
                    },
                };
                self.emit(op);
            }
            ExprKind::Unary { op, operand } => {
                self.expr(operand);
                self.emit(Op::Unary {
                    op: *op,
                    operand_span: operand.span.clone(),
                });
            }
            ExprKind::Binary { op, lhs, rhs } if matches!(op, BinaryOp::And | BinaryOp::Or) => {
                self.expr(lhs);
                self.emit(Op::BoolOperand {
                    op: *op,
                    span: lhs.span.clone(),
                });
                let skip = self.emit(Op::ShortCircuit {
                    when: *op == BinaryOp::Or,
                    target: 0,
                });
                self.expr(rhs);
                self.emit(Op::BoolOperand {
                    op: *op,
                    span: rhs.span.clone(),
                });
                self.patch(skip);
            }
            ExprKind::Binary { op, lhs, rhs } => {
                self.expr(lhs);
                self.expr(rhs);
                self.emit(Op::Binary {
                    op: *op,
                    span: expr.span.clone(),
                    rhs_span: rhs.span.clone(),
                });
            }
            ExprKind::Call { callee, args } => {
                for arg in args {
                    self.expr(arg);
                }
                // `print` cannot be redefined, so it is decided here rather than at run time.
                if callee.name == "print" {
                    self.emit(Op::Print { args: args.len() });
                    return;
                }
                let site = CallSite {
                    function: intern(&mut self.bytecode.function_names, &callee.name),
                    callee: callee.clone(),
                    span: expr.span.clone(),
                    arg_spans: args.iter().map(|arg| arg.span.clone()).collect(),
                };
                self.bytecode.call_sites.push(site);
                self.emit(Op::Call {
                    site: self.bytecode.call_sites.len() - 1,
                });
            }
        }
    }
}

fn intern(names: &mut Vec<String>, name: &str) -> usize {
    names
        .iter()
        .position(|known| known == name)
        .unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        })
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    function: usize,
    ip: usize,
    /// Where this frame's local slots start in `Vm::locals`.
    base: usize,
}

type RunResult<T> = Result<T, Diagnostic>;

struct Vm {
    bytecode: Rc<Bytecode>,
    out: String,
    stack: Vec<Value>,
    locals: Vec<Value>,
    frames: Vec<Frame>,
    globals: Vec<Option<Value>>,
    /// Defined functions by `Bytecode::function_names` index.
    defined: Vec<Option<usize>>,
    /// Names of every function defined so far, including ones that are never called.
    defined_names: HashSet<String>,
    units: HashSet<String>,
}

impl Vm {
    fn new(bytecode: Rc<Bytecode>) -> Self {
        Self {
            locals: vec![Value::Nothing; bytecode.functions[0].slots],
            globals: vec![None; bytecode.globals.len()],
            defined: vec![None; bytecode.function_names.len()],
            bytecode,
            out: String::new(),
            stack: Vec::new(),
            frames: vec![Frame {
                function: 0,
                ip: 0,
                base: 0,
            }],
            defined_names: HashSet::new(),
            units: SI_BASE_UNITS.iter().map(|&u| u.to_owned()).collect(),
        }
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().expect("the compiler balances the stack")
    }

    fn peek(&self) -> &Value {
        self.stack.last().expect("the compiler balances the stack")
    }

    fn run(&mut self) -> RunResult<()> {
        while !self.step()? {}
        Ok(())
    }

    /// The instruction the next `step` runs.
    fn current_op(&self) -> &Op {
        let frame = self.frames.last().expect("main frame is never popped");
        &self.bytecode.functions[frame.function].code[frame.ip]
    }

    /// Runs one instruction. Returns true once the program has halted.
    fn step(&mut self) -> RunResult<bool> {
        let bytecode = Rc::clone(&self.bytecode);
        let frame = self.frames.last_mut().expect("main frame is never popped");
        let op = &bytecode.functions[frame.function].code[frame.ip];
        frame.ip += 1;
        let base = frame.base;
        match op {
            Op::Number { value, unit } => {
                let dim = match unit {
                    Some(unit) => units::resolve(unit, &self.units)?,
                    None => Dimension::dimensionless(),
                };
                self.stack.push(Value::Quantity { value: *value, dim });
            }
            Op::Bool(b) => self.stack.push(Value::Bool(*b)),
            Op::Str(text) => self.stack.push(Value::Str(Rc::clone(text))),
            Op::Nothing => self.stack.push(Value::Nothing),
            Op::LoadLocal(slot) => self.stack.push(self.locals[base + slot].clone()),
            Op::LoadGlobal { global, span } => self.load_global(*global, span)?,
            Op::CheckLet { name, ty, span } => self.check_let(name, ty.as_ref(), span)?,
            Op::StoreLocal(slot) => self.locals[base + slot] = self.pop(),
            Op::DefineGlobal(global) => self.globals[*global] = Some(self.pop()),
            Op::AssignLocal { slot, name, span } => {
                let value = self.pop();
                check_assign(&self.locals[base + slot], &value, name, span)?;
                self.locals[base + slot] = value;
            }
            Op::AssignGlobal {
                global,
                name_span,
                span,
            } => self.assign_global(*global, name_span, span)?,
            Op::Pop => {
                self.pop();
            }
            Op::Unary { op, operand_span } => {
                let operand = self.pop();
                self.stack.push(value::unary(*op, operand, operand_span)?);
            }
            Op::Binary { op, span, rhs_span } => {
                let right = self.pop();
                let left = self.pop();
                let result = value::binary(*op, &left, &right, span, rhs_span)?;
                self.stack.push(result);
            }
            Op::BoolOperand { op, span } => {
                value::bool_operand(*op, self.peek(), span)?;
            }
            Op::ShortCircuit { when, target } => {
                if *self.peek() == Value::Bool(*when) {
                    self.jump(*target);
                } else {
                    self.pop();
                }
            }
            Op::JumpUnless { target, span } => {
                let cond = self.pop();
                if !value::condition(&cond, span)? {
                    self.jump(*target);
                }
            }
            Op::Jump(target) => self.jump(*target),
            Op::Print { args } => {
                let first = self.stack.len() - args;
                for value in self.stack.drain(first..) {
                    self.out.push_str(&value.to_string());
                }
                self.out.push('\n');
                self.stack.push(Value::Nothing);
            }
            Op::Call { site } => self.call(&bytecode.call_sites[*site])?,
            Op::Return { span } => self.return_from_call(span)?,
            Op::ReturnOutsideFunction { span } => {
                return Err(Diagnostic::new(
                    "`return` outside a function",
                    span.clone(),
                    "only allowed inside `fn`",
                ));
            }
            Op::DefineFn(index) => self.define_fn(*index)?,
            Op::DeclareUnit(name) => self.declare_unit(name)?,
            Op::Halt => return Ok(true),
        }
        Ok(false)
    }

    fn load_global(&mut self, global: usize, span: &Span) -> RunResult<()> {
        let Some(value) = &self.globals[global] else {
            return Err(Diagnostic::new(
                format!("undefined variable `{}`", self.bytecode.globals[global]),
                span.clone(),
                "not declared in this function or at the top level",
            ));
        };
        self.stack.push(value.clone());
        Ok(())
    }

    fn assign_global(&mut self, global: usize, name_span: &Span, span: &Span) -> RunResult<()> {
        let value = self.pop();
        let name = &self.bytecode.globals[global];
        let Some(held) = &self.globals[global] else {
            return Err(Diagnostic::new(
                format!("cannot assign to undefined variable `{name}`"),
                name_span.clone(),
                "declare it first with `let`",
            ));
        };
        check_assign(held, &value, name, span)?;
        self.globals[global] = Some(value);
        Ok(())
    }

    fn declare_unit(&mut self, name: &Ident) -> RunResult<()> {
        if self.units.insert(name.name.clone()) {
            return Ok(());
        }
        Err(Diagnostic::new(
            format!("unit `{}` is already defined", name.name),
            name.span.clone(),
            "declared before or built in",
        ))
    }

    fn jump(&mut self, target: usize) {
        self.frames.last_mut().expect("a frame is running").ip = target;
    }

    fn check_let(&self, name: &str, ty: Option<&Type>, span: &Span) -> RunResult<()> {
        let value = self.peek();
        if *value == Value::Nothing {
            return Err(Diagnostic::new(
                format!("`{name}` would hold no value"),
                span.clone(),
                "the right-hand side returns nothing",
            ));
        }
        if let Some(ty) = ty {
            let expected = self.resolve_type(ty)?;
            let found = value.value_type();
            if found != expected {
                return Err(Diagnostic::new(
                    format!("`{name}` is declared {expected} but given {found}"),
                    span.clone(),
                    format!("this is {found}"),
                ));
            }
        }
        Ok(())
    }

    fn define_fn(&mut self, index: usize) -> RunResult<()> {
        let bytecode = Rc::clone(&self.bytecode);
        let decl = bytecode.functions[index]
            .decl
            .as_ref()
            .expect("only function bodies are defined by `fn`");
        let name = &decl.name;
        if name.name == "print" || self.defined_names.contains(name.name.as_str()) {
            return Err(Diagnostic::new(
                format!("function `{}` is already defined", name.name),
                name.span.clone(),
                "choose another name",
            ));
        }
        self.defined_names.insert(name.name.clone());
        if let Some(called) = bytecode.function_names.iter().position(|n| *n == name.name) {
            self.defined[called] = Some(index);
        }
        Ok(())
    }

    fn call(&mut self, site: &CallSite) -> RunResult<()> {
        let Some(index) = self.defined[site.function] else {
            return Err(Diagnostic::new(
                format!("undefined function `{}`", site.callee.name),
                site.callee.span.clone(),
                "no `fn` with this name has run yet",
            ));
        };
        let bytecode = Rc::clone(&self.bytecode);
        let function = &bytecode.functions[index];
        let decl = function
            .decl
            .as_ref()
            .expect("a defined function has a decl");
        let given = site.arg_spans.len();
        if given != decl.params.len() {
            return Err(Diagnostic::new(
                format!(
                    "`{}` takes {} argument(s) but was given {given}",
                    decl.name.name,
                    decl.params.len(),
                ),
                site.span.clone(),
                "wrong number of arguments",
            ));
        }
        // The main frame is not a call.
        if self.frames.len() - 1 == MAX_CALL_DEPTH {
            return Err(Diagnostic::new(
                format!("recursion deeper than {MAX_CALL_DEPTH} calls"),
                site.span.clone(),
                "this call goes one level too deep",
            ));
        }

        let first_arg = self.stack.len() - given;
        for ((param, value), arg_span) in decl
            .params
            .iter()
            .zip(&self.stack[first_arg..])
            .zip(&site.arg_spans)
        {
            let expected = self.resolve_type(&param.ty)?;
            let found = value.value_type();
            if found != expected {
                return Err(Diagnostic::new(
                    format!(
                        "argument `{}` of `{}` must be {expected}, found {found}",
                        param.name.name, decl.name.name
                    ),
                    arg_span.clone(),
                    format!("this is {found}"),
                ));
            }
        }

        let base = self.locals.len();
        self.locals.extend(self.stack.drain(first_arg..));
        self.locals.resize(base + function.slots, Value::Nothing);
        self.frames.push(Frame {
            function: index,
            ip: 0,
            base,
        });
        Ok(())
    }

    fn return_from_call(&mut self, span: &Span) -> RunResult<()> {
        let frame = self.frames.pop().expect("`Return` only runs inside a call");
        let bytecode = Rc::clone(&self.bytecode);
        let decl = bytecode.functions[frame.function]
            .decl
            .as_ref()
            .expect("a called function has a decl");
        let value = self.pop();
        let expected = match &decl.ret {
            Some(ty) => self.resolve_type(ty)?,
            None => ValueType::Nothing,
        };
        let found = value.value_type();
        if found != expected {
            return Err(Diagnostic::new(
                format!(
                    "`{}` must return {expected}, but returned {found}",
                    decl.name.name
                ),
                span.clone(),
                format!("this gives {found}"),
            ));
        }
        self.locals.truncate(frame.base);
        self.stack.push(value);
        Ok(())
    }

    fn resolve_type(&self, ty: &Type) -> RunResult<ValueType> {
        Ok(match ty {
            Type::Quantity(unit) => ValueType::Quantity(units::resolve(unit, &self.units)?),
            Type::Bool(_) => ValueType::Bool,
            Type::Str(_) => ValueType::Str,
        })
    }
}

fn check_assign(held: &Value, given: &Value, name: &str, span: &Span) -> RunResult<()> {
    let (held, given) = (held.value_type(), given.value_type());
    if held == given {
        return Ok(());
    }
    Err(Diagnostic::new(
        format!("cannot assign {given} to `{name}`, which holds {held}"),
        span.clone(),
        format!("this is {given}"),
    )
    .with_note("a variable keeps the unit it was first given"))
}

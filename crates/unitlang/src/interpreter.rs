//! Tree-walking interpreter over the syntax tree.
//!
//! Units are checked here at run time: adding `[m]` to `[s]` stops the program with a
//! diagnostic at the `+`. The static unit checker (milestone 4) will reject the same
//! programs before they run; this interpreter is the reference it is tested against.
//! The language has no closures (ADR 0002), so a function body sees its own locals
//! and the globals, never the caller's locals.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

use crate::ast::{
    BinaryOp, Block, ElseBranch, Expr, ExprKind, FnDecl, Ident, Program, Stmt, StmtKind, Type,
    UnaryOp, UnitExpr, UnitExprKind,
};
use crate::diagnostics::Diagnostic;
use crate::lexer::Span;
use crate::units::{Dimension, SI_BASE_UNITS};

/// Each unitlang call nests several Rust frames. 200 calls overflowed a 2 MB test
/// thread in a debug build; 100 fits there and in a 1 MB release stack (ADR 0004).
const MAX_CALL_DEPTH: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Quantity {
        value: f64,
        dim: Dimension,
    },
    Bool(bool),
    Str(Rc<str>),
    /// What a function without a return type gives back.
    Nothing,
}

/// The run-time type of a value, matched against annotations such as `[m/s]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueType {
    Quantity(Dimension),
    Bool,
    Str,
    Nothing,
}

impl Value {
    #[must_use]
    pub fn value_type(&self) -> ValueType {
        match self {
            Value::Quantity { dim, .. } => ValueType::Quantity(dim.clone()),
            Value::Bool(_) => ValueType::Bool,
            Value::Str(_) => ValueType::Str,
            Value::Nothing => ValueType::Nothing,
        }
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueType::Quantity(dim) => write!(f, "[{dim}]"),
            ValueType::Bool => write!(f, "bool"),
            ValueType::Str => write!(f, "str"),
            ValueType::Nothing => write!(f, "no value"),
        }
    }
}

/// How `print` shows a value: `40.5 m`, `true`, or the string's text.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Quantity { value, dim } if dim.is_dimensionless() => write!(f, "{value}"),
            Value::Quantity { value, dim } => write!(f, "{value} {dim}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(text) => write!(f, "{text}"),
            Value::Nothing => write!(f, "(no value)"),
        }
    }
}

/// Runs `program`, appending everything it prints to `out`.
///
/// Output printed before a run-time error stays in `out`, as it would on a terminal.
///
/// # Errors
///
/// The first run-time error: mismatched units, a wrong argument count, an undefined
/// name, division by zero, or recursion deeper than 100 calls.
pub fn run(program: &Program, out: &mut String) -> Result<(), Diagnostic> {
    let mut interpreter = Interpreter {
        out,
        units: SI_BASE_UNITS.iter().map(|&u| u.to_owned()).collect(),
        functions: HashMap::new(),
        globals: HashMap::new(),
        locals: Vec::new(),
        call_depth: 0,
    };
    for stmt in &program.stmts {
        if let Flow::Return(_, span) = interpreter.exec(stmt)? {
            return Err(Diagnostic::new(
                "`return` outside a function",
                span,
                "only allowed inside `fn`",
            ));
        }
    }
    Ok(())
}

enum Flow {
    Next,
    Return(Value, Span),
}

type RunResult<T> = Result<T, Diagnostic>;

struct Interpreter<'out> {
    out: &'out mut String,
    units: HashSet<String>,
    functions: HashMap<String, Rc<FnDecl>>,
    globals: HashMap<String, Value>,
    /// Block scopes of the running function, innermost last. At the top level this
    /// holds only the scopes of `if` and `while` blocks.
    locals: Vec<HashMap<String, Value>>,
    call_depth: usize,
}

impl Interpreter<'_> {
    fn exec(&mut self, stmt: &Stmt) -> RunResult<Flow> {
        match &stmt.kind {
            StmtKind::Let { name, ty, value } => self.exec_let(stmt, name, ty.as_ref(), value)?,
            StmtKind::Assign { name, value } => self.exec_assign(stmt, name, value)?,
            StmtKind::Fn(decl) => {
                let name = &decl.name;
                if name.name == "print" || self.functions.contains_key(&name.name) {
                    return Err(Diagnostic::new(
                        format!("function `{}` is already defined", name.name),
                        name.span.clone(),
                        "choose another name",
                    ));
                }
                self.functions
                    .insert(name.name.clone(), Rc::new(decl.clone()));
            }
            StmtKind::Unit(name) => {
                if !self.units.insert(name.name.clone()) {
                    return Err(Diagnostic::new(
                        format!("unit `{}` is already defined", name.name),
                        name.span.clone(),
                        "declared before or built in",
                    ));
                }
            }
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                return if self.eval_condition(cond)? {
                    self.exec_block(then_block)
                } else {
                    match else_branch {
                        None => Ok(Flow::Next),
                        Some(ElseBranch::Block(block)) => self.exec_block(block),
                        Some(ElseBranch::If(nested)) => self.exec(nested),
                    }
                };
            }
            StmtKind::While { cond, body } => {
                while self.eval_condition(cond)? {
                    if let flow @ Flow::Return(..) = self.exec_block(body)? {
                        return Ok(flow);
                    }
                }
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(expr) => self.eval(expr)?,
                    None => Value::Nothing,
                };
                return Ok(Flow::Return(value, stmt.span.clone()));
            }
            StmtKind::Expr(expr) => {
                self.eval(expr)?;
            }
        }
        Ok(Flow::Next)
    }

    fn exec_let(
        &mut self,
        stmt: &Stmt,
        name: &Ident,
        ty: Option<&Type>,
        value: &Expr,
    ) -> RunResult<()> {
        let value = self.eval(value)?;
        if value == Value::Nothing {
            return Err(Diagnostic::new(
                format!("`{}` would hold no value", name.name),
                stmt.span.clone(),
                "the right-hand side returns nothing",
            ));
        }
        if let Some(ty) = ty {
            let expected = self.resolve_type(ty)?;
            let found = value.value_type();
            if found != expected {
                return Err(Diagnostic::new(
                    format!("`{}` is declared {expected} but given {found}", name.name),
                    stmt.span.clone(),
                    format!("this is {found}"),
                ));
            }
        }
        self.define(&name.name, value);
        Ok(())
    }

    fn exec_assign(&mut self, stmt: &Stmt, name: &Ident, value: &Expr) -> RunResult<()> {
        let value = self.eval(value)?;
        let Some(slot) = self.lookup_mut(&name.name) else {
            return Err(Diagnostic::new(
                format!("cannot assign to undefined variable `{}`", name.name),
                name.span.clone(),
                "declare it first with `let`",
            ));
        };
        let (held, given) = (slot.value_type(), value.value_type());
        if held != given {
            return Err(Diagnostic::new(
                format!(
                    "cannot assign {given} to `{}`, which holds {held}",
                    name.name
                ),
                stmt.span.clone(),
                format!("this is {given}"),
            )
            .with_note("a variable keeps the unit it was first given"));
        }
        *slot = value;
        Ok(())
    }

    fn exec_block(&mut self, block: &Block) -> RunResult<Flow> {
        self.locals.push(HashMap::new());
        let mut flow = Ok(Flow::Next);
        for stmt in &block.stmts {
            flow = self.exec(stmt);
            if !matches!(flow, Ok(Flow::Next)) {
                break;
            }
        }
        self.locals.pop();
        flow
    }

    fn define(&mut self, name: &str, value: Value) {
        let scope = self.locals.last_mut().unwrap_or(&mut self.globals);
        scope.insert(name.to_owned(), value);
    }

    fn lookup(&self, name: &str) -> Option<&Value> {
        self.locals
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.globals.get(name))
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Value> {
        match self
            .locals
            .iter()
            .rposition(|scope| scope.contains_key(name))
        {
            Some(index) => self.locals[index].get_mut(name),
            None => self.globals.get_mut(name),
        }
    }

    fn eval_condition(&mut self, cond: &Expr) -> RunResult<bool> {
        match self.eval(cond)? {
            Value::Bool(b) => Ok(b),
            other => Err(Diagnostic::new(
                format!("condition must be bool, found {}", other.value_type()),
                cond.span.clone(),
                "not a bool",
            )),
        }
    }

    fn eval(&mut self, expr: &Expr) -> RunResult<Value> {
        match &expr.kind {
            ExprKind::Number { value, unit } => {
                let dim = match unit {
                    Some(unit) => self.resolve_unit(unit)?,
                    None => Dimension::dimensionless(),
                };
                Ok(Value::Quantity { value: *value, dim })
            }
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Str(text) => Ok(Value::Str(Rc::from(text.as_str()))),
            ExprKind::Var(name) => self.lookup(name).cloned().ok_or_else(|| {
                Diagnostic::new(
                    format!("undefined variable `{name}`"),
                    expr.span.clone(),
                    "not declared in this function or at the top level",
                )
            }),
            ExprKind::Unary { op, operand } => {
                let value = self.eval(operand)?;
                match (op, value) {
                    (UnaryOp::Neg, Value::Quantity { value, dim }) => {
                        Ok(Value::Quantity { value: -value, dim })
                    }
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (op, value) => {
                        let wanted = match op {
                            UnaryOp::Neg => "a number",
                            UnaryOp::Not => "a bool",
                        };
                        Err(Diagnostic::new(
                            format!("expected {wanted}, found {}", value.value_type()),
                            operand.span.clone(),
                            format!("this is {}", value.value_type()),
                        ))
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.eval_binary(*op, lhs, rhs, &expr.span),
            ExprKind::Call { callee, args } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg)?);
                }
                if callee.name == "print" {
                    for value in &values {
                        self.out.push_str(&value.to_string());
                    }
                    self.out.push('\n');
                    return Ok(Value::Nothing);
                }
                let Some(decl) = self.functions.get(&callee.name).cloned() else {
                    return Err(Diagnostic::new(
                        format!("undefined function `{}`", callee.name),
                        callee.span.clone(),
                        "no `fn` with this name has run yet",
                    ));
                };
                self.call(&decl, values, args, &expr.span)
            }
        }
    }

    fn eval_binary(
        &mut self,
        op: BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
        span: &Span,
    ) -> RunResult<Value> {
        // `&&` and `||` skip the right side, so it must not be evaluated up front.
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let left = self.eval_bool_operand(op, lhs)?;
            if left == (op == BinaryOp::Or) {
                return Ok(Value::Bool(left));
            }
            return Ok(Value::Bool(self.eval_bool_operand(op, rhs)?));
        }

        let left = self.eval(lhs)?;
        let right = self.eval(rhs)?;
        let mismatch = |what: &str| {
            Diagnostic::new(
                format!(
                    "cannot {what} {} and {}",
                    left.value_type(),
                    right.value_type()
                ),
                span.clone(),
                format!(
                    "left is {}, right is {}",
                    left.value_type(),
                    right.value_type()
                ),
            )
        };

        if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
            if left.value_type() != right.value_type() {
                return Err(mismatch("compare")
                    .with_note("`==` and `!=` need both sides to have the same type and unit"));
            }
            return Ok(Value::Bool((left == right) == (op == BinaryOp::Eq)));
        }

        let (Value::Quantity { value: a, dim: da }, Value::Quantity { value: b, dim: db }) =
            (&left, &right)
        else {
            return Err(mismatch(&format!("apply `{}` to", op.symbol())));
        };
        let (a, b) = (*a, *b);
        let overflow = || {
            Diagnostic::new(
                "unit power out of range",
                span.clone(),
                "the result's unit exponent does not fit in 32 bits",
            )
        };

        let same_unit = |verb: &str| {
            if da == db {
                Ok(())
            } else {
                Err(mismatch(verb)
                    .with_note("both sides need the same unit; multiply or divide to convert"))
            }
        };

        let quantity = |value: f64, dim: Dimension| Value::Quantity { value, dim };
        match op {
            BinaryOp::Add => same_unit("add").map(|()| quantity(a + b, da.clone())),
            BinaryOp::Sub => same_unit("subtract").map(|()| quantity(a - b, da.clone())),
            BinaryOp::Mul => Ok(quantity(a * b, da.mul(db).ok_or_else(overflow)?)),
            BinaryOp::Div => {
                if b == 0.0 {
                    return Err(Diagnostic::new(
                        "division by zero",
                        rhs.span.clone(),
                        "this is zero",
                    ));
                }
                Ok(quantity(a / b, da.div(db).ok_or_else(overflow)?))
            }
            BinaryOp::Pow => {
                if !db.is_dimensionless() {
                    return Err(Diagnostic::new(
                        format!("a power must be dimensionless, found [{db}]"),
                        rhs.span.clone(),
                        "has a unit",
                    ));
                }
                if da.is_dimensionless() {
                    return Ok(quantity(a.powf(b), Dimension::dimensionless()));
                }
                let power = whole_power(b).ok_or_else(|| {
                    Diagnostic::new(
                        format!("cannot raise [{da}] to the power {b}"),
                        rhs.span.clone(),
                        "not a whole number",
                    )
                    .with_note("a quantity with a unit can only be raised to a whole-number power")
                })?;
                Ok(quantity(a.powi(power), da.pow(power).ok_or_else(overflow)?))
            }
            BinaryOp::Less => same_unit("compare").map(|()| Value::Bool(a < b)),
            BinaryOp::LessEq => same_unit("compare").map(|()| Value::Bool(a <= b)),
            BinaryOp::Greater => same_unit("compare").map(|()| Value::Bool(a > b)),
            BinaryOp::GreaterEq => same_unit("compare").map(|()| Value::Bool(a >= b)),
            BinaryOp::Eq | BinaryOp::NotEq | BinaryOp::And | BinaryOp::Or => {
                unreachable!("handled before the numeric operators")
            }
        }
    }

    fn eval_bool_operand(&mut self, op: BinaryOp, operand: &Expr) -> RunResult<bool> {
        match self.eval(operand)? {
            Value::Bool(b) => Ok(b),
            other => Err(Diagnostic::new(
                format!(
                    "`{}` needs bool operands, found {}",
                    op.symbol(),
                    other.value_type()
                ),
                operand.span.clone(),
                "not a bool",
            )),
        }
    }

    fn call(
        &mut self,
        decl: &FnDecl,
        values: Vec<Value>,
        args: &[Expr],
        call_span: &Span,
    ) -> RunResult<Value> {
        if values.len() != decl.params.len() {
            return Err(Diagnostic::new(
                format!(
                    "`{}` takes {} argument(s) but was given {}",
                    decl.name.name,
                    decl.params.len(),
                    values.len()
                ),
                call_span.clone(),
                "wrong number of arguments",
            ));
        }
        if self.call_depth == MAX_CALL_DEPTH {
            return Err(Diagnostic::new(
                format!("recursion deeper than {MAX_CALL_DEPTH} calls"),
                call_span.clone(),
                "this call goes one level too deep",
            ));
        }

        let mut params = HashMap::new();
        for ((param, value), arg) in decl.params.iter().zip(values).zip(args) {
            let expected = self.resolve_type(&param.ty)?;
            let found = value.value_type();
            if found != expected {
                return Err(Diagnostic::new(
                    format!(
                        "argument `{}` of `{}` must be {expected}, found {found}",
                        param.name.name, decl.name.name
                    ),
                    arg.span.clone(),
                    format!("this is {found}"),
                ));
            }
            params.insert(param.name.name.clone(), value);
        }

        let caller_locals = std::mem::replace(&mut self.locals, vec![params]);
        self.call_depth += 1;
        let flow = self.exec_block(&decl.body);
        self.call_depth -= 1;
        self.locals = caller_locals;

        let (value, span) = match flow? {
            Flow::Return(value, span) => (value, span),
            Flow::Next => (Value::Nothing, decl.body.span.clone()),
        };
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
                span,
                format!("this gives {found}"),
            ));
        }
        Ok(value)
    }

    fn resolve_type(&self, ty: &Type) -> RunResult<ValueType> {
        Ok(match ty {
            Type::Quantity(unit) => ValueType::Quantity(self.resolve_unit(unit)?),
            Type::Bool(_) => ValueType::Bool,
            Type::Str(_) => ValueType::Str,
        })
    }

    fn resolve_unit(&self, unit: &UnitExpr) -> RunResult<Dimension> {
        let overflow = || {
            Diagnostic::new(
                "unit power out of range",
                unit.span.clone(),
                "exponent does not fit in 32 bits",
            )
        };
        match &unit.kind {
            UnitExprKind::Dimensionless => Ok(Dimension::dimensionless()),
            UnitExprKind::Base(name) if self.units.contains(name) => Ok(Dimension::base(name)),
            UnitExprKind::Base(name) => Err(Diagnostic::new(
                format!("unknown unit `{name}`"),
                unit.span.clone(),
                "not an SI base unit or a declared unit",
            )
            .with_note(format!("declare it first with `unit {name};`"))),
            UnitExprKind::Mul(lhs, rhs) => self
                .resolve_unit(lhs)?
                .mul(&self.resolve_unit(rhs)?)
                .ok_or_else(overflow),
            UnitExprKind::Div(lhs, rhs) => self
                .resolve_unit(lhs)?
                .div(&self.resolve_unit(rhs)?)
                .ok_or_else(overflow),
            UnitExprKind::Pow(base, power) => {
                self.resolve_unit(base)?.pow(*power).ok_or_else(overflow)
            }
        }
    }
}

/// `power` as an `i32` if it is a whole number in range.
fn whole_power(power: f64) -> Option<i32> {
    let in_range =
        power.fract() == 0.0 && power >= f64::from(i32::MIN) && power <= f64::from(i32::MAX);
    // The cast saturates out of range, and `in_range` drops those values.
    #[allow(clippy::cast_possible_truncation)]
    in_range.then_some(power as i32)
}

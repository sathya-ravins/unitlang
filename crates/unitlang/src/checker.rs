//! Static type and unit checker, run before the interpreter.
//!
//! It rejects programs whose types or units cannot line up, so `3[m] + 2[s]` fails
//! before anything prints, even inside a branch that never runs. A program it accepts
//! can still stop at run time, but only for division by zero or recursion deeper than
//! 100 calls (ADR 0005). It does no flow analysis, so to keep that promise it is
//! stricter than the interpreter in a few places, each listed in the ADR.

use std::collections::{HashMap, HashSet};

use crate::ast::{
    BinaryOp, Block, ElseBranch, Expr, ExprKind, FnDecl, Ident, Program, Stmt, StmtKind, Type,
    UnaryOp, UnitExpr,
};
use crate::diagnostics::Diagnostic;
use crate::interpreter::ValueType;
use crate::lexer::Span;
use crate::units::{self, Dimension, SI_BASE_UNITS};

/// Checks `program` without running it.
///
/// # Errors
///
/// Every type and unit error found, in source order. An expression whose type could
/// not be worked out is reported once; the expressions around it are not reported again.
pub fn check(program: &Program) -> Result<(), Vec<Diagnostic>> {
    let mut checker = Checker {
        units: SI_BASE_UNITS.iter().map(|&u| u.to_owned()).collect(),
        functions: HashMap::new(),
        globals: HashMap::new(),
        scopes: Vec::new(),
        current_fn: None,
        diagnostics: Vec::new(),
    };
    for stmt in &program.stmts {
        checker.stmt(stmt);
    }
    if checker.diagnostics.is_empty() {
        Ok(())
    } else {
        Err(checker.diagnostics)
    }
}

/// A type, or `None` when it could not be worked out because of an error already
/// reported. Checks that meet `None` stay quiet, so one mistake gives one diagnostic.
type Checked = Option<ValueType>;

#[derive(Clone)]
struct Signature {
    params: Vec<(String, Checked)>,
    /// `ValueType::Nothing` for a function without a return type.
    ret: Checked,
}

struct CurrentFn {
    name: String,
    ret: Checked,
}

struct Checker {
    units: HashSet<String>,
    functions: HashMap<String, Signature>,
    globals: HashMap<String, Checked>,
    /// Block scopes, innermost last, as in the interpreter: inside a function they
    /// start with its parameters, at the top level they are `if` and `while` blocks.
    scopes: Vec<HashMap<String, Checked>>,
    current_fn: Option<CurrentFn>,
    diagnostics: Vec<Diagnostic>,
}

impl Checker {
    fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    fn at_top_level(&self) -> bool {
        self.current_fn.is_none() && self.scopes.is_empty()
    }

    /// Checks one statement and says whether it always ends in `return`.
    fn stmt(&mut self, stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Let { name, ty, value } => self.let_stmt(stmt, name, ty.as_ref(), value),
            StmtKind::Assign { name, value } => self.assign(stmt, name, value),
            StmtKind::Fn(decl) => self.fn_decl(stmt, decl),
            StmtKind::Unit(name) => self.unit_decl(stmt, name),
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.condition(cond);
                let then_returns = self.block(then_block);
                let else_returns = match else_branch {
                    None => false,
                    Some(ElseBranch::Block(block)) => self.block(block),
                    Some(ElseBranch::If(nested)) => self.stmt(nested),
                };
                return then_returns && else_returns;
            }
            StmtKind::While { cond, body } => {
                // The body may run zero times, so a `return` inside it does not count.
                self.condition(cond);
                self.block(body);
            }
            StmtKind::Return(value) => {
                self.return_stmt(stmt, value.as_ref());
                return true;
            }
            StmtKind::Expr(expr) => {
                self.expr(expr);
            }
        }
        false
    }

    fn let_stmt(&mut self, stmt: &Stmt, name: &Ident, ty: Option<&Type>, value: &Expr) {
        let found = self.expr(value);
        if found == Some(ValueType::Nothing) {
            self.report(Diagnostic::new(
                format!("`{}` would hold no value", name.name),
                stmt.span.clone(),
                "the right-hand side returns nothing",
            ));
        }
        let bound = match ty {
            // A variable holding no value was just reported; uses of it stay quiet.
            None if found == Some(ValueType::Nothing) => None,
            None => found,
            Some(ty) => {
                let expected = self.resolve_type(ty);
                if let (Some(expected), Some(found)) = (&expected, &found) {
                    if found != expected && *found != ValueType::Nothing {
                        self.report(Diagnostic::new(
                            format!("`{}` is declared {expected} but given {found}", name.name),
                            stmt.span.clone(),
                            format!("this is {found}"),
                        ));
                    }
                }
                expected
            }
        };

        if self.at_top_level() {
            // Functions read globals when they are called, not when they are declared,
            // so a global must keep one type for the checks on function bodies to hold.
            if let Some(Some(held)) = self.globals.get(&name.name) {
                if let Some(new) = &bound {
                    if held != new {
                        self.report(
                            Diagnostic::new(
                                format!(
                                    "global `{}` already holds {held}; this `let` gives it {new}",
                                    name.name
                                ),
                                stmt.span.clone(),
                                format!("this is {new}"),
                            )
                            .with_note("a global keeps its first type, since functions read it"),
                        );
                        return;
                    }
                }
            }
        }
        self.define(&name.name, bound);
    }

    fn assign(&mut self, stmt: &Stmt, name: &Ident, value: &Expr) {
        let given = self.expr(value);
        let Some(held) = self.lookup(&name.name) else {
            self.report(Diagnostic::new(
                format!("cannot assign to undefined variable `{}`", name.name),
                name.span.clone(),
                "declare it first with `let`",
            ));
            return;
        };
        if let (Some(held), Some(given)) = (held, given) {
            if held != given {
                self.report(
                    Diagnostic::new(
                        format!(
                            "cannot assign {given} to `{}`, which holds {held}",
                            name.name
                        ),
                        stmt.span.clone(),
                        format!("this is {given}"),
                    )
                    .with_note("a variable keeps the unit it was first given"),
                );
            }
        }
    }

    fn fn_decl(&mut self, stmt: &Stmt, decl: &FnDecl) {
        let name = &decl.name;
        if !self.at_top_level() {
            self.report(
                Diagnostic::new(
                    "`fn` must be at the top level",
                    stmt.span.clone(),
                    "declared inside a block",
                )
                .with_note(
                    "the checker needs every function to exist before code that calls it runs",
                ),
            );
            return;
        }
        if name.name == "print" || self.functions.contains_key(&name.name) {
            self.report(Diagnostic::new(
                format!("function `{}` is already defined", name.name),
                name.span.clone(),
                "choose another name",
            ));
            return;
        }

        let params: Vec<(String, Checked)> = decl
            .params
            .iter()
            .map(|param| (param.name.name.clone(), self.resolve_type(&param.ty)))
            .collect();
        let ret = match &decl.ret {
            Some(ty) => self.resolve_type(ty),
            None => Some(ValueType::Nothing),
        };
        // Registered before the body is checked, so the function can call itself.
        self.functions.insert(
            name.name.clone(),
            Signature {
                params: params.clone(),
                ret: ret.clone(),
            },
        );

        self.scopes.push(params.into_iter().collect());
        self.current_fn = Some(CurrentFn {
            name: name.name.clone(),
            ret: ret.clone(),
        });
        let always_returns = self.block(&decl.body);
        self.current_fn = None;
        self.scopes.clear();

        if let Some(ret) = ret {
            if ret != ValueType::Nothing && !always_returns {
                self.report(
                    Diagnostic::new(
                        format!("`{}` can reach its end without returning {ret}", name.name),
                        name.span.clone(),
                        "some path through this function has no `return`",
                    )
                    .with_note("a `return` inside a `while` does not count: the loop may not run"),
                );
            }
        }
    }

    fn unit_decl(&mut self, stmt: &Stmt, name: &Ident) {
        if !self.at_top_level() {
            self.report(Diagnostic::new(
                "`unit` must be at the top level",
                stmt.span.clone(),
                "declared inside a block",
            ));
            return;
        }
        if !self.units.insert(name.name.clone()) {
            self.report(Diagnostic::new(
                format!("unit `{}` is already defined", name.name),
                name.span.clone(),
                "declared before or built in",
            ));
        }
    }

    fn return_stmt(&mut self, stmt: &Stmt, value: Option<&Expr>) {
        let found = match value {
            Some(expr) => self.expr(expr),
            None => Some(ValueType::Nothing),
        };
        let Some(current) = &self.current_fn else {
            self.report(Diagnostic::new(
                "`return` outside a function",
                stmt.span.clone(),
                "only allowed inside `fn`",
            ));
            return;
        };
        if let (Some(expected), Some(found)) = (&current.ret, found) {
            if *expected != found {
                let message = format!(
                    "`{}` must return {expected}, but this returns {found}",
                    current.name
                );
                self.report(Diagnostic::new(
                    message,
                    stmt.span.clone(),
                    format!("this gives {found}"),
                ));
            }
        }
    }

    fn block(&mut self, block: &Block) -> bool {
        self.scopes.push(HashMap::new());
        let mut always_returns = false;
        for stmt in &block.stmts {
            always_returns |= self.stmt(stmt);
        }
        self.scopes.pop();
        always_returns
    }

    fn define(&mut self, name: &str, ty: Checked) {
        let scope = self.scopes.last_mut().unwrap_or(&mut self.globals);
        scope.insert(name.to_owned(), ty);
    }

    /// `None` if the name is undefined; `Some(None)` if it is defined with an unknown type.
    fn lookup(&self, name: &str) -> Option<Checked> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.globals.get(name))
            .cloned()
    }

    fn condition(&mut self, cond: &Expr) {
        if let Some(found) = self.expr(cond) {
            if found != ValueType::Bool {
                self.report(Diagnostic::new(
                    format!("condition must be bool, found {found}"),
                    cond.span.clone(),
                    "not a bool",
                ));
            }
        }
    }

    fn expr(&mut self, expr: &Expr) -> Checked {
        match &expr.kind {
            ExprKind::Number { unit, .. } => {
                let dim = match unit {
                    Some(unit) => self.resolve_unit(unit)?,
                    None => Dimension::dimensionless(),
                };
                Some(ValueType::Quantity(dim))
            }
            ExprKind::Bool(_) => Some(ValueType::Bool),
            ExprKind::Str(_) => Some(ValueType::Str),
            ExprKind::Var(name) => {
                let found = self.lookup(name);
                if found.is_none() {
                    self.report(Diagnostic::new(
                        format!("undefined variable `{name}`"),
                        expr.span.clone(),
                        "not declared above, in this function or at the top level",
                    ));
                }
                found.flatten()
            }
            ExprKind::Unary { op, operand } => {
                let found = self.expr(operand)?;
                match (op, &found) {
                    (UnaryOp::Neg, ValueType::Quantity(_)) | (UnaryOp::Not, ValueType::Bool) => {
                        Some(found)
                    }
                    (op, _) => {
                        let wanted = match op {
                            UnaryOp::Neg => "a number",
                            UnaryOp::Not => "a bool",
                        };
                        self.report(Diagnostic::new(
                            format!("expected {wanted}, found {found}"),
                            operand.span.clone(),
                            format!("this is {found}"),
                        ));
                        None
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, &expr.span),
            ExprKind::Call { callee, args } => self.call(callee, args, &expr.span),
        }
    }

    fn binary(&mut self, op: BinaryOp, lhs: &Expr, rhs: &Expr, span: &Span) -> Checked {
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            // Both sides are checked, although `&&` and `||` may skip the right one.
            for operand in [lhs, rhs] {
                if let Some(found) = self.expr(operand) {
                    if found != ValueType::Bool {
                        self.report(Diagnostic::new(
                            format!("`{}` needs bool operands, found {found}", op.symbol()),
                            operand.span.clone(),
                            "not a bool",
                        ));
                    }
                }
            }
            return Some(ValueType::Bool);
        }

        let left = self.expr(lhs);
        let right = self.expr(rhs);
        // The comparisons give a bool whatever went wrong with their operands.
        let result_if_failed = op.is_comparison().then_some(ValueType::Bool);
        let (Some(left), Some(right)) = (left, right) else {
            return result_if_failed;
        };
        let mismatch = |what: &str| {
            Diagnostic::new(
                format!("cannot {what} {left} and {right}"),
                span.clone(),
                format!("left is {left}, right is {right}"),
            )
        };

        if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
            if left != right {
                self.report(
                    mismatch("compare")
                        .with_note("`==` and `!=` need both sides to have the same type and unit"),
                );
            }
            return Some(ValueType::Bool);
        }

        let (ValueType::Quantity(da), ValueType::Quantity(db)) = (&left, &right) else {
            let diagnostic = mismatch(&format!("apply `{}` to", op.symbol()));
            self.report(diagnostic);
            return result_if_failed;
        };
        let overflow = || {
            Diagnostic::new(
                "unit power out of range",
                span.clone(),
                "the result's unit exponent does not fit in 32 bits",
            )
        };

        let same_unit = |verb: &str| {
            (da != db).then(|| {
                mismatch(verb)
                    .with_note("both sides need the same unit; multiply or divide to convert")
            })
        };
        let (result, error) = match op {
            // After a mismatch the sum has no sensible unit, so it is left unknown.
            BinaryOp::Add | BinaryOp::Sub => {
                let verb = if op == BinaryOp::Add {
                    "add"
                } else {
                    "subtract"
                };
                let error = same_unit(verb);
                (error.is_none().then(|| left.clone()), error)
            }
            BinaryOp::Less | BinaryOp::LessEq | BinaryOp::Greater | BinaryOp::GreaterEq => {
                (Some(ValueType::Bool), same_unit("compare"))
            }
            BinaryOp::Mul => match da.mul(db) {
                Some(dim) => (Some(ValueType::Quantity(dim)), None),
                None => (None, Some(overflow())),
            },
            BinaryOp::Div => match da.div(db) {
                Some(dim) => (Some(ValueType::Quantity(dim)), None),
                None => (None, Some(overflow())),
            },
            BinaryOp::Pow => match power_result(da, db, rhs) {
                Ok(dim) => (Some(ValueType::Quantity(dim)), None),
                Err(diagnostic) => (None, Some(diagnostic)),
            },
            BinaryOp::Eq | BinaryOp::NotEq | BinaryOp::And | BinaryOp::Or => {
                unreachable!("handled before the numeric operators")
            }
        };
        if let Some(diagnostic) = error {
            self.report(diagnostic);
        }
        result
    }

    fn call(&mut self, callee: &Ident, args: &[Expr], span: &Span) -> Checked {
        let found: Vec<Checked> = args.iter().map(|arg| self.expr(arg)).collect();
        if callee.name == "print" {
            return Some(ValueType::Nothing);
        }
        let Some(signature) = self.functions.get(&callee.name).cloned() else {
            self.report(
                Diagnostic::new(
                    format!("undefined function `{}`", callee.name),
                    callee.span.clone(),
                    "no `fn` with this name above this point",
                )
                .with_note("declare functions at the top level, above the first call"),
            );
            return None;
        };
        if found.len() != signature.params.len() {
            self.report(Diagnostic::new(
                format!(
                    "`{}` takes {} argument(s) but was given {}",
                    callee.name,
                    signature.params.len(),
                    found.len()
                ),
                span.clone(),
                "wrong number of arguments",
            ));
            return signature.ret;
        }
        for (((param, expected), found), arg) in signature.params.iter().zip(found).zip(args) {
            if let (Some(expected), Some(found)) = (expected, found) {
                if *expected != found {
                    self.report(Diagnostic::new(
                        format!(
                            "argument `{param}` of `{}` must be {expected}, found {found}",
                            callee.name
                        ),
                        arg.span.clone(),
                        format!("this is {found}"),
                    ));
                }
            }
        }
        signature.ret
    }

    fn resolve_type(&mut self, ty: &Type) -> Checked {
        match ty {
            Type::Quantity(unit) => self.resolve_unit(unit).map(ValueType::Quantity),
            Type::Bool(_) => Some(ValueType::Bool),
            Type::Str(_) => Some(ValueType::Str),
        }
    }

    fn resolve_unit(&mut self, unit: &UnitExpr) -> Option<Dimension> {
        units::resolve(unit, &self.units)
            .map_err(|diagnostic| self.report(diagnostic))
            .ok()
    }
}

/// The dimension of `base ^ power`. With a unit on the base, the power must be a
/// whole-number literal: the checker cannot know the unit of `x ^ n` for a variable `n`.
fn power_result(
    base: &Dimension,
    power_dim: &Dimension,
    power: &Expr,
) -> Result<Dimension, Diagnostic> {
    if !power_dim.is_dimensionless() {
        return Err(Diagnostic::new(
            format!("a power must be dimensionless, found [{power_dim}]"),
            power.span.clone(),
            "has a unit",
        ));
    }
    if base.is_dimensionless() {
        return Ok(Dimension::dimensionless());
    }
    let Some(literal) = literal_number(power) else {
        return Err(Diagnostic::new(
            format!("the power of [{base}] must be a number written in the source"),
            power.span.clone(),
            "computed at run time",
        )
        .with_note("the result's unit depends on the power, so the checker needs its value"));
    };
    let whole = units::whole_power(literal).ok_or_else(|| {
        Diagnostic::new(
            format!("cannot raise [{base}] to the power {literal}"),
            power.span.clone(),
            "not a whole number",
        )
        .with_note("a quantity with a unit can only be raised to a whole-number power")
    })?;
    base.pow(whole).ok_or_else(|| {
        Diagnostic::new(
            "unit power out of range",
            power.span.clone(),
            "the result's unit exponent does not fit in 32 bits",
        )
    })
}

/// The value of a plain number such as `2` or `-1`, if `expr` is one.
fn literal_number(expr: &Expr) -> Option<f64> {
    match &expr.kind {
        ExprKind::Number { value, .. } => Some(*value),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => literal_number(operand).map(|value| -value),
        _ => None,
    }
}

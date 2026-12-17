//! Run-time values and the operators on them, shared by the tree-walking interpreter
//! and the bytecode VM. Keeping one copy of each rule means the two can only differ in
//! how they walk the program, never in what `+` or `^` does to a unit.

use std::fmt;
use std::rc::Rc;

use crate::ast::{BinaryOp, UnaryOp};
use crate::diagnostics::Diagnostic;
use crate::lexer::Span;
use crate::units::{self, Dimension};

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

/// `-x` or `!x`. A wrong operand type is reported at the operand.
pub(crate) fn unary(op: UnaryOp, value: Value, operand_span: &Span) -> Result<Value, Diagnostic> {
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
                operand_span.clone(),
                format!("this is {}", value.value_type()),
            ))
        }
    }
}

/// The value of an `if` or `while` condition.
pub(crate) fn condition(value: &Value, span: &Span) -> Result<bool, Diagnostic> {
    match value {
        Value::Bool(b) => Ok(*b),
        other => Err(Diagnostic::new(
            format!("condition must be bool, found {}", other.value_type()),
            span.clone(),
            "not a bool",
        )),
    }
}

/// One side of `&&` or `||`.
pub(crate) fn bool_operand(op: BinaryOp, value: &Value, span: &Span) -> Result<bool, Diagnostic> {
    match value {
        Value::Bool(b) => Ok(*b),
        other => Err(Diagnostic::new(
            format!(
                "`{}` needs bool operands, found {}",
                op.symbol(),
                other.value_type()
            ),
            span.clone(),
            "not a bool",
        )),
    }
}

/// Every binary operator except `&&` and `||`, which skip their right side and so
/// cannot take both values up front. `span` covers the whole expression; division by
/// zero and bad powers are reported at the right operand, `rhs_span`.
///
/// # Panics
///
/// If `op` is `&&` or `||`.
pub(crate) fn binary(
    op: BinaryOp,
    left: &Value,
    right: &Value,
    span: &Span,
    rhs_span: &Span,
) -> Result<Value, Diagnostic> {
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
                    rhs_span.clone(),
                    "this is zero",
                ));
            }
            Ok(quantity(a / b, da.div(db).ok_or_else(overflow)?))
        }
        BinaryOp::Pow => {
            if !db.is_dimensionless() {
                return Err(Diagnostic::new(
                    format!("a power must be dimensionless, found [{db}]"),
                    rhs_span.clone(),
                    "has a unit",
                ));
            }
            if da.is_dimensionless() {
                return Ok(quantity(a.powf(b), Dimension::dimensionless()));
            }
            let power = units::whole_power(b).ok_or_else(|| {
                Diagnostic::new(
                    format!("cannot raise [{da}] to the power {b}"),
                    rhs_span.clone(),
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
            unreachable!("`&&` and `||` are evaluated by the caller")
        }
    }
}

//! Syntax tree produced by the parser. Every node keeps the byte span it came from,
//! so later stages (the unit checker, the VM) can point diagnostics at source text.
//!
//! `Display` prints nodes as s-expressions. The parser tests compare against that
//! form because it shows grouping directly: `(+ 1 (* 2 3))` cannot be misread.

use std::fmt;

use crate::lexer::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Let {
        name: Ident,
        ty: Option<Type>,
        value: Expr,
    },
    Assign {
        name: Ident,
        value: Expr,
    },
    Fn(FnDecl),
    /// `unit apple;` declares a new base unit with no relation to the others.
    Unit(Ident),
    If {
        cond: Expr,
        then_block: Block,
        else_branch: Option<ElseBranch>,
    },
    While {
        cond: Expr,
        body: Block,
    },
    Return(Option<Expr>),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElseBranch {
    Block(Block),
    /// `else if` is kept as a nested statement rather than flattened, so the
    /// interpreter needs no special case for it.
    If(Box<Stmt>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Quantity(UnitExpr),
    Bool(Span),
    Str(Span),
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitExpr {
    pub kind: UnitExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnitExprKind {
    /// `[]` or the `1` in `[1/s]`.
    Dimensionless,
    Base(String),
    Mul(Box<UnitExpr>, Box<UnitExpr>),
    Div(Box<UnitExpr>, Box<UnitExpr>),
    Pow(Box<UnitExpr>, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Number {
        value: f64,
        unit: Option<UnitExpr>,
    },
    Bool(bool),
    Str(String),
    Var(String),
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        callee: Ident,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Eq,
    NotEq,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    And,
    Or,
}

impl BinaryOp {
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Pow => "^",
            BinaryOp::Eq => "==",
            BinaryOp::NotEq => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEq => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEq => ">=",
            BinaryOp::And => "&&",
            BinaryOp::Or => "||",
        }
    }

    #[must_use]
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Less
                | BinaryOp::LessEq
                | BinaryOp::Greater
                | BinaryOp::GreaterEq
        )
    }
}

impl fmt::Display for UnitExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            UnitExprKind::Dimensionless => write!(f, "1"),
            UnitExprKind::Base(name) => write!(f, "{name}"),
            UnitExprKind::Mul(lhs, rhs) => write!(f, "(* {lhs} {rhs})"),
            UnitExprKind::Div(lhs, rhs) => write!(f, "(/ {lhs} {rhs})"),
            UnitExprKind::Pow(base, power) => write!(f, "(^ {base} {power})"),
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Quantity(unit) => write!(f, "[{unit}]"),
            Type::Bool(_) => write!(f, "bool"),
            Type::Str(_) => write!(f, "str"),
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Number { value, unit: None } => write!(f, "{value}"),
            ExprKind::Number {
                value,
                unit: Some(unit),
            } => write!(f, "{value}[{unit}]"),
            ExprKind::Bool(value) => write!(f, "{value}"),
            ExprKind::Str(text) => write!(f, "{text:?}"),
            ExprKind::Var(name) => write!(f, "{name}"),
            ExprKind::Unary { op, operand } => {
                let symbol = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                };
                write!(f, "({symbol} {operand})")
            }
            ExprKind::Binary { op, lhs, rhs } => write!(f, "({} {lhs} {rhs})", op.symbol()),
            ExprKind::Call { callee, args } => {
                write!(f, "(call {}", callee.name)?;
                for arg in args {
                    write!(f, " {arg}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// Writes statements one per line, indenting block contents by two spaces.
struct Indented<'a, T>(&'a T, usize);

impl fmt::Display for Indented<'_, Block> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Indented(block, depth) = *self;
        write!(f, "(block")?;
        for stmt in &block.stmts {
            write!(
                f,
                "\n{:width$}{}",
                "",
                Indented(stmt, depth + 1),
                width = (depth + 1) * 2
            )?;
        }
        write!(f, ")")
    }
}

impl fmt::Display for Indented<'_, Stmt> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Indented(stmt, depth) = *self;
        match &stmt.kind {
            StmtKind::Let {
                name,
                ty: None,
                value,
            } => write!(f, "(let {} {value})", name.name),
            StmtKind::Let {
                name,
                ty: Some(ty),
                value,
            } => write!(f, "(let {}: {ty} {value})", name.name),
            StmtKind::Assign { name, value } => write!(f, "(set {} {value})", name.name),
            StmtKind::Fn(decl) => {
                write!(f, "(fn {} (", decl.name.name)?;
                for (i, param) in decl.params.iter().enumerate() {
                    let sep = if i == 0 { "" } else { " " };
                    write!(f, "{sep}{}: {}", param.name.name, param.ty)?;
                }
                write!(f, ")")?;
                if let Some(ret) = &decl.ret {
                    write!(f, " -> {ret}")?;
                }
                write!(f, " {})", Indented(&decl.body, depth))
            }
            StmtKind::Unit(name) => write!(f, "(unit {})", name.name),
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                write!(f, "(if {cond} {}", Indented(then_block, depth))?;
                match else_branch {
                    None => {}
                    Some(ElseBranch::Block(block)) => write!(f, " {}", Indented(block, depth))?,
                    Some(ElseBranch::If(nested)) => write!(f, " {}", Indented(&**nested, depth))?,
                }
                write!(f, ")")
            }
            StmtKind::While { cond, body } => {
                write!(f, "(while {cond} {})", Indented(body, depth))
            }
            StmtKind::Return(None) => write!(f, "(return)"),
            StmtKind::Return(Some(value)) => write!(f, "(return {value})"),
            StmtKind::Expr(expr) => write!(f, "{expr}"),
        }
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, stmt) in self.stmts.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{}", Indented(stmt, 0))?;
        }
        Ok(())
    }
}

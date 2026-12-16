//! Hand-written recursive descent for statements, Pratt parsing for expressions.
//!
//! Operator precedence lives in one table, [`infix_binding_power`], rather than being
//! spread across one function per level. After a statement fails to parse, the parser
//! skips to the next `;`, `}` or statement keyword and carries on, so one typo does not
//! hide the errors after it.

use crate::ast::{
    BinaryOp, Block, ElseBranch, Expr, ExprKind, FnDecl, Ident, Param, Program, Stmt, StmtKind,
    Type, UnaryOp, UnitExpr, UnitExprKind,
};
use crate::diagnostics::Diagnostic;
use crate::lexer::{Span, Token, lex};

type PResult<T> = Result<T, Diagnostic>;

/// Prefix `-` and `!` bind tighter than `*` but looser than `^`, so `-x^2` is `-(x^2)`.
const PREFIX_BINDING_POWER: u8 = 11;

/// Lexes and parses a whole program.
///
/// # Errors
///
/// Returns every lexer error if lexing fails; otherwise every parse error found.
pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let tokens = lex(source)
        .map_err(|errors| errors.into_iter().map(Diagnostic::from).collect::<Vec<_>>())?;
    let mut parser = Parser {
        source,
        tokens,
        pos: 0,
        prev_end: 0,
        block_depth: 0,
        errors: Vec::new(),
    };
    let stmts = parser.statements();
    if parser.errors.is_empty() {
        Ok(Program { stmts })
    } else {
        Err(parser.errors)
    }
}

/// Left and right binding powers. A higher left power binds tighter; a right power
/// below the left makes the operator right-associative (only `^`).
fn infix_binding_power(op: BinaryOp) -> (u8, u8) {
    match op {
        BinaryOp::Or => (1, 2),
        BinaryOp::And => (3, 4),
        BinaryOp::Eq
        | BinaryOp::NotEq
        | BinaryOp::Less
        | BinaryOp::LessEq
        | BinaryOp::Greater
        | BinaryOp::GreaterEq => (5, 6),
        BinaryOp::Add | BinaryOp::Sub => (7, 8),
        BinaryOp::Mul | BinaryOp::Div => (9, 10),
        BinaryOp::Pow => (14, 13),
    }
}

fn infix_op(token: &Token<'_>) -> Option<BinaryOp> {
    Some(match token {
        Token::OrOr => BinaryOp::Or,
        Token::AndAnd => BinaryOp::And,
        Token::EqEq => BinaryOp::Eq,
        Token::NotEq => BinaryOp::NotEq,
        Token::Less => BinaryOp::Less,
        Token::LessEq => BinaryOp::LessEq,
        Token::Greater => BinaryOp::Greater,
        Token::GreaterEq => BinaryOp::GreaterEq,
        Token::Plus => BinaryOp::Add,
        Token::Minus => BinaryOp::Sub,
        Token::Star => BinaryOp::Mul,
        Token::Slash => BinaryOp::Div,
        Token::Caret => BinaryOp::Pow,
        _ => return None,
    })
}

fn starts_statement(token: &Token<'_>) -> bool {
    matches!(
        token,
        Token::Let | Token::Fn | Token::Unit | Token::If | Token::While | Token::Return
    )
}

struct Parser<'src> {
    source: &'src str,
    tokens: Vec<(Token<'src>, Span)>,
    pos: usize,
    prev_end: usize,
    block_depth: usize,
    errors: Vec<Diagnostic>,
}

impl<'src> Parser<'src> {
    fn peek(&self) -> Option<&Token<'src>> {
        self.tokens.get(self.pos).map(|(token, _)| token)
    }

    fn peek_span(&self) -> Span {
        match self.tokens.get(self.pos) {
            Some((_, span)) => span.clone(),
            None => self.source.len()..self.source.len(),
        }
    }

    fn at(&self, token: &Token<'_>) -> bool {
        self.peek() == Some(token)
    }

    fn bump(&mut self) -> Option<(Token<'src>, Span)> {
        let entry = self.tokens.get(self.pos).cloned();
        if let Some((_, span)) = &entry {
            self.prev_end = span.end;
            self.pos += 1;
        }
        entry
    }

    /// Consumes `token` if it is next.
    fn eat(&mut self, token: &Token<'_>) -> bool {
        if self.at(token) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn found(&self) -> String {
        if self.pos >= self.tokens.len() {
            "end of input".to_owned()
        } else {
            format!("`{}`", &self.source[self.peek_span()])
        }
    }

    fn error_here(&self, expected: &str) -> Diagnostic {
        Diagnostic::new(
            format!("expected {expected}, found {}", self.found()),
            self.peek_span(),
            format!("expected {expected}"),
        )
    }

    fn expect(&mut self, token: &Token<'_>, expected: &str) -> PResult<Span> {
        if self.at(token) {
            Ok(self.bump().expect("token was just peeked").1)
        } else if *token == Token::Semicolon {
            // A missing `;` is usually at the end of the previous line, so point there
            // rather than at the next statement.
            Err(Diagnostic {
                span: self.prev_end..self.prev_end,
                label: "add `;` here".to_owned(),
                ..self.error_here(expected)
            })
        } else {
            Err(self.error_here(expected))
        }
    }

    fn ident(&mut self, expected: &str) -> PResult<Ident> {
        if let Some(Token::Ident(name)) = self.peek() {
            let name = (*name).to_owned();
            let span = self.bump().expect("token was just peeked").1;
            Ok(Ident { name, span })
        } else {
            Err(self.error_here(expected))
        }
    }

    /// Parses statements until end of input, or until `}` inside a block.
    fn statements(&mut self) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        while let Some(token) = self.peek() {
            if *token == Token::RBrace && self.block_depth > 0 {
                break;
            }
            match self.statement() {
                Ok(stmt) => stmts.push(stmt),
                Err(error) => {
                    self.errors.push(error);
                    self.synchronise();
                }
            }
        }
        stmts
    }

    /// Skips to a point where a new statement can start. A `{ ... }` met on the way is
    /// skipped whole, so a bad function header does not turn its body into stray
    /// statements. Always consumes at least one token unless it stops at a `}` that
    /// closes the current block, so the caller's loop cannot spin.
    fn synchronise(&mut self) {
        let start = self.pos;
        let mut skipped_depth = 0usize;
        while let Some(token) = self.peek() {
            match token {
                Token::LBrace => skipped_depth += 1,
                Token::RBrace if skipped_depth > 0 => {
                    skipped_depth -= 1;
                    if skipped_depth == 0 {
                        self.bump();
                        return;
                    }
                }
                _ if skipped_depth > 0 => {}
                Token::Semicolon => {
                    self.bump();
                    return;
                }
                Token::RBrace if self.block_depth > 0 => return,
                token if starts_statement(token) && self.pos > start => return,
                _ => {}
            }
            self.bump();
        }
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let start = self.peek_span().start;
        let kind = match self.peek() {
            Some(Token::Let) => self.let_statement()?,
            Some(Token::Fn) => StmtKind::Fn(self.fn_decl()?),
            Some(Token::Unit) => {
                self.bump();
                let name = self.ident("a unit name")?;
                self.expect(&Token::Semicolon, "`;` after the unit name")?;
                StmtKind::Unit(name)
            }
            Some(Token::If) => self.if_statement()?,
            Some(Token::While) => {
                self.bump();
                let cond = self.expression(0)?;
                let body = self.block()?;
                StmtKind::While { cond, body }
            }
            Some(Token::Return) => {
                self.bump();
                let value = if self.at(&Token::Semicolon) {
                    None
                } else {
                    Some(self.expression(0)?)
                };
                self.expect(&Token::Semicolon, "`;` after the return value")?;
                StmtKind::Return(value)
            }
            _ => self.expression_statement()?,
        };
        Ok(Stmt {
            kind,
            span: start..self.prev_end,
        })
    }

    fn let_statement(&mut self) -> PResult<StmtKind> {
        self.bump();
        let name = self.ident("a variable name after `let`")?;
        let ty = if self.eat(&Token::Colon) {
            Some(self.type_annotation()?)
        } else {
            None
        };
        self.expect(&Token::Assign, "`=` in the `let`")?;
        let value = self.expression(0)?;
        self.expect(&Token::Semicolon, "`;` after the `let`")?;
        Ok(StmtKind::Let { name, ty, value })
    }

    fn expression_statement(&mut self) -> PResult<StmtKind> {
        let expr = self.expression(0)?;
        if !self.at(&Token::Assign) {
            self.expect(&Token::Semicolon, "`;` after the expression")?;
            return Ok(StmtKind::Expr(expr));
        }
        let ExprKind::Var(name) = expr.kind else {
            return Err(Diagnostic::new(
                "only a variable can be assigned to",
                expr.span,
                "not a variable",
            ));
        };
        self.bump();
        let value = self.expression(0)?;
        self.expect(&Token::Semicolon, "`;` after the assignment")?;
        Ok(StmtKind::Assign {
            name: Ident {
                name,
                span: expr.span,
            },
            value,
        })
    }

    fn if_statement(&mut self) -> PResult<StmtKind> {
        self.bump();
        let cond = self.expression(0)?;
        let then_block = self.block()?;
        let else_branch = if self.eat(&Token::Else) {
            if self.at(&Token::If) {
                let start = self.peek_span().start;
                let kind = self.if_statement()?;
                Some(ElseBranch::If(Box::new(Stmt {
                    kind,
                    span: start..self.prev_end,
                })))
            } else {
                Some(ElseBranch::Block(self.block()?))
            }
        } else {
            None
        };
        Ok(StmtKind::If {
            cond,
            then_block,
            else_branch,
        })
    }

    fn fn_decl(&mut self) -> PResult<FnDecl> {
        self.bump();
        let name = self.ident("a function name after `fn`")?;
        self.expect(&Token::LParen, "`(` before the parameters")?;
        let mut params = Vec::new();
        while !self.at(&Token::RParen) {
            let param_name = self.ident("a parameter name")?;
            self.expect(&Token::Colon, "`:` and a type after the parameter name")?;
            let ty = self.type_annotation()?;
            params.push(Param {
                name: param_name,
                ty,
            });
            if !self.eat(&Token::Comma) {
                break;
            }
        }
        self.expect(&Token::RParen, "`,` or `)` in the parameter list")?;
        let ret = if self.eat(&Token::Arrow) {
            Some(self.type_annotation()?)
        } else {
            None
        };
        let body = self.block()?;
        Ok(FnDecl {
            name,
            params,
            ret,
            body,
        })
    }

    fn block(&mut self) -> PResult<Block> {
        let open = self.expect(&Token::LBrace, "`{`")?;
        self.block_depth += 1;
        let stmts = self.statements();
        self.block_depth -= 1;
        let close = self.expect(&Token::RBrace, "`}` to close the block")?;
        Ok(Block {
            stmts,
            span: open.start..close.end,
        })
    }

    fn type_annotation(&mut self) -> PResult<Type> {
        match self.peek() {
            Some(Token::LBracket) => Ok(Type::Quantity(self.unit_annotation()?)),
            Some(Token::Ident("bool")) => Ok(Type::Bool(self.bump().expect("peeked").1)),
            Some(Token::Ident("str")) => Ok(Type::Str(self.bump().expect("peeked").1)),
            _ => Err(self
                .error_here("a type")
                .with_note("a type is a unit in brackets such as `[m/s]`, `[]`, `bool` or `str`")),
        }
    }

    /// Pratt loop: parse a prefix term, then keep folding in infix operators whose left
    /// binding power is at least `min_power`.
    fn expression(&mut self, min_power: u8) -> PResult<Expr> {
        let mut lhs = self.prefix()?;
        let mut previous_comparison: Option<Span> = None;
        while let Some(op) = self.peek().and_then(infix_op) {
            let (left_power, right_power) = infix_binding_power(op);
            if left_power < min_power {
                break;
            }
            let op_span = self.peek_span();
            if op.is_comparison() {
                if let Some(first) = previous_comparison {
                    return Err(Diagnostic::new(
                        "comparisons cannot be chained",
                        first.start..op_span.end,
                        "two comparisons in a row",
                    )
                    .with_note("write `a < b && b < c` instead of `a < b < c`"));
                }
                previous_comparison = Some(op_span);
            }
            self.bump();
            let rhs = self.expression(right_power)?;
            let span = lhs.span.start..rhs.span.end;
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }
        Ok(lhs)
    }

    fn prefix(&mut self) -> PResult<Expr> {
        let start = self.peek_span().start;
        let kind = match self.peek() {
            Some(Token::Number(value)) => {
                let value = *value;
                self.bump();
                let unit = if self.at(&Token::LBracket) {
                    Some(self.unit_annotation()?)
                } else {
                    None
                };
                ExprKind::Number { value, unit }
            }
            Some(Token::True) => {
                self.bump();
                ExprKind::Bool(true)
            }
            Some(Token::False) => {
                self.bump();
                ExprKind::Bool(false)
            }
            Some(Token::Str(text)) => {
                let text = text.clone();
                self.bump();
                ExprKind::Str(text)
            }
            Some(Token::Ident(_)) => {
                let name = self.ident("a name")?;
                if self.at(&Token::LParen) {
                    let args = self.call_arguments()?;
                    ExprKind::Call { callee: name, args }
                } else {
                    ExprKind::Var(name.name)
                }
            }
            Some(Token::LParen) => {
                self.bump();
                let inner = self.expression(0)?;
                self.expect(&Token::RParen, "`)`")?;
                // Keep the parentheses in the span so errors underline what was written.
                inner.kind
            }
            Some(Token::Minus | Token::Bang) => {
                let op = if self.at(&Token::Minus) {
                    UnaryOp::Neg
                } else {
                    UnaryOp::Not
                };
                self.bump();
                let operand = self.expression(PREFIX_BINDING_POWER)?;
                ExprKind::Unary {
                    op,
                    operand: Box::new(operand),
                }
            }
            _ => return Err(self.error_here("an expression")),
        };
        Ok(Expr {
            kind,
            span: start..self.prev_end,
        })
    }

    fn call_arguments(&mut self) -> PResult<Vec<Expr>> {
        self.bump();
        let mut args = Vec::new();
        while !self.at(&Token::RParen) {
            args.push(self.expression(0)?);
            if !self.eat(&Token::Comma) {
                break;
            }
        }
        self.expect(&Token::RParen, "`,` or `)` in the argument list")?;
        Ok(args)
    }

    /// `[m/s^2]`, `[kg*m/s^2]`, `[1/s]` or `[]` for dimensionless.
    fn unit_annotation(&mut self) -> PResult<UnitExpr> {
        let open = self.expect(&Token::LBracket, "`[`")?;
        if self.at(&Token::RBracket) {
            let close = self.bump().expect("peeked").1;
            return Ok(UnitExpr {
                kind: UnitExprKind::Dimensionless,
                span: open.start..close.end,
            });
        }
        let unit = self.unit_product()?;
        self.expect(&Token::RBracket, "`*`, `/`, `^` or `]` in the unit")?;
        Ok(unit)
    }

    /// `*` and `/` share one level and associate left, so `kg*m/s^2` is `(kg*m)/s^2`.
    fn unit_product(&mut self) -> PResult<UnitExpr> {
        let mut lhs = self.unit_power()?;
        loop {
            let divide = match self.peek() {
                Some(Token::Star) => false,
                Some(Token::Slash) => true,
                _ => return Ok(lhs),
            };
            self.bump();
            let rhs = self.unit_power()?;
            let span = lhs.span.start..rhs.span.end;
            let (lhs_box, rhs_box) = (Box::new(lhs), Box::new(rhs));
            lhs = UnitExpr {
                kind: if divide {
                    UnitExprKind::Div(lhs_box, rhs_box)
                } else {
                    UnitExprKind::Mul(lhs_box, rhs_box)
                },
                span,
            };
        }
    }

    fn unit_power(&mut self) -> PResult<UnitExpr> {
        let base = self.unit_atom()?;
        if !self.eat(&Token::Caret) {
            return Ok(base);
        }
        let negative = self.eat(&Token::Minus);
        let exponent_span = self.peek_span();
        let exponent = match self.peek() {
            Some(Token::Number(value)) if value.fract() == 0.0 && *value <= f64::from(i8::MAX) => {
                // The guard bounds the value, so the cast cannot truncate.
                #[allow(clippy::cast_possible_truncation)]
                let magnitude = *value as i32;
                magnitude
            }
            Some(Token::Number(_)) => {
                return Err(Diagnostic::new(
                    "unit powers must be small whole numbers",
                    exponent_span,
                    "not a whole number up to 127",
                ));
            }
            _ => return Err(self.error_here("a whole-number power")),
        };
        self.bump();
        Ok(UnitExpr {
            span: base.span.start..self.prev_end,
            kind: UnitExprKind::Pow(Box::new(base), if negative { -exponent } else { exponent }),
        })
    }

    fn unit_atom(&mut self) -> PResult<UnitExpr> {
        let span = self.peek_span();
        match self.peek() {
            Some(Token::Ident(name)) => {
                let name = (*name).to_owned();
                self.bump();
                Ok(UnitExpr {
                    kind: UnitExprKind::Base(name),
                    span,
                })
            }
            // `1` lexes to exactly 1.0, so an exact comparison is the right test.
            #[allow(clippy::float_cmp)]
            Some(Token::Number(value)) if *value == 1.0 => {
                self.bump();
                Ok(UnitExpr {
                    kind: UnitExprKind::Dimensionless,
                    span,
                })
            }
            Some(Token::LParen) => {
                self.bump();
                let inner = self.unit_product()?;
                self.expect(&Token::RParen, "`)` in the unit")?;
                Ok(UnitExpr {
                    kind: inner.kind,
                    span: span.start..self.prev_end,
                })
            }
            _ => Err(self
                .error_here("a unit name")
                .with_note("units are names such as `m` or `kg`; the only number allowed is `1`, as in `[1/s]`")),
        }
    }
}

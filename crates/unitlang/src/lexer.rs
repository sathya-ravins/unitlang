//! Turns source text into tokens with byte spans.
//!
//! Units are written in brackets after a number, as in `9.81[m/s^2]`, so the lexer
//! never has to guess whether `m` is a variable or a unit: inside the brackets the
//! parser reads the same `Ident`, `*`, `/` and `^` tokens as a unit expression.

use std::ops::Range;

use logos::Logos;

pub type Span = Range<usize>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LexErrorKind {
    #[default]
    UnexpectedCharacter,
    UnterminatedString,
    UnknownEscape,
    NumberTooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub kind: LexErrorKind,
    pub span: Span,
}

#[derive(Logos, Debug, Clone, PartialEq)]
#[logos(error = LexErrorKind)]
#[logos(skip r"[ \t\r\n\f]+")]
// A comment runs to the end of its line, so the greedy match is the intent.
#[logos(skip(r"//[^\n]*", allow_greedy = true))]
pub enum Token<'src> {
    #[token("let")]
    Let,
    #[token("fn")]
    Fn,
    #[token("unit")]
    Unit,
    #[token("if")]
    If,
    #[token("else")]
    Else,
    #[token("while")]
    While,
    #[token("return")]
    Return,
    #[token("true")]
    True,
    #[token("false")]
    False,

    #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
    Ident(&'src str),
    // A single numeric type: every quantity is an f64, and the unit carries the
    // distinction that integer/float types would carry elsewhere.
    #[regex(r"[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9]+)?", parse_number)]
    Number(f64),
    #[regex(r#""([^"\\\n]|\\.)*""#, parse_string)]
    // Longest match wins, so this only fires when no closing quote follows on the line.
    #[regex(r#""([^"\\\n]|\\.)*"#, unterminated_string)]
    Str(String),

    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("^")]
    Caret,
    #[token("=")]
    Assign,
    #[token("==")]
    EqEq,
    #[token("!=")]
    NotEq,
    #[token("<")]
    Less,
    #[token("<=")]
    LessEq,
    #[token(">")]
    Greater,
    #[token(">=")]
    GreaterEq,
    #[token("&&")]
    AndAnd,
    #[token("||")]
    OrOr,
    #[token("!")]
    Bang,
    #[token("->")]
    Arrow,
    #[token(",")]
    Comma,
    #[token(";")]
    Semicolon,
    #[token(":")]
    Colon,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
}

fn parse_number<'src>(lex: &logos::Lexer<'src, Token<'src>>) -> Result<f64, LexErrorKind> {
    let digits: String = lex.slice().chars().filter(|&c| c != '_').collect();
    // The regex admits only valid float syntax, so parsing fails only by overflowing.
    let value: f64 = digits.parse().map_err(|_| LexErrorKind::NumberTooLarge)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(LexErrorKind::NumberTooLarge)
    }
}

fn unterminated_string<'src>(_: &logos::Lexer<'src, Token<'src>>) -> Result<String, LexErrorKind> {
    Err(LexErrorKind::UnterminatedString)
}

fn parse_string<'src>(lex: &logos::Lexer<'src, Token<'src>>) -> Result<String, LexErrorKind> {
    let body = &lex.slice()[1..lex.slice().len() - 1];
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('\\') => '\\',
            Some('"') => '"',
            _ => return Err(LexErrorKind::UnknownEscape),
        });
    }
    Ok(out)
}

/// Lexes the whole input, collecting every error rather than stopping at the first,
/// so the playground can underline all of them at once.
///
/// # Errors
///
/// Returns every [`LexError`] found if any part of the input is not a valid token.
pub fn lex(source: &str) -> Result<Vec<(Token<'_>, Span)>, Vec<LexError>> {
    let mut tokens = Vec::new();
    let mut errors = Vec::new();
    for (result, span) in Token::lexer(source).spanned() {
        match result {
            Ok(token) => tokens.push((token, span)),
            Err(kind) => errors.push(LexError { kind, span }),
        }
    }
    if errors.is_empty() {
        Ok(tokens)
    } else {
        Err(errors)
    }
}

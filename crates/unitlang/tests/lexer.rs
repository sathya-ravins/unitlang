use unitlang::lexer::{LexError, LexErrorKind, Token, lex};

fn kinds(source: &str) -> Vec<Token<'_>> {
    lex(source)
        .expect("source should lex")
        .into_iter()
        .map(|(token, _)| token)
        .collect()
}

fn errors(source: &str) -> Vec<LexError> {
    lex(source).expect_err("source should fail to lex")
}

#[test]
fn quantity_with_compound_unit() {
    assert_eq!(
        kinds("9.81[m/s^2]"),
        [
            Token::Number(9.81),
            Token::LBracket,
            Token::Ident("m"),
            Token::Slash,
            Token::Ident("s"),
            Token::Caret,
            Token::Number(2.0),
            Token::RBracket,
        ]
    );
}

#[test]
fn number_forms() {
    assert_eq!(
        kinds("0 1_000 2.5 6.02e23 1E-3"),
        [
            Token::Number(0.0),
            Token::Number(1000.0),
            Token::Number(2.5),
            Token::Number(6.02e23),
            Token::Number(1e-3),
        ]
    );
}

#[test]
fn leading_dot_is_not_part_of_a_number() {
    assert_eq!(
        errors(".5"),
        [LexError {
            kind: LexErrorKind::UnexpectedCharacter,
            span: 0..1
        }]
    );
}

#[test]
fn keywords_win_over_identifiers_only_on_exact_match() {
    assert_eq!(
        kinds("let letter fn fnord unit units"),
        [
            Token::Let,
            Token::Ident("letter"),
            Token::Fn,
            Token::Ident("fnord"),
            Token::Unit,
            Token::Ident("units"),
        ]
    );
}

#[test]
fn two_character_operators_take_precedence() {
    assert_eq!(
        kinds("<= < == = != ! -> - >= >"),
        [
            Token::LessEq,
            Token::Less,
            Token::EqEq,
            Token::Assign,
            Token::NotEq,
            Token::Bang,
            Token::Arrow,
            Token::Minus,
            Token::GreaterEq,
            Token::Greater,
        ]
    );
}

#[test]
fn comments_and_whitespace_are_skipped() {
    assert_eq!(
        kinds("let // the distance\n\td = 3[m]; // done"),
        [
            Token::Let,
            Token::Ident("d"),
            Token::Assign,
            Token::Number(3.0),
            Token::LBracket,
            Token::Ident("m"),
            Token::RBracket,
            Token::Semicolon,
        ]
    );
}

#[test]
fn string_escapes_are_decoded() {
    assert_eq!(
        kinds(r#""say \"hi\"\n\ttab \\""#),
        [Token::Str("say \"hi\"\n\ttab \\".to_owned())]
    );
}

#[test]
fn unterminated_string_reports_its_span() {
    assert_eq!(
        errors("print(\"oops);\nlet"),
        [LexError {
            kind: LexErrorKind::UnterminatedString,
            span: 6..13
        }]
    );
}

#[test]
fn unknown_escape_is_an_error() {
    assert_eq!(errors(r#""\q""#)[0].kind, LexErrorKind::UnknownEscape);
}

#[test]
fn overflowing_number_is_an_error() {
    assert_eq!(errors("1e999")[0].kind, LexErrorKind::NumberTooLarge);
}

#[test]
fn every_bad_character_is_reported() {
    let spans: Vec<_> = errors("a $ b @ c").into_iter().map(|e| e.span).collect();
    assert_eq!(spans, [2..3, 6..7]);
}

#[test]
fn spans_are_byte_offsets() {
    let tokens = lex("é = 1").err();
    // 'é' is two bytes and not an identifier character, so the error covers both bytes.
    assert_eq!(tokens.unwrap()[0].span, 0..2);
}

#[test]
fn sample_program_token_stream() {
    let source = include_str!("../../../examples/projectile.ul");
    let rendered: Vec<String> = lex(source)
        .expect("example should lex")
        .into_iter()
        .map(|(token, span)| format!("{:>3}..{:<3} {token:?}", span.start, span.end))
        .collect();
    insta::assert_snapshot!(rendered.join("\n"));
}

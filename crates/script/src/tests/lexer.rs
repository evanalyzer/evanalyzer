//! # Tests: lexer
//!
//! Tests of the lexer: tokens, indentation, numbers, strings, f-strings.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::lexer::*;

fn toks(src: &str) -> Vec<Tok> {
    tokenize(src).unwrap().into_iter().map(|t| t.tok).collect()
}

fn error(src: &str) -> String {
    tokenize(src).unwrap_err().to_string()
}

#[test]
fn indentation_becomes_indent_and_dedent() {
    let t = toks("if x:\n    y\n\n    # comment\nz\n");
    assert_eq!(
        t,
        [
            Tok::Kw("if"),
            Tok::Name("x".into()),
            Tok::Op(":"),
            Tok::Newline,
            Tok::Indent,
            Tok::Name("y".into()),
            Tok::Newline,
            Tok::Dedent,
            Tok::Name("z".into()),
            Tok::Newline,
            Tok::Eof,
        ]
    );
}

#[test]
fn brackets_and_backslashes_join_lines() {
    let t = toks("x = (1,\n     2)\ny = 1 + \\\n    2\n");
    assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 2);
    assert!(!t.contains(&Tok::Indent));
}

#[test]
fn inconsistent_dedent_is_an_error() {
    assert!(
        error("if x:\n    y\n  z\n").contains("unindent does not match"),
        "{}",
        error("if x:\n    y\n  z\n")
    );
}

#[test]
fn numbers_follow_python() {
    assert_eq!(
        toks("1_000 0x_ff 0o17 0b101 1.5 .5 5. 1e3 2E-2"),
        [
            Tok::Int(1000),
            Tok::Int(255),
            Tok::Int(15),
            Tok::Int(5),
            Tok::Float(1.5),
            Tok::Float(0.5),
            Tok::Float(5.0),
            Tok::Float(1000.0),
            Tok::Float(0.02),
            Tok::Newline,
            Tok::Eof,
        ]
    );
    assert!(
        error("x = 012").contains("leading zeros"),
        "{}",
        error("x = 012")
    );
    assert!(error("x = 1j").contains("not supported internally"));
    assert!(
        error("x = 99999999999999999999").contains("too large"),
        "{}",
        error("x = 99999999999999999999")
    );
}

#[test]
fn strings_decode_escapes() {
    assert_eq!(
        toks(
            r#"'a\tb' "q\"" r'\n' '\x41\u00e9' """multi
line""""#
        )[..5],
        [
            Tok::Str("a\tb".into()),
            Tok::Str("q\"".into()),
            Tok::Str("\\n".into()),
            Tok::Str("Aé".into()),
            Tok::Str("multi\nline".into()),
        ]
    );
    assert!(error("b'x'").contains("not supported internally"));
    assert!(
        error("'open").contains("unterminated"),
        "{}",
        error("'open")
    );
}

#[test]
fn fstrings_split_into_fields() {
    let t = toks("f'a{x!r:>{w}}b{{c}}{y=}'");
    let Tok::FStr(parts) = &t[0] else {
        panic!("{t:?}")
    };
    assert_eq!(parts[0], FPart::Literal("a".into()));
    let FPart::Expr(e) = &parts[1] else { panic!() };
    assert_eq!((e.source.as_str(), e.conversion), ("x", Some('r')));
    assert_eq!(e.spec.as_ref().unwrap().len(), 2);
    assert_eq!(parts[2], FPart::Literal("b{c}".into()));
    let FPart::Expr(d) = &parts[3] else { panic!() };
    assert_eq!(d.debug.as_deref(), Some("y="));
}

#[test]
fn spans_are_one_based() {
    let t = tokenize("x = 1\n  \nyy").unwrap();
    let yy = t.iter().find(|t| t.tok == Tok::Name("yy".into())).unwrap();
    assert_eq!((yy.span.line, yy.span.col), (3, 1));
    assert_eq!((t[2].span.line, t[2].span.col), (1, 5));
}

//! # lexer
//!
//! A forgiving Python tokenizer for the code editor: it covers every byte of
//! the text and never fails, so half-typed code still highlights, formats
//! and shows its structure. The script crate's own lexer is strict (it stops
//! at the first error) and stays the one that decides what runs.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// Python keywords shown in the keyword color.
const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

/// Literal constants shown in the number color.
const CONSTANTS: &[&str] = &["True", "False", "None"];

/// Letters that may open a string (`f"..."`, `rb'...'`).
fn is_string_prefix(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "f" | "r" | "b" | "u" | "rb" | "br" | "fr" | "rf"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenKind {
    Comment,
    String,
    Number,
    /// Keywords and decorators (`@name` - refused by the check, but shown
    /// as what they are).
    Keyword,
    Function,
    Ident,
    /// Any other single character (operators, brackets, `;`, ...).
    Punct,
    Whitespace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token {
    pub kind: TokenKind,
    /// Byte range in the source.
    pub start: usize,
    pub end: usize,
}

/// Splits a script into tokens covering every byte of it. Unterminated
/// strings run to the end of their line (a triple-quoted one to the end of
/// the text).
pub(super) fn tokenize(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let c = src[i..].chars().next().unwrap_or(' ');
        let start = i;
        let kind = if c.is_whitespace() {
            i += c.len_utf8();
            while let Some(n) = src[i..].chars().next().filter(|n| n.is_whitespace()) {
                i += n.len_utf8();
            }
            TokenKind::Whitespace
        } else if c == '#' {
            i = src[i..].find('\n').map_or(src.len(), |n| i + n);
            TokenKind::Comment
        } else if c == '"' || c == '\'' {
            i = quoted_end(src, i);
            TokenKind::String
        } else if c.is_ascii_digit() {
            i = number_end(src, i);
            TokenKind::Number
        } else if c == '@' && at_line_start(src, i) {
            i = word_end(src, i + 1);
            TokenKind::Keyword
        } else if c.is_alphabetic() || c == '_' {
            i = word_end(src, i);
            let word = &src[start..i];
            if is_string_prefix(word) && matches!(bytes.get(i), Some(b'"' | b'\'')) {
                i = quoted_end(src, i);
                TokenKind::String
            } else if KEYWORDS.contains(&word) {
                TokenKind::Keyword
            } else if CONSTANTS.contains(&word) {
                TokenKind::Number
            } else if bytes.get(i) == Some(&b'(') {
                TokenKind::Function
            } else {
                TokenKind::Ident
            }
        } else {
            i += c.len_utf8();
            TokenKind::Punct
        };
        tokens.push(Token {
            kind,
            start,
            end: i,
        });
    }
    tokens
}

/// End of the identifier (letters, digits, `_`) starting at `start`.
fn word_end(src: &str, start: usize) -> usize {
    let mut i = start;
    while let Some(n) = src[i..]
        .chars()
        .next()
        .filter(|n| n.is_alphanumeric() || *n == '_')
    {
        i += n.len_utf8();
    }
    i
}

/// Only blanks before `at` on its line (a decorator, not `a @ b`).
fn at_line_start(src: &str, at: usize) -> bool {
    let line = src[..at].rfind('\n').map_or(0, |n| n + 1);
    src[line..at].chars().all(|c| c == ' ' || c == '\t')
}

/// End of a string opened at `start` by `'`, `"` or a triple quote. Only
/// a triple-quoted string spans lines.
fn quoted_end(src: &str, start: usize) -> usize {
    let rest = &src[start..];
    let quote = &rest[..1];
    let triple = rest.starts_with("\"\"\"") || rest.starts_with("'''");
    let opener = if triple { 3 } else { 1 };
    let close = quote.repeat(opener);
    let mut chars = rest.char_indices().skip(opener);
    while let Some((offset, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' if !triple => return start + offset,
            _ if rest[offset..].starts_with(&close) => return start + offset + close.len(),
            _ => {}
        }
    }
    src.len()
}

/// End of a number literal: decimal/hex/binary/octal digits, `_`
/// separators, a fraction and an exponent.
fn number_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let is_radix = bytes.get(start) == Some(&b'0')
        && matches!(
            bytes.get(start + 1),
            Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
        );
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        let next_is_digit = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        let part_of_number = b.is_ascii_alphanumeric()
            || b == b'_'
            // A decimal point.
            || (b == b'.' && !is_radix && next_is_digit)
            // An exponent's sign.
            || ((b == b'+' || b == b'-') && !is_radix && matches!(bytes[i - 1], b'e' | b'E'));
        if !part_of_number {
            break;
        }
        i += 1;
    }
    i
}

/// Per line: does it start inside a string opened on an earlier line? Such
/// a line's text is the string's, not code.
pub(super) fn string_continuation_lines(src: &str, tokens: &[Token]) -> Vec<bool> {
    let mut inside = Vec::new();
    let mut token_idx = 0;
    let mut line_start = 0;
    for line in src.split('\n') {
        while token_idx < tokens.len() && tokens[token_idx].end <= line_start {
            token_idx += 1;
        }
        inside.push(
            tokens
                .get(token_idx)
                .is_some_and(|t| t.start < line_start && t.kind == TokenKind::String),
        );
        line_start += line.len() + 1;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(TokenKind, &str)> {
        tokenize(src)
            .into_iter()
            .filter(|t| t.kind != TokenKind::Whitespace)
            .map(|t| (t.kind, &src[t.start..t.end]))
            .collect()
    }

    #[test]
    fn tokens_cover_the_whole_source() {
        let src = "x = foo(1.5e-3, \"a\\\"b\", '''x\n{y}''')  # done\nä = f\"{x}\"";
        let tokens = tokenize(src);
        let mut expected_start = 0;
        for t in &tokens {
            assert_eq!(t.start, expected_start);
            expected_start = t.end;
        }
        assert_eq!(expected_start, src.len());
    }

    #[test]
    fn tokenizer_classifies_python_constructs() {
        use TokenKind::*;
        assert_eq!(
            kinds(r#"if n := len("ab") + 0x1F:  # c"#),
            vec![
                (Keyword, "if"),
                (Ident, "n"),
                (Punct, ":"),
                (Punct, "="),
                (Function, "len"),
                (Punct, "("),
                (String, "\"ab\""),
                (Punct, ")"),
                (Punct, "+"),
                (Number, "0x1F"),
                (Punct, ":"),
                (Comment, "# c"),
            ]
        );
    }

    #[test]
    fn a_decorator_is_shown_but_matrix_product_is_not_one() {
        use TokenKind::*;
        assert_eq!(
            kinds("  @cache\nc = a @ b"),
            vec![
                (Keyword, "@cache"),
                (Ident, "c"),
                (Punct, "="),
                (Ident, "a"),
                (Punct, "@"),
                (Ident, "b"),
            ]
        );
    }

    #[test]
    fn string_prefixes_belong_to_the_string() {
        use TokenKind::*;
        assert_eq!(
            kinds("f\"{a}\" rb'x' fr"),
            vec![(String, "f\"{a}\""), (String, "rb'x'"), (Ident, "fr")]
        );
    }

    #[test]
    fn a_triple_quoted_string_spans_lines() {
        assert_eq!(
            kinds("\"\"\"a\n\"b\"\n\"\"\" x"),
            vec![
                (TokenKind::String, "\"\"\"a\n\"b\"\n\"\"\""),
                (TokenKind::Ident, "x")
            ]
        );
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        assert_eq!(
            kinds("\"abc\nif"),
            vec![(TokenKind::String, "\"abc"), (TokenKind::Keyword, "if")]
        );
    }

    #[test]
    fn tokenizer_handles_constants_and_unterminated_literals() {
        use TokenKind::*;
        assert_eq!(
            kinds("True False None"),
            vec![(Number, "True"), (Number, "False"), (Number, "None")]
        );
        assert_eq!(
            kinds("print(0b101)"),
            vec![
                (Function, "print"),
                (Punct, "("),
                (Number, "0b101"),
                (Punct, ")")
            ]
        );
        assert_eq!(
            kinds("'''never\nclosed"),
            vec![(String, "'''never\nclosed")]
        );
    }

    #[test]
    fn lines_inside_a_multi_line_string_are_found() {
        let src = "a = '''x\n  y\nz'''\nb";
        assert_eq!(
            string_continuation_lines(src, &tokenize(src)),
            [false, true, true, false]
        );
    }
}

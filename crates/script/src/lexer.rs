//! # lexer
//!
//! Python source to tokens: names, numbers, strings (f-strings split into
//! literal and expression parts), operators, and the INDENT / DEDENT /
//! NEWLINE tokens that carry Python's block structure. Brackets join lines,
//! a backslash at the end of a line too; tabs and spaces must be used
//! consistently, as CPython demands.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::diagnostic::Diagnostic;
use crate::span::Span;
use std::rc::Rc;

pub const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

const OPERATORS: &[&str] = &[
    "**=", "//=", ">>=", "<<=", "...", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", "->", ":=",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "@=", "+", "-", "*", "/", "%", "@", "&", "|",
    "^", "~", "<", ">", "(", ")", "[", "]", "{", "}", ",", ":", ".", ";", "=", "!",
];

/// One part of an f-string.
#[derive(Debug, Clone, PartialEq)]
pub enum FPart {
    Literal(String),
    Expr(FExpr),
}

/// A `{...}` replacement field of an f-string, still as source text - the
/// parser parses `source`, placed at `offset` / `line` / `col`.
#[derive(Debug, Clone, PartialEq)]
pub struct FExpr {
    pub source: String,
    pub offset: usize,
    pub line: u32,
    pub col: u32,
    /// `!r`, `!s` or `!a`.
    pub conversion: Option<char>,
    /// After `:`; may hold nested replacement fields.
    pub spec: Option<Vec<FPart>>,
    /// `{x=}`: the text printed before the value (`"x="`).
    pub debug: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Name(Rc<str>),
    Int(i64),
    Float(f64),
    Str(String),
    FStr(Vec<FPart>),
    Kw(&'static str),
    Op(&'static str),
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// The whole source as tokens, or the first lexical error.
pub fn tokenize(source: &str) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source, 0, 1, 1, true).run()
}

/// The tokens of an f-string's expression (no indentation, no NEWLINE),
/// positioned in the whole source.
pub fn tokenize_expression(
    source: &str,
    offset: usize,
    line: u32,
    col: u32,
) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source, offset, line, col, false).run()
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    base: usize,
    line: u32,
    col: u32,
    blocks: bool,
    depth: usize,
    /// Format specs around this place (`f"{x:{width}}"`: 1 at `width`).
    specs: u32,
    indents: Vec<(usize, usize)>,
    tokens: Vec<Token>,
}

/// Format specs in format specs (CPython: 2).
const MAX_SPECS: u32 = 8;

impl<'a> Lexer<'a> {
    fn new(src: &'a str, base: usize, line: u32, col: u32, blocks: bool) -> Self {
        Lexer {
            src,
            pos: 0,
            base,
            line,
            col,
            blocks,
            depth: 0,
            specs: 0,
            indents: vec![(0, 0)],
            tokens: Vec::new(),
        }
    }

    fn here(&self) -> (usize, u32, u32) {
        (self.pos, self.line, self.col)
    }

    fn span_from(&self, start: (usize, u32, u32)) -> Span {
        Span::new(self.base + start.0, self.base + self.pos, start.1, start.2)
    }

    fn err(&self, start: (usize, u32, u32), message: impl Into<String>) -> Diagnostic {
        Diagnostic::syntax(self.span_from(start), message)
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn push(&mut self, tok: Tok, start: (usize, u32, u32)) {
        let span = self.span_from(start);
        self.tokens.push(Token { tok, span });
    }

    fn last_is_newline(&self) -> bool {
        matches!(
            self.tokens.last().map(|t| &t.tok),
            None | Some(Tok::Newline) | Some(Tok::Indent) | Some(Tok::Dedent)
        )
    }

    fn run(mut self) -> Result<Vec<Token>, Diagnostic> {
        let mut at_line_start = self.blocks;
        loop {
            if at_line_start {
                at_line_start = false;
                if !self.indentation()? {
                    break;
                }
            }
            let Some(c) = self.peek() else { break };
            let start = self.here();
            match c {
                ' ' | '\t' | '\x0c' | '\r' => {
                    self.bump();
                }
                '#' => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                '\n' => {
                    self.bump();
                    if self.blocks && self.depth == 0 {
                        if !self.last_is_newline() {
                            self.push(Tok::Newline, start);
                        }
                        at_line_start = true;
                    }
                }
                '\\' => {
                    self.bump();
                    while matches!(self.peek(), Some('\r')) {
                        self.bump();
                    }
                    if self.peek() != Some('\n') {
                        return Err(self.err(
                            start,
                            "unexpected character after line continuation character",
                        ));
                    }
                    self.bump();
                }
                c if c.is_ascii_digit()
                    || (c == '.' && self.peek_at(1).is_some_and(|d| d.is_ascii_digit())) =>
                {
                    self.number()?;
                }
                c if is_name_start(c) => {
                    let mut end = self.pos;
                    for ch in self.src[self.pos..].chars() {
                        if is_name_continue(ch) {
                            end += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    let word = &self.src[self.pos..end];
                    let next = self.src[end..].chars().next();
                    if matches!(next, Some('"' | '\'')) && is_string_prefix(word) {
                        let prefix = word.to_ascii_lowercase();
                        while self.pos < end {
                            self.bump();
                        }
                        self.string(start, &prefix)?;
                        continue;
                    }
                    let word = word.to_string();
                    while self.pos < end {
                        self.bump();
                    }
                    let tok = match KEYWORDS.iter().find(|k| **k == word) {
                        Some(k) => Tok::Kw(k),
                        None => Tok::Name(Rc::from(word.as_str())),
                    };
                    self.push(tok, start);
                }
                '"' | '\'' => {
                    self.string(start, "")?;
                }
                _ => {
                    let rest = &self.src[self.pos..];
                    let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op)) else {
                        return Err(self.err(start, format!("invalid character '{c}'")));
                    };
                    for _ in 0..op.len() {
                        self.bump();
                    }
                    match *op {
                        "(" | "[" | "{" => self.depth += 1,
                        ")" | "]" | "}" => {
                            if self.depth == 0 {
                                return Err(self.err(start, format!("unmatched '{op}'")));
                            }
                            self.depth -= 1;
                        }
                        _ => {}
                    }
                    self.push(Tok::Op(op), start);
                }
            }
        }
        let start = self.here();
        if self.depth > 0 {
            return Err(self.err(
                start,
                "unexpected end of the script: a bracket is not closed",
            ));
        }
        if self.blocks {
            if !self.last_is_newline() {
                self.push(Tok::Newline, start);
            }
            while self.indents.len() > 1 {
                self.indents.pop();
                self.push(Tok::Dedent, start);
            }
        }
        self.push(Tok::Eof, start);
        Ok(self.tokens)
    }

    /// Reads the indentation of the next line that holds code and emits
    /// INDENT / DEDENT. `false` at the end of the source.
    fn indentation(&mut self) -> Result<bool, Diagnostic> {
        loop {
            let start = self.here();
            let mut width = 0usize;
            let mut alt = 0usize;
            while let Some(c) = self.peek() {
                match c {
                    ' ' => {
                        width += 1;
                        alt += 1;
                    }
                    '\t' => {
                        width = (width / 8 + 1) * 8;
                        alt += 1;
                    }
                    '\x0c' => {
                        width = 0;
                        alt = 0;
                    }
                    _ => break,
                }
                self.bump();
            }
            match self.peek() {
                None => return Ok(false),
                Some('\n') | Some('\r') | Some('#') => {
                    // A blank or comment-only line: no indentation of its own.
                    while let Some(c) = self.peek() {
                        self.bump();
                        if c == '\n' {
                            break;
                        }
                    }
                    if self.peek().is_none() {
                        return Ok(false);
                    }
                    continue;
                }
                _ => {}
            }
            let (top, top_alt) = *self.indents.last().unwrap();
            if width > top {
                if alt <= top_alt {
                    return Err(
                        self.err(start, "inconsistent use of tabs and spaces in indentation")
                    );
                }
                self.indents.push((width, alt));
                self.push(Tok::Indent, start);
            } else if width < top {
                while self.indents.last().unwrap().0 > width {
                    self.indents.pop();
                    self.push(Tok::Dedent, start);
                }
                let (top, top_alt) = *self.indents.last().unwrap();
                if top != width {
                    return Err(
                        self.err(start, "unindent does not match any outer indentation level")
                    );
                }
                if top_alt != alt {
                    return Err(
                        self.err(start, "inconsistent use of tabs and spaces in indentation")
                    );
                }
            } else if alt != top_alt {
                return Err(self.err(start, "inconsistent use of tabs and spaces in indentation"));
            }
            return Ok(true);
        }
    }

    fn number(&mut self) -> Result<(), Diagnostic> {
        let start = self.here();
        let rest = &self.src[self.pos..];
        let lower = rest.get(..2).map(|s| s.to_ascii_lowercase());
        let radix = match lower.as_deref() {
            Some("0x") => 16,
            Some("0o") => 8,
            Some("0b") => 2,
            _ => 10,
        };
        if radix != 10 {
            self.bump();
            self.bump();
            let mut digits = String::new();
            while let Some(c) = self.peek() {
                if c == '_' {
                    self.bump();
                } else if c.is_digit(radix) {
                    digits.push(c);
                    self.bump();
                } else if c.is_ascii_alphanumeric() {
                    return Err(self.err(start, format!("invalid digit '{c}' in number")));
                } else {
                    break;
                }
            }
            if digits.is_empty() {
                return Err(self.err(start, "invalid number"));
            }
            let v = i64::from_str_radix(&digits, radix).map_err(|_| {
                self.err(
                    start,
                    "integer too large (internal scripts use 64-bit integers)",
                )
            })?;
            self.push(Tok::Int(v), start);
            return Ok(());
        }
        let mut text = String::new();
        let mut is_float = false;
        let digits = |lx: &mut Self, text: &mut String| {
            while let Some(c) = lx.peek() {
                if c.is_ascii_digit() {
                    text.push(c);
                    lx.bump();
                } else if c == '_' && lx.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
                    lx.bump();
                } else {
                    break;
                }
            }
        };
        digits(self, &mut text);
        if self.peek() == Some('.') {
            is_float = true;
            text.push('.');
            self.bump();
            digits(self, &mut text);
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let sign = self.peek_at(1);
            let ok = match sign {
                Some('+' | '-') => self.peek_at(2).is_some_and(|d| d.is_ascii_digit()),
                Some(d) => d.is_ascii_digit(),
                None => false,
            };
            if ok {
                is_float = true;
                text.push('e');
                self.bump();
                if let Some(s @ ('+' | '-')) = self.peek() {
                    text.push(s);
                    self.bump();
                }
                digits(self, &mut text);
            }
        }
        if matches!(self.peek(), Some('j' | 'J')) {
            self.bump();
            return Err(Diagnostic::unsupported(
                self.span_from(start),
                "a complex number",
            ));
        }
        if self.peek().is_some_and(is_name_continue) {
            return Err(self.err(start, "invalid decimal literal"));
        }
        if is_float {
            let v: f64 = text
                .parse()
                .map_err(|_| self.err(start, "invalid number"))?;
            self.push(Tok::Float(v), start);
        } else {
            if text.len() > 1 && text.starts_with('0') && text.bytes().any(|b| b != b'0') {
                return Err(self.err(
                    start,
                    "leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers",
                ));
            }
            let v: i64 = text.parse().map_err(|_| {
                self.err(
                    start,
                    "integer too large (internal scripts use 64-bit integers)",
                )
            })?;
            self.push(Tok::Int(v), start);
        }
        Ok(())
    }

    /// A string literal; `prefix` lower-cased (`r`, `f`, `rf`, `b`, ...).
    fn string(&mut self, start: (usize, u32, u32), prefix: &str) -> Result<(), Diagnostic> {
        if prefix.contains('b') {
            return Err(Diagnostic::unsupported(
                self.span_from(start),
                "a bytes literal",
            ));
        }
        let raw = prefix.contains('r');
        let fstr = prefix.contains('f');
        let quote = self.bump().unwrap();
        let triple = self.peek() == Some(quote) && self.peek_at(1) == Some(quote);
        if triple {
            self.bump();
            self.bump();
        }
        let parts = self.string_body(start, quote, triple, raw, fstr, false)?;
        if fstr {
            self.push(Tok::FStr(parts), start);
        } else {
            let text = parts
                .into_iter()
                .map(|p| match p {
                    FPart::Literal(s) => s,
                    FPart::Expr(_) => String::new(),
                })
                .collect();
            self.push(Tok::Str(text), start);
        }
        Ok(())
    }

    /// Reads up to the closing quote (or, for an f-string's format spec,
    /// up to the closing `}` when `in_spec`).
    fn string_body(
        &mut self,
        start: (usize, u32, u32),
        quote: char,
        triple: bool,
        raw: bool,
        fstr: bool,
        in_spec: bool,
    ) -> Result<Vec<FPart>, Diagnostic> {
        let mut parts = Vec::new();
        let mut lit = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.err(start, "unterminated string literal"));
            };
            if in_spec && c == '}' {
                break;
            }
            if c == quote {
                if !triple {
                    if in_spec {
                        return Err(self.err(start, "f-string: expecting '}'"));
                    }
                    self.bump();
                    break;
                }
                if self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote) {
                    if in_spec {
                        return Err(self.err(start, "f-string: expecting '}'"));
                    }
                    self.bump();
                    self.bump();
                    self.bump();
                    break;
                }
                lit.push(c);
                self.bump();
                continue;
            }
            if c == '\n' && !triple {
                return Err(self.err(start, "unterminated string literal"));
            }
            if fstr && c == '{' {
                if !in_spec && self.peek_at(1) == Some('{') {
                    self.bump();
                    self.bump();
                    lit.push('{');
                    continue;
                }
                self.bump();
                if !lit.is_empty() {
                    parts.push(FPart::Literal(std::mem::take(&mut lit)));
                }
                let field = self.replacement_field(start, quote, triple, raw)?;
                parts.push(FPart::Expr(field));
                continue;
            }
            if fstr && c == '}' {
                if self.peek_at(1) == Some('}') {
                    self.bump();
                    self.bump();
                    lit.push('}');
                    continue;
                }
                return Err(self.err(start, "f-string: single '}' is not allowed"));
            }
            if c == '\\' {
                self.bump();
                let Some(e) = self.peek() else {
                    return Err(self.err(start, "unterminated string literal"));
                };
                if raw {
                    lit.push('\\');
                    if e == quote || e == '\\' {
                        lit.push(e);
                        self.bump();
                    }
                    continue;
                }
                self.bump();
                match e {
                    '\n' => {}
                    'n' => lit.push('\n'),
                    't' => lit.push('\t'),
                    'r' => lit.push('\r'),
                    '\\' => lit.push('\\'),
                    '\'' => lit.push('\''),
                    '"' => lit.push('"'),
                    'a' => lit.push('\x07'),
                    'b' => lit.push('\x08'),
                    'f' => lit.push('\x0c'),
                    'v' => lit.push('\x0b'),
                    '0'..='7' => {
                        let mut v = e.to_digit(8).unwrap();
                        for _ in 0..2 {
                            match self.peek().and_then(|d| d.to_digit(8)) {
                                Some(d) => {
                                    v = v * 8 + d;
                                    self.bump();
                                }
                                None => break,
                            }
                        }
                        lit.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                    }
                    'x' | 'u' | 'U' => {
                        let n = match e {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        };
                        let mut v = 0u32;
                        for _ in 0..n {
                            match self.peek().and_then(|d| d.to_digit(16)) {
                                Some(d) => {
                                    v = v * 16 + d;
                                    self.bump();
                                }
                                None => {
                                    return Err(self.err(start, format!("truncated \\{e} escape")));
                                }
                            }
                        }
                        match char::from_u32(v) {
                            Some(ch) => lit.push(ch),
                            None => return Err(self.err(start, "illegal Unicode character")),
                        }
                    }
                    'N' => {
                        return Err(Diagnostic::unsupported(
                            self.span_from(start),
                            "a \\N{...} escape",
                        ));
                    }
                    other => {
                        lit.push('\\');
                        lit.push(other);
                    }
                }
                continue;
            }
            lit.push(c);
            self.bump();
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(FPart::Literal(lit));
        }
        Ok(parts)
    }

    /// After a `{` in an f-string: the expression, `=`, `!x` and `:spec`,
    /// up to and including the closing `}`.
    fn replacement_field(
        &mut self,
        start: (usize, u32, u32),
        quote: char,
        triple: bool,
        raw: bool,
    ) -> Result<FExpr, Diagnostic> {
        let expr_start = self.here();
        let mut depth = 0usize;
        loop {
            let Some(c) = self.peek() else {
                return Err(self.err(start, "f-string: expecting '}'"));
            };
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth > 0 => depth -= 1,
                '}' | ':' if depth == 0 => break,
                '!' if depth == 0 && self.peek_at(1) != Some('=') => break,
                '=' if depth == 0
                    && self.peek_at(1) != Some('=')
                    && !self.src[..self.pos].ends_with(['=', '!', '<', '>']) =>
                {
                    break;
                }
                '\'' | '"' => {
                    if c == quote && !triple {
                        return Err(self.err(start, "f-string: expecting '}'"));
                    }
                    self.skip_nested_string()?;
                    continue;
                }
                '\n' if !triple => {
                    return Err(self.err(start, "f-string: expecting '}'"));
                }
                '#' => return Err(self.err(start, "f-string expression part cannot include '#'")),
                _ => {}
            }
            self.bump();
        }
        let source = self.src[expr_start.0..self.pos].to_string();
        if source.trim().is_empty() {
            return Err(self.err(start, "f-string: valid expression required before '}'"));
        }
        let mut debug = None;
        if self.peek() == Some('=') {
            self.bump();
            // The text printed is the expression as written, '=' and the
            // blanks around it.
            let ws_end = self.src[self.pos..]
                .find(|c: char| !c.is_whitespace())
                .map_or(self.src.len(), |i| self.pos + i);
            while self.pos < ws_end {
                self.bump();
            }
            debug = Some(self.src[expr_start.0..self.pos].to_string());
        }
        let mut conversion = None;
        if self.peek() == Some('!') {
            self.bump();
            match self.bump() {
                Some(c @ ('r' | 's' | 'a')) => conversion = Some(c),
                _ => {
                    return Err(self.err(
                        start,
                        "f-string: invalid conversion character: expected 's', 'r', or 'a'",
                    ));
                }
            }
        }
        let mut spec = None;
        if self.peek() == Some(':') {
            self.bump();
            if self.specs == MAX_SPECS {
                return Err(self.err(start, "f-string: expressions nested too deeply"));
            }
            self.specs += 1;
            spec = Some(self.string_body(start, quote, triple, raw, true, true)?);
            self.specs -= 1;
        }
        if self.peek() != Some('}') {
            return Err(self.err(start, "f-string: expecting '}'"));
        }
        self.bump();
        Ok(FExpr {
            source,
            offset: self.base + expr_start.0,
            line: expr_start.1,
            col: expr_start.2,
            conversion,
            spec,
            debug,
        })
    }

    fn skip_nested_string(&mut self) -> Result<(), Diagnostic> {
        let start = self.here();
        let q = self.bump().unwrap();
        let triple = self.peek() == Some(q) && self.peek_at(1) == Some(q);
        if triple {
            self.bump();
            self.bump();
        }
        loop {
            match self.bump() {
                None => return Err(self.err(start, "unterminated string literal")),
                Some('\\') => {
                    self.bump();
                }
                Some(c) if c == q => {
                    if !triple {
                        return Ok(());
                    }
                    if self.peek() == Some(q) && self.peek_at(1) == Some(q) {
                        self.bump();
                        self.bump();
                        return Ok(());
                    }
                }
                Some('\n') if !triple => return Err(self.err(start, "unterminated string literal")),
                Some(_) => {}
            }
        }
    }
}

fn is_name_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_name_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn is_string_prefix(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "r" | "u" | "f" | "b" | "rf" | "fr" | "br" | "rb"
    )
}

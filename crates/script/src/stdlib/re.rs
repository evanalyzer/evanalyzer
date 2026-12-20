//! # re
//!
//! `re` on the `regex` crate (R2): `compile`, `search`, `match`,
//! `fullmatch`, `findall`, `finditer`, `sub`/`subn` (text with `\1`,
//! `\g<name>` or a function), `split`, `escape`, the flags `I`, `M`, `S`,
//! `X`, and match objects (`group`, `groups`, `groupdict`, `start`, `end`,
//! `span`, `m[1]`). Positions are character positions like CPython's.
//! Empty matches follow CPython 3.7+ (one may follow a non-empty match).
//! What the `regex` crate does not offer - look-around, back references
//! in a pattern - is refused with an error, never reinterpreted.
//! `re.error` is a `ValueError` here.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, integer, str_value};
use crate::host::{Args, CallCtx, ModuleDef, NativeError, NativeObject, ParamSpec, Signature};
use crate::value::{Dict, Key, Value};
use std::any::Any;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

const IGNORECASE: i64 = 2;
const MULTILINE: i64 = 8;
const DOTALL: i64 = 16;
const VERBOSE: i64 = 64;

/// A compiled pattern (`re.compile`).
pub(crate) struct Pattern {
    source: Rc<str>,
    flags: i64,
    re: regex::Regex,
    /// [`Translated::dollar`].
    dollar: bool,
    /// The name of every group (0: the whole match), shared by the matches.
    names: Rc<[Option<Rc<str>>]>,
    /// Anchored at the start (`match`) and at both ends (`fullmatch`).
    at_start: OnceCell<regex::Regex>,
    whole: OnceCell<regex::Regex>,
}

fn re_error(message: impl std::fmt::Display) -> NativeError {
    NativeError::value_error(format!("re.error: {message}"))
}

/// A pattern in the syntax of the `regex` crate.
struct Translated {
    pattern: String,
    /// A `$` that (without MULTILINE) also matches before a last newline,
    /// which the crate's `$` does not ([`Pattern::captures_at`]).
    dollar: bool,
}

/// What a pattern may use in Python but not here.
fn refused(what: &str) -> NativeError {
    re_error(format!("{what} are not supported in internal scripts"))
}

/// One character that means itself, in and outside of a class.
fn literal(c: char, out: &mut String) {
    if c.is_whitespace() {
        // VERBOSE would skip it.
        out.push_str(&format!("\\x{{{:x}}}", c as u32));
    } else {
        // `\<` and `\>` are word boundaries in the crate.
        if c.is_ascii_punctuation() && !matches!(c, '<' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Python pattern syntax to the `regex` crate's: the same characters mean the
/// same, and what has no equal is refused - never read as something else.
struct Translator<'a> {
    chars: &'a [char],
    i: usize,
    out: String,
    verbose: bool,
}

impl Translator<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).copied()
    }

    /// The escape after a `\` (already read).
    fn escape(&mut self, in_class: bool) -> Result<(), NativeError> {
        let Some(c) = self.peek(0) else {
            return Err(re_error("bad escape (end of pattern)"));
        };
        self.i += 1;
        match c {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' | 'a' | 'f' | 'n' | 'r' | 't' | 'v' => {
                self.out.push('\\');
                self.out.push(c);
            }
            'b' if in_class => self.out.push_str("\\x08"),
            'A' | 'b' | 'B' if !in_class => {
                self.out.push('\\');
                self.out.push(c);
            }
            'Z' if !in_class => self.out.push_str("\\z"),
            'x' | 'u' | 'U' => {
                let n = match c {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let code = self
                    .chars
                    .get(self.i..self.i + n)
                    .map(|d| d.iter().collect::<String>())
                    .filter(|d| d.chars().all(|c| c.is_ascii_hexdigit()))
                    .ok_or_else(|| re_error(format!("incomplete escape \\{c}")))?;
                self.i += n;
                self.out.push_str(&format!("\\x{{{code}}}"));
            }
            '0' if !self.peek(0).is_some_and(|d| d.is_digit(8)) => self.out.push_str("\\x00"),
            '1'..='9' if !in_class => {
                return Err(refused("back references in a pattern (\\1)"));
            }
            '0'..='9' => return Err(refused("octal escapes (\\012)")),
            c if c.is_ascii_alphabetic() => {
                return Err(re_error(format!("bad escape \\{c}")));
            }
            c => literal(c, &mut self.out),
        }
        Ok(())
    }

    /// One member of a class: a character or an escape.
    fn member(&mut self) -> Result<(), NativeError> {
        let c = self
            .peek(0)
            .ok_or_else(|| re_error("unterminated character set"))?;
        self.i += 1;
        if c == '\\' {
            self.escape(true)
        } else {
            literal(c, &mut self.out);
            Ok(())
        }
    }

    /// A class, after its `[`. `[`, `&&`, `--` and `~~` mean themselves in it.
    fn class(&mut self) -> Result<(), NativeError> {
        self.out.push('[');
        if self.peek(0) == Some('^') {
            self.out.push('^');
            self.i += 1;
        }
        let mut first = true;
        while first || self.peek(0) != Some(']') {
            first = false;
            self.member()?;
            if self.peek(0) == Some('-') && self.peek(1).is_some_and(|c| c != ']') {
                self.i += 1;
                self.out.push('-');
                self.member()?;
            }
        }
        self.i += 1;
        self.out.push(']');
        Ok(())
    }

    /// `{m,n}` after its `{`: (m, n) and its length, or `None` where the
    /// braces are plain text.
    fn repeat(&self) -> Option<(String, usize)> {
        let len = self.chars[self.i..].iter().position(|c| *c == '}')?;
        let body: String = self.chars[self.i..self.i + len].iter().collect();
        let number = |t: &str| t.chars().all(|c| c.is_ascii_digit());
        let text = match body.split_once(',') {
            Some((m, n)) if number(m) && number(n) => {
                format!("{{{},{n}}}", if m.is_empty() { "0" } else { m })
            }
            None if !body.is_empty() && number(&body) => format!("{{{body}}}"),
            _ => return None,
        };
        Some((text, len + 1))
    }

    /// `(?...` after the `(?`.
    fn extension(&mut self) -> Result<(), NativeError> {
        let rest: String = self.chars[self.i..].iter().take(3).collect();
        if ["=", "!", "<=", "<!"].iter().any(|s| rest.starts_with(s)) {
            return Err(refused("look-ahead and look-behind ((?=...), (?<=...))"));
        }
        if rest.starts_with("P=") {
            return Err(refused("back references in a pattern ((?P=name))"));
        }
        if rest.starts_with('(') || rest.starts_with('>') {
            return Err(refused("conditions and atomic groups ((?(1)...), (?>...))"));
        }
        if rest.starts_with('#') {
            let end = self.chars[self.i..].iter().position(|c| *c == ')');
            self.i += end.ok_or_else(|| re_error("missing ), unterminated comment"))? + 1;
            return Ok(());
        }
        let flags = self.chars[self.i..]
            .iter()
            .take_while(|c| matches!(c, 'i' | 'm' | 's' | 'x' | 'u' | '-'))
            .count();
        let named = rest.starts_with("P<");
        if !named && !matches!(self.peek(flags), Some(':' | ')')) {
            return Err(re_error("unknown extension or flag after (?"));
        }
        self.out.push_str("(?");
        // Up to the `:`, the `)` or the name's `>`: the same in both.
        let n = if named { 2 } else { flags + 1 };
        self.out.extend(&self.chars[self.i..self.i + n]);
        self.i += n;
        Ok(())
    }

    fn run(&mut self) -> Result<bool, NativeError> {
        let mut dollar = false;
        // Whether the last thing read was a repeat, or a lazy one.
        let (mut repeated, mut lazy) = (false, false);
        while let Some(c) = self.peek(0) {
            self.i += 1;
            let repeat = match c {
                '*' | '+' | '?' => Some((c.to_string(), 0)),
                '{' => self.repeat(),
                _ => None,
            };
            if let Some((text, len)) = repeat {
                if repeated && c == '+' {
                    return Err(refused("possessive repeats (a++)"));
                }
                if lazy || (repeated && c != '?') {
                    return Err(re_error("multiple repeat"));
                }
                (repeated, lazy) = (true, repeated);
                self.i += len;
                self.out.push_str(&text);
                continue;
            }
            if self.verbose && c.is_whitespace() {
                continue;
            }
            if self.verbose && c == '#' {
                while self.peek(0).is_some_and(|c| c != '\n') {
                    self.i += 1;
                }
                continue;
            }
            (repeated, lazy) = (false, false);
            match c {
                '\\' => self.escape(false)?,
                '[' => self.class()?,
                '(' if self.peek(0) == Some('?') => {
                    self.i += 1;
                    self.extension()?;
                }
                '$' => {
                    dollar = true;
                    self.out.push('$');
                }
                '(' | ')' | '|' | '.' | '^' => self.out.push(c),
                c => literal(c, &mut self.out),
            }
        }
        Ok(dollar)
    }
}

/// `pattern` for the `regex` crate, read with `flags`.
fn translate(pattern: &str, flags: i64) -> Result<Translated, NativeError> {
    let chars: Vec<char> = pattern.chars().collect();
    // The flags for the whole pattern stand at its start: `(?im)`.
    let whole = pattern
        .strip_prefix("(?")
        .and_then(|r| r.split_once(')'))
        .map_or("", |(f, _)| f);
    let whole = if whole.chars().all(|c| "imsxu".contains(c)) {
        whole
    } else {
        ""
    };
    let mut t = Translator {
        chars: &chars,
        i: 0,
        out: String::with_capacity(pattern.len() + 8),
        verbose: flags & VERBOSE != 0 || whole.contains('x'),
    };
    let dollar = t.run()?;
    Ok(Translated {
        pattern: t.out,
        dollar: dollar && flags & MULTILINE == 0 && !whole.contains('m'),
    })
}

fn build(pattern: &str, flags: i64) -> Result<regex::Regex, NativeError> {
    let mut prefix = String::new();
    for (bit, f) in [
        (IGNORECASE, 'i'),
        (MULTILINE, 'm'),
        (DOTALL, 's'),
        (VERBOSE, 'x'),
    ] {
        if flags & bit != 0 {
            prefix.push(f);
        }
    }
    let p = if prefix.is_empty() {
        pattern.to_string()
    } else {
        format!("(?{prefix}){pattern}")
    };
    regex::Regex::new(&p).map_err(|e| {
        re_error(
            e.to_string()
                .lines()
                .last()
                .unwrap_or("invalid pattern")
                .trim(),
        )
    })
}

impl Pattern {
    pub(crate) fn new(source: &str, flags: i64) -> Result<Pattern, NativeError> {
        let t = translate(source, flags)?;
        let re = build(&t.pattern, flags)?;
        Ok(Pattern {
            source: Rc::from(source),
            flags,
            names: re.capture_names().map(|n| n.map(Rc::from)).collect(),
            re,
            dollar: t.dollar,
            at_start: OnceCell::new(),
            whole: OnceCell::new(),
        })
    }

    fn anchored(&self, whole: bool) -> Result<&regex::Regex, NativeError> {
        let cell = if whole { &self.whole } else { &self.at_start };
        if let Some(r) = cell.get() {
            return Ok(r);
        }
        let t = translate(&self.source, self.flags)?.pattern;
        let p = if whole {
            format!("\\A(?:{t})\\z")
        } else {
            format!("\\A(?:{t})")
        };
        let r = build(&p, self.flags)?;
        Ok(cell.get_or_init(|| r))
    }

    /// The first match of `re` (this pattern or an anchored one) from byte
    /// `pos` on: its captures in `locs`, and its span.
    ///
    /// Python's `$` also matches before a newline that ends the text. Such a
    /// match is the one in the text without that newline, so it is looked for
    /// there too and the first one wins.
    fn captures_at(
        &self,
        re: &regex::Regex,
        locs: &mut regex::CaptureLocations,
        text: &str,
        pos: usize,
    ) -> Option<(usize, usize)> {
        let found = re
            .captures_read_at(locs, text, pos)
            .map(|m| (m.start(), m.end()));
        let Some(short) = text
            .strip_suffix('\n')
            .filter(|t| self.dollar && pos <= t.len())
        else {
            return found;
        };
        let mut other = re.capture_locations();
        match re.captures_read_at(&mut other, short, pos) {
            Some(m) if found.is_none_or(|(s, _)| m.start() < s) => {
                let span = (m.start(), m.end());
                *locs = other;
                Some(span)
            }
            _ => found,
        }
    }

    /// Every match, CPython-style (an empty match may follow a
    /// non-empty one, never another empty one at the same place), as
    /// capture spans in bytes; `limit` 0: all.
    fn all(&self, text: &str, limit: usize) -> Vec<Vec<Option<(usize, usize)>>> {
        let mut out = Vec::new();
        let mut pos = 0;
        let mut empty_at: Option<usize> = None;
        let mut locs = self.re.capture_locations();
        while pos <= text.len() && (limit == 0 || out.len() < limit) {
            let Some((s, e)) = self.captures_at(&self.re, &mut locs, text, pos) else {
                break;
            };
            if s == e && empty_at == Some(s) {
                match text[s..].chars().next() {
                    Some(c) => {
                        pos = s + c.len_utf8();
                        continue;
                    }
                    None => break,
                }
            }
            out.push((0..locs.len()).map(|i| locs.get(i)).collect());
            empty_at = (s == e).then_some(e);
            pos = e;
        }
        out
    }
}

/// A match (`re.Match`).
pub(crate) struct Match {
    text: Rc<str>,
    spans: Vec<Option<(usize, usize)>>,
    names: Rc<[Option<Rc<str>>]>,
    /// The pattern and its flags, compiled again where `.re` is asked for.
    source: (Rc<str>, i64),
}

/// Character position of byte `b` in `text`.
fn char_pos(text: &str, b: usize) -> usize {
    if text.is_ascii() {
        b
    } else {
        text[..b].chars().count()
    }
}

impl Match {
    /// The last group that took part.
    fn last_group(&self) -> Option<usize> {
        (1..self.spans.len())
            .rev()
            .find(|i| self.spans[*i].is_some())
    }

    fn index(&self, g: &Value) -> Result<usize, NativeError> {
        if let Some(name) = g.as_str() {
            return self
                .names
                .iter()
                .position(|n| n.as_deref() == Some(name))
                .ok_or_else(|| NativeError::index_error("no such group"));
        }
        let i = integer(g, "")?;
        if i < 0 || i as usize >= self.spans.len() {
            return Err(NativeError::index_error("no such group"));
        }
        Ok(i as usize)
    }

    fn group(&self, i: usize, default: &Value) -> Value {
        match self.spans[i] {
            Some((s, e)) => str_value(&self.text[s..e]),
            None => default.clone(),
        }
    }

    fn span(&self, i: usize) -> (i64, i64) {
        match self.spans[i] {
            Some((s, e)) => (
                char_pos(&self.text, s) as i64,
                char_pos(&self.text, e) as i64,
            ),
            None => (-1, -1),
        }
    }
}

impl NativeObject for Match {
    fn type_name(&self) -> &str {
        "re.Match"
    }

    fn repr(&self) -> String {
        let (s, e) = self.span(0);
        format!(
            "<re.Match object; span=({s}, {e}), match={}>",
            crate::format::repr(&self.group(0, &Value::None))
        )
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "string" => Some(Value::Str(self.text.clone())),
            "lastindex" => Some(
                self.last_group()
                    .map_or(Value::None, |i| Value::Int(i as i64)),
            ),
            "lastgroup" => Some(
                self.last_group()
                    .and_then(|i| self.names[i].clone())
                    .map_or(Value::None, Value::Str),
            ),
            "re" => Pattern::new(&self.source.0, self.source.1)
                .ok()
                .map(|p| Value::Object(Rc::new(p))),
            _ => None,
        }
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(self.index(key).map(|i| self.group(i, &Value::None)))
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        let r = (|| match name {
            "group" => {
                if args.positional.is_empty() {
                    return Ok(self.group(0, &Value::None));
                }
                let groups = args
                    .positional
                    .iter()
                    .map(|g| self.index(g).map(|i| self.group(i, &Value::None)))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(if groups.len() == 1 {
                    groups.into_iter().next().unwrap_or_default()
                } else {
                    Value::tuple(groups)
                })
            }
            "groups" => {
                let a = bind(args, "groups", &["default"], 0)?;
                Ok(Value::tuple(
                    (1..self.spans.len())
                        .map(|i| self.group(i, &a[0]))
                        .collect(),
                ))
            }
            "groupdict" => {
                let a = bind(args, "groupdict", &["default"], 0)?;
                let mut d = Dict::default();
                for (i, n) in self.names.iter().enumerate() {
                    if let Some(n) = n {
                        d.insert(
                            Key::Str(n.clone()),
                            Value::Str(n.clone()),
                            self.group(i, &a[0]),
                        );
                    }
                }
                Ok(Value::dict(d))
            }
            "start" | "end" | "span" => {
                let a = bind(args, name, &["group"], 0)?;
                let i = if matches!(a[0], Value::None) {
                    0
                } else {
                    self.index(&a[0])?
                };
                let (s, e) = self.span(i);
                Ok(match name {
                    "start" => Value::Int(s),
                    "end" => Value::Int(e),
                    _ => Value::tuple(vec![Value::Int(s), Value::Int(e)]),
                })
            }
            _ => Err(NativeError::new(
                crate::value::ExcKind::AttributeError,
                format!("'re.Match' object has no attribute '{name}'"),
            )),
        })();
        Some(r)
    }

    fn truthy(&self) -> bool {
        true
    }

    fn has_method(&self, name: &str) -> bool {
        ["group", "groups", "groupdict", "start", "end", "span"].contains(&name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Pattern {
    fn to_match(&self, text: &Rc<str>, spans: Vec<Option<(usize, usize)>>) -> Value {
        Value::Object(Rc::new(Match {
            text: text.clone(),
            spans,
            names: self.names.clone(),
            source: (self.source.clone(), self.flags),
        }))
    }

    fn find_one(&self, text: &Rc<str>, mode: u8) -> Result<Value, NativeError> {
        let re = match mode {
            0 => &self.re,
            1 => self.anchored(false)?,
            _ => self.anchored(true)?,
        };
        let mut locs = re.capture_locations();
        Ok(match self.captures_at(re, &mut locs, text, 0) {
            Some(_) => self.to_match(text, (0..locs.len()).map(|i| locs.get(i)).collect()),
            None => Value::None,
        })
    }

    fn findall(&self, text: &str) -> Value {
        let groups = self.re.captures_len() - 1;
        let items = self
            .all(text, 0)
            .into_iter()
            .map(|spans| {
                let g = |i: usize| {
                    spans[i].map_or_else(|| str_value(""), |(s, e)| str_value(&text[s..e]))
                };
                match groups {
                    0 => g(0),
                    1 => g(1),
                    n => Value::tuple((1..=n).map(g).collect()),
                }
            })
            .collect();
        Value::list(items)
    }

    fn sub(
        &self,
        ctx: &mut CallCtx<'_>,
        repl: &Value,
        text: &Rc<str>,
        count: usize,
    ) -> Result<(String, usize), NativeError> {
        let template = match repl {
            Value::Str(s) => Some(parse_template(s, &self.names)?),
            _ => None,
        };
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let matches = self.all(text, count);
        let n = matches.len();
        for spans in matches {
            let (s, e) = spans[0].unwrap_or((0, 0));
            out.push_str(&text[last..s]);
            match &template {
                Some(parts) => {
                    for p in parts {
                        match p {
                            Piece::Text(t) => out.push_str(t),
                            Piece::Group(i) => {
                                if *i >= spans.len() {
                                    return Err(re_error(format!("invalid group reference {i}")));
                                }
                                if let Some((gs, ge)) = spans[*i] {
                                    out.push_str(&text[gs..ge]);
                                }
                            }
                        }
                    }
                }
                None => {
                    let m = self.to_match(text, spans.clone());
                    let r = ctx.call(repl, Args::new(vec![m]))?;
                    match r.as_str() {
                        Some(t) => out.push_str(t),
                        None => {
                            return Err(NativeError::type_error(format!(
                                "expected str instance, {} found",
                                r.type_name()
                            )));
                        }
                    }
                }
            }
            crate::ops::check_str_len(out.len(), ctx.limits())?;
            last = e;
        }
        out.push_str(&text[last..]);
        Ok((out, n))
    }

    fn split(&self, text: &str, maxsplit: usize) -> Value {
        let mut out = Vec::new();
        let mut last = 0;
        for spans in self.all(text, maxsplit) {
            let (s, e) = spans[0].unwrap_or((0, 0));
            out.push(str_value(&text[last..s]));
            for g in &spans[1..] {
                out.push(g.map_or(Value::None, |(a, b)| str_value(&text[a..b])));
            }
            last = e;
        }
        out.push(str_value(&text[last..]));
        Value::list(out)
    }
}

enum Piece {
    Text(String),
    Group(usize),
}

/// A replacement text: `\1`, `\g<1>`, `\g<name>`, escapes like `\n`.
fn parse_template(t: &str, names: &[Option<Rc<str>>]) -> Result<Vec<Piece>, NativeError> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            lit.push(c);
            continue;
        }
        let Some(n) = chars.next() else {
            return Err(re_error("bad escape (end of pattern)"));
        };
        let group = match n {
            'g' => {
                if chars.next() != Some('<') {
                    return Err(re_error("missing <"));
                }
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('>') => break,
                        Some(c) => name.push(c),
                        None => return Err(re_error("missing >, unterminated name")),
                    }
                }
                match name.parse::<usize>() {
                    Ok(i) => Some(i),
                    Err(_) => Some(
                        names
                            .iter()
                            .position(|x| x.as_deref() == Some(name.as_str()))
                            .ok_or_else(|| {
                                NativeError::index_error(format!("unknown group name '{name}'"))
                            })?,
                    ),
                }
            }
            '0'..='9' => {
                let mut num = n.to_digit(10).unwrap_or(0) as usize;
                if let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) {
                    chars.next();
                    num = num * 10 + d as usize;
                }
                Some(num)
            }
            'n' => {
                lit.push('\n');
                None
            }
            't' => {
                lit.push('\t');
                None
            }
            'r' => {
                lit.push('\r');
                None
            }
            '\\' => {
                lit.push('\\');
                None
            }
            c if c.is_ascii_alphabetic() => return Err(re_error(format!("bad escape \\{c}"))),
            c => {
                lit.push('\\');
                lit.push(c);
                None
            }
        };
        if let Some(g) = group {
            if !lit.is_empty() {
                parts.push(Piece::Text(std::mem::take(&mut lit)));
            }
            parts.push(Piece::Group(g));
        }
    }
    if !lit.is_empty() {
        parts.push(Piece::Text(lit));
    }
    Ok(parts)
}

impl NativeObject for Pattern {
    fn type_name(&self) -> &str {
        "re.Pattern"
    }

    fn repr(&self) -> String {
        let flags: Vec<&str> = [
            (IGNORECASE, "re.IGNORECASE"),
            (MULTILINE, "re.MULTILINE"),
            (DOTALL, "re.DOTALL"),
            (VERBOSE, "re.VERBOSE"),
        ]
        .into_iter()
        .filter(|(bit, _)| self.flags & bit != 0)
        .map(|(_, name)| name)
        .collect();
        format!(
            "re.compile({}{}{})",
            crate::format::repr(&Value::Str(self.source.clone())),
            if flags.is_empty() { "" } else { ", " },
            flags.join("|")
        )
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "pattern" => Some(Value::Str(self.source.clone())),
            "flags" => Some(Value::Int(self.flags | 32)),
            "groups" => Some(Value::Int(self.re.captures_len() as i64 - 1)),
            _ => None,
        }
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(call(self, ctx, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        [
            "search",
            "match",
            "fullmatch",
            "findall",
            "finditer",
            "sub",
            "subn",
            "split",
        ]
        .contains(&name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `pattern.name(args)`.
fn call(p: &Pattern, ctx: &mut CallCtx<'_>, name: &str, args: Args) -> Result<Value, NativeError> {
    match name {
        "search" | "match" | "fullmatch" => {
            let a = bind(args, name, &["string"], 1)?;
            let text = string_arg(&a[0])?;
            p.find_one(
                &text,
                match name {
                    "search" => 0,
                    "match" => 1,
                    _ => 2,
                },
            )
        }
        "findall" => {
            let a = bind(args, name, &["string"], 1)?;
            Ok(p.findall(&string_arg(&a[0])?))
        }
        "finditer" => {
            let a = bind(args, name, &["string"], 1)?;
            let text = string_arg(&a[0])?;
            let items = p
                .all(&text, 0)
                .into_iter()
                .map(|s| p.to_match(&text, s))
                .collect();
            Ok(Value::Iterator(Rc::new(std::cell::RefCell::new(
                crate::iter::ValueIter::seq(items, "callable_iterator"),
            ))))
        }
        "sub" | "subn" => {
            let a = bind(args, name, &["repl", "string", "count"], 2)?;
            let text = string_arg(&a[1])?;
            let count = if matches!(a[2], Value::None) {
                0
            } else {
                integer(&a[2], "")?.max(0) as usize
            };
            let (s, n) = p.sub(ctx, &a[0], &text, count)?;
            Ok(if name == "sub" {
                str_value(s)
            } else {
                Value::tuple(vec![str_value(s), Value::Int(n as i64)])
            })
        }
        "split" => {
            let a = bind(args, name, &["string", "maxsplit"], 1)?;
            let text = string_arg(&a[0])?;
            let max = if matches!(a[1], Value::None) {
                0
            } else {
                integer(&a[1], "")?.max(0) as usize
            };
            Ok(p.split(&text, max))
        }
        _ => Err(NativeError::new(
            crate::value::ExcKind::AttributeError,
            format!("'re.Pattern' object has no attribute '{name}'"),
        )),
    }
}

fn string_arg(v: &Value) -> Result<Rc<str>, NativeError> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(NativeError::type_error(format!(
            "expected string or bytes-like object, got '{}'",
            other.type_name()
        ))),
    }
}

/// The patterns last used as a text, the latest first: `re.search("a+", t)`
/// in a loop compiles `a+` once, as CPython does. Gone with the script's
/// modules.
#[derive(Default)]
struct Recent(RefCell<Vec<Rc<Pattern>>>);

impl Recent {
    /// Few: a script has a handful, and patterns built in a loop must not
    /// pile up (a compiled one can take some 100 KB).
    const MOST: usize = 32;

    fn get(&self, source: &str, flags: i64) -> Result<Rc<Pattern>, NativeError> {
        let mut recent = self.0.borrow_mut();
        let found = recent
            .iter()
            .position(|p| p.flags == flags && *p.source == *source);
        if let Some(i) = found {
            recent[..=i].rotate_right(1);
        } else {
            let new = Rc::new(Pattern::new(source, flags)?);
            recent.truncate(Self::MOST - 1);
            recent.insert(0, new);
        }
        Ok(recent[0].clone())
    }
}

/// The pattern argument: a text or a compiled pattern.
fn pattern_of(
    v: &Value,
    flags: &Value,
    recent: &Recent,
) -> Result<Rc<dyn NativeObject>, NativeError> {
    let flags = if matches!(flags, Value::None) {
        0
    } else {
        integer(flags, "")?
    };
    match v {
        Value::Object(o) if o.as_any().is::<Pattern>() => {
            if flags != 0 {
                return Err(NativeError::value_error(
                    "cannot process flags argument with a compiled pattern",
                ));
            }
            Ok(o.clone())
        }
        Value::Str(s) => Ok(recent.get(s, flags)?),
        other => Err(NativeError::type_error(format!(
            "first argument must be string or compiled pattern, not {}",
            other.type_name()
        ))),
    }
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("re");
    m.doc = "Regular expressions.".into();
    let recent = Rc::new(Recent::default());
    for (name, v) in [
        ("IGNORECASE", IGNORECASE),
        ("I", IGNORECASE),
        ("MULTILINE", MULTILINE),
        ("M", MULTILINE),
        ("DOTALL", DOTALL),
        ("S", DOTALL),
        ("VERBOSE", VERBOSE),
        ("X", VERBOSE),
    ] {
        m.constant(name, Value::Int(v));
    }
    m.function(
        "compile",
        Signature::new(vec![
            ParamSpec::required("pattern"),
            ParamSpec::optional("flags", "0"),
        ]),
        doc("A compiled pattern, to use many times.", "re"),
        {
            let recent = Rc::clone(&recent);
            move |_, args| {
                let a = bind(args, "compile", &["pattern", "flags"], 1)?;
                Ok(Value::Object(pattern_of(&a[0], &a[1], &recent)?))
            }
        },
    );
    let funcs: [(&'static str, &'static [&'static str], &str); 8] = [
        (
            "search",
            &["pattern", "string", "flags"],
            "The first match anywhere, or None.",
        ),
        (
            "match",
            &["pattern", "string", "flags"],
            "A match at the start, or None.",
        ),
        (
            "fullmatch",
            &["pattern", "string", "flags"],
            "A match of the whole text, or None.",
        ),
        (
            "findall",
            &["pattern", "string", "flags"],
            "Every match's text (or its groups).",
        ),
        (
            "finditer",
            &["pattern", "string", "flags"],
            "Every match, as match objects.",
        ),
        (
            "sub",
            &["pattern", "repl", "string", "count", "flags"],
            "The text with the matches replaced.",
        ),
        (
            "subn",
            &["pattern", "repl", "string", "count", "flags"],
            "The replaced text and how many were replaced.",
        ),
        (
            "split",
            &["pattern", "string", "maxsplit", "flags"],
            "The text cut at the matches.",
        ),
    ];
    for (name, params, summary) in funcs {
        let required = if matches!(name, "sub" | "subn") { 3 } else { 2 };
        let sig = Signature::new(
            params
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if i < required {
                        ParamSpec::required(p)
                    } else {
                        ParamSpec::optional(p, "0")
                    }
                })
                .collect(),
        );
        let recent = Rc::clone(&recent);
        m.function(name, sig, doc(summary, "re"), move |ctx, args| {
            let a = bind(args, name, params, required)?;
            let flags = a.last().cloned().unwrap_or_default();
            let p = pattern_of(&a[0], &flags, &recent)?;
            let Some(p) = p.as_any().downcast_ref::<Pattern>() else {
                return Err(NativeError::type_error("not a pattern"));
            };
            let rest: Vec<Value> = a[1..a.len() - 1].to_vec();
            call(p, ctx, name, Args::new(rest))
        });
    }
    m.function(
        "escape",
        Signature::new(vec![ParamSpec::required("pattern")]),
        doc("The text with every special character escaped.", "re"),
        |_, args| {
            let a = bind(args, "escape", &["pattern"], 1)?;
            let t = string_arg(&a[0])?;
            let mut out = String::with_capacity(t.len());
            for c in t.chars() {
                if "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(c) {
                    out.push('\\');
                }
                out.push(c);
            }
            Ok(str_value(out))
        },
    );
    m
}

/// A Python pattern as a `regex` (flags inline).
pub(crate) fn compile(pattern: &str) -> Result<regex::Regex, NativeError> {
    build(&translate(pattern, 0)?.pattern, 0)
}

/// `\1`, `\g<1>`, `\g<name>` → `${1}`, `${name}`; `$` → `$$`.
pub(crate) fn repl_to_rust(repl: &str) -> String {
    let mut out = String::with_capacity(repl.len());
    let mut chars = repl.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '$' => out.push_str("$$"),
            '\\' => match chars.next() {
                Some(d @ '0'..='9') => {
                    let mut num = d.to_string();
                    if let Some(e) = chars.peek().filter(|e| e.is_ascii_digit()).copied() {
                        chars.next();
                        num.push(e);
                    }
                    out.push_str(&format!("${{{num}}}"));
                }
                Some('g') if chars.peek() == Some(&'<') => {
                    chars.next();
                    let name: String = chars.by_ref().take_while(|c| *c != '>').collect();
                    out.push_str(&format!("${{{name}}}"));
                }
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_given_as_text_is_compiled_once_per_flags() {
        let recent = Recent::default();
        let a = recent.get("a+", 0).unwrap();
        let ignoring_case = recent.get("a+", IGNORECASE).unwrap();
        assert!(!Rc::ptr_eq(&a, &ignoring_case));
        assert!(Rc::ptr_eq(&a, &recent.get("a+", 0).unwrap()));
        assert!(recent.get("a(", 0).is_err());
        assert_eq!(recent.0.borrow().len(), 2, "a broken one isn't kept");

        // Patterns built in a loop push out the oldest, not the one in use.
        for i in 0..3 * Recent::MOST {
            recent.get(&format!("x{i}"), 0).unwrap();
            assert!(Rc::ptr_eq(&a, &recent.get("a+", 0).unwrap()));
        }
        assert_eq!(recent.0.borrow().len(), Recent::MOST);
        assert!(!Rc::ptr_eq(
            &ignoring_case,
            &recent.get("a+", IGNORECASE).unwrap()
        ));
    }

    #[test]
    fn python_replacements_become_rust_ones() {
        assert_eq!(repl_to_rust(r"\1-\12"), "${1}-${12}");
        assert_eq!(repl_to_rust(r"\g<name>\g<2>"), "${name}${2}");
        assert_eq!(repl_to_rust(r"$5 \n\t\\"), "$$5 \n\t\\");
        assert_eq!(repl_to_rust(r"\q\"), "\\q\\");
        assert_eq!(repl_to_rust(r"\gx"), "\\gx");
    }
}

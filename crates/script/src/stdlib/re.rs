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
use std::cell::OnceCell;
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
    /// Anchored at the start (`match`) and at both ends (`fullmatch`).
    at_start: OnceCell<regex::Regex>,
    whole: OnceCell<regex::Regex>,
}

fn re_error(message: impl std::fmt::Display) -> NativeError {
    NativeError::value_error(format!("re.error: {message}"))
}

/// Python pattern syntax to the `regex` crate's (`\Z` → `\z`), refusing
/// what has no equal.
fn translate(pattern: &str) -> Result<String, NativeError> {
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut chars = pattern.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(n) = chars.next() else {
                    return Err(re_error("bad escape (end of pattern)"));
                };
                match n {
                    'Z' if !in_class => out.push_str("\\z"),
                    '1'..='9' if !in_class => {
                        return Err(re_error(
                            "back references in a pattern (\\1) are not supported in internal scripts",
                        ));
                    }
                    _ => {
                        out.push('\\');
                        out.push(n);
                    }
                }
            }
            '[' if !in_class => {
                in_class = true;
                out.push(c);
                if chars.peek() == Some(&'^') {
                    out.push(chars.next().unwrap_or('^'));
                }
                if chars.peek() == Some(&']') {
                    chars.next();
                    out.push_str("\\]");
                }
            }
            ']' if in_class => {
                in_class = false;
                out.push(c);
            }
            '(' if !in_class && chars.peek() == Some(&'?') => {
                let rest: String = chars.clone().take(3).collect();
                if rest.starts_with("?=")
                    || rest.starts_with("?!")
                    || rest.starts_with("?<=")
                    || rest.starts_with("?<!")
                {
                    return Err(re_error(
                        "look-ahead and look-behind ((?=...), (?<=...)) are not supported in internal scripts",
                    ));
                }
                if rest.starts_with("?P=") {
                    return Err(re_error(
                        "back references in a pattern ((?P=name)) are not supported in internal scripts",
                    ));
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    Ok(out)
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
        let re = build(&translate(source)?, flags)?;
        Ok(Pattern {
            source: Rc::from(source),
            flags,
            re,
            at_start: OnceCell::new(),
            whole: OnceCell::new(),
        })
    }

    fn anchored(&self, whole: bool) -> Result<&regex::Regex, NativeError> {
        let cell = if whole { &self.whole } else { &self.at_start };
        if let Some(r) = cell.get() {
            return Ok(r);
        }
        let t = translate(&self.source)?;
        let p = if whole {
            format!("\\A(?:{t})\\z")
        } else {
            format!("\\A(?:{t})")
        };
        let r = build(&p, self.flags)?;
        Ok(cell.get_or_init(|| r))
    }

    fn group_names(&self) -> Vec<Option<Rc<str>>> {
        self.re.capture_names().map(|n| n.map(Rc::from)).collect()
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
            let Some(m) = self.re.captures_read_at(&mut locs, text, pos) else {
                break;
            };
            let (s, e) = (m.start(), m.end());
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
    names: Vec<Option<Rc<str>>>,
    pattern: Rc<str>,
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
                (1..self.spans.len())
                    .rev()
                    .find(|i| self.spans[*i].is_some())
                    .map_or(Value::None, |i| Value::Int(i as i64)),
            ),
            "re" => Some(str_value(&self.pattern)),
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

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Pattern {
    fn to_match(&self, text: &Rc<str>, spans: Vec<Option<(usize, usize)>>) -> Value {
        Value::Object(Rc::new(Match {
            text: text.clone(),
            spans,
            names: self.group_names(),
            pattern: self.source.clone(),
        }))
    }

    fn find_one(&self, text: &Rc<str>, mode: u8) -> Result<Value, NativeError> {
        let re = match mode {
            0 => &self.re,
            1 => self.anchored(false)?,
            _ => self.anchored(true)?,
        };
        let mut locs = re.capture_locations();
        Ok(match re.captures_read(&mut locs, text) {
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
            Value::Str(s) => Some(parse_template(s, &self.group_names())?),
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
        format!(
            "re.compile({})",
            crate::format::repr(&Value::Str(self.source.clone()))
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

/// The pattern argument: a text or a compiled pattern.
fn pattern_of(v: &Value, flags: &Value) -> Result<Rc<dyn NativeObject>, NativeError> {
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
        Value::Str(s) => Ok(Rc::new(Pattern::new(s, flags)?)),
        other => Err(NativeError::type_error(format!(
            "first argument must be string or compiled pattern, not {}",
            other.type_name()
        ))),
    }
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("re");
    m.doc = "Regular expressions.".into();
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
        |_, args| {
            let a = bind(args, "compile", &["pattern", "flags"], 1)?;
            Ok(Value::Object(pattern_of(&a[0], &a[1])?))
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
        m.function(name, sig, doc(summary, "re"), move |ctx, args| {
            let a = bind(args, name, params, required)?;
            let flags = a.last().cloned().unwrap_or_default();
            let p = pattern_of(&a[0], &flags)?;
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
                if c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii() {
                    out.push(c);
                } else {
                    out.push('\\');
                    out.push(c);
                }
            }
            Ok(str_value(out))
        },
    );
    m
}

/// A Python pattern as a `regex` (flags inline).
pub(crate) fn compile(pattern: &str) -> Result<regex::Regex, NativeError> {
    build(&translate(pattern)?, 0)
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

//! # methods
//!
//! The methods of the built-in types (`str`, `list`, `dict`, `set`,
//! `tuple`, `int`, `float`) with CPython's behaviour, including
//! `str.format`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::BinOp;
use crate::builtins::{bind, dict_update, int_arg, is_py_space, sort_values, take_kw};
use crate::format;
use crate::host::Args;
use crate::interp::{Interp, R, err, format_with, key_error, type_error, value_error};
use crate::memory;
use crate::ops;
use crate::value::{Dict, ExcKind, Set, Value, ViewKind};
use std::cell::RefCell;
use std::rc::Rc;

const STR: &[&str] = &[
    "capitalize",
    "casefold",
    "center",
    "count",
    "endswith",
    "expandtabs",
    "find",
    "format",
    "index",
    "isalnum",
    "isalpha",
    "isascii",
    "isdecimal",
    "isdigit",
    "isidentifier",
    "islower",
    "isnumeric",
    "isspace",
    "istitle",
    "isupper",
    "join",
    "ljust",
    "lower",
    "lstrip",
    "partition",
    "removeprefix",
    "removesuffix",
    "replace",
    "rfind",
    "rindex",
    "rjust",
    "rpartition",
    "rsplit",
    "rstrip",
    "split",
    "splitlines",
    "startswith",
    "strip",
    "swapcase",
    "title",
    "upper",
    "zfill",
];
const LIST: &[&str] = &[
    "append", "clear", "copy", "count", "extend", "index", "insert", "pop", "remove", "reverse",
    "sort",
];
const TUPLE: &[&str] = &["count", "index"];
const DICT: &[&str] = &[
    "clear",
    "copy",
    "get",
    "items",
    "keys",
    "pop",
    "popitem",
    "setdefault",
    "update",
    "values",
];
const SET: &[&str] = &[
    "add",
    "clear",
    "copy",
    "difference",
    "difference_update",
    "discard",
    "intersection",
    "intersection_update",
    "isdisjoint",
    "issubset",
    "issuperset",
    "pop",
    "remove",
    "symmetric_difference",
    "symmetric_difference_update",
    "union",
    "update",
];
const INT: &[&str] = &["bit_length", "is_integer"];
const FLOAT: &[&str] = &["is_integer"];

fn table(v: &Value) -> &'static [&'static str] {
    match v {
        Value::Str(_) => STR,
        Value::List(_) => LIST,
        Value::Tuple(_) => TUPLE,
        Value::Dict(_) => DICT,
        Value::Set(_) => SET,
        Value::Int(_) | Value::Bool(_) => INT,
        Value::Float(_) => FLOAT,
        _ => &[],
    }
}

/// `v` has a method `name`.
pub(crate) fn has(v: &Value, name: &str) -> bool {
    table(v).contains(&name)
}

/// Calls `recv.name(args)`.
pub(crate) fn call(it: &mut Interp, recv: &Value, name: &str, args: Args) -> R<Value> {
    if !has(recv, name) {
        return Err(err(
            ExcKind::AttributeError,
            format!("'{}' object has no attribute '{name}'", recv.type_name()),
        ));
    }
    match recv {
        Value::Str(s) => str_method(it, s, name, args),
        Value::List(l) => list_method(it, recv, l, name, args),
        Value::Tuple(t) => seq_method(t, name, args, |_| {
            "tuple.index(x): x not in tuple".to_string()
        }),
        Value::Dict(d) => dict_method(it, d, name, args),
        Value::Set(s) => set_method(it, s, name, args),
        Value::Int(_) | Value::Bool(_) => {
            bind(args, name, &[], 0)?;
            let i = recv.as_int().unwrap();
            Ok(match name {
                "bit_length" => Value::Int(64 - i.unsigned_abs().leading_zeros() as i64),
                _ => Value::Bool(true),
            })
        }
        Value::Float(f) => {
            bind(args, name, &[], 0)?;
            Ok(Value::Bool(f.is_finite() && f.fract() == 0.0))
        }
        _ => unreachable!("has() said yes"),
    }
}

/// `count(value)` and `index(value, start, stop)` of a list or tuple.
fn seq_method(
    items: &[Value],
    name: &str,
    args: Args,
    missing: impl Fn(&Value) -> String,
) -> R<Value> {
    if name == "count" {
        let a = bind(args, name, &["value"], 1)?;
        let x = a[0].as_ref().unwrap();
        let n = items.iter().filter(|v| v.is(x) || ops::eq(v, x)).count();
        return Ok(Value::Int(n as i64));
    }
    let a = bind(args, name, &["value", "start", "stop"], 1)?;
    let x = a[0].as_ref().unwrap();
    let start = a[1].as_ref().map(int_arg).transpose()?;
    let stop = a[2].as_ref().map(int_arg).transpose()?;
    let (from, _, count) = crate::interp::slice_indices(items.len(), start, stop, None)?;
    items
        .iter()
        .enumerate()
        .skip(from as usize)
        .take(count)
        .find(|(_, v)| v.is(x) || ops::eq(v, x))
        .map(|(i, _)| Value::Int(i as i64))
        .ok_or_else(|| value_error(missing(x)))
}

// ------------------------------------------------------------ str

fn str_arg(v: &Value, what: &str) -> R<Rc<str>> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(type_error(format!("{what}, not {}", other.type_name()))),
    }
}

fn opt_str(v: &Option<Value>, what: &str) -> R<Option<Rc<str>>> {
    match v {
        None | Some(Value::None) => Ok(None),
        Some(v) => str_arg(v, what).map(Some),
    }
}

/// Char offsets `start..end` of `s` (slice semantics) as byte offsets.
fn str_range(s: &str, start: &Option<Value>, end: &Option<Value>) -> R<(usize, usize)> {
    let get = |v: &Option<Value>| -> R<Option<i64>> {
        match v {
            None | Some(Value::None) => Ok(None),
            Some(v) => int_arg(v).map(Some),
        }
    };
    let n = s.chars().count() as i64;
    let adjust = |v: Option<i64>, default: i64| -> i64 {
        match v {
            None => default,
            Some(v) if v < 0 => (v + n).max(0),
            Some(v) => v.min(n),
        }
    };
    let a = adjust(get(start)?, 0);
    let b = adjust(get(end)?, n);
    let byte = |c: i64| s.char_indices().nth(c as usize).map_or(s.len(), |(i, _)| i);
    if s.is_ascii() {
        return Ok((a as usize, (b.max(a)) as usize));
    }
    Ok((byte(a), byte(b.max(a))))
}

fn char_count(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.chars().count()
    }
}

fn pad(s: &str, width: i64, fill: char, align: char) -> String {
    let n = char_count(s) as i64;
    if width <= n {
        return s.to_string();
    }
    let total = (width - n) as usize;
    let (left, right) = match align {
        '<' => (0, total),
        '>' => (total, 0),
        _ => {
            let left = total / 2 + (total & width as usize & 1);
            (left, total - left)
        }
    };
    let mut out = String::with_capacity(s.len() + total);
    out.extend(std::iter::repeat_n(fill, left));
    out.push_str(s);
    out.extend(std::iter::repeat_n(fill, right));
    out
}

fn fill_char(v: &Option<Value>) -> R<char> {
    match v {
        None => Ok(' '),
        Some(Value::Str(s)) if s.chars().count() == 1 => Ok(s.chars().next().unwrap()),
        Some(_) => Err(type_error(
            "The fill character must be exactly one character long",
        )),
    }
}

fn strip<'s>(s: &'s str, chars: Option<&str>, left: bool, right: bool) -> &'s str {
    let matches = |c: char| match chars {
        Some(cs) => cs.contains(c),
        None => is_py_space(c),
    };
    let mut r = s;
    if left {
        r = r.trim_start_matches(matches);
    }
    if right {
        r = r.trim_end_matches(matches);
    }
    r
}

fn split_whitespace(s: &str, maxsplit: i64, from_right: bool) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    if !from_right {
        let mut rest = s.trim_start_matches(is_py_space);
        while !rest.is_empty() {
            if maxsplit >= 0 && out.len() as i64 == maxsplit {
                out.push(Value::str(rest));
                return out;
            }
            let end = rest.find(is_py_space).unwrap_or(rest.len());
            out.push(Value::str(&rest[..end]));
            rest = rest[end..].trim_start_matches(is_py_space);
        }
        out
    } else {
        let mut rest = s.trim_end_matches(is_py_space);
        while !rest.is_empty() {
            if maxsplit >= 0 && out.len() as i64 == maxsplit {
                out.push(Value::str(rest));
                break;
            }
            let start = rest
                .rfind(is_py_space)
                .map_or(0, |i| i + rest[i..].chars().next().unwrap().len_utf8());
            out.push(Value::str(&rest[start..]));
            rest = rest[..start].trim_end_matches(is_py_space);
        }
        out.reverse();
        out
    }
}

fn split_sep(s: &str, sep: &str, maxsplit: i64, from_right: bool) -> Vec<Value> {
    if maxsplit < 0 {
        return s.split(sep).map(Value::str).collect();
    }
    let n = maxsplit as usize + 1;
    if from_right {
        let mut v: Vec<Value> = s.rsplitn(n, sep).map(Value::str).collect();
        v.reverse();
        v
    } else {
        s.splitn(n, sep).map(Value::str).collect()
    }
}

pub(crate) fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_cased = false;
    for c in s.chars() {
        if prev_cased {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        prev_cased = c.is_alphabetic();
    }
    out
}

fn str_method(it: &mut Interp, s: &Rc<str>, name: &str, args: Args) -> R<Value> {
    let text = |v: String| Value::str(&v);
    match name {
        "upper" | "lower" | "casefold" | "swapcase" | "title" | "capitalize" => {
            bind(args, name, &[], 0)?;
            Ok(text(match name {
                "upper" => s.to_uppercase(),
                "lower" => s.to_lowercase(),
                // The letters whose folded form is not the lower-case one.
                "casefold" => s.to_lowercase().replace('ß', "ss").replace('ς', "σ"),
                "swapcase" => s
                    .chars()
                    .flat_map(|c| -> Vec<char> {
                        if c.is_uppercase() {
                            c.to_lowercase().collect()
                        } else {
                            c.to_uppercase().collect()
                        }
                    })
                    .collect(),
                "title" => title(s),
                _ => {
                    let mut chars = s.chars();
                    match chars.next() {
                        Some(c) => c
                            .to_uppercase()
                            .chain(chars.as_str().to_lowercase().chars())
                            .collect(),
                        None => String::new(),
                    }
                }
            }))
        }
        "expandtabs" => {
            let a = bind(args, name, &["tabsize"], 0)?;
            let size = a[0].as_ref().map(int_arg).transpose()?.unwrap_or(8).max(0) as usize;
            ops::check_str_len(
                s.len()
                    .saturating_add(s.matches('\t').count().saturating_mul(size)),
                &it.limits,
            )?;
            let mut out = String::with_capacity(s.len());
            let mut column = 0;
            for c in s.chars() {
                match c {
                    '\t' => {
                        let n = if size == 0 { 0 } else { size - column % size };
                        out.extend(std::iter::repeat_n(' ', n));
                        column += n;
                    }
                    _ => {
                        out.push(c);
                        column = if matches!(c, '\n' | '\r') {
                            0
                        } else {
                            column + 1
                        };
                    }
                }
            }
            Ok(text(out))
        }
        "isalnum" | "isalpha" | "isascii" | "isdecimal" | "isdigit" | "isnumeric" | "isspace"
        | "islower" | "isupper" | "istitle" | "isidentifier" => {
            bind(args, name, &[], 0)?;
            let all = |f: fn(char) -> bool| !s.is_empty() && s.chars().all(f);
            Ok(Value::Bool(match name {
                "isalnum" => all(char::is_alphanumeric),
                "isalpha" => all(char::is_alphabetic),
                "isascii" => s.is_ascii(),
                "isdecimal" | "isdigit" => all(|c| c.is_ascii_digit()),
                "isnumeric" => all(char::is_numeric),
                "isspace" => all(is_py_space),
                "islower" => {
                    s.chars().any(char::is_lowercase) && !s.chars().any(char::is_uppercase)
                }
                "isupper" => {
                    s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase)
                }
                "istitle" => !s.is_empty() && title(s) == **s && s.chars().any(char::is_alphabetic),
                _ => {
                    let mut c = s.chars();
                    c.next().is_some_and(|f| f == '_' || f.is_alphabetic())
                        && c.all(|x| x == '_' || x.is_alphanumeric())
                }
            }))
        }
        "strip" | "lstrip" | "rstrip" => {
            let a = bind(args, name, &["chars"], 0)?;
            let chars = opt_str(&a[0], &format!("{name} arg must be None or str"))?;
            let r = strip(s, chars.as_deref(), name != "rstrip", name != "lstrip");
            Ok(if r.len() == s.len() {
                Value::Str(s.clone())
            } else {
                Value::str(r)
            })
        }
        "split" | "rsplit" => {
            let a = bind(args, name, &["sep", "maxsplit"], 0)?;
            let sep = opt_str(&a[0], "must be str or None")?;
            let max = match &a[1] {
                Some(v) => int_arg(v)?,
                None => -1,
            };
            let parts = match sep {
                None => split_whitespace(s, max, name == "rsplit"),
                Some(sep) if sep.is_empty() => return Err(value_error("empty separator")),
                Some(sep) => split_sep(s, &sep, max, name == "rsplit"),
            };
            Ok(Value::list(parts))
        }
        "splitlines" => {
            let a = bind(args, name, &["keepends"], 0)?;
            let keep = a[0].as_ref().is_some_and(Value::truthy);
            let mut out = Vec::new();
            let mut start = 0;
            let b = s.as_bytes();
            let mut i = 0;
            while i < b.len() {
                let (is_break, len) = match b[i] {
                    b'\r' if b.get(i + 1) == Some(&b'\n') => (true, 2),
                    b'\n' | b'\r' | 0x0b | 0x0c | 0x1c..=0x1e => (true, 1),
                    _ => (false, 1),
                };
                if is_break {
                    let end = if keep { i + len } else { i };
                    out.push(Value::str(&s[start..end]));
                    start = i + len;
                }
                i += len;
            }
            if start < s.len() {
                out.push(Value::str(&s[start..]));
            }
            Ok(Value::list(out))
        }
        "join" => {
            let a = bind(args, name, &["iterable"], 1)?;
            let items = it.collect(a[0].as_ref().unwrap())?;
            let mut out = String::new();
            for (n, v) in items.iter().enumerate() {
                let Value::Str(x) = v else {
                    return Err(type_error(format!(
                        "sequence item {n}: expected str instance, {} found",
                        v.type_name()
                    )));
                };
                if n > 0 {
                    out.push_str(s);
                }
                out.push_str(x);
                ops::check_str_len(out.len(), &it.limits)?;
            }
            Ok(text(out))
        }
        "replace" => {
            let a = bind(args, name, &["old", "new", "count"], 2)?;
            let old = str_arg(a[0].as_ref().unwrap(), "replace() argument 1 must be str")?;
            let new = str_arg(a[1].as_ref().unwrap(), "replace() argument 2 must be str")?;
            let count = match &a[2] {
                Some(v) => int_arg(v)?,
                None => -1,
            };
            // Checked first: `new` in every place can be far too much.
            let places = if old.is_empty() {
                s.chars().count() + 1
            } else {
                s.matches(&*old).count()
            };
            let places = usize::try_from(count).map_or(places, |c| places.min(c));
            let len =
                (s.len() - places * old.len()).saturating_add(places.saturating_mul(new.len()));
            ops::check_str_len(len, &it.limits)?;
            let r = if old.is_empty() {
                let mut out = String::new();
                let mut n = 0;
                for c in s.chars() {
                    if count < 0 || n < count {
                        out.push_str(&new);
                        n += 1;
                    }
                    out.push(c);
                }
                if count < 0 || n < count {
                    out.push_str(&new);
                }
                out
            } else if count < 0 {
                s.replace(&*old, &new)
            } else {
                s.replacen(&*old, &new, count as usize)
            };
            Ok(text(r))
        }
        "startswith" | "endswith" => {
            let a = bind(args, name, &["prefix", "start", "end"], 1)?;
            let (x, y) = str_range(s, &a[1], &a[2])?;
            let part = &s[x..y];
            let test = |p: &str| {
                if name == "startswith" {
                    part.starts_with(p)
                } else {
                    part.ends_with(p)
                }
            };
            match a[0].as_ref().unwrap() {
                Value::Str(p) => Ok(Value::Bool(test(p))),
                Value::Tuple(ps) => {
                    for p in ps.iter() {
                        if test(&str_arg(
                            p,
                            &format!("tuple for {name} must only contain str"),
                        )?) {
                            return Ok(Value::Bool(true));
                        }
                    }
                    Ok(Value::Bool(false))
                }
                other => Err(type_error(format!(
                    "{name} first arg must be str or a tuple of str, not {}",
                    other.type_name()
                ))),
            }
        }
        "find" | "rfind" | "index" | "rindex" | "count" => {
            let a = bind(args, name, &["sub", "start", "end"], 1)?;
            let sub = str_arg(
                a[0].as_ref().unwrap(),
                &format!("{name}() argument 1 must be str"),
            )?;
            let (x, y) = str_range(s, &a[1], &a[2])?;
            let part = &s[x..y];
            if name == "count" {
                let n = if sub.is_empty() {
                    char_count(part) + 1
                } else {
                    part.matches(&*sub).count()
                };
                return Ok(Value::Int(n as i64));
            }
            let found = if name.starts_with('r') {
                part.rfind(&*sub)
            } else {
                part.find(&*sub)
            };
            match found {
                Some(b) => Ok(Value::Int(char_count(&s[..x + b]) as i64)),
                None if name.ends_with("find") => Ok(Value::Int(-1)),
                None => Err(value_error("substring not found")),
            }
        }
        "center" | "ljust" | "rjust" => {
            let a = bind(args, name, &["width", "fillchar"], 1)?;
            let w = int_arg(a[0].as_ref().unwrap())?;
            ops::check_str_len(w.max(0) as usize, &it.limits)?;
            let fill = fill_char(&a[1])?;
            let align = match name {
                "center" => '^',
                "ljust" => '<',
                _ => '>',
            };
            Ok(text(pad(s, w, fill, align)))
        }
        "zfill" => {
            let a = bind(args, name, &["width"], 1)?;
            let w = int_arg(a[0].as_ref().unwrap())?;
            ops::check_str_len(w.max(0) as usize, &it.limits)?;
            let n = char_count(s) as i64;
            if w <= n {
                return Ok(Value::Str(s.clone()));
            }
            let zeros = "0".repeat((w - n) as usize);
            Ok(text(match s.chars().next() {
                Some(c @ ('+' | '-')) => format!("{c}{zeros}{}", &s[1..]),
                _ => format!("{zeros}{s}"),
            }))
        }
        "partition" | "rpartition" => {
            let a = bind(args, name, &["sep"], 1)?;
            let sep = str_arg(a[0].as_ref().unwrap(), "must be str")?;
            if sep.is_empty() {
                return Err(value_error("empty separator"));
            }
            let found = if name == "partition" {
                s.find(&*sep)
            } else {
                s.rfind(&*sep)
            };
            Ok(Value::tuple(match found {
                Some(i) => vec![
                    Value::str(&s[..i]),
                    Value::Str(sep.clone()),
                    Value::str(&s[i + sep.len()..]),
                ],
                None if name == "partition" => {
                    vec![Value::Str(s.clone()), Value::str(""), Value::str("")]
                }
                None => vec![Value::str(""), Value::str(""), Value::Str(s.clone())],
            }))
        }
        "removeprefix" | "removesuffix" => {
            let a = bind(args, name, &["fix"], 1)?;
            let fix = str_arg(
                a[0].as_ref().unwrap(),
                &format!("{name}() argument must be str"),
            )?;
            let r = if name == "removeprefix" {
                s.strip_prefix(&*fix)
            } else {
                s.strip_suffix(&*fix)
            };
            Ok(r.map_or_else(|| Value::Str(s.clone()), Value::str))
        }
        "format" => Ok(text(str_format(s, &args)?)),
        _ => unreachable!("str.{name}"),
    }
}

// ------------------------------------------------------------ str.format

fn format_field(name: &str, args: &Args, auto: &mut Option<usize>) -> R<Value> {
    let end = name.find(['.', '[']).unwrap_or(name.len());
    let (first, mut rest) = name.split_at(end);
    let mut v = if first.is_empty() {
        let Some(n) = auto else {
            return Err(value_error(
                "cannot switch from manual field specification to automatic field numbering",
            ));
        };
        let i = *n;
        *n += 1;
        args.positional.get(i).cloned().ok_or_else(|| {
            err(
                ExcKind::IndexError,
                format!("Replacement index {i} out of range for positional args tuple"),
            )
        })?
    } else if let Ok(i) = first.parse::<usize>() {
        if auto.is_some_and(|n| n > 0) {
            return Err(value_error(
                "cannot switch from automatic field numbering to manual field specification",
            ));
        }
        *auto = None;
        args.positional.get(i).cloned().ok_or_else(|| {
            err(
                ExcKind::IndexError,
                format!("Replacement index {i} out of range for positional args tuple"),
            )
        })?
    } else {
        args.keywords
            .iter()
            .find(|(k, _)| &**k == first)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| key_error(Value::str(first)))?
    };
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('[') {
            let close = r
                .find(']')
                .ok_or_else(|| value_error("Missing ']' in format string"))?;
            let key = &r[..close];
            // Only digits are an index: `{0[-1]}` looks up the text "-1".
            let digits = !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit());
            let k = match key.parse::<i64>() {
                Ok(i) if digits => Value::Int(i),
                _ => Value::str(key),
            };
            v = match &v {
                Value::Dict(d) => {
                    let found = d.borrow().get(&ops::key_of(&k)?).cloned();
                    found.ok_or_else(|| key_error(k))?
                }
                Value::List(_) | Value::Tuple(_) | Value::Str(_) => {
                    let Value::Int(i) = k else {
                        return Err(type_error(format!(
                            "{} indices must be integers or slices, not str",
                            v.type_name()
                        )));
                    };
                    let items: Vec<Value> = match &v {
                        Value::List(l) => l.borrow().clone(),
                        Value::Tuple(t) => t.to_vec(),
                        Value::Str(s) => s
                            .chars()
                            .map(|c| Value::str(c.encode_utf8(&mut [0; 4])))
                            .collect(),
                        _ => unreachable!(),
                    };
                    items.get(i as usize).cloned().ok_or_else(|| {
                        err(
                            ExcKind::IndexError,
                            format!("{} index out of range", v.type_name()),
                        )
                    })?
                }
                other => {
                    return Err(type_error(format!(
                        "'{}' object is not subscriptable",
                        other.type_name()
                    )));
                }
            };
            rest = &r[close + 1..];
        } else {
            return Err(value_error(
                "attribute access in format fields is not supported internally",
            ));
        }
    }
    Ok(v)
}

/// `template.format(*args, **kwargs)`.
pub(crate) fn str_format(template: &str, args: &Args) -> R<String> {
    let mut auto = Some(0usize);
    format_inner(template, args, &mut auto, 0)
}

fn format_inner(template: &str, args: &Args, auto: &mut Option<usize>, depth: u32) -> R<String> {
    if depth > 1 {
        return Err(value_error("Max string recursion exceeded"));
    }
    let mut out = String::with_capacity(template.len());
    let mut chars = template.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '{' if chars.peek().map(|p| p.1) == Some('{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek().map(|p| p.1) == Some('}') => {
                chars.next();
                out.push('}');
            }
            '}' => return Err(value_error("Single '}' encountered in format string")),
            '{' => {
                // The field runs to the matching '}' (nested braces in the spec).
                let mut level = 1;
                let mut end = None;
                for (j, d) in chars.by_ref() {
                    match d {
                        '{' => level += 1,
                        '}' => {
                            level -= 1;
                            if level == 0 {
                                end = Some(j);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let Some(end) = end else {
                    return Err(value_error("Single '{' encountered in format string"));
                };
                let field = &template[i + 1..end];
                let (head, spec) = match field.find(':') {
                    Some(k) if !field[..k].contains('[') || field[..k].contains(']') => {
                        (&field[..k], &field[k + 1..])
                    }
                    _ => (field, ""),
                };
                let (fname, conv) = match head.rfind('!') {
                    Some(k) => (&head[..k], Some(&head[k + 1..])),
                    None => (head, None),
                };
                let v = format_field(fname, args, auto)?;
                let v = match conv {
                    None => v,
                    Some("r") => Value::str(&format::repr(&v)),
                    Some("s") => Value::str(&format::to_str(&v)),
                    Some("a") => Value::str(&crate::interp::ascii(&format::repr(&v))),
                    Some(other) => {
                        return Err(value_error(format!(
                            "Unknown conversion specifier {}",
                            other.chars().next().unwrap_or(' ')
                        )));
                    }
                };
                let spec = if spec.contains('{') {
                    format_inner(spec, args, auto, depth + 1)?
                } else {
                    spec.to_string()
                };
                out.push_str(&format_with(&v, &spec)?);
            }
            _ => out.push(c),
        }
    }
    Ok(out)
}

// ------------------------------------------------------------ list

fn list_method(
    it: &mut Interp,
    recv: &Value,
    l: &Rc<RefCell<Vec<Value>>>,
    name: &str,
    mut args: Args,
) -> R<Value> {
    match name {
        "append" => {
            let a = bind(args, name, &["object"], 1)?;
            let mut l = l.borrow_mut();
            l.push(a.into_iter().next().unwrap().unwrap());
            if l.len() > it.limits.max_collection_len {
                ops::check_len(l.len(), &it.limits)?;
            }
            Ok(Value::None)
        }
        "extend" => {
            let a = bind(args, name, &["iterable"], 1)?;
            let items = it.collect(a[0].as_ref().unwrap())?;
            let mut l = l.borrow_mut();
            ops::check_len(l.len() + items.len(), &it.limits)?;
            memory::items(items.len());
            l.extend(items);
            Ok(Value::None)
        }
        "insert" => {
            if args.positional.len() != 2 {
                return Err(type_error(format!(
                    "insert expected 2 arguments, got {}",
                    args.positional.len()
                )));
            }
            let i = int_arg(&args.positional[0])?;
            let v = args.positional.pop().unwrap();
            let mut l = l.borrow_mut();
            let n = l.len() as i64;
            let at = if i < 0 { (i + n).max(0) } else { i.min(n) };
            l.insert(at as usize, v);
            ops::check_len(l.len(), &it.limits)?;
            Ok(Value::None)
        }
        "pop" => {
            let a = bind(args, name, &["index"], 0)?;
            let mut l = l.borrow_mut();
            if l.is_empty() {
                return Err(err(ExcKind::IndexError, "pop from empty list"));
            }
            let n = l.len() as i64;
            let i = match &a[0] {
                Some(v) => int_arg(v)?,
                None => -1,
            };
            let k = if i < 0 { i + n } else { i };
            if k < 0 || k >= n {
                return Err(err(ExcKind::IndexError, "pop index out of range"));
            }
            Ok(l.remove(k as usize))
        }
        "remove" => {
            let a = bind(args, name, &["value"], 1)?;
            let x = a[0].as_ref().unwrap();
            let pos = l.borrow().iter().position(|v| v.is(x) || ops::eq(v, x));
            match pos {
                Some(i) => {
                    l.borrow_mut().remove(i);
                    Ok(Value::None)
                }
                None => Err(value_error("list.remove(x): x not in list")),
            }
        }
        "index" | "count" => {
            let items = l.borrow().clone();
            seq_method(&items, name, args, |x| {
                format!("{} is not in list", format::repr(x))
            })
        }
        "reverse" => {
            bind(args, name, &[], 0)?;
            l.borrow_mut().reverse();
            Ok(Value::None)
        }
        "clear" => {
            bind(args, name, &[], 0)?;
            l.borrow_mut().clear();
            Ok(Value::None)
        }
        "copy" => {
            bind(args, name, &[], 0)?;
            Ok(Value::list(l.borrow().clone()))
        }
        "sort" => {
            let key = take_kw(&mut args, "key");
            let reverse = take_kw(&mut args, "reverse").is_some_and(|r| r.truthy());
            bind(args, name, &[], 0)?;
            let items = std::mem::take(&mut *l.borrow_mut());
            match sort_values(it, items.clone(), key.as_ref(), reverse) {
                Ok(sorted) => {
                    *l.borrow_mut() = sorted;
                    Ok(Value::None)
                }
                Err(e) => {
                    *l.borrow_mut() = items;
                    Err(e)
                }
            }
        }
        _ => {
            let _ = recv;
            unreachable!("list.{name}")
        }
    }
}

// ------------------------------------------------------------ dict

fn dict_method(it: &mut Interp, d: &Rc<RefCell<Dict>>, name: &str, mut args: Args) -> R<Value> {
    let view = |k: ViewKind| Value::DictView(Rc::new((k, d.clone())));
    match name {
        "keys" | "values" | "items" => {
            bind(args, name, &[], 0)?;
            Ok(view(match name {
                "keys" => ViewKind::Keys,
                "values" => ViewKind::Values,
                _ => ViewKind::Items,
            }))
        }
        "get" => {
            let a = bind(args, name, &["key", "default"], 1)?;
            let k = ops::key_of(a[0].as_ref().unwrap())?;
            let found = d.borrow().get(&k).cloned();
            Ok(found.or_else(|| a[1].clone()).unwrap_or(Value::None))
        }
        "pop" => {
            let a = bind(args, name, &["key", "default"], 1)?;
            let key = a[0].clone().unwrap();
            let removed = d.borrow_mut().remove(&ops::key_of(&key)?);
            match (removed, &a[1]) {
                (Some((_, v)), _) => Ok(v),
                (None, Some(def)) => Ok(def.clone()),
                (None, None) => Err(key_error(key)),
            }
        }
        "popitem" => {
            bind(args, name, &[], 0)?;
            let last = d.borrow_mut().map.pop();
            match last {
                Some((_, (k, v))) => Ok(Value::tuple(vec![k, v])),
                None => Err(key_error(Value::str("popitem(): dictionary is empty"))),
            }
        }
        "setdefault" => {
            let a = bind(args, name, &["key", "default"], 1)?;
            let key = a[0].clone().unwrap();
            let k = ops::key_of(&key)?;
            let mut d = d.borrow_mut();
            if let Some(v) = d.get(&k) {
                return Ok(v.clone());
            }
            let v = a[1].clone().unwrap_or(Value::None);
            d.insert(k, key, v.clone());
            Ok(v)
        }
        "update" => {
            let keywords = std::mem::take(&mut args.keywords);
            let a = bind(args, name, &["other"], 0)?;
            let mut tmp = d.borrow().clone();
            if let Some(src) = &a[0] {
                dict_update(it, &mut tmp, src)?;
            }
            for (k, v) in keywords {
                tmp.insert(crate::value::Key::Str(k.clone()), Value::Str(k), v);
            }
            ops::check_len(tmp.len(), &it.limits)?;
            memory::entries(tmp.len() - d.borrow().len());
            *d.borrow_mut() = tmp;
            Ok(Value::None)
        }
        "copy" => {
            bind(args, name, &[], 0)?;
            Ok(Value::dict(d.borrow().clone()))
        }
        "clear" => {
            bind(args, name, &[], 0)?;
            d.borrow_mut().map.clear();
            Ok(Value::None)
        }
        _ => unreachable!("dict.{name}"),
    }
}

// ------------------------------------------------------------ set

fn to_set(it: &mut Interp, v: &Value) -> R<Set> {
    if let Some(s) = ops::set_of(v) {
        return Ok(s);
    }
    let mut s = Set::default();
    for x in it.collect(v)? {
        s.insert(ops::key_of(&x)?, x);
    }
    Ok(s)
}

fn set_method(it: &mut Interp, s: &Rc<RefCell<Set>>, name: &str, args: Args) -> R<Value> {
    let new = Value::set;
    match name {
        "add" => {
            let a = bind(args, name, &["elem"], 1)?;
            let v = a[0].clone().unwrap();
            let mut set = s.borrow_mut();
            set.insert(ops::key_of(&v)?, v);
            if set.len() > it.limits.max_collection_len {
                ops::check_len(set.len(), &it.limits)?;
            }
            Ok(Value::None)
        }
        "remove" | "discard" => {
            let a = bind(args, name, &["elem"], 1)?;
            let v = a[0].clone().unwrap();
            let removed = s.borrow_mut().remove(&ops::key_of(&v)?);
            if removed.is_none() && name == "remove" {
                return Err(key_error(v));
            }
            Ok(Value::None)
        }
        "pop" => {
            bind(args, name, &[], 0)?;
            let first = s.borrow_mut().map.shift_remove_index(0);
            first
                .map(|(_, v)| v)
                .ok_or_else(|| key_error(Value::str("pop from an empty set")))
        }
        "clear" => {
            bind(args, name, &[], 0)?;
            s.borrow_mut().map.clear();
            Ok(Value::None)
        }
        "copy" => {
            bind(args, name, &[], 0)?;
            Ok(new(s.borrow().clone()))
        }
        "union"
        | "intersection"
        | "difference"
        | "symmetric_difference"
        | "update"
        | "intersection_update"
        | "difference_update"
        | "symmetric_difference_update" => {
            if !args.keywords.is_empty() {
                return Err(type_error(format!(
                    "set.{name}() takes no keyword arguments"
                )));
            }
            let op = match name {
                "union" | "update" => BinOp::BitOr,
                "intersection" | "intersection_update" => BinOp::BitAnd,
                "difference" | "difference_update" => BinOp::Sub,
                _ => BinOp::BitXor,
            };
            let mut acc = s.borrow().clone();
            for other in &args.positional {
                let o = to_set(it, other)?;
                acc = ops::set_op(op, &acc, &o);
            }
            if name.ends_with("update") {
                ops::check_len(acc.len(), &it.limits)?;
                memory::entries(acc.len().saturating_sub(s.borrow().len()));
                *s.borrow_mut() = acc;
                Ok(Value::None)
            } else {
                Ok(new(acc))
            }
        }
        "issubset" | "issuperset" | "isdisjoint" => {
            let a = bind(args, name, &["other"], 1)?;
            let o = to_set(it, a[0].as_ref().unwrap())?;
            let me = s.borrow();
            Ok(Value::Bool(match name {
                "issubset" => me.map.keys().all(|k| o.contains(k)),
                "issuperset" => o.map.keys().all(|k| me.contains(k)),
                _ => !me.map.keys().any(|k| o.contains(k)),
            }))
        }
        _ => unreachable!("set.{name}"),
    }
}

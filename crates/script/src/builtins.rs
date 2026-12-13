//! # builtins
//!
//! The built-in names: types (`int`, `list`, ... - callable as
//! constructors and usable with `isinstance`), the exception classes and
//! the built-in functions, with CPython's behaviour and messages.
//!
//! Absent on purpose (the sandbox): `open`, `input`, `eval`, `exec`,
//! `compile`, `__import__`, `globals`, `locals`, `vars`, `getattr`,
//! `setattr`, `id`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::{BinOp, CmpOp};
use crate::format;
use crate::host::Args;
use crate::interp::{Flow, Interp, R, err, format_with, is_instance, type_error, value_error};
use crate::iter::{ValueIter, range_len};
use crate::memory;
use crate::ops;
use crate::value::{Dict, ExcKind, ExcValue, Key, Set, Ty, Value};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

/// Every built-in name; the index is the `Res::Builtin` slot.
pub const NAMES: &[&str] = &[
    // types (TYPES)
    "bool",
    "int",
    "float",
    "str",
    "list",
    "tuple",
    "dict",
    "set",
    "range",
    "type",
    // exception classes (ExcKind::ALL)
    "Exception",
    "ArithmeticError",
    "ZeroDivisionError",
    "OverflowError",
    "LookupError",
    "IndexError",
    "KeyError",
    "ValueError",
    "TypeError",
    "NameError",
    "UnboundLocalError",
    "AttributeError",
    "RuntimeError",
    "NotImplementedError",
    "RecursionError",
    "AssertionError",
    "StopIteration",
    "OSError",
    "FileNotFoundError",
    "PermissionError",
    "ImportError",
    "ModuleNotFoundError",
    // functions (FUNCTIONS)
    "print",
    "len",
    "abs",
    "min",
    "max",
    "sum",
    "round",
    "sorted",
    "reversed",
    "enumerate",
    "zip",
    "map",
    "filter",
    "any",
    "all",
    "isinstance",
    "divmod",
    "pow",
    "hex",
    "oct",
    "bin",
    "chr",
    "ord",
    "repr",
    "ascii",
    "iter",
    "next",
    "format",
    "callable",
    "hash",
];

const TYPES: [Ty; 10] = [
    Ty::Bool,
    Ty::Int,
    Ty::Float,
    Ty::Str,
    Ty::List,
    Ty::Tuple,
    Ty::Dict,
    Ty::Set,
    Ty::Range,
    Ty::Type,
];

const FIRST_EXC: usize = TYPES.len();
const FIRST_FN: usize = FIRST_EXC + ExcKind::ALL.len();

/// The slot of a built-in name.
pub fn index(name: &str) -> Option<u32> {
    NAMES.iter().position(|n| *n == name).map(|i| i as u32)
}

/// The value of a built-in slot.
pub fn value(i: u32) -> Value {
    let i = i as usize;
    if i < FIRST_EXC {
        Value::Type(Rc::new(TYPES[i].clone()))
    } else if i < FIRST_FN {
        Value::Type(Rc::new(Ty::Exc(ExcKind::ALL[i - FIRST_EXC])))
    } else {
        Value::Builtin(i as u32)
    }
}

// ------------------------------------------------------------ argument helpers

/// Binds `args` to `params` (positional, then by name); the first
/// `required` must be given.
pub(crate) fn bind(
    args: Args,
    fname: &str,
    params: &[&str],
    required: usize,
) -> R<Vec<Option<Value>>> {
    let mut out: Vec<Option<Value>> = vec![None; params.len()];
    let given = args.positional.len();
    if given > params.len() {
        return Err(type_error(if params.len() == 1 && required == 1 {
            format!("{fname}() takes exactly one argument ({given} given)")
        } else if params.is_empty() {
            format!("{fname}() takes no arguments ({given} given)")
        } else {
            format!(
                "{fname}() takes at most {} arguments ({given} given)",
                params.len()
            )
        }));
    }
    for (i, v) in args.positional.into_iter().enumerate() {
        out[i] = Some(v);
    }
    for (k, v) in args.keywords {
        match params.iter().position(|p| **p == *k) {
            Some(i) if out[i].is_none() => out[i] = Some(v),
            Some(_) => {
                return Err(type_error(format!(
                    "argument for {fname}() given by name ('{k}') and position"
                )));
            }
            None => {
                return Err(type_error(format!(
                    "{fname}() got an unexpected keyword argument '{k}'"
                )));
            }
        }
    }
    if let Some(i) = out[..required].iter().position(|v| v.is_none()) {
        let n = out[..required].iter().filter(|v| v.is_some()).count();
        return Err(type_error(if required == 1 && params.len() == 1 {
            format!("{fname}() takes exactly one argument ({n} given)")
        } else {
            format!(
                "{fname}() missing required argument '{}' (pos {})",
                params[i],
                i + 1
            )
        }));
    }
    Ok(out)
}

/// Removes keyword `name` from `args`.
pub(crate) fn take_kw(args: &mut Args, name: &str) -> Option<Value> {
    let i = args.keywords.iter().position(|(k, _)| &**k == name)?;
    Some(args.keywords.remove(i).1)
}

fn no_keywords(args: &Args, fname: &str) -> R<()> {
    match args.keywords.first() {
        Some((k, _)) => Err(type_error(format!(
            "{fname}() got an unexpected keyword argument '{k}'"
        ))),
        None => Ok(()),
    }
}

pub(crate) fn int_arg(v: &Value) -> R<i64> {
    v.as_int().ok_or_else(|| {
        type_error(format!(
            "'{}' object cannot be interpreted as an integer",
            v.type_name()
        ))
    })
}

/// `zip(..., strict=True)`: all must be equally long. They are read before the
/// first pair, so the error comes at the call.
fn strict_zip(it: &mut Interp, of: &[Value]) -> R<Value> {
    let columns: Vec<Vec<Value>> = of.iter().map(|v| it.collect(v)).collect::<R<_>>()?;
    let rows = columns.first().map_or(0, Vec::len);
    for (i, c) in columns.iter().enumerate() {
        if c.len() != rows {
            let than = if i == 1 {
                "argument 1".to_string()
            } else {
                format!("arguments 1-{i}")
            };
            return Err(value_error(format!(
                "zip() argument {} is {} than {than}",
                i + 1,
                if c.len() < rows { "shorter" } else { "longer" }
            )));
        }
    }
    let rows: Vec<Value> = (0..rows)
        .map(|r| Value::tuple(columns.iter().map(|c| c[r].clone()).collect()))
        .collect();
    Ok(Value::Iterator(Rc::new(RefCell::new(ValueIter::seq(
        rows, "zip",
    )))))
}

fn overflow() -> Flow {
    err(
        ExcKind::OverflowError,
        "integer overflow (internal scripts use 64-bit integers)",
    )
}

// ------------------------------------------------------------ sorting

/// Stable merge sort with Python's rule: only `<` is used, and `b < a`
/// decides whether `b` moves before `a`. A failed comparison ends it.
pub(crate) fn sort_values(
    it: &mut Interp,
    items: Vec<Value>,
    key: Option<&Value>,
    reverse: bool,
) -> R<Vec<Value>> {
    let mut items = items;
    let mut keys = match key {
        Some(k) if !matches!(k, Value::None) => {
            let mut keys = Vec::with_capacity(items.len());
            for v in &items {
                keys.push(it.call_value(k, Args::new(vec![v.clone()]))?);
            }
            keys
        }
        _ => items.clone(),
    };
    if reverse {
        items.reverse();
        keys.reverse();
    }
    let mut idx: Vec<usize> = (0..items.len()).collect();
    let mut buf = idx.clone();
    merge_sort(&mut idx, &mut buf, &|a, b| {
        ops::lt(&keys[a], &keys[b]).map_err(Flow::from)
    })?;
    let mut sorted: Vec<Value> = idx
        .into_iter()
        .map(|i| std::mem::take(&mut items[i]))
        .collect();
    if reverse {
        sorted.reverse();
    }
    Ok(sorted)
}

fn merge_sort(v: &mut [usize], buf: &mut [usize], lt: &dyn Fn(usize, usize) -> R<bool>) -> R<()> {
    let n = v.len();
    if n <= 16 {
        for i in 1..n {
            let mut j = i;
            while j > 0 && lt(v[j], v[j - 1])? {
                v.swap(j, j - 1);
                j -= 1;
            }
        }
        return Ok(());
    }
    let mid = n / 2;
    {
        let (l, r) = v.split_at_mut(mid);
        let (bl, br) = buf.split_at_mut(mid);
        merge_sort(l, bl, lt)?;
        merge_sort(r, br, lt)?;
    }
    if !lt(v[mid], v[mid - 1])? {
        return Ok(());
    }
    buf[..n].copy_from_slice(v);
    let (mut i, mut j, mut k) = (0, mid, 0);
    while i < mid && j < n {
        if lt(buf[j], buf[i])? {
            v[k] = buf[j];
            j += 1;
        } else {
            v[k] = buf[i];
            i += 1;
        }
        k += 1;
    }
    while i < mid {
        v[k] = buf[i];
        i += 1;
        k += 1;
    }
    while j < n {
        v[k] = buf[j];
        j += 1;
        k += 1;
    }
    Ok(())
}

// ------------------------------------------------------------ conversions

/// Python's whitespace for `int()`/`float()`/`str.split()`.
pub(crate) fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Digits with single underscores between them.
fn strip_underscores(s: &str, allow_leading: bool) -> Option<String> {
    if s.is_empty()
        || s.ends_with('_')
        || (!allow_leading && s.starts_with('_'))
        || s.contains("__")
    {
        return None;
    }
    Some(s.replace('_', ""))
}

/// `int(s, base)`; `Err(true)`: valid digits but too large.
pub(crate) fn parse_int(text: &str, base: u32) -> Result<i64, bool> {
    let t = text.trim_matches(is_py_space);
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let lower = t.to_ascii_lowercase();
    let prefixed = |p: &str| lower.starts_with(p);
    let (base, digits, after_prefix) = match base {
        0 if prefixed("0x") => (16, &t[2..], true),
        0 if prefixed("0o") => (8, &t[2..], true),
        0 if prefixed("0b") => (2, &t[2..], true),
        0 => {
            let d = t.trim_start_matches('0');
            if !d.is_empty() && d.len() != t.len() && !d.starts_with('_') {
                return Err(false);
            }
            (10, t, false)
        }
        16 if prefixed("0x") => (16, &t[2..], true),
        8 if prefixed("0o") => (8, &t[2..], true),
        2 if prefixed("0b") => (2, &t[2..], true),
        b => (b, t, false),
    };
    let digits = strip_underscores(digits, after_prefix).ok_or(false)?;
    if !digits.chars().all(|c| c.is_digit(base)) {
        return Err(false);
    }
    let v = i128::from_str_radix(&digits, base).map_err(|_| true)?;
    let v = if neg { -v } else { v };
    i64::try_from(v).map_err(|_| true)
}

pub(crate) fn parse_float(text: &str) -> Option<f64> {
    let t = text.trim_matches(is_py_space);
    let lower = t.to_ascii_lowercase();
    let body = lower.trim_start_matches(['+', '-']);
    if matches!(body, "inf" | "infinity" | "nan") {
        return lower.parse::<f64>().ok();
    }
    if t.contains('_') {
        // Underscores only between digits.
        let b = t.as_bytes();
        for (i, c) in b.iter().enumerate() {
            if *c == b'_'
                && (i == 0
                    || i + 1 == b.len()
                    || !b[i - 1].is_ascii_digit()
                    || !b[i + 1].is_ascii_digit())
            {
                return None;
            }
        }
    }
    let clean = t.replace('_', "");
    if clean.is_empty()
        || !clean
            .bytes()
            .all(|c| c.is_ascii_digit() || b"+-.eE".contains(&c))
    {
        return None;
    }
    clean.parse::<f64>().ok()
}

fn float_to_int(f: f64) -> R<i64> {
    if f.is_nan() {
        return Err(value_error("cannot convert float NaN to integer"));
    }
    if f.is_infinite() {
        return Err(err(
            ExcKind::OverflowError,
            "cannot convert float infinity to integer",
        ));
    }
    let t = f.trunc();
    if !(-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&t) {
        return Err(overflow());
    }
    Ok(t as i64)
}

fn int_new(args: Args) -> R<Value> {
    let a = bind(args, "int", &["x", "base"], 0)?;
    let (x, base) = (&a[0], &a[1]);
    let Some(x) = x else {
        if base.is_some() {
            return Err(type_error("int() missing string argument"));
        }
        return Ok(Value::Int(0));
    };
    if let Some(b) = base {
        let b = int_arg(b)?;
        if b != 0 && !(2..=36).contains(&b) {
            return Err(value_error("int() base must be >= 2 and <= 36, or 0"));
        }
        let Value::Str(s) = x else {
            return Err(type_error(
                "int() can't convert non-string with explicit base",
            ));
        };
        return parse_int(s, b as u32).map(Value::Int).map_err(|too_big| {
            if too_big {
                overflow()
            } else {
                value_error(format!(
                    "invalid literal for int() with base {b}: {}",
                    format::str_repr(s)
                ))
            }
        });
    }
    match x {
        Value::Int(_) | Value::Bool(_) => Ok(Value::Int(x.as_int().unwrap())),
        Value::Float(f) => Ok(Value::Int(float_to_int(*f)?)),
        Value::Str(s) => parse_int(s, 10).map(Value::Int).map_err(|too_big| {
            if too_big {
                overflow()
            } else {
                value_error(format!(
                    "invalid literal for int() with base 10: {}",
                    format::str_repr(s)
                ))
            }
        }),
        other => Err(type_error(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

fn float_new(args: Args) -> R<Value> {
    let a = bind(args, "float", &["x"], 0)?;
    match &a[0] {
        None => Ok(Value::Float(0.0)),
        Some(Value::Str(s)) => parse_float(s).map(Value::Float).ok_or_else(|| {
            value_error(format!(
                "could not convert string to float: {}",
                format::str_repr(s)
            ))
        }),
        Some(v) => v.as_f64().map(Value::Float).ok_or_else(|| {
            type_error(format!(
                "float() argument must be a string or a real number, not '{}'",
                v.type_name()
            ))
        }),
    }
}

fn dict_new(it: &mut Interp, mut args: Args) -> R<Value> {
    let keywords = std::mem::take(&mut args.keywords);
    let a = bind(args, "dict", &["iterable"], 0)?;
    let mut d = Dict::default();
    if let Some(src) = &a[0] {
        dict_update(it, &mut d, src)?;
    }
    for (k, v) in keywords {
        d.insert(Key::Str(k.clone()), Value::Str(k), v);
    }
    Ok(Value::dict(d))
}

/// Adds a mapping or an iterable of pairs to `d`.
pub(crate) fn dict_update(it: &mut Interp, d: &mut Dict, src: &Value) -> R<()> {
    if let Value::Dict(o) = src {
        let entries: Vec<_> = o
            .borrow()
            .map
            .iter()
            .map(|(k, e)| (k.clone(), e.clone()))
            .collect();
        for (k, (key, v)) in entries {
            d.insert(k, key, v);
        }
        return Ok(());
    }
    let items = it.collect(src)?;
    for (n, item) in items.into_iter().enumerate() {
        let pair = it.collect(&item).map_err(|_| {
            type_error(format!(
                "cannot convert dictionary update sequence element #{n} to a sequence"
            ))
        })?;
        if pair.len() != 2 {
            return Err(value_error(format!(
                "dictionary update sequence element #{n} has length {}; 2 is required",
                pair.len()
            )));
        }
        let mut pair = pair.into_iter();
        let (k, v) = (pair.next().unwrap(), pair.next().unwrap());
        d.insert(ops::key_of(&k)?, k, v);
    }
    Ok(())
}

fn range_new(args: Args) -> R<Value> {
    no_keywords(&args, "range")?;
    let p = &args.positional;
    let (start, stop, step) = match p.len() {
        1 => (0, int_arg(&p[0])?, 1),
        2 => (int_arg(&p[0])?, int_arg(&p[1])?, 1),
        3 => (int_arg(&p[0])?, int_arg(&p[1])?, int_arg(&p[2])?),
        0 => return Err(type_error("range expected at least 1 argument, got 0")),
        n => {
            return Err(type_error(format!(
                "range expected at most 3 arguments, got {n}"
            )));
        }
    };
    if step == 0 {
        return Err(value_error("range() arg 3 must not be zero"));
    }
    Ok(Value::Range(Rc::new((start, stop, step))))
}

/// `T(args)` for a built-in type or exception class.
pub(crate) fn construct(it: &mut Interp, t: &Ty, args: Args) -> R<Value> {
    match t {
        Ty::Bool => {
            let a = bind(args, "bool", &["x"], 0)?;
            Ok(Value::Bool(match &a[0] {
                Some(v) => v.truth()?,
                None => false,
            }))
        }
        Ty::Int => int_new(args),
        Ty::Float => float_new(args),
        Ty::Str => {
            let a = bind(args, "str", &["object"], 0)?;
            Ok(match &a[0] {
                None => Value::str(""),
                Some(v @ Value::Str(_)) => v.clone(),
                Some(v) => Value::str(&format::to_str(v)),
            })
        }
        Ty::List | Ty::Tuple | Ty::Set => {
            let name = t.name().to_string();
            no_keywords(&args, &name)?;
            if args.positional.len() > 1 {
                return Err(type_error(format!(
                    "{name} expected at most 1 argument, got {}",
                    args.positional.len()
                )));
            }
            let items = match args.positional.first() {
                Some(v) => it.collect(v)?,
                None => Vec::new(),
            };
            Ok(match t {
                Ty::List => Value::list(items),
                Ty::Tuple => Value::tuple(items),
                _ => {
                    let mut s = Set::default();
                    for v in items {
                        s.insert(ops::key_of(&v)?, v);
                    }
                    Value::set(s)
                }
            })
        }
        Ty::Dict => dict_new(it, args),
        Ty::Range => range_new(args),
        Ty::Type => {
            no_keywords(&args, "type")?;
            match args.positional.as_slice() {
                [v] => Ok(Value::Type(Rc::new(v.ty()))),
                _ => Err(type_error(
                    "type() takes 1 argument (creating classes is not supported)",
                )),
            }
        }
        Ty::Exc(k) => {
            no_keywords(&args, k.name())?;
            Ok(Value::Exception(Rc::new(ExcValue {
                kind: *k,
                args: args.positional,
            })))
        }
        other => Err(type_error(format!(
            "cannot create '{}' instances",
            other.name()
        ))),
    }
}

// ------------------------------------------------------------ functions

fn one(args: Args, fname: &str) -> R<Value> {
    let mut a = bind(args, fname, &["x"], 1)?;
    Ok(a.remove(0).expect("required"))
}

/// `round(x, n)` with ties to even, like CPython.
fn round(x: &Value, nd: Option<&Value>) -> R<Value> {
    let nd = match nd {
        None | Some(Value::None) => None,
        Some(v) => Some(int_arg(v)?),
    };
    match x {
        Value::Int(_) | Value::Bool(_) => {
            let i = x.as_int().unwrap();
            match nd {
                Some(n) if n < 0 => {
                    let Some(p) = 10i64
                        .checked_pow(n.saturating_neg().min(19) as u32)
                        .filter(|_| n >= -18)
                    else {
                        return Ok(Value::Int(0));
                    };
                    let q = i.div_euclid(p);
                    let r = i.rem_euclid(p);
                    let up =
                        2 * (r as i128) > p as i128 || (2 * (r as i128) == p as i128 && q % 2 != 0);
                    let q = if up { q + 1 } else { q };
                    Ok(Value::Int(q.checked_mul(p).ok_or_else(overflow)?))
                }
                _ => Ok(Value::Int(i)),
            }
        }
        Value::Float(f) => match nd {
            None => Ok(Value::Int(float_to_int(f.round_ties_even())?)),
            Some(_) if !f.is_finite() => Ok(Value::Float(*f)),
            Some(n) if n >= 0 => {
                if n > 330 {
                    return Ok(Value::Float(*f));
                }
                let s = format!("{:.*}", n as usize, f);
                Ok(Value::Float(s.parse().expect("formatted float")))
            }
            Some(n) => {
                let p = 10f64.powi(n.saturating_neg().min(400) as i32);
                if p.is_infinite() {
                    return Ok(Value::Float(0.0 * f));
                }
                Ok(Value::Float((f / p).round_ties_even() * p))
            }
        },
        other => Err(type_error(format!(
            "type {} doesn't define __round__ method",
            other.type_name()
        ))),
    }
}

/// `sum(items, start)`; floats with Neumaier's compensation (CPython 3.12+).
fn sum(it: &mut Interp, items: Vec<Value>, start: Value) -> R<Value> {
    if matches!(start, Value::Str(_)) {
        return Err(type_error(
            "sum() can't sum strings [use ''.join(seq) instead]",
        ));
    }
    let mut acc = start;
    let mut i = 0;
    while i < items.len() {
        match (&acc, &items[i]) {
            (Value::Int(_) | Value::Bool(_), Value::Int(_) | Value::Bool(_)) => {
                acc = Value::Int(
                    acc.as_int()
                        .unwrap()
                        .checked_add(items[i].as_int().unwrap())
                        .ok_or_else(overflow)?,
                );
                i += 1;
            }
            (Value::Int(_) | Value::Bool(_) | Value::Float(_), Value::Float(_))
            | (Value::Float(_), Value::Int(_) | Value::Bool(_)) => {
                let mut f = acc.as_f64().unwrap();
                let mut c = 0.0f64;
                while i < items.len() {
                    let x = match &items[i] {
                        Value::Float(x) => *x,
                        Value::Int(_) | Value::Bool(_) => items[i].as_int().unwrap() as f64,
                        _ => break,
                    };
                    let t = f + x;
                    if f.abs() >= x.abs() {
                        c += (f - t) + x;
                    } else {
                        c += (x - t) + f;
                    }
                    f = t;
                    i += 1;
                }
                if c != 0.0 && c.is_finite() {
                    f += c;
                }
                acc = Value::Float(f);
            }
            _ => {
                acc = it.binop(BinOp::Add, &acc, &items[i])?;
                i += 1;
            }
        }
    }
    Ok(acc)
}

fn min_max(it: &mut Interp, mut args: Args, is_max: bool) -> R<Value> {
    let fname = if is_max { "max" } else { "min" };
    let key = take_kw(&mut args, "key");
    let default = take_kw(&mut args, "default");
    no_keywords(&args, fname)?;
    let items = match args.positional.len() {
        0 => {
            return Err(type_error(format!(
                "{fname} expected at least 1 argument, got 0"
            )));
        }
        1 => it.collect(&args.positional[0])?,
        _ => {
            if default.is_some() {
                return Err(type_error(format!(
                    "Cannot specify a default for {fname}() with multiple positional arguments"
                )));
            }
            args.positional
        }
    };
    let mut best: Option<(Value, Value)> = None;
    for v in items {
        let k = match &key {
            Some(f) if !matches!(f, Value::None) => it.call_value(f, Args::new(vec![v.clone()]))?,
            _ => v.clone(),
        };
        let better = match &best {
            None => true,
            Some((bk, _)) => {
                let op = if is_max { CmpOp::Gt } else { CmpOp::Lt };
                let want = if is_max {
                    Ordering::Greater
                } else {
                    Ordering::Less
                };
                ops::partial_cmp(&k, bk, op)? == Some(want)
            }
        };
        if better {
            best = Some((k, v));
        }
    }
    match (best, default) {
        (Some((_, v)), _) => Ok(v),
        (None, Some(d)) => Ok(d),
        (None, None) => Err(value_error(format!("{fname}() iterable argument is empty"))),
    }
}

fn reversed(it: &mut Interp, v: &Value) -> R<Value> {
    let iter = match v {
        Value::List(l) => {
            let mut items = l.borrow().clone();
            items.reverse();
            ValueIter::seq(items, "list_reverseiterator")
        }
        Value::Tuple(_) | Value::Str(_) => {
            let mut items = it.collect(v)?;
            items.reverse();
            ValueIter::seq(items, "reversed")
        }
        Value::Range(r) => {
            let n = range_len(r.0, r.1, r.2);
            let last = r.0 + (n as i64 - 1).max(0) * r.2;
            ValueIter::Range {
                cur: last,
                left: n,
                step: -r.2,
            }
        }
        Value::Dict(d) => {
            let mut keys = d.borrow().keys();
            keys.reverse();
            ValueIter::seq(keys, "dict_reversekeyiterator")
        }
        other => {
            return Err(type_error(format!(
                "'{}' object is not reversible",
                other.type_name()
            )));
        }
    };
    Ok(Value::Iterator(Rc::new(RefCell::new(iter))))
}

fn int_text(v: &Value, prefix: &str, radix: u32) -> R<Value> {
    let i = int_arg(v)? as i128;
    let digits = match radix {
        16 => format!("{:x}", i.unsigned_abs()),
        8 => format!("{:o}", i.unsigned_abs()),
        _ => format!("{:b}", i.unsigned_abs()),
    };
    let sign = if i < 0 { "-" } else { "" };
    Ok(Value::str(&format!("{sign}{prefix}{digits}")))
}

fn pow_mod(b: i64, e: i64, m: i64) -> R<Value> {
    if m == 0 {
        return Err(value_error("pow() 3rd argument cannot be 0"));
    }
    if e < 0 {
        return Err(value_error(
            "pow() with a negative exponent and a modulus is not supported internally",
        ));
    }
    let m128 = m as i128;
    let mut base = (b as i128).rem_euclid(m128.abs());
    let mut e = e;
    let mut r: i128 = 1 % m128.abs();
    while e > 0 {
        if e & 1 == 1 {
            r = r * base % m128.abs();
        }
        base = base * base % m128.abs();
        e >>= 1;
    }
    // The result takes the modulus' sign.
    if m < 0 && r != 0 {
        r += m128;
    }
    Ok(Value::Int(r as i64))
}

fn len_of(v: &Value) -> R<usize> {
    Ok(match v {
        Value::Str(s) => {
            if s.is_ascii() {
                s.len()
            } else {
                s.chars().count()
            }
        }
        Value::List(l) => l.borrow().len(),
        Value::Tuple(t) => t.len(),
        Value::Dict(d) => d.borrow().len(),
        Value::Set(s) => s.borrow().len(),
        Value::Range(r) => range_len(r.0, r.1, r.2) as usize,
        Value::DictView(view) => view.1.borrow().len(),
        Value::Object(o) if let Some(n) = o.len() => n,
        other => {
            return Err(type_error(format!(
                "object of type '{}' has no len()",
                other.type_name()
            )));
        }
    })
}

/// Calls built-in function slot `i`.
pub(crate) fn call(it: &mut Interp, i: u32, mut args: Args) -> R<Value> {
    let name = NAMES[i as usize];
    match name {
        "print" => {
            let sep = take_kw(&mut args, "sep");
            let end = take_kw(&mut args, "end");
            take_kw(&mut args, "flush");
            if take_kw(&mut args, "file").is_some_and(|f| !matches!(f, Value::None)) {
                return Err(type_error("print(file=...) is not supported internally"));
            }
            no_keywords(&args, "print")?;
            let text_of = |name: &str, v: Option<Value>, default: &str| -> R<String> {
                match &v {
                    None | Some(Value::None) => Ok(default.to_string()),
                    Some(Value::Str(s)) => Ok(s.to_string()),
                    Some(o) => Err(type_error(format!(
                        "{name} must be None or a string, not {}",
                        o.type_name()
                    ))),
                }
            };
            let sep = text_of("sep", sep, " ")?;
            let end = text_of("end", end, "\n")?;
            let mut out = String::new();
            for (n, v) in args.positional.iter().enumerate() {
                if n > 0 {
                    out.push_str(&sep);
                }
                out.push_str(&format::to_str(v));
            }
            out.push_str(&end);
            ops::check_str_len(out.len(), &it.limits)?;
            it.host.print(&out, it.call_span.line);
            Ok(Value::None)
        }
        "len" => {
            let v = one(args, "len")?;
            Ok(Value::Int(len_of(&v)? as i64))
        }
        "abs" => {
            let v = one(args, "abs")?;
            match v {
                Value::Int(x) => Ok(Value::Int(x.checked_abs().ok_or_else(overflow)?)),
                Value::Bool(b) => Ok(Value::Int(b as i64)),
                Value::Float(x) => Ok(Value::Float(x.abs())),
                other => Err(type_error(format!(
                    "bad operand type for abs(): '{}'",
                    other.type_name()
                ))),
            }
        }
        "min" => min_max(it, args, false),
        "max" => min_max(it, args, true),
        "sum" => {
            let a = bind(args, "sum", &["iterable", "start"], 1)?;
            let items = it.collect(a[0].as_ref().unwrap())?;
            sum(it, items, a[1].clone().unwrap_or(Value::Int(0)))
        }
        "round" => {
            let a = bind(args, "round", &["number", "ndigits"], 1)?;
            round(a[0].as_ref().unwrap(), a[1].as_ref())
        }
        "sorted" => {
            let key = take_kw(&mut args, "key");
            let reverse = take_kw(&mut args, "reverse").is_some_and(|r| r.truthy());
            no_keywords(&args, "sorted")?;
            if args.positional.len() != 1 {
                return Err(type_error(format!(
                    "sorted expected 1 argument, got {}",
                    args.positional.len()
                )));
            }
            let items = it.collect(&args.positional[0])?;
            Ok(Value::list(sort_values(it, items, key.as_ref(), reverse)?))
        }
        "reversed" => {
            let v = one(args, "reversed")?;
            reversed(it, &v)
        }
        "enumerate" => {
            let a = bind(args, "enumerate", &["iterable", "start"], 1)?;
            let start = match &a[1] {
                Some(s) => int_arg(s)?,
                None => 0,
            };
            let inner = it.iter_of(a[0].as_ref().unwrap())?;
            Ok(Value::Iterator(Rc::new(RefCell::new(
                ValueIter::Enumerate {
                    i: start,
                    inner: Box::new(inner),
                },
            ))))
        }
        "zip" => {
            let strict = take_kw(&mut args, "strict").is_some_and(|s| s.truthy());
            no_keywords(&args, "zip")?;
            if strict {
                return strict_zip(it, &args.positional);
            }
            let mut inner = Vec::with_capacity(args.positional.len());
            for v in &args.positional {
                inner.push(it.iter_of(v)?);
            }
            Ok(Value::Iterator(Rc::new(RefCell::new(ValueIter::Zip(
                inner,
            )))))
        }
        "map" => {
            no_keywords(&args, "map")?;
            if args.positional.len() < 2 {
                return Err(type_error("map() must have at least two arguments."));
            }
            let mut p = args.positional.into_iter();
            let f = p.next().unwrap();
            let mut inner = Vec::new();
            for v in p {
                inner.push(it.iter_of(&v)?);
            }
            Ok(Value::Iterator(Rc::new(RefCell::new(ValueIter::Map {
                f,
                inner,
            }))))
        }
        "filter" => {
            no_keywords(&args, "filter")?;
            let [f, v]: [Value; 2] = args.positional.try_into().map_err(|p: Vec<Value>| {
                type_error(format!("filter expected 2 arguments, got {}", p.len()))
            })?;
            let inner = it.iter_of(&v)?;
            Ok(Value::Iterator(Rc::new(RefCell::new(ValueIter::Filter {
                f,
                inner: Box::new(inner),
            }))))
        }
        "any" | "all" => {
            let v = one(args, name)?;
            let want = name == "any";
            let mut iter = it.iter_of(&v)?;
            while let Some(x) = it.next(&mut iter)? {
                if x.truth()? == want {
                    return Ok(Value::Bool(want));
                }
            }
            Ok(Value::Bool(!want))
        }
        "isinstance" => {
            no_keywords(&args, "isinstance")?;
            let [v, t]: [Value; 2] = args.positional.try_into().map_err(|p: Vec<Value>| {
                type_error(format!("isinstance expected 2 arguments, got {}", p.len()))
            })?;
            fn check(v: &Value, t: &Value) -> R<bool> {
                match t {
                    Value::Type(ty) => Ok(is_instance(v, ty)),
                    Value::Tuple(ts) => {
                        let Some(_nested) = memory::nested() else {
                            return Ok(false);
                        };
                        for t in ts.iter() {
                            if check(v, t)? {
                                return Ok(true);
                            }
                        }
                        Ok(false)
                    }
                    _ => Err(type_error(
                        "isinstance() arg 2 must be a type, a tuple of types, or a union",
                    )),
                }
            }
            Ok(Value::Bool(check(&v, &t)?))
        }
        "divmod" => {
            no_keywords(&args, "divmod")?;
            let [a, b]: [Value; 2] = args.positional.try_into().map_err(|p: Vec<Value>| {
                type_error(format!("divmod expected 2 arguments, got {}", p.len()))
            })?;
            match (&a, &b) {
                (Value::Int(_) | Value::Bool(_), Value::Int(_) | Value::Bool(_)) => {
                    let (x, y) = (a.as_int().unwrap(), b.as_int().unwrap());
                    Ok(Value::tuple(vec![
                        Value::Int(ops::int_floordiv(x, y)?),
                        Value::Int(ops::int_mod(x, y)?),
                    ]))
                }
                _ => match (a.as_f64(), b.as_f64()) {
                    (Some(_), Some(0.0)) => {
                        Err(err(ExcKind::ZeroDivisionError, "division by zero"))
                    }
                    (Some(x), Some(y)) => {
                        let (q, r) = ops::float_divmod(x, y);
                        Ok(Value::tuple(vec![Value::Float(q), Value::Float(r)]))
                    }
                    _ => Err(type_error(format!(
                        "unsupported operand type(s) for divmod(): '{}' and '{}'",
                        a.type_name(),
                        b.type_name()
                    ))),
                },
            }
        }
        "pow" => {
            let a = bind(args, "pow", &["base", "exp", "mod"], 2)?;
            let (b, e) = (a[0].as_ref().unwrap(), a[1].as_ref().unwrap());
            match &a[2] {
                None | Some(Value::None) => it.binop(BinOp::Pow, b, e),
                Some(m) => match (b.as_int(), e.as_int(), m.as_int()) {
                    (Some(b), Some(e), Some(m)) => pow_mod(b, e, m),
                    _ => Err(type_error(
                        "pow() 3rd argument not allowed unless all arguments are integers",
                    )),
                },
            }
        }
        "hex" => int_text(&one(args, "hex")?, "0x", 16),
        "oct" => int_text(&one(args, "oct")?, "0o", 8),
        "bin" => int_text(&one(args, "bin")?, "0b", 2),
        "chr" => {
            let v = one(args, "chr")?;
            let n = int_arg(&v)?;
            u32::try_from(n)
                .ok()
                .and_then(char::from_u32)
                .map(|c| Value::str(c.encode_utf8(&mut [0u8; 4])))
                .ok_or_else(|| value_error("chr() arg not in range(0x110000)"))
        }
        "ord" => {
            let v = one(args, "ord")?;
            let Value::Str(s) = &v else {
                return Err(type_error(format!(
                    "ord() expected string of length 1, but {} found",
                    v.type_name()
                )));
            };
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Ok(Value::Int(c as i64)),
                _ => Err(type_error(format!(
                    "ord() expected a character, but string of length {} found",
                    s.chars().count()
                ))),
            }
        }
        "repr" => Ok(Value::str(&format::repr(&one(args, "repr")?))),
        "ascii" => Ok(Value::str(&crate::interp::ascii(&format::repr(&one(
            args, "ascii",
        )?)))),
        "iter" => {
            let v = one(args, "iter")?;
            if let Value::Iterator(_) = v {
                return Ok(v);
            }
            let inner = it.iter_of(&v)?;
            Ok(Value::Iterator(Rc::new(RefCell::new(inner))))
        }
        "next" => {
            no_keywords(&args, "next")?;
            let mut p = args.positional.into_iter();
            let (Some(v), default, None) = (p.next(), p.next(), p.next()) else {
                return Err(type_error("next expected 1 or 2 arguments"));
            };
            let Value::Iterator(rc) = &v else {
                return Err(type_error(format!(
                    "'{}' object is not an iterator",
                    v.type_name()
                )));
            };
            let mut inner = ValueIter::Shared(Value::Iterator(rc.clone()));
            match it.next(&mut inner)? {
                Some(x) => Ok(x),
                None => default.ok_or_else(|| err(ExcKind::StopIteration, "")),
            }
        }
        "format" => {
            let a = bind(args, "format", &["value", "format_spec"], 1)?;
            let spec = match &a[1] {
                None => String::new(),
                Some(Value::Str(s)) => s.to_string(),
                Some(o) => {
                    return Err(type_error(format!(
                        "format() argument 2 must be str, not {}",
                        o.type_name()
                    )));
                }
            };
            Ok(Value::str(&format_with(a[0].as_ref().unwrap(), &spec)?))
        }
        "callable" => {
            let v = one(args, "callable")?;
            Ok(Value::Bool(matches!(
                v,
                Value::Function(_)
                    | Value::Builtin(_)
                    | Value::Native(_)
                    | Value::BoundMethod(_)
                    | Value::Type(_)
            )))
        }
        "hash" => {
            use std::hash::{Hash, Hasher};
            let v = one(args, "hash")?;
            let k = ops::key_of(&v)?;
            Ok(match k {
                Key::Int(i) => Value::Int(if i == -1 { -2 } else { i }),
                other => {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    other.hash(&mut h);
                    Value::Int(h.finish() as i64)
                }
            })
        }
        other => unreachable!("built-in {other} has no implementation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_line_up_with_types_and_exceptions() {
        for (i, t) in TYPES.iter().enumerate() {
            assert_eq!(NAMES[i], t.name());
        }
        for (i, k) in ExcKind::ALL.iter().enumerate() {
            assert_eq!(NAMES[FIRST_EXC + i], k.name());
        }
        assert_eq!(NAMES[FIRST_FN], "print");
    }

    #[test]
    fn parse_int_follows_python() {
        assert_eq!(parse_int(" 12 ", 10), Ok(12));
        assert_eq!(parse_int("1_000", 10), Ok(1000));
        assert_eq!(parse_int("-0x1f", 0), Ok(-31));
        assert_eq!(parse_int("0b101", 0), Ok(5));
        assert_eq!(parse_int("ff", 16), Ok(255));
        assert_eq!(parse_int("0xff", 16), Ok(255));
        assert_eq!(parse_int("010", 0), Err(false));
        assert_eq!(parse_int("000", 0), Ok(0));
        assert_eq!(parse_int("1__0", 10), Err(false));
        assert_eq!(parse_int("_1", 10), Err(false));
        assert_eq!(parse_int("12", 2), Err(false));
        assert_eq!(parse_int("99999999999999999999", 10), Err(true));
    }

    #[test]
    fn parse_float_follows_python() {
        assert_eq!(parse_float(" 1_000.5 "), Some(1000.5));
        assert_eq!(parse_float("-inf"), Some(f64::NEG_INFINITY));
        assert!(parse_float("nan").unwrap().is_nan());
        assert_eq!(parse_float("1e3"), Some(1000.0));
        assert_eq!(parse_float("x"), None);
        assert_eq!(parse_float("1._5"), None);
    }

    #[test]
    fn round_is_half_even() {
        let r = |x: Value, n: Option<i64>| {
            format::repr(&round(&x, n.map(Value::Int).as_ref()).ok().unwrap())
        };
        assert_eq!(r(Value::Float(2.5), None), "2");
        assert_eq!(r(Value::Float(-0.5), None), "0");
        assert_eq!(r(Value::Float(2.675), Some(2)), "2.67");
        assert_eq!(r(Value::Float(0.125), Some(2)), "0.12");
        assert_eq!(r(Value::Float(-1234.5), Some(-1)), "-1230.0");
        assert_eq!(r(Value::Int(1235), Some(-1)), "1240");
        assert_eq!(r(Value::Int(1245), Some(-1)), "1240");
        assert_eq!(r(Value::Int(15), Some(-1)), "20");
        assert_eq!(r(Value::Int(-15), Some(-1)), "-20");
    }
}

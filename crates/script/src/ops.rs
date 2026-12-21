//! # ops
//!
//! Operators with CPython's semantics: integer arithmetic (64-bit, an
//! overflow is an error rather than a silently different result), floor
//! division and modulo rounding towards minus infinity, float rules,
//! sequence concatenation and repetition, set algebra, comparisons across
//! int / float / bool, and lexicographic comparison of sequences.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::{BinOp, CmpOp};
use crate::host::{Limits, NativeError};
use crate::memory;
use crate::value::{ExcKind, Key, Set, Value, ViewKind};
use std::cmp::Ordering;
use std::rc::Rc;

pub type OpResult = Result<Value, NativeError>;

fn overflow() -> NativeError {
    NativeError::new(
        ExcKind::OverflowError,
        "integer overflow (internal scripts use 64-bit integers)",
    )
}

fn unsupported(op: BinOp, a: &Value, b: &Value) -> NativeError {
    NativeError::type_error(format!(
        "unsupported operand type(s) for {}: '{}' and '{}'",
        op.symbol(),
        a.type_name(),
        b.type_name()
    ))
}

pub fn check_str_len(len: usize, limits: &Limits) -> Result<(), NativeError> {
    if len > limits.max_string_len {
        return Err(NativeError::new(
            ExcKind::OverflowError,
            format!(
                "string too long (the limit is {} characters)",
                limits.max_string_len
            ),
        ));
    }
    Ok(())
}

pub fn check_len(len: usize, limits: &Limits) -> Result<(), NativeError> {
    if len > limits.max_collection_len {
        return Err(NativeError::new(
            ExcKind::OverflowError,
            format!(
                "collection too large (the limit is {} items)",
                limits.max_collection_len
            ),
        ));
    }
    Ok(())
}

/// Python's floor division of ints.
pub fn int_floordiv(a: i64, b: i64) -> Result<i64, NativeError> {
    if b == 0 {
        return Err(NativeError::new(
            ExcKind::ZeroDivisionError,
            "integer division or modulo by zero",
        ));
    }
    let q = a.checked_div(b).ok_or_else(overflow)?;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        Ok(q - 1)
    } else {
        Ok(q)
    }
}

/// Python's modulo of ints (the sign of the divisor).
pub fn int_mod(a: i64, b: i64) -> Result<i64, NativeError> {
    if b == 0 {
        return Err(NativeError::new(
            ExcKind::ZeroDivisionError,
            "integer modulo by zero",
        ));
    }
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        Ok(r + b)
    } else {
        Ok(r)
    }
}

/// CPython's float floor division and modulo.
pub fn float_divmod(vx: f64, wx: f64) -> (f64, f64) {
    let mut m = vx % wx;
    let mut div = (vx - m) / wx;
    if m != 0.0 {
        if (wx < 0.0) != (m < 0.0) {
            m += wx;
            div -= 1.0;
        }
    } else {
        m = 0.0f64.copysign(wx);
    }
    let floordiv = if div != 0.0 {
        let mut f = div.floor();
        if div - f > 0.5 {
            f += 1.0;
        }
        f
    } else {
        0.0f64.copysign(vx / wx)
    };
    (floordiv, m)
}

fn float_pow(a: f64, b: f64) -> OpResult {
    if a == 0.0 && b < 0.0 {
        return Err(NativeError::new(
            ExcKind::ZeroDivisionError,
            "0.0 cannot be raised to a negative power",
        ));
    }
    if a < 0.0 && b.fract() != 0.0 && b.is_finite() {
        return Err(NativeError::new(
            ExcKind::ValueError,
            "a negative number to a fractional power gives a complex number, which is not supported internally",
        ));
    }
    let r = a.powf(b);
    if r.is_infinite() && a.is_finite() && b.is_finite() {
        return Err(NativeError::new(
            ExcKind::OverflowError,
            "(34, 'Numerical result out of range')",
        ));
    }
    Ok(Value::Float(r))
}

fn num_op(op: BinOp, a: &Value, b: &Value) -> Option<OpResult> {
    if let (Some(x), Some(y)) = (a.as_int(), b.as_int()) {
        let bool_pair = matches!(a, Value::Bool(_)) && matches!(b, Value::Bool(_));
        if bool_pair && matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor) {
            return Some(Ok(Value::Bool(match op {
                BinOp::BitAnd => x & y != 0,
                BinOp::BitOr => (x | y) != 0,
                _ => (x ^ y) != 0,
            })));
        }
        return Some(int_op(op, x, y));
    }
    let x = a.as_f64()?;
    let y = b.as_f64()?;
    Some(match op {
        BinOp::Add => Ok(Value::Float(x + y)),
        BinOp::Sub => Ok(Value::Float(x - y)),
        BinOp::Mul => Ok(Value::Float(x * y)),
        BinOp::Div => {
            if y == 0.0 {
                Err(NativeError::new(
                    ExcKind::ZeroDivisionError,
                    "float division by zero",
                ))
            } else {
                Ok(Value::Float(x / y))
            }
        }
        BinOp::FloorDiv => {
            if y == 0.0 {
                Err(NativeError::new(
                    ExcKind::ZeroDivisionError,
                    "float floor division by zero",
                ))
            } else {
                Ok(Value::Float(float_divmod(x, y).0))
            }
        }
        BinOp::Mod => {
            if y == 0.0 {
                Err(NativeError::new(
                    ExcKind::ZeroDivisionError,
                    "float modulo by zero",
                ))
            } else {
                Ok(Value::Float(float_divmod(x, y).1))
            }
        }
        BinOp::Pow => float_pow(x, y),
        _ => Err(unsupported(op, a, b)),
    })
}

fn int_op(op: BinOp, x: i64, y: i64) -> OpResult {
    Ok(Value::Int(match op {
        BinOp::Add => x.checked_add(y).ok_or_else(overflow)?,
        BinOp::Sub => x.checked_sub(y).ok_or_else(overflow)?,
        BinOp::Mul => x.checked_mul(y).ok_or_else(overflow)?,
        BinOp::Div => {
            if y == 0 {
                return Err(NativeError::new(
                    ExcKind::ZeroDivisionError,
                    "division by zero",
                ));
            }
            return Ok(Value::Float(int_true_div(x, y)));
        }
        BinOp::FloorDiv => int_floordiv(x, y)?,
        BinOp::Mod => int_mod(x, y)?,
        BinOp::Pow => {
            if y < 0 {
                if x == 0 {
                    return Err(NativeError::new(
                        ExcKind::ZeroDivisionError,
                        "0.0 cannot be raised to a negative power",
                    ));
                }
                return Ok(Value::Float((x as f64).powf(y as f64)));
            }
            let e = u32::try_from(y).map_err(|_| overflow())?;
            x.checked_pow(e).ok_or_else(overflow)?
        }
        BinOp::LShift => {
            if y < 0 {
                return Err(NativeError::value_error("negative shift count"));
            }
            if x == 0 {
                0
            } else {
                if y >= 63 {
                    return Err(overflow());
                }
                let r = x << y;
                if r >> y != x {
                    return Err(overflow());
                }
                r
            }
        }
        BinOp::RShift => {
            if y < 0 {
                return Err(NativeError::value_error("negative shift count"));
            }
            if y >= 64 {
                if x < 0 { -1 } else { 0 }
            } else {
                x >> y
            }
        }
        BinOp::BitAnd => x & y,
        BinOp::BitOr => x | y,
        BinOp::BitXor => x ^ y,
    }))
}

/// `x / y` for ints, correctly rounded where it matters.
fn int_true_div(x: i64, y: i64) -> f64 {
    const EXACT: i64 = 1 << 53;
    if x.abs() <= EXACT && y.abs() <= EXACT {
        x as f64 / y as f64
    } else {
        (x as i128 as f64) / (y as i128 as f64)
    }
}

fn repeat_count(n: &Value) -> Option<i64> {
    match n {
        Value::Int(i) => Some(*i),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

/// `a op b` for every type the language knows (objects are handled by the
/// interpreter before).
pub fn binary(op: BinOp, a: &Value, b: &Value, limits: &Limits) -> OpResult {
    if let Some(r) = num_op(op, a, b) {
        return r;
    }
    match (op, a, b) {
        (BinOp::Add, Value::Str(x), Value::Str(y)) => {
            check_str_len(x.len() + y.len(), limits)?;
            let mut s = String::with_capacity(x.len() + y.len());
            s.push_str(x);
            s.push_str(y);
            Ok(Value::str(&s))
        }
        (BinOp::Add, Value::Str(_), _) => Err(NativeError::type_error(format!(
            "can only concatenate str (not \"{}\") to str",
            b.type_name()
        ))),
        (BinOp::Add, Value::List(x), Value::List(y)) => {
            let mut v = x.borrow().clone();
            v.extend(y.borrow().iter().cloned());
            check_len(v.len(), limits)?;
            Ok(Value::list(v))
        }
        (BinOp::Add, Value::List(_), _) => Err(NativeError::type_error(format!(
            "can only concatenate list (not \"{}\") to list",
            b.type_name()
        ))),
        (BinOp::Add, Value::Tuple(x), Value::Tuple(y)) => {
            let mut v = x.to_vec();
            v.extend(y.iter().cloned());
            check_len(v.len(), limits)?;
            Ok(Value::tuple(v))
        }
        (BinOp::Add, Value::Tuple(_), _) => Err(NativeError::type_error(format!(
            "can only concatenate tuple (not \"{}\") to tuple",
            b.type_name()
        ))),
        (BinOp::Mul, Value::Str(_) | Value::List(_) | Value::Tuple(_), n)
            if repeat_count(n).is_some() =>
        {
            repeat(a, repeat_count(n).unwrap(), limits)
        }
        (BinOp::Mul, n, Value::Str(_) | Value::List(_) | Value::Tuple(_))
            if repeat_count(n).is_some() =>
        {
            repeat(b, repeat_count(n).unwrap(), limits)
        }
        (BinOp::Mod, Value::Str(fmt), args) => crate::format::percent_format(fmt, args)
            .map(|s| Value::str(&s))
            .map_err(|(is_type, msg)| {
                if let Some(k) = msg.strip_prefix("KEY:") {
                    NativeError::new(ExcKind::KeyError, k)
                } else if is_type {
                    NativeError::type_error(msg)
                } else {
                    NativeError::value_error(msg)
                }
            }),
        (
            BinOp::BitOr | BinOp::BitAnd | BinOp::Sub | BinOp::BitXor,
            Value::Set(_) | Value::DictView(_),
            Value::Set(_) | Value::DictView(_),
        ) => {
            let x = set_of(a).ok_or_else(|| unsupported(op, a, b))?;
            let y = set_of(b).ok_or_else(|| unsupported(op, a, b))?;
            Ok(Value::set(set_op(op, &x, &y)))
        }
        (BinOp::BitOr, Value::Dict(x), Value::Dict(y)) => {
            let mut d = x.borrow().clone();
            for (k, (key, v)) in y.borrow().map.iter() {
                d.insert(k.clone(), key.clone(), v.clone());
            }
            Ok(Value::dict(d))
        }
        _ => Err(unsupported(op, a, b)),
    }
}

/// The elements of a set or a keys/items view, as a set.
pub fn set_of(v: &Value) -> Option<Set> {
    match v {
        Value::Set(s) => Some(s.borrow().clone()),
        Value::DictView(view) if view.0 != ViewKind::Values => {
            let d = view.1.borrow();
            let items = if view.0 == ViewKind::Keys {
                d.keys()
            } else {
                d.items()
            };
            let mut s = Set::default();
            for i in items {
                s.insert(Key::of(&i)?, i);
            }
            Some(s)
        }
        _ => None,
    }
}

pub fn set_op(op: BinOp, x: &Set, y: &Set) -> Set {
    let mut out = Set::default();
    match op {
        BinOp::BitOr => {
            out = x.clone();
            for (k, v) in &y.map {
                out.insert(k.clone(), v.clone());
            }
        }
        BinOp::BitAnd => {
            for (k, v) in &x.map {
                if y.contains(k) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        BinOp::Sub => {
            for (k, v) in &x.map {
                if !y.contains(k) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        _ => {
            for (k, v) in &x.map {
                if !y.contains(k) {
                    out.insert(k.clone(), v.clone());
                }
            }
            for (k, v) in &y.map {
                if !x.contains(k) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
    }
    out
}

fn repeat(seq: &Value, n: i64, limits: &Limits) -> OpResult {
    let n = n.max(0) as usize;
    match seq {
        Value::Str(s) => {
            check_str_len(s.len().saturating_mul(n), limits)?;
            Ok(Value::str(&s.repeat(n)))
        }
        Value::List(l) => {
            let l = l.borrow();
            check_len(l.len().saturating_mul(n), limits)?;
            let mut v = Vec::with_capacity(l.len() * n);
            for _ in 0..n {
                v.extend(l.iter().cloned());
            }
            Ok(Value::list(v))
        }
        Value::Tuple(t) => {
            check_len(t.len().saturating_mul(n), limits)?;
            let mut v = Vec::with_capacity(t.len() * n);
            for _ in 0..n {
                v.extend(t.iter().cloned());
            }
            Ok(Value::tuple(v))
        }
        _ => unreachable!(),
    }
}

/// `a == b`
pub fn eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::None, Value::None) => true,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(_) | Value::Int(_), Value::Bool(_) | Value::Int(_)) => {
            a.as_int() == b.as_int()
        }
        (Value::Float(f), i @ (Value::Int(_) | Value::Bool(_)))
        | (i @ (Value::Int(_) | Value::Bool(_)), Value::Float(f)) => {
            cmp_int_float(i.as_int().unwrap(), *f) == Some(Ordering::Equal)
        }
        (Value::List(x), Value::List(y)) => {
            if Rc::ptr_eq(x, y) {
                return true;
            }
            let Some(_nested) = memory::nested() else {
                return false;
            };
            let (x, y) = (x.borrow().clone(), y.borrow().clone());
            seq_eq(&x, &y)
        }
        (Value::Tuple(x), Value::Tuple(y)) => memory::nested().is_some_and(|_nested| seq_eq(x, y)),
        (Value::Dict(x), Value::Dict(y)) => {
            if Rc::ptr_eq(x, y) {
                return true;
            }
            let Some(_nested) = memory::nested() else {
                return false;
            };
            let (x, y) = (x.borrow().clone(), y.borrow().clone());
            x.len() == y.len()
                && x.map
                    .iter()
                    .all(|(k, (_, v))| y.get(k).is_some_and(|w| eq(v, w)))
        }
        (Value::Set(_) | Value::DictView(_), Value::Set(_) | Value::DictView(_)) => {
            if let (Value::DictView(v), _) | (_, Value::DictView(v)) = (a, b)
                && v.0 == ViewKind::Values
            {
                return a.is(b);
            }
            match (set_of(a), set_of(b)) {
                (Some(x), Some(y)) => x.len() == y.len() && x.map.keys().all(|k| y.contains(k)),
                _ => false,
            }
        }
        (Value::Range(x), Value::Range(y)) => {
            let (lx, ly) = (
                crate::iter::range_len(x.0, x.1, x.2),
                crate::iter::range_len(y.0, y.1, y.2),
            );
            lx == ly && (lx == 0 || (x.0 == y.0 && (lx == 1 || x.2 == y.2)))
        }
        (Value::Exception(x), Value::Exception(y)) => Rc::ptr_eq(x, y),
        (Value::Object(_), _) | (_, Value::Object(_)) => a.is(b) || object_eq(a, b),
        _ => a.is(b),
    }
}

/// `a == b` where one is a native object, by its own `==` (two equal
/// paths) - as long as that is a plain truth: an object answering with an
/// object (a Series of comparisons) is only equal to itself.
fn object_eq(a: &Value, b: &Value) -> bool {
    let answer = match (a, b) {
        (Value::Object(o), _) => o.compare(CmpOp::Eq, b, false),
        (_, Value::Object(o)) => o.compare(CmpOp::Eq, a, true),
        _ => None,
    };
    matches!(answer, Some(Ok(Value::Bool(true))))
}

fn seq_eq(x: &[Value], y: &[Value]) -> bool {
    x.len() == y.len() && x.iter().zip(y).all(|(a, b)| a.is(b) || eq(a, b))
}

/// Exact comparison of an int and a float.
pub fn cmp_int_float(i: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f > 0.0 {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    let fl = f.floor();
    if fl >= 9.223_372_036_854_776e18 {
        return Some(Ordering::Less);
    }
    if fl < -9.223_372_036_854_776e18 {
        return Some(Ordering::Greater);
    }
    let fi = fl as i64;
    Some(match i.cmp(&fi) {
        Ordering::Equal => {
            if f > fl {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        }
        o => o,
    })
}

/// The order of `a` and `b` for `<`, `<=`, `>`, `>=`; `Ok(None)` for
/// unordered (NaN), `Err` for types that cannot be ordered.
pub fn partial_cmp(a: &Value, b: &Value, op: CmpOp) -> Result<Option<Ordering>, NativeError> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(Some(x.cmp(y))),
        (Value::Float(x), Value::Float(y)) => Ok(x.partial_cmp(y)),
        (Value::Bool(_) | Value::Int(_), Value::Bool(_) | Value::Int(_)) => {
            Ok(Some(a.as_int().unwrap().cmp(&b.as_int().unwrap())))
        }
        (Value::Float(f), i @ (Value::Int(_) | Value::Bool(_))) => {
            Ok(cmp_int_float(i.as_int().unwrap(), *f).map(Ordering::reverse))
        }
        (i @ (Value::Int(_) | Value::Bool(_)), Value::Float(f)) => {
            Ok(cmp_int_float(i.as_int().unwrap(), *f))
        }
        (Value::Str(x), Value::Str(y)) => Ok(Some(x.cmp(y))),
        (Value::List(x), Value::List(y)) => {
            let (x, y) = (x.borrow().clone(), y.borrow().clone());
            seq_cmp(&x, &y, op)
        }
        (Value::Tuple(x), Value::Tuple(y)) => seq_cmp(x, y, op),
        (Value::Set(_) | Value::DictView(_), Value::Set(_) | Value::DictView(_)) => {
            let (Some(x), Some(y)) = (set_of(a), set_of(b)) else {
                return Err(not_supported(op, a, b));
            };
            let sub = x.map.keys().all(|k| y.contains(k));
            let sup = y.map.keys().all(|k| x.contains(k));
            // Subset order: only the relation asked for is meaningful.
            Ok(match (sub, sup) {
                (true, true) => Some(Ordering::Equal),
                (true, false) => Some(Ordering::Less),
                (false, true) => Some(Ordering::Greater),
                (false, false) => None,
            })
        }
        (Value::Object(_), _) | (_, Value::Object(_)) => object_cmp(a, b, op),
        _ => Err(not_supported(op, a, b)),
    }
}

/// The order of two values one of which is a native object, by its `<`
/// and `>` (sorting, `min`, `max`).
fn object_cmp(a: &Value, b: &Value, op: CmpOp) -> Result<Option<Ordering>, NativeError> {
    let ask = |op: CmpOp| -> Option<Result<bool, NativeError>> {
        let r = match (a, b) {
            (Value::Object(o), _) => o.compare(op, b, false),
            (_, Value::Object(o)) => o.compare(op, a, true),
            _ => None,
        }?;
        Some(r.map(|v| v.truthy()))
    };
    match (ask(CmpOp::Lt), ask(CmpOp::Gt)) {
        (Some(lt), Some(gt)) => Ok(Some(match (lt?, gt?) {
            (true, _) => Ordering::Less,
            (_, true) => Ordering::Greater,
            _ => Ordering::Equal,
        })),
        _ => Err(not_supported(op, a, b)),
    }
}

fn not_supported(op: CmpOp, a: &Value, b: &Value) -> NativeError {
    NativeError::type_error(format!(
        "'{}' not supported between instances of '{}' and '{}'",
        op.symbol(),
        a.type_name(),
        b.type_name()
    ))
}

fn seq_cmp(x: &[Value], y: &[Value], op: CmpOp) -> Result<Option<Ordering>, NativeError> {
    let Some(_nested) = memory::nested() else {
        return Ok(None);
    };
    for (a, b) in x.iter().zip(y) {
        if a.is(b) || eq(a, b) {
            continue;
        }
        return partial_cmp(a, b, op);
    }
    Ok(Some(x.len().cmp(&y.len())))
}

/// `a < b` (the operator used by sorting, min and max).
pub fn lt(a: &Value, b: &Value) -> Result<bool, NativeError> {
    Ok(partial_cmp(a, b, CmpOp::Lt)? == Some(Ordering::Less))
}

/// `x in container` for the built-in containers (iterators are handled by
/// the interpreter).
pub fn contains(container: &Value, x: &Value) -> Result<bool, NativeError> {
    match container {
        Value::Str(s) => match x {
            Value::Str(sub) => Ok(s.contains(&**sub)),
            _ => Err(NativeError::type_error(format!(
                "'in <string>' requires string as left operand, not {}",
                x.type_name()
            ))),
        },
        Value::List(l) => Ok(l.borrow().iter().any(|v| v.is(x) || eq(v, x))),
        Value::Tuple(t) => Ok(t.iter().any(|v| v.is(x) || eq(v, x))),
        Value::Dict(d) => {
            let k = Key::of(x).ok_or_else(|| unhashable(x))?;
            Ok(d.borrow().map.contains_key(&k))
        }
        Value::Set(s) => {
            let k = Key::of(x).ok_or_else(|| unhashable(x))?;
            Ok(s.borrow().contains(&k))
        }
        Value::DictView(view) => {
            let d = view.1.borrow();
            match view.0 {
                ViewKind::Keys => {
                    let k = Key::of(x).ok_or_else(|| unhashable(x))?;
                    Ok(d.map.contains_key(&k))
                }
                ViewKind::Values => Ok(d.values().iter().any(|v| eq(v, x))),
                ViewKind::Items => Ok(d.items().iter().any(|v| eq(v, x))),
            }
        }
        Value::Range(r) => {
            let Some(i) = x.as_int().or_else(|| match x {
                Value::Float(f) if f.fract() == 0.0 => Some(*f as i64),
                _ => None,
            }) else {
                return Ok(false);
            };
            let (start, stop, step) = **r;
            Ok(if step > 0 {
                i >= start && i < stop && (i - start) % step == 0
            } else {
                i <= start && i > stop && (start - i) % (-step) == 0
            })
        }
        other => Err(NativeError::type_error(format!(
            "argument of type '{}' is not iterable",
            other.type_name()
        ))),
    }
}

pub fn unhashable(v: &Value) -> NativeError {
    // A tuple is unhashable because of something in it (the levels are
    // bounded: a tuple can be nested without end).
    let mut v = v;
    for _ in 0..32 {
        let Value::Tuple(t) = v else { break };
        let Some(inner) = t.iter().find(|x| Key::of(x).is_none()) else {
            break;
        };
        v = inner;
    }
    NativeError::type_error(format!("unhashable type: '{}'", v.type_name()))
}

/// The dict key of `v`, or the TypeError CPython raises.
pub fn key_of(v: &Value) -> Result<Key, NativeError> {
    Key::of(v).ok_or_else(|| unhashable(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_division_and_modulo_round_like_python() {
        assert_eq!(int_floordiv(7, 2).unwrap(), 3);
        assert_eq!(int_floordiv(-7, 2).unwrap(), -4);
        assert_eq!(int_floordiv(7, -2).unwrap(), -4);
        assert_eq!(int_mod(-7, 2).unwrap(), 1);
        assert_eq!(int_mod(7, -2).unwrap(), -1);
        assert_eq!(float_divmod(-7.5, 2.0), (-4.0, 0.5));
        assert_eq!(float_divmod(7.5, -2.0), (-4.0, -0.5));
    }

    #[test]
    fn int_float_comparison_is_exact() {
        assert_eq!(cmp_int_float(1, 1.0), Some(Ordering::Equal));
        assert_eq!(cmp_int_float(1, 1.5), Some(Ordering::Less));
        assert_eq!(cmp_int_float(2, 1.5), Some(Ordering::Greater));
        assert_eq!(cmp_int_float(-2, -1.5), Some(Ordering::Less));
        assert_eq!(
            cmp_int_float(9007199254740993, 9007199254740992.0),
            Some(Ordering::Greater)
        );
        assert_eq!(cmp_int_float(0, f64::NAN), None);
    }

    #[test]
    fn overflow_is_an_error_not_a_wrong_number() {
        let l = Limits::default();
        let e = binary(BinOp::Mul, &Value::Int(i64::MAX), &Value::Int(2), &l).unwrap_err();
        assert_eq!(e.kind, ExcKind::OverflowError);
        let e = binary(BinOp::Pow, &Value::Int(10), &Value::Int(30), &l).unwrap_err();
        assert_eq!(e.kind, ExcKind::OverflowError);
    }
}

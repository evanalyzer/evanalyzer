//! # series
//!
//! `pandas.Series`: a column with row labels and a name. Arithmetic and
//! comparisons work per value (two series are aligned by their labels
//! like pandas when the labels differ), aggregations skip missing values,
//! and the dtype rules follow pandas (a missing value makes `int64`
//! `float64`; `/` gives floats; comparisons give `bool`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, DType, is_missing, nan, order};
use super::index::{Index, Labels, index_value};
use super::{fmt, frame_of, ndarray_value, new_frame, no_method, np_sum, series_of};
use crate::ast::{BinOp, CmpOp, UnaryOp};
use crate::host::{Args, Asked, CallCtx, NativeError, NativeObject};
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::{ExcKind, Value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub(crate) struct SeriesData {
    pub(crate) col: Col,
    pub(crate) index: Index,
    /// `None`: no name.
    pub(crate) name: Value,
}

pub(crate) struct SeriesObj(pub(crate) RefCell<SeriesData>);

pub(crate) fn series_value(col: Col, index: Index, name: Value) -> Value {
    crate::memory::cells(col.len());
    Value::Object(Rc::new(SeriesObj(RefCell::new(SeriesData {
        col,
        index,
        name,
    }))))
}

fn name_text(name: &Value) -> Option<String> {
    match name {
        Value::None => None,
        other => Some(crate::format::to_str(other)),
    }
}

/// The other side of an operation.
pub(crate) enum Operand {
    Scalar(Value),
    Series(SeriesData),
    Values(Vec<Value>),
}

/// The rows of a list of labels (`s[["a", "b"]]`, `s[other_series]`: its
/// values); `None`: the key is no list.
fn label_rows(index: &Index, key: &Value) -> Result<Option<Vec<usize>>, NativeError> {
    let labels = match operand(key) {
        Operand::Values(labels) => labels,
        Operand::Series(o) => o.col.values(),
        Operand::Scalar(_) => return Ok(None),
    };
    labels
        .iter()
        .map(|l| {
            index
                .position(l)
                .ok_or_else(|| NativeError::missing_key(l.clone()))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

pub(crate) fn operand(v: &Value) -> Operand {
    if let Some(s) = series_of(v) {
        return Operand::Series(s);
    }
    match v {
        Value::List(l) => Operand::Values(l.borrow().clone()),
        Value::Tuple(t) => Operand::Values(t.to_vec()),
        Value::Object(o) if let Some(a) = o.as_any().downcast_ref::<super::NdArray>() => {
            Operand::Values(a.0.values())
        }
        other => Operand::Scalar(other.clone()),
    }
}

/// Positions of `b`'s labels in the union with `a` (pandas aligns two
/// series with different labels on their sorted union).
fn align(a: &SeriesData, b: &SeriesData) -> (Index, Vec<Option<usize>>, Vec<Option<usize>>) {
    let la = a.index.all();
    let lb = b.index.all();
    let mut union: Vec<Value> = la.clone();
    for x in &lb {
        if !union.iter().any(|y| crate::ops::eq(x, y)) {
            union.push(x.clone());
        }
    }
    union.sort_by(order);
    let pos = |labels: &[Value], x: &Value| labels.iter().position(|y| crate::ops::eq(x, y));
    let ia = union.iter().map(|x| pos(&la, x)).collect();
    let ib = union.iter().map(|x| pos(&lb, x)).collect();
    let name = if a.index.names == b.index.names {
        a.index.names.clone()
    } else {
        vec![None; a.index.levels()]
    };
    (
        Index {
            labels: Labels::Values(union),
            names: name,
        },
        ia,
        ib,
    )
}

fn arith(op: BinOp, a: &Value, b: &Value) -> Result<Value, NativeError> {
    if is_missing(a) || is_missing(b) {
        return Ok(match op {
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => Value::Bool(false),
            _ => nan(),
        });
    }
    // numpy float rules: division by zero is inf / NaN, not an error.
    if let (Some(x), Some(y)) = (a.as_f64(), b.as_f64())
        && !matches!(a, Value::Str(_))
        && !matches!(b, Value::Str(_))
    {
        let ints = matches!(a, Value::Int(_) | Value::Bool(_))
            && matches!(b, Value::Int(_) | Value::Bool(_));
        match op {
            BinOp::Div => return Ok(Value::Float(x / y)),
            BinOp::FloorDiv | BinOp::Mod if y == 0.0 => {
                return Ok(Value::Float(if op == BinOp::Mod || x == 0.0 {
                    f64::NAN
                } else {
                    x / y
                }));
            }
            BinOp::FloorDiv if !ints => return Ok(Value::Float((x / y).floor())),
            BinOp::Mod if !ints => {
                let r = x % y;
                return Ok(Value::Float(if r != 0.0 && (r < 0.0) != (y < 0.0) {
                    r + y
                } else {
                    r
                }));
            }
            BinOp::Pow if !ints => return Ok(Value::Float(x.powf(y))),
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor
                if matches!(a, Value::Bool(_)) && matches!(b, Value::Bool(_)) =>
            {
                let (p, q) = (a.truthy(), b.truthy());
                return Ok(Value::Bool(match op {
                    BinOp::BitAnd => p & q,
                    BinOp::BitOr => p | q,
                    _ => p ^ q,
                }));
            }
            _ => {}
        }
    }
    crate::ops::binary(op, a, b, &crate::host::Limits::unlimited_operations())
}

/// `a op b` per value.
fn arith_cols(op: BinOp, a: &Col, b: &Col) -> Result<Col, NativeError> {
    let n = a.len();
    // Fast paths: whole numbers stay whole except for `/`, every other pair
    // of number columns is calculated in floats.
    match (a, b, op) {
        (Col::Int(x), Col::Int(y), BinOp::Add | BinOp::Sub | BinOp::Mul) => {
            let f: fn(i64, i64) -> i64 = match op {
                BinOp::Add => i64::wrapping_add,
                BinOp::Sub => i64::wrapping_sub,
                _ => i64::wrapping_mul,
            };
            return Ok(Col::Int(x.iter().zip(y).map(|(p, q)| f(*p, *q)).collect()));
        }
        (
            Col::Int(_) | Col::Float(_),
            Col::Int(_) | Col::Float(_),
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div,
        ) => {
            let f: fn(f64, f64) -> f64 = match op {
                BinOp::Add => |p, q| p + q,
                BinOp::Sub => |p, q| p - q,
                BinOp::Mul => |p, q| p * q,
                _ => |p, q| p / q,
            };
            return Ok(Col::Float(match (a, b) {
                (Col::Float(x), Col::Float(y)) => x.iter().zip(y).map(|(p, q)| f(*p, *q)).collect(),
                (Col::Float(x), Col::Int(y)) => {
                    x.iter().zip(y).map(|(p, q)| f(*p, *q as f64)).collect()
                }
                (Col::Int(x), Col::Float(y)) => {
                    x.iter().zip(y).map(|(p, q)| f(*p as f64, *q)).collect()
                }
                (Col::Int(x), Col::Int(y)) => x
                    .iter()
                    .zip(y)
                    .map(|(p, q)| f(*p as f64, *q as f64))
                    .collect(),
                _ => unreachable!("number columns"),
            }));
        }
        _ => {}
    }
    if op == BinOp::Pow
        && let (Col::Int(_), Col::Int(y)) = (a, b)
        && y.iter().any(|e| *e < 0)
    {
        return Err(NativeError::value_error(
            "Integers to negative integer powers are not allowed.",
        ));
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(arith(op, &a.get(i), &b.get(i))?);
    }
    let col = Col::from_values(out);
    // Keep the numeric dtype numpy would give.
    Ok(match (a.dtype(), b.dtype(), &col) {
        (DType::Obj, _, _) | (_, DType::Obj, _) => col,
        (_, _, Col::Int(v)) if matches!(op, BinOp::Div) => {
            Col::Float(v.iter().map(|x| *x as f64).collect())
        }
        (DType::Float, _, Col::Int(v)) | (_, DType::Float, Col::Int(v)) => {
            Col::Float(v.iter().map(|x| *x as f64).collect())
        }
        _ => col,
    })
}

/// `a op b` of two values - text and a number have no order, as in Python.
fn cmp_values(op: CmpOp, a: &Value, b: &Value) -> Result<bool, NativeError> {
    if is_missing(a) || is_missing(b) {
        return Ok(op == CmpOp::NotEq);
    }
    Ok(match op {
        CmpOp::Eq => crate::ops::eq(a, b),
        CmpOp::NotEq => !crate::ops::eq(a, b),
        _ => crate::ops::partial_cmp(a, b, op)?.is_some_and(|o| match op {
            CmpOp::Lt => o.is_lt(),
            CmpOp::LtE => o.is_le(),
            CmpOp::Gt => o.is_gt(),
            _ => o.is_ge(),
        }),
    })
}

/// `a op b` per value.
fn cmp_cols(op: CmpOp, a: &Col, b: &Col) -> Result<Vec<bool>, NativeError> {
    // Fast path: floats and whole numbers a float holds exactly. NaN is
    // unequal to everything, as a missing value is.
    const EXACT: u64 = 1 << 53;
    let exact = |c: &Col| match c {
        Col::Float(_) => true,
        Col::Int(v) => v.iter().all(|x| x.unsigned_abs() <= EXACT),
        _ => false,
    };
    if exact(a) && exact(b) {
        let f: fn(f64, f64) -> bool = match op {
            CmpOp::Eq => |p, q| p == q,
            CmpOp::NotEq => |p, q| p != q,
            CmpOp::Lt => |p, q| p < q,
            CmpOp::LtE => |p, q| p <= q,
            CmpOp::Gt => |p, q| p > q,
            CmpOp::GtE => |p, q| p >= q,
            _ => return cmp_each(op, a, b),
        };
        return Ok(match (a, b) {
            (Col::Float(x), Col::Float(y)) => x.iter().zip(y).map(|(p, q)| f(*p, *q)).collect(),
            (Col::Float(x), Col::Int(y)) => {
                x.iter().zip(y).map(|(p, q)| f(*p, *q as f64)).collect()
            }
            (Col::Int(x), Col::Float(y)) => {
                x.iter().zip(y).map(|(p, q)| f(*p as f64, *q)).collect()
            }
            (Col::Int(x), Col::Int(y)) => x
                .iter()
                .zip(y)
                .map(|(p, q)| f(*p as f64, *q as f64))
                .collect(),
            _ => unreachable!("number columns"),
        });
    }
    cmp_each(op, a, b)
}

fn cmp_each(op: CmpOp, a: &Col, b: &Col) -> Result<Vec<bool>, NativeError> {
    // Texts and mixed values: compared in place.
    if let (Col::Obj(x), Col::Obj(y)) = (a, b) {
        let mut out = Vec::with_capacity(x.len());
        for (p, q) in x.iter().zip(y) {
            out.push(cmp_values(op, p, q)?);
        }
        return Ok(out);
    }
    let mut out = Vec::with_capacity(a.len());
    for i in 0..a.len() {
        out.push(cmp_values(op, &a.get(i), &b.get(i))?);
    }
    Ok(out)
}

impl SeriesData {
    /// `s[rows] = value`: one value for every row, a list in the rows'
    /// order or a series by label.
    /// `value` is read before the series is borrowed to be written, as it
    /// can be the series itself (`s[s > 0] = s * 2`).
    pub(crate) fn assign(&mut self, rows: &[usize], value: Operand) -> Result<(), NativeError> {
        let values: Vec<Value> = match value {
            Operand::Scalar(v) => vec![v; rows.len()],
            Operand::Values(v) => v,
            Operand::Series(o) => rows
                .iter()
                .map(|r| {
                    o.index
                        .position(&self.index.get(*r))
                        .map_or_else(nan, |p| o.col.get(p))
                })
                .collect(),
        };
        if values.len() != rows.len() {
            return Err(NativeError::value_error(
                "cannot set using a list-like indexer with a different length than the value",
            ));
        }
        for (r, v) in rows.iter().zip(values) {
            self.col.set(*r, v);
        }
        Ok(())
    }

    pub(crate) fn len(&self) -> usize {
        self.col.len()
    }

    fn with(&self, col: Col) -> Value {
        series_value(col, self.index.clone(), self.name.clone())
    }

    /// `self op other` (`reflected`: `other op self`).
    pub(crate) fn binary(
        &self,
        op: BinOp,
        other: &Value,
        reflected: bool,
    ) -> Result<Value, NativeError> {
        let (a, b, index) = match operand(other) {
            Operand::Scalar(v) => (
                self.col.clone(),
                Col::repeat(&v, self.len()),
                self.index.clone(),
            ),
            Operand::Values(v) => {
                if v.len() != self.len() {
                    return Err(NativeError::value_error(format!(
                        "operands could not be broadcast together with shapes ({},) ({},)",
                        self.len(),
                        v.len()
                    )));
                }
                (self.col.clone(), Col::from_values(v), self.index.clone())
            }
            Operand::Series(o) => {
                if self.index.same(&o.index) {
                    (self.col.clone(), o.col.clone(), self.index.clone())
                } else {
                    let (idx, ia, ib) = align(self, &o);
                    (self.col.take_opt(&ia), o.col.take_opt(&ib), idx)
                }
            }
        };
        let (a, b) = if reflected { (b, a) } else { (a, b) };
        let col = arith_cols(op, &a, &b)?;
        Ok(series_value(col, index, self.name_with(other)))
    }

    pub(crate) fn compare(
        &self,
        op: CmpOp,
        other: &Value,
        reflected: bool,
    ) -> Result<Value, NativeError> {
        let (b, index) = match operand(other) {
            Operand::Scalar(v) => (Col::repeat(&v, self.len()), self.index.clone()),
            Operand::Values(v) => {
                if v.len() != self.len() {
                    return Err(NativeError::value_error(
                        "('Lengths must match to compare', ...)",
                    ));
                }
                (Col::from_values(v), self.index.clone())
            }
            Operand::Series(o) => {
                if !self.index.same(&o.index) {
                    return Err(NativeError::value_error(
                        "Can only compare identically-labeled Series objects",
                    ));
                }
                (o.col, self.index.clone())
            }
        };
        let flip = |op: CmpOp| match op {
            CmpOp::Lt => CmpOp::Gt,
            CmpOp::LtE => CmpOp::GtE,
            CmpOp::Gt => CmpOp::Lt,
            CmpOp::GtE => CmpOp::LtE,
            o => o,
        };
        let op = if reflected { flip(op) } else { op };
        let out = cmp_cols(op, &self.col, &b)?;
        Ok(series_value(Col::Bool(out), index, self.name_with(other)))
    }

    /// The name of the result with `other`: kept unless that is a series
    /// of another name.
    fn name_with(&self, other: &Value) -> Value {
        match series_of(other) {
            Some(o) if !crate::ops::eq(&o.name, &self.name) => Value::None,
            _ => self.name.clone(),
        }
    }

    fn floats(&self) -> Result<Vec<f64>, NativeError> {
        self.col
            .to_float()
            .map(|v| v.into_iter().filter(|x| !x.is_nan()).collect())
            .ok_or_else(|| {
                NativeError::type_error(format!("Could not convert {} to numeric", self.preview()))
            })
    }

    fn preview(&self) -> String {
        let vals: Vec<String> = self
            .col
            .values()
            .iter()
            .take(5)
            .map(crate::format::to_str)
            .collect();
        vals.join("")
    }

    pub(crate) fn sum(&self) -> Result<Value, NativeError> {
        Ok(match &self.col {
            Col::Int(v) => Value::Int(v.iter().fold(0i64, |a, b| a.wrapping_add(*b))),
            Col::Bool(v) => Value::Int(v.iter().filter(|b| **b).count() as i64),
            Col::Float(_) => Value::Float(np_sum(&nan_zeroed(&self.col).0)),
            Col::Obj(v) => {
                let items: Vec<&Value> = v.iter().filter(|x| !is_missing(x)).collect();
                if items.iter().all(|x| matches!(x, Value::Str(_))) {
                    let mut s = String::new();
                    for x in items {
                        s.push_str(x.as_str().unwrap_or(""));
                    }
                    return Ok(if s.is_empty() && v.is_empty() {
                        Value::Int(0)
                    } else {
                        str_value(s)
                    });
                }
                self.floats()?;
                Value::Float(np_sum(&nan_zeroed(&self.col).0))
            }
        })
    }

    /// pandas `nanmean`: the pairwise sum with missing values as 0,
    /// divided by the count.
    pub(crate) fn mean(&self) -> Result<Value, NativeError> {
        self.floats()?;
        let (v, n) = nan_zeroed(&self.col);
        Ok(Value::Float(if n == 0 {
            f64::NAN
        } else {
            np_sum(&v) / n as f64
        }))
    }

    pub(crate) fn median(&self) -> Result<Value, NativeError> {
        let mut v = self.floats()?;
        Ok(Value::Float(median(&mut v)))
    }

    pub(crate) fn var(&self, ddof: i64) -> Result<Value, NativeError> {
        self.floats()?;
        let (v, n) = nan_zeroed(&self.col);
        Ok(Value::Float(nanvar(&v, &self.col, n, ddof)))
    }

    pub(crate) fn extreme(&self, max: bool) -> Result<Value, NativeError> {
        let valid = self.col.valid();
        let mut best: Option<Value> = None;
        for i in valid {
            let v = self.col.get(i);
            best = Some(match best {
                None => v,
                Some(b) => {
                    let o = crate::ops::partial_cmp(&v, &b, CmpOp::Lt).map_err(|_| {
                        NativeError::type_error(format!(
                            "'{}' not supported between instances of '{}' and '{}'",
                            if max { ">" } else { "<" },
                            v.type_name(),
                            b.type_name()
                        ))
                    })?;
                    let better = match o {
                        Some(o) => {
                            if max {
                                o.is_gt()
                            } else {
                                o.is_lt()
                            }
                        }
                        None => false,
                    };
                    if better { v } else { b }
                }
            });
        }
        Ok(best.unwrap_or_else(nan))
    }

    pub(crate) fn count(&self) -> usize {
        self.col.valid().len()
    }

    pub(crate) fn nunique(&self, dropna: bool) -> usize {
        let mut seen: Vec<Value> = Vec::new();
        let mut na = false;
        for v in self.col.values() {
            if is_missing(&v) {
                na = true;
                continue;
            }
            if !seen.iter().any(|x| crate::ops::eq(x, &v)) {
                seen.push(v);
            }
        }
        seen.len() + usize::from(na && !dropna)
    }

    /// The distinct values in order of appearance.
    pub(crate) fn unique(&self) -> Col {
        let mut seen: Vec<Value> = Vec::new();
        let mut na: Option<Value> = None;
        let mut out = Vec::new();
        for v in self.col.values() {
            if is_missing(&v) {
                if na.is_none() {
                    na = Some(v.clone());
                    out.push(v);
                }
                continue;
            }
            if !seen.iter().any(|x| crate::ops::eq(x, &v)) {
                seen.push(v.clone());
                out.push(v);
            }
        }
        match self.col.dtype() {
            DType::Obj => Col::Obj(out),
            _ => {
                let c = Col::from_values(out);
                if self.col.dtype() == DType::Float && c.dtype() == DType::Int {
                    Col::Float(c.to_float().unwrap_or_default())
                } else {
                    c
                }
            }
        }
    }

    pub(crate) fn quantile(&self, q: f64) -> Result<f64, NativeError> {
        let mut v = self.floats()?;
        Ok(quantile(&mut v, q))
    }

    pub(crate) fn take(&self, idx: &[usize]) -> SeriesData {
        SeriesData {
            col: self.col.take(idx),
            index: self.index.take(idx),
            name: self.name.clone(),
        }
    }

    /// The rows where `mask` is true (a bool series aligned by label, or
    /// a list of bools).
    pub(crate) fn mask_rows(
        index: &Index,
        mask: &Value,
    ) -> Result<Option<Vec<usize>>, NativeError> {
        let bools: Vec<bool> = match operand(mask) {
            Operand::Series(m) => {
                if m.col.dtype() != DType::Bool {
                    return Ok(None);
                }
                if m.index.same(index) {
                    match &m.col {
                        Col::Bool(b) => b.clone(),
                        _ => return Ok(None),
                    }
                } else {
                    let mut out = Vec::with_capacity(index.len());
                    for i in 0..index.len() {
                        let label = index.get(i);
                        match m.index.position(&label) {
                            Some(p) => out.push(m.col.get(p).truthy()),
                            None => {
                                return Err(NativeError::new(
                                    ExcKind::Exception,
                                    "Unalignable boolean Series provided as indexer (index of the boolean Series and of the indexed object do not match).",
                                ));
                            }
                        }
                    }
                    out
                }
            }
            Operand::Values(v)
                if !v.is_empty() && v.iter().all(|x| matches!(x, Value::Bool(_))) =>
            {
                if v.len() != index.len() {
                    return Err(NativeError::index_error(format!(
                        "Boolean index has wrong length: {} instead of {}",
                        v.len(),
                        index.len()
                    )));
                }
                v.iter().map(Value::truthy).collect()
            }
            _ => return Ok(None),
        };
        Ok(Some((0..bools.len()).filter(|i| bools[*i]).collect()))
    }

    pub(crate) fn repr(&self) -> String {
        fmt::series_to_string(
            &self.col,
            &self.index,
            name_text(&self.name).as_deref(),
            true,
        )
    }
}

pub(crate) fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// The column as floats with missing values as 0 (pandas fills them
/// before numpy's sum) and the count of present values.
pub(crate) fn nan_zeroed(col: &Col) -> (Vec<f64>, usize) {
    let v = col.to_float().unwrap_or_default();
    let n = v.iter().filter(|x| !x.is_nan()).count();
    (
        v.into_iter()
            .map(|x| if x.is_nan() { 0.0 } else { x })
            .collect(),
        n,
    )
}

/// pandas `nanvar` on zero-filled values: `avg = sum / n`, then the
/// pairwise sum of `(avg - x)²` over the present values.
fn nanvar(zeroed: &[f64], col: &Col, n: usize, ddof: i64) -> f64 {
    let d = n as i64 - ddof;
    if d <= 0 {
        return f64::NAN;
    }
    let avg = np_sum(zeroed) / n as f64;
    let sq: Vec<f64> = zeroed
        .iter()
        .enumerate()
        .map(|(i, x)| {
            if col.is_na(i) {
                0.0
            } else {
                (avg - x) * (avg - x)
            }
        })
        .collect();
    np_sum(&sq) / d as f64
}

/// The variance of present values (numpy order of operations).
pub(crate) fn variance(v: &[f64], ddof: i64) -> f64 {
    let d = v.len() as i64 - ddof;
    if d <= 0 {
        return f64::NAN;
    }
    let avg = np_sum(v) / v.len() as f64;
    let sq: Vec<f64> = v.iter().map(|x| (avg - x) * (avg - x)).collect();
    np_sum(&sq) / d as f64
}

/// Linear interpolation like numpy / pandas.
pub(crate) fn quantile(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return f64::NAN;
    }
    let pos = q * (n - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    let frac = pos - lo as f64;
    let (a, b) = (v[lo], v[hi]);
    // numpy `_lerp`: from the nearer end.
    if frac >= 0.5 {
        b - (b - a) * (1.0 - frac)
    } else {
        a + (b - a) * frac
    }
}

/// numpy's `round(x, decimals)` (halves to even after scaling).
pub(crate) fn round_to(x: f64, decimals: i64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    if decimals >= 0 {
        let p = 10f64.powi(decimals as i32);
        let y = (x * p).round_ties_even() / p;
        if y.is_finite() { y } else { x }
    } else {
        let p = 10f64.powi((-decimals) as i32);
        (x / p).round_ties_even() * p
    }
}

/// The dtype a name or type asks for (`astype`).
pub(crate) fn dtype_arg(v: &Value) -> Result<DType, NativeError> {
    use crate::value::Ty;
    Ok(match v {
        Value::Type(t) => match **t {
            Ty::Int => DType::Int,
            Ty::Float => DType::Float,
            Ty::Bool => DType::Bool,
            Ty::Str => DType::Obj,
            _ => {
                return Err(NativeError::type_error(format!(
                    "data type '{}' not understood",
                    t.name()
                )));
            }
        },
        Value::Str(s) => match &**s {
            "int" | "int64" | "int32" | "Int64" => DType::Int,
            "float" | "float64" | "float32" | "Float64" => DType::Float,
            "bool" | "boolean" => DType::Bool,
            "str" | "object" | "string" => DType::Obj,
            other => {
                return Err(NativeError::type_error(format!(
                    "data type '{other}' not understood"
                )));
            }
        },
        other => {
            return Err(NativeError::type_error(format!(
                "data type '{}' not understood",
                crate::format::to_str(other)
            )));
        }
    })
}

pub(crate) fn astype(col: &Col, dtype: DType, to_str: bool) -> Result<Col, NativeError> {
    Ok(match dtype {
        DType::Float => match col.to_float() {
            Some(v) => Col::Float(v),
            None => {
                let mut out = Vec::with_capacity(col.len());
                for v in col.values() {
                    out.push(match &v {
                        Value::Str(s) => crate::builtins::parse_float(s).ok_or_else(|| {
                            NativeError::value_error(format!(
                                "could not convert string to float: {}",
                                crate::format::repr(&v)
                            ))
                        })?,
                        x => x.as_f64().unwrap_or(f64::NAN),
                    });
                }
                Col::Float(out)
            }
        },
        DType::Int => {
            let mut out = Vec::with_capacity(col.len());
            for v in col.values() {
                out.push(match &v {
                    Value::Int(i) => *i,
                    Value::Bool(b) => *b as i64,
                    Value::Float(f) if f.is_finite() => f.trunc() as i64,
                    Value::Float(_) | Value::None => {
                        return Err(NativeError::new(
                            ExcKind::ValueError,
                            "Cannot convert non-finite values (NA or inf) to integer",
                        ));
                    }
                    Value::Str(s) => s.trim().parse::<i64>().map_err(|_| {
                        NativeError::value_error(format!(
                            "invalid literal for int() with base 10: {}",
                            crate::format::repr(&v)
                        ))
                    })?,
                    other => {
                        return Err(NativeError::type_error(format!(
                            "int() argument must be a string or a number, not '{}'",
                            other.type_name()
                        )));
                    }
                });
            }
            Col::Int(out)
        }
        DType::Bool => Col::Bool(col.values().iter().map(Value::truthy).collect()),
        DType::Obj => {
            if to_str {
                Col::Obj(
                    col.values()
                        .iter()
                        .map(|v| match v {
                            Value::Float(f) if f.is_nan() => str_value("nan"),
                            other => str_value(crate::format::to_str(other)),
                        })
                        .collect(),
                )
            } else {
                Col::Obj(col.values())
            }
        }
    })
}

impl NativeObject for SeriesObj {
    fn type_name(&self) -> &str {
        "Series"
    }

    fn repr(&self) -> String {
        self.0.borrow().repr()
    }

    fn refused(&self, what: &Asked<'_>) -> Option<NativeError> {
        (*what == Asked::Truth).then(|| {
            NativeError::value_error(
                "The truth value of a Series is ambiguous. Use a.empty, a.any() or a.all().",
            )
        })
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        let s = self.0.borrow();
        Some(match name {
            "name" => s.name.clone(),
            "index" => index_value(&s.index),
            "values" => ndarray_value(s.col.clone()),
            "dtype" => str_value(s.col.dtype().name()),
            "size" => Value::Int(s.len() as i64),
            "shape" => Value::tuple(vec![Value::Int(s.len() as i64)]),
            "empty" => Value::Bool(s.len() == 0),
            "str" => {
                if s.col.dtype() != DType::Obj {
                    return Some(Value::Object(Rc::new(super::Refusal(
                        "Can only use .str accessor with string values!".into(),
                    ))));
                }
                Value::Object(Rc::new(super::strings::StrAccessor(s.clone())))
            }
            "is_unique" => Value::Bool(s.nunique(false) == s.len()),
            _ => return None,
        })
    }

    fn get_view(self: Rc<Self>, name: &str) -> Option<Value> {
        let positional = match name {
            "loc" => false,
            "iloc" => true,
            _ => return None,
        };
        Some(Value::Object(Rc::new(super::frame::SeriesIndexer {
            series: self,
            positional,
        })))
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        let s = self.0.borrow();
        Some((|| {
            let sliced = super::frame::slice_key(&s.index, key)?;
            if let Some(rows) =
                sliced.map_or_else(|| SeriesData::mask_rows(&s.index, key), |r| Ok(Some(r)))?
            {
                let t = s.take(&rows);
                return Ok(series_value(t.col, t.index, t.name));
            }
            if let Some(rows) = label_rows(&s.index, key)? {
                let t = s.take(&rows);
                return Ok(series_value(t.col, t.index, t.name));
            }
            match s.index.position(key) {
                Some(p) => Ok(s.col.get(p)),
                None => Err(NativeError::missing_key(key.clone())),
            }
        })())
    }

    fn takes_slices(&self) -> bool {
        true
    }

    fn set_item(&self, key: Value, value: Value) -> Option<Result<(), NativeError>> {
        // Key and value can be the series itself: both are read before the
        // series is borrowed to be written.
        let value = operand(&value);
        Some((|| {
            let s = self.0.borrow();
            let sliced = super::frame::slice_key(&s.index, &key)?;
            let rows = match sliced
                .map_or_else(|| SeriesData::mask_rows(&s.index, &key), |r| Ok(Some(r)))?
            {
                Some(r) => r,
                None => match label_rows(&s.index, &key)? {
                    Some(r) => r,
                    None => vec![
                        s.index
                            .position(&key)
                            .ok_or_else(|| NativeError::missing_key(key.clone()))?,
                    ],
                },
            };
            drop(s);
            self.0.borrow_mut().assign(&rows, value)
        })())
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(self.0.borrow().col.values()))
    }

    fn len(&self) -> Option<usize> {
        Some(self.0.borrow().len())
    }

    fn contains(&self, x: &Value) -> Option<Result<bool, NativeError>> {
        Some(Ok(self.0.borrow().index.position(x).is_some()))
    }

    fn unary(&self, op: UnaryOp) -> Option<Result<Value, NativeError>> {
        let s = self.0.borrow();
        Some(match (op, &s.col) {
            (UnaryOp::Invert, Col::Bool(b)) => {
                Ok(s.with(Col::Bool(b.iter().map(|x| !x).collect())))
            }
            (UnaryOp::Invert, Col::Int(v)) => Ok(s.with(Col::Int(v.iter().map(|x| !x).collect()))),
            (UnaryOp::Neg, Col::Int(v)) => {
                Ok(s.with(Col::Int(v.iter().map(|x| x.wrapping_neg()).collect())))
            }
            (UnaryOp::Neg, Col::Float(v)) => Ok(s.with(Col::Float(v.iter().map(|x| -x).collect()))),
            (UnaryOp::Pos, Col::Int(_) | Col::Float(_)) => Ok(s.with(s.col.clone())),
            _ => Err(NativeError::type_error(format!(
                "bad operand type for unary operator: '{}'",
                s.col.dtype().name()
            ))),
        })
    }

    fn binary_op(
        &self,
        op: BinOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        if frame_of(other).is_some() {
            return None;
        }
        Some(self.0.borrow().binary(op, other, reflected))
    }

    fn compare(
        &self,
        op: CmpOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        if matches!(op, CmpOp::Is | CmpOp::IsNot | CmpOp::In | CmpOp::NotIn) {
            return None;
        }
        Some(self.0.borrow().compare(op, other, reflected))
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        let s = self.0.borrow().clone();
        Some(method(&s, ctx, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::Series, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn method(
    s: &SeriesData,
    ctx: &mut CallCtx<'_>,
    name: &str,
    args: Args,
) -> Result<Value, NativeError> {
    match name {
        "sum" | "mean" | "median" | "min" | "max" | "count" | "std" | "var" => {
            let a = bind(args, name, &["axis", "skipna", "numeric_only", "ddof"], 0)?;
            let ddof = if matches!(a[3], Value::None) {
                1
            } else {
                integer(&a[3], "")?
            };
            // `skipna=False`: a missing value makes the result missing.
            if !flag(&a[1], true) && name != "count" && s.count() < s.col.len() {
                return Ok(nan());
            }
            match name {
                "sum" => s.sum(),
                "mean" => s.mean(),
                "median" => s.median(),
                "min" => s.extreme(false),
                "max" => s.extreme(true),
                "count" => Ok(Value::Int(s.count() as i64)),
                "std" => s
                    .var(ddof)
                    .map(|v| Value::Float(v.as_f64().unwrap_or(f64::NAN).sqrt())),
                _ => s.var(ddof),
            }
        }
        "prod" => {
            let v = s.floats()?;
            Ok(match s.col.dtype() {
                DType::Int | DType::Bool => {
                    Value::Int(v.iter().fold(1i64, |a, b| a.wrapping_mul(*b as i64)))
                }
                _ => Value::Float(v.iter().product()),
            })
        }
        "nunique" => {
            let a = bind(args, name, &["dropna"], 0)?;
            Ok(Value::Int(s.nunique(flag(&a[0], true)) as i64))
        }
        "unique" => {
            bind(args, name, &[], 0)?;
            Ok(ndarray_value(s.unique()))
        }
        "quantile" => {
            let a = bind(args, name, &["q"], 0)?;
            match &a[0] {
                Value::None => Ok(Value::Float(s.quantile(0.5)?)),
                q @ (Value::List(_) | Value::Tuple(_)) => {
                    let qs = ctx.collect(q)?;
                    let mut out = Vec::new();
                    for q in &qs {
                        out.push(s.quantile(crate::stdlib::real(q)?)?);
                    }
                    Ok(series_value(
                        Col::Float(out),
                        Index::values(qs, None),
                        s.name.clone(),
                    ))
                }
                q => Ok(Value::Float(s.quantile(crate::stdlib::real(q)?)?)),
            }
        }
        "idxmax" | "idxmin" => {
            bind(args, name, &[], 0)?;
            let target = s.extreme(name == "idxmax")?;
            for i in s.col.valid() {
                if crate::ops::eq(&s.col.get(i), &target) {
                    return Ok(s.index.get(i));
                }
            }
            Err(NativeError::value_error(format!(
                "attempt to get arg{} of an empty sequence",
                &name[3..]
            )))
        }
        "abs" => Ok(s.with(match &s.col {
            Col::Int(v) => Col::Int(v.iter().map(|x| x.wrapping_abs()).collect()),
            Col::Float(v) => Col::Float(v.iter().map(|x| x.abs()).collect()),
            _ => return Err(NativeError::type_error("bad operand type for abs()")),
        })),
        "round" => {
            let a = bind(args, name, &["decimals"], 0)?;
            let d = if matches!(a[0], Value::None) {
                0
            } else {
                integer(&a[0], "")?
            };
            Ok(s.with(match &s.col {
                Col::Float(v) => Col::Float(v.iter().map(|x| round_to(*x, d)).collect()),
                // numpy rounds ints to tens, hundreds, ... (halves to even).
                Col::Int(v) if d < 0 => {
                    Col::Int(v.iter().map(|x| round_to(*x as f64, d) as i64).collect())
                }
                other => other.clone(),
            }))
        }
        "isna" | "isnull" | "notna" | "notnull" => {
            let want = name.starts_with("is");
            Ok(s.with(Col::Bool(
                (0..s.len()).map(|i| s.col.is_na(i) == want).collect(),
            )))
        }
        "fillna" => {
            let a = bind(args, name, &["value"], 1)?;
            let vals: Vec<Value> = s
                .col
                .values()
                .into_iter()
                .map(|v| if is_missing(&v) { a[0].clone() } else { v })
                .collect();
            Ok(s.with(keep_kind(&s.col, Col::from_values(vals))))
        }
        "dropna" => {
            let rows = s.col.valid();
            let t = s.take(&rows);
            Ok(series_value(t.col, t.index, t.name))
        }
        "isin" => {
            let a = bind(args, name, &["values"], 1)?;
            let values = ctx.collect(&a[0])?;
            Ok(s.with(Col::Bool(
                s.col
                    .values()
                    .iter()
                    .map(|v| {
                        values
                            .iter()
                            .any(|w| crate::ops::eq(v, w) || (is_missing(v) && is_missing(w)))
                    })
                    .collect(),
            )))
        }
        "between" => {
            let a = bind(args, name, &["left", "right", "inclusive"], 2)?;
            let inc = a[2].as_str().unwrap_or("both").to_string();
            let (lo, hi) = (&a[0], &a[1]);
            let out = s
                .col
                .values()
                .iter()
                .map(|v| {
                    let l = if inc == "both" || inc == "left" {
                        cmp_values(CmpOp::GtE, v, lo)?
                    } else {
                        cmp_values(CmpOp::Gt, v, lo)?
                    };
                    let r = if inc == "both" || inc == "right" {
                        cmp_values(CmpOp::LtE, v, hi)?
                    } else {
                        cmp_values(CmpOp::Lt, v, hi)?
                    };
                    Ok(l && r)
                })
                .collect::<Result<_, NativeError>>()?;
            Ok(s.with(Col::Bool(out)))
        }
        "diff" | "shift" => {
            let a = bind(args, name, &["periods", "fill_value"], 0)?;
            let p = if matches!(a[0], Value::None) {
                1
            } else {
                integer(&a[0], "")?
            };
            let n = s.len() as i64;
            let src =
                |i: i64| -> Option<usize> { (0..n).contains(&(i - p)).then_some((i - p) as usize) };
            if name == "shift" {
                let idx: Vec<Option<usize>> = (0..n).map(src).collect();
                if !matches!(a[1], Value::None) {
                    let vals: Vec<Value> = idx
                        .iter()
                        .map(|i| i.map_or_else(|| a[1].clone(), |i| s.col.get(i)))
                        .collect();
                    return Ok(s.with(keep_kind(&s.col, Col::from_values(vals))));
                }
                // Text moves in None, as pandas 2 does.
                if let Col::Obj(v) = &s.col {
                    return Ok(s.with(Col::Obj(
                        idx.iter()
                            .map(|i| i.map_or(Value::None, |i| v[i].clone()))
                            .collect(),
                    )));
                }
                return Ok(s.with(s.col.take_opt(&idx)));
            }
            let f = s.col.to_float().ok_or_else(|| {
                NativeError::type_error("unsupported operand type(s) for -: 'str' and 'str'")
            })?;
            Ok(s.with(Col::Float(
                (0..n)
                    .map(|i| src(i).map_or(f64::NAN, |j| f[i as usize] - f[j]))
                    .collect(),
            )))
        }
        "cumsum" | "cummax" | "cummin" => {
            bind(args, name, &[], 0)?;
            Ok(s.with(match &s.col {
                Col::Int(v) => {
                    let mut acc: Option<i64> = None;
                    Col::Int(
                        v.iter()
                            .map(|x| {
                                let n = match (acc, name) {
                                    (None, _) => *x,
                                    (Some(a), "cumsum") => a.wrapping_add(*x),
                                    (Some(a), "cummax") => a.max(*x),
                                    (Some(a), _) => a.min(*x),
                                };
                                acc = Some(n);
                                n
                            })
                            .collect(),
                    )
                }
                other => {
                    let v = other.to_float().ok_or_else(|| {
                        NativeError::type_error("cumulative operations need numbers")
                    })?;
                    let mut acc: Option<f64> = None;
                    Col::Float(
                        v.iter()
                            .map(|x| {
                                if x.is_nan() {
                                    return f64::NAN;
                                }
                                let n = match (acc, name) {
                                    (None, _) => *x,
                                    (Some(a), "cumsum") => a + x,
                                    (Some(a), "cummax") => a.max(*x),
                                    (Some(a), _) => a.min(*x),
                                };
                                acc = Some(n);
                                n
                            })
                            .collect(),
                    )
                }
            }))
        }
        "rank" => {
            let a = bind(args, name, &["method", "ascending", "pct"], 0)?;
            let method = a[0].as_str().unwrap_or("average").to_string();
            let asc = flag(&a[1], true);
            Ok(s.with(Col::Float(rank(&s.col, &method, asc, flag(&a[2], false))?)))
        }
        "to_list" | "tolist" => Ok(Value::list(s.col.values())),
        "to_dict" => {
            let mut d = crate::value::Dict::default();
            for i in 0..s.len() {
                let k = s.index.get(i);
                d.insert(crate::ops::key_of(&k)?, k, s.col.get(i));
            }
            Ok(Value::dict(d))
        }
        "to_numpy" => Ok(ndarray_value(s.col.clone())),
        "head" | "tail" => {
            let a = bind(args, name, &["n"], 0)?;
            let k = if matches!(a[0], Value::None) {
                5
            } else {
                integer(&a[0], "")?
            };
            let n = s.len() as i64;
            let k = if k < 0 { (n + k).max(0) } else { k.min(n) } as usize;
            let rows: Vec<usize> = if name == "head" {
                (0..k).collect()
            } else {
                (s.len() - k..s.len()).collect()
            };
            let t = s.take(&rows);
            Ok(series_value(t.col, t.index, t.name))
        }
        "sort_values" | "sort_index" => {
            let a = bind(args, name, &["ascending", "na_position"], 0)?;
            let asc = flag(&a[0], true);
            let keys = if name == "sort_values" {
                s.col.values()
            } else {
                s.index.all()
            };
            let keys = [keys];
            check_sortable(&keys)?;
            let rows = sort_rows_na(&keys, &[asc], na_first(&a[1])?);
            let t = s.take(&rows);
            Ok(series_value(t.col, t.index, t.name))
        }
        "value_counts" => {
            let a = bind(args, name, &["normalize", "sort", "ascending", "dropna"], 0)?;
            value_counts(
                s,
                flag(&a[0], false),
                flag(&a[1], true),
                flag(&a[2], false),
                flag(&a[3], true),
            )
        }
        "reset_index" => {
            let a = bind(args, name, &["level", "drop", "name"], 0)?;
            if flag(&a[1], false) {
                return Ok(series_value(
                    s.col.clone(),
                    Index::range(s.len()),
                    s.name.clone(),
                ));
            }
            let mut cols: Vec<(Value, Col)> = s
                .index
                .to_columns()
                .into_iter()
                .map(|(n, c)| (str_value(n), c))
                .collect();
            let col_name = match (&a[2], &s.name) {
                (Value::None, Value::None) => Value::Int(0),
                (Value::None, n) => n.clone(),
                (n, _) => n.clone(),
            };
            cols.push((col_name, s.col.clone()));
            Ok(new_frame(cols, Index::range(s.len())))
        }
        "astype" => {
            let a = bind(args, name, &["dtype"], 1)?;
            let to_str = matches!(&a[0], Value::Type(t) if **t == crate::value::Ty::Str)
                || a[0].as_str() == Some("str");
            Ok(s.with(astype(&s.col, dtype_arg(&a[0])?, to_str)?))
        }
        "apply" | "map" => {
            let a = bind(args, name, &["func", "na_action"], 1)?;
            let mut out = Vec::with_capacity(s.len());
            let skip_na = a[1].as_str() == Some("ignore");
            for v in s.col.values() {
                if skip_na && is_missing(&v) {
                    out.push(v);
                    continue;
                }
                out.push(match &a[0] {
                    Value::Dict(d) => crate::ops::key_of(&v)
                        .ok()
                        .and_then(|k| d.borrow().get(&k).cloned())
                        .unwrap_or_else(nan),
                    f => ctx.call(f, Args::new(vec![v]))?,
                });
            }
            Ok(s.with(Col::from_values(out)))
        }
        "clip" => {
            let a = bind(args, name, &["lower", "upper"], 0)?;
            let lo = a[0].as_f64();
            let hi = a[1].as_f64();
            let f = s
                .col
                .to_float()
                .ok_or_else(|| NativeError::type_error("clip needs numbers"))?;
            let out: Vec<f64> = f
                .iter()
                .map(|x| {
                    let mut y = *x;
                    if let Some(l) = lo
                        && y < l
                    {
                        y = l;
                    }
                    if let Some(h) = hi
                        && y > h
                    {
                        y = h;
                    }
                    y
                })
                .collect();
            Ok(s.with(match &s.col {
                Col::Int(_)
                    if lo.is_none_or(|l| l.fract() == 0.0)
                        && hi.is_none_or(|h| h.fract() == 0.0) =>
                {
                    Col::Int(out.iter().map(|x| *x as i64).collect())
                }
                _ => Col::Float(out),
            }))
        }
        "any" | "all" => {
            let vals: Vec<bool> = s
                .col
                .valid()
                .iter()
                .map(|i| s.col.get(*i).truthy())
                .collect();
            Ok(Value::Bool(if name == "any" {
                vals.iter().any(|b| *b)
            } else {
                vals.iter().all(|b| *b)
            }))
        }
        "copy" => Ok(s.with(s.col.clone())),
        "rename" => {
            let a = bind(args, name, &["index"], 0)?;
            Ok(series_value(s.col.clone(), s.index.clone(), a[0].clone()))
        }
        "to_frame" => {
            let a = bind(args, name, &["name"], 0)?;
            let n = match (&a[0], &s.name) {
                (Value::None, Value::None) => Value::Int(0),
                (Value::None, n) => n.clone(),
                (n, _) => n.clone(),
            };
            Ok(new_frame(vec![(n, s.col.clone())], s.index.clone()))
        }
        "items" => Ok(Value::list(
            (0..s.len())
                .map(|i| Value::tuple(vec![s.index.get(i), s.col.get(i)]))
                .collect(),
        )),
        "keys" => Ok(index_value(&s.index)),
        "describe" => {
            bind(args, name, &[], 0)?;
            let (labels, values) = describe(s)?;
            Ok(series_value(
                values,
                Index::values(labels.into_iter().map(str_value).collect(), None),
                s.name.clone(),
            ))
        }
        "agg" | "aggregate" => {
            let a = bind(args, name, &["func"], 1)?;
            match &a[0] {
                Value::Str(f) => method(s, ctx, f, Args::default()),
                Value::List(_) | Value::Tuple(_) => {
                    let funcs = ctx.collect(&a[0])?;
                    let mut out = Vec::new();
                    for f in &funcs {
                        out.push(match f {
                            Value::Str(n) => method(s, ctx, n, Args::default())?,
                            f => ctx.call(
                                f,
                                Args::new(vec![series_value(
                                    s.col.clone(),
                                    s.index.clone(),
                                    s.name.clone(),
                                )]),
                            )?,
                        });
                    }
                    Ok(series_value(
                        Col::from_values(out),
                        Index::values(funcs, None),
                        s.name.clone(),
                    ))
                }
                f => ctx.call(
                    f,
                    Args::new(vec![series_value(
                        s.col.clone(),
                        s.index.clone(),
                        s.name.clone(),
                    )]),
                ),
            }
        }
        "to_csv" => super::io::series_to_csv(s, ctx, args),
        "groupby" => Err(NativeError::type_error(
            "groupby on a Series is not offered in internal scripts - use df.groupby",
        )),
        _ => Err(no_method("Series", name)),
    }
}

/// `fillna` and friends keep an int column int when nothing was missing.
fn keep_kind(old: &Col, new: Col) -> Col {
    match (old, &new) {
        (Col::Float(_), Col::Int(v)) => Col::Float(v.iter().map(|x| *x as f64).collect()),
        _ => new,
    }
}

/// The row order sorting by `keys` (stable; missing values last).
pub(crate) fn sort_rows(keys: &[Vec<Value>], ascending: &[bool]) -> Vec<usize> {
    sort_rows_na(keys, ascending, false)
}

/// `na_position=`: whether missing values come first.
pub(crate) fn na_first(v: &Value) -> Result<bool, NativeError> {
    match v.as_str() {
        Some("first") => Ok(true),
        Some("last") | None => Ok(false),
        Some(o) => Err(NativeError::value_error(format!(
            "invalid na_position: {o}"
        ))),
    }
}

/// Whether the keys can be sorted as pandas sorts them: numbers with
/// numbers and texts with texts (missing values aside), else the TypeError
/// of comparing the two kinds.
pub(crate) fn check_sortable(keys: &[Vec<Value>]) -> Result<(), NativeError> {
    fn kind(v: &Value) -> Option<&'static str> {
        match v {
            Value::Int(_) | Value::Float(_) | Value::Bool(_) => Some("number"),
            Value::Str(_) => Some("str"),
            Value::Tuple(_) => Some("tuple"),
            _ => None,
        }
    }
    for col in keys {
        let mut first: Option<(&Value, &'static str)> = None;
        for v in col.iter().filter(|v| !is_missing(v)) {
            let Some(k) = kind(v) else { continue };
            match first {
                None => first = Some((v, k)),
                Some((f, fk)) if fk != k => {
                    return Err(NativeError::type_error(format!(
                        "'<' not supported between instances of '{}' and '{}'",
                        v.type_name(),
                        f.type_name()
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

/// [`sort_rows`] with the missing values at the start or at the end.
pub(crate) fn sort_rows_na(keys: &[Vec<Value>], ascending: &[bool], na_first: bool) -> Vec<usize> {
    let n = keys.first().map_or(0, Vec::len);
    let mut rows: Vec<usize> = (0..n).collect();
    rows.sort_by(|a, b| {
        for (k, col) in keys.iter().enumerate() {
            let (x, y) = (&col[*a], &col[*b]);
            let (mx, my) = (is_missing(x), is_missing(y));
            let o = match (mx, my) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) | (false, true) if mx == na_first => std::cmp::Ordering::Less,
                (true, false) | (false, true) => std::cmp::Ordering::Greater,
                _ => {
                    let o = order(x, y);
                    if ascending.get(k).copied().unwrap_or(true) {
                        o
                    } else {
                        o.reverse()
                    }
                }
            };
            if o != std::cmp::Ordering::Equal {
                return o;
            }
        }
        std::cmp::Ordering::Equal
    });
    rows
}

fn rank(col: &Col, method: &str, asc: bool, pct: bool) -> Result<Vec<f64>, NativeError> {
    let values = col.values();
    let valid: Vec<usize> = col.valid();
    let keys: Vec<Value> = valid.iter().map(|i| values[*i].clone()).collect();
    let order_ = sort_rows(std::slice::from_ref(&keys), &[asc]);
    let mut out = vec![f64::NAN; values.len()];
    let mut i = 0;
    let mut dense = 0.0;
    while i < order_.len() {
        let mut j = i;
        while j + 1 < order_.len() && crate::ops::eq(&keys[order_[j + 1]], &keys[order_[i]]) {
            j += 1;
        }
        dense += 1.0;
        for (k, &o) in order_[i..=j].iter().enumerate() {
            let r = match method {
                "average" => (i + j) as f64 / 2.0 + 1.0,
                "min" => i as f64 + 1.0,
                "max" => j as f64 + 1.0,
                "first" => (i + k) as f64 + 1.0,
                "dense" => dense,
                other => {
                    return Err(NativeError::value_error(format!(
                        "invalid method '{other}'"
                    )));
                }
            };
            out[valid[o]] = r;
        }
        i = j + 1;
    }
    if pct {
        let total = if method == "dense" {
            dense
        } else {
            valid.len() as f64
        };
        for x in out.iter_mut() {
            *x /= total;
        }
    }
    Ok(out)
}

fn value_counts(
    s: &SeriesData,
    normalize: bool,
    sort: bool,
    ascending: bool,
    dropna: bool,
) -> Result<Value, NativeError> {
    let mut keys: Vec<Value> = Vec::new();
    let mut counts: Vec<i64> = Vec::new();
    for v in s.col.values() {
        if is_missing(&v) && dropna {
            continue;
        }
        match keys
            .iter()
            .position(|k| crate::ops::eq(k, &v) || (is_missing(k) && is_missing(&v)))
        {
            Some(p) => counts[p] += 1,
            None => {
                keys.push(v);
                counts.push(1);
            }
        }
    }
    let mut order_: Vec<usize> = (0..keys.len()).collect();
    if sort {
        order_.sort_by(|a, b| {
            if ascending {
                counts[*a].cmp(&counts[*b])
            } else {
                counts[*b].cmp(&counts[*a])
            }
        });
    }
    let labels: Vec<Value> = order_.iter().map(|i| keys[*i].clone()).collect();
    let index_name = name_text(&s.name);
    let total: i64 = counts.iter().sum();
    let col = if normalize {
        Col::Float(
            order_
                .iter()
                .map(|i| counts[*i] as f64 / total as f64)
                .collect(),
        )
    } else {
        Col::Int(order_.iter().map(|i| counts[*i]).collect())
    };
    let labels = match Col::from_values(labels.clone()) {
        Col::Float(_) if s.col.dtype() == DType::Float => labels
            .into_iter()
            .map(|v| v.as_f64().map_or(v.clone(), Value::Float))
            .collect(),
        _ => labels,
    };
    Ok(series_value(
        col,
        Index::values(labels, index_name),
        str_value(if normalize { "proportion" } else { "count" }),
    ))
}

/// `describe()` of a numeric series: labels and values.
pub(crate) fn describe(s: &SeriesData) -> Result<(Vec<&'static str>, Col), NativeError> {
    if s.col.dtype() == DType::Obj && s.col.to_float().is_none() {
        let count = s.count();
        let unique = s.nunique(true);
        let counts = value_counts(s, false, true, false, true)?;
        let (top, freq) = match series_of(&counts) {
            Some(c) if c.len() > 0 => (c.index.get(0), c.col.get(0)),
            _ => (nan(), nan()),
        };
        return Ok((
            vec!["count", "unique", "top", "freq"],
            Col::Obj(vec![
                Value::Int(count as i64),
                Value::Int(unique as i64),
                top,
                freq,
            ]),
        ));
    }
    let mut v = s.floats()?;
    let n = v.len();
    let mean = if n == 0 {
        f64::NAN
    } else {
        v.iter().sum::<f64>() / n as f64
    };
    let std = variance(&v, 1).sqrt();
    let min = v.iter().copied().fold(f64::NAN, f64::min);
    let max = v.iter().copied().fold(f64::NAN, f64::max);
    let q1 = quantile(&mut v, 0.25);
    let q2 = quantile(&mut v, 0.5);
    let q3 = quantile(&mut v, 0.75);
    Ok((
        vec!["count", "mean", "std", "min", "25%", "50%", "75%", "max"],
        Col::Float(vec![n as f64, mean, std, min, q1, q2, q3, max]),
    ))
}

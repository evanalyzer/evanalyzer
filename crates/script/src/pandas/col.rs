//! # col
//!
//! A column of a frame or the values of a series: `int64`, `float64`
//! (NaN = missing), `bool` or `object` (texts and mixed values; `None` or
//! NaN = missing) - pandas' dtypes and their rules: a missing value turns
//! `int64` into `float64` and `bool` into `object`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::value::Value;
use std::cmp::Ordering;

#[derive(Clone, Debug)]
pub(crate) enum Col {
    Int(Vec<i64>),
    Float(Vec<f64>),
    Bool(Vec<bool>),
    Obj(Vec<Value>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DType {
    Int,
    Float,
    Bool,
    Obj,
}

impl DType {
    pub(crate) fn name(self) -> &'static str {
        match self {
            DType::Int => "int64",
            DType::Float => "float64",
            DType::Bool => "bool",
            DType::Obj => "object",
        }
    }

    pub(crate) fn numeric(self) -> bool {
        matches!(self, DType::Int | DType::Float | DType::Bool)
    }
}

/// A missing value: NaN (`None` stays `None` in object columns).
pub(crate) fn is_missing(v: &Value) -> bool {
    match v {
        Value::None => true,
        Value::Float(f) => f.is_nan(),
        _ => false,
    }
}

pub(crate) fn nan() -> Value {
    Value::Float(f64::NAN)
}

impl Col {
    pub(crate) fn len(&self) -> usize {
        match self {
            Col::Int(v) => v.len(),
            Col::Float(v) => v.len(),
            Col::Bool(v) => v.len(),
            Col::Obj(v) => v.len(),
        }
    }

    pub(crate) fn dtype(&self) -> DType {
        match self {
            Col::Int(_) => DType::Int,
            Col::Float(_) => DType::Float,
            Col::Bool(_) => DType::Bool,
            Col::Obj(_) => DType::Obj,
        }
    }

    pub(crate) fn empty(dtype: DType) -> Col {
        match dtype {
            DType::Int => Col::Int(Vec::new()),
            DType::Float => Col::Float(Vec::new()),
            DType::Bool => Col::Bool(Vec::new()),
            DType::Obj => Col::Obj(Vec::new()),
        }
    }

    pub(crate) fn get(&self, i: usize) -> Value {
        match self {
            Col::Int(v) => Value::Int(v[i]),
            Col::Float(v) => Value::Float(v[i]),
            Col::Bool(v) => Value::Bool(v[i]),
            Col::Obj(v) => v[i].clone(),
        }
    }

    pub(crate) fn is_na(&self, i: usize) -> bool {
        match self {
            Col::Float(v) => v[i].is_nan(),
            Col::Obj(v) => is_missing(&v[i]),
            _ => false,
        }
    }

    pub(crate) fn values(&self) -> Vec<Value> {
        (0..self.len()).map(|i| self.get(i)).collect()
    }

    /// The value as a float (`None` for a text or a missing value).
    pub(crate) fn f64_at(&self, i: usize) -> Option<f64> {
        match self {
            Col::Int(v) => Some(v[i] as f64),
            Col::Float(v) => (!v[i].is_nan()).then_some(v[i]),
            Col::Bool(v) => Some(v[i] as i64 as f64),
            Col::Obj(v) => match &v[i] {
                Value::Int(x) => Some(*x as f64),
                Value::Float(x) if !x.is_nan() => Some(*x),
                Value::Bool(b) => Some(*b as i64 as f64),
                _ => None,
            },
        }
    }

    /// pandas' type of a list of values: all bool → bool, all int →
    /// int64, numbers and missing values → float64, else object.
    pub(crate) fn from_values(values: Vec<Value>) -> Col {
        let mut all_bool = true;
        let mut all_int = true;
        let mut numeric = true;
        for v in &values {
            match v {
                Value::Bool(_) => {
                    all_int = false;
                }
                Value::Int(_) => all_bool = false,
                Value::Float(_) | Value::None => {
                    all_bool = false;
                    all_int = false;
                }
                _ => {
                    all_bool = false;
                    all_int = false;
                    numeric = false;
                }
            }
        }
        // pandas: bools mixed with numbers are objects.
        let has_bool = values.iter().any(|v| matches!(v, Value::Bool(_)));
        if values.is_empty() {
            return Col::Obj(values);
        }
        if all_bool {
            return Col::Bool(
                values
                    .iter()
                    .map(|v| matches!(v, Value::Bool(true)))
                    .collect(),
            );
        }
        if all_int {
            return Col::Int(values.iter().map(|v| v.as_int().unwrap_or(0)).collect());
        }
        let only_none = values.iter().all(|v| matches!(v, Value::None));
        if numeric && !has_bool && !only_none {
            return Col::Float(
                values
                    .iter()
                    .map(|v| match v {
                        Value::Int(i) => *i as f64,
                        Value::Float(f) => *f,
                        _ => f64::NAN,
                    })
                    .collect(),
            );
        }
        Col::Obj(values)
    }

    /// The rows at `idx`.
    pub(crate) fn take(&self, idx: &[usize]) -> Col {
        match self {
            Col::Int(v) => Col::Int(idx.iter().map(|i| v[*i]).collect()),
            Col::Float(v) => Col::Float(idx.iter().map(|i| v[*i]).collect()),
            Col::Bool(v) => Col::Bool(idx.iter().map(|i| v[*i]).collect()),
            Col::Obj(v) => Col::Obj(idx.iter().map(|i| v[*i].clone()).collect()),
        }
    }

    /// The rows at `idx`; `None` gives a missing value (and the dtype
    /// that can hold one).
    pub(crate) fn take_opt(&self, idx: &[Option<usize>]) -> Col {
        if idx.iter().all(Option::is_some) {
            let idx: Vec<usize> = idx.iter().map(|i| i.unwrap_or(0)).collect();
            return self.take(&idx);
        }
        match self {
            Col::Int(v) => Col::Float(
                idx.iter()
                    .map(|i| i.map_or(f64::NAN, |i| v[i] as f64))
                    .collect(),
            ),
            Col::Float(v) => Col::Float(idx.iter().map(|i| i.map_or(f64::NAN, |i| v[i])).collect()),
            Col::Bool(v) => Col::Obj(
                idx.iter()
                    .map(|i| i.map_or_else(nan, |i| Value::Bool(v[i])))
                    .collect(),
            ),
            Col::Obj(v) => Col::Obj(
                idx.iter()
                    .map(|i| i.map_or_else(nan, |i| v[i].clone()))
                    .collect(),
            ),
        }
    }

    /// A column of `n` times `v`.
    pub(crate) fn repeat(v: &Value, n: usize) -> Col {
        match v {
            Value::Int(i) => Col::Int(vec![*i; n]),
            Value::Float(f) => Col::Float(vec![*f; n]),
            Value::Bool(b) => Col::Bool(vec![*b; n]),
            Value::None => Col::Obj(vec![Value::None; n]),
            other => Col::Obj(vec![other.clone(); n]),
        }
    }

    /// The two columns one after the other (the common dtype).
    pub(crate) fn concat(parts: &[Col]) -> Col {
        let dtypes: Vec<DType> = parts.iter().map(Col::dtype).collect();
        let first = dtypes.first().copied().unwrap_or(DType::Obj);
        if dtypes.iter().all(|d| *d == first) {
            return match first {
                DType::Int => Col::Int(
                    parts
                        .iter()
                        .flat_map(|p| {
                            if let Col::Int(v) = p {
                                v.clone()
                            } else {
                                Vec::new()
                            }
                        })
                        .collect(),
                ),
                DType::Float => Col::Float(
                    parts
                        .iter()
                        .flat_map(|p| {
                            if let Col::Float(v) = p {
                                v.clone()
                            } else {
                                Vec::new()
                            }
                        })
                        .collect(),
                ),
                DType::Bool => Col::Bool(
                    parts
                        .iter()
                        .flat_map(|p| {
                            if let Col::Bool(v) = p {
                                v.clone()
                            } else {
                                Vec::new()
                            }
                        })
                        .collect(),
                ),
                DType::Obj => Col::Obj(parts.iter().flat_map(Col::values).collect()),
            };
        }
        if dtypes
            .iter()
            .all(|d| matches!(d, DType::Int | DType::Float))
        {
            return Col::Float(
                parts
                    .iter()
                    .flat_map(|p| (0..p.len()).map(move |i| p.f64_at(i).unwrap_or(f64::NAN)))
                    .collect(),
            );
        }
        Col::Obj(parts.iter().flat_map(Col::values).collect())
    }

    /// A float column (ints and bools converted); `None` for objects that
    /// are not all numbers.
    pub(crate) fn to_float(&self) -> Option<Vec<f64>> {
        match self {
            Col::Float(v) => Some(v.clone()),
            Col::Int(v) => Some(v.iter().map(|x| *x as f64).collect()),
            Col::Bool(v) => Some(v.iter().map(|x| *x as i64 as f64).collect()),
            Col::Obj(v) => v
                .iter()
                .map(|x| match x {
                    Value::Int(i) => Some(*i as f64),
                    Value::Float(f) => Some(*f),
                    Value::Bool(b) => Some(*b as i64 as f64),
                    Value::None => Some(f64::NAN),
                    _ => None,
                })
                .collect(),
        }
    }

    /// The positions without a missing value.
    pub(crate) fn valid(&self) -> Vec<usize> {
        (0..self.len()).filter(|i| !self.is_na(*i)).collect()
    }

    /// Sets row `i` (the dtype widens when needed).
    pub(crate) fn set(&mut self, i: usize, v: Value) {
        let fits = matches!(
            (&*self, &v),
            (Col::Int(_), Value::Int(_))
                | (
                    Col::Float(_),
                    Value::Int(_) | Value::Float(_) | Value::Bool(_)
                )
                | (Col::Bool(_), Value::Bool(_))
                | (Col::Obj(_), _)
        );
        if !fits {
            let mut values = self.values();
            values[i] = v;
            let widened = Col::from_values(values.clone());
            *self = if matches!(widened, Col::Obj(_))
                || widened.dtype() == self.dtype()
                || (matches!(self, Col::Int(_)) && matches!(widened, Col::Float(_)))
            {
                widened
            } else {
                Col::Obj(values)
            };
            return;
        }
        match (self, v) {
            (Col::Int(c), Value::Int(x)) => c[i] = x,
            (Col::Float(c), x) => c[i] = x.as_f64().unwrap_or(f64::NAN),
            (Col::Bool(c), Value::Bool(b)) => c[i] = b,
            (Col::Obj(c), x) => c[i] = x,
            _ => {}
        }
    }
}

/// pandas' order of two values (missing values last; numbers before
/// texts is an error in pandas - here texts after numbers).
pub(crate) fn order(a: &Value, b: &Value) -> Ordering {
    match (is_missing(a), is_missing(b)) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) if !matches!(a, Value::Str(_)) && !matches!(b, Value::Str(_)) => {
            x.total_cmp(&y)
        }
        _ => match (a, b) {
            (Value::Str(x), Value::Str(y)) => x.cmp(y),
            (Value::Tuple(x), Value::Tuple(y)) => {
                for (p, q) in x.iter().zip(y.iter()) {
                    let o = order(p, q);
                    if o != Ordering::Equal {
                        return o;
                    }
                }
                x.len().cmp(&y.len())
            }
            (Value::Str(_), _) => Ordering::Greater,
            (_, Value::Str(_)) => Ordering::Less,
            _ => Ordering::Equal,
        },
    }
}

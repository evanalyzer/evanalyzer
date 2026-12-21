//! # index
//!
//! The row labels of a frame or series (a minimal model): the
//! default range `0..n`, or labels - after filtering or sorting the rows
//! keep theirs, and a groupby result is labelled by its keys (several
//! keys: one tuple per row, a level per key). `df.index` / `df.columns`
//! hand an [`IndexObj`] to the script.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, is_missing};
use super::fmt;
use crate::host::{Args, CallCtx, NativeError, NativeObject};
use crate::value::Value;
use std::any::Any;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub(crate) enum Labels {
    /// `0..n`
    Range(usize),
    /// One label per row (a tuple per row with several levels).
    Values(Vec<Value>),
}

#[derive(Clone, Debug)]
pub(crate) struct Index {
    pub(crate) labels: Labels,
    /// A name per level (one level unless the labels are tuples).
    pub(crate) names: Vec<Option<String>>,
}

impl Index {
    pub(crate) fn range(n: usize) -> Index {
        Index {
            labels: Labels::Range(n),
            names: vec![None],
        }
    }

    pub(crate) fn values(labels: Vec<Value>, name: Option<String>) -> Index {
        Index {
            labels: Labels::Values(labels),
            names: vec![name],
        }
    }

    pub(crate) fn len(&self) -> usize {
        match &self.labels {
            Labels::Range(n) => *n,
            Labels::Values(v) => v.len(),
        }
    }

    pub(crate) fn levels(&self) -> usize {
        self.names.len()
    }

    pub(crate) fn is_range(&self) -> bool {
        match &self.labels {
            Labels::Range(_) => true,
            Labels::Values(v) => {
                self.levels() == 1
                    && self.names[0].is_none()
                    && v.iter()
                        .enumerate()
                        .all(|(i, x)| matches!(x, Value::Int(j) if *j == i as i64))
            }
        }
    }

    pub(crate) fn get(&self, i: usize) -> Value {
        match &self.labels {
            Labels::Range(_) => Value::Int(i as i64),
            Labels::Values(v) => v[i].clone(),
        }
    }

    pub(crate) fn all(&self) -> Vec<Value> {
        (0..self.len()).map(|i| self.get(i)).collect()
    }

    /// The first row labelled `label`.
    pub(crate) fn position(&self, label: &Value) -> Option<usize> {
        match &self.labels {
            Labels::Range(n) => match label {
                Value::Int(i) if *i >= 0 && (*i as usize) < *n => Some(*i as usize),
                Value::Bool(b) if (*b as usize) < *n => Some(*b as usize),
                Value::Float(f) if f.fract() == 0.0 && *f >= 0.0 && (*f as usize) < *n => {
                    Some(*f as usize)
                }
                _ => None,
            },
            Labels::Values(v) => v.iter().position(|x| crate::ops::eq(x, label)),
        }
    }

    /// Every row labelled `label`.
    pub(crate) fn positions(&self, label: &Value) -> Vec<usize> {
        match &self.labels {
            Labels::Range(_) => self.position(label).into_iter().collect(),
            Labels::Values(v) => (0..v.len())
                .filter(|i| crate::ops::eq(&v[*i], label))
                .collect(),
        }
    }

    pub(crate) fn take(&self, idx: &[usize]) -> Index {
        Index {
            labels: Labels::Values(idx.iter().map(|i| self.get(*i)).collect()),
            names: self.names.clone(),
        }
    }

    /// The same labels in the same order.
    pub(crate) fn same(&self, other: &Index) -> bool {
        if self.len() != other.len() {
            return false;
        }
        match (&self.labels, &other.labels) {
            (Labels::Range(_), Labels::Range(_)) => true,
            _ => (0..self.len()).all(|i| crate::ops::eq(&self.get(i), &other.get(i))),
        }
    }

    /// The labels of level `l` (one level: all of them).
    pub(crate) fn level(&self, l: usize) -> Vec<Value> {
        if self.levels() == 1 {
            return self.all();
        }
        self.all()
            .into_iter()
            .map(|t| match &t {
                Value::Tuple(t) => t.get(l).cloned().unwrap_or(Value::None),
                _ => t,
            })
            .collect()
    }

    /// The levels as columns (`reset_index`): (name, column).
    pub(crate) fn to_columns(&self) -> Vec<(String, Col)> {
        (0..self.levels())
            .map(|l| {
                let name = self.names[l].clone().unwrap_or_else(|| {
                    if self.levels() == 1 {
                        "index".to_string()
                    } else {
                        format!("level_{l}")
                    }
                });
                (name, Col::from_values(self.level(l)))
            })
            .collect()
    }

    pub(crate) fn has_names(&self) -> bool {
        self.names.iter().any(Option::is_some)
    }

    /// The labels' dtype as pandas would infer it.
    pub(crate) fn dtype_name(&self) -> &'static str {
        match &self.labels {
            Labels::Range(_) => "int64",
            Labels::Values(v) => Col::from_values(v.clone()).dtype().name(),
        }
    }
}

/// `df.index`, `df.columns`, `s.index`.
pub(crate) struct IndexObj(pub(crate) Index);

impl NativeObject for IndexObj {
    fn type_name(&self) -> &str {
        if matches!(self.0.labels, Labels::Range(_)) {
            "RangeIndex"
        } else {
            "Index"
        }
    }

    fn repr(&self) -> String {
        let name = match &self.0.names[0] {
            Some(n) if self.0.levels() == 1 => format!(", name={}", crate::format::str_repr(n)),
            _ => String::new(),
        };
        match &self.0.labels {
            Labels::Range(n) => format!("RangeIndex(start=0, stop={n}, step=1{name})"),
            Labels::Values(v) => {
                let items: Vec<String> = v.iter().map(fmt::index_item_repr).collect();
                if self.0.levels() > 1 {
                    // As pandas: the names when any level has one, and the
                    // closing parenthesis on a line of its own.
                    let names = if self.0.names.iter().any(Option::is_some) {
                        let names: Vec<String> = self
                            .0
                            .names
                            .iter()
                            .map(|n| n.as_deref().map_or("None".into(), crate::format::str_repr))
                            .collect();
                        format!("names=[{}]", names.join(", "))
                    } else {
                        String::new()
                    };
                    return format!(
                        "MultiIndex([{}],\n           {names})",
                        items.join(",\n            ")
                    );
                }
                format!(
                    "Index([{}], dtype='{}'{name})",
                    items.join(", "),
                    self.0.dtype_name()
                )
            }
        }
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "name" => Some(
                self.0.names[0]
                    .as_deref()
                    .map_or(Value::None, crate::stdlib::str_value),
            ),
            "names" => Some(Value::list(
                self.0
                    .names
                    .iter()
                    .map(|n| n.as_deref().map_or(Value::None, crate::stdlib::str_value))
                    .collect(),
            )),
            "size" => Some(Value::Int(self.0.len() as i64)),
            "dtype" => Some(crate::stdlib::str_value(self.0.dtype_name())),
            _ => None,
        }
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        let n = self.0.len() as i64;
        Some(match key.as_int() {
            Some(i) if (-n..n).contains(&i) => {
                Ok(self
                    .0
                    .get(if i < 0 { (i + n) as usize } else { i as usize }))
            }
            Some(_) => Err(NativeError::index_error(format!(
                "index {} is out of bounds for axis 0 with size {n}",
                crate::format::repr(key)
            ))),
            None => Err(NativeError::index_error(
                "only integers are valid indices of an Index here",
            )),
        })
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(self.0.all()))
    }

    fn len(&self) -> Option<usize> {
        Some(self.0.len())
    }

    fn contains(&self, x: &Value) -> Option<Result<bool, NativeError>> {
        Some(Ok(!is_missing(x) && self.0.position(x).is_some()))
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        match name {
            "tolist" | "to_list" => Some(Ok(Value::list(self.0.all()))),
            _ => None,
        }
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::Index, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub(crate) fn index_value(index: &Index) -> Value {
    Value::Object(Rc::new(IndexObj(index.clone())))
}

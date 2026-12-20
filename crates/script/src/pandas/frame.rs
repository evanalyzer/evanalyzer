//! # frame
//!
//! `pandas.DataFrame`: named columns sharing the row labels. Selection
//! (`df["a"]`, `df[["a", "b"]]`, `df[mask]`, `.loc`, `.iloc`), column
//! assignment, sorting, `assign`, `dropna`/`fillna`, `merge`, `concat`
//! and the table methods export scripts use.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, DType, is_missing, nan};
use super::index::{Index, Labels, index_value};
use super::series::{
    Operand, SeriesData, astype, check_sortable, describe, dtype_arg, na_first, operand, round_to,
    series_value, sort_rows, sort_rows_na,
};
use super::{fmt, frame_of, groupby, io, no_method, series_of};
use crate::ast::{BinOp, CmpOp};
use crate::host::{Args, Asked, CallCtx, NativeError, NativeObject};
use crate::memory;
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::{ExcKind, SliceValue, Value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub(crate) struct FrameData {
    pub(crate) cols: Vec<(Value, Col)>,
    pub(crate) index: Index,
    /// The name of the column labels (`pivot_table`'s `columns`).
    pub(crate) columns_name: Option<String>,
}

pub(crate) struct FrameObj(pub(crate) Rc<RefCell<FrameData>>);

pub(crate) fn new_frame(cols: Vec<(Value, Col)>, index: Index) -> Value {
    frame_value(FrameData {
        cols,
        index,
        columns_name: None,
    })
}

pub(crate) fn frame_value(f: FrameData) -> Value {
    memory::cells(f.cols.iter().map(|(_, c)| c.len()).sum());
    Value::Object(Rc::new(FrameObj(Rc::new(RefCell::new(f)))))
}

fn label_text(v: &Value) -> String {
    crate::format::to_str(v)
}

impl FrameData {
    pub(crate) fn nrows(&self) -> usize {
        self.index.len()
    }

    pub(crate) fn position(&self, label: &Value) -> Option<usize> {
        self.cols.iter().position(|(l, _)| crate::ops::eq(l, label))
    }

    pub(crate) fn column(&self, label: &Value) -> Result<&Col, NativeError> {
        self.position(label)
            .map(|p| &self.cols[p].1)
            .ok_or_else(|| NativeError::missing_key(label.clone()))
    }

    pub(crate) fn take(&self, rows: &[usize]) -> FrameData {
        FrameData {
            cols: self
                .cols
                .iter()
                .map(|(l, c)| (l.clone(), c.take(rows)))
                .collect(),
            index: self.index.take(rows),
            columns_name: self.columns_name.clone(),
        }
    }

    fn select(&self, labels: &[Value]) -> Result<FrameData, NativeError> {
        let mut cols = Vec::new();
        let missing: Vec<String> = labels
            .iter()
            .filter(|l| self.position(l).is_none())
            .map(crate::format::repr)
            .collect();
        if !missing.is_empty() {
            let names = missing.join(", ");
            return Err(NativeError::key_error(if missing.len() == labels.len() {
                format!("None of [Index([{names}], dtype='object')] are in the [columns]")
            } else {
                format!("[{names}] not in index")
            }));
        }
        for l in labels {
            cols.push((l.clone(), self.column(l)?.clone()));
        }
        Ok(FrameData {
            cols,
            index: self.index.clone(),
            columns_name: self.columns_name.clone(),
        })
    }

    /// A column for this frame's rows from a value (a series is aligned
    /// by label, a list must have the frame's length).
    pub(crate) fn column_from(&self, v: &Value) -> Result<Col, NativeError> {
        let n = self.nrows();
        Ok(match operand(v) {
            Operand::Scalar(x) => Col::repeat(&x, n),
            Operand::Values(vals) => {
                if vals.len() != n {
                    return Err(NativeError::value_error(format!(
                        "Length of values ({}) does not match length of index ({n})",
                        vals.len()
                    )));
                }
                Col::from_values(vals)
            }
            Operand::Series(s) => {
                if s.index.same(&self.index) {
                    s.col
                } else {
                    let idx: Vec<Option<usize>> = (0..n)
                        .map(|i| s.index.position(&self.index.get(i)))
                        .collect();
                    s.col.take_opt(&idx)
                }
            }
        })
    }

    /// A list given to several columns: one value per column (the same in
    /// all `rows` rows), or a list per row - the values column by column.
    /// `None`: it has another shape.
    fn per_column(values: &[Value], columns: usize, rows: usize) -> Option<Vec<Vec<Value>>> {
        let lists: Vec<Vec<Value>> = values
            .iter()
            .filter_map(|v| match v {
                Value::List(l) => Some(l.borrow().clone()),
                Value::Tuple(t) => Some(t.to_vec()),
                _ => None,
            })
            .collect();
        if lists.is_empty() {
            return (values.len() == columns)
                .then(|| values.iter().map(|v| vec![v.clone(); rows]).collect());
        }
        (lists.len() == values.len()
            && lists.len() == rows
            && lists.iter().all(|row| row.len() == columns))
        .then(|| {
            (0..columns)
                .map(|c| lists.iter().map(|row| row[c].clone()).collect())
                .collect()
        })
    }

    pub(crate) fn set_column(&mut self, label: Value, col: Col) {
        match self.position(&label) {
            Some(p) => self.cols[p].1 = col,
            None => self.cols.push((label, col)),
        }
    }

    pub(crate) fn repr(&self) -> String {
        let cols: Vec<(String, &Col)> = self.cols.iter().map(|(l, c)| (label_text(l), c)).collect();
        fmt::frame_to_string(&cols, &self.index, self.columns_name.as_deref(), true)
    }

    /// The row at position `i` as a series over the columns.
    fn row(&self, i: usize) -> Value {
        let values: Vec<Value> = self.cols.iter().map(|(_, c)| c.get(i)).collect();
        let col = row_col(&self.cols, values);
        series_value(
            col,
            Index::values(self.cols.iter().map(|(l, _)| l.clone()).collect(), None),
            self.index.get(i),
        )
    }
}

/// A row's values: one numeric dtype when all columns are numbers, else
/// objects.
fn row_col(cols: &[(Value, Col)], values: Vec<Value>) -> Col {
    let dtypes: Vec<DType> = cols.iter().map(|(_, c)| c.dtype()).collect();
    if dtypes.iter().all(|d| *d == DType::Int) {
        return Col::Int(values.iter().map(|v| v.as_int().unwrap_or(0)).collect());
    }
    if dtypes
        .iter()
        .all(|d| matches!(d, DType::Int | DType::Float))
    {
        return Col::Float(
            values
                .iter()
                .map(|v| v.as_f64().unwrap_or(f64::NAN))
                .collect(),
        );
    }
    if dtypes.iter().all(|d| *d == DType::Bool) {
        return Col::Bool(values.iter().map(Value::truthy).collect());
    }
    Col::Obj(values)
}

/// `pd.DataFrame(data, index, columns)`.
pub(crate) fn make_frame(
    ctx: &mut CallCtx<'_>,
    data: &Value,
    index: &Value,
    columns: &Value,
) -> Result<Value, NativeError> {
    let wanted: Option<Vec<Value>> = match columns {
        Value::None => None,
        v => Some(ctx.collect(v)?),
    };
    let mut f = match data {
        Value::None => FrameData {
            cols: wanted
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|l| (l, Col::Obj(Vec::new())))
                .collect(),
            index: Index::range(0),
            columns_name: None,
        },
        v if frame_of(v).is_some() => frame_of(v)
            .map(|f| f.borrow().clone())
            .unwrap_or_else(|| unreachable!()),
        Value::Dict(d) => {
            let mut items: Vec<(Value, Value)> = d.borrow().map.values().cloned().collect();
            // Labels of series are sorted, those of dicts keep their order.
            let sorted = items.iter().any(|(_, v)| series_of(v).is_some());
            for (_, v) in &mut items {
                if let Value::Dict(column) = v {
                    let column = column.borrow();
                    let part = series_value(
                        Col::from_values(column.values()),
                        Index::values(column.keys(), None),
                        Value::None,
                    );
                    drop(column);
                    *v = part;
                }
            }
            let series: Vec<SeriesData> = items.iter().filter_map(|(_, v)| series_of(v)).collect();
            let n_index = match index {
                Value::None => None,
                i => Some(ctx.collect(i)?),
            };
            let base_index = if let Some(l) = &n_index {
                Index::values(l.clone(), None)
            } else if !series.is_empty() {
                let first = series[0].index.clone();
                if series.iter().all(|s| s.index.same(&first)) {
                    first
                } else {
                    let mut labels: Vec<Value> = Vec::new();
                    for s in &series {
                        for l in s.index.all() {
                            if !labels.iter().any(|x| crate::ops::eq(x, &l)) {
                                labels.push(l);
                            }
                        }
                    }
                    if sorted {
                        labels.sort_by(super::col::order);
                    }
                    Index::values(labels, None)
                }
            } else {
                let mut n: Option<usize> = None;
                for (_, v) in &items {
                    if matches!(v, Value::List(_) | Value::Tuple(_) | Value::Range(_))
                        || matches!(v, Value::Object(o) if o.as_any().is::<super::NdArray>())
                    {
                        let len = ctx.collect(v)?.len();
                        if n.is_some_and(|m| m != len) {
                            return Err(NativeError::value_error(
                                "All arrays must be of the same length",
                            ));
                        }
                        n = Some(len);
                    }
                }
                match n {
                    Some(n) => Index::range(n),
                    None if items.is_empty() => Index::range(0),
                    None => {
                        return Err(NativeError::value_error(
                            "If using all scalar values, you must pass an index",
                        ));
                    }
                }
            };
            let mut f = FrameData {
                cols: Vec::new(),
                index: base_index,
                columns_name: None,
            };
            for (k, v) in items {
                let col = match v {
                    Value::List(_) | Value::Tuple(_) | Value::Range(_) => {
                        let vals = ctx.collect(&v)?;
                        f.column_from(&Value::list(vals))?
                    }
                    other => f.column_from(&other)?,
                };
                f.cols.push((k, col));
            }
            f
        }
        v @ (Value::List(_) | Value::Tuple(_)) => {
            let rows = ctx.collect(v)?;
            if rows.iter().all(|r| matches!(r, Value::Dict(_))) {
                let mut labels: Vec<Value> = Vec::new();
                for r in &rows {
                    if let Value::Dict(d) = r {
                        for k in d.borrow().keys() {
                            if !labels.iter().any(|x| crate::ops::eq(x, &k)) {
                                labels.push(k);
                            }
                        }
                    }
                }
                let mut cols = Vec::new();
                for l in &labels {
                    let key = crate::ops::key_of(l)?;
                    let vals: Vec<Value> = rows
                        .iter()
                        .map(|r| match r {
                            Value::Dict(d) => d.borrow().get(&key).cloned().unwrap_or_else(nan),
                            _ => nan(),
                        })
                        .collect();
                    cols.push((l.clone(), Col::from_values(vals)));
                }
                FrameData {
                    cols,
                    index: Index::range(rows.len()),
                    columns_name: None,
                }
            } else {
                let rows: Vec<Vec<Value>> = rows
                    .iter()
                    .map(|r| ctx.collect(r))
                    .collect::<Result<_, _>>()?;
                let k = rows.iter().map(Vec::len).max().unwrap_or(0);
                let labels: Vec<Value> = match &wanted {
                    Some(w) => {
                        if w.len() != k {
                            return Err(NativeError::value_error(format!(
                                "{} columns passed, passed data had {k} columns",
                                w.len()
                            )));
                        }
                        w.clone()
                    }
                    None => (0..k as i64).map(Value::Int).collect(),
                };
                let cols = labels
                    .iter()
                    .enumerate()
                    .map(|(j, l)| {
                        (
                            l.clone(),
                            Col::from_values(
                                rows.iter()
                                    .map(|r| r.get(j).cloned().unwrap_or_else(nan))
                                    .collect(),
                            ),
                        )
                    })
                    .collect();
                return finish(
                    FrameData {
                        cols,
                        index: Index::range(rows.len()),
                        columns_name: None,
                    },
                    ctx,
                    index,
                    &None,
                );
            }
        }
        other => {
            return Err(NativeError::value_error(format!(
                "DataFrame constructor not properly called! ({})",
                other.type_name()
            )));
        }
    };
    if matches!(data, Value::Dict(_)) {
        if let Some(w) = &wanted {
            f = select_or_nan(&f, w);
        }
        return Ok(frame_value(f));
    }
    finish(f, ctx, index, &wanted)
}

fn select_or_nan(f: &FrameData, labels: &[Value]) -> FrameData {
    FrameData {
        cols: labels
            .iter()
            .map(|l| {
                (
                    l.clone(),
                    f.position(l)
                        .map_or_else(|| Col::Obj(vec![nan(); f.nrows()]), |p| f.cols[p].1.clone()),
                )
            })
            .collect(),
        index: f.index.clone(),
        columns_name: f.columns_name.clone(),
    }
}

fn finish(
    mut f: FrameData,
    ctx: &mut CallCtx<'_>,
    index: &Value,
    wanted: &Option<Vec<Value>>,
) -> Result<Value, NativeError> {
    if let Some(w) = wanted {
        f = select_or_nan(&f, w);
    }
    if !matches!(index, Value::None) {
        let labels = ctx.collect(index)?;
        if labels.len() != f.nrows() {
            return Err(NativeError::value_error(format!(
                "Length of values ({}) does not match length of index ({})",
                f.nrows(),
                labels.len()
            )));
        }
        f.index = Index::values(labels, None);
    }
    Ok(frame_value(f))
}

/// `pd.concat(objs, axis, ignore_index)`.
pub(crate) fn concat(objs: &[Value], axis: i64, ignore_index: bool) -> Result<Value, NativeError> {
    if objs.is_empty() {
        return Err(NativeError::value_error("No objects to concatenate"));
    }
    let all_series = objs.iter().all(|o| series_of(o).is_some());
    if axis == 1 {
        let mut f = FrameData {
            cols: Vec::new(),
            index: Index::range(0),
            columns_name: None,
        };
        let mut first = true;
        let mut unnamed = 0;
        for o in objs {
            let part = if let Some(s) = series_of(o) {
                let name = if matches!(s.name, Value::None) {
                    unnamed += 1;
                    Value::Int(unnamed - 1)
                } else {
                    s.name.clone()
                };
                FrameData {
                    cols: vec![(name, s.col)],
                    index: s.index,
                    columns_name: None,
                }
            } else if let Some(fr) = frame_of(o) {
                fr.borrow().clone()
            } else {
                return Err(NativeError::type_error(format!(
                    "cannot concatenate object of type '{}'",
                    o.type_name()
                )));
            };
            if first {
                f.index = part.index.clone();
                first = false;
            }
            if !part.index.same(&f.index) {
                // Union of the labels in order of appearance.
                let mut labels = f.index.all();
                for l in part.index.all() {
                    if !labels.iter().any(|x| crate::ops::eq(x, &l)) {
                        labels.push(l);
                    }
                }
                let new_index = Index {
                    labels: Labels::Values(labels.clone()),
                    names: f.index.names.clone(),
                };
                let reidx = |idx: &Index| -> Vec<Option<usize>> {
                    labels.iter().map(|l| idx.position(l)).collect()
                };
                let old = reidx(&f.index);
                f.cols = f
                    .cols
                    .iter()
                    .map(|(l, c)| (l.clone(), c.take_opt(&old)))
                    .collect();
                let p = reidx(&part.index);
                for (l, c) in part.cols {
                    f.cols.push((l, c.take_opt(&p)));
                }
                f.index = new_index;
            } else {
                f.cols.extend(part.cols);
            }
        }
        return Ok(frame_value(f));
    }
    if all_series {
        let parts: Vec<SeriesData> = objs.iter().filter_map(series_of).collect();
        let col = Col::concat(&parts.iter().map(|s| s.col.clone()).collect::<Vec<_>>());
        let index = if ignore_index {
            Index::range(col.len())
        } else {
            concat_index(&parts.iter().map(|s| s.index.clone()).collect::<Vec<_>>())
        };
        let name = if parts
            .iter()
            .all(|s| crate::ops::eq(&s.name, &parts[0].name))
        {
            parts[0].name.clone()
        } else {
            Value::None
        };
        return Ok(series_value(col, index, name));
    }
    let mut frames = Vec::new();
    for o in objs {
        if let Some(f) = frame_of(o) {
            frames.push(f.borrow().clone());
        } else if let Some(s) = series_of(o) {
            let name = if matches!(s.name, Value::None) {
                Value::Int(0)
            } else {
                s.name.clone()
            };
            frames.push(FrameData {
                cols: vec![(name, s.col)],
                index: s.index,
                columns_name: None,
            });
        } else {
            return Err(NativeError::type_error(format!(
                "cannot concatenate object of type '{}'; only Series and DataFrame objs are valid",
                o.type_name()
            )));
        }
    }
    let mut labels: Vec<Value> = Vec::new();
    for f in &frames {
        for (l, _) in &f.cols {
            if !labels.iter().any(|x| crate::ops::eq(x, l)) {
                labels.push(l.clone());
            }
        }
    }
    let mut cols = Vec::new();
    for l in &labels {
        let parts: Vec<Col> = frames
            .iter()
            .map(|f| match f.position(l) {
                Some(p) => f.cols[p].1.clone(),
                None => Col::Float(vec![f64::NAN; f.nrows()]),
            })
            .collect();
        // A column missing in some part: NaN there (ints become floats).
        let parts = if frames.iter().any(|f| f.position(l).is_none()) {
            parts
                .into_iter()
                .map(|c| match c {
                    Col::Int(v) => Col::Float(v.iter().map(|x| *x as f64).collect()),
                    Col::Bool(v) => Col::Obj(v.into_iter().map(Value::Bool).collect()),
                    other => other,
                })
                .collect()
        } else {
            parts
        };
        cols.push((l.clone(), Col::concat(&parts)));
    }
    let n: usize = frames.iter().map(FrameData::nrows).sum();
    let index = if ignore_index {
        Index::range(n)
    } else {
        concat_index(&frames.iter().map(|f| f.index.clone()).collect::<Vec<_>>())
    };
    Ok(new_frame(cols, index))
}

fn concat_index(parts: &[Index]) -> Index {
    let labels: Vec<Value> = parts.iter().flat_map(Index::all).collect();
    let names = if parts.iter().all(|p| p.names == parts[0].names) {
        parts[0].names.clone()
    } else {
        vec![None]
    };
    Index {
        labels: Labels::Values(labels),
        names,
    }
}

/// The key columns of a merge side.
fn keys_of(ctx: &mut CallCtx<'_>, v: &Value) -> Result<Vec<Value>, NativeError> {
    match v {
        Value::Str(_) => Ok(vec![v.clone()]),
        Value::None => Ok(Vec::new()),
        other => ctx.collect(other),
    }
}

/// `pd.merge(left, right, how, on, left_on, right_on, suffixes)`.
pub(crate) fn merge(
    ctx: &mut CallCtx<'_>,
    left: &FrameData,
    a: &[Value],
) -> Result<Value, NativeError> {
    let right = match frame_of(&a[0]) {
        Some(f) => f.borrow().clone(),
        None => match series_of(&a[0]) {
            Some(s) if !matches!(s.name, Value::None) => FrameData {
                cols: vec![(s.name.clone(), s.col)],
                index: s.index,
                columns_name: None,
            },
            _ => {
                return Err(NativeError::type_error(
                    "Can only merge Series or DataFrame objects",
                ));
            }
        },
    };
    let how = match &a[1] {
        Value::None => "inner".to_string(),
        v => crate::format::to_str(v),
    };
    let (lk, rk) = if !matches!(a[2], Value::None) {
        let k = keys_of(ctx, &a[2])?;
        (k.clone(), k)
    } else if !matches!(a[3], Value::None) {
        (keys_of(ctx, &a[3])?, keys_of(ctx, &a[4])?)
    } else {
        let common: Vec<Value> = left
            .cols
            .iter()
            .filter(|(l, _)| right.position(l).is_some())
            .map(|(l, _)| l.clone())
            .collect();
        if common.is_empty() {
            return Err(NativeError::value_error(
                "No common columns to perform merge on.",
            ));
        }
        (common.clone(), common)
    };
    if lk.len() != rk.len() {
        return Err(NativeError::value_error(
            "len(right_on) must equal len(left_on)",
        ));
    }
    let suffixes: Vec<String> = match &a[5] {
        Value::None => vec!["_x".into(), "_y".into()],
        v => ctx.collect(v)?.iter().map(crate::format::to_str).collect(),
    };
    let key_at = |f: &FrameData, keys: &[Value], i: usize| -> Result<Vec<Value>, NativeError> {
        keys.iter().map(|k| f.column(k).map(|c| c.get(i))).collect()
    };
    let same = |x: &[Value], y: &[Value]| {
        x.iter()
            .zip(y)
            .all(|(p, q)| crate::ops::eq(p, q) || (is_missing(p) && is_missing(q)))
    };
    let lkeys: Vec<Vec<Value>> = (0..left.nrows())
        .map(|i| key_at(left, &lk, i))
        .collect::<Result<_, _>>()?;
    let rkeys: Vec<Vec<Value>> = (0..right.nrows())
        .map(|i| key_at(&right, &rk, i))
        .collect::<Result<_, _>>()?;
    let mut pairs: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    match how.as_str() {
        "inner" | "left" | "outer" => {
            let mut matched_right = vec![false; right.nrows()];
            for (i, k) in lkeys.iter().enumerate() {
                if memory::would_exceed(std::mem::size_of_val(&pairs[..])) {
                    return Err(NativeError::value_error("the merged table is too large"));
                }
                let mut any = false;
                for (j, r) in rkeys.iter().enumerate() {
                    if same(k, r) {
                        pairs.push((Some(i), Some(j)));
                        matched_right[j] = true;
                        any = true;
                    }
                }
                if !any && how != "inner" {
                    pairs.push((Some(i), None));
                }
            }
            if how == "outer" {
                for (j, m) in matched_right.iter().enumerate() {
                    if !m {
                        pairs.push((None, Some(j)));
                    }
                }
                // Outer: keys sorted lexicographically (stable).
                let key_of_pair = |p: &(Option<usize>, Option<usize>)| -> Vec<Value> {
                    match p {
                        (Some(i), _) => lkeys[*i].clone(),
                        (None, Some(j)) => rkeys[*j].clone(),
                        _ => Vec::new(),
                    }
                };
                let keys: Vec<Vec<Value>> = pairs.iter().map(key_of_pair).collect();
                let cols: Vec<Vec<Value>> = (0..lk.len())
                    .map(|c| keys.iter().map(|k| k[c].clone()).collect())
                    .collect();
                let order_ = sort_rows(&cols, &vec![true; lk.len()]);
                pairs = order_.iter().map(|i| pairs[*i]).collect();
            }
        }
        "right" => {
            for (j, r) in rkeys.iter().enumerate() {
                if memory::would_exceed(std::mem::size_of_val(&pairs[..])) {
                    return Err(NativeError::value_error("the merged table is too large"));
                }
                let mut any = false;
                for (i, k) in lkeys.iter().enumerate() {
                    if same(k, r) {
                        pairs.push((Some(i), Some(j)));
                        any = true;
                    }
                }
                if !any {
                    pairs.push((None, Some(j)));
                }
            }
        }
        other => {
            return Err(NativeError::value_error(format!(
                "'{other}' is not a valid Merge type: left, right, inner, outer, cross"
            )));
        }
    }
    let li: Vec<Option<usize>> = pairs.iter().map(|p| p.0).collect();
    let ri: Vec<Option<usize>> = pairs.iter().map(|p| p.1).collect();
    let shared_keys = lk.iter().zip(&rk).all(|(a, b)| crate::ops::eq(a, b));
    let mut cols: Vec<(Value, Col)> = Vec::new();
    let clash = |l: &Value, own_keys: &[Value], other: &FrameData, other_keys: &[Value]| -> bool {
        other.position(l).is_some()
            && !(shared_keys
                && own_keys.iter().any(|k| crate::ops::eq(k, l))
                && other_keys.iter().any(|k| crate::ops::eq(k, l)))
    };
    for (l, c) in &left.cols {
        let is_key = shared_keys && lk.iter().any(|k| crate::ops::eq(k, l));
        let col = if is_key {
            // The key from whichever side has the row.
            let p = rk[lk.iter().position(|k| crate::ops::eq(k, l)).unwrap_or(0)].clone();
            let rc = right.column(&p)?;
            let vals: Vec<Value> = pairs
                .iter()
                .map(|(i, j)| match (i, j) {
                    (Some(i), _) => c.get(*i),
                    (None, Some(j)) => rc.get(*j),
                    _ => nan(),
                })
                .collect();
            let col = Col::from_values(vals);
            if c.dtype() == DType::Float && col.dtype() == DType::Int {
                Col::Float(col.to_float().unwrap_or_default())
            } else {
                col
            }
        } else {
            c.take_opt(&li)
        };
        let name = if !is_key && clash(l, &lk, &right, &rk) {
            str_value(format!("{}{}", label_text(l), suffixes[0]))
        } else {
            l.clone()
        };
        cols.push((name, col));
    }
    for (l, c) in &right.cols {
        if shared_keys && rk.iter().any(|k| crate::ops::eq(k, l)) {
            continue;
        }
        let name = if clash(l, &rk, left, &lk) {
            str_value(format!(
                "{}{}",
                label_text(l),
                suffixes.get(1).cloned().unwrap_or_default()
            ))
        } else {
            l.clone()
        };
        cols.push((name, c.take_opt(&ri)));
    }
    Ok(new_frame(cols, Index::range(pairs.len())))
}

// ------------------------------------------------------------ the object

impl NativeObject for FrameObj {
    fn type_name(&self) -> &str {
        "DataFrame"
    }

    fn repr(&self) -> String {
        self.0.borrow().repr()
    }

    fn refused(&self, what: &Asked<'_>) -> Option<NativeError> {
        (*what == Asked::Truth).then(|| {
            NativeError::value_error(
                "The truth value of a DataFrame is ambiguous. Use a.empty, a.any() or a.all().",
            )
        })
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        let f = self.0.borrow();
        Some(match name {
            "columns" => {
                let mut idx = Index::values(
                    f.cols.iter().map(|(l, _)| l.clone()).collect(),
                    f.columns_name.clone(),
                );
                if f.cols.is_empty() {
                    idx = Index::values(Vec::new(), None);
                }
                index_value(&idx)
            }
            "index" => index_value(&f.index),
            "shape" => Value::tuple(vec![
                Value::Int(f.nrows() as i64),
                Value::Int(f.cols.len() as i64),
            ]),
            "size" => Value::Int((f.nrows() * f.cols.len()) as i64),
            "empty" => Value::Bool(f.nrows() == 0 || f.cols.is_empty()),
            "dtypes" => series_value(
                Col::Obj(
                    f.cols
                        .iter()
                        .map(|(_, c)| str_value(c.dtype().name()))
                        .collect(),
                ),
                Index::values(f.cols.iter().map(|(l, _)| l.clone()).collect(), None),
                Value::None,
            ),
            "loc" => Value::Object(Rc::new(FrameIndexer {
                frame: self.0.clone(),
                positional: false,
            })),
            "iloc" => Value::Object(Rc::new(FrameIndexer {
                frame: self.0.clone(),
                positional: true,
            })),
            _ => {
                // `df.col` like `df["col"]`.
                let label = str_value(name);
                return f
                    .column(&label)
                    .ok()
                    .map(|c| series_value(c.clone(), f.index.clone(), label.clone()));
            }
        })
    }

    /// `df.columns = [...]`: new names for all columns, in their order.
    fn set_attr(&self, name: &str, value: &Value) -> Option<Result<(), NativeError>> {
        if name != "columns" {
            return None;
        }
        Some((|| {
            let labels = match value {
                Value::Object(o) if o.as_any().is::<super::index::IndexObj>() => {
                    o.iter().unwrap_or(Ok(Vec::new()))?
                }
                _ => match operand(value) {
                    Operand::Values(labels) => labels,
                    Operand::Series(s) => s.col.values(),
                    Operand::Scalar(v) => {
                        return Err(NativeError::type_error(format!(
                            "Index(...) must be called with a collection of some kind, {} was passed",
                            crate::format::repr(&v)
                        )));
                    }
                },
            };
            let mut f = self.0.borrow_mut();
            if labels.len() != f.cols.len() {
                return Err(NativeError::value_error(format!(
                    "Length mismatch: Expected axis has {} elements, new values have {} elements",
                    f.cols.len(),
                    labels.len()
                )));
            }
            for ((label, _), new) in f.cols.iter_mut().zip(labels) {
                *label = new;
            }
            f.columns_name = None;
            Ok(())
        })())
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        let f = self.0.borrow();
        Some((|| {
            if let Some(rows) = f.row_key(key)? {
                return Ok(frame_value(f.take(&rows)));
            }
            match key {
                Value::List(_) | Value::Tuple(_) => {
                    let labels: Vec<Value> = match key {
                        Value::List(l) => l.borrow().clone(),
                        Value::Tuple(t) => t.to_vec(),
                        _ => Vec::new(),
                    };
                    if matches!(key, Value::Tuple(_)) && f.position(key).is_some() {
                        return Ok(series_value(
                            f.column(key)?.clone(),
                            f.index.clone(),
                            key.clone(),
                        ));
                    }
                    Ok(frame_value(f.select(&labels)?))
                }
                Value::Object(o) if o.as_any().is::<super::index::IndexObj>() => {
                    let labels = o.iter().unwrap_or(Ok(Vec::new()))?;
                    Ok(frame_value(f.select(&labels)?))
                }
                _ => Ok(series_value(
                    f.column(key)?.clone(),
                    f.index.clone(),
                    key.clone(),
                )),
            }
        })())
    }

    fn takes_slices(&self) -> bool {
        true
    }

    fn set_item(&self, key: Value, value: Value) -> Option<Result<(), NativeError>> {
        let mut f = self.0.borrow_mut();
        Some((|| {
            if let Some(rows) = f.row_key(&key)? {
                // df[mask] = scalar
                if !matches!(operand(&value), Operand::Scalar(_)) {
                    return Err(NativeError::value_error(
                        "df[rows] = ... takes one value here - use df.loc[rows, column] = ...",
                    ));
                }
                for (_, c) in f.cols.iter_mut() {
                    for r in &rows {
                        c.set(*r, value.clone());
                    }
                }
                return Ok(());
            }
            if let Value::List(labels) = &key {
                let labels = labels.borrow().clone();
                let src = frame_of(&value);
                if src.is_none()
                    && let Operand::Values(values) = operand(&value)
                {
                    let columns = FrameData::per_column(&values, labels.len(), f.nrows())
                        .ok_or_else(|| {
                            NativeError::value_error("Columns must be same length as key")
                        })?;
                    for (l, values) in labels.into_iter().zip(columns) {
                        f.set_column(l, Col::from_values(values));
                    }
                    return Ok(());
                }
                for (k, l) in labels.iter().enumerate() {
                    let col = match &src {
                        Some(s) => {
                            s.borrow().cols.get(k).map(|c| c.1.clone()).ok_or_else(|| {
                                NativeError::value_error("Columns must be same length as key")
                            })?
                        }
                        None => f.column_from(&value)?,
                    };
                    f.set_column(l.clone(), col);
                }
                return Ok(());
            }
            if frame_of(&value).is_some() {
                return Err(NativeError::value_error(
                    "Cannot set a DataFrame with multiple columns to the single column",
                ));
            }
            let col = f.column_from(&value)?;
            f.set_column(key, col);
            Ok(())
        })())
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(self
            .0
            .borrow()
            .cols
            .iter()
            .map(|(l, _)| l.clone())
            .collect()))
    }

    fn len(&self) -> Option<usize> {
        Some(self.0.borrow().nrows())
    }

    fn contains(&self, x: &Value) -> Option<Result<bool, NativeError>> {
        Some(Ok(self.0.borrow().position(x).is_some()))
    }

    fn binary_op(
        &self,
        op: BinOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        let f = self.0.borrow();
        Some((|| {
            if frame_of(other).is_some() || series_of(other).is_some() {
                return Err(NativeError::type_error(
                    "arithmetic between two tables is not in the pandas subset - compute per column",
                ));
            }
            let mut out = f.clone();
            for (l, c) in out.cols.iter_mut() {
                let s = SeriesData {
                    col: c.clone(),
                    index: f.index.clone(),
                    name: l.clone(),
                };
                *c = series_of(&s.binary(op, other, reflected)?)
                    .map(|s| s.col)
                    .unwrap_or_else(|| c.clone());
            }
            Ok(frame_value(out))
        })())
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
        let f = self.0.borrow();
        Some((|| {
            let mut out = f.clone();
            for (l, c) in out.cols.iter_mut() {
                let s = SeriesData {
                    col: c.clone(),
                    index: f.index.clone(),
                    name: l.clone(),
                };
                *c = series_of(&s.compare(op, other, reflected)?)
                    .map(|s| s.col)
                    .unwrap_or_else(|| c.clone());
            }
            Ok(frame_value(out))
        })())
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(method(&self.0, ctx, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::DataFrame, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl FrameData {
    /// The rows `df[key]` means: a slice or a mask (`None`: columns).
    fn row_key(&self, key: &Value) -> Result<Option<Vec<usize>>, NativeError> {
        if let Some(rows) = slice_key(&self.index, key)? {
            return Ok(Some(rows));
        }
        SeriesData::mask_rows(&self.index, key).map_err(|e| NativeError {
            kind: if e.kind == ExcKind::IndexError {
                ExcKind::ValueError
            } else {
                e.kind
            },
            ..e
        })
    }
}

/// The rows of the slice `key` (`None`: no slice) of a table or series
/// itself: by position, by label if its ends are labels.
pub(crate) fn slice_key(labels: &Index, key: &Value) -> Result<Option<Vec<usize>>, NativeError> {
    let Value::Object(o) = key else {
        return Ok(None);
    };
    let Some(slice) = o.as_any().downcast_ref::<SliceValue>() else {
        return Ok(None);
    };
    let positions = [&slice.lower, &slice.upper]
        .iter()
        .all(|v| matches!(v, Value::None | Value::Int(_)));
    select_axis(labels, key, positions).map(|(rows, _)| Some(rows))
}

fn slice_rows(
    n: usize,
    lower: Option<i64>,
    upper: Option<i64>,
    step: Option<i64>,
) -> Result<Vec<usize>, NativeError> {
    let (start, st, count) = crate::interp::slice_indices(n, lower, upper, step)
        .map_err(|_| NativeError::value_error("slice step cannot be zero"))?;
    Ok((0..count)
        .map(|k| (start + k as i64 * st) as usize)
        .collect())
}

fn labels_arg(ctx: &mut CallCtx<'_>, v: &Value) -> Result<Vec<Value>, NativeError> {
    match v {
        Value::None => Ok(Vec::new()),
        Value::List(_) | Value::Tuple(_) => ctx.collect(v),
        Value::Object(o) if o.as_any().is::<super::index::IndexObj>() => ctx.collect(v),
        other => Ok(vec![other.clone()]),
    }
}

fn method(
    rc: &Rc<RefCell<FrameData>>,
    ctx: &mut CallCtx<'_>,
    name: &str,
    args: Args,
) -> Result<Value, NativeError> {
    let f = rc.borrow().clone();
    match name {
        "head" | "tail" => {
            let a = bind(args, name, &["n"], 0)?;
            let k = if matches!(a[0], Value::None) {
                5
            } else {
                integer(&a[0], "")?
            };
            let n = f.nrows() as i64;
            let k = if k < 0 { (n + k).max(0) } else { k.min(n) } as usize;
            let rows: Vec<usize> = if name == "head" {
                (0..k).collect()
            } else {
                (f.nrows() - k..f.nrows()).collect()
            };
            Ok(frame_value(f.take(&rows)))
        }
        "copy" => Ok(frame_value(f)),
        "sort_values" => {
            let a = bind(
                args,
                name,
                &["by", "ascending", "na_position", "ignore_index", "kind"],
                1,
            )?;
            let by = labels_arg(ctx, &a[0])?;
            let asc: Vec<bool> = match &a[1] {
                Value::None => vec![true; by.len()],
                Value::List(_) | Value::Tuple(_) => {
                    ctx.collect(&a[1])?.iter().map(Value::truthy).collect()
                }
                v => vec![v.truthy(); by.len()],
            };
            let keys: Vec<Vec<Value>> = by
                .iter()
                .map(|b| f.column(b).map(Col::values))
                .collect::<Result<_, _>>()?;
            check_sortable(&keys)?;
            let rows = sort_rows_na(&keys, &asc, na_first(&a[2])?);
            let mut out = f.take(&rows);
            if flag(&a[3], false) {
                out.index = Index::range(out.nrows());
            }
            Ok(frame_value(out))
        }
        "sort_index" => {
            let a = bind(args, name, &["ascending"], 0)?;
            let keys = [f.index.all()];
            check_sortable(&keys)?;
            let rows = sort_rows(&keys, &[flag(&a[0], true)]);
            Ok(frame_value(f.take(&rows)))
        }
        "reset_index" => {
            let a = bind(args, name, &["level", "drop"], 0)?;
            let n = f.nrows();
            let mut out = f.clone();
            if !flag(&a[1], false) {
                let mut cols: Vec<(Value, Col)> = f
                    .index
                    .to_columns()
                    .into_iter()
                    .map(|(n, c)| (str_value(n), c))
                    .collect();
                cols.extend(out.cols);
                out.cols = cols;
            }
            out.index = Index::range(n);
            Ok(frame_value(out))
        }
        "set_index" => {
            let a = bind(args, name, &["keys", "drop"], 1)?;
            let keys = labels_arg(ctx, &a[0])?;
            let mut out = f.clone();
            let cols: Vec<Vec<Value>> = keys
                .iter()
                .map(|k| f.column(k).map(Col::values))
                .collect::<Result<_, _>>()?;
            let labels: Vec<Value> = if keys.len() == 1 {
                cols[0].clone()
            } else {
                (0..f.nrows())
                    .map(|i| Value::tuple(cols.iter().map(|c| c[i].clone()).collect()))
                    .collect()
            };
            out.index = Index {
                labels: Labels::Values(labels),
                names: keys.iter().map(|k| Some(label_text(k))).collect(),
            };
            if flag(&a[1], true) {
                out.cols
                    .retain(|(l, _)| !keys.iter().any(|k| crate::ops::eq(k, l)));
            }
            Ok(frame_value(out))
        }
        "rename" => {
            let a = bind(args, name, &["mapper", "index", "columns"], 0)?;
            let mut out = f.clone();
            if let Value::Dict(d) = &a[2] {
                let d = d.borrow();
                for (l, _) in out.cols.iter_mut() {
                    if let Ok(k) = crate::ops::key_of(l)
                        && let Some(v) = d.get(&k)
                    {
                        *l = v.clone();
                    }
                }
            } else if !matches!(a[2], Value::None) {
                return Err(NativeError::type_error(
                    "rename(columns=...) takes a dict here",
                ));
            }
            match &a[1] {
                Value::None => {}
                Value::Dict(d) => {
                    let d = d.borrow();
                    let labels = f.index.all().into_iter().map(|l| {
                        let new = crate::ops::key_of(&l).ok().and_then(|k| d.get(&k).cloned());
                        new.unwrap_or(l)
                    });
                    out.index = Index {
                        labels: Labels::Values(labels.collect()),
                        names: f.index.names.clone(),
                    };
                }
                _ => {
                    return Err(NativeError::type_error(
                        "rename(index=...) takes a dict here",
                    ));
                }
            }
            if !matches!(a[0], Value::None) {
                return Err(NativeError::type_error(
                    "rename() takes columns= or index= here",
                ));
            }
            Ok(frame_value(out))
        }
        "drop" => {
            let a = bind(
                args,
                name,
                &["labels", "axis", "index", "columns", "errors"],
                0,
            )?;
            let axis1 = matches!(&a[1], Value::Int(1)) || a[1].as_str() == Some("columns");
            let cols = if !matches!(a[3], Value::None) {
                labels_arg(ctx, &a[3])?
            } else if axis1 {
                labels_arg(ctx, &a[0])?
            } else {
                Vec::new()
            };
            let rows = if !matches!(a[2], Value::None) {
                labels_arg(ctx, &a[2])?
            } else if !axis1 {
                labels_arg(ctx, &a[0])?
            } else {
                Vec::new()
            };
            let ignore = a[4].as_str() == Some("ignore");
            let mut out = f.clone();
            for c in &cols {
                if out.position(c).is_none() && !ignore {
                    return Err(NativeError::key_error(format!(
                        "[{}] not found in axis",
                        crate::format::repr(c)
                    )));
                }
                out.cols.retain(|(l, _)| !crate::ops::eq(l, c));
            }
            if !rows.is_empty() {
                if let Some(r) = rows.iter().find(|r| f.index.position(r).is_none())
                    && !ignore
                {
                    return Err(NativeError::key_error(format!(
                        "[{}] not found in axis",
                        crate::format::repr(r)
                    )));
                }
                let keep: Vec<usize> = (0..f.nrows())
                    .filter(|i| !rows.iter().any(|r| crate::ops::eq(r, &f.index.get(*i))))
                    .collect();
                out = out.take(&keep);
            }
            Ok(frame_value(out))
        }
        "dropna" => {
            let a = bind(args, name, &["axis", "how", "subset"], 0)?;
            let all = a[1].as_str() == Some("all");
            if along_rows(&a[0])? {
                if !matches!(a[2], Value::None) {
                    return Err(NativeError::value_error(
                        "dropna(axis=1, subset=...) is not offered in internal scripts",
                    ));
                }
                // The columns with (any or all) missing values go.
                let mut out = f.clone();
                out.cols.retain(|(_, c)| {
                    let na = (0..c.len()).filter(|i| c.is_na(*i)).count();
                    if all {
                        na < c.len() || c.len() == 0
                    } else {
                        na == 0
                    }
                });
                return Ok(frame_value(out));
            }
            let subset = labels_arg(ctx, &a[2])?;
            let cols: Vec<&Col> = if subset.is_empty() {
                f.cols.iter().map(|(_, c)| c).collect()
            } else {
                subset
                    .iter()
                    .map(|s| f.column(s))
                    .collect::<Result<_, _>>()?
            };
            let rows: Vec<usize> = (0..f.nrows())
                .filter(|i| {
                    let na = cols.iter().filter(|c| c.is_na(*i)).count();
                    if all {
                        na < cols.len() || cols.is_empty()
                    } else {
                        na == 0
                    }
                })
                .collect();
            Ok(frame_value(f.take(&rows)))
        }
        "fillna" => {
            let a = bind(args, name, &["value"], 1)?;
            let mut out = f.clone();
            for (l, c) in out.cols.iter_mut() {
                let fill = match &a[0] {
                    Value::Dict(d) => match crate::ops::key_of(l)
                        .ok()
                        .and_then(|k| d.borrow().get(&k).cloned())
                    {
                        Some(v) => v,
                        None => continue,
                    },
                    v => v.clone(),
                };
                if !(0..c.len()).any(|i| c.is_na(i)) {
                    continue;
                }
                let vals: Vec<Value> = c
                    .values()
                    .into_iter()
                    .map(|v| if is_missing(&v) { fill.clone() } else { v })
                    .collect();
                let new = Col::from_values(vals);
                *c = if c.dtype() == DType::Float && new.dtype() == DType::Int {
                    Col::Float(new.to_float().unwrap_or_default())
                } else {
                    new
                };
            }
            Ok(frame_value(out))
        }
        "isna" | "isnull" | "notna" | "notnull" => {
            let want = name.starts_with("is");
            let mut out = f.clone();
            for (_, c) in out.cols.iter_mut() {
                *c = Col::Bool((0..c.len()).map(|i| c.is_na(i) == want).collect());
            }
            Ok(frame_value(out))
        }
        "assign" => {
            let mut out = f.clone();
            if !args.positional.is_empty() {
                return Err(NativeError::type_error(
                    "assign() takes only keyword arguments",
                ));
            }
            for (k, v) in args.keywords {
                let v = match &v {
                    Value::Function(_)
                    | Value::Native(_)
                    | Value::Builtin(_)
                    | Value::BoundMethod(_) => {
                        ctx.call(&v, Args::new(vec![frame_value(out.clone())]))?
                    }
                    other => other.clone(),
                };
                let col = out.column_from(&v)?;
                out.set_column(Value::Str(k), col);
            }
            Ok(frame_value(out))
        }
        "groupby" => {
            let a = bind(args, name, &["by", "as_index", "sort", "dropna"], 1)?;
            groupby::new(ctx, rc.clone(), &a)
        }
        "merge" => {
            let a = bind(
                args,
                name,
                &["right", "how", "on", "left_on", "right_on", "suffixes"],
                1,
            )?;
            merge(ctx, &f, &a)
        }
        "pivot_table" => {
            let a = bind(
                args,
                name,
                &["values", "index", "columns", "aggfunc", "fill_value"],
                0,
            )?;
            groupby::pivot_table(ctx, &f, &a)
        }
        "describe" => {
            bind(args, name, &[], 0)?;
            let numeric: Vec<&(Value, Col)> = f
                .cols
                .iter()
                .filter(|(_, c)| c.dtype().numeric() && c.dtype() != DType::Bool)
                .collect();
            let chosen: Vec<&(Value, Col)> = if numeric.is_empty() {
                f.cols.iter().collect()
            } else {
                numeric
            };
            let mut labels = Vec::new();
            let mut cols = Vec::new();
            for (l, c) in chosen {
                let s = SeriesData {
                    col: c.clone(),
                    index: f.index.clone(),
                    name: l.clone(),
                };
                let (ls, col) = describe(&s)?;
                labels = ls;
                cols.push((l.clone(), col));
            }
            Ok(new_frame(
                cols,
                Index::values(labels.into_iter().map(str_value).collect(), None),
            ))
        }
        "sum" | "mean" | "median" | "min" | "max" | "count" | "std" | "var" | "nunique" => {
            let a = bind(args, name, &["axis", "numeric_only", "skipna", "ddof"], 0)?;
            let numeric_only = flag(&a[1], false);
            let skipna = flag(&a[2], true);
            if along_rows(&a[0])? {
                let ddof = if matches!(a[3], Value::None) {
                    1
                } else {
                    integer(&a[3], "")?
                };
                return reduce_rows(&f, name, numeric_only, skipna, ddof);
            }
            let mut labels = Vec::new();
            let mut values = Vec::new();
            for (l, c) in &f.cols {
                if numeric_only && !c.dtype().numeric() {
                    continue;
                }
                let s = series_value(c.clone(), f.index.clone(), l.clone());
                let Value::Object(o) = &s else { continue };
                let mut sub = Args::default();
                if matches!(name, "std" | "var") && !matches!(a[3], Value::None) {
                    sub.keywords.push((std::rc::Rc::from("ddof"), a[3].clone()));
                }
                if !skipna && !matches!(name, "count" | "nunique") {
                    sub.keywords
                        .push((std::rc::Rc::from("skipna"), Value::Bool(false)));
                }
                let r = o
                    .call_method(ctx, name, sub)
                    .unwrap_or_else(|| Err(no_method("Series", name)))
                    .map_err(|e| {
                        if e.kind == ExcKind::TypeError
                            && matches!(name, "mean" | "median" | "std" | "var")
                        {
                            NativeError::type_error(format!(
                                "Could not convert column '{}' to numeric (use numeric_only=True)",
                                label_text(l)
                            ))
                        } else {
                            e
                        }
                    })?;
                labels.push(l.clone());
                values.push(r);
            }
            let col = Col::from_values(values);
            let col = if matches!(name, "mean" | "median" | "std" | "var") {
                Col::Float(col.to_float().unwrap_or_default())
            } else {
                col
            };
            Ok(series_value(col, Index::values(labels, None), Value::None))
        }
        "round" => {
            let a = bind(args, name, &["decimals"], 0)?;
            let mut out = f.clone();
            for (l, c) in out.cols.iter_mut() {
                let d = match &a[0] {
                    Value::None => 0,
                    // Decimals per column; the others stay as they are.
                    Value::Dict(d) => match d.borrow().get(&crate::ops::key_of(l)?) {
                        Some(d) => integer(d, "")?,
                        None => continue,
                    },
                    d => integer(d, "")?,
                };
                if let Col::Float(v) = c {
                    *c = Col::Float(v.iter().map(|x| round_to(*x, d)).collect());
                }
            }
            Ok(frame_value(out))
        }
        "astype" => {
            let a = bind(args, name, &["dtype"], 1)?;
            let mut out = f.clone();
            for (l, c) in out.cols.iter_mut() {
                let want = match &a[0] {
                    Value::Dict(d) => match crate::ops::key_of(l)
                        .ok()
                        .and_then(|k| d.borrow().get(&k).cloned())
                    {
                        Some(v) => v,
                        None => continue,
                    },
                    v => v.clone(),
                };
                let to_str = matches!(&want, Value::Type(t) if **t == crate::value::Ty::Str)
                    || want.as_str() == Some("str");
                *c = astype(c, dtype_arg(&want)?, to_str)?;
            }
            Ok(frame_value(out))
        }
        "drop_duplicates" => {
            let a = bind(args, name, &["subset", "keep", "ignore_index"], 0)?;
            let subset = labels_arg(ctx, &a[0])?;
            let cols: Vec<&Col> = if subset.is_empty() {
                f.cols.iter().map(|(_, c)| c).collect()
            } else {
                subset
                    .iter()
                    .map(|s| f.column(s))
                    .collect::<Result<_, _>>()?
            };
            let keep_last = a[1].as_str() == Some("last");
            // `keep=False`: every row that has a twin goes.
            let keep_none = matches!(a[1], Value::Bool(false));
            if !keep_none
                && !matches!(a[1], Value::None)
                && !keep_last
                && a[1].as_str() != Some("first")
            {
                return Err(NativeError::value_error(
                    "keep must be either \"first\", \"last\" or False",
                ));
            }
            let row_key = |i: usize| -> Vec<Value> { cols.iter().map(|c| c.get(i)).collect() };
            let same = |x: &[Value], y: &[Value]| {
                x.iter()
                    .zip(y)
                    .all(|(p, q)| crate::ops::eq(p, q) || (is_missing(p) && is_missing(q)))
            };
            let mut seen: Vec<Vec<Value>> = Vec::new();
            if keep_none {
                // How often each key is there; a row stays when once.
                let mut times: Vec<usize> = Vec::new();
                let mut which: Vec<usize> = Vec::with_capacity(f.nrows());
                for i in 0..f.nrows() {
                    let k = row_key(i);
                    match seen.iter().position(|s| same(s, &k)) {
                        Some(at) => {
                            times[at] += 1;
                            which.push(at);
                        }
                        None => {
                            seen.push(k);
                            times.push(1);
                            which.push(seen.len() - 1);
                        }
                    }
                }
                let rows: Vec<usize> = (0..f.nrows()).filter(|i| times[which[*i]] == 1).collect();
                let mut out = f.take(&rows);
                if flag(&a[2], false) {
                    out.index = Index::range(out.nrows());
                }
                return Ok(frame_value(out));
            }
            let order_: Vec<usize> = if keep_last {
                (0..f.nrows()).rev().collect()
            } else {
                (0..f.nrows()).collect()
            };
            let mut rows = Vec::new();
            for i in order_ {
                let k = row_key(i);
                if !seen.iter().any(|s| same(s, &k)) {
                    seen.push(k);
                    rows.push(i);
                }
            }
            rows.sort_unstable();
            let mut out = f.take(&rows);
            if flag(&a[2], false) {
                out.index = Index::range(out.nrows());
            }
            Ok(frame_value(out))
        }
        "iterrows" => Ok(Value::list(
            (0..f.nrows())
                .map(|i| Value::tuple(vec![f.index.get(i), f.row(i)]))
                .collect(),
        )),
        "items" => Ok(Value::list(
            f.cols
                .iter()
                .map(|(l, c)| {
                    Value::tuple(vec![
                        l.clone(),
                        series_value(c.clone(), f.index.clone(), l.clone()),
                    ])
                })
                .collect(),
        )),
        "to_dict" => {
            let a = bind(args, name, &["orient"], 0)?;
            let orient = a[0].as_str().unwrap_or("dict").to_string();
            to_dict(&f, &orient)
        }
        "to_csv" => io::frame_to_csv(&f, ctx, args),
        "to_string" => {
            let a = bind(args, name, &["index"], 0)?;
            let cols: Vec<(String, &Col)> =
                f.cols.iter().map(|(l, c)| (label_text(l), c)).collect();
            if !flag(&a[0], true) {
                return Err(NativeError::value_error(
                    "to_string(index=False) is not in the pandas subset",
                ));
            }
            Ok(str_value(fmt::frame_to_string(
                &cols,
                &f.index,
                f.columns_name.as_deref(),
                false,
            )))
        }
        "apply" | "applymap" | "map" | "query" | "eval" | "melt" | "pivot" | "transpose"
        | "join" => Err(NativeError::new(
            ExcKind::AttributeError,
            format!("DataFrame.{name}() is not in the pandas subset of internal scripts"),
        )),
        _ => Err(no_method("DataFrame", name)),
    }
}

fn to_dict(f: &FrameData, orient: &str) -> Result<Value, NativeError> {
    let dict_of = |pairs: Vec<(Value, Value)>| -> Result<Value, NativeError> {
        let mut d = crate::value::Dict::default();
        for (k, v) in pairs {
            d.insert(crate::ops::key_of(&k)?, k, v);
        }
        Ok(Value::dict(d))
    };
    match orient {
        "list" => dict_of(
            f.cols
                .iter()
                .map(|(l, c)| (l.clone(), Value::list(c.values())))
                .collect(),
        ),
        "records" => Ok(Value::list(
            (0..f.nrows())
                .map(|i| dict_of(f.cols.iter().map(|(l, c)| (l.clone(), c.get(i))).collect()))
                .collect::<Result<_, _>>()?,
        )),
        "dict" => dict_of(
            f.cols
                .iter()
                .map(|(l, c)| {
                    Ok((
                        l.clone(),
                        dict_of((0..f.nrows()).map(|i| (f.index.get(i), c.get(i))).collect())?,
                    ))
                })
                .collect::<Result<Vec<_>, NativeError>>()?,
        ),
        other => Err(NativeError::value_error(format!(
            "orient '{other}' not understood (internal scripts: dict, list, records)"
        ))),
    }
}

// ------------------------------------------------------------ loc / iloc

/// `df.loc` / `df.iloc`.
pub(crate) struct FrameIndexer {
    frame: Rc<RefCell<FrameData>>,
    positional: bool,
}

/// What a row or column key selects: rows (positions) and whether it was
/// one label (a scalar result on that axis).
fn select_axis(
    labels: &Index,
    key: &Value,
    positional: bool,
) -> Result<(Vec<usize>, bool), NativeError> {
    let n = labels.len();
    if let Value::Object(o) = key
        && let Some(sl) = o.as_any().downcast_ref::<SliceValue>()
    {
        if positional
            || (matches!(sl.lower, Value::None | Value::Int(_))
                && matches!(sl.upper, Value::None | Value::Int(_))
                && labels.is_range())
        {
            let rows = slice_rows(n, sl.lower.as_int(), sl.upper.as_int(), sl.step.as_int())?;
            if !positional && !matches!(sl.upper, Value::None) {
                // loc slices include the end label.
                let mut rows = rows;
                if let Some(u) = sl.upper.as_int()
                    && (u as usize) < n
                    && !rows.contains(&(u as usize))
                {
                    rows.push(u as usize);
                }
                return Ok((rows, false));
            }
            return Ok((rows, false));
        }
        let start = match &sl.lower {
            Value::None => 0,
            l => labels
                .position(l)
                .ok_or_else(|| NativeError::missing_key(l.clone()))?,
        };
        let end = match &sl.upper {
            Value::None => n.saturating_sub(1),
            u => labels
                .position(u)
                .ok_or_else(|| NativeError::missing_key(u.clone()))?,
        };
        let step = match &sl.step {
            Value::None => 1,
            s => integer(s, "")?,
        };
        if step < 1 {
            return Err(NativeError::value_error(
                "a slice of labels takes a step of 1 or more here",
            ));
        }
        return Ok((
            (start..n.min(end + 1)).step_by(step as usize).collect(),
            false,
        ));
    }
    if let Some(rows) = SeriesData::mask_rows(labels, key)? {
        return Ok((rows, false));
    }
    let list: Option<Vec<Value>> = match key {
        Value::List(l) => Some(l.borrow().clone()),
        Value::Object(o)
            if o.as_any().is::<super::NdArray>() || o.as_any().is::<super::index::IndexObj>() =>
        {
            o.iter().transpose()?
        }
        _ => None,
    };
    if let Some(list) = list {
        let mut rows = Vec::new();
        for k in &list {
            rows.push(if positional {
                pos(k, n)?
            } else {
                labels
                    .position(k)
                    .ok_or_else(|| NativeError::missing_key(k.clone()))?
            });
        }
        return Ok((rows, false));
    }
    if positional {
        return Ok((vec![pos(key, n)?], true));
    }
    let rows = labels.positions(key);
    if rows.is_empty() {
        return Err(NativeError::missing_key(key.clone()));
    }
    Ok((rows.clone(), rows.len() == 1))
}

fn pos(k: &Value, n: usize) -> Result<usize, NativeError> {
    let i = integer(k, "")?;
    let n = n as i64;
    if !(-n..n).contains(&i) {
        return Err(NativeError::index_error(
            "single positional indexer is out-of-bounds",
        ));
    }
    Ok(if i < 0 { (i + n) as usize } else { i as usize })
}

impl FrameIndexer {
    fn columns_index(f: &FrameData) -> Index {
        Index::values(f.cols.iter().map(|(l, _)| l.clone()).collect(), None)
    }

    fn get(&self, key: &Value) -> Result<Value, NativeError> {
        let f = self.frame.borrow();
        let (rk, ck) = match key {
            Value::Tuple(t) if t.len() == 2 && f.index.levels() == 1 => {
                (t[0].clone(), Some(t[1].clone()))
            }
            other => (other.clone(), None),
        };
        let (rows, one_row) = select_axis(&f.index, &rk, self.positional)?;
        let (cols, one_col) = match &ck {
            None => ((0..f.cols.len()).collect(), false),
            Some(c) => select_axis(&Self::columns_index(&f), c, self.positional)?,
        };
        match (one_row, one_col) {
            (true, true) => Ok(f.cols[cols[0]].1.get(rows[0])),
            (true, false) => {
                let sub = FrameData {
                    cols: cols.iter().map(|c| f.cols[*c].clone()).collect(),
                    index: f.index.clone(),
                    columns_name: None,
                };
                Ok(sub.row(rows[0]))
            }
            (false, true) => {
                let (l, c) = &f.cols[cols[0]];
                Ok(series_value(c.take(&rows), f.index.take(&rows), l.clone()))
            }
            (false, false) => {
                let sub = FrameData {
                    cols: cols.iter().map(|c| f.cols[*c].clone()).collect(),
                    index: f.index.clone(),
                    columns_name: f.columns_name.clone(),
                };
                Ok(frame_value(sub.take(&rows)))
            }
        }
    }

    fn set(&self, key: Value, value: Value) -> Result<(), NativeError> {
        let mut f = self.frame.borrow_mut();
        let (rk, ck) = match &key {
            Value::Tuple(t) if t.len() == 2 => (t[0].clone(), Some(t[1].clone())),
            other => (other.clone(), None),
        };
        let (rows, _) = select_axis(&f.index, &rk, self.positional)?;
        let col_labels: Vec<Value> = match &ck {
            None => f.cols.iter().map(|(l, _)| l.clone()).collect(),
            Some(c)
                if !self.positional && !matches!(c, Value::List(_)) && f.position(c).is_none() =>
            {
                // A new column: missing everywhere else.
                let n = f.nrows();
                f.cols.push((c.clone(), Col::Float(vec![f64::NAN; n])));
                vec![c.clone()]
            }
            Some(c) => {
                let (cols, _) = select_axis(&Self::columns_index(&f), c, self.positional)?;
                cols.iter().map(|i| f.cols[*i].0.clone()).collect()
            }
        };
        let values: Vec<Value> = match operand(&value) {
            Operand::Scalar(v) => vec![v; rows.len()],
            Operand::Values(v) if col_labels.len() != 1 => {
                let columns =
                    FrameData::per_column(&v, col_labels.len(), rows.len()).ok_or_else(|| {
                        NativeError::value_error(
                            "Must have equal len keys and value when setting with an iterable",
                        )
                    })?;
                for (l, values) in col_labels.iter().zip(columns) {
                    let p = f
                        .position(l)
                        .ok_or_else(|| NativeError::missing_key(l.clone()))?;
                    let col = &mut f.cols[p].1;
                    for (r, v) in rows.iter().zip(values) {
                        col.set(*r, v);
                    }
                }
                return Ok(());
            }
            Operand::Values(v) => v,
            Operand::Series(s) => rows
                .iter()
                .map(|r| {
                    s.index
                        .position(&f.index.get(*r))
                        .map_or_else(nan, |p| s.col.get(p))
                })
                .collect(),
        };
        if values.len() != rows.len() {
            return Err(NativeError::value_error(
                "Must have equal len keys and value when setting with an iterable",
            ));
        }
        for l in col_labels {
            let p = f
                .position(&l)
                .ok_or_else(|| NativeError::missing_key(l.clone()))?;
            let col = &mut f.cols[p].1;
            for (r, v) in rows.iter().zip(&values) {
                col.set(*r, v.clone());
            }
        }
        Ok(())
    }
}

impl NativeObject for FrameIndexer {
    fn type_name(&self) -> &str {
        if self.positional {
            "_iLocIndexer"
        } else {
            "_LocIndexer"
        }
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(self.get(key))
    }

    fn takes_slices(&self) -> bool {
        true
    }

    fn set_item(&self, key: Value, value: Value) -> Option<Result<(), NativeError>> {
        Some(self.set(key, value))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `s.loc` / `s.iloc`: a view of the series, so that writing to it changes
/// the series.
pub(crate) struct SeriesIndexer {
    pub(crate) series: Rc<super::series::SeriesObj>,
    pub(crate) positional: bool,
}

impl SeriesIndexer {
    fn get(&self, key: &Value) -> Result<Value, NativeError> {
        let s = self.series.0.borrow();
        let (rows, one) = select_axis(&s.index, key, self.positional)?;
        if one {
            return Ok(s.col.get(rows[0]));
        }
        let t = s.take(&rows);
        Ok(series_value(t.col, t.index, t.name))
    }

    fn set(&self, key: &Value, value: &Value) -> Result<(), NativeError> {
        let value = operand(value);
        let (rows, _) = select_axis(&self.series.0.borrow().index, key, self.positional)?;
        self.series.0.borrow_mut().assign(&rows, value)
    }
}

impl NativeObject for SeriesIndexer {
    fn type_name(&self) -> &str {
        if self.positional {
            "_iLocIndexer"
        } else {
            "_LocIndexer"
        }
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(self.get(key))
    }

    fn takes_slices(&self) -> bool {
        true
    }

    fn set_item(&self, key: Value, value: Value) -> Option<Result<(), NativeError>> {
        Some(self.set(&key, &value))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `axis`: `True` for along each row (`1`, `"columns"`), `False` for down
/// each column (`0`, `"index"`, `"rows"`, `None`).
fn along_rows(axis: &Value) -> Result<bool, NativeError> {
    match axis {
        Value::None | Value::Int(0) => Ok(false),
        Value::Int(1) => Ok(true),
        v => match v.as_str() {
            Some("index" | "rows") => Ok(false),
            Some("columns") => Ok(true),
            _ => Err(NativeError::value_error(format!(
                "No axis named {} for object type DataFrame",
                crate::format::to_str(v)
            ))),
        },
    }
}

/// A reduction along each row (`axis=1`): one value per row, in pandas'
/// order of operations and dtype.
fn reduce_rows(
    f: &FrameData,
    name: &str,
    numeric_only: bool,
    skipna: bool,
    ddof: i64,
) -> Result<Value, NativeError> {
    let cols: Vec<&Col> = f
        .cols
        .iter()
        .map(|(_, c)| c)
        .filter(|c| !numeric_only || c.dtype().numeric())
        .collect();
    let n = f.nrows();
    let col = match name {
        "count" => Col::Int(
            (0..n)
                .map(|i| cols.iter().filter(|c| !c.is_na(i)).count() as i64)
                .collect(),
        ),
        "nunique" => Col::Int(
            (0..n)
                .map(|i| {
                    let mut seen: Vec<Value> = Vec::new();
                    for c in &cols {
                        let v = c.get(i);
                        if !is_missing(&v) && !seen.iter().any(|x| crate::ops::eq(x, &v)) {
                            seen.push(v);
                        }
                    }
                    seen.len() as i64
                })
                .collect(),
        ),
        _ => {
            if let Some((l, _)) = f
                .cols
                .iter()
                .find(|(_, c)| !numeric_only && !c.dtype().numeric())
            {
                return Err(NativeError::type_error(format!(
                    "Could not convert column '{}' to numeric (use numeric_only=True)",
                    label_text(l)
                )));
            }
            let ints = cols.iter().all(|c| c.dtype() == DType::Int);
            let int_sum = cols
                .iter()
                .all(|c| matches!(c.dtype(), DType::Int | DType::Bool));
            if name == "sum" && int_sum {
                // No missing value in int and bool columns.
                Col::Int(
                    (0..n)
                        .map(|i| {
                            cols.iter().fold(0i64, |s, c| {
                                s.wrapping_add(c.f64_at(i).unwrap_or(0.0) as i64)
                            })
                        })
                        .collect(),
                )
            } else if matches!(name, "min" | "max") && ints && !cols.is_empty() {
                let pick = |i: usize| {
                    let v = cols.iter().map(|c| match c {
                        Col::Int(v) => v[i],
                        _ => 0,
                    });
                    if name == "max" { v.max() } else { v.min() }.unwrap_or(0)
                };
                Col::Int((0..n).map(pick).collect())
            } else {
                // NaN for a missing value; zero-filled copy for the sums.
                let mut row: Vec<f64> = Vec::with_capacity(cols.len());
                let mut zeroed: Vec<f64> = Vec::with_capacity(cols.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    row.clear();
                    row.extend(cols.iter().map(|c| c.f64_at(i).unwrap_or(f64::NAN)));
                    out.push(reduce_row(name, &mut row, &mut zeroed, skipna, ddof));
                }
                Col::Float(out)
            }
        }
    };
    Ok(series_value(col, f.index.clone(), Value::None))
}

/// One row's `name`: pandas' `nansum`, `nanmean`, … on the row's values
/// (`NaN` = missing).
fn reduce_row(name: &str, row: &mut [f64], zeroed: &mut Vec<f64>, skipna: bool, ddof: i64) -> f64 {
    let present = row.iter().filter(|x| !x.is_nan()).count();
    if !skipna && present < row.len() {
        return f64::NAN;
    }
    zeroed.clear();
    zeroed.extend(row.iter().map(|x| if x.is_nan() { 0.0 } else { *x }));
    match name {
        "sum" => crate::pandas::np_sum(zeroed),
        "mean" if present == 0 => f64::NAN,
        "mean" => crate::pandas::np_sum(zeroed) / present as f64,
        "min" | "max" => {
            let v = row.iter().copied().filter(|x| !x.is_nan());
            let best = if name == "max" {
                v.fold(f64::NEG_INFINITY, f64::max)
            } else {
                v.fold(f64::INFINITY, f64::min)
            };
            if present == 0 { f64::NAN } else { best }
        }
        "median" => {
            let mut v: Vec<f64> = row.iter().copied().filter(|x| !x.is_nan()).collect();
            super::series::median(&mut v)
        }
        // "std" | "var": nanvar on the zero-filled values.
        _ => {
            let d = present as i64 - ddof;
            let var = if d <= 0 {
                f64::NAN
            } else {
                let avg = crate::pandas::np_sum(zeroed) / present as f64;
                for (z, x) in zeroed.iter_mut().zip(row.iter()) {
                    *z = if x.is_nan() {
                        0.0
                    } else {
                        (avg - *z) * (avg - *z)
                    };
                }
                crate::pandas::np_sum(zeroed) / d as f64
            };
            if name == "std" { var.sqrt() } else { var }
        }
    }
}

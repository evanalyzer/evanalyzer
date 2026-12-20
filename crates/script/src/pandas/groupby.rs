//! # groupby
//!
//! `df.groupby(...)` and `pd.pivot_table`: rows grouped by key columns,
//! one result row per group. The sums follow pandas' cython kernels so
//! the last digit matches: Kahan-compensated `sum` / `mean`, Welford
//! `var` / `std`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, DType, is_missing, nan};
use super::frame::{FrameData, frame_value, new_frame};
use super::index::{Index, Labels};
use super::series::{SeriesData, median, quantile, series_value, sort_rows};
use super::{kwarg, no_method, series_of};
use crate::host::{Args, CallCtx, NativeError, NativeObject};
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::Key;
use crate::value::{ExcKind, Value};
use rustc_hash::FxHashMap;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct GroupBy {
    frame: Rc<FrameData>,
    keys: Vec<Value>,
    /// `by` was a list: iteration keys are tuples.
    by_list: bool,
    as_index: bool,
    sort: bool,
    dropna: bool,
    /// `gb["x"]` / `gb[["x", "y"]]`.
    selection: Option<Vec<Value>>,
    /// Selected with one label: a SeriesGroupBy.
    single: bool,
}

/// One group: its key values and its rows.
struct Group {
    key: Vec<Value>,
    rows: Vec<usize>,
}

/// `df.groupby(by, as_index, sort, dropna)`.
pub(crate) fn new(
    ctx: &mut CallCtx<'_>,
    frame: Rc<RefCell<FrameData>>,
    a: &[Value],
) -> Result<Value, NativeError> {
    let (keys, by_list) = match &a[0] {
        Value::List(_) | Value::Tuple(_) => (ctx.collect(&a[0])?, true),
        v => (vec![v.clone()], false),
    };
    let f = frame.borrow().clone();
    for k in &keys {
        if crate::pandas::series_of(k).is_some() {
            return Err(NativeError::type_error(
                "groupby by a Series is not in the pandas subset - group by column names",
            ));
        }
        f.column(k)?;
    }
    Ok(Value::Object(Rc::new(GroupBy {
        frame: Rc::new(f),
        keys,
        by_list,
        as_index: flag(&a[1], true),
        sort: flag(&a[2], true),
        dropna: flag(&a[3], true),
        selection: None,
        single: false,
    })))
}

fn group_key(vals: &[Value]) -> Option<Vec<Key>> {
    vals.iter().map(Key::of).collect()
}

/// The groups of `frame` by `keys`, sorted by key or in order of first
/// appearance; rows with a missing key are left out when `dropna`.
fn groups_of(
    frame: &FrameData,
    keys: &[Value],
    sort: bool,
    dropna: bool,
) -> Result<Vec<Group>, NativeError> {
    let cols: Vec<&Col> = keys
        .iter()
        .map(|k| frame.column(k))
        .collect::<Result<_, _>>()?;
    let mut map: FxHashMap<Vec<Key>, usize> = FxHashMap::default();
    let mut groups: Vec<Group> = Vec::new();
    for i in 0..frame.nrows() {
        let missing = cols.iter().any(|c| c.is_na(i));
        if dropna && missing {
            continue;
        }
        let mut key: Vec<Value> = cols.iter().map(|c| c.get(i)).collect();
        if missing {
            // A missing key is NaN, also where the column has None.
            for k in key.iter_mut().filter(|k| is_missing(k)) {
                *k = nan();
            }
        }
        let hk = group_key(&key).ok_or_else(|| NativeError::type_error("unhashable group key"))?;
        match map.get(&hk) {
            Some(g) => groups[*g].rows.push(i),
            None => {
                map.insert(hk, groups.len());
                groups.push(Group { key, rows: vec![i] });
            }
        }
    }
    if sort {
        let key_cols: Vec<Vec<Value>> = (0..keys.len())
            .map(|k| groups.iter().map(|g| g.key[k].clone()).collect())
            .collect();
        let order = sort_rows(&key_cols, &vec![true; keys.len()]);
        let mut slots: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
        groups = order.iter().filter_map(|i| slots[*i].take()).collect();
    }
    Ok(groups)
}

/// The index of a result: the group keys (named by the key columns).
fn key_index(groups: &[Group], keys: &[Value]) -> Index {
    let names: Vec<Option<String>> = keys
        .iter()
        .map(|k| Some(crate::format::to_str(k)))
        .collect();
    let labels: Vec<Value> = if keys.len() == 1 {
        groups.iter().map(|g| g.key[0].clone()).collect()
    } else {
        groups.iter().map(|g| Value::tuple(g.key.clone())).collect()
    };
    Index {
        labels: Labels::Values(labels),
        names,
    }
}

/// The group keys as columns (`as_index=False`).
fn key_columns(groups: &[Group], keys: &[Value]) -> Vec<(Value, Col)> {
    keys.iter()
        .enumerate()
        .map(|(k, l)| {
            (
                l.clone(),
                Col::from_values(groups.iter().map(|g| g.key[k].clone()).collect()),
            )
        })
        .collect()
}

// ------------------------------------------------------------ kernels

/// pandas `group_sum` / `group_mean`: Kahan-compensated sum of the
/// present values; `(sum, count)`.
fn kahan(col: &Col, rows: &[usize]) -> (f64, usize) {
    let mut sum = 0.0f64;
    let mut comp = 0.0f64;
    let mut n = 0;
    for r in rows {
        let Some(x) = col.f64_at(*r) else { continue };
        if x.is_nan() {
            continue;
        }
        n += 1;
        let y = x - comp;
        let t = sum + y;
        comp = t - sum - y;
        sum = t;
    }
    (sum, n)
}

/// pandas `group_var`: Welford's running mean and sum of squares.
fn welford(col: &Col, rows: &[usize], ddof: i64) -> f64 {
    let mut n = 0i64;
    let mut mean = 0.0f64;
    let mut ssqdm = 0.0f64;
    for r in rows {
        let Some(x) = col.f64_at(*r) else { continue };
        if x.is_nan() {
            continue;
        }
        n += 1;
        let old = mean;
        mean += (x - old) / n as f64;
        ssqdm += (x - mean) * (x - old);
    }
    if n - ddof <= 0 {
        f64::NAN
    } else {
        ssqdm / (n - ddof) as f64
    }
}

fn present_floats(col: &Col, rows: &[usize]) -> Vec<f64> {
    rows.iter()
        .filter_map(|r| col.f64_at(*r))
        .filter(|x| !x.is_nan())
        .collect()
}

fn numeric_only(col: &Col, how: &str) -> Result<(), NativeError> {
    if col.dtype() == DType::Obj {
        return Err(NativeError::type_error(format!(
            "agg function failed [how->{how},dtype->object]"
        )));
    }
    Ok(())
}

/// One aggregation of one column over one group's rows.
fn agg_one(
    ctx: &mut CallCtx<'_>,
    how: &Value,
    col: &Col,
    rows: &[usize],
    s: &SeriesData,
    ddof: i64,
) -> Result<Value, NativeError> {
    let name = match how {
        Value::Str(n) => n.to_string(),
        f => {
            let sub = s.take(rows);
            return ctx.call(
                f,
                Args::new(vec![series_value(sub.col, sub.index, sub.name)]),
            );
        }
    };
    Ok(match name.as_str() {
        "sum" => match col {
            Col::Int(v) => Value::Int(rows.iter().fold(0i64, |a, r| a.wrapping_add(v[*r]))),
            Col::Bool(v) => Value::Int(rows.iter().filter(|r| v[**r]).count() as i64),
            Col::Float(_) => Value::Float(kahan(col, rows).0),
            Col::Obj(v) => {
                let items: Vec<&Value> = rows
                    .iter()
                    .map(|r| &v[*r])
                    .filter(|x| !is_missing(x))
                    .collect();
                if items.iter().all(|x| matches!(x, Value::Str(_))) {
                    str_value(
                        items
                            .iter()
                            .map(|x| x.as_str().unwrap_or(""))
                            .collect::<String>(),
                    )
                } else {
                    Value::Float(kahan(col, rows).0)
                }
            }
        },
        "mean" => {
            numeric_only(col, "mean")?;
            let (sum, n) = kahan(col, rows);
            Value::Float(if n == 0 { f64::NAN } else { sum / n as f64 })
        }
        "var" | "std" => {
            numeric_only(col, &name)?;
            let v = welford(col, rows, ddof);
            Value::Float(if name == "std" { v.sqrt() } else { v })
        }
        "median" => {
            numeric_only(col, "median")?;
            Value::Float(median(&mut present_floats(col, rows)))
        }
        "min" | "max" => {
            let sub = s.take(rows);
            sub.extreme(name == "max")?
        }
        "count" => Value::Int(rows.iter().filter(|r| !col.is_na(**r)).count() as i64),
        "size" => Value::Int(rows.len() as i64),
        "nunique" => Value::Int(s.take(rows).nunique(true) as i64),
        "first" | "last" => {
            let mut it: Box<dyn Iterator<Item = &usize>> = if name == "first" {
                Box::new(rows.iter())
            } else {
                Box::new(rows.iter().rev())
            };
            it.find(|r| !col.is_na(**r))
                .map_or_else(nan, |r| col.get(*r))
        }
        "prod" => {
            numeric_only(col, "prod")?;
            let p: f64 = present_floats(col, rows).iter().product();
            if col.dtype() == DType::Int || col.dtype() == DType::Bool {
                Value::Int(p as i64)
            } else {
                Value::Float(p)
            }
        }
        other => {
            return Err(NativeError::new(
                ExcKind::AttributeError,
                format!(
                    "'{other}' is not a groupby aggregation of internal scripts (sum, mean, median, min, max, count, size, nunique, std, var, first, last, prod)"
                ),
            ));
        }
    })
}

/// The dtype of an aggregation's results.
fn agg_col(how: &Value, source: &Col, values: Vec<Value>) -> Col {
    let float = matches!(how.as_str(), Some("mean" | "var" | "std" | "median"));
    let col = if values.is_empty() {
        match how.as_str() {
            Some("count" | "size" | "nunique") => Col::Int(Vec::new()),
            Some("sum" | "min" | "max" | "first" | "last") => Col::empty(source.dtype()),
            _ => Col::Float(Vec::new()),
        }
    } else {
        Col::from_values(values)
    };
    let keep_float = source.dtype() == DType::Float
        && matches!(
            how.as_str(),
            Some("sum" | "min" | "max" | "first" | "last" | "prod")
        );
    if (float || keep_float) && col.dtype() == DType::Int {
        Col::Float(col.to_float().unwrap_or_default())
    } else {
        col
    }
}

fn agg_name(how: &Value) -> Value {
    match how {
        Value::Str(_) => how.clone(),
        other => match other.get_attr_name() {
            Some(n) => str_value(n),
            None => str_value("<lambda>"),
        },
    }
}

trait FuncName {
    fn get_attr_name(&self) -> Option<String>;
}

impl FuncName for Value {
    fn get_attr_name(&self) -> Option<String> {
        match self {
            Value::Function(f) => Some(f.def.name.to_string()),
            _ => None,
        }
    }
}

impl GroupBy {
    fn value_columns(&self) -> Vec<Value> {
        match &self.selection {
            Some(s) => s.clone(),
            None => self
                .frame
                .cols
                .iter()
                .map(|(l, _)| l.clone())
                .filter(|l| !self.keys.iter().any(|k| crate::ops::eq(k, l)))
                .collect(),
        }
    }

    fn groups(&self) -> Result<Vec<Group>, NativeError> {
        groups_of(&self.frame, &self.keys, self.sort, self.dropna)
    }

    /// Wraps per-column results: a series for a SeriesGroupBy, else a
    /// table (keys as index, or as columns with `as_index=False`).
    fn finish(&self, groups: &[Group], cols: Vec<(Value, Col)>) -> Value {
        if self.as_index {
            let index = key_index(groups, &self.keys);
            if self.single && cols.len() == 1 {
                let (l, c) = cols.into_iter().next().unwrap_or_else(|| unreachable!());
                return series_value(c, index, l);
            }
            return new_frame(cols, index);
        }
        let mut all = key_columns(groups, &self.keys);
        all.extend(cols);
        new_frame(all, Index::range(groups.len()))
    }

    /// One aggregation over every value column.
    fn aggregate(
        &self,
        ctx: &mut CallCtx<'_>,
        how: &Value,
        ddof: i64,
    ) -> Result<Value, NativeError> {
        let groups = self.groups()?;
        if how.as_str() == Some("size") {
            let col = Col::Int(groups.iter().map(|g| g.rows.len() as i64).collect());
            if self.as_index {
                let name = if self.single {
                    self.value_columns().first().cloned().unwrap_or(Value::None)
                } else {
                    Value::None
                };
                return Ok(series_value(col, key_index(&groups, &self.keys), name));
            }
            let mut all = key_columns(&groups, &self.keys);
            all.push((str_value("size"), col));
            return Ok(new_frame(all, Index::range(groups.len())));
        }
        let mut cols = Vec::new();
        for l in self.value_columns() {
            let c = self.frame.column(&l)?.clone();
            let s = SeriesData {
                col: c.clone(),
                index: self.frame.index.clone(),
                name: l.clone(),
            };
            let mut out = Vec::with_capacity(groups.len());
            for g in &groups {
                out.push(agg_one(ctx, how, &c, &g.rows, &s, ddof)?);
            }
            cols.push((l, agg_col(how, &c, out)));
        }
        Ok(self.finish(&groups, cols))
    }

    /// `agg(...)`: a name, a function, a list (SeriesGroupBy), a dict
    /// `{column: how}` or named aggregations `out=("column", "how")`.
    fn agg(&self, ctx: &mut CallCtx<'_>, args: Args) -> Result<Value, NativeError> {
        let groups = self.groups()?;
        let one = |ctx: &mut CallCtx<'_>, l: &Value, how: &Value| -> Result<Col, NativeError> {
            let c = self.frame.column(l)?.clone();
            let s = SeriesData {
                col: c.clone(),
                index: self.frame.index.clone(),
                name: l.clone(),
            };
            if how.as_str() == Some("size") {
                return Ok(Col::Int(
                    groups.iter().map(|g| g.rows.len() as i64).collect(),
                ));
            }
            let mut out = Vec::with_capacity(groups.len());
            for g in &groups {
                out.push(agg_one(ctx, how, &c, &g.rows, &s, 1)?);
            }
            Ok(agg_col(how, &c, out))
        };
        if args.positional.is_empty() && !args.keywords.is_empty() {
            // Named aggregation.
            let mut cols = Vec::new();
            for (out_name, spec) in &args.keywords {
                let (l, how) = match spec {
                    Value::Tuple(t) if t.len() == 2 => (t[0].clone(), t[1].clone()),
                    other if self.single => (self.value_columns()[0].clone(), other.clone()),
                    _ => {
                        return Err(NativeError::type_error(
                            "named aggregation needs a (column, function) tuple",
                        ));
                    }
                };
                cols.push((Value::Str(out_name.clone()), one(ctx, &l, &how)?));
            }
            let gb = GroupBy {
                single: false,
                selection: self.selection.clone(),
                frame: self.frame.clone(),
                keys: self.keys.clone(),
                ..*self
            };
            return Ok(gb.finish(&groups, cols));
        }
        let a = bind(args, "agg", &["func"], 1)?;
        match &a[0] {
            Value::Dict(d) => {
                let items: Vec<(Value, Value)> = d.borrow().map.values().cloned().collect();
                let mut cols = Vec::new();
                for (l, how) in items {
                    if matches!(how, Value::List(_) | Value::Tuple(_)) {
                        return Err(NativeError::type_error(
                            "a list of functions per column needs MultiIndex columns, which are not in the pandas subset - use named aggregation",
                        ));
                    }
                    cols.push((l.clone(), one(ctx, &l, &how)?));
                }
                let gb = GroupBy {
                    single: false,
                    selection: self.selection.clone(),
                    frame: self.frame.clone(),
                    keys: self.keys.clone(),
                    ..*self
                };
                Ok(gb.finish(&groups, cols))
            }
            Value::List(_) | Value::Tuple(_) => {
                if !self.single {
                    return Err(NativeError::type_error(
                        "a list of functions on a table needs MultiIndex columns, which are not in the pandas subset - select one column first",
                    ));
                }
                let l = self.value_columns()[0].clone();
                let funcs = ctx.collect(&a[0])?;
                let mut cols = Vec::new();
                for how in &funcs {
                    cols.push((agg_name(how), one(ctx, &l, how)?));
                }
                let gb = GroupBy {
                    single: false,
                    selection: self.selection.clone(),
                    frame: self.frame.clone(),
                    keys: self.keys.clone(),
                    ..*self
                };
                Ok(gb.finish(&groups, cols))
            }
            how => self.aggregate(ctx, how, 1),
        }
    }

    fn select(&self, key: &Value) -> Result<GroupBy, NativeError> {
        let (sel, single) = match key {
            Value::List(_) | Value::Tuple(_) => {
                let l: Vec<Value> = match key {
                    Value::List(l) => l.borrow().clone(),
                    Value::Tuple(t) => t.to_vec(),
                    _ => Vec::new(),
                };
                (l, false)
            }
            other => (vec![other.clone()], true),
        };
        for l in &sel {
            self.frame.column(l)?;
        }
        Ok(GroupBy {
            frame: self.frame.clone(),
            keys: self.keys.clone(),
            selection: Some(sel),
            single,
            ..*self
        })
    }

    fn iter_key(&self, g: &Group) -> Value {
        if self.by_list {
            Value::tuple(g.key.clone())
        } else {
            g.key[0].clone()
        }
    }

    /// `transform(how)`: the group's aggregate on every row of the group.
    fn transform(&self, ctx: &mut CallCtx<'_>, how: &Value) -> Result<Value, NativeError> {
        let groups = self.groups()?;
        let n = self.frame.nrows();
        let mut cols = Vec::new();
        for l in self.value_columns() {
            let c = self.frame.column(&l)?.clone();
            let s = SeriesData {
                col: c.clone(),
                index: self.frame.index.clone(),
                name: l.clone(),
            };
            let mut per_row: Vec<Value> = vec![nan(); n];
            let mut results = Vec::new();
            for g in &groups {
                let v = agg_one(ctx, how, &c, &g.rows, &s, 1)?;
                // One value for the whole group, or one for each of its rows.
                let own = series_of(&v).map(|s| s.col);
                if own.as_ref().is_some_and(|c| c.len() != g.rows.len()) {
                    return Err(NativeError::value_error(
                        "transform: the function must return one value or one per row of the group",
                    ));
                }
                for (k, r) in g.rows.iter().enumerate() {
                    per_row[*r] = own.as_ref().map_or_else(|| v.clone(), |c| c.get(k));
                }
                results.push(v);
            }
            let col = agg_col(how, &c, per_row);
            cols.push((l, col));
        }
        if self.single && cols.len() == 1 {
            let (l, c) = cols.into_iter().next().unwrap_or_else(|| unreachable!());
            return Ok(series_value(c, self.frame.index.clone(), l));
        }
        Ok(new_frame(cols, self.frame.index.clone()))
    }
}

impl NativeObject for GroupBy {
    fn type_name(&self) -> &str {
        if self.single {
            "SeriesGroupBy"
        } else {
            "DataFrameGroupBy"
        }
    }

    fn repr(&self) -> String {
        format!("<pandas.core.groupby.generic.{} object>", self.type_name())
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(self.select(key).map(|g| Value::Object(Rc::new(g))))
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        if self.selection.is_none()
            && !self.single
            && self.frame.position(&str_value(name)).is_some()
        {
            return self
                .select(&str_value(name))
                .ok()
                .map(|g| Value::Object(Rc::new(g)));
        }
        None
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(self.groups().map(|groups| {
            groups
                .iter()
                .map(|g| {
                    let sub = if self.single {
                        let l = &self.value_columns()[0];
                        let s = SeriesData {
                            col: self
                                .frame
                                .column(l)
                                .cloned()
                                .unwrap_or(Col::Obj(Vec::new())),
                            index: self.frame.index.clone(),
                            name: l.clone(),
                        }
                        .take(&g.rows);
                        series_value(s.col, s.index, s.name)
                    } else {
                        frame_value(self.frame.take(&g.rows))
                    };
                    Value::tuple(vec![self.iter_key(g), sub])
                })
                .collect()
        }))
    }

    fn len(&self) -> Option<usize> {
        self.groups().ok().map(|g| g.len())
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some((|| match name {
            "sum" | "mean" | "median" | "min" | "max" | "count" | "size" | "nunique" | "first"
            | "last" | "prod" => {
                if kwarg(&args, "numeric_only").is_some_and(|v| v.truthy()) {
                    let keep: Vec<Value> = self
                        .value_columns()
                        .into_iter()
                        .filter(|l| self.frame.column(l).is_ok_and(|c| c.dtype() != DType::Obj))
                        .collect();
                    let gb = GroupBy {
                        selection: Some(keep),
                        frame: self.frame.clone(),
                        keys: self.keys.clone(),
                        ..*self
                    };
                    return gb.aggregate(ctx, &str_value(name), 1);
                }
                self.aggregate(ctx, &str_value(name), 1)
            }
            "std" | "var" => {
                let a = bind(args, name, &["ddof"], 0)?;
                let ddof = if matches!(a[0], Value::None) {
                    1
                } else {
                    integer(&a[0], "")?
                };
                self.aggregate(ctx, &str_value(name), ddof)
            }
            "agg" | "aggregate" => self.agg(ctx, args),
            "transform" => {
                let a = bind(args, name, &["func"], 1)?;
                self.transform(ctx, &a[0])
            }
            "get_group" => {
                let a = bind(args, name, &["name"], 1)?;
                let want: Vec<Value> = match &a[0] {
                    Value::Tuple(t) if self.keys.len() > 1 || self.by_list => t.to_vec(),
                    v => vec![v.clone()],
                };
                let groups = self.groups()?;
                let g = groups
                    .iter()
                    .find(|g| {
                        g.key.len() == want.len()
                            && g.key.iter().zip(&want).all(|(x, y)| crate::ops::eq(x, y))
                    })
                    .ok_or_else(|| NativeError::missing_key(a[0].clone()))?;
                Ok(frame_value(self.frame.take(&g.rows)))
            }
            "quantile" => {
                let a = bind(args, name, &["q"], 0)?;
                let q = a[0].as_f64().unwrap_or(0.5);
                let groups = self.groups()?;
                let mut cols = Vec::new();
                for l in self.value_columns() {
                    let c = self.frame.column(&l)?.clone();
                    numeric_only(&c, "quantile")?;
                    cols.push((
                        l,
                        Col::Float(
                            groups
                                .iter()
                                .map(|g| quantile(&mut present_floats(&c, &g.rows), q))
                                .collect(),
                        ),
                    ));
                }
                Ok(self.finish(&groups, cols))
            }
            "apply" | "filter" | "rolling" | "cumsum" | "shift" | "rank" => Err(NativeError::new(
                ExcKind::AttributeError,
                format!(
                    "groupby(...).{name}() is not in the pandas subset of internal scripts - use agg/transform or iterate the groups"
                ),
            )),
            _ => Err(no_method(self.type_name(), name)),
        })())
    }

    fn has_method(&self, name: &str) -> bool {
        let of = if self.single {
            crate::ScriptType::SeriesGroupBy
        } else {
            crate::ScriptType::DataFrameGroupBy
        };
        crate::members::has_member(of, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ pivot_table

/// `pivot_table(data, values, index, columns, aggfunc, fill_value)`.
pub(crate) fn pivot_table(
    ctx: &mut CallCtx<'_>,
    data: &FrameData,
    a: &[Value],
) -> Result<Value, NativeError> {
    let list = |ctx: &mut CallCtx<'_>, v: &Value| -> Result<Vec<Value>, NativeError> {
        match v {
            Value::None => Ok(Vec::new()),
            Value::List(_) | Value::Tuple(_) => ctx.collect(v),
            other => Ok(vec![other.clone()]),
        }
    };
    let index = list(ctx, &a[1])?;
    let columns = list(ctx, &a[2])?;
    if index.is_empty() {
        return Err(NativeError::value_error(
            "pivot_table needs index= in internal scripts",
        ));
    }
    if columns.len() > 1 {
        return Err(NativeError::type_error(
            "several columns= keys need MultiIndex columns, which are not in the pandas subset",
        ));
    }
    let mut values = list(ctx, &a[0])?;
    if values.is_empty() {
        values = data
            .cols
            .iter()
            .map(|(l, _)| l.clone())
            .filter(|l| !index.iter().chain(&columns).any(|k| crate::ops::eq(k, l)))
            .collect();
    }
    let how = if matches!(a[3], Value::None) {
        str_value("mean")
    } else {
        a[3].clone()
    };
    if matches!(how, Value::List(_) | Value::Tuple(_) | Value::Dict(_)) {
        return Err(NativeError::type_error(
            "pivot_table: one aggfunc only in internal scripts",
        ));
    }
    let fill = a[4].clone();
    let mut all_keys = index.clone();
    all_keys.extend(columns.iter().cloned());
    let groups = groups_of(data, &all_keys, true, true)?;
    // Each aggregate per (row key, column key), then spread.
    let row_groups = groups_of(data, &index, true, true)?;
    let row_index = key_index(&row_groups, &index);
    let row_pos = |key: &[Value]| -> Option<usize> {
        row_groups
            .iter()
            .position(|g| g.key.iter().zip(key).all(|(x, y)| crate::ops::eq(x, y)))
    };
    let mut out_cols: Vec<(Value, Col)> = Vec::new();
    let mut columns_name = None;
    for v in &values {
        let c = data.column(v)?.clone();
        let s = SeriesData {
            col: c.clone(),
            index: data.index.clone(),
            name: v.clone(),
        };
        let mut aggs = Vec::with_capacity(groups.len());
        for g in &groups {
            aggs.push(agg_one(ctx, &how, &c, &g.rows, &s, 1)?);
        }
        let mut agged = agg_col(&how, &c, aggs);
        // pandas casts an aggregate of an int column back to int when
        // every value is whole.
        if c.dtype() == DType::Int
            && let Col::Float(f) = &agged
            && !f.is_empty()
            && f.iter().all(|x| x.is_finite() && x.fract() == 0.0)
        {
            agged = Col::Int(f.iter().map(|x| *x as i64).collect());
        }
        if columns.is_empty() {
            let pos: Vec<Option<usize>> = (0..row_groups.len())
                .map(|r| {
                    groups.iter().position(|g| {
                        g.key
                            .iter()
                            .zip(&row_groups[r].key)
                            .all(|(x, y)| crate::ops::eq(x, y))
                    })
                })
                .collect();
            out_cols.push((v.clone(), agged.take_opt(&pos)));
            continue;
        }
        if values.len() > 1 {
            return Err(NativeError::type_error(
                "several values= with columns= need MultiIndex columns, which are not in the pandas subset",
            ));
        }
        columns_name = Some(crate::format::to_str(&columns[0]));
        let col_groups = groups_of(data, &columns, true, true)?;
        for cg in &col_groups {
            let ck = &cg.key[0];
            let mut pos: Vec<Option<usize>> = vec![None; row_groups.len()];
            for (gi, g) in groups.iter().enumerate() {
                if crate::ops::eq(&g.key[index.len()], ck)
                    && let Some(r) = row_pos(&g.key[..index.len()])
                {
                    pos[r] = Some(gi);
                }
            }
            let col = if matches!(fill, Value::None) {
                agged.take_opt(&pos)
            } else {
                // `unstack(fill_value=...)`: filled while spreading, so an
                // int table stays int.
                let vals: Vec<Value> = pos
                    .iter()
                    .map(|p| p.map_or_else(|| fill.clone(), |p| agged.get(p)))
                    .collect();
                let c = Col::from_values(vals);
                if agged.dtype() == DType::Float && c.dtype() == DType::Int {
                    Col::Float(c.to_float().unwrap_or_default())
                } else {
                    c
                }
            };
            out_cols.push((ck.clone(), col));
        }
        // One block: a missing cell makes the whole table float.
        if out_cols.iter().any(|(_, c)| c.dtype() == DType::Float) {
            for (_, c) in out_cols.iter_mut() {
                if let Col::Int(v) = c {
                    *c = Col::Float(v.iter().map(|x| *x as f64).collect());
                }
            }
        }
    }
    // pandas drops columns that are missing everywhere.
    out_cols.retain(|(_, c)| c.len() == 0 || (0..c.len()).any(|i| !c.is_na(i)));
    Ok(frame_value(FrameData {
        cols: out_cols,
        index: row_index,
        columns_name,
    }))
}

//! # pandas
//!
//! The pandas subset for export scripts: `DataFrame` and `Series`
//! on columns of `int64` / `float64` / `bool` / `object` (+ missing
//! values), `read_csv` / `to_csv`, selection (`df["a"]`, masks, `.loc`,
//! `.iloc`), `groupby` with the common aggregations, `merge`, `concat`,
//! `pivot_table`, `describe` and the column methods export scripts use.
//! Numbers come out like pandas 2.2 to the last digit (numpy's pairwise
//! sums, pandas' Kahan / Welford sums per group) and `print(df)` prints
//! pandas' text. What is not modelled - MultiIndex columns, time types,
//! `apply` on frames - is refused with an error, never approximated.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod col;
mod csv_reader;
mod fmt;
mod frame;
mod groupby;
mod index;
mod io;
mod series;
mod strings;
mod table;

use crate::host::{
    Args, CallCtx, ModuleDef, Modules, NativeError, NativeObject, ParamKind, ParamSpec, Signature,
};
use crate::stdlib::{bind, doc, flag, str_value};
use crate::value::{ExcKind, Value};
use col::is_missing;
use frame::{FrameData, FrameObj};
use index::Index;
use series::{SeriesData, SeriesObj, series_value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) use col::Col;

pub(crate) use frame::new_frame;
pub use table::{Table, TableBuilder};

/// Registers `pandas` (and `pandas.api.types`).
pub fn register_pandas(modules: &mut Modules) {
    modules.register(module());
    modules.register(ModuleDef::new("pandas.api"));
    modules.register(api_types());
}

// ------------------------------------------------------------ helpers

/// The series a value is (a copy of its data).
pub(crate) fn series_of(v: &Value) -> Option<SeriesData> {
    match v {
        Value::Object(o) => o
            .as_any()
            .downcast_ref::<SeriesObj>()
            .map(|s| s.0.borrow().clone()),
        _ => None,
    }
}

/// The frame a value is (its shared data).
pub(crate) fn frame_of(v: &Value) -> Option<Rc<RefCell<FrameData>>> {
    match v {
        Value::Object(o) => o.as_any().downcast_ref::<FrameObj>().map(|f| f.0.clone()),
        _ => None,
    }
}

/// A keyword argument by name.
pub(crate) fn kwarg(args: &Args, name: &str) -> Option<Value> {
    args.keywords
        .iter()
        .find(|(k, _)| &**k == name)
        .map(|(_, v)| v.clone())
}

pub(crate) fn no_method(type_name: &str, name: &str) -> NativeError {
    NativeError::new(
        ExcKind::AttributeError,
        format!(
            "'{type_name}' object has no attribute '{name}' (not in the pandas subset of internal scripts)"
        ),
    )
}

/// numpy's pairwise sum of floats (`np.add.reduce`), so sums and means
/// match pandas to the last bit.
pub(crate) fn np_sum(a: &[f64]) -> f64 {
    fn pw(a: &[f64]) -> f64 {
        let n = a.len();
        if n < 8 {
            let mut res = 0.0;
            for x in a {
                res += x;
            }
            res
        } else if n <= 128 {
            let mut r = [0.0f64; 8];
            r.copy_from_slice(&a[..8]);
            let mut i = 8;
            while i < n - (n % 8) {
                for j in 0..8 {
                    r[j] += a[i + j];
                }
                i += 8;
            }
            let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
            while i < n {
                res += a[i];
                i += 1;
            }
            res
        } else {
            let mut n2 = n / 2;
            n2 -= n2 % 8;
            pw(&a[..n2]) + pw(&a[n2..])
        }
    }
    0.0 + pw(a)
}

/// A value that refuses every use with a message (`s.str` on numbers).
pub(crate) struct Refusal(pub(crate) String);

impl NativeObject for Refusal {
    fn type_name(&self) -> &str {
        "refused"
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        _name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(NativeError::new(
            ExcKind::AttributeError,
            self.0.clone(),
        )))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// What `unique()`, `.values` and `to_numpy()` give: a numpy array (one
/// dimension), printed like numpy.
pub(crate) struct NdArray(pub(crate) Col);

pub(crate) fn ndarray_value(col: Col) -> Value {
    crate::memory::cells(col.len());
    Value::Object(Rc::new(NdArray(col)))
}

impl NativeObject for NdArray {
    fn type_name(&self) -> &str {
        "ndarray"
    }

    fn repr(&self) -> String {
        fmt::ndarray_text(&self.0, true)
    }

    fn str(&self) -> String {
        fmt::ndarray_text(&self.0, false)
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "size" => Some(Value::Int(self.0.len() as i64)),
            "shape" => Some(Value::tuple(vec![Value::Int(self.0.len() as i64)])),
            "dtype" => Some(str_value(self.0.dtype().name())),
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
            _ => Err(NativeError::index_error(format!(
                "index {} is out of bounds for axis 0 with size {n}",
                crate::format::repr(key)
            ))),
        })
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(self.0.values()))
    }

    fn len(&self) -> Option<usize> {
        Some(self.0.len())
    }

    fn contains(&self, x: &Value) -> Option<Result<bool, NativeError>> {
        Some(Ok(self.0.values().iter().any(|v| crate::ops::eq(v, x))))
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        match name {
            "tolist" => Some(Ok(Value::list(self.0.values()))),
            _ => Some(Err(no_method("numpy.ndarray", name))),
        }
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::Array, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ the module

fn varargs(name: &str) -> ParamSpec {
    ParamSpec {
        kind: ParamKind::VarArgs,
        ..ParamSpec::required(name)
    }
}

fn varkw(name: &str) -> ParamSpec {
    ParamSpec {
        kind: ParamKind::VarKw,
        ..ParamSpec::required(name)
    }
}

/// A Series from a list, a dict or a scalar.
fn make_series(
    ctx: &mut CallCtx<'_>,
    data: &Value,
    index: &Value,
    name: Value,
) -> Result<Value, NativeError> {
    let (values, labels): (Vec<Value>, Option<Vec<Value>>) = match data {
        Value::Dict(d) => {
            let d = d.borrow();
            (d.values(), Some(d.keys()))
        }
        Value::None => (Vec::new(), None),
        v if series_of(v).is_some() => {
            let s = series_of(v).unwrap_or_else(|| unreachable!());
            let n = if matches!(name, Value::None) {
                s.name.clone()
            } else {
                name
            };
            return Ok(series_value(s.col, s.index, n));
        }
        v @ (Value::List(_)
        | Value::Tuple(_)
        | Value::Range(_)
        | Value::Object(_)
        | Value::Iterator(_)) => (ctx.collect(v)?, None),
        scalar => {
            let n = if matches!(index, Value::None) {
                1
            } else {
                ctx.collect(index)?.len()
            };
            (vec![scalar.clone(); n], None)
        }
    };
    let idx = match (index, labels) {
        (Value::None, Some(l)) => Index::values(l, None),
        (Value::None, None) => Index::range(values.len()),
        (i, _) => {
            let l = ctx.collect(i)?;
            if l.len() != values.len() {
                return Err(NativeError::value_error(format!(
                    "Length of values ({}) does not match length of index ({})",
                    values.len(),
                    l.len()
                )));
            }
            Index::values(l, None)
        }
    };
    let col = if values.is_empty() {
        Col::Obj(Vec::new())
    } else {
        Col::from_values(values)
    };
    let col = if col.len() == 0 {
        Col::Float(Vec::new())
    } else {
        col
    };
    Ok(series_value(col, idx, name))
}

fn module() -> ModuleDef {
    let mut m = ModuleDef::new("pandas");
    m.doc = "Tables (the pandas subset of internal scripts).".into();
    m.constant("NA", Value::Float(f64::NAN));
    m.function(
        "DataFrame",
        Signature::new(vec![
            ParamSpec::optional("data", "None"),
            ParamSpec::optional("index", "None"),
            ParamSpec::optional("columns", "None"),
        ]),
        doc(
            "A table from a dict of columns, a list of rows (dicts or lists) or another table.",
            "pandas",
        ),
        |ctx, args| {
            let a = bind(args, "DataFrame", &["data", "index", "columns"], 0)?;
            frame::make_frame(ctx, &a[0], &a[1], &a[2])
        },
    );
    m.function(
        "Series",
        Signature::new(vec![
            ParamSpec::optional("data", "None"),
            ParamSpec::optional("index", "None"),
            ParamSpec::keyword("dtype", "None"),
            ParamSpec::keyword("name", "None"),
        ]),
        doc("A column of values with row labels.", "pandas"),
        |ctx, args| {
            let a = bind(args, "Series", &["data", "index", "dtype", "name"], 0)?;
            let s = make_series(ctx, &a[0], &a[1], a[3].clone())?;
            if matches!(a[2], Value::None) {
                return Ok(s);
            }
            let Some(mut d) = series_of(&s) else {
                return Ok(s);
            };
            let to_str = a[2].as_str() == Some("str");
            d.col = series::astype(&d.col, series::dtype_arg(&a[2])?, to_str)?;
            Ok(series_value(d.col, d.index, d.name))
        },
    );
    m.function(
        "read_csv",
        Signature::new(vec![
            ParamSpec::required("filepath_or_buffer"),
            ParamSpec::keyword("sep", "','"),
            ParamSpec::keyword("usecols", "None"),
            ParamSpec::keyword("index_col", "None"),
            ParamSpec::keyword("nrows", "None"),
            ParamSpec::keyword("skiprows", "None"),
        ]),
        doc(
            "The table in a CSV file (column types like pandas guesses them).",
            "pandas",
        ),
        io::read_csv,
    );
    m.function(
        "concat",
        Signature::new(vec![
            ParamSpec::required("objs"),
            ParamSpec::keyword("axis", "0"),
            ParamSpec::keyword("ignore_index", "False"),
        ]),
        doc(
            "The tables (or columns) one below the other (axis=1: side by side).",
            "pandas",
        ),
        |ctx, args| {
            let a = bind(args, "concat", &["objs", "axis", "ignore_index"], 1)?;
            let objs = ctx.collect(&a[0])?;
            let axis = match &a[1] {
                Value::Str(s) if &**s == "columns" => 1,
                Value::None => 0,
                v => crate::stdlib::integer(v, "")?,
            };
            frame::concat(&objs, axis, flag(&a[2], false))
        },
    );
    m.function(
        "merge",
        Signature::new(vec![
            ParamSpec::required("left"),
            ParamSpec::required("right"),
            ParamSpec::keyword("how", "'inner'"),
            ParamSpec::keyword("on", "None"),
            ParamSpec::keyword("left_on", "None"),
            ParamSpec::keyword("right_on", "None"),
            ParamSpec::keyword("suffixes", "('_x', '_y')"),
        ]),
        doc(
            "Rows of two tables joined on key columns (inner, left, right, outer).",
            "pandas",
        ),
        |ctx, args| {
            let a = bind(
                args,
                "merge",
                &[
                    "left", "right", "how", "on", "left_on", "right_on", "suffixes",
                ],
                2,
            )?;
            let left = frame_of(&a[0]).ok_or_else(|| {
                NativeError::type_error("Can only merge Series or DataFrame objects")
            })?;
            let left = left.borrow().clone();
            frame::merge(ctx, &left, &a[1..])
        },
    );
    m.function(
        "pivot_table",
        Signature::new(vec![
            ParamSpec::required("data"),
            ParamSpec::keyword("values", "None"),
            ParamSpec::keyword("index", "None"),
            ParamSpec::keyword("columns", "None"),
            ParamSpec::keyword("aggfunc", "'mean'"),
            ParamSpec::keyword("fill_value", "None"),
        ]),
        doc(
            "A table of a value aggregated per index key (rows) and column key (columns).",
            "pandas",
        ),
        |ctx, args| {
            let a = bind(
                args,
                "pivot_table",
                &[
                    "data",
                    "values",
                    "index",
                    "columns",
                    "aggfunc",
                    "fill_value",
                ],
                1,
            )?;
            let data = frame_of(&a[0])
                .ok_or_else(|| NativeError::type_error("pivot_table needs a DataFrame"))?;
            let data = data.borrow().clone();
            groupby::pivot_table(ctx, &data, &a[1..])
        },
    );
    for (name, want) in [
        ("isna", true),
        ("isnull", true),
        ("notna", false),
        ("notnull", false),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("obj")]),
            doc(
                if want {
                    "Whether a value is missing (per value for a column)."
                } else {
                    "Whether a value is not missing (per value for a column)."
                },
                "pandas",
            ),
            move |ctx, args| {
                let a = bind(args, name, &["obj"], 1)?;
                if series_of(&a[0]).is_some() || frame_of(&a[0]).is_some() {
                    let Value::Object(o) = &a[0] else {
                        unreachable!()
                    };
                    return o
                        .call_method(ctx, name, Args::default())
                        .unwrap_or_else(|| Err(no_method("object", name)));
                }
                Ok(Value::Bool(is_missing(&a[0]) == want))
            },
        );
    }
    m.function(
        "to_numeric",
        Signature::new(vec![
            ParamSpec::required("arg"),
            ParamSpec::keyword("errors", "'raise'"),
        ]),
        doc(
            "The values as numbers (errors='coerce': not a number → NaN).",
            "pandas",
        ),
        |_, args| {
            let a = bind(args, "to_numeric", &["arg", "errors"], 1)?;
            let coerce = a[1].as_str() == Some("coerce");
            let conv = |i: usize, v: &Value| -> Result<Value, NativeError> {
                Ok(match v {
                    Value::Str(s) => match s.trim().parse::<i64>() {
                        Ok(i) => Value::Int(i),
                        Err(_) => match crate::builtins::parse_float(s.trim()) {
                            Some(f) => Value::Float(f),
                            None if coerce => Value::Float(f64::NAN),
                            None => {
                                return Err(NativeError::value_error(format!(
                                    "Unable to parse string \"{s}\" at position {i}"
                                )));
                            }
                        },
                    },
                    Value::None => Value::Float(f64::NAN),
                    other => other.clone(),
                })
            };
            match series_of(&a[0]) {
                Some(s) => {
                    let vals = s
                        .col
                        .values()
                        .iter()
                        .enumerate()
                        .map(|(i, v)| conv(i, v))
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(series_value(Col::from_values(vals), s.index, s.name))
                }
                None => conv(0, &a[0]),
            }
        },
    );
    let _ = varargs;
    let _ = varkw;
    m
}

fn api_types() -> ModuleDef {
    let mut m = ModuleDef::new("pandas.api.types");
    m.doc = "What type a column holds.".into();
    for (name, pred) in [
        (
            "is_numeric_dtype",
            (|d: col::DType| d.numeric()) as fn(col::DType) -> bool,
        ),
        ("is_float_dtype", |d| d == col::DType::Float),
        ("is_integer_dtype", |d| d == col::DType::Int),
        ("is_bool_dtype", |d| d == col::DType::Bool),
        ("is_string_dtype", |d| d == col::DType::Obj),
        ("is_object_dtype", |d| d == col::DType::Obj),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("arr_or_dtype")]),
            doc(
                "Whether the column (or dtype name) is of this kind.",
                "pandas.api.types",
            ),
            move |_, args| {
                let a = bind(args, name, &["arr_or_dtype"], 1)?;
                let dtype = match series_of(&a[0]) {
                    Some(s) => s.col.dtype(),
                    None => match &a[0] {
                        Value::Str(s) => match &**s {
                            "int64" | "int32" | "int" => col::DType::Int,
                            "float64" | "float32" | "float" => col::DType::Float,
                            "bool" => col::DType::Bool,
                            _ => col::DType::Obj,
                        },
                        _ => return Ok(Value::Bool(false)),
                    },
                };
                Ok(Value::Bool(pred(dtype)))
            },
        );
    }
    m
}

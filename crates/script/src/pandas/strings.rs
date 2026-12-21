//! # strings
//!
//! `s.str`: `strip`/`lstrip`/`rstrip`, `lower`/`upper`, `len`,
//! `contains` (regex or plain, `case`, `na`), `startswith`/`endswith`,
//! `replace` (plain or regex), `split` (lists) and `slice`. A missing
//! value stays missing.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, is_missing, nan};
use super::no_method;
use super::series::{SeriesData, series_value};
use crate::host::{Args, CallCtx, NativeError, NativeObject};
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::Value;
use std::any::Any;

pub(crate) struct StrAccessor(pub(crate) SeriesData);

/// What `.str[...]` picks from.
enum Parts {
    Text(Vec<char>),
    Items(Vec<Value>),
}

impl StrAccessor {
    /// `f` on every text (a missing value stays one).
    fn map(
        &self,
        mut f: impl FnMut(&str) -> Result<Value, NativeError>,
    ) -> Result<Value, NativeError> {
        let mut out = Vec::with_capacity(self.0.len());
        let Col::Obj(texts) = &self.0.col else {
            // No texts at all.
            let col = Col::from_values(vec![nan(); self.0.len()]);
            return Ok(series_value(col, self.0.index.clone(), self.0.name.clone()));
        };
        for v in texts {
            out.push(match v {
                Value::Str(s) => f(s)?,
                // pandas keeps None as None; NaN and non-texts give NaN.
                Value::None => Value::None,
                _ => nan(),
            });
        }
        // (A bool result with a missing value is an object column.)
        let col = Col::from_values(out);
        Ok(series_value(col, self.0.index.clone(), self.0.name.clone()))
    }
}

fn strip_set(s: &str, chars: &Value, left: bool, right: bool) -> String {
    let set: Option<Vec<char>> = chars.as_str().map(|c| c.chars().collect());
    let test = |c: char| match &set {
        Some(set) => set.contains(&c),
        None => c.is_whitespace(),
    };
    let mut t = s;
    if left {
        t = t.trim_start_matches(test);
    }
    if right {
        t = t.trim_end_matches(test);
    }
    t.to_string()
}

impl NativeObject for StrAccessor {
    fn type_name(&self) -> &str {
        "StringMethods"
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(self.method(name, args))
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(integer(key, "").and_then(|i| self.get(i)))
    }

    fn get_slice(
        &self,
        lower: Option<i64>,
        upper: Option<i64>,
        step: Option<i64>,
    ) -> Option<Result<Value, NativeError>> {
        Some(self.slice(lower, upper, step))
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::StringMethods, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl StrAccessor {
    /// `f` on the characters of every text and the items of every list (of
    /// `split`); anything else has no parts: missing.
    fn map_parts(
        &self,
        mut f: impl FnMut(Parts) -> Result<Value, NativeError>,
    ) -> Result<Value, NativeError> {
        let values = match &self.0.col {
            Col::Obj(values) => values
                .iter()
                .map(|v| match v {
                    Value::Str(s) => f(Parts::Text(s.chars().collect())),
                    Value::List(items) => f(Parts::Items(items.borrow().to_vec())),
                    Value::None => Ok(Value::None),
                    _ => Ok(nan()),
                })
                .collect::<Result<Vec<Value>, NativeError>>()?,
            _ => vec![nan(); self.0.len()],
        };
        let col = Col::from_values(values);
        Ok(series_value(col, self.0.index.clone(), self.0.name.clone()))
    }

    /// `.str[i]`: the character or item `i`, missing where there is none.
    fn get(&self, i: i64) -> Result<Value, NativeError> {
        let place = |len: usize| {
            let at = if i < 0 { i + len as i64 } else { i };
            usize::try_from(at).ok().filter(|at| *at < len)
        };
        self.map_parts(|parts| {
            Ok(match parts {
                Parts::Text(chars) => place(chars.len()).map(|at| str_value(chars[at].to_string())),
                Parts::Items(items) => place(items.len()).map(|at| items[at].clone()),
            }
            .unwrap_or_else(nan))
        })
    }

    /// `.str[start:stop:step]` of every text or list.
    fn slice(
        &self,
        start: Option<i64>,
        stop: Option<i64>,
        step: Option<i64>,
    ) -> Result<Value, NativeError> {
        let places = |len: usize| {
            let (first, by, count) = crate::interp::slice_indices(len, start, stop, step)
                .map_err(|_| NativeError::value_error("slice step cannot be zero"))?;
            Ok::<_, NativeError>((0..count).map(move |k| (first + k as i64 * by) as usize))
        };
        self.map_parts(|parts| {
            Ok(match parts {
                Parts::Text(chars) => {
                    str_value(places(chars.len())?.map(|at| chars[at]).collect::<String>())
                }
                Parts::Items(items) => {
                    Value::list(places(items.len())?.map(|at| items[at].clone()).collect())
                }
            })
        })
    }

    fn method(&self, name: &str, args: Args) -> Result<Value, NativeError> {
        match name {
            "strip" | "lstrip" | "rstrip" => {
                let a = bind(args, name, &["to_strip"], 0)?;
                let (l, r) = (name != "rstrip", name != "lstrip");
                self.map(|s| Ok(str_value(strip_set(s, &a[0], l, r))))
            }
            "lower" => self.map(|s| Ok(str_value(s.to_lowercase()))),
            "upper" => self.map(|s| Ok(str_value(s.to_uppercase()))),
            "title" => self.map(|s| Ok(str_value(crate::methods::title(s)))),
            "len" => self.map(|s| Ok(Value::Int(s.chars().count() as i64))),
            "startswith" | "endswith" => {
                let a = bind(args, name, &["pat", "na"], 1)?;
                let pats: Vec<String> = match &a[0] {
                    Value::Str(p) => vec![p.to_string()],
                    Value::Tuple(t) => t.iter().map(crate::format::to_str).collect(),
                    other => {
                        return Err(NativeError::type_error(format!(
                            "expected a string or tuple, not {}",
                            other.type_name()
                        )));
                    }
                };
                let start = name == "startswith";
                let out = self.map(|s| {
                    Ok(Value::Bool(pats.iter().any(|p| {
                        if start {
                            s.starts_with(p.as_str())
                        } else {
                            s.ends_with(p.as_str())
                        }
                    })))
                })?;
                fill_na(out, &a[1])
            }
            "contains" => {
                let a = bind(args, name, &["pat", "case", "flags", "na", "regex"], 1)?;
                let pat = a[0]
                    .as_str()
                    .ok_or_else(|| {
                        NativeError::type_error("first argument must be string or compiled pattern")
                    })?
                    .to_string();
                let case = flag(&a[1], true);
                let regex = flag(&a[4], true);
                let out = if regex {
                    let p = if case { pat } else { format!("(?i){pat}") };
                    let re = crate::stdlib::compile_regex(&p)?;
                    self.map(|s| Ok(Value::Bool(re.is_match(s))))?
                } else if case {
                    self.map(|s| Ok(Value::Bool(s.contains(pat.as_str()))))?
                } else {
                    let low = pat.to_lowercase();
                    self.map(|s| Ok(Value::Bool(s.to_lowercase().contains(&low))))?
                };
                fill_na(out, &a[3])
            }
            "replace" => {
                let a = bind(
                    args,
                    name,
                    &["pat", "repl", "n", "case", "flags", "regex"],
                    2,
                )?;
                let pat = a[0].as_str().unwrap_or("").to_string();
                let repl = a[1]
                    .as_str()
                    .ok_or_else(|| NativeError::type_error("repl must be a string or callable"))?
                    .to_string();
                let n = if matches!(a[2], Value::None) {
                    -1
                } else {
                    integer(&a[2], "")?
                };
                if flag(&a[5], false) {
                    let re = crate::stdlib::compile_regex(&pat)?;
                    let rust_repl = crate::stdlib::python_repl_to_rust(&repl);
                    return self.map(|s| {
                        Ok(str_value(if n < 0 {
                            re.replace_all(s, rust_repl.as_str()).into_owned()
                        } else {
                            re.replacen(s, n as usize, rust_repl.as_str()).into_owned()
                        }))
                    });
                }
                self.map(|s| {
                    Ok(str_value(if n < 0 {
                        s.replace(pat.as_str(), &repl)
                    } else {
                        s.replacen(pat.as_str(), &repl, n as usize)
                    }))
                })
            }
            "split" => {
                let a = bind(args, name, &["pat", "n", "expand"], 0)?;
                if flag(&a[2], false) {
                    return Err(NativeError::value_error(
                        "str.split(expand=True) is not in the pandas subset - pick the parts: .str.split(\"_\").str[0]",
                    ));
                }
                let n = if matches!(a[1], Value::None) {
                    -1
                } else {
                    integer(&a[1], "")?
                };
                let pat = a[0].as_str().map(str::to_string);
                self.map(|s| {
                    let parts: Vec<Value> = match &pat {
                        Some(p) if n >= 0 => s
                            .splitn(n as usize + 1, p.as_str())
                            .map(str_value)
                            .collect(),
                        Some(p) => s.split(p.as_str()).map(str_value).collect(),
                        None => s.split_whitespace().map(str_value).collect(),
                    };
                    Ok(Value::list(parts))
                })
            }
            "slice" => {
                let a = bind(args, name, &["start", "stop", "step"], 0)?;
                self.slice(a[0].as_int(), a[1].as_int(), a[2].as_int())
            }
            "get" => {
                let a = bind(args, name, &["i"], 1)?;
                self.get(integer(&a[0], "")?)
            }
            _ => Err(no_method("StringMethods", name)),
        }
    }
}

/// `na=`: what a missing value gives in a bool result.
fn fill_na(v: Value, na: &Value) -> Result<Value, NativeError> {
    if matches!(na, Value::None) {
        return Ok(v);
    }
    let Some(s) = super::series_of(&v) else {
        return Ok(v);
    };
    let vals: Vec<Value> = s
        .col
        .values()
        .into_iter()
        .map(|x| if is_missing(&x) { na.clone() } else { x })
        .collect();
    Ok(series_value(Col::from_values(vals), s.index, s.name))
}

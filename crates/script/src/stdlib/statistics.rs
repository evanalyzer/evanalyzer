//! # statistics
//!
//! `statistics` like CPython 3.13: `mean`, `fmean`, `median` (+ `_low`,
//! `_high`), `mode`, `multimode`, `variance`/`stdev` (sample) and
//! `pvariance`/`pstdev` (population), `quantiles` (exclusive or
//! inclusive). Integer data gives an `int` mean or median where CPython
//! does; sums are exact (`fsum`), so results match CPython to the last
//! bit for ordinary data. Empty data is a `StatisticsError` - here a
//! `ValueError` with the same message.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::math::fsum;
use super::{bind, doc, integer, real};
use crate::host::{CallCtx, ModuleDef, NativeError, ParamSpec, Signature};
use crate::value::Value;

/// Quantiles `quantiles()` cuts data into at most.
const MAX_QUANTILES: i64 = 1_000_000;

fn stats_error(message: &str) -> NativeError {
    NativeError::value_error(message)
}

/// The data as numbers; `all_int`: every one an `int` (or `bool`).
fn numbers(ctx: &mut CallCtx<'_>, v: &Value) -> Result<(Vec<f64>, bool), NativeError> {
    let items = ctx.collect(v)?;
    let mut all_int = true;
    let mut xs = Vec::with_capacity(items.len());
    for it in &items {
        if !matches!(it, Value::Int(_) | Value::Bool(_)) {
            all_int = false;
        }
        xs.push(real(it).map_err(|_| {
            NativeError::type_error(format!(
                "can't convert type '{}' to numerator/denominator",
                it.type_name()
            ))
        })?);
    }
    Ok((xs, all_int))
}

/// An exact-looking quotient: an `int` when `all_int` and it divides.
fn quotient(sum: f64, n: usize, all_int: bool) -> Value {
    let q = sum / n as f64;
    if all_int && sum.fract() == 0.0 && (sum as i64) % (n as i64) == 0 && sum.abs() < 9.0e15 {
        Value::Int(sum as i64 / n as i64)
    } else {
        Value::Float(q)
    }
}

/// Sum of squared deviations from the mean (exact sums).
fn ss(xs: &[f64]) -> f64 {
    let n = xs.len() as f64;
    let mean = fsum(xs.iter().copied()) / n;
    let dev = fsum(xs.iter().map(|x| (x - mean) * (x - mean)));
    // CPython's correction for the rounding of the mean.
    let c = fsum(xs.iter().map(|x| x - mean));
    dev - c * c / n
}

fn sorted(mut xs: Vec<f64>) -> Vec<f64> {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs
}

/// The item of `items` at sorted position `i` (keeps ints as ints).
fn sorted_items(ctx: &mut CallCtx<'_>, v: &Value) -> Result<Vec<Value>, NativeError> {
    let mut items = ctx.collect(v)?;
    let mut err = None;
    items.sort_by(|a, b| match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => match crate::ops::lt(a, b) {
            Ok(true) => std::cmp::Ordering::Less,
            Ok(false) => match crate::ops::lt(b, a) {
                Ok(true) => std::cmp::Ordering::Greater,
                Ok(false) => std::cmp::Ordering::Equal,
                Err(e) => {
                    err = Some(e);
                    std::cmp::Ordering::Equal
                }
            },
            Err(e) => {
                err = Some(e);
                std::cmp::Ordering::Equal
            }
        },
    });
    match err {
        Some(e) => Err(e),
        None => Ok(items),
    }
}

fn data_fn(
    m: &mut ModuleDef,
    name: &'static str,
    summary: &str,
    f: fn(&mut CallCtx<'_>, &Value) -> Result<Value, NativeError>,
) {
    m.function(
        name,
        Signature::new(vec![ParamSpec::required("data")]),
        doc(summary, "statistics"),
        move |ctx, args| {
            let a = bind(args, name, &["data"], 1)?;
            f(ctx, &a[0])
        },
    );
}

/// The exact variance of integer data as a reduced fraction, when it
/// fits.
fn int_variance(xs: &[f64], sample: bool) -> Option<(i128, i128)> {
    let n = xs.len() as i128;
    let (mut s, mut s2) = (0i128, 0i128);
    for x in xs {
        let v = *x as i128;
        s = s.checked_add(v)?;
        s2 = s2.checked_add(v.checked_mul(v)?)?;
    }
    let num = n.checked_mul(s2)?.checked_sub(s.checked_mul(s)?)?;
    let den = n * if sample { n - 1 } else { n };
    let g = gcd(num.abs(), den);
    let (num, den) = if g > 1 {
        (num / g, den / g)
    } else {
        (num, den)
    };
    (num.abs() < (1 << 53) && den < (1 << 53)).then_some((num, den))
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn variance(xs: &[f64], sample: bool) -> Result<f64, NativeError> {
    let n = xs.len();
    if sample && n < 2 {
        return Err(stats_error("variance requires at least two data points"));
    }
    if !sample && n < 1 {
        return Err(stats_error("pvariance requires at least one data point"));
    }
    let d = if sample { n - 1 } else { n };
    Ok(ss(xs).max(0.0) / d as f64)
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("statistics");
    m.doc = "Averages and spread of numbers.".into();
    data_fn(&mut m, "mean", "The arithmetic mean.", |ctx, v| {
        let (xs, all_int) = numbers(ctx, v)?;
        if xs.is_empty() {
            return Err(stats_error("mean requires at least one data point"));
        }
        Ok(quotient(fsum(xs.iter().copied()), xs.len(), all_int))
    });
    data_fn(
        &mut m,
        "fmean",
        "The arithmetic mean, as a float.",
        |ctx, v| {
            let (xs, _) = numbers(ctx, v)?;
            if xs.is_empty() {
                return Err(stats_error("fmean requires at least one data point"));
            }
            Ok(Value::Float(fsum(xs.iter().copied()) / xs.len() as f64))
        },
    );
    data_fn(
        &mut m,
        "median",
        "The middle value (the mean of the two middle ones).",
        |ctx, v| {
            let items = sorted_items(ctx, v)?;
            let n = items.len();
            if n == 0 {
                return Err(stats_error("no median for empty data"));
            }
            if n % 2 == 1 {
                return Ok(items[n / 2].clone());
            }
            // CPython: (a + b) / 2 - always a float.
            Ok(Value::Float(
                (real(&items[n / 2 - 1])? + real(&items[n / 2])?) / 2.0,
            ))
        },
    );
    data_fn(
        &mut m,
        "median_low",
        "The lower of the two middle values.",
        |ctx, v| {
            let items = sorted_items(ctx, v)?;
            if items.is_empty() {
                return Err(stats_error("no median for empty data"));
            }
            let n = items.len();
            Ok(items[if n % 2 == 1 { n / 2 } else { n / 2 - 1 }].clone())
        },
    );
    data_fn(
        &mut m,
        "median_high",
        "The higher of the two middle values.",
        |ctx, v| {
            let items = sorted_items(ctx, v)?;
            if items.is_empty() {
                return Err(stats_error("no median for empty data"));
            }
            Ok(items[items.len() / 2].clone())
        },
    );
    data_fn(
        &mut m,
        "mode",
        "The most common value (the first one on a tie).",
        |ctx, v| {
            let items = ctx.collect(v)?;
            let modes = multimode(&items)?;
            modes
                .into_iter()
                .next()
                .ok_or_else(|| stats_error("no mode for empty data"))
        },
    );
    data_fn(
        &mut m,
        "multimode",
        "The most common values, in first-seen order.",
        |ctx, v| {
            let items = ctx.collect(v)?;
            Ok(Value::list(multimode(&items)?))
        },
    );
    for (name, sample, root, summary) in [
        ("variance", true, false, "The sample variance (n - 1)."),
        ("pvariance", false, false, "The population variance (n)."),
        (
            "stdev",
            true,
            true,
            "The sample standard deviation (n - 1).",
        ),
        (
            "pstdev",
            false,
            true,
            "The population standard deviation (n).",
        ),
    ] {
        m.function(
            name,
            Signature::new(vec![
                ParamSpec::required("data"),
                ParamSpec::optional(if sample { "xbar" } else { "mu" }, "None"),
            ]),
            doc(summary, "statistics"),
            move |ctx, args| {
                let a = bind(args, name, &["data", if sample { "xbar" } else { "mu" }], 1)?;
                let (xs, all_int) = numbers(ctx, &a[0])?;
                let var = variance(&xs, sample).map_err(|e| {
                    if root {
                        stats_error(
                            &e.message
                                .replace("pvariance", "pstdev")
                                .replace("variance", "stdev"),
                        )
                    } else {
                        e
                    }
                })?;
                // Integer data: exact like CPython's fractions -
                // (n·Σx² − (Σx)²) / (n·d), an int when it divides.
                if all_int && let Some((num, den)) = int_variance(&xs, sample) {
                    if root {
                        return Ok(Value::Float((num as f64 / den as f64).sqrt()));
                    }
                    if num % den == 0 {
                        return Ok(Value::Int((num / den) as i64));
                    }
                    return Ok(Value::Float(num as f64 / den as f64));
                }
                if root {
                    return Ok(Value::Float(var.sqrt()));
                }
                Ok(Value::Float(var))
            },
        );
    }
    m.function(
        "quantiles",
        Signature::new(vec![
            ParamSpec::required("data"),
            ParamSpec::keyword("n", "4"),
            ParamSpec::keyword("method", "'exclusive'"),
        ]),
        doc(
            "Cut points dividing the data into n equal parts.",
            "statistics",
        ),
        |ctx, args| {
            let a = bind(args, "quantiles", &["data", "n", "method"], 1)?;
            let n = if matches!(a[1], Value::None) {
                4
            } else {
                integer(&a[1], "")?
            };
            let method = match &a[2] {
                Value::None => "exclusive",
                v => v.as_str().unwrap_or(""),
            };
            if n < 1 {
                return Err(stats_error("n must be at least 1"));
            }
            if n > MAX_QUANTILES {
                return Err(stats_error(&format!("n must be at most {MAX_QUANTILES}")));
            }
            let (xs, all_int) = numbers(ctx, &a[0])?;
            let data = sorted(xs);
            let ld = data.len() as i64;
            if ld < 2 {
                if ld == 1 {
                    // The one value itself, as Python gives it: an int stays one.
                    let only = if all_int {
                        Value::Int(data[0] as i64)
                    } else {
                        Value::Float(data[0])
                    };
                    return Ok(Value::list(vec![only; (n - 1) as usize]));
                }
                return Err(stats_error("must have at least one data point"));
            }
            let mut out = Vec::new();
            match method {
                "inclusive" => {
                    let m = ld - 1;
                    for i in 1..n {
                        let (j, delta) = ((i * m) / n, (i * m) % n);
                        let v = (data[j as usize] * (n - delta) as f64
                            + data[(j + 1) as usize] * delta as f64)
                            / n as f64;
                        out.push(Value::Float(v));
                    }
                }
                "exclusive" => {
                    let m = ld + 1;
                    for i in 1..n {
                        let j = (i * m / n).clamp(1, ld - 1);
                        let delta = i * m - j * n;
                        let v = (data[(j - 1) as usize] * (n - delta) as f64
                            + data[j as usize] * delta as f64)
                            / n as f64;
                        out.push(Value::Float(v));
                    }
                }
                other => {
                    return Err(NativeError::value_error(format!(
                        "Unknown method: {}",
                        crate::format::str_repr(other)
                    )));
                }
            }
            Ok(Value::list(out))
        },
    );
    m
}

fn multimode(items: &[Value]) -> Result<Vec<Value>, NativeError> {
    let mut counts: indexmap::IndexMap<
        crate::value::Key,
        (Value, usize),
        rustc_hash::FxBuildHasher,
    > = indexmap::IndexMap::default();
    for v in items {
        let k = crate::ops::key_of(v)?;
        counts.entry(k).or_insert_with(|| (v.clone(), 0)).1 += 1;
    }
    let best = counts.values().map(|c| c.1).max().unwrap_or(0);
    Ok(counts
        .into_values()
        .filter(|c| c.1 == best)
        .map(|c| c.0)
        .collect())
}

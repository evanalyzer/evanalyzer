//! # math
//!
//! `math` like CPython 3.13: constants, float functions (a domain error is
//! a `ValueError`, an overflow an `OverflowError`), `floor`/`ceil`/`trunc`
//! to `int`, `fsum` exact, `isclose`, `gcd`/`lcm`/`factorial`/`comb`/`perm`
//! on 64-bit integers.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, integer, real};
use crate::host::{Args, ModuleDef, NativeError, ParamSpec, Signature};
use crate::value::{ExcKind, Value};

fn domain() -> NativeError {
    NativeError::value_error("math domain error")
}

fn range() -> NativeError {
    NativeError::new(ExcKind::OverflowError, "math range error")
}

/// A float result checked like CPython: NaN from a non-NaN input is a
/// domain error, infinity from a finite input a range error.
fn checked(x: f64, r: f64) -> Result<Value, NativeError> {
    if r.is_nan() && !x.is_nan() {
        return Err(domain());
    }
    if r.is_infinite() && x.is_finite() {
        return Err(range());
    }
    Ok(Value::Float(r))
}

/// A float to an `int` (`floor`, `ceil`, `trunc`).
pub(crate) fn to_int(r: f64) -> Result<Value, NativeError> {
    if r.is_nan() {
        return Err(NativeError::value_error(
            "cannot convert float NaN to integer",
        ));
    }
    if r.is_infinite() {
        return Err(NativeError::new(
            ExcKind::OverflowError,
            "cannot convert float infinity to integer",
        ));
    }
    if r >= 9_223_372_036_854_775_808.0 || r < -9_223_372_036_854_775_808.0 {
        return Err(NativeError::new(
            ExcKind::OverflowError,
            "integer overflow (internal scripts use 64-bit integers)",
        ));
    }
    Ok(Value::Int(r as i64))
}

fn one(args: Args, name: &str) -> Result<f64, NativeError> {
    let a = bind(args, name, &["x"], 1)?;
    real(&a[0])
}

fn unary(
    m: &mut ModuleDef,
    name: &'static str,
    summary: &str,
    f: fn(f64) -> Result<Value, NativeError>,
) {
    m.function(
        name,
        Signature::new(vec![ParamSpec::required("x")]),
        doc(summary, "math"),
        move |_, args| f(one(args, name)?),
    );
}

fn plain(m: &mut ModuleDef, name: &'static str, summary: &str, f: fn(f64) -> f64) {
    m.function(
        name,
        Signature::new(vec![ParamSpec::required("x")]),
        doc(summary, "math"),
        move |_, args| {
            let x = one(args, name)?;
            checked(x, f(x))
        },
    );
}

fn two(
    m: &mut ModuleDef,
    name: &'static str,
    p: [&'static str; 2],
    summary: &str,
    f: fn(f64, f64) -> Result<Value, NativeError>,
) {
    m.function(
        name,
        Signature::new(vec![ParamSpec::required(p[0]), ParamSpec::required(p[1])]),
        doc(summary, "math"),
        move |_, args| {
            let a = bind(args, name, &p, 2)?;
            f(real(&a[0])?, real(&a[1])?)
        },
    );
}

fn int_arg(v: &Value) -> Result<i64, NativeError> {
    integer(v, "")
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a as i64
}

fn overflow() -> NativeError {
    NativeError::new(
        ExcKind::OverflowError,
        "integer overflow (internal scripts use 64-bit integers)",
    )
}

/// `n! / (n-k)!`, or `C(n, k)` when `choose`.
fn comb_perm(n: i64, k: i64, choose: bool) -> Result<i64, NativeError> {
    if n < 0 {
        return Err(NativeError::value_error("n must be a non-negative integer"));
    }
    if k < 0 {
        return Err(NativeError::value_error("k must be a non-negative integer"));
    }
    if k > n {
        return Ok(0);
    }
    let k = if choose { k.min(n - k) } else { k };
    let mut r: i128 = 1;
    for i in 0..k {
        r *= (n - i) as i128;
        if choose {
            r /= (i + 1) as i128;
        }
        if r > i64::MAX as i128 {
            return Err(overflow());
        }
    }
    Ok(r as i64)
}

/// Exact sum of floats (Shewchuk), like `math.fsum`.
pub(crate) fn fsum(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut partials: Vec<f64> = Vec::new();
    let mut special = 0.0f64;
    let mut inf_sum = 0.0f64;
    for mut x in values {
        if !x.is_finite() {
            if x.is_infinite() {
                inf_sum += x;
            }
            special += x;
            continue;
        }
        let mut i = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        partials.truncate(i);
        partials.push(x);
    }
    if special != 0.0 || special.is_nan() {
        return if inf_sum.is_nan() { f64::NAN } else { special };
    }
    // Sum the partials from the top, rounding like CPython.
    let mut n = partials.len();
    if n == 0 {
        return 0.0;
    }
    n -= 1;
    let mut hi = partials[n];
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = partials[n];
        hi = x + y;
        let yr = hi - x;
        lo = y - yr;
        if lo != 0.0 {
            break;
        }
    }
    if n > 0 && ((lo < 0.0 && partials[n - 1] < 0.0) || (lo > 0.0 && partials[n - 1] > 0.0)) {
        let y = lo * 2.0;
        let x = hi + y;
        let yr = x - hi;
        if y == yr {
            hi = x;
        }
    }
    hi
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("math");
    m.doc = "Mathematical functions on floats and integers.".into();
    m.constant("pi", Value::Float(std::f64::consts::PI));
    m.constant("e", Value::Float(std::f64::consts::E));
    m.constant("tau", Value::Float(std::f64::consts::TAU));
    m.constant("inf", Value::Float(f64::INFINITY));
    m.constant("nan", Value::Float(f64::NAN));

    unary(&mut m, "sqrt", "The square root.", |x| {
        if x < 0.0 {
            Err(domain())
        } else {
            Ok(Value::Float(x.sqrt()))
        }
    });
    plain(&mut m, "exp", "e to the power x.", f64::exp);
    plain(
        &mut m,
        "expm1",
        "exp(x) - 1, exact for small x.",
        f64::exp_m1,
    );
    unary(&mut m, "log10", "The base-10 logarithm.", |x| {
        if x <= 0.0 {
            Err(domain())
        } else {
            Ok(Value::Float(x.log10()))
        }
    });
    unary(&mut m, "log2", "The base-2 logarithm.", |x| {
        if x <= 0.0 {
            Err(domain())
        } else {
            Ok(Value::Float(x.log2()))
        }
    });
    unary(&mut m, "log1p", "log(1 + x), exact for small x.", |x| {
        if x <= -1.0 {
            Err(domain())
        } else {
            Ok(Value::Float(x.ln_1p()))
        }
    });
    m.function(
        "log",
        Signature::new(vec![
            ParamSpec::required("x"),
            ParamSpec::optional("base", "e"),
        ]),
        doc("The natural logarithm, or to the given base.", "math"),
        |_, args| {
            let a = bind(args, "log", &["x", "base"], 1)?;
            let x = real(&a[0])?;
            if x <= 0.0 {
                return Err(domain());
            }
            match &a[1] {
                Value::None => Ok(Value::Float(x.ln())),
                b => {
                    let b = real(b)?;
                    if b <= 0.0 {
                        return Err(domain());
                    }
                    let d = b.ln();
                    if d == 0.0 {
                        return Err(NativeError::new(
                            ExcKind::ZeroDivisionError,
                            "float division by zero",
                        ));
                    }
                    Ok(Value::Float(x.ln() / d))
                }
            }
        },
    );
    two(
        &mut m,
        "pow",
        ["x", "y"],
        "x to the power y, as a float.",
        |x, y| {
            let r = x.powf(y);
            if x == 0.0 && y < 0.0 {
                return Err(domain());
            }
            if x < 0.0 && y.fract() != 0.0 && y.is_finite() {
                return Err(domain());
            }
            if r.is_infinite() && x.is_finite() && y.is_finite() {
                return Err(range());
            }
            Ok(Value::Float(r))
        },
    );
    unary(&mut m, "fabs", "The absolute value, as a float.", |x| {
        Ok(Value::Float(x.abs()))
    });
    for (name, summary, f) in [
        ("sin", "The sine (radians).", f64::sin as fn(f64) -> f64),
        ("cos", "The cosine (radians).", f64::cos),
        ("tan", "The tangent (radians).", f64::tan),
        ("asin", "The arc sine, in radians.", f64::asin),
        ("acos", "The arc cosine, in radians.", f64::acos),
        ("atan", "The arc tangent, in radians.", f64::atan),
        ("sinh", "The hyperbolic sine.", f64::sinh),
        ("cosh", "The hyperbolic cosine.", f64::cosh),
        ("tanh", "The hyperbolic tangent.", f64::tanh),
        ("asinh", "The inverse hyperbolic sine.", f64::asinh),
        ("acosh", "The inverse hyperbolic cosine.", f64::acosh),
        ("atanh", "The inverse hyperbolic tangent.", f64::atanh),
        ("degrees", "Radians to degrees.", f64::to_degrees),
        ("radians", "Degrees to radians.", f64::to_radians),
    ] {
        if matches!(name, "sin" | "cos" | "tan") {
            m.function(
                name,
                Signature::new(vec![ParamSpec::required("x")]),
                doc(summary, "math"),
                move |_, args| {
                    let x = one(args, name)?;
                    if x.is_infinite() {
                        return Err(domain());
                    }
                    checked(x, f(x))
                },
            );
        } else {
            plain(&mut m, name, summary, f);
        }
    }
    two(
        &mut m,
        "atan2",
        ["y", "x"],
        "The angle of the point (x, y), in radians.",
        |y, x| Ok(Value::Float(y.atan2(x))),
    );
    two(
        &mut m,
        "copysign",
        ["x", "y"],
        "x with the sign of y.",
        |x, y| Ok(Value::Float(x.copysign(y))),
    );
    two(
        &mut m,
        "fmod",
        ["x", "y"],
        "The remainder of x / y, with the sign of x.",
        |x, y| {
            if y == 0.0 || x.is_infinite() {
                return Err(domain());
            }
            Ok(Value::Float(x % y))
        },
    );
    m.function(
        "hypot",
        Signature::new(vec![ParamSpec {
            kind: crate::host::ParamKind::VarArgs,
            ..ParamSpec::required("coordinates")
        }]),
        doc("The length of the vector (Euclidean norm).", "math"),
        |_, args| {
            let mut s = 0.0f64;
            let mut inf = false;
            for v in &args.positional {
                let x = real(v)?;
                inf |= x.is_infinite();
                s += x * x;
            }
            if inf {
                return Ok(Value::Float(f64::INFINITY));
            }
            Ok(Value::Float(s.sqrt()))
        },
    );
    m.function(
        "dist",
        Signature::new(vec![ParamSpec::required("p"), ParamSpec::required("q")]),
        doc("The distance between two points.", "math"),
        |ctx, args| {
            let a = bind(args, "dist", &["p", "q"], 2)?;
            let p = ctx.collect(&a[0])?;
            let q = ctx.collect(&a[1])?;
            if p.len() != q.len() {
                return Err(NativeError::value_error(
                    "both points must have the same number of dimensions",
                ));
            }
            let mut s = 0.0;
            for (x, y) in p.iter().zip(&q) {
                let d = real(x)? - real(y)?;
                s += d * d;
            }
            Ok(Value::Float(s.sqrt()))
        },
    );
    for (name, summary) in [
        ("floor", "The largest integer <= x."),
        ("ceil", "The smallest integer >= x."),
        ("trunc", "x without its fraction, as an integer."),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("x")]),
            doc(summary, "math"),
            move |_, args| {
                let a = bind(args, name, &["x"], 1)?;
                if let Some(i) = a[0].as_int()
                    && !matches!(a[0], Value::Float(_))
                {
                    return Ok(Value::Int(i));
                }
                let x = real(&a[0])?;
                to_int(match name {
                    "floor" => x.floor(),
                    "ceil" => x.ceil(),
                    _ => x.trunc(),
                })
            },
        );
    }
    m.function(
        "modf",
        Signature::new(vec![ParamSpec::required("x")]),
        doc(
            "The fraction and the integer part of x, both floats.",
            "math",
        ),
        |_, args| {
            let x = one(args, "modf")?;
            if x.is_infinite() {
                return Ok(Value::tuple(vec![
                    Value::Float(0.0f64.copysign(x)),
                    Value::Float(x),
                ]));
            }
            Ok(Value::tuple(vec![
                // The fraction keeps the sign of x (-1 → -0.0).
                Value::Float(x.fract().copysign(x)),
                Value::Float(x.trunc()),
            ]))
        },
    );
    for (name, summary, f) in [
        (
            "isnan",
            "Whether x is not a number.",
            f64::is_nan as fn(f64) -> bool,
        ),
        ("isinf", "Whether x is infinite.", f64::is_infinite),
        (
            "isfinite",
            "Whether x is neither infinite nor NaN.",
            f64::is_finite,
        ),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("x")]),
            doc(summary, "math"),
            move |_, args| Ok(Value::Bool(f(one(args, name)?))),
        );
    }
    m.function(
        "isclose",
        Signature::new(vec![
            ParamSpec::required("a"),
            ParamSpec::required("b"),
            ParamSpec::keyword("rel_tol", "1e-09"),
            ParamSpec::keyword("abs_tol", "0.0"),
        ]),
        doc(
            "Whether a and b are close (relative or absolute tolerance).",
            "math",
        ),
        |_, args| {
            let a = bind(args, "isclose", &["a", "b", "rel_tol", "abs_tol"], 2)?;
            let (x, y) = (real(&a[0])?, real(&a[1])?);
            let rel = if matches!(a[2], Value::None) {
                1e-9
            } else {
                real(&a[2])?
            };
            let abs = if matches!(a[3], Value::None) {
                0.0
            } else {
                real(&a[3])?
            };
            if rel < 0.0 || abs < 0.0 {
                return Err(NativeError::value_error("tolerances must be non-negative"));
            }
            if x == y {
                return Ok(Value::Bool(true));
            }
            if x.is_infinite() || y.is_infinite() {
                return Ok(Value::Bool(false));
            }
            let d = (x - y).abs();
            Ok(Value::Bool(
                d <= (rel * y).abs() || d <= (rel * x).abs() || d <= abs,
            ))
        },
    );
    m.function(
        "fsum",
        Signature::new(vec![ParamSpec::required("iterable")]),
        doc("The exact sum of the numbers, as a float.", "math"),
        |ctx, args| {
            let a = bind(args, "fsum", &["iterable"], 1)?;
            let items = ctx.collect(&a[0])?;
            let xs = items.iter().map(real).collect::<Result<Vec<_>, _>>()?;
            let infinite = |sign: f64| xs.contains(&(f64::INFINITY * sign));
            if infinite(1.0) && infinite(-1.0) {
                return Err(NativeError::value_error("-inf + inf in fsum"));
            }
            Ok(Value::Float(fsum(xs)))
        },
    );
    m.function(
        "prod",
        Signature::new(vec![
            ParamSpec::required("iterable"),
            ParamSpec::keyword("start", "1"),
        ]),
        doc("The product of the numbers, times start.", "math"),
        |ctx, args| {
            let a = bind(args, "prod", &["iterable", "start"], 1)?;
            let items = ctx.collect(&a[0])?;
            let mut acc = if matches!(a[1], Value::None) {
                Value::Int(1)
            } else {
                a[1].clone()
            };
            let limits = ctx.limits().clone();
            for v in items {
                acc = crate::ops::binary(crate::ast::BinOp::Mul, &acc, &v, &limits)?;
            }
            Ok(acc)
        },
    );
    m.function(
        "gcd",
        Signature::new(vec![ParamSpec {
            kind: crate::host::ParamKind::VarArgs,
            ..ParamSpec::required("integers")
        }]),
        doc("The greatest common divisor.", "math"),
        |_, args| {
            let mut g = 0;
            for v in &args.positional {
                g = gcd(g, int_arg(v)?);
            }
            Ok(Value::Int(g))
        },
    );
    m.function(
        "lcm",
        Signature::new(vec![ParamSpec {
            kind: crate::host::ParamKind::VarArgs,
            ..ParamSpec::required("integers")
        }]),
        doc("The least common multiple.", "math"),
        |_, args| {
            let mut l: i64 = 1;
            for v in &args.positional {
                let x = int_arg(v)?;
                if x == 0 {
                    return Ok(Value::Int(0));
                }
                let g = gcd(l, x);
                l = (l / g).checked_mul(x.abs()).ok_or_else(overflow)?;
            }
            Ok(Value::Int(l))
        },
    );
    m.function(
        "factorial",
        Signature::new(vec![ParamSpec::required("n")]),
        doc("n! (n a non-negative integer).", "math"),
        |_, args| {
            let a = bind(args, "factorial", &["n"], 1)?;
            if matches!(a[0], Value::Float(_)) {
                return Err(NativeError::type_error(
                    "'float' object cannot be interpreted as an integer",
                ));
            }
            let n = int_arg(&a[0])?;
            if n < 0 {
                return Err(NativeError::value_error(
                    "factorial() not defined for negative values",
                ));
            }
            let mut r: i64 = 1;
            for i in 2..=n {
                r = r.checked_mul(i).ok_or_else(overflow)?;
            }
            Ok(Value::Int(r))
        },
    );
    m.function(
        "comb",
        Signature::new(vec![ParamSpec::required("n"), ParamSpec::required("k")]),
        doc(
            "The number of ways to choose k of n items, without order.",
            "math",
        ),
        |_, args| {
            let a = bind(args, "comb", &["n", "k"], 2)?;
            Ok(Value::Int(comb_perm(
                int_arg(&a[0])?,
                int_arg(&a[1])?,
                true,
            )?))
        },
    );
    m.function(
        "perm",
        Signature::new(vec![
            ParamSpec::required("n"),
            ParamSpec::optional("k", "None"),
        ]),
        doc(
            "The number of ways to choose k of n items, in order.",
            "math",
        ),
        |_, args| {
            let a = bind(args, "perm", &["n", "k"], 1)?;
            let n = int_arg(&a[0])?;
            let k = if matches!(a[1], Value::None) {
                n
            } else {
                int_arg(&a[1])?
            };
            Ok(Value::Int(comb_perm(n, k, false)?))
        },
    );
    m
}

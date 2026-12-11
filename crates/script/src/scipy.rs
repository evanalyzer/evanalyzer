//! # scipy
//!
//! The `scipy.stats` subset of internal scripts (R24): `ttest_ind`,
//! `ttest_rel`, `mannwhitneyu`, `wilcoxon`, `f_oneway`, `kruskal`,
//! `pearsonr`, `spearmanr` and `linregress`, behaving like SciPy 1.18 on
//! one-dimensional samples (lists, tuples, pandas Series). Each returns a
//! result like SciPy's: its fields by name (`res.pvalue`), unpacked like
//! a tuple (`t, p = stats.ttest_ind(a, b)`) and shown as SciPy shows it.
//! What isn't offered - `axis`, permutation methods, other zero methods -
//! is refused, never ignored.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod special;
mod stats;

use crate::host::{Args, CallCtx, Doc, ModuleDef, Modules, NativeError, NativeObject, ParamKind};
use crate::host::{ParamSpec, Signature};
use crate::value::Value;
use stats::{Alternative, Method};
use std::any::Any;
use std::rc::Rc;

/// Registers `scipy` and `scipy.stats`.
pub fn register_scipy(modules: &mut Modules) {
    let mut scipy = ModuleDef::new("scipy");
    scipy.doc = "Scientific computing (internal scripts: only scipy.stats).".into();
    modules.register(scipy);
    modules.register(stats_module());
}

/// A test's result: named fields, the first `tuple_len` of them unpacked
/// like a tuple.
pub(crate) struct StatsResult {
    name: &'static str,
    fields: Vec<(&'static str, f64)>,
    tuple_len: usize,
}

impl StatsResult {
    fn value(name: &'static str, fields: Vec<(&'static str, f64)>, tuple_len: usize) -> Value {
        Value::Object(Rc::new(StatsResult {
            name,
            fields,
            tuple_len,
        }))
    }

    /// Every field NaN (`nan_policy="propagate"` with a NaN).
    fn nan(name: &'static str, fields: &[&'static str], tuple_len: usize) -> Value {
        Self::value(
            name,
            fields.iter().map(|f| (*f, f64::NAN)).collect(),
            tuple_len,
        )
    }
}

impl NativeObject for StatsResult {
    fn type_name(&self) -> &str {
        self.name
    }

    /// As SciPy with NumPy 2 shows it:
    /// `TtestResult(statistic=np.float64(2.5), pvalue=np.float64(0.03), …)`.
    fn repr(&self) -> String {
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|(name, v)| {
                format!(
                    "{name}=np.float64({})",
                    crate::format::repr(&Value::Float(*v))
                )
            })
            .collect();
        format!("{}({})", self.name, fields.join(", "))
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        self.fields
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| Value::Float(*v))
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        let Value::Int(i) = key else {
            return Some(Err(NativeError::type_error(
                "tuple indices must be integers or slices",
            )));
        };
        let n = self.tuple_len as i64;
        let at = if *i < 0 { i + n } else { *i };
        Some(if (0..n).contains(&at) {
            Ok(Value::Float(self.fields[at as usize].1))
        } else {
            Err(NativeError::new(
                crate::value::ExcKind::IndexError,
                "tuple index out of range",
            ))
        })
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(self.fields[..self.tuple_len]
            .iter()
            .map(|(_, v)| Value::Float(*v))
            .collect()))
    }

    fn len(&self) -> Option<usize> {
        Some(self.tuple_len)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ arguments

/// `nan_policy=`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NanPolicy {
    Propagate,
    Omit,
    Raise,
}

fn text(v: &Option<Value>) -> Option<&str> {
    match v {
        Some(Value::Str(s)) => Some(s),
        _ => None,
    }
}

fn alternative(v: &Option<Value>) -> Result<Alternative, NativeError> {
    match v {
        None => Ok(Alternative::TwoSided),
        _ => match text(v) {
            Some("two-sided") => Ok(Alternative::TwoSided),
            Some("less") => Ok(Alternative::Less),
            Some("greater") => Ok(Alternative::Greater),
            _ => Err(NativeError::value_error(
                "`alternative` must be 'less', 'greater' or 'two-sided'.",
            )),
        },
    }
}

fn nan_policy(v: &Option<Value>) -> Result<NanPolicy, NativeError> {
    match v {
        None => Ok(NanPolicy::Propagate),
        _ => match text(v) {
            Some("propagate") => Ok(NanPolicy::Propagate),
            Some("omit") => Ok(NanPolicy::Omit),
            Some("raise") => Ok(NanPolicy::Raise),
            _ => Err(NativeError::value_error(
                "nan_policy must be one of {'propagate', 'omit', 'raise'}",
            )),
        },
    }
}

fn method(v: &Option<Value>) -> Result<Method, NativeError> {
    match v {
        None => Ok(Method::Auto),
        _ => match text(v) {
            Some("auto") => Ok(Method::Auto),
            Some("exact") => Ok(Method::Exact),
            Some("asymptotic" | "approx") => Ok(Method::Asymptotic),
            _ => Err(NativeError::value_error(
                "method must be 'auto', 'exact' or 'asymptotic' (permutation methods are not supported internally)",
            )),
        },
    }
}

fn flag(v: &Option<Value>, default: bool) -> bool {
    v.as_ref().map_or(default, Value::truthy)
}

/// A sample: the numbers of a list, tuple, Series or other iterable.
fn sample(ctx: &mut CallCtx<'_>, v: &Option<Value>, name: &str) -> Result<Vec<f64>, NativeError> {
    let Some(v) = v else {
        return Err(NativeError::type_error(format!("missing sample '{name}'")));
    };
    ctx.collect(v)?
        .iter()
        .map(|x| match x {
            Value::Int(_) | Value::Float(_) | Value::Bool(_) => Ok(x.as_f64().unwrap_or(f64::NAN)),
            Value::None => Ok(f64::NAN),
            other => Err(NativeError::type_error(format!(
                "'{name}' must contain numbers, not {}",
                other.type_name()
            ))),
        })
        .collect()
}

fn nan_raise() -> NativeError {
    NativeError::value_error("The input contains nan values")
}

/// The samples after `policy`; `None`: a NaN propagates.
fn independent(
    samples: Vec<Vec<f64>>,
    policy: NanPolicy,
) -> Result<Option<Vec<Vec<f64>>>, NativeError> {
    if !samples.iter().flatten().any(|x| x.is_nan()) {
        return Ok(Some(samples));
    }
    match policy {
        NanPolicy::Propagate => Ok(None),
        NanPolicy::Raise => Err(nan_raise()),
        NanPolicy::Omit => Ok(Some(
            samples
                .into_iter()
                .map(|s| s.into_iter().filter(|x| !x.is_nan()).collect())
                .collect(),
        )),
    }
}

/// Paired samples after `policy` (a pair goes with either NaN).
fn paired(
    a: Vec<f64>,
    b: Vec<f64>,
    policy: NanPolicy,
    what: &str,
) -> Result<Option<(Vec<f64>, Vec<f64>)>, NativeError> {
    if a.len() != b.len() {
        return Err(NativeError::value_error(format!(
            "{what}: the samples must have the same length ({} and {})",
            a.len(),
            b.len()
        )));
    }
    if !a.iter().chain(&b).any(|x| x.is_nan()) {
        return Ok(Some((a, b)));
    }
    match policy {
        NanPolicy::Propagate => Ok(None),
        NanPolicy::Raise => Err(nan_raise()),
        NanPolicy::Omit => Ok(Some(
            a.into_iter()
                .zip(b)
                .filter(|(x, y)| !x.is_nan() && !y.is_nan())
                .unzip(),
        )),
    }
}

fn too_small(what: &str, needed: usize) -> NativeError {
    NativeError::value_error(format!(
        "{what} needs at least {needed} values in each sample"
    ))
}

fn failed(message: String) -> NativeError {
    NativeError::value_error(message)
}

fn doc(summary: &str) -> Doc {
    Doc {
        summary: summary.to_string(),
        category: "scipy.stats".to_string(),
        snippet: None,
    }
}

fn varargs(name: &str) -> ParamSpec {
    ParamSpec {
        name: Rc::from(name),
        kind: ParamKind::VarArgs,
        default: None,
        doc: String::new(),
    }
}

const ALTERNATIVE: &str = "'two-sided', 'less' or 'greater'";
const NAN_POLICY: &str = "'propagate' (NaN result), 'omit' (left out) or 'raise'";

fn alternative_param() -> ParamSpec {
    ParamSpec::keyword("alternative", "'two-sided'").with_doc(ALTERNATIVE)
}

fn nan_param() -> ParamSpec {
    ParamSpec::keyword("nan_policy", "'propagate'").with_doc(NAN_POLICY)
}

/// Binds `args` to `sig` (`fname` for the messages).
fn bound(args: Args, sig: &Signature, fname: &str) -> Result<Vec<Option<Value>>, NativeError> {
    args.bind(sig, fname)
}

// ------------------------------------------------------------ the module

const TTEST: &[&str] = &["statistic", "pvalue", "df"];
const PAIR: &[&str] = &["statistic", "pvalue"];

fn stats_module() -> ModuleDef {
    let mut m = ModuleDef::new("scipy.stats");
    m.doc = "Statistical tests (the scipy.stats subset of internal scripts).".into();

    let sig = Signature::new(vec![
        ParamSpec::required("a"),
        ParamSpec::required("b"),
        ParamSpec::keyword("equal_var", "True")
            .with_doc("True: Student's t-test; False: Welch's (unequal variances)"),
        nan_param(),
        alternative_param(),
    ]);
    m.function(
        "ttest_ind",
        sig.clone(),
        doc("t-test of two independent samples: (statistic, pvalue), and .df."),
        move |ctx, args| {
            let a = bound(args, &sig, "ttest_ind")?;
            let (alt, policy) = (alternative(&a[4])?, nan_policy(&a[3])?);
            let samples = vec![sample(ctx, &a[0], "a")?, sample(ctx, &a[1], "b")?];
            let Some(s) = independent(samples, policy)? else {
                return Ok(StatsResult::nan("TtestResult", TTEST, 2));
            };
            let (t, p, df) = stats::ttest_ind(&s[0], &s[1], flag(&a[2], true), alt);
            Ok(StatsResult::value(
                "TtestResult",
                vec![("statistic", t), ("pvalue", p), ("df", df)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("a"),
        ParamSpec::required("b"),
        nan_param(),
        alternative_param(),
    ]);
    m.function(
        "ttest_rel",
        sig.clone(),
        doc("t-test of two paired samples (the same objects measured twice): (statistic, pvalue), and .df."),
        move |ctx, args| {
            let a = bound(args, &sig, "ttest_rel")?;
            let (alt, policy) = (alternative(&a[3])?, nan_policy(&a[2])?);
            let (x, y) = (sample(ctx, &a[0], "a")?, sample(ctx, &a[1], "b")?);
            let Some((x, y)) = paired(x, y, policy, "ttest_rel")? else {
                return Ok(StatsResult::nan("TtestResult", TTEST, 2));
            };
            let (t, p, df) = stats::ttest_rel(&x, &y, alt);
            Ok(StatsResult::value(
                "TtestResult",
                vec![("statistic", t), ("pvalue", p), ("df", df)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("x"),
        ParamSpec::required("y"),
        ParamSpec::keyword("use_continuity", "True"),
        alternative_param(),
        ParamSpec::keyword("method", "'auto'")
            .with_doc("'auto' (exact for small samples without ties), 'exact' or 'asymptotic'"),
        nan_param(),
    ]);
    m.function(
        "mannwhitneyu",
        sig.clone(),
        doc("Mann-Whitney U test of two independent samples: (statistic, pvalue); the statistic is x's U."),
        move |ctx, args| {
            let a = bound(args, &sig, "mannwhitneyu")?;
            let (alt, how, policy) = (alternative(&a[3])?, method(&a[4])?, nan_policy(&a[5])?);
            let samples = vec![sample(ctx, &a[0], "x")?, sample(ctx, &a[1], "y")?];
            let Some(s) = independent(samples, policy)? else {
                return Ok(StatsResult::nan("MannwhitneyuResult", PAIR, 2));
            };
            if s[0].is_empty() || s[1].is_empty() {
                return Err(failed("`x` and `y` must be of nonzero size.".into()));
            }
            let (u, p) = stats::mannwhitneyu(&s[0], &s[1], flag(&a[2], true), alt, how)
                .map_err(failed)?;
            Ok(StatsResult::value(
                "MannwhitneyuResult",
                vec![("statistic", u), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("x"),
        ParamSpec::optional("y", "None"),
        ParamSpec::keyword("zero_method", "'wilcox'")
            .with_doc("'wilcox' only: zero differences are left out"),
        ParamSpec::keyword("correction", "False"),
        alternative_param(),
        ParamSpec::keyword("method", "'auto'").with_doc(
            "'auto' (exact up to 50 values without ties or zeros, every sign pattern up to 13 values with them), 'exact' or 'asymptotic'",
        ),
        nan_param(),
    ]);
    m.function(
        "wilcoxon",
        sig.clone(),
        doc("Wilcoxon signed-rank test of paired samples (or of x's differences): (statistic, pvalue)."),
        move |ctx, args| {
            let a = bound(args, &sig, "wilcoxon")?;
            if let Some(z) = &a[2]
                && text(&a[2]) != Some("wilcox")
            {
                return Err(failed(format!(
                    "zero_method={} is not supported internally - only 'wilcox'",
                    crate::format::repr(z)
                )));
            }
            let (alt, how, policy) = (alternative(&a[4])?, method(&a[5])?, nan_policy(&a[6])?);
            let x = sample(ctx, &a[0], "x")?;
            let d = match &a[1] {
                None | Some(Value::None) => match independent(vec![x], policy)? {
                    Some(mut s) => s.remove(0),
                    None => return Ok(StatsResult::nan("WilcoxonResult", PAIR, 2)),
                },
                Some(_) => {
                    let y = sample(ctx, &a[1], "y")?;
                    match paired(x, y, policy, "wilcoxon")? {
                        Some((x, y)) => x.iter().zip(&y).map(|(a, b)| a - b).collect(),
                        None => return Ok(StatsResult::nan("WilcoxonResult", PAIR, 2)),
                    }
                }
            };
            let (t, p) = stats::wilcoxon(&d, flag(&a[3], false), alt, how).map_err(failed)?;
            Ok(StatsResult::value(
                "WilcoxonResult",
                vec![("statistic", t), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![varargs("samples"), nan_param()]);
    m.function(
        "f_oneway",
        sig.clone(),
        doc("One-way ANOVA of two or more samples: (statistic, pvalue)."),
        move |ctx, args| {
            let a = bound(args, &sig, "f_oneway")?;
            let Some(s) = groups(ctx, &a[0], nan_policy(&a[1])?, "f_oneway")? else {
                return Ok(StatsResult::nan("F_onewayResult", PAIR, 2));
            };
            let (f, p) = stats::f_oneway(&s);
            Ok(StatsResult::value(
                "F_onewayResult",
                vec![("statistic", f), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![varargs("samples"), nan_param()]);
    m.function(
        "kruskal",
        sig.clone(),
        doc("Kruskal-Wallis H test of two or more samples: (statistic, pvalue)."),
        move |ctx, args| {
            let a = bound(args, &sig, "kruskal")?;
            let Some(s) = groups(ctx, &a[0], nan_policy(&a[1])?, "kruskal")? else {
                return Ok(StatsResult::nan("KruskalResult", PAIR, 2));
            };
            let (h, p) = stats::kruskal(&s).map_err(failed)?;
            Ok(StatsResult::value(
                "KruskalResult",
                vec![("statistic", h), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("x"),
        ParamSpec::required("y"),
        alternative_param(),
    ]);
    m.function(
        "pearsonr",
        sig.clone(),
        doc("Pearson correlation of x and y: (statistic, pvalue); the statistic is r."),
        move |ctx, args| {
            let a = bound(args, &sig, "pearsonr")?;
            let alt = alternative(&a[2])?;
            let (x, y) = two(ctx, &a, "pearsonr")?;
            let (r, p) = stats::pearsonr(&x, &y, alt);
            Ok(StatsResult::value(
                "PearsonRResult",
                vec![("statistic", r), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("a"),
        ParamSpec::required("b"),
        nan_param(),
        alternative_param(),
    ]);
    m.function(
        "spearmanr",
        sig.clone(),
        doc("Spearman rank correlation of a and b: (statistic, pvalue); the statistic is ρ."),
        move |ctx, args| {
            let a = bound(args, &sig, "spearmanr")?;
            let (alt, policy) = (alternative(&a[3])?, nan_policy(&a[2])?);
            let (x, y) = (sample(ctx, &a[0], "a")?, sample(ctx, &a[1], "b")?);
            let Some((x, y)) = paired(x, y, policy, "spearmanr")? else {
                return Ok(StatsResult::nan("SignificanceResult", PAIR, 2));
            };
            if x.len() < 2 {
                return Err(too_small("spearmanr", 2));
            }
            let (rho, p) = stats::spearmanr(&x, &y, alt);
            Ok(StatsResult::value(
                "SignificanceResult",
                vec![("statistic", rho), ("pvalue", p)],
                2,
            ))
        },
    );

    let sig = Signature::new(vec![
        ParamSpec::required("x"),
        ParamSpec::required("y"),
        alternative_param(),
    ]);
    m.function(
        "linregress",
        sig.clone(),
        doc("Least-squares line through (x, y): slope, intercept, rvalue, pvalue, stderr, and .intercept_stderr."),
        move |ctx, args| {
            let a = bound(args, &sig, "linregress")?;
            let alt = alternative(&a[2])?;
            let (x, y) = two(ctx, &a, "linregress")?;
            let line = stats::linregress(&x, &y, alt).map_err(failed)?;
            Ok(StatsResult::value(
                "LinregressResult",
                vec![
                    ("slope", line.slope),
                    ("intercept", line.intercept),
                    ("rvalue", line.rvalue),
                    ("pvalue", line.pvalue),
                    ("stderr", line.stderr),
                    ("intercept_stderr", line.intercept_stderr),
                ],
                5,
            ))
        },
    );
    m
}

/// x and y of a correlation: the same length, at least two values.
fn two(
    ctx: &mut CallCtx<'_>,
    a: &[Option<Value>],
    what: &str,
) -> Result<(Vec<f64>, Vec<f64>), NativeError> {
    let (x, y) = (sample(ctx, &a[0], "x")?, sample(ctx, &a[1], "y")?);
    if x.len() != y.len() {
        return Err(failed(format!(
            "`x` and `y` must have the same length ({} and {})",
            x.len(),
            y.len()
        )));
    }
    if x.len() < 2 {
        return Err(failed(format!(
            "{what}: `x` and `y` must have length at least 2."
        )));
    }
    Ok((x, y))
}

/// The samples of `f_oneway` / `kruskal`: at least two.
fn groups(
    ctx: &mut CallCtx<'_>,
    v: &Option<Value>,
    policy: NanPolicy,
    what: &str,
) -> Result<Option<Vec<Vec<f64>>>, NativeError> {
    let items = match v {
        Some(v) => ctx.collect(v)?,
        None => Vec::new(),
    };
    if items.len() < 2 {
        return Err(failed(format!(
            "{what} needs at least two samples, got {}",
            items.len()
        )));
    }
    let mut samples = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        samples.push(sample(ctx, &Some(item), &format!("sample {}", i + 1))?);
    }
    let samples = independent(samples, policy)?;
    if let Some(s) = &samples
        && s.iter().any(Vec::is_empty)
    {
        return Err(too_small(what, 1));
    }
    Ok(samples)
}

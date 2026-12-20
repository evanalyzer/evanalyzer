//! # Tests of the scipy.stats subset
//!
//! Results, unpacking and refusals of `scipy.stats`, and the
//! conformance scripts in `tests/conformance_scipy` against SciPy's output.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    Host, Modules, RunOptions, StdlibOptions, compile, register_pandas, register_scipy,
    register_stdlib,
};
use std::any::Any;

#[derive(Default)]
struct OutHost {
    out: String,
}

impl Host for OutHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn modules() -> Modules {
    let mut m = Modules::new();
    register_stdlib(
        &mut m,
        &StdlibOptions {
            argv: vec!["t.py".into()],
        },
    );
    register_pandas(&mut m);
    register_scipy(&mut m);
    m
}

/// What `src` prints, or its error (or its check's problems).
fn exec(src: &str) -> Result<String, String> {
    let m = modules();
    let p = compile(src, &m).map_err(|d| {
        d.iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let mut h = OutHost::default();
    p.run(&mut h, &m, &RunOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(h.out)
}

fn run(src: &str) -> String {
    exec(&format!("from scipy import stats\n{src}")).unwrap_or_else(|e| panic!("{e}"))
}

fn run_err(src: &str) -> String {
    exec(&format!("from scipy import stats\n{src}")).expect_err("it fails")
}

/// The printed numbers of `src`, one per line.
fn numbers(src: &str) -> Vec<f64> {
    run(src)
        .lines()
        .map(|l| l.trim().parse().unwrap_or_else(|_| panic!("{l}")))
        .collect()
}

fn assert_close(got: &[f64], want: &[f64], rel: f64) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= rel * w.abs(), "{got:?}\nwant {want:?}");
    }
}

/// A result shows, unpacks and indexes like SciPy's.
#[test]
fn results_are_named_tuples_like_scipys() {
    let out = run("r = stats.ttest_ind([1, 2, 3, 4], [1, 2, 3, 4])\n\
         print(r)\nt, p = r\nprint(t, p, r.df, r[0], r[-1], len(r))");
    assert_eq!(
        out,
        "TtestResult(statistic=np.float64(0.0), pvalue=np.float64(1.0), df=np.float64(6.0))\n\
         0.0 1.0 6.0 0.0 1.0 2\n"
    );
    let out = run("fit = stats.linregress([1, 2, 3], [2, 4, 6])\n\
         print(len(fit), fit.slope, fit.intercept, fit.rvalue, fit.stderr)\n\
         s, i, r, p, e = fit\nprint(s, i)");
    assert_eq!(out, "5 2.0 0.0 1.0 0.0\n2.0 0.0\n");
    assert!(run_err("t, p, df = stats.ttest_ind([1, 2], [3, 4])").contains("ValueError"));
}

/// The numbers, against an independent computation (numeric integration of
/// the densities and brute-force exact distributions in plain Python).
#[test]
fn tests_give_the_reference_values() {
    let got = numbers(
        "a = [12.1, 14.3, 11.8, 13.0, 12.7, 15.2, 13.9, 12.4]\n\
         b = [14.8, 15.9, 13.7, 16.4, 15.1, 17.0, 14.2]\n\
         r = stats.ttest_ind(a, b)\nprint(r.statistic)\nprint(r.pvalue)\n\
         r = stats.ttest_ind(a, b, equal_var=False)\nprint(r.pvalue)\nprint(r.df)\n\
         r = stats.f_oneway([6.9, 5.4, 5.8, 4.6, 4.0], [8.3, 6.8, 7.8, 9.2, 6.5], [8.0, 10.5, 8.1, 6.9, 9.3, 7.5])\n\
         print(r.statistic)\nprint(r.pvalue)\n\
         r = stats.kruskal([2.9, 3.0, 2.5, 2.6, 3.2], [3.8, 2.7, 4.0, 2.4], [2.8, 3.4, 3.7, 2.2, 2.0])\n\
         print(r.statistic)\nprint(r.pvalue)\n\
         print(stats.mannwhitneyu([3, 5, 1, 9], [7, 8, 10, 12, 11]).pvalue)\n\
         print(stats.wilcoxon([6, 8, 14, 16, 23, 24, 28, 29, 41, -48, 49, 56, 60, -67, 75]).pvalue)\n\
         print(stats.pearsonr([1, 2, 3, 4, 5, 6], [2, 1, 4, 3, 7, 5]).pvalue)\n",
    );
    assert_close(&got, &REFERENCE, 1e-9);
}

/// Computed independently in plain Python (Simpson integration of the t
/// and F densities with 200 000 intervals, χ²(2) in closed form, the exact
/// distributions by enumerating every arrangement) - not by this code.
const REFERENCE: [f64; 11] = [
    -3.4591988907920497,
    0.004232720165655124,
    0.004380150745390776,
    12.708882563065359,
    9.558823529411763,
    0.0027976771861277783,
    0.7714285714285722,
    0.6799647735788935,
    0.06349206349206349,
    0.041259765625,
    0.06051140336274263,
];

#[test]
fn what_is_not_offered_is_refused() {
    let e = run_err("stats.ttest_ind([1, 2], [3, 4], 0)");
    assert!(e.contains("positional"), "{e}");
    let e = run_err("stats.wilcoxon([1, 2, 3], zero_method='pratt')");
    assert!(e.contains("not supported internally"), "{e}");
    let e = run_err("stats.ttest_ind([1, 2], [3, 4], alternative='bigger')");
    assert!(e.contains("alternative"), "{e}");
    let e = run_err("stats.ttest_ind([1, float('nan')], [3, 4], nan_policy='raise')");
    assert!(e.contains("nan"), "{e}");
    let e = run_err("stats.ttest_1samp([1, 2], 0)");
    assert!(e.contains("ttest_1samp"), "{e}");
    let e = run_err("stats.kruskal([1, 1], [1, 1])");
    assert!(e.contains("identical"), "{e}");
}

/// Every script in `tests/conformance_scipy` runs; where SciPy's output is
/// stored next to it (`.out`, made with CPython + SciPy 1.18) the text must
/// match exactly.
#[test]
fn scipy_conformance_scripts_print_what_scipy_prints() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance_scipy");
    let mut scripts: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/conformance_scipy exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty());
    let mut failures = Vec::new();
    for script in scripts {
        let name = script.file_name().unwrap().to_string_lossy().to_string();
        let out = match exec(&std::fs::read_to_string(&script).unwrap()) {
            Ok(out) => out,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        let Ok(expected) = std::fs::read_to_string(script.with_extension("out")) else {
            eprintln!("{name}: no .out yet (needs CPython with SciPy 1.18) - only run:\n{out}");
            continue;
        };
        if out != expected {
            failures.push(format!("{name}:\n--- got\n{out}--- want\n{expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// What a script prints, then the error it ends with (`ERR: ...`).
fn outcome(src: &str) -> String {
    let m = modules();
    let p = compile(src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = OutHost::default();
    let r = p.run(&mut h, &m, &RunOptions::default());
    let mut out = h.out;
    if let Err(e) = r {
        out.push_str(&format!("ERR: {e}\n"));
    }
    out
}

/// Missing values, too small or unequal samples, one-sided tests and the
/// result tuple's indexing - SciPy's results (NaN where SciPy gives NaN),
/// errors in the subset's words.
const STATS_CASES: &[(&str, &str)] = &[
    (
        "from scipy import stats\nr = stats.ttest_ind([1, 2, 3], [4, 5, 7])\nprint(len(r), r[-1] == r.pvalue, list(r) == [r.statistic, r.pvalue])\nr['a']",
        "2 True True\nERR: line 4: TypeError: tuple indices must be integers or slices\n",
    ),
    (
        "from scipy import stats\nr = stats.ttest_ind([1, 2, 3], [4, 5, 7])\nr[2]",
        "ERR: line 3: IndexError: tuple index out of range\n",
    ),
    (
        "from scipy import stats\nstats.ttest_ind([1, 2], [3, 4], nan_policy='skip')",
        "ERR: line 2: ValueError: nan_policy must be one of {'propagate', 'omit', 'raise'}\n",
    ),
    (
        "from scipy import stats\nstats.mannwhitneyu([1, 2], [3, 4], method='permutation')",
        "ERR: line 2: ValueError: method must be 'auto', 'exact' or 'asymptotic' (permutation methods are not supported internally)\n",
    ),
    (
        "from scipy import stats\nstats.ttest_ind([1, 'a'], [3, 4])",
        "ERR: line 2: TypeError: 'a' must contain numbers, not str\n",
    ),
    (
        "from scipy import stats\nprint(stats.ttest_ind([1, None, 3], [3, 4, 5]).pvalue)",
        "nan\n",
    ),
    (
        "from scipy import stats\nstats.ttest_rel([1, 2, 3], [1, 2])",
        "ERR: line 2: ValueError: ttest_rel: the samples must have the same length (3 and 2)\n",
    ),
    (
        "from scipy import stats\nr = stats.ttest_rel([1, 2, float('nan')], [2, 3, 5])\nprint(r.statistic, r.pvalue, r.df)\nr = stats.ttest_rel([1, 2, float('nan'), 4], [2, 3, 5, 7], nan_policy='omit')\nprint(round(r.statistic, 6), r.df)",
        "nan nan nan\n-2.5 2.0\n",
    ),
    (
        "from scipy import stats\nstats.ttest_rel([1, float('nan')], [2, 3], nan_policy='raise')",
        "ERR: line 2: ValueError: The input contains nan values\n",
    ),
    (
        "from scipy import stats\nr = stats.mannwhitneyu([1, float('nan')], [3, 4])\nprint(r.statistic, r.pvalue)\nstats.mannwhitneyu([], [3, 4])",
        "nan nan\nERR: line 4: ValueError: `x` and `y` must be of nonzero size.\n",
    ),
    (
        "from scipy import stats\nr = stats.wilcoxon([1, float('nan'), 3])\nprint(r.statistic, r.pvalue)\nr = stats.wilcoxon([1, 2, 3], [1, float('nan'), 2])\nprint(r.statistic, r.pvalue)",
        "nan nan\nnan nan\n",
    ),
    (
        "from scipy import stats\nr = stats.f_oneway([1, float('nan')], [3, 4])\nprint(r.statistic, r.pvalue)\nr = stats.kruskal([1, float('nan')], [3, 4])\nprint(r.statistic, r.pvalue)",
        "nan nan\nnan nan\n",
    ),
    (
        "from scipy import stats\nstats.f_oneway([1, 2, 3])",
        "ERR: line 2: ValueError: f_oneway needs at least two samples, got 1\n",
    ),
    (
        "from scipy import stats\nstats.f_oneway([], [1, 2])",
        "ERR: line 2: ValueError: f_oneway needs at least 1 values in each sample\n",
    ),
    (
        "from scipy import stats\nr = stats.spearmanr([1, float('nan'), 3], [1, 2, 3])\nprint(r.statistic, r.pvalue)\nstats.spearmanr([1], [2])",
        "nan nan\nERR: line 4: ValueError: spearmanr needs at least 2 values in each sample\n",
    ),
    (
        "from scipy import stats\nstats.pearsonr([1, 2, 3], [1, 2])",
        "ERR: line 2: ValueError: `x` and `y` must have the same length (3 and 2)\n",
    ),
    (
        "from scipy import stats\nstats.pearsonr([1], [1])",
        "ERR: line 2: ValueError: pearsonr: `x` and `y` must have length at least 2.\n",
    ),
    (
        "from scipy import stats\nr = stats.pearsonr([1, 2, 3], [1, 1, 1])\nprint(r.statistic, r.pvalue)\nr = stats.pearsonr([1, 2], [3, 5])\nprint(r.statistic, r.pvalue)\nr = stats.pearsonr([1, 2, 3, 4], [1, 3, 2, 4], alternative='less')\nprint(round(r.statistic, 6), round(r.pvalue, 6))",
        "nan nan\n1.0 1.0\n0.8 0.9\n",
    ),
    (
        "from scipy import stats\nstats.linregress([1, 1, 1], [1, 2, 3])",
        "ERR: line 2: ValueError: Cannot calculate a linear regression if all x values are identical\n",
    ),
    (
        "from scipy import stats\nr = stats.linregress([1, 2], [3, 5])\nprint(r.slope, r.intercept, r.rvalue, r.pvalue, r.stderr, r.intercept_stderr)\nr = stats.linregress([1, 2], [3, 3])\nprint(r.slope, r.intercept, r.rvalue, r.pvalue)",
        "2.0 1.0 1.0 0.0 0.0 0.0\n0.0 3.0 0.0 1.0\n",
    ),
    (
        "from scipy import stats\nstats.mannwhitneyu([1, 1, 2], [2, 3, 4], method='exact')",
        "ERR: line 2: ValueError: method='exact' with tied values is not supported internally\n",
    ),
    (
        "from scipy import stats\nr = stats.mannwhitneyu([1, 2, 3], [4, 5, 6], alternative='less')\nprint(r.statistic, r.pvalue)\nr = stats.mannwhitneyu([1, 2, 3], [4, 5, 6], alternative='greater', method='asymptotic')\nprint(r.statistic, round(r.pvalue, 6))",
        "0.0 0.05\n0.0 0.985452\n",
    ),
    (
        "from scipy import stats\nr = stats.wilcoxon([1, 2, 3, -4, 5], alternative='less')\nprint(r.statistic, r.pvalue)\nr = stats.wilcoxon([1, 2, 2, -4, 5], alternative='greater')\nprint(r.statistic, round(r.pvalue, 6))\nr = stats.wilcoxon([1, 2, 2, -4, 5], method='asymptotic', correction=True)\nprint(r.statistic, round(r.pvalue, 6))",
        "11.0 0.84375\n11.0 0.21875\n4.0 0.416366\n",
    ),
    (
        "from scipy import stats\nr = stats.ttest_ind([1, 2, 3], [4, 5, 7], alternative='greater')\nprint(round(r.pvalue, 6))\nr = stats.ttest_ind([1, 2, 3], [4, 5, 7], alternative='less')\nprint(round(r.pvalue, 6))\nr = stats.ttest_ind([1, 2, 3], [4, 5, 7], equal_var=False)\nprint(round(r.pvalue, 6))\n",
        "0.982945\n0.017055\n0.041915\n",
    ),
];

#[test]
fn edge_cases_give_scipys_results_or_refuse() {
    let bad: Vec<String> = STATS_CASES
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome(src);
            (got != *want).then(|| format!("{src}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

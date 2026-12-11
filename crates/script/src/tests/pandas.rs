//! # pandas tests
//!
//! The pandas subset against what pandas 2.2 prints and computes: table
//! and column text, dtypes, missing values, selection, groupby sums to
//! the last digit, merge, pivot_table and CSV in and out.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    ExcKind, Host, Modules, NativeError, RunOptions, StdlibOptions, compile, register_pandas,
    register_stdlib,
};
use std::any::Any;
use std::collections::BTreeMap;

/// Prints into `out`; files in memory.
#[derive(Default)]
struct PdHost {
    out: String,
    files: BTreeMap<String, Vec<u8>>,
}

impl Host for PdHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        self.files.get(path).cloned().ok_or_else(|| {
            NativeError::new(
                ExcKind::FileNotFoundError,
                format!("[Errno 2] No such file or directory: '{path}'"),
            )
        })
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), NativeError> {
        self.files.insert(path.to_string(), data.to_vec());
        Ok(())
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
    m
}

/// What the script prints (panics on an error).
fn run_files(src: &str, files: &[(&str, &str)]) -> (String, PdHost) {
    let m = modules();
    let src = format!("import pandas as pd\n{src}");
    let p = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = PdHost {
        files: files
            .iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
            .collect(),
        ..PdHost::default()
    };
    if let Err(e) = p.run(&mut h, &m, &RunOptions::default()) {
        panic!("{e}\noutput so far:\n{}", h.out);
    }
    (h.out.clone(), h)
}

fn run(src: &str) -> String {
    run_files(src, &[]).0
}

/// The error a script ends with.
fn run_err(src: &str) -> String {
    let m = modules();
    let src = format!("import pandas as pd\n{src}");
    let p = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = PdHost::default();
    p.run(&mut h, &m, &RunOptions::default())
        .expect_err("the script fails")
        .to_string()
}

fn lines(text: &str) -> String {
    let mut t = text.trim_start_matches('\n').to_string();
    if !t.ends_with('\n') {
        t.push('\n');
    }
    t
}

#[test]
fn a_frame_prints_and_types_like_pandas() {
    let out = run(r#"
df = pd.DataFrame({"g": ["a", "b", "a", "c"], "x": [1, 2, 3, 4], "y": [0.5, 1.25, None, 3.0]})
print(df)
print(df.dtypes)
print(df["x"])
print(len(df), df.shape, list(df.columns))
"#);
    assert_eq!(
        out,
        lines(
            "
   g  x     y
0  a  1  0.50
1  b  2  1.25
2  a  3   NaN
3  c  4  3.00
g     object
x      int64
y    float64
dtype: object
0    1
1    2
2    3
3    4
Name: x, dtype: int64
4 (4, 3) ['g', 'x', 'y']
"
        )
    );
}

#[test]
fn reductions_use_numpys_order_of_operations() {
    let out = run(r#"
df = pd.DataFrame({"x": [1, 2, 3, 4], "y": [0.5, 1.25, None, 3.0]})
print(df["y"].mean(), df["y"].sum(), df["x"].std())
print(pd.Series([0.1, 0.2, 0.3]).sum())
p = pd.Series([10, 20, 30, 40, 51])
print(p.quantile(0.3), p.median())
"#);
    assert_eq!(
        out,
        "1.5833333333333333 4.75 1.2909944487358056\n0.6000000000000001\n22.0 30.0\n"
    );
}

#[test]
fn masks_sorting_loc_and_iloc_select_rows() {
    let out = run(r#"
df = pd.DataFrame({"g": ["a", "b", "a", "c"], "x": [1, 2, 3, 4], "y": [0.5, 1.25, None, 3.0]})
print(df[df["x"] > 1])
print(df.sort_values("y", ascending=False))
print(df.loc[1, "x"], df.iloc[2]["g"])
print(df.head(2))
"#);
    assert_eq!(
        out,
        lines(
            "
   g  x     y
1  b  2  1.25
2  a  3   NaN
3  c  4  3.00
   g  x     y
3  c  4  3.00
1  b  2  1.25
0  a  1  0.50
2  a  3   NaN
2 a
   g  x     y
0  a  1  0.50
1  b  2  1.25
"
        )
    );
}

#[test]
fn groupby_aggregates_per_group() {
    let out = run(r#"
df = pd.DataFrame({"g": ["a", "b", "a", "c"], "x": [1, 2, 3, 4], "y": [0.5, 1.25, None, 3.0]})
print(df.groupby("g").sum())
print(df.groupby("g")["x"].mean())
print(df.groupby("g", as_index=False).agg(n=("x", "count"), m=("y", "mean")))
p = pd.DataFrame({"img": ["i1", "i1", "i2", "i2", "i2"], "cls": ["n", "c", "n", "c", "c"]})
print(p.groupby(["img", "cls"]).size())
for key, sub in p.groupby("img"):
    print(key, len(sub))
"#);
    assert_eq!(
        out,
        lines(
            "
   x     y
g         
a  4  0.50
b  2  1.25
c  4  3.00
g
a    2.0
b    2.0
c    4.0
Name: x, dtype: float64
   g  n     m
0  a  2  0.50
1  b  1  1.25
2  c  1  3.00
img  cls
i1   c      1
     n      1
i2   c      2
     n      1
dtype: int64
i1 2
i2 3
"
        )
    );
}

#[test]
fn groupby_sums_are_kahan_compensated_like_pandas() {
    // Adding ten 0.1 one by one gives 0.9999999999999999; pandas'
    // group_sum (Kahan) gives 1.0, and so does the group mean.
    let out = run(r#"
df = pd.DataFrame({"g": [0] * 10, "x": [0.1] * 10})
s = 0.0
for v in df["x"]:
    s += v
print(df.groupby("g")["x"].sum()[0], df.groupby("g")["x"].mean()[0], s)
"#);
    assert_eq!(out, "1.0 0.1 0.9999999999999999\n");
}

#[test]
fn describe_and_value_counts() {
    let out = run(r#"
df = pd.DataFrame({"g": ["a", "b", "a", "c"], "x": [1, 2, 3, 4], "y": [0.5, 1.25, None, 3.0]})
print(df.describe())
print(df["g"].value_counts())
"#);
    assert_eq!(
        out,
        lines(
            "
              x         y
count  4.000000  3.000000
mean   2.500000  1.583333
std    1.290994  1.282900
min    1.000000  0.500000
25%    1.750000  0.875000
50%    2.500000  1.250000
75%    3.250000  2.125000
max    4.000000  3.000000
g
a    2
b    1
c    1
Name: count, dtype: int64
"
        )
    );
}

#[test]
fn merge_concat_and_pivot_table() {
    let out = run(r#"
left = pd.DataFrame({"k": [1, 2, 3], "a": ["x", "y", "z"]})
right = pd.DataFrame({"k": [2, 3, 4], "a": [0.5, 1.5, 2.5]})
print(pd.merge(left, right, on="k"))
print(left.merge(right, on="k", how="outer"))
print(pd.concat([left, left], ignore_index=True))
p = pd.DataFrame({"img": ["i1", "i1", "i2", "i2", "i2"], "cls": ["n", "c", "n", "c", "c"], "area": [10, 20, 30, 40, 51]})
print(p.pivot_table(values="area", index="img", columns="cls", aggfunc="mean"))
print(p.pivot_table(values="area", index="img", aggfunc="sum"))
print(p.set_index("img"))
"#);
    assert_eq!(
        out,
        lines(
            "
   k a_x  a_y
0  2   y  0.5
1  3   z  1.5
   k  a_x  a_y
0  1    x  NaN
1  2    y  0.5
2  3    z  1.5
3  4  NaN  2.5
   k  a
0  1  x
1  2  y
2  3  z
3  1  x
4  2  y
5  3  z
cls     c     n
img            
i1   20.0  10.0
i2   45.5  30.0
     area
img      
i1     30
i2    121
    cls  area
img          
i1    n    10
i1    c    20
i2    n    30
i2    c    40
i2    c    51
"
        )
    );
}

#[test]
fn long_tables_print_head_and_tail() {
    let out = run("print(pd.DataFrame({\"v\": list(range(100))}))");
    assert_eq!(
        out,
        lines(
            "
     v
0    0
1    1
2    2
3    3
4    4
..  ..
95  95
96  96
97  97
98  98
99  99

[100 rows x 1 columns]
"
        )
    );
}

#[test]
fn csv_reads_types_and_missing_values_and_writes_back() {
    let (out, h) = run_files(
        r#"
csv = pd.read_csv("m.csv")
print(csv)
print(csv.dtypes)
csv.to_csv("out.csv", index=False)
print(csv.to_csv())
"#,
        &[(
            "m.csv",
            "id,name,score,ok\n1,a,0.5,True\n2,,1.5,False\n3,c,,True\n",
        )],
    );
    assert_eq!(
        out,
        lines(
            "
   id name  score     ok
0   1    a    0.5   True
1   2  NaN    1.5  False
2   3    c    NaN   True
id         int64
name      object
score    float64
ok          bool
dtype: object
,id,name,score,ok
0,1,a,0.5,True
1,2,,1.5,False
2,3,c,,True

"
        )
    );
    assert_eq!(
        String::from_utf8_lossy(&h.files["out.csv"]),
        "id,name,score,ok\n1,a,0.5,True\n2,,1.5,False\n3,c,,True\n"
    );
}

#[test]
fn string_methods_and_apply_on_columns() {
    let out = run(r#"
s = pd.Series(["  Ab ", "cd", None])
print(s.str.strip().str.lower())
print(pd.Series([10, 20]).apply(lambda v: v * 2).tolist())
"#);
    assert_eq!(
        out,
        lines("\n0      ab\n1      cd\n2    None\ndtype: object\n[20, 40]\n")
    );
}

#[test]
fn what_the_subset_does_not_model_is_refused() {
    let e = run_err("pd.DataFrame({\"a\": [1]}).apply(len)");
    assert!(e.contains("not in the pandas subset"), "{e}");
    let e =
        run_err("pd.DataFrame({\"g\": [1], \"a\": [1]}).groupby(\"g\").agg([\"sum\", \"mean\"])");
    assert!(e.contains("MultiIndex"), "{e}");
    let e = run_err("pd.DataFrame({\"a\": [1]})[\"b\"]");
    assert!(e.contains("KeyError"), "{e}");
    let e = run_err("pd.read_csv(\"missing.csv\")");
    assert!(e.contains("FileNotFoundError"), "{e}");
}

/// Every script in `tests/conformance_pandas` runs; where pandas' output
/// is stored next to it (`.out`, made with CPython + pandas 2.2) the text
/// must match exactly.
#[test]
fn pandas_conformance_scripts_print_what_pandas_prints() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance_pandas");
    let mut scripts: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/conformance_pandas exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty());
    let mut failures = Vec::new();
    for script in scripts {
        let name = script.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&script).unwrap();
        let m = modules();
        let mut h = PdHost::default();
        let result = match compile(&src, &m) {
            Ok(p) => p
                .run(&mut h, &m, &RunOptions::default())
                .map_err(|e| e.to_string()),
            Err(d) => Err(d
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")),
        };
        if let Err(e) = result {
            failures.push(format!("{name}: {e}"));
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(script.with_extension("out")) else {
            eprintln!(
                "{name}: no .out yet (needs CPython with pandas 2.2) - only run, not compared"
            );
            continue;
        };
        if h.out != expected {
            failures.push(format!("{name}:\n{}", line_diff(&h.out, &expected)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every line that differs (by position), for the conformance runner.
fn line_diff(got: &str, want: &str) -> String {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let mut out = format!("  {} lines, want {}\n", g.len(), w.len());
    for i in 0..g.len().max(w.len()) {
        let (a, b) = (
            g.get(i).copied().unwrap_or("<none>"),
            w.get(i).copied().unwrap_or("<none>"),
        );
        if a != b {
            out += &format!("  {:>4} got:  {a}\n       want: {b}\n", i + 1);
        }
    }
    out
}

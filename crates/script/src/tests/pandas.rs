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
fn a_list_of_labels_reads_and_writes_rows() {
    assert_eq!(
        run(
            "s = pd.Series([1, 2, 3])\nprint(s[pd.Series([0, 2])].tolist(), s[[2, 1]].tolist())\n\
             t = pd.Series([1, 2, 3], index=['a', 'b', 'c'])\n\
             t[['a', 'b']] = pd.Series([9, 8], index=['b', 'a'])\nprint(t.tolist())\n\
             t.loc['c'] = 7\nt.iloc[0] = 0\nt.loc[t > 8] = -1\nprint(t.tolist())\n\
             t[t > 5] = t * 10\nt.iloc[[0, 1]] = [4, 5]\nprint(t.tolist())\n\
             u = t\nu.loc['a'] = 1\nprint(t['a'])"
        ),
        "[1, 3] [3, 2]\n[8, 9, 3]\n[0, -1, 7]\n[4, 5, 70]\n1\n"
    );
    assert_eq!(
        run_err("s = pd.Series([1, 2])\ns[[0, 5]] = 1"),
        "line 3: KeyError: 5"
    );
    assert_eq!(
        run_err("s = pd.Series([1, 2])\ns.iloc[[0, 1]] = [1, 2, 3]"),
        "line 3: ValueError: cannot set using a list-like indexer with a different length than the value"
    );
}

#[test]
fn a_missing_member_is_an_error_where_it_is_read() {
    assert_eq!(
        run(
            "s = pd.Series([1])\ndf = pd.DataFrame({'a': [1]})\ndef has(read):\n    try:\n        read()\n        return True\n    except AttributeError:\n        return False\n\
             print(has(lambda: s.sum), has(lambda: s.nope), has(lambda: df.head), has(lambda: df.a), has(lambda: df.nope))\n\
             print(has(lambda: df.groupby('a').agg), has(lambda: s.values.tolist), has(lambda: df.columns.nope))\n\
             f = s.sum\nprint(f())"
        ),
        "True False True True False\nTrue True False\n1\n"
    );
    assert_eq!(
        run_err("s = pd.Series([1])\nif s.nope:\n    pass"),
        "line 3: AttributeError: 'Series' object has no attribute 'nope'"
    );
}

#[test]
fn a_multi_index_prints_its_names() {
    assert_eq!(
        run(
            "df = pd.DataFrame({'a': ['x', 'y'], 'b': [1, 2], 'c': [3, 4]})\n\
             print(repr(df.set_index(['a', 'b']).index))"
        ),
        "MultiIndex([('x', 1),\n            ('y', 2)],\n           names=['a', 'b'])\n"
    );
}

#[test]
fn values_of_different_kinds_do_not_sort() {
    assert_eq!(
        run_err("pd.Series(['b', 1, None]).sort_values()"),
        "line 2: TypeError: '<' not supported between instances of 'int' and 'str'"
    );
    assert_eq!(
        run_err("pd.DataFrame({'a': [1, 'x']}).sort_values('a')"),
        "line 2: TypeError: '<' not supported between instances of 'str' and 'int'"
    );
    // Missing values sort with anything; numbers of both kinds sort together.
    assert_eq!(
        run("print(pd.Series([2.5, None, 1, True]).sort_values().tolist())"),
        "[1, True, 2.5, None]\n"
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

// ------------------------------------------------------------ edge cases

/// What a script prints, then the error it ends with (`ERR: ...`) or why
/// it does not compile (`COMPILE: ...`); `t.csv` is a small table.
fn outcome(src: &str) -> String {
    let mut m = modules();
    crate::register_scipy(&mut m);
    crate::register_matplotlib(&mut m);
    let p = match compile(src, &m) {
        Ok(p) => p,
        Err(d) => {
            let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
            return format!("COMPILE: {}\n", d.join("; "));
        }
    };
    let mut h = PdHost::default();
    h.files.insert("t.csv".into(), b"a,b\n1,x\n2,y\n".to_vec());
    let r = p.run(&mut h, &m, &RunOptions::default());
    let mut out = h.out;
    if let Err(e) = r {
        out.push_str(&format!("ERR: {e}\n"));
    }
    out
}

/// Every case (pandas imported as `pd`) prints what it should.
fn check_cases(cases: &[(&str, &str)]) {
    let bad: Vec<String> = cases
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome(&format!("import pandas as pd\n{src}"));
            (got != *want).then(|| format!("{src}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

// What pandas 2.2 prints for these (results checked by hand against
// pandas; errors in the subset's own words where it refuses something).
const FRAME_CASES: &[(&str, &str)] = &[
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['x', 'y']]",
        "ERR: line 3: KeyError: \"None of [Index(['x', 'y'], dtype='object')] are in the [columns]\"\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['a', 'y']]",
        "ERR: line 3: KeyError: \"['y'] not in index\"\n",
    ),
    (
        "df = pd.DataFrame([[1, 2], [3, 4]], columns=['a', 'b'])\nprint(df.iloc[0].tolist(), df.iloc[0].dtype)\ndf2 = pd.DataFrame([[1, 2.5], [3, 4.0]], columns=['a', 'b'])\nprint(df2.iloc[0].tolist(), df2.iloc[0].dtype)\ndf3 = pd.DataFrame({'a': [True, False], 'b': [False, False]})\nprint(df3.iloc[0].tolist(), df3.iloc[0].dtype)\ndf4 = pd.DataFrame({'a': [1, 2], 'b': ['x', 'y']})\nprint(df4.iloc[1].tolist(), df4.iloc[1].dtype)",
        "[1, 2] int64\n[1.0, 2.5] float64\n[True, False] bool\n[2, 'y'] object\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]}, index=['x', 'y', 'z'])",
        "ERR: line 2: ValueError: Length of values (2) does not match length of index (3)\n",
    ),
    (
        "pd.concat([pd.DataFrame({'a': [1]}), 5])",
        "ERR: line 2: TypeError: cannot concatenate object of type 'int'; only Series and DataFrame objs are valid\n",
    ),
    (
        "import re\npd.concat([pd.DataFrame({'a': [1]}), re.compile('a')])",
        "ERR: line 3: TypeError: cannot concatenate object of type 're.Pattern'; only Series and DataFrame objs are valid\n",
    ),
    (
        "s = pd.Series([1, 2])\ndf = pd.DataFrame({'a': [3]})\nr = pd.concat([df, s])\nprint(r.shape, list(r.columns))",
        "(3, 2) ['a', 0]\n",
    ),
    (
        "a = pd.DataFrame({'x': [1], 'f': [True]})\nb = pd.DataFrame({'y': [2]})\nr = pd.concat([a, b])\nprint(r['x'].tolist(), r['y'].tolist(), r['f'].tolist(), r['x'].dtype, r['f'].dtype)",
        "[1.0, nan] [nan, 2.0] [True, nan] float64 object\n",
    ),
    (
        "a = pd.DataFrame({'x': [1]}).set_index('x')\nb = pd.DataFrame({'y': [2]}).set_index('y')\nr = pd.concat([a, b])\nprint(r.index.name, list(r.index))",
        "None [1, 2]\n",
    ),
    (
        "l = pd.DataFrame({'k': [1, 2], 'v': [1.5, 2.5]})\nr = pd.DataFrame({'k': [2, 3], 'w': [7, 8]})\nm = pd.merge(l, r, on='k', how='outer')\nprint(m['k'].tolist(), m['v'].tolist(), m['w'].tolist())\nm = pd.merge(l, r, on='k', how='right')\nprint(m['k'].tolist(), m['v'].tolist(), m['w'].tolist())\nm = pd.merge(l, r, how='inner')\nprint(m['k'].tolist())\nm = l.merge(r, left_on='k', right_on='k')\nprint(m.shape)",
        "[1, 2, 3] [1.5, 2.5, nan] [nan, 7.0, 8.0]\n[2, 3] [2.5, nan] [7, 8]\n[2]\n(1, 3)\n",
    ),
    (
        "l = pd.DataFrame({'k': [1.0, 2.0], 'v': [1, 2]})\nr = pd.DataFrame({'k': [2, 3], 'v': [7, 8]})\nm = pd.merge(l, r, on='k', how='outer')\nprint(m['k'].tolist(), list(m.columns))\nm = pd.merge(l, r, left_on='v', right_on='k')\nprint(list(m.columns))",
        "[1.0, 2.0, 3.0] ['k', 'v_x', 'v_y']\n['k_x', 'v_x', 'k_y', 'v_y']\n",
    ),
    (
        "df = pd.DataFrame()\nprint(list(df.columns), df.shape, df.empty)",
        "[] (0, 0) True\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.foo = 1",
        "ERR: line 3: AttributeError: 'DataFrame' object has no attribute 'foo' and no __dict__ for setting new attributes\n",
    ),
    (
        "df = pd.DataFrame({('a', 'b'): [1, 2], 'c': [3, 4]})\nprint(df[('a', 'b')].tolist())",
        "[1, 2]\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[df['a'] > 1] = 0\nprint(df['a'].tolist(), df['b'].tolist())\ndf[df['a'] > -1] = [1, 2]",
        "[1, 0] [3, 0]\nERR: line 5: ValueError: df[rows] = ... takes one value here - use df.loc[rows, column] = ...\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['c', 'd']] = [[5, 6], [7, 8]]\nprint(df['c'].tolist(), df['d'].tolist())",
        "[5, 7] [6, 8]\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['c', 'd']] = [1, 2, 3]",
        "ERR: line 3: ValueError: Columns must be same length as key\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['c', 'd', 'e']] = df[['a', 'b']]",
        "ERR: line 3: ValueError: Columns must be same length as key\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf[['c', 'd']] = df['a']\nprint(df['c'].tolist(), df['d'].tolist())",
        "[1, 2] [1, 2]\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf['c'] = df[['a', 'b']]",
        "ERR: line 3: ValueError: Cannot set a DataFrame with multiple columns to the single column\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf + df",
        "ERR: line 3: TypeError: arithmetic between two tables is not in the pandas subset - compute per column\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf + df['a']",
        "ERR: line 3: TypeError: arithmetic between two tables is not in the pandas subset - compute per column\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\nprint(df is df, df is not None)",
        "True True\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf[[True]]",
        "ERR: line 3: ValueError: Boolean index has wrong length: 1 instead of 2\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]}, index=['x', 'y'])\nprint(df.drop('x').shape, df.drop(index=['x', 'y']).shape, df.drop(columns='a').shape)",
        "(1, 1) (0, 1) (2, 0)\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.rename(columns=['b'])",
        "ERR: line 3: TypeError: rename(columns=...) takes a dict here\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.rename(index=['b'])",
        "ERR: line 3: TypeError: rename(index=...) takes a dict here\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.rename({'a': 'b'})",
        "ERR: line 3: TypeError: rename() takes columns= or index= here\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\nprint(list(df.rename(index={0: 'z'}).index))",
        "['z', 1]\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, None], 'b': [1, 2]})\ndf.dropna(axis=1, subset=['a'])",
        "ERR: line 3: ValueError: dropna(axis=1, subset=...) is not offered in internal scripts\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, None], 'b': [1, 2]})\nprint(df.dropna(axis=1).shape, df.dropna(axis='columns', how='all').shape)\ndf.dropna(axis=5)",
        "(2, 1) (2, 2)\nERR: line 4: ValueError: No axis named 5 for object type DataFrame\n",
    ),
    (
        "df = pd.DataFrame({'a': [1.0, None]})\nprint(df.fillna(0)['a'].tolist(), df.fillna(0)['a'].dtype)",
        "[1.0, 0.0] float64\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.assign(5)",
        "ERR: line 3: TypeError: assign() takes only keyword arguments\n",
    ),
    (
        "df = pd.DataFrame({'a': ['x', 'y']})\nprint(df.describe())",
        "        a\ncount   2\nunique  2\ntop     x\nfreq    1\n",
    ),
    (
        "df = pd.DataFrame({'a': ['x', 'y']})\ndf.mean()",
        "ERR: line 3: TypeError: Could not convert column 'a' to numeric (use numeric_only=True)\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 1], 'b': [2, 2]})\ndf.drop_duplicates(keep='middle')",
        "ERR: line 3: ValueError: keep must be either \"first\", \"last\" or False\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.to_string(index=False)",
        "ERR: line 3: ValueError: to_string(index=False) is not in the pandas subset\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2, 3]})\nprint(df.loc[0:1, 'a'].tolist(), df.loc[:1].shape, df.loc[1:].shape)",
        "[1, 2] (2, 1) (2, 1)\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2, 3]}, index=['x', 'y', 'z'])\nprint(df.loc['x':'y'].shape, df.loc[:'y'].shape, df.loc['y':].shape, df.loc['x'::2].shape)\ndf.loc['x':'z':0]",
        "(2, 1) (2, 1) (2, 1) (2, 1)\nERR: line 4: ValueError: a slice of labels takes a step of 1 or more here\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2, 3]}, index=['x', 'y', 'z'])\ndf.loc['q':'z']",
        "ERR: line 3: KeyError: 'q'\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf.loc[[0, 1], 'a'] = [5, 6, 7]",
        "ERR: line 3: ValueError: Must have equal len keys and value when setting with an iterable\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\ndf.loc[[0, 1], 'a'] = pd.Series([9, 8], index=[1, 0])\nprint(df['a'].tolist())\ndf.loc[[0, 1], 'b'] = pd.Series([9], index=[5])\nprint(df['b'].tolist())",
        "[8, 9]\n[nan, nan]\n",
    ),
    ("df = pd.DataFrame({'a': [1, 2]})\ndf.sum(axis='rows')", ""),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.sum(axis='diagonal')",
        "ERR: line 3: ValueError: No axis named diagonal for object type DataFrame\n",
    ),
];
const SERIES_CASES: &[(&str, &str)] = &[
    (
        "s = pd.Series([1, 2, 3])\nt = s + s.values\nprint(t.tolist(), type(s.values).__name__)",
        "[2, 4, 6] ndarray\n",
    ),
    (
        "s = pd.Series([1.0, None, 3.0])\nb = pd.Series([True, True, False])\nprint((s & b).tolist() if False else 'skip')\nprint((pd.Series([1, None]) / 2).tolist(), (pd.Series([1, 0, -1]) / 0).tolist())\nprint((pd.Series([1, 0, -1]) // 0).tolist(), (pd.Series([1, 0]) % 0).tolist())\nprint((pd.Series([1.5, 2.0]) + 1).tolist(), (pd.Series([1, 2]) + 0.5).tolist(), (pd.Series([2, 4]) / pd.Series([1, 2])).tolist())",
        "skip\n[0.5, nan] [inf, nan, -inf]\n[inf, nan, -inf] [nan, nan]\n[2.5, 3.0] [1.5, 2.5] [2.0, 2.0]\n",
    ),
    (
        "s = pd.Series([1, 2, 3])\nprint((s != 2).tolist(), (s != pd.Series([1, 0, 3])).tolist(), (pd.Series(['a', 'b']) != 'a').tolist())\nprint((pd.Series(['a', 'b']) < 'b').tolist(), (pd.Series([1, None]) == None).tolist())",
        "[True, False, True] [False, True, False] [False, True]\n[True, False] [False, False]\n",
    ),
    (
        "pd.Series([1, 'a']).max()",
        "ERR: line 2: TypeError: '>' not supported between instances of 'str' and 'int'\n",
    ),
    (
        "print(pd.Series([3.0, None, 1.0]).max(), pd.Series(['b', 'a', None]).min(), pd.Series([float('nan')]).max())",
        "3.0 a nan\n",
    ),
    (
        "s = pd.Series([1.0, None, 3.0])\nprint(s.fillna(0).tolist(), s.fillna(0).dtype, s.dropna().tolist())",
        "[1.0, 0.0, 3.0] float64 [1.0, 3.0]\n",
    ),
    (
        "s = pd.Series([1, 2, 3], index=['a', 'b', 'c'])\nm = pd.Series([True, False, True], index=['c', 'b', 'a'])\nprint(s[m].tolist())\nm2 = pd.Series([True], index=['z'])\ns[m2]",
        "[1, 3]\nERR: line 6: Exception: Unalignable boolean Series provided as indexer (index of the boolean Series and of the indexed object do not match).\n",
    ),
    (
        "print(pd.Series([1.0]).var(), pd.Series([]).var(), pd.Series([1, 2]).std(ddof=0))",
        "nan nan 0.5\n",
    ),
    (
        "pd.Series([1]).astype(list)",
        "ERR: line 2: TypeError: data type 'list' not understood\n",
    ),
    (
        "pd.Series([[1]]).astype(int)",
        "ERR: line 2: TypeError: int() argument must be a string or a number, not 'list'\n",
    ),
    (
        "pd.Series([None]).astype(int)",
        "ERR: line 2: ValueError: Cannot convert non-finite values (NA or inf) to integer\n",
    ),
    (
        "pd.Series(['x']).astype(float)",
        "ERR: line 2: ValueError: could not convert string to float: 'x'\n",
    ),
    (
        "s = pd.Series([1, 2, 3], index=['a', 'b', 'c'])\nprint(s[['a', 'c']].tolist(), s[pd.Series(['b'])].tolist())",
        "[1, 3] [2]\n",
    ),
    (
        "s = pd.Series([1, 2])\ndf = pd.DataFrame({'a': [1, 2]})\ns + df",
        "ERR: line 4: TypeError: arithmetic between two tables is not in the pandas subset - compute per column\n",
    ),
    (
        "s = pd.Series([1, 2])\nprint(s is s, s is not None)",
        "True True\n",
    ),
    (
        "s = pd.Series([1.0, None, 3.0])\nprint(s.map(lambda x: x * 2, na_action='ignore').tolist(), s.apply(str).tolist(), pd.Series(['a', 'b']).map({'a': 1}).tolist())",
        "[2.0, nan, 6.0] ['1.0', 'nan', '3.0'] [1.0, nan]\n",
    ),
    (
        "print(pd.Series([1, 2]).to_frame().shape, list(pd.Series([1, 2]).to_frame().columns), list(pd.Series([1], name='n').to_frame().columns), list(pd.Series([1]).to_frame('z').columns))",
        "(2, 1) [0] ['n'] ['z']\n",
    ),
    (
        "s = pd.Series([1, 2, 3], name='v')\nprint(s.agg(['sum', lambda x: x.max() * 10]).tolist(), s.agg('mean'))",
        "[6, 30] 2.0\n",
    ),
    (
        "pd.Series([2, None, 1]).sort_values(na_position='middle')",
        "ERR: line 2: ValueError: invalid na_position: middle\n",
    ),
    (
        "s = pd.Series([2, None, 1, None])\nprint(s.sort_values(na_position='first').tolist(), s.sort_values().tolist())",
        "[nan, nan, 1.0, 2.0] [1.0, 2.0, nan, nan]\n",
    ),
    (
        "pd.Series([1, 2]).rank(method='best')",
        "ERR: line 2: ValueError: invalid method 'best'\n",
    ),
    (
        "s = pd.Series([3, 1, 3, 2])\nprint(s.rank(method='dense').tolist(), s.rank(method='dense', pct=True).tolist(), s.rank(method='first').tolist(), s.rank(method='min').tolist(), s.rank(method='max').tolist(), s.rank(pct=True).tolist())",
        "[3.0, 1.0, 3.0, 2.0] [1.0, 0.3333333333333333, 1.0, 0.6666666666666666] [3.0, 1.0, 4.0, 2.0] [3.0, 1.0, 3.0, 2.0] [4.0, 1.0, 4.0, 2.0] [0.875, 0.25, 0.875, 0.5]\n",
    ),
    (
        "print(pd.Series([1, 2, 3, 4]).describe().tolist())",
        "[4.0, 2.5, 1.2909944487358056, 1.0, 1.75, 2.5, 3.25, 4.0]\n",
    ),
    (
        "print(pd.Series([1, 2]).is_unique, pd.Series([1, 1]).is_unique)",
        "True False\n",
    ),
];
const GROUPBY_CASES: &[(&str, &str)] = &[
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\ndf.groupby(df['g'])",
        "ERR: line 3: TypeError: groupby by a Series is not in the pandas subset - group by column names\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1.0, None, 3.0], 's': ['p', 'q', 'r']})\nprint(df.groupby('g')['x'].sum().tolist(), df.groupby('g')['s'].sum().tolist(), df.groupby('g')['x'].var().tolist())",
        "[4.0, 0.0] ['pr', 'q'] [2.0, nan]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b'], 'x': [1, 2]})\ne = df[df['x'] > 5]\ngb = e.groupby('g')['x']\nprint(gb.count().tolist(), gb.sum().tolist(), gb.mean().tolist(), gb.sum().dtype, gb.count().dtype, gb.mean().dtype)",
        "[] [] [] int64 int64 float64\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1.0, 2.0, 3.0]})\nprint(df.groupby('g')['x'].max().tolist(), df.groupby('g')['x'].first().dtype)",
        "[3.0, 2.0] float64\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\ndef rng(s):\n    return s.max() - s.min()\nr = df.groupby('g')['x'].agg(['sum', rng, lambda s: s.min()])\nprint(list(r.columns), r['rng'].tolist(), r['<lambda>'].tolist())",
        "['sum', 'rng', '<lambda>'] [2, 0] [1, 2]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\nprint(df.groupby('g').size().tolist(), df.groupby('g')['x'].size().tolist(), df.groupby('g').agg('size').tolist() if False else '')",
        "[2, 1] [2, 1] \n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\ndf.groupby('g').agg({'x': ['sum', 'mean']})",
        "ERR: line 3: TypeError: a list of functions per column needs MultiIndex columns, which are not in the pandas subset - use named aggregation\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3], 'y': [4, 5, 6]})\nprint(df.groupby('g')[('x', 'y')].sum().shape, df.groupby('g').x.sum().tolist())",
        "(2, 2) [4, 2]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\ndf.groupby('g')['x'].transform(lambda s: s.head(1))",
        "ERR: line 3: ValueError: transform: the function must return one value or one per row of the group\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\nprint(df.groupby('g')['x'].transform('sum').tolist(), df.groupby('g')['x'].transform(lambda s: s - s.mean()).tolist())",
        "[4, 2, 4] [-1.0, 0.0, 1.0]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'x': [1, 2, 3]})\nprint(df.groupby('g')['x'].std(ddof=0).tolist(), df.groupby('g')['x'].var(ddof=1).tolist())",
        "[1.0, 0.0] [2.0, nan]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3]})\nprint(df.groupby(['g', 'h']).get_group(('a', 2))['x'].tolist(), df.groupby(['g']).get_group(('a',))['x'].tolist(), df.groupby('g').get_group('b')['x'].tolist())",
        "[3] [1, 3] [2]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3], 'y': [1, 1, 1]})\ndf.pivot_table(index='g', columns=['h', 'y'], values='x')",
        "ERR: line 3: TypeError: several columns= keys need MultiIndex columns, which are not in the pandas subset\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3]})\np = df.pivot_table(index='g', aggfunc='sum')\nprint(list(p.columns), p['x'].tolist())",
        "['h', 'x'] [4, 2]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3]})\ndf.pivot_table(index='g', values='x', aggfunc=['sum', 'mean'])",
        "ERR: line 3: TypeError: pivot_table: one aggfunc only in internal scripts\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3], 'y': [4, 5, 6]})\ndf.pivot_table(index='g', columns='h', values=['x', 'y'])",
        "ERR: line 3: TypeError: several values= with columns= need MultiIndex columns, which are not in the pandas subset\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1.0, 2.0, 3.0]})\np = df.pivot_table(index='g', columns='h', values='x', aggfunc='sum', fill_value=0)\nprint(p[1].tolist(), p[2].tolist(), p[2].dtype)",
        "[1.0, 2.0] [3.0, 0.0] float64\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b', 'a'], 'h': [1, 1, 2], 'x': [1, 2, 3]})\ndf.pivot_table(columns='h', values='x')\n",
        "ERR: line 3: ValueError: pivot_table needs index= in internal scripts\n",
    ),
];
const MORE_CASES: &[(&str, &str)] = &[
    (
        "s = pd.Series([1, 2])\nprint(pd.Series(s).tolist(), pd.Series(s, name='n').name, pd.Series().tolist(), pd.Series(5, index=['a', 'b']).tolist(), pd.Series(7).tolist())",
        "[1, 2] n [] [5, 5] [7]\n",
    ),
    (
        "print(pd.Series([1, 2], dtype='float').tolist(), pd.Series(['1', '2'], dtype='str').tolist(), pd.Series([1, 2], dtype=float).dtype)",
        "[1.0, 2.0] ['1', '2'] float64\n",
    ),
    (
        "pd.merge([1], pd.DataFrame())",
        "ERR: line 2: TypeError: Can only merge Series or DataFrame objects\n",
    ),
    (
        "pd.pivot_table([1], index='a')",
        "ERR: line 2: TypeError: pivot_table needs a DataFrame\n",
    ),
    (
        "print(pd.to_numeric(pd.Series(['1', None, 2.5])).tolist(), pd.to_numeric('3'), pd.to_numeric(None) if False else '')",
        "[1.0, nan, 2.5] 3 \n",
    ),
    (
        "import pandas.api.types as t\nprint(t.is_numeric_dtype('int'), t.is_float_dtype('float32'), t.is_bool_dtype('bool'), t.is_string_dtype('object'), t.is_integer_dtype(5), t.is_numeric_dtype(pd.Series([1.5])))",
        "True True True True False True\n",
    ),
    (
        "df = pd.read_csv('t.csv', sep='\\\\t')\nprint(df.shape)",
        "(2, 1)\n",
    ),
    (
        "pd.read_csv('t.csv', sep=';;')",
        "ERR: line 2: ValueError: sep must be one character in internal scripts, not ';;'\n",
    ),
    (
        "df = pd.read_csv('t.csv', index_col=False)\nprint(df.shape, list(df.index))",
        "(2, 2) [0, 1]\n",
    ),
    (
        "df = pd.DataFrame({'a': [1.5]})\ndf.to_csv('o.csv', sep='::')",
        "ERR: line 3: TypeError: \"delimiter\" must be a 1-character string, not '::'\n",
    ),
    (
        "df = pd.DataFrame({'a': [1.5]})\ndf.to_csv('o.csv', float_format=3)",
        "ERR: line 3: TypeError: float_format must be a format text like '%.3f' in internal scripts\n",
    ),
    (
        "print(pd.Series([1, 2]).to_csv(), pd.Series([1], name='v').to_csv(index=False))",
        ",0\n0,1\n1,2\n v\n1\n\n",
    ),
    (
        "print(pd.DataFrame({'a': [1.25, None], 'b': ['x', 'y']}).to_csv(float_format='%.1f', na_rep='-', index=False))",
        "a,b\n1.2,x\n-,y\n\n",
    ),
    (
        "s = pd.Series([1, 2])\nprint(s.str.upper().tolist() if False else '')\ns.str.upper()",
        "\nERR: line 4: AttributeError: Can only use .str accessor with string values!\n",
    ),
    (
        "s = pd.Series(['a_b_c', None, 'd'])\nprint(s.str.split('_', n=1).tolist(), s.str.split().tolist(), s.str.split('_').str[0].tolist(), s.str.len().tolist())",
        "[['a', 'b_c'], None, ['d']] [['a_b_c'], None, ['d']] ['a', None, 'd'] [5.0, nan, 1.0]\n",
    ),
    (
        "pd.Series(['a b']).str.split(expand=True)",
        "ERR: line 2: ValueError: str.split(expand=True) is not in the pandas subset - pick the parts: .str.split(\"_\").str[0]\n",
    ),
    (
        "s = pd.Series(['ab', None, 5], dtype='object')\nprint(s.str.upper().tolist(), s.str[0].tolist(), s.str.contains('a', na=False).tolist())",
        "['AB', None, nan] ['a', None, nan] [True, False, False]\n",
    ),
    (
        "s = pd.Series(['ab', 'cd'])\ns.str.nope()",
        "ERR: line 3: AttributeError: 'StringMethods' object has no attribute 'nope' (not in the pandas subset of internal scripts)\n",
    ),
    (
        "i = pd.DataFrame({'a': [1, 2]}, index=['x', 'y']).index\nprint(i[0], i[-1], repr(i), i.dtype)\ni[5]",
        "x y Index(['x', 'y'], dtype='object') object\nERR: line 4: IndexError: index 5 is out of bounds for axis 0 with size 2\n",
    ),
    (
        "i = pd.DataFrame({'a': [1, 2]}, index=['x', 'y']).index\ni['x']",
        "ERR: line 3: IndexError: only integers are valid indices of an Index here\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]}).set_index('a')\nprint(repr(df.index), repr(pd.DataFrame({'a': [1]}).index), pd.DataFrame({'a': [1]}).index.dtype)",
        "Index([1, 2], dtype='int64', name='a') RangeIndex(start=0, stop=1, step=1) int64\n",
    ),
    (
        "s = pd.Series([10, 20, 30])\nprint(s[True] if False else '', s.iloc[1], s.loc[2])",
        " 20 30\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [True, False], 'c': ['x', 'y']})\ndf.loc[0, 'a'] = 2.5\ndf.loc[1, 'b'] = 'z'\ndf.loc[0, 'c'] = 5\nprint(df['a'].tolist(), df['a'].dtype, df['b'].tolist(), df['b'].dtype, df['c'].tolist())",
        "[2.5, 2.0] float64 [True, 'z'] object [5, 'y']\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf['b'] = True\ndf['c'] = None\nprint(df['b'].tolist(), df['c'].tolist(), df['b'].dtype)",
        "[True, True] [None, None] bool\n",
    ),
    (
        "df = pd.DataFrame({'a': [3, 1, 2], 'b': [True, False, True]})\nprint(df.sort_values('a').index.tolist() if False else list(df.sort_values('a').index), df.reindex([2, 5])['b'].tolist() if False else '')",
        "[1, 2, 0] \n",
    ),
    (
        "s = pd.Series([1, 2, 3])\ns[s > 1] = pd.Series([20, 30], index=[1, 2])\nprint(s.tolist())\ns[s > 1] = [1, 2, 3, 4]\n",
        "[1, 20, 30]\nERR: line 5: ValueError: cannot set using a list-like indexer with a different length than the value\n",
    ),
];
const EDGE_CASES: &[(&str, &str)] = &[
    (
        "print(pd.Series([0.1] * 20).sum(), pd.Series([1.5] * 300).sum(), pd.Series([1.0] * 129).sum())",
        "2.0000000000000004 450.0 129.0\n",
    ),
    (
        "print(pd.Series([], dtype='object').sum(), pd.Series(['a', 'b']).sum(), pd.Series(['a', None]).sum())",
        "0 ab a\n",
    ),
    (
        "print(pd.Series(['1.5', 2]).astype(float).tolist(), pd.Series([1.9, True, '3']).astype(int).tolist(), pd.Series([1.0, float('nan')]).astype(str).tolist(), pd.Series([1, 2]).astype('object').tolist())",
        "[1.5, 2.0] [1, 1, 3] ['1.0', 'nan'] [1, 2]\n",
    ),
    (
        "print(pd.Series(['a', 'a', 'b']).describe().tolist())",
        "[3, 2, 'a', 2]\n",
    ),
    (
        "df = pd.DataFrame({'g': ['a', 'b'], 'h': [1, 2], 'x': [3, 4]}).set_index(['g', 'h'])\nprint(df.reset_index().shape, list(df.reset_index().columns))",
        "(2, 3) ['g', 'h', 'x']\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]})\nprint(df[df.columns].shape, df[df.columns[1:]].shape if False else '')",
        "(2, 2) \n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2, 3]}, index=['x', 'y', 'z'])\nprint(df.loc[df.index].shape, df.loc[df['a'].values > 1].shape if False else '')",
        "(3, 1) \n",
    ),
    (
        "df = pd.DataFrame({'a': [1.0, None], 'b': [None, 2.0]})\nprint(df.min().tolist(), df.max(axis=1).tolist(), df.count().tolist())\n",
        "[1.0, 2.0] [1.0, 2.0] [1, 1]\n",
    ),
];

#[test]
fn frame_edge_cases_and_refusals() {
    check_cases(FRAME_CASES);
}

#[test]
fn series_edge_cases_and_refusals() {
    check_cases(SERIES_CASES);
}

#[test]
fn groupby_and_pivot_edge_cases_and_refusals() {
    check_cases(GROUPBY_CASES);
}

#[test]
fn io_strings_index_and_dtype_edge_cases() {
    check_cases(MORE_CASES);
    check_cases(EDGE_CASES);
}

/// numpy's array text, floats in scientific notation, wide tables wrapped
/// into blocks of columns at 80 characters and long ones cut to their first
/// and last rows and columns - as pandas prints them.
const FORMAT_CASES: &[(&str, &str)] = &[
    (
        "s = pd.Series([True, False])\nprint(repr(s.values), s.values, s.values.dtype, s.values.shape, s.values.size)\nf = pd.Series([1.5, float('inf'), float('nan')])\nprint(repr(f.values), f.values)\nprint(repr(pd.Series([1.5, -float('inf')]).values), repr(pd.Series(['a', None, float('nan')]).values))",
        "array([ True, False]) [ True False] bool (2,) 2\narray([1.5, inf, nan]) [1.5 inf nan]\narray([ 1.5, -inf]) array(['a', None, nan], dtype=object)\n",
    ),
    (
        "print(pd.Series([1e-10, 1.0, float('nan'), float('inf'), -float('inf')]))",
        "0    1.000000e-10\n1    1.000000e+00\n2             NaN\n3             inf\n4            -inf\ndtype: float64\n",
    ),
    (
        "df = pd.DataFrame({f'column_number_{i}': [i * 1000, i] for i in range(10)})\nprint(df)",
        "   column_number_0  column_number_1  column_number_2  column_number_3  \\\n0                0             1000             2000             3000   \n1                0                1                2                3   \n\n   column_number_4  column_number_5  column_number_6  column_number_7  \\\n0             4000             5000             6000             7000   \n1                4                5                6                7   \n\n   column_number_8  column_number_9  \n0             8000             9000  \n1                8                9  \n",
    ),
    (
        "df = pd.DataFrame({f'c{i}': [i] for i in range(25)})\nprint(df)",
        "   c0  c1  c2  c3  c4  c5  c6  c7  c8  c9  ...  c15  c16  c17  c18  c19  c20  \\\n0   0   1   2   3   4   5   6   7   8   9  ...   15   16   17   18   19   20   \n\n   c21  c22  c23  c24  \n0   21   22   23   24  \n\n[1 rows x 25 columns]\n",
    ),
    (
        "df = pd.DataFrame({f'c{i}': list(range(70)) for i in range(25)})\nprint(df)",
        "    c0  c1  c2  c3  c4  c5  c6  c7  c8  c9  ...  c15  c16  c17  c18  c19  c20  \\\n0    0   0   0   0   0   0   0   0   0   0  ...    0    0    0    0    0    0   \n1    1   1   1   1   1   1   1   1   1   1  ...    1    1    1    1    1    1   \n2    2   2   2   2   2   2   2   2   2   2  ...    2    2    2    2    2    2   \n3    3   3   3   3   3   3   3   3   3   3  ...    3    3    3    3    3    3   \n4    4   4   4   4   4   4   4   4   4   4  ...    4    4    4    4    4    4   \n..  ..  ..  ..  ..  ..  ..  ..  ..  ..  ..  ...  ...  ...  ...  ...  ...  ...   \n65  65  65  65  65  65  65  65  65  65  65  ...   65   65   65   65   65   65   \n66  66  66  66  66  66  66  66  66  66  66  ...   66   66   66   66   66   66   \n67  67  67  67  67  67  67  67  67  67  67  ...   67   67   67   67   67   67   \n68  68  68  68  68  68  68  68  68  68  68  ...   68   68   68   68   68   68   \n69  69  69  69  69  69  69  69  69  69  69  ...   69   69   69   69   69   69   \n\n    c21  c22  c23  c24  \n0     0    0    0    0  \n1     1    1    1    1  \n2     2    2    2    2  \n3     3    3    3    3  \n4     4    4    4    4  \n..  ...  ...  ...  ...  \n65   65   65   65   65  \n66   66   66   66   66  \n67   67   67   67   67  \n68   68   68   68   68  \n69   69   69   69   69  \n\n[70 rows x 25 columns]\n",
    ),
    (
        "s = pd.Series(list(range(70)), name='v')\nprint(s)",
        "0      0\n1      1\n2      2\n3      3\n4      4\n      ..\n65    65\n66    66\n67    67\n68    68\n69    69\nName: v, Length: 70, dtype: int64\n",
    ),
    (
        "print(pd.Series([1.5, None, 'x']))\nprint(pd.Series(['a', None]))\nprint(pd.DataFrame({'a': [None, 1.5]}, index=[float('nan'), 1.0]).index)",
        "0     1.5\n1    None\n2       x\ndtype: object\n0       a\n1    None\ndtype: object\nIndex([nan, 1.0], dtype='float64')\n",
    ),
    (
        "print(pd.Series([0.000001, 2.5]))\nprint(pd.Series([123456789.123, 1.5]))\n",
        "0    0.000001\n1    2.500000\ndtype: float64\n0    1.234568e+08\n1    1.500000e+00\ndtype: float64\n",
    ),
];

#[test]
fn wide_long_and_scientific_tables_print_like_pandas() {
    check_cases(FORMAT_CASES);
}

/// Labels found by an equal float, columns widened by what is put in them,
/// missing values after aligning (merge, map, concat) and `reset_index`.
const ALIGN_CASES: &[(&str, &str)] = &[
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': [3, 4]}, index=[0, 1])\nprint(df.loc[0:1].shape, repr(df.index))",
        "(2, 2) Index([0, 1], dtype='int64')\n",
    ),
    (
        "a = pd.Series([True, False], index=['x', 'y'])\nb = pd.Series([1], index=['x'])\nprint(pd.concat([a, a]).tolist(), pd.concat([a, a]).dtype)\ndf = pd.DataFrame({'k': ['x', 'z']})\ndf['f'] = df['k'].map({'x': True})\nprint(df['f'].tolist())",
        "[True, False, True, False] bool\n[True, nan]\n",
    ),
    (
        "l = pd.DataFrame({'k': [1, 2], 'f': [True, False]})\nr = pd.DataFrame({'k': [1], 'w': [2]})\nm = pd.merge(l, r, on='k', how='left')\nprint(m['w'].tolist(), m['f'].tolist())\nm = pd.merge(r, l, on='k', how='right')\nprint(m['w'].tolist(), m['f'].tolist())",
        "[2.0, nan] [True, False]\n[2.0, nan] [True, False]\n",
    ),
    (
        "print(pd.concat([pd.Series([1, 2]), pd.Series([True])]).tolist(), pd.concat([pd.Series([1.5]), pd.Series([2.5])]).tolist(), pd.concat([pd.Series([True]), pd.Series([False])]).dtype)",
        "[1, 2, True] [1.5, 2.5] bool\n",
    ),
    (
        "s = pd.Series([1, 'a', 2.5, None])\nprint(pd.to_numeric(s, errors='coerce').tolist())\npd.to_numeric(s)",
        "[1.0, nan, 2.5, nan]\nERR: line 4: ValueError: Unable to parse string \"a\" at position 1\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2]})\ndf.loc[0, 'a'] = 'x'\nprint(df['a'].tolist(), df['a'].dtype)\ndf2 = pd.DataFrame({'b': [True, False]})\ndf2.loc[0, 'b'] = 1.5\nprint(df2['b'].tolist(), df2['b'].dtype)",
        "['x', 2] object\n[1.5, False] object\n",
    ),
    (
        "df = pd.DataFrame({'a': [1, 2], 'b': ['x', 'y']})\nr = df.reset_index()\nprint(list(r.columns), list(df.set_index(['a', 'b']).reset_index().columns))",
        "['index', 'a', 'b'] ['a', 'b']\n",
    ),
    (
        "s = pd.Series([None, None])\nprint(s.str.upper().tolist())",
        "[None, None]\n",
    ),
    (
        "df = pd.DataFrame({'a': [None, 1.5, 2.0], 'b': ['x', None, 'z']})\nprint(df.isna().sum().tolist(), df.notna()['b'].tolist(), df.fillna(0)['b'].tolist())\n",
        "[1, 1] [True, False, True] ['x', 0, 'z']\n",
    ),
];

#[test]
fn aligned_and_widened_columns_take_pandas_dtypes() {
    check_cases(ALIGN_CASES);
}

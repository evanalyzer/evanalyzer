//! # members tests
//!
//! The editor's list of methods and attributes against the engine: each
//! listed one is used on a real object, and each name found in the engine's
//! source is tried for one that the list forgot.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    Host, Modules, NativeError, RunOptions, ScriptType, StdlibOptions, TypeMember, compile,
    register_matplotlib, register_pandas, register_stdlib, type_members,
};
use std::any::Any;
use std::collections::BTreeSet;

#[derive(Default)]
struct Out(String);

impl Host for Out {
    fn print(&mut self, text: &str, _line: u32) {
        self.0.push_str(text);
    }

    fn write_file(&mut self, _path: &str, _data: &[u8]) -> Result<(), NativeError> {
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn run(src: &str) -> String {
    let mut m = Modules::new();
    register_stdlib(&mut m, &StdlibOptions::default());
    register_pandas(&mut m);
    register_matplotlib(&mut m);
    let p = match compile(src, &m) {
        Ok(p) => p,
        Err(e) => panic!("{e:?}"),
    };
    let mut h = Out::default();
    if let Err(e) = p.run(&mut h, &m, &RunOptions::default()) {
        panic!("{e:?}\n{}", h.0);
    }
    h.0
}

/// Code for an object of type `t`.
fn object(t: ScriptType) -> &'static str {
    match t {
        ScriptType::Figure => "plt.figure()",
        ScriptType::Axes => "plt.figure().gca()",
        ScriptType::AxesArray => "plt.subplots(2, 2)[1]",
        ScriptType::DataFrame => "frame()",
        ScriptType::Series => "frame()[\"t\"]",
        ScriptType::DataFrameGroupBy => "frame().groupby(\"c\")",
        ScriptType::SeriesGroupBy => "frame().groupby(\"c\")[\"a\"]",
        ScriptType::StringMethods => "frame()[\"t\"].str",
        ScriptType::Index => "frame().columns",
        ScriptType::Array => "frame()[\"a\"].values",
    }
}

/// What each expression gives: its type and text, or its error.
fn results(expressions: &[String]) -> Vec<String> {
    let mut src = String::from(
        "import pandas as pd\nimport matplotlib.pyplot as plt\n\
         table = pd.DataFrame({\"a\": [1, 2, 3], \"t\": [\"x\", \"y\", \"z\"], \"c\": [\"k\", \"k\", \"l\"]})\n\
         def frame():\n    return table\n",
    );
    for (i, e) in expressions.iter().enumerate() {
        let close = if e.starts_with("plt") {
            "plt.close(\"all\")\n"
        } else {
            ""
        };
        src.push_str(&format!(
            "try:\n    r = {e}\n    print(\"@{i}\", type(r).__name__, repr(r)[:60])\n\
             except Exception as e:\n    print(\"@{i} error\", e)\n{close}"
        ));
    }
    let out = run(&src);
    let lines: Vec<String> = (0..expressions.len())
        .map(|i| {
            let mark = format!("@{i} ");
            let line = out.lines().find(|l| l.starts_with(&mark));
            line.map_or(String::new(), |l| l[mark.len()..].to_string())
        })
        .collect();
    let silent = lines.iter().position(String::is_empty);
    assert_eq!(silent.map(|i| &expressions[i]), None, "printed nothing");
    lines
}

fn params(m: &TypeMember) -> Vec<String> {
    let Some((_, rest)) = m.signature.split_once('(') else {
        return Vec::new();
    };
    // A tuple's default has no letters after its comma.
    rest.trim_end_matches(')')
        .split(", ")
        .map(|p| p.split('=').next().unwrap_or("").to_string())
        .filter(|p| p.starts_with(|c: char| c.is_ascii_alphabetic()))
        .collect()
}

#[test]
fn every_listed_member_and_argument_works() {
    let members = type_members();
    let mut expressions = Vec::new();
    let mut what = Vec::new();
    for m in &members {
        let o = object(m.of);
        let call = if m.signature.contains('(') { "()" } else { "" };
        expressions.push(format!("{o}.{}{call}", m.name));
        what.push((m, String::new()));
        for p in params(m) {
            expressions.push(format!("{o}.{}({p}=None)", m.name));
            what.push((m, p));
        }
    }
    for ((m, param), line) in what.iter().zip(results(&expressions)) {
        let at = format!("{:?}.{} {param}: {line}", m.of, m.name);
        assert!(!line.contains("has no attribute"), "{at}");
        // `ax.axis()` needs its argument.
        assert!(
            !line.contains("subset") || line.contains("without an argument"),
            "{at}"
        );
        assert!(!line.contains("not offered"), "{at}");
        assert!(!line.contains("unexpected keyword"), "{at}");
        if !m.signature.contains('(') {
            assert!(!line.contains("method"), "a method, not an attribute: {at}");
        }
        assert!(!m.summary.is_empty(), "{at}");
    }
}

#[test]
fn members_give_the_type_listed() {
    let call = |of: ScriptType, name: &str| -> &'static str {
        match (of, name) {
            (ScriptType::DataFrame, "groupby" | "sort_values" | "set_index") => "(\"c\")",
            (ScriptType::DataFrame, "merge") => "(frame())",
            (ScriptType::DataFrame, "pivot_table") => "(values=\"a\", index=\"c\")",
            (ScriptType::DataFrame, "mean" | "median" | "std" | "var") => "(numeric_only=True)",
            (_, "fillna") => "(0)",
            (_, "astype") => "(str)",
            (_, "isin") => "([\"x\"])",
            (_, "between") => "(\"x\", \"y\")",
            (_, "apply" | "map") => "(len)",
            (_, "transform") => "(\"max\")",
            (_, "get_group") => "(\"k\")",
            (_, "rename") if of == ScriptType::Series => "(\"new\")",
            (_, "contains" | "startswith" | "endswith") => "(\"x\")",
            (_, "replace") => "(\"x\", \"y\")",
            (_, "get") => "(0)",
            (_, "add_subplot") => "(111)",
            (_, "add_axes") => "([0, 0, 1, 1])",
            _ => "()",
        }
    };
    // These need numbers.
    let numeric = [
        "abs", "round", "clip", "diff", "cumsum", "cummax", "cummin", "mean", "median", "std",
        "var", "prod", "quantile",
    ];
    let mut expressions = Vec::new();
    let mut what = Vec::new();
    for m in type_members() {
        let Some(gives) = m.gives else { continue };
        let o = match m.of {
            ScriptType::Series if numeric.contains(&m.name.as_str()) => "frame()[\"a\"]",
            ScriptType::DataFrameGroupBy => "frame()[[\"a\", \"c\"]].groupby(\"c\")",
            of => object(of),
        };
        let args = if m.signature.contains('(') {
            call(m.of, &m.name)
        } else {
            ""
        };
        expressions.push(format!("{o}.{}{args}", m.name));
        what.push((m, gives));
    }
    for ((m, gives), line) in what.iter().zip(results(&expressions)) {
        let given = line.split(' ').next().unwrap_or("");
        let is = match gives {
            ScriptType::Index => given == "Index" || given == "RangeIndex",
            ScriptType::Array | ScriptType::AxesArray => given == "ndarray",
            ScriptType::StringMethods => given == "StringMethods",
            t => given == t.label(),
        };
        assert!(is, "{:?}.{} gives {gives:?}: {line}", m.of, m.name);
    }
}

/// The engine's source of these libraries: every `.rs` file, so a new file
/// is looked at without being added here.
fn engine_source(libs: &[&str]) -> Vec<String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for lib in libs {
        files.push(src.join(format!("{lib}.rs")));
        let dir = std::fs::read_dir(src.join(lib)).expect("engine folder");
        for entry in dir {
            let path = entry.expect("engine file").path();
            if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files
        .iter()
        .map(|f| std::fs::read_to_string(f).expect("engine file"))
        .collect()
}

/// The names in the engine's source: each text in quotes that could be one.
fn names_in_source() -> BTreeSet<String> {
    engine_source(&["pandas", "matplotlib"])
        .iter()
        .flat_map(|src| src.lines())
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter(|s| {
            s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !["in", "is", "or", "and", "not", "None", "True", "False"].contains(s)
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn the_names_come_from_every_engine_file() {
    let names = names_in_source();
    // One name each from a file of pandas/ and of matplotlib/.
    assert!(names.contains("drop_duplicates") && names.contains("set_xlabel"));
    assert!(engine_source(&["pandas", "matplotlib"]).len() >= 20);
    let arguments = argument_names();
    // From `pandas/frame.rs` and `pandas/io.rs`.
    assert!(arguments.contains("ascending") && arguments.contains("na_rep"));
}

#[test]
fn no_member_of_the_engine_is_missing() {
    let members = type_members();
    let names = names_in_source();
    assert!(names.len() > 200, "{}", names.len());
    let listed = |of, name: &str| members.iter().any(|m| m.of == of && m.name == name);
    let mut expressions = Vec::new();
    let mut what = Vec::new();
    for of in ScriptType::ALL {
        for name in names.iter().map(String::as_str).filter(|n| !listed(of, n)) {
            // `df.a`: the test table's columns.
            if ["a", "c", "t"].contains(&name) {
                continue;
            }
            expressions.push(format!("{}.{name}()", object(of)));
            what.push((of, name));
        }
    }
    let missing: Vec<String> = what
        .iter()
        .zip(results(&expressions))
        .filter(|(_, line)| {
            !["has no attribute", "subset", "not offered"]
                .iter()
                .any(|refused| line.contains(refused))
        })
        .map(|((of, name), line)| format!("{of:?}.{name}: {line}"))
        .collect();
    assert!(missing.is_empty(), "{missing:#?}");
}

/// Arguments the engine takes but that are not listed: it does not look at
/// them, or refuses any value.
#[rustfmt::skip]
const NOT_LISTED: &[(&str, &[&str])] = &[
    ("sum", &["axis", "skipna", "ddof", "numeric_only"]),
    ("mean", &["axis", "skipna", "ddof", "numeric_only"]),
    ("median", &["axis", "skipna", "ddof", "numeric_only"]),
    ("min", &["axis", "skipna", "ddof", "numeric_only"]),
    ("max", &["axis", "skipna", "ddof", "numeric_only"]),
    ("count", &["axis", "skipna", "ddof", "numeric_only"]),
    ("nunique", &["axis", "skipna", "ddof", "numeric_only"]),
    ("std", &["axis", "skipna", "numeric_only"]),
    ("var", &["axis", "skipna", "numeric_only"]),
    ("dropna", &["axis"]),
    ("sort_values", &["kind"]),
    ("sort_index", &["na_position"]),
    ("rename", &["mapper"]),
    ("reset_index", &["level"]),
    ("to_string", &["index"]),
    ("to_csv", &["columns"]),
    ("apply", &["na_action"]),
    ("diff", &["fill_value"]),
    ("contains", &["flags"]),
    ("replace", &["case", "flags"]),
    ("split", &["expand"]),
];

/// The names in lists of names (`&["by", "ascending"]`): the arguments.
fn argument_names() -> BTreeSet<String> {
    engine_source(&["pandas"])
        .iter()
        .flat_map(|src| src.split("&[").skip(1))
        .filter_map(|rest| rest.split_once(']'))
        .filter(|(list, _)| list.trim_start().starts_with('"'))
        .flat_map(|(list, _)| list.split('"').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

#[test]
fn no_argument_of_the_engine_is_missing() {
    let names = argument_names();
    let mut expressions = Vec::new();
    let mut what = Vec::new();
    for m in type_members() {
        // An axes' and a figure's arguments are the engine's own list.
        let own = matches!(m.of, ScriptType::Axes | ScriptType::Figure);
        if own || !m.signature.contains('(') || m.signature.contains("**") {
            continue;
        }
        let have = params(&m);
        // A name no method has: one that takes it does not look at its
        // arguments.
        expressions.push(format!("{}.{}(zzz=None)", object(m.of), m.name));
        what.push((m.of, m.name.clone(), "zzz"));
        for name in names
            .iter()
            .map(String::as_str)
            .filter(|n| !have.iter().any(|p| p == n))
        {
            expressions.push(format!("{}.{}({name}=None)", object(m.of), m.name));
            what.push((m.of, m.name.clone(), name));
        }
    }
    let left_out = |member: &str, param: &str| {
        NOT_LISTED
            .iter()
            .any(|(m, params)| *m == member && params.contains(&param))
    };
    let lines = results(&expressions);
    let mut taken = Vec::new();
    let mut looks = true;
    for ((of, member, param), line) in what.iter().zip(&lines) {
        let takes = !line.contains("unexpected keyword");
        if *param == "zzz" {
            looks = !takes;
        } else if looks && takes && !left_out(member, param) {
            taken.push(format!("{of:?}.{member}({param}=): {line}"));
        }
    }
    assert!(taken.is_empty(), "{taken:#?}");
}

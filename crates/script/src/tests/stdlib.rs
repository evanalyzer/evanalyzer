//! # stdlib tests
//!
//! What the conformance suite cannot show (it runs without files): the
//! standard library's file access through the host, the sandbox default,
//! `sys.exit`, `warnings.warn`, argparse's errors and the static check of
//! the modules' names.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    ExcKind, FatalKind, FileKind, Host, Modules, NativeError, RunOptions, ScriptError,
    ScriptErrorKind, StdlibOptions, compile, register_stdlib,
};
use std::any::Any;
use std::collections::BTreeMap;

/// A host with an in-memory folder tree (`files: None`: no file access,
/// like a pipeline script).
#[derive(Default)]
struct FsHost {
    out: String,
    warnings: Vec<(String, u32)>,
    files: Option<BTreeMap<String, Vec<u8>>>,
    dirs: Vec<String>,
}

impl FsHost {
    fn with_files(files: &[(&str, &str)], dirs: &[&str]) -> FsHost {
        FsHost {
            files: Some(
                files
                    .iter()
                    .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
                    .collect(),
            ),
            dirs: dirs.iter().map(|d| d.to_string()).collect(),
            ..FsHost::default()
        }
    }
}

impl Host for FsHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn warn(&mut self, text: &str, line: u32) {
        self.warnings.push((text.to_string(), line));
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        let Some(files) = &self.files else {
            return Err(crate::no_files(path));
        };
        files.get(path).cloned().ok_or_else(|| {
            NativeError::new(
                ExcKind::FileNotFoundError,
                format!("[Errno 2] No such file or directory: '{path}'"),
            )
        })
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), NativeError> {
        let Some(files) = &mut self.files else {
            return Err(crate::no_files(path));
        };
        files.insert(path.to_string(), data.to_vec());
        Ok(())
    }

    fn file_kind(&mut self, path: &str) -> Option<FileKind> {
        let files = self.files.as_ref()?;
        if files.contains_key(path) {
            Some(FileKind::File)
        } else if path == "." || self.dirs.iter().any(|d| d == path) {
            Some(FileKind::Dir)
        } else {
            None
        }
    }

    fn list_dir(&mut self, path: &str) -> Result<Vec<String>, NativeError> {
        let Some(files) = &self.files else {
            return Err(crate::no_files(path));
        };
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        let mut names: Vec<String> = files
            .keys()
            .chain(self.dirs.iter())
            .filter_map(|p| p.strip_prefix(&prefix))
            .filter(|rest| !rest.is_empty() && !rest.contains('/'))
            .map(str::to_string)
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    fn make_dir(&mut self, path: &str) -> Result<(), NativeError> {
        if self.files.is_none() {
            return Err(crate::no_files(path));
        }
        self.dirs.push(path.to_string());
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn modules(argv: &[&str]) -> Modules {
    let mut m = Modules::new();
    register_stdlib(
        &mut m,
        &StdlibOptions {
            argv: argv.iter().map(|a| a.to_string()).collect(),
        },
    );
    m
}

fn run_in(src: &str, host: &mut FsHost, argv: &[&str]) -> Result<(), ScriptError> {
    let m = modules(argv);
    let p = compile(src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    p.run(host, &m, &RunOptions::default())
}

#[test]
fn paths_read_write_and_glob_through_the_host() {
    let mut h = FsHost::with_files(
        &[
            ("in/a.csv", "x\n1\n"),
            ("in/b.csv", "x\n2\n"),
            ("in/notes.txt", "hi"),
            ("in/sub/c.csv", "x\n3\n"),
        ],
        &["in", "in/sub"],
    );
    run_in(
        "from pathlib import Path\nimport os.path\nimport json\n\
         src = Path('in')\n\
         print([p.name for p in sorted(src.glob('*.csv'))])\n\
         print([str(p) for p in src.rglob('*.csv')])\n\
         print([p.name for p in src.iterdir()])\n\
         total = sum(int(p.read_text().splitlines()[1]) for p in src.glob('**/*.csv'))\n\
         out = Path('out')\n\
         out.mkdir(parents=True, exist_ok=True)\n\
         n = (out / 'sum.json').write_text(json.dumps({'total': total}))\n\
         print(total, n, (out / 'sum.json').exists(), out.is_dir(), os.path.isfile('in/a.csv'))\n\
         print(json.loads((out / 'sum.json').read_text()))\n",
        &mut h,
        &["s.py"],
    )
    .unwrap();
    assert_eq!(
        h.out,
        "['a.csv', 'b.csv']\n\
         ['in/a.csv', 'in/b.csv', 'in/sub/c.csv']\n\
         ['a.csv', 'b.csv', 'notes.txt', 'sub']\n\
         6 12 True True True\n\
         {'total': 6}\n"
    );
    let files = h.files.unwrap();
    assert_eq!(files["out/sum.json"], b"{\"total\": 6}");
}

#[test]
fn a_missing_file_is_a_catchable_file_not_found_error() {
    let mut h = FsHost::with_files(&[], &[]);
    run_in(
        "from pathlib import Path\ntry:\n    Path('x.csv').read_text()\nexcept FileNotFoundError as e:\n    print('missing', e)\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(
        h.out,
        "missing [Errno 2] No such file or directory: 'x.csv'\n"
    );
}

#[test]
fn without_file_access_every_file_call_is_refused() {
    let mut h = FsHost::default();
    let e = run_in(
        "from pathlib import Path\nPath('a.txt').write_text('x')\n",
        &mut h,
        &[],
    )
    .unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::PermissionError));
    assert_eq!(e.message, "no file access in this script: 'a.txt'");
    // Pure path texts need no files.
    run_in(
        "import os.path\nprint(os.path.exists('a'), os.path.join('a', 'b'))\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(h.out, "False a/b\n");
}

#[test]
fn sys_exit_ends_the_run_with_its_code_and_except_does_not_catch_it() {
    let mut h = FsHost::default();
    let e = run_in(
        "import sys\ntry:\n    sys.exit(3)\nexcept Exception:\n    print('caught')\nprint('after')\n",
        &mut h,
        &[],
    )
    .unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(3)));
    assert_eq!((e.line, h.out.as_str()), (3, ""));
    let e = run_in("import sys\nsys.exit()\n", &mut h, &[]).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(0)));
}

#[test]
fn warnings_go_to_the_host_with_their_line() {
    let mut h = FsHost::default();
    run_in(
        "import warnings\n\nwarnings.warn('few lanes')\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(h.warnings, [("few lanes".to_string(), 3)]);
    assert_eq!(h.out, "");
}

#[test]
fn argparse_reads_sys_argv_and_a_wrong_call_exits_with_2() {
    let src = "import argparse\np = argparse.ArgumentParser()\np.add_argument('--input', required=True)\n\
               p.add_argument('--n', type=int, default=1)\na = p.parse_args()\nprint(a.input, a.n)\n";
    let mut h = FsHost::default();
    run_in(src, &mut h, &["lanes.py", "--input", "exp", "--n", "4"]).unwrap();
    assert_eq!(h.out, "exp 4\n");

    let mut h = FsHost::default();
    let e = run_in(src, &mut h, &["lanes.py"]).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(2)));
    assert_eq!(
        h.warnings[0].0,
        "lanes.py: error: the following arguments are required: --input"
    );

    let mut h = FsHost::default();
    run_in(src, &mut h, &["lanes.py", "--input", "x", "--n", "four"]).unwrap_err();
    assert_eq!(
        h.warnings[0].0,
        "lanes.py: error: argument --n: invalid int value: 'four'"
    );
}

/// Every wrong command line ends the script with 2 and says which
/// argument and why, in argparse's own words.
#[test]
fn argparse_names_the_wrong_argument() {
    let src = "import argparse\np = argparse.ArgumentParser()\np.add_argument('path')\n\
               p.add_argument('--scale', '-s', type=float)\n\
               p.add_argument('--mode', choices=['a', 'b'])\nprint(p.parse_args().path)\n";
    for (args, message) in [
        (
            vec!["x", "-s", "big"],
            "argument --scale/-s: invalid float value: 'big'",
        ),
        (
            vec!["x", "--mode", "c"],
            "argument --mode: invalid choice: 'c' (choose from 'a', 'b')",
        ),
        (vec!["x", "y"], "unrecognized arguments: y"),
        (vec!["x", "--far", "1"], "unrecognized arguments: --far 1"),
        (
            vec!["x", "--mode"],
            "argument --mode: expected one argument",
        ),
        (vec![], "the following arguments are required: path"),
    ] {
        let mut h = FsHost::default();
        let mut argv = vec!["tool.py"];
        argv.extend(args);
        let e = run_in(src, &mut h, &argv).unwrap_err();
        assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(2)));
        assert_eq!(h.warnings[0].0, format!("tool.py: error: {message}"));
        assert_eq!(h.out, "");
    }
    for (call, message) in [
        ("p.add_argument()", "add_argument() needs a name"),
        (
            "p.add_argument('--x', action='fly')",
            "unknown action 'fly'",
        ),
        (
            "p.add_argument('--x', choices=3)",
            "must be a list or tuple",
        ),
        ("p.parse_args(['x']).gone", "has no attribute 'gone'"),
    ] {
        let mut h = FsHost::default();
        let src = format!("{}{call}\n", &src[..src.find("print").unwrap()]);
        let e = run_in(&src, &mut h, &["tool.py"]).unwrap_err();
        assert!(e.to_string().contains(message), "{call}: {e}");
    }
}

#[test]
fn unknown_module_names_and_keywords_fail_the_check() {
    let m = modules(&[]);
    let d = compile("import math\nmath.sqroot(2)\n", &m).err().unwrap();
    assert!(d[0].to_string().contains("sqroot"), "{}", d[0]);
    let d = compile("import json\njson.dumps(1, indnt=2)\n", &m)
        .err()
        .unwrap();
    assert!(d[0].to_string().contains("indnt"), "{}", d[0]);
    assert!(compile("import pickle\n", &m).is_err());
}

#[test]
fn a_callback_error_comes_back_unchanged() {
    let mut h = FsHost::default();
    run_in(
        "import re\ndef f(m):\n    raise KeyError('k')\ntry:\n    re.sub('a', f, 'abc')\nexcept KeyError as e:\n    print('key', repr(e))\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(h.out, "key KeyError('k')\n");
}

#[test]
fn unsupported_regex_features_are_refused_not_reinterpreted() {
    let mut h = FsHost::default();
    for pat in [r"a(?=b)", r"(a)\1", r"(?<=x)y"] {
        let e = run_in(
            &format!("import re\nre.search(r'{pat}', 'ab')\n"),
            &mut h,
            &[],
        )
        .unwrap_err();
        assert_eq!(
            e.kind,
            ScriptErrorKind::Exception(ExcKind::ValueError),
            "{pat}"
        );
        assert!(
            e.message.contains("not supported in internal scripts"),
            "{}",
            e.message
        );
    }
}

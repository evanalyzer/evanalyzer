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

/// Paths are equal by their text in a list, a tuple and a dict's values
/// too, not only with `==` (CPython: `Path('a') in [Path('a')]` is true).
#[test]
fn a_missing_attribute_is_an_error_where_it_is_read() {
    let mut h = FsHost::with_files(&[], &[]);
    run_in(
        "import re\nfrom pathlib import Path\ndef has(read):\n    try:\n        read()\n        return True\n    except AttributeError:\n        return False\n\
         m = re.match('a', 'a')\n\
         print(has(lambda: m.group), has(lambda: m.nope), has(lambda: re.compile('a').sub), has(lambda: re.compile('a').nope))\n\
         print(has(lambda: Path('a').exists), has(lambda: Path('a').nope))\n\
         try:\n    m.nope\nexcept AttributeError as e:\n    print(e)\n\
         try:\n    if Path('a').nope:\n        pass\nexcept AttributeError as e:\n    print(e)\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(
        h.out,
        "True False True False\nTrue False\n\
         're.Match' object has no attribute 'nope'\n\
         'PosixPath' object has no attribute 'nope'\n"
    );
}

#[test]
fn equal_paths_are_found_with_in() {
    let mut h = FsHost::with_files(&[], &[]);
    run_in(
        "from pathlib import Path\n\
         print(Path('a') == Path('a'), Path('a') in [Path('a')], Path('a') in (Path('b'),))\n\
         print([Path('x'), 1] == [Path('x'), 1], Path('a') in {'k': Path('a')}.values())\n\
         print([Path('a'), Path('b')].index(Path('b')), [Path('a'), Path('a')].count(Path('a')))\n\
         print(Path('a') in ['a'], Path('a') != Path('b'))\n",
        &mut h,
        &[],
    )
    .unwrap();
    assert_eq!(h.out, "True True False\nTrue True\n1 2\nFalse True\n");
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

#[test]
fn glob_patterns_match_like_pathlib() {
    let mut h = FsHost::with_files(
        &[
            ("in/a1.csv", ""),
            ("in/b2.csv", ""),
            ("in/c3.txt", ""),
            ("in/.hidden.csv", ""),
            ("in/sub/d.csv", ""),
            ("in/.git/e.csv", ""),
        ],
        &["in", "in/sub", "in/.git"],
    );
    run_in(
        "from pathlib import Path\n\
         src = Path('in')\n\
         def names(ps):\n    return [str(p) for p in ps]\n\
         print(names(src.glob('[ab]?.csv')))\n\
         print(names(src.glob('[!a]*')))\n\
         print(names(src.glob('[a-b]*')))\n\
         print(names(src.glob('[x')))\n\
         print(names(src.glob('sub/*.csv')), names(src.glob('nope/*')))\n\
         print(names(src.glob('.*')))\n\
         print(names(src.glob('*/d.csv')))\n\
         print(names(src.rglob('*.csv')))\n\
         print(names(Path('.').glob('in')))\n",
        &mut h,
        &["s.py"],
    )
    .unwrap();
    assert_eq!(
        h.out,
        "['in/a1.csv', 'in/b2.csv']\n\
         ['in/b2.csv', 'in/c3.txt', 'in/sub']\n\
         ['in/a1.csv', 'in/b2.csv']\n\
         []\n\
         ['in/sub/d.csv'] []\n\
         ['in/.git', 'in/.hidden.csv']\n\
         ['in/sub/d.csv']\n\
         ['in/a1.csv', 'in/b2.csv', 'in/sub/d.csv']\n\
         ['in']\n"
    );
}

#[test]
fn folders_are_made_and_listed_like_os_and_pathlib() {
    let mut h = FsHost::with_files(&[("in/a.txt", "")], &["in"]);
    run_in(
        "import os\nfrom pathlib import Path\n\
         print(os.listdir(), os.listdir('in'))\n\
         os.makedirs('in', exist_ok=True)\n\
         os.makedirs('new/x')\n\
         Path('in').mkdir(exist_ok=True)\n\
         Path('p/q').mkdir(parents=True)\n\
         Path('in/r').mkdir()\n\
         try:\n    os.makedirs('in')\nexcept OSError as e:\n    print(type(e).__name__, e)\n\
         try:\n    Path('in').mkdir()\nexcept OSError as e:\n    print(type(e).__name__, e)\n\
         try:\n    Path('no/s').mkdir()\nexcept FileNotFoundError as e:\n    print(type(e).__name__, e)\n",
        &mut h,
        &["s.py"],
    )
    .unwrap();
    assert_eq!(
        h.out,
        "['in'] ['a.txt']\n\
         OSError [Errno 17] File exists: 'in'\n\
         OSError [Errno 17] File exists: 'in'\n\
         FileNotFoundError [Errno 2] No such file or directory: 'no/s'\n"
    );
    assert_eq!(h.dirs, ["in", "new/x", "p/q", "in/r"]);
}

#[test]
fn path_methods_check_their_arguments() {
    for (src, want) in [
        (
            "Path('a').write_text(1)",
            "TypeError: data must be str, not int",
        ),
        ("Path('a').glob(1)", "TypeError: pattern must be str"),
        (
            "os.path.join(*[])",
            "TypeError: join() missing 1 required positional argument: 'a'",
        ),
    ] {
        let mut h = FsHost::with_files(&[], &[]);
        let e = run_in(
            &format!("import os\nfrom pathlib import Path\n{src}\n"),
            &mut h,
            &["s.py"],
        )
        .unwrap_err();
        assert!(e.to_string().ends_with(want), "{src}: {e}");
    }
}

#[test]
fn sys_exit_with_a_text_warns_it_and_ends_with_1() {
    let mut h = FsHost::default();
    let e = run_in("import sys\nsys.exit('bad input')\n", &mut h, &[]).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(1)));
    assert_eq!(h.warnings, [("bad input".to_string(), 2)]);
    let e = run_in("import sys\nsys.exit(True)\n", &mut h, &[]).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Exit(1)));
}

#[test]
fn json_refuses_a_huge_indent() {
    let mut h = FsHost::default();
    let e = run_in("import json\njson.dumps([1], indent=5000)\n", &mut h, &[]).unwrap_err();
    assert_eq!(
        e.to_string(),
        "line 2: ValueError: indent is too large (at most 1000)"
    );
}

#[test]
fn argparse_converts_with_any_callable_and_checks_its_options() {
    let src = "import argparse\np = argparse.ArgumentParser(prog='tool')\n\
               p.add_argument('--name', type=str, default='x')\n\
               p.add_argument('--twice', type=lambda s: s * 2)\n\
               p.add_argument('--on', type=bool)\n\
               p.add_argument('--mode', choices=('a', 'b'), default='a')\n\
               a = p.parse_args()\nprint(a.name, a.twice, a.on, a.mode, repr(p))\n";
    let mut h = FsHost::default();
    run_in(
        src,
        &mut h,
        &[
            "t.py", "--name", "n", "--twice", "ab", "--on", "1", "--mode", "b",
        ],
    )
    .unwrap();
    assert_eq!(h.out, "n abab True b ArgumentParser(prog='tool')\n");
    let mut h = FsHost::default();
    run_in(src, &mut h, &["t.py"]).unwrap();
    assert_eq!(h.out, "x None None a ArgumentParser(prog='tool')\n");
    for (call, want) in [
        (
            "p.add_argument('--x', nargs=2)",
            "TypeError: add_argument() got an unexpected keyword argument 'nargs'",
        ),
        (
            "p.add_argument('--x', choices=3)",
            "TypeError: choices must be a list or tuple",
        ),
        (
            "p.print_help()",
            "AttributeError: 'ArgumentParser' object has no attribute 'print_help'",
        ),
        (
            "p.parse_args().nope()",
            "AttributeError: 'Namespace' object has no attribute 'nope'",
        ),
    ] {
        let mut h = FsHost::default();
        let e = run_in(
            &format!("import argparse\np = argparse.ArgumentParser()\n{call}\n"),
            &mut h,
            &["t.py"],
        )
        .unwrap_err();
        assert!(e.to_string().ends_with(want), "{call}: {e}");
    }
}

// ------------------------------------------------------------ edge cases against CPython

/// The output of a script without file access, or the error it ends with.
fn outcome(src: &str) -> Result<String, String> {
    let m = modules(&["t.py"]);
    let p = compile(src, &m).map_err(|d| format!("does not compile: {d:?}"))?;
    let mut h = FsHost::default();
    match p.run(&mut h, &m, &RunOptions::default()) {
        Ok(()) => Ok(h.out),
        Err(e) => Err(e.to_string()),
    }
}

/// Scripts and what CPython 3.12 prints for them.
const PRINTS_LIKE_CPYTHON: &[(&str, &str)] = &[
    (
        "import re\nprint(re.findall(r'[\\b]', 'a\\bb'), re.findall(r'\\x41\\u0042\\U00000043', 'ABC'), re.findall(r'\\0', 'a\\x00'))",
        "['\\x08'] ['ABC'] ['\\x00']\n",
    ),
    (
        "import re\nprint(re.findall(r'a(?#comment)b', 'ab'), re.findall(r'\\Aab\\Z', 'ab'), re.findall(r'\\bx\\B', 'xy'))",
        "['ab'] ['ab'] ['x']\n",
    ),
    (
        "import re\nm = re.match(r'(\\w)(\\d)', 'a1')\nprint(m.group(0), m.groups(), m.span(), m.start(2), m.end(1))",
        "a1 ('a', '1') (0, 2) 1 1\n",
    ),
    (
        "import re\nprint(re.sub(r'(\\w)(\\d)', r'\\2\\1', 'a1 b2'), re.sub(r'(?P<x>a)', r'\\g<x>\\g<x>', 'cab'), re.sub('a', '$', 'aa'))",
        "1a 2b caab $$\n",
    ),
    (
        "import re\nprint(re.sub('a', r'\\n', 'a') == '\\n', re.sub('a', r'\\t', 'a') == '\\t', re.sub('a', r'\\\\', 'a'), re.sub('(a)', r'[\\1]', 'xa'))",
        "True True \\ x[a]\n",
    ),
    (
        "import re\nprint(re.sub('(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)', r'\\11\\10', 'abcdefghijk'))",
        "kj\n",
    ),
    (
        "import re\nprint(re.sub(r'\\d', lambda m: str(int(m.group()) * 2), 'a1b2'))",
        "a2b4\n",
    ),
    (
        "import re\np = re.compile(r'(\\d+)')\nprint(p.pattern, p.findall('1 22'), p.sub('#', 'a1b22'), p.split('a1b'), bool(p.search('x9')), p.fullmatch('12').group(1))",
        "(\\d+) ['1', '22'] a#b# ['a', '1', 'b'] True 12\n",
    ),
    (
        "import re\nprint(re.split(r',\\s*', 'a, b,c'), re.escape('a.b*'), re.fullmatch('a+', 'aaa') is not None, re.search('z', 'abc'))",
        "['a', 'b', 'c'] a\\.b\\* True None\n",
    ),
    (
        "import re\nprint([m.group() for m in re.finditer(r'\\d', 'a1b2')], re.subn('a', 'b', 'aaa'))",
        "['1', '2'] ('bbb', 3)\n",
    ),
    (
        "import re\nprint(re.findall('A', 'aA', re.IGNORECASE), re.findall('^b', 'a\\nb', re.M), re.findall('a.b', 'a\\nb', re.S))",
        "['a', 'A'] ['b'] ['a\\nb']\n",
    ),
    (
        "import re\nm = re.search(r'(?P<y>\\d{4})-(?P<m>\\d\\d)', 'on 2024-05')\nprint(m.group('y'), m['m'], m.groupdict(), m.lastindex if False else 'x')",
        "2024 05 {'y': '2024', 'm': '05'} x\n",
    ),
    (
        "import json\nprint(json.dumps([]), json.dumps({}), json.dumps(()), json.dumps((1, 'a')), json.dumps([1, [2, []]], indent=2))",
        "[] {} [] [1, \"a\"] [\n  1,\n  [\n    2,\n    []\n  ]\n]\n",
    ),
    (
        "import json\nprint(json.dumps({'a': 1, 'b': [1, 2]}, separators=(',', ':')), json.dumps({'b': 1, 'a': 2}, sort_keys=True))",
        "{\"a\":1,\"b\":[1,2]} {\"a\": 2, \"b\": 1}\n",
    ),
    (
        "import json\nprint(json.dumps({'a': {}}, indent='\\t'), json.dumps('é'), json.dumps('é', ensure_ascii=False))",
        "{\n\t\"a\": {}\n} \"\\u00e9\" \"é\"\n",
    ),
    (
        "import json\nprint(json.dumps({1: 2, True: 3, None: 4, 1.5: 5}), json.dumps([float('inf'), float('nan'), 1.0, 1e20]))",
        "{\"1\": 3, \"null\": 4, \"1.5\": 5} [Infinity, NaN, 1.0, 1e+20]\n",
    ),
    (
        "import json\nprint(json.loads('[1, 2.5, \"x\", true, false, null, {\"a\": [ ]}]'), json.loads('\"\\\\u00e9\\\\n\"'))",
        "[1, 2.5, 'x', True, False, None, {'a': []}] é\n\n",
    ),
    (
        "import csv\nrows = list(csv.reader(['a,b', '\"x,y\",z', '\"multi', 'line\",q']))\nprint(rows)",
        "[['a', 'b'], ['x,y', 'z'], ['multiline', 'q']]\n",
    ),
    (
        "import csv\nprint(list(csv.reader(['a;b'], delimiter=';')), list(csv.reader(['\\'a,b\\',c'], quotechar=\"'\")))",
        "[['a', 'b']] [['a,b', 'c']]\n",
    ),
    (
        "import csv\nprint([dict(r) for r in csv.DictReader(['a,b', '1,2', '3,4'])], [dict(r) for r in csv.DictReader(['1,2'], fieldnames=['x', 'y'])])",
        "[{'a': '1', 'b': '2'}, {'a': '3', 'b': '4'}] [{'x': '1', 'y': '2'}]\n",
    ),
    (
        "import csv\nprint(list(csv.reader(['\"open'])))",
        "[['open']]\n",
    ),
    (
        "import math\nprint(math.comb(5, 2), math.perm(5, 2), math.comb(3, 5), math.perm(4), math.factorial(5))",
        "10 20 0 24 120\n",
    ),
    (
        "import math\nprint(math.fsum([0.1] * 10), math.fsum([1e100, 1.0, -1e100]), math.fsum([]))",
        "1.0 1.0 0.0\n",
    ),
    (
        "import math\nprint(math.floor(2.5), math.ceil(2.1), math.trunc(-2.5), math.floor(3), math.gcd(12, 18), math.lcm(4, 6))",
        "2 3 -2 3 6 12\n",
    ),
    (
        "import math\nprint(math.sqrt(4), math.log10(100), math.log2(8), math.log1p(0), math.expm1(0), math.log(8, 2), math.hypot(3, 4))",
        "2.0 2.0 3.0 0.0 0.0 3.0 5.0\n",
    ),
    (
        "import math\nprint(math.isclose(1, 1 + 1e-10), math.isnan(math.nan), math.isinf(-math.inf), math.isfinite(1.0), math.copysign(1, -0.0), math.fabs(-2))",
        "True True True True -1.0 2.0\n",
    ),
    (
        "import math\nprint(math.degrees(math.pi), math.radians(180), math.atan2(1, 1), math.prod([1, 2, 3]), math.dist([0, 0], [3, 4]))",
        "180.0 3.141592653589793 0.7853981633974483 6 5.0\n",
    ),
    (
        "import statistics as st\nprint(st.median(['b', 'a', 'c']), st.median_low([1, 2, 3, 4]), st.median_high([1, 2, 3, 4]), st.mode(['a', 'b', 'a']))",
        "b 2 3 a\n",
    ),
    (
        "import statistics as st\nprint(st.quantiles([5.0], n=4), st.quantiles([1, 2, 3, 4], n=2), st.quantiles([1, 2, 3, 4, 5], n=4, method='inclusive'))",
        "[5.0, 5.0, 5.0] [2.5] [2.0, 3.0, 4.0]\n",
    ),
    (
        "import statistics as st\nprint(st.quantiles([5], n=4), st.quantiles([2.5], n=3))",
        "[5, 5, 5] [2.5, 2.5]\n",
    ),
    (
        "import statistics as st\nprint(st.mean([1, 2, 3, 4]), st.fmean([1, 2]), st.pstdev([1, 2, 3, 4]), st.stdev([1, 2, 3, 4]), st.variance([1, 2, 3]), st.pvariance([1, 2]))",
        "2.5 1.5 1.118033988749895 1.2909944487358056 1 0.25\n",
    ),
    (
        "import statistics as st\nprint(st.multimode([1, 1, 2, 2, 3]))",
        "[1, 2]\n",
    ),
    (
        "import os.path\nprint(os.path.join('a', '/b', 'c'), os.path.basename('a/b.txt'), os.path.dirname('a/b.txt'), os.path.split('a/b'), os.path.splitext('a/b.tar.gz'))",
        "/b/c b.txt a ('a', 'b') ('a/b.tar', '.gz')\n",
    ),
    (
        "import os.path\nprint(os.path.splitext('.bashrc'), os.path.split('/x'), os.path.join('a/', 'b'), os.path.sep)",
        "('.bashrc', '') ('/', 'x') a/b /\n",
    ),
    (
        "from pathlib import Path\np = Path('a/b/c.tar.gz')\nprint(p.name, p.stem, p.suffix, p.suffixes, p.parent, p.parts, p.with_suffix('.zip'), p.with_suffix(''), p.with_name('d.txt'), p.with_stem('e'))",
        "c.tar.gz c.tar .gz ['.tar', '.gz'] a/b ('a', 'b', 'c.tar.gz') a/b/c.tar.zip a/b/c.tar a/b/d.txt a/b/e.gz\n",
    ),
    (
        "from pathlib import Path\nprint(Path('a') / 'b', 'x' / Path('y'), Path('a').joinpath('b', 'c'), Path('/a/b').relative_to('/a'), Path('a/b').relative_to('.'), Path('a').relative_to('a'), Path('/a').relative_to('/'))",
        "a/b x/y a/b/c b a/b . a\n",
    ),
    (
        "from pathlib import Path\nprint(Path('a') == Path('a'), Path('a') != Path('b'), Path('a') < Path('b'), Path('b') <= Path('b'), Path('c') > Path('b'), Path('a') >= Path('b'), Path('a') == 'a')",
        "True True True True True False False\n",
    ),
    (
        "from pathlib import Path\nprint(sorted([Path('b'), Path('a')]), repr(Path('x/y')), Path('/a').is_absolute(), Path('a/./b/').as_posix(), str(Path('')), Path('a/../b'))",
        "[PosixPath('a'), PosixPath('b')] PosixPath('x/y') True a/b . a/../b\n",
    ),
    (
        "from pathlib import Path\nprint({Path('a'): 1}[Path('a')], len({Path('a'), Path('a')}))",
        "1 1\n",
    ),
    (
        "import sys\nprint(len(sys.argv) > 0, type(sys.argv).__name__)",
        "True list\n",
    ),
];

/// Scripts and the error CPython 3.12 ends them with.
const FAILS_LIKE_CPYTHON: &[(&str, &str)] = &[
    (
        "import re\nre.match('(a)', 'a').group(5)",
        "line 2: IndexError: no such group",
    ),
    (
        "import json\njson.dumps({(1, 2): 3})",
        "line 2: TypeError: keys must be str, int, float, bool or None, not tuple",
    ),
    (
        "import json\njson.dumps({1}) ",
        "line 2: TypeError: Object of type set is not JSON serializable",
    ),
    (
        "import math\nmath.comb(-1, 2)",
        "line 2: ValueError: n must be a non-negative integer",
    ),
    (
        "import math\nmath.comb(2, -1)",
        "line 2: ValueError: k must be a non-negative integer",
    ),
    (
        "import math\nmath.perm(-1, 2)",
        "line 2: ValueError: n must be a non-negative integer",
    ),
    (
        "import math\nmath.sqrt(-1)",
        "line 2: ValueError: math domain error",
    ),
    (
        "import math\nmath.log10(0)",
        "line 2: ValueError: math domain error",
    ),
    (
        "import math\nmath.log2(-1)",
        "line 2: ValueError: math domain error",
    ),
    (
        "import math\nmath.log1p(-1)",
        "line 2: ValueError: math domain error",
    ),
    (
        "import math\nmath.floor(math.inf)",
        "line 2: OverflowError: cannot convert float infinity to integer",
    ),
    (
        "import math\nmath.factorial(-1)",
        "line 2: ValueError: factorial() not defined for negative values",
    ),
    (
        "import math\nmath.log(0)",
        "line 2: ValueError: math domain error",
    ),
    (
        "import statistics as st\nst.median([1, 'a'])",
        "line 2: TypeError: '<' not supported between instances of 'str' and 'int'",
    ),
    (
        "import statistics as st\nst.median(['a', 1])",
        "line 2: TypeError: '<' not supported between instances of 'int' and 'str'",
    ),
    (
        "import os.path\nos.path.join(1)",
        "line 2: TypeError: expected str, bytes or os.PathLike object, not int",
    ),
    (
        "from pathlib import Path\nPath('a').with_suffix('x')",
        "line 2: ValueError: Invalid suffix 'x'",
    ),
    (
        "from pathlib import Path\nPath('a').relative_to('b')",
        "line 2: ValueError: 'a' is not in the subpath of 'b'",
    ),
    (
        "from pathlib import Path\nPath('a').nope()",
        "line 2: AttributeError: 'PosixPath' object has no attribute 'nope'",
    ),
    (
        "from pathlib import Path\nPath('a') < 1",
        "line 2: TypeError: '<' not supported between instances of 'PosixPath' and 'int'",
    ),
];

/// Scripts whose error differs from CPython on purpose (what internal
/// scripts do not support): a part of the message.
const FAILS_WITH_OWN_MESSAGE: &[(&str, &str)] = &[
    (
        "import re\nre.compile('(?<=a)b')",
        "look-ahead and look-behind",
    ),
    ("import re\nre.compile('a++')", "possessive repeats (a++)"),
    (
        "import re\nre.compile('(a)\\\\1')",
        "back references in a pattern (\\1)",
    ),
    ("import re\nre.compile('[\\\\1]')", "octal escapes"),
    (
        "import re\nre.compile('(?P=n)')",
        "ValueError: re.error: back references in a pattern ((?P=name)) are not supported in internal scripts",
    ),
    (
        "import re\nre.compile('a\\\\q')",
        "ValueError: re.error: bad escape \\q",
    ),
    (
        "import re\nre.compile('(?#unterminated')",
        "ValueError: re.error: missing ), unterminated comment",
    ),
    (
        "import re\nre.compile('\\\\x4')",
        "ValueError: re.error: incomplete escape \\x",
    ),
    (
        "import re\nre.compile('(?(1)a)')",
        "conditions and atomic groups ((?(1)...), (?>...)) are not supported in internal scripts",
    ),
    (
        "import re\nre.compile('(?z)')",
        "ValueError: re.error: unknown extension or flag after (?",
    ),
    (
        "import re\nre.match(1, 'a')",
        "TypeError: first argument must be string or compiled pattern, not int",
    ),
    (
        "import re\nre.sub('a', lambda m: 1, 'a')",
        "TypeError: expected str instance, int found",
    ),
    (
        "import json\njson.dumps(1, separators=(',',))",
        "ValueError: separators must be (item_separator, key_separator)",
    ),
    (
        "import json\njson.loads('[1,')",
        "line 2: ValueError: json.JSONDecodeError: EOF while parsing a value",
    ),
    (
        "import json\njson.loads('{\"a\" 1}')",
        "line 2: ValueError: json.JSONDecodeError: expected `:` at line 1 column 6",
    ),
    (
        "import csv\nlist(csv.reader([1]))",
        "line 2: Exception: iterator should return strings, not int (the file should be opened in text mode)",
    ),
    (
        "import statistics as st\nst.quantiles([1, 2], n=0)",
        "line 2: ValueError: n must be at least 1",
    ),
    (
        "import statistics as st\nst.quantiles([], n=4)",
        "line 2: ValueError: must have at least one data point",
    ),
    (
        "import statistics as st\nst.mean([])",
        "line 2: ValueError: mean requires at least one data point",
    ),
    (
        "import statistics as st\nst.stdev([1])",
        "line 2: ValueError: stdev requires at least two data points",
    ),
    (
        "import statistics as st\nst.mode([])",
        "line 2: ValueError: no mode for empty data",
    ),
    (
        "from pathlib import Path\nPath(1)",
        "TypeError: expected str, bytes or os.PathLike object, not int",
    ),
    (
        "from pathlib import Path\nPath('a').with_name(1)",
        "TypeError: with_name() needs a str, not int",
    ),
    (
        "from pathlib import Path\nPath('a').glob('')",
        "ValueError: Unacceptable pattern: ''",
    ),
    (
        "import re\nre.match('(a)', 'a').nope()",
        "AttributeError: 're.Match' object has no attribute 'nope'",
    ),
    (
        "import re\nre.compile('a').nope()",
        "AttributeError: 're.Pattern' object has no attribute 'nope'",
    ),
];

fn differences(
    cases: &[(&str, &str)],
    ok: impl Fn(&Result<String, String>, &str) -> bool,
) -> Vec<String> {
    cases
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome(src);
            (!ok(&got, want)).then(|| format!("{src:?}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect()
}

#[test]
fn stdlib_edge_cases_print_what_cpython_prints() {
    let bad = differences(PRINTS_LIKE_CPYTHON, |got, want| got.as_deref() == Ok(want));
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn stdlib_edge_cases_fail_like_cpython() {
    let bad = differences(FAILS_LIKE_CPYTHON, |got, want| {
        got.as_ref().err().is_some_and(|e| e == want)
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn stdlib_edge_cases_fail_with_their_own_message() {
    let bad = differences(FAILS_WITH_OWN_MESSAGE, |got, want| {
        got.as_ref().err().is_some_and(|e| e.contains(want))
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// What a script prints, then the error it ends with (`ERR: ...`) or why
/// it does not compile (`COMPILE: ...`).
fn outcome_text(src: &str) -> String {
    let m = modules(&["t.py"]);
    let p = match compile(src, &m) {
        Ok(p) => p,
        Err(d) => {
            let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
            return format!("COMPILE: {}\n", d.join("; "));
        }
    };
    let mut h = FsHost::default();
    let r = p.run(&mut h, &m, &RunOptions::default());
    let mut out = h.out;
    if let Err(e) = r {
        out.push_str(&format!("ERR: {e}\n"));
    }
    out
}

/// Scripts the lexer and parser take or refuse (`COMPILE: ...`), with what
/// they print (as CPython prints; refusals in the subset's own words).
const SYNTAX_CASES: &[(&str, &str)] = &[
    ("x = 1 + \\\n2\nprint(x)", "3\n"),
    ("if True:\n\x0c    print(1)", "1\n"),
    (
        "if True:\n        x = 1\n\tprint(x)",
        "COMPILE: line 3, column 1: inconsistent use of tabs and spaces in indentation\n",
    ),
    (
        "if True:\n\tif True:\n\t\tx = 1\n        print(x)",
        "COMPILE: line 4, column 1: inconsistent use of tabs and spaces in indentation\n",
    ),
    ("x = 0x", "COMPILE: line 1, column 5: invalid number\n"),
    (
        "x = 0xffffffffffffffffff",
        "COMPILE: line 1, column 5: integer too large (internal scripts use 64-bit integers)\n",
    ),
    (
        "x = 1e",
        "COMPILE: line 1, column 5: invalid decimal literal\n",
    ),
    ("print(1E5, 1e+2, 2.)", "100000.0 100.0 2.0\n"),
    (
        "print(f'{1 + }')",
        "COMPILE: line 1, column 14: unexpected end of the script\n",
    ),
    (
        "print(f'{1')",
        "COMPILE: line 1, column 7: f-string: expecting '}'\n",
    ),
    (
        "print(f'{x!r')",
        "COMPILE: line 1, column 7: f-string: expecting '}'\n",
    ),
    (
        "x = 'abc",
        "COMPILE: line 1, column 5: unterminated string literal\n",
    ),
    ("print('a\\qb', '\\d')", "a\\qb \\d\n"),
    (
        "print(f'a{1\n}')",
        "COMPILE: line 1, column 7: f-string: expecting '}'\n",
    ),
    ("print(f'''a{1\n}''')", "a1\n"),
    ("print(f'''{1}''' \"x\")", "1x\n"),
    ("print(f'a{\"x\" \"y\"}b')", "axyb\n"),
    ("print(f'a\\'b{1}')", "a'b1\n"),
    ("print(f'''a\\'''b''')", "a'''b\n"),
    ("print(f'{1}'\n)", "1\n"),
    (
        "x = '''abc",
        "COMPILE: line 1, column 5: unterminated string literal\n",
    ),
    ("print('''a\\'''b''', '''x''y''')", "a'''b x''y\n"),
    (
        "x = 'a\nb'",
        "COMPILE: line 1, column 5: unterminated string literal\n",
    ),
    ("print(f'{\"a\\\nb\"}')", "ab\n"),
    ("  x = 1", "COMPILE: line 1, column 1: unexpected indent\n"),
    (
        "if True:\n    x = 1\n  y = 2",
        "COMPILE: line 3, column 1: unindent does not match any outer indentation level\n",
    ),
    (
        "def f():\n    yield 1",
        "COMPILE: line 2, column 5: 'yield' is not supported internally\n",
    ),
    (
        "x = *a",
        "COMPILE: line 1, column 5: can't use starred expression here\n",
    ),
    ("print(*[1], *[2])", "1 2\n"),
    ("a = [*range(2), *'ab']\nprint(a)", "[0, 1, 'a', 'b']\n"),
    (
        "if (n := 3) > 2:\n    pass",
        "COMPILE: line 1, column 7: the walrus operator ':=' is not supported internally\n",
    ),
    (
        "x = yield",
        "COMPILE: line 1, column 5: 'yield' is not supported internally\n",
    ),
    (
        "f = lambda: (yield)",
        "COMPILE: line 1, column 14: 'yield' is not supported internally\n",
    ),
    (
        "async def f():\n    pass",
        "COMPILE: line 1, column 1: 'async' is not supported internally\n",
    ),
    (
        "print([y := 1])",
        "COMPILE: line 1, column 10: the walrus operator ':=' is not supported internally\n",
    ),
    ("x = (1, *[2, 3])\nprint(x)", "(1, 2, 3)\n"),
    (
        "[1] = 5",
        "COMPILE: line 1, column 2: cannot assign to literal\n",
    ),
    (
        "del 1",
        "COMPILE: line 1, column 5: cannot delete literal\n",
    ),
    (
        "f() = 1",
        "COMPILE: line 1, column 1: cannot assign to function call\n",
    ),
    (
        "(a, b) += 1",
        "COMPILE: line 1, column 1: 'tuple' is an illegal expression for augmented assignment\n",
    ),
    ("x = [1,\n2,\n]\nprint(x)", "[1, 2]\n"),
    (
        "print(1 if 2 else 3, (lambda x=1, *a, k=2, **kw: x + k)())",
        "1 3\n",
    ),
    (
        "print({1: 2, **{3: 4}}, {*[1], 2})",
        "{1: 2, 3: 4} {1, 2}\n",
    ),
    (
        "def f(a, /, b): pass",
        "COMPILE: line 1, column 10: a positional-only parameter marker '/' is not supported internally\n",
    ),
    ("def f(*, a): return a\nprint(f(a=1))", "1\n"),
    ("x = 1; y = 2;\nprint(x, y)", "1 2\n"),
    ("for i in range(2): print(i)", "0\n1\n"),
    ("while False: pass\nelse: print('e')", "e\n"),
    ("try: x = 1\nexcept: pass\nprint(x)", "1\n"),
    (
        "class A: pass",
        "COMPILE: line 1, column 1: 'class' is not supported internally\n",
    ),
    (
        "print(not 1 in [1], 1 not in [], 1 is not 2)",
        "False True True\n",
    ),
    (
        "print(1 <> 2)",
        "COMPILE: line 1, column 10: invalid syntax\n",
    ),
    ("x = [i for i in range(3) if i if i > 1]\nprint(x)", "[2]\n"),
    ("x = {k: v for k, v in [(1, 2)]}\nprint(x)", "{1: 2}\n"),
    ("x = (i for i in range(2))\nprint(list(x))", "[0, 1]\n"),
    ("print(-2 ** 2, not not 1, ~-1)", "-4 True 0\n"),
    ("print('a' 'b' f'{1}')", "ab1\n"),
    ("assert 1, 'm'\nprint('ok')", "ok\n"),
    ("import math as m, sys\nprint(m.pi > 3)", "True\n"),
    ("from math import (sqrt,\n floor)\nprint(sqrt(4))", "2.0\n"),
    ("from math import *\nprint(floor(1.5))", "1\n"),
    (
        "x = 1 if True else",
        "COMPILE: line 1, column 19: invalid syntax: the line ends too early\n",
    ),
    (
        "def f(**kw, a): pass",
        "COMPILE: line 1, column 13: arguments cannot follow var-keyword argument\n",
    ),
    (
        "def f(a=1, b): pass",
        "COMPILE: line 1, column 12: parameter without a default follows parameter with a default\n",
    ),
    (
        "f(a=1, 2)",
        "COMPILE: line 1, column 8: positional argument follows keyword argument\n",
    ),
    (
        "f(**{}, *[])",
        "COMPILE: line 1, column 9: iterable argument unpacking follows keyword argument unpacking\n",
    ),
    ("x = [1, 2][::]\nprint(x)", "[1, 2]\n"),
    ("x = {}\nx[1, 2] = 3\nprint(x)", "{(1, 2): 3}\n"),
    (
        "global x",
        "COMPILE: line 1, column 1: 'global' is not supported internally\n",
    ),
    (
        "nonlocal x",
        "COMPILE: line 1, column 1: 'nonlocal' is not supported internally\n",
    ),
    ("def f():\n    return\nprint(f())", "None\n"),
    (
        "raise",
        "ERR: line 1: RuntimeError: No active exception to reraise\n",
    ),
    ("pass\n\n\n# c\n", ""),
    ("x = 1\\\n+ 2\nprint(x)", "3\n"),
    ("if 1:\n    pass\nelif 2:\n    pass\nelse:\n    pass", ""),
    ("print(0o17, 0b101, 0x_ff, 1_000)", "15 5 255 1000\n"),
    (
        "print(0b2)",
        "COMPILE: line 1, column 7: invalid digit '2' in number\n",
    ),
    (
        "x = 1.5j",
        "COMPILE: line 1, column 5: a complex number is not supported internally\n",
    ),
    (
        "match x:\n    case 1: pass",
        "COMPILE: line 1, column 1: the 'match' statement is not supported internally\n",
    ),
];

#[test]
fn the_lexer_and_parser_take_or_refuse_these() {
    let bad: Vec<String> = SYNTAX_CASES
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome_text(src);
            (got != *want).then(|| format!("{src:?}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

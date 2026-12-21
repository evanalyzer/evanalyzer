//! # Tests: host
//!
//! What a host and a native object give when they implement only what they
//! must: every default of [`Host`] and [`NativeObject`] as a script sees it
//! (no file access, no attribute, no item, no length), argument binding of
//! native functions and errors raised inside callbacks.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-20
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::*;
use std::any::Any;
use std::rc::Rc;

/// A host with only what a host must have.
#[derive(Default)]
struct BareHost {
    out: String,
}

impl Host for BareHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A native object with only what an object must have.
struct Bare;

impl NativeObject for Bare {
    fn type_name(&self) -> &str {
        "Bare"
    }

    fn as_any(&self) -> &dyn Any {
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
    register_matplotlib(&mut m);
    let mut eva = ModuleDef::new("evanalyzer");
    eva.function("bare", Signature::any(), Doc::default(), |_, _| {
        Ok(Value::Object(Rc::new(Bare)))
    });
    // Calls its first argument with the rest.
    eva.function(
        "apply",
        Signature::any(),
        Doc::default(),
        |ctx, mut args| {
            let f = args.positional.remove(0);
            ctx.call(&f, Args::new(args.positional))
        },
    );
    let sig = Signature::new(vec![
        ParamSpec::required("a"),
        // Not given: `None`, the function takes its default.
        ParamSpec::optional("b", "2"),
        ParamSpec::keyword("c", "3"),
    ]);
    let bound = sig.clone();
    eva.function("strict", sig, Doc::default(), move |_, args| {
        let a = args.bind(&bound, "strict")?;
        Ok(Value::tuple(
            a.into_iter().map(|v| v.unwrap_or(Value::None)).collect(),
        ))
    });
    let with_kw = Signature::new(vec![
        ParamSpec::required("a"),
        Signature::any().params[1].clone(),
    ]);
    let bound = with_kw.clone();
    eva.function("kw", with_kw, Doc::default(), move |_, args| {
        let a = args.bind(&bound, "kw")?;
        Ok(Value::tuple(
            a.into_iter().map(|v| v.unwrap_or(Value::None)).collect(),
        ))
    });
    m.register(eva);
    m
}

fn outcome(src: &str, options: &RunOptions) -> (String, Result<(), ScriptError>) {
    let m = modules();
    let p = compile(src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = BareHost::default();
    let r = p.run(&mut h, &m, options);
    (h.out, r)
}

fn run(src: &str) -> String {
    let (out, r) = outcome(src, &RunOptions::default());
    if let Err(e) = r {
        panic!("{e}\noutput so far:\n{out}");
    }
    out
}

fn run_err(src: &str) -> String {
    outcome(src, &RunOptions::default())
        .1
        .expect_err("the script fails")
        .to_string()
}

#[test]
fn a_bare_object_prints_and_is_true() {
    assert_eq!(
        run(
            "import evanalyzer as eva\nb = eva.bare()\nprint(repr(b), str(b), bool(b), b == b, b is b, b != 1)"
        ),
        "<Bare object> <Bare object> True True True True\n"
    );
    // Without a key of its own every object is its own key.
    assert_eq!(
        run(
            "import evanalyzer as eva\nb = eva.bare()\nc = eva.bare()\nd = {b: 1, c: 2}\nprint(len(d), d[b], d[c], b in {b}, c in [b])"
        ),
        "2 1 2 True False\n"
    );
}

#[test]
fn a_bare_object_refuses_what_it_does_not_offer() {
    let pre = "import evanalyzer as eva\nb = eva.bare()\n";
    for (src, want) in [
        (
            "b.size()",
            "line 3: AttributeError: 'Bare' object has no attribute 'size'",
        ),
        ("b.size = 1", "line 3: AttributeError"),
        (
            "print(b[0])",
            "line 3: TypeError: 'Bare' object is not subscriptable",
        ),
        ("print(b[0:1])", "line 3: TypeError"),
        (
            "b[0] = 1",
            "line 3: TypeError: 'Bare' object does not support item assignment",
        ),
        (
            "for x in b:\n    pass",
            "line 3: TypeError: 'Bare' object is not iterable",
        ),
        (
            "print(len(b))",
            "line 3: TypeError: object of type 'Bare' has no len()",
        ),
        (
            "print(-b)",
            "line 3: TypeError: bad operand type for unary -: 'Bare'",
        ),
        ("print(1 in b)", "line 3: TypeError"),
        (
            "print(b < 1)",
            "line 3: TypeError: '<' not supported between instances of 'Bare' and 'int'",
        ),
        (
            "print(b + 1)",
            "line 3: TypeError: unsupported operand type(s) for +: 'Bare' and 'int'",
        ),
        (
            "print(1 * b)",
            "line 3: TypeError: unsupported operand type(s) for *: 'int' and 'Bare'",
        ),
        (
            "print(b + b)",
            "line 3: TypeError: unsupported operand type(s) for +: 'Bare' and 'Bare'",
        ),
    ] {
        let got = run_err(&format!("{pre}{src}"));
        assert!(got.starts_with(want), "{src}: {got}");
    }
}

#[test]
fn a_bare_host_gives_no_files() {
    let denied = |src: &str, path: &str| {
        let got = run_err(src);
        assert!(
            got.contains(&format!(
                "PermissionError: no file access in this script: '{path}'"
            )),
            "{src}: {got}"
        );
    };
    denied(
        "from pathlib import Path\nPath('a.txt').read_text()",
        "a.txt",
    );
    denied(
        "from pathlib import Path\nPath('b.txt').write_text('x')",
        "b.txt",
    );
    denied("from pathlib import Path\nlist(Path('c').iterdir())", "c");
    denied("import os\nos.listdir('d')", "d");
    denied("import os\nos.makedirs('d/e')", "d/e");
    denied("import pandas as pd\npd.read_csv('t.csv')", "t.csv");
    // Nothing is visible to the script.
    assert_eq!(
        run("import os\nprint(os.path.exists('a'), os.path.isfile('a'), os.path.isdir('a'))"),
        "False False False\n"
    );
}

#[test]
fn a_bare_host_draws_no_png_and_shows_nothing() {
    let got = run_err("import matplotlib.pyplot as plt\nplt.plot([1, 2])\nplt.savefig('p.png')");
    assert!(
        got.contains("PNG pictures cannot be drawn here - save the figure as .svg"),
        "{got}"
    );
    // `show` does nothing without a host that shows figures; warnings go nowhere.
    assert_eq!(
        run(
            "import matplotlib.pyplot as plt\nimport warnings\nplt.plot([1])\nplt.show()\nwarnings.warn('w')\nprint('ok')"
        ),
        "ok\n"
    );
}

#[test]
fn the_memory_limit_ends_the_run_without_more_from_the_host() {
    let mut o = RunOptions::default();
    o.limits.max_memory = Some(1 << 16);
    o.limits.memory_from_host = true;
    let (_, r) = outcome(
        "x = []\nfor i in range(1000):\n    x.append('y' * 1000)",
        &o,
    );
    assert_eq!(
        r.unwrap_err().kind,
        ScriptErrorKind::Fatal(FatalKind::MemoryLimit)
    );
}

#[test]
fn native_functions_bind_their_arguments() {
    let pre = "import evanalyzer as eva\n";
    assert_eq!(
        run(&format!(
            "{pre}print(eva.strict(1), eva.strict(1, 5), eva.strict(a=0, c=9), eva.kw(1, x=2, y=3))"
        )),
        "(1, None, None) (1, 5, None) (0, None, 9) (1, {'x': 2, 'y': 3})\n"
    );
    // Given through `*` and `**` only the run can tell.
    for (call, want) in [
        (
            "eva.strict(*[1, 2, 3])",
            "TypeError: strict() takes 2 positional arguments but 3 were given",
        ),
        (
            "eva.kw(*[1, 2])",
            "TypeError: kw() takes 1 positional argument but 2 were given",
        ),
        (
            "eva.strict(1, **{'a': 2})",
            "TypeError: strict() got multiple values for argument 'a'",
        ),
        (
            "eva.strict(1, **{'d': 2})",
            "TypeError: strict() got an unexpected keyword argument 'd'",
        ),
        (
            "eva.strict(**{'b': 1})",
            "TypeError: strict() missing required argument: 'a'",
        ),
    ] {
        let got = run_err(&format!("{pre}{call}"));
        assert!(got.ends_with(want), "{call}: {got}");
    }
}

#[test]
fn signatures_render_like_python() {
    let mut params = vec![
        ParamSpec::required("a"),
        ParamSpec::optional("b", "1"),
        ParamSpec::keyword("c", "None"),
    ];
    assert_eq!(
        Signature::new(params.clone()).render("f"),
        "f(a, b=1, *, c=None)"
    );
    let any = Signature::any();
    assert!(any.has_varargs() && any.has_varkw());
    assert_eq!(any.render("g"), "g(*args, **kwargs)");
    // After `*args` keyword-only parameters need no bare `*`.
    params.insert(2, any.params[0].clone());
    params.push(any.params[1].clone());
    let s = Signature::new(params);
    assert_eq!(s.render("h"), "h(a, b=1, *args, c=None, **kwargs)");
    assert!(!Signature::new(vec![ParamSpec::required("x")]).has_varargs());
    assert_eq!(ParamSpec::required("x").with_doc("odd").doc, "odd");
}

#[test]
fn modules_know_their_packages_and_members() {
    let mut m = Modules::new();
    let mut d = ModuleDef::new("pkg.sub");
    d.constant("N", Value::Int(3));
    m.register(d);
    assert!(m.exists("pkg") && m.exists("pkg.sub"));
    assert!(!m.exists("pk") && !m.exists("pkg.other"));
    assert_eq!(m.names().collect::<Vec<_>>(), ["pkg.sub"]);
    assert_eq!(m.iter().count(), 1);
    let sub = m.get("pkg.sub").unwrap();
    assert_eq!(format!("{sub:?}"), "<module 'pkg.sub'>");
    assert!(matches!(sub.member_value("N"), Some(Value::Int(3))));
    assert!(sub.member_value("M").is_none());
    // A package without a module of its own imports as an empty module.
    let p = compile("import pkg.sub\nprint(pkg.sub.N)", &m).unwrap();
    let mut h = BareHost::default();
    p.run(&mut h, &m, &RunOptions::default()).unwrap();
    assert_eq!(h.out, "3\n");
    let eva = modules();
    let f = eva.get("evanalyzer").unwrap().member_value("bare").unwrap();
    assert_eq!(format::repr(&f), "<built-in function bare>");
    let Value::Native(nf) = &f else { panic!() };
    assert_eq!(format!("{nf:?}"), "<built-in function bare>");
}

#[test]
fn native_errors_keep_their_kind() {
    let e = NativeError::os_error(ExcKind::FileNotFoundError, "there");
    assert_eq!(
        (e.kind, e.message.as_str()),
        (ExcKind::FileNotFoundError, "there")
    );
    assert_eq!(NativeError::runtime_error("r").kind, ExcKind::RuntimeError);
    assert_eq!(NativeError::index_error("i").kind, ExcKind::IndexError);
    assert_eq!(NativeError::key_error("k").kind, ExcKind::KeyError);
    let m = NativeError::missing_key(Value::str("k"));
    assert_eq!((m.kind, m.message.as_str()), (ExcKind::KeyError, "'k'"));
    assert_eq!(m.clone(), m);
    assert_ne!(NativeError::missing_key(Value::str("k")), m);
}

#[test]
fn what_a_callback_raises_comes_back_unchanged() {
    let pre = "import evanalyzer as eva\n";
    assert_eq!(
        run(&format!("{pre}print(eva.apply(lambda a, b: a + b, 2, 3))")),
        "5\n"
    );
    assert_eq!(
        run(&format!(
            "{pre}def f():\n    raise KeyError('k')\ntry:\n    eva.apply(f)\nexcept KeyError as e:\n    print('caught', e)"
        )),
        "caught 'k'\n"
    );
    // The end of a run inside a callback ends the run, it is no exception.
    let mut o = RunOptions::default();
    o.limits.max_operations = Some(2000);
    let (out, r) = outcome(
        &format!(
            "{pre}def f():\n    while True:\n        pass\ntry:\n    eva.apply(f)\nexcept Exception:\n    print('caught')"
        ),
        &o,
    );
    assert_eq!(out, "");
    assert_eq!(
        r.unwrap_err().kind,
        ScriptErrorKind::Fatal(FatalKind::OperationLimit)
    );
    let (_, r) = outcome(
        &format!(
            "{pre}import sys\ntry:\n    eva.apply(sys.exit, 3)\nexcept Exception:\n    print('caught')"
        ),
        &RunOptions::default(),
    );
    assert_eq!(
        r.unwrap_err().kind,
        ScriptErrorKind::Fatal(FatalKind::Exit(3))
    );
}

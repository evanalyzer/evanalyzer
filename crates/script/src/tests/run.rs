//! # Tests: run
//!
//! Tests of the whole pipeline (source to output), the static check, the
//! limits and the debugger hooks, plus the conformance suite: every
//! script in `tests/conformance/` must print exactly what CPython printed
//! (`<name>.out`, made by the ignored `regenerate_conformance_outputs`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::*;
use std::any::Any;
use std::path::PathBuf;

#[derive(Default)]
struct TestHost {
    out: String,
    /// The line of every `print`.
    lines: Vec<u32>,
    cancel_after: Option<u32>,
    polls: u32,
    pauses: Vec<(u32, PauseReason, String, Vec<String>)>,
    actions: Vec<DebugAction>,
    /// Stop lines set while paused (handed over after the next pause).
    new_stops: Option<Vec<u32>>,
}

impl Host for TestHost {
    fn print(&mut self, text: &str, line: u32) {
        self.out.push_str(text);
        self.lines.push(line);
    }

    fn cancelled(&mut self) -> bool {
        self.polls += 1;
        self.cancel_after.is_some_and(|n| self.polls >= n)
    }

    fn pause(&mut self, pause: &Pause) -> DebugAction {
        let vars = pause
            .variables
            .iter()
            .map(|(n, v)| format!("{n}={}", format::repr(v)))
            .collect();
        self.pauses
            .push((pause.line, pause.reason, pause.function.to_string(), vars));
        if self.actions.is_empty() {
            DebugAction::Continue
        } else {
            self.actions.remove(0)
        }
    }

    fn stop_lines(&mut self) -> Option<Vec<u32>> {
        self.new_stops.take()
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A native object answering comparisons with text.
struct Probe;

impl NativeObject for Probe {
    fn type_name(&self) -> &str {
        "Probe"
    }

    fn compare(
        &self,
        op: CmpOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        let other = format::repr(other);
        Some(Ok(Value::str(&if reflected {
            format!("{other} {op:?} probe")
        } else {
            format!("probe {op:?} {other}")
        })))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn test_modules() -> Modules {
    let mut m = ModuleDef::new("evanalyzer");
    m.function(
        "gaussian_blur",
        Signature::new(vec![
            ParamSpec::optional("img", "None"),
            ParamSpec::keyword("kernel_size", "3"),
        ]),
        Doc::default(),
        |_, args| {
            let a = args.bind(
                &Signature::new(vec![
                    ParamSpec::optional("img", "None"),
                    ParamSpec::keyword("kernel_size", "3"),
                ]),
                "gaussian_blur",
            )?;
            let k = a[1].as_ref().and_then(Value::as_int).unwrap_or(3);
            if k % 2 == 0 {
                return Err(NativeError::value_error("kernel_size must be odd"));
            }
            Ok(Value::str(&format!("blurred({k})")))
        },
    );
    m.function(
        "count",
        Signature::new(vec![ParamSpec::required("name")]),
        Doc::default(),
        |ctx, args| {
            let n = ctx.host::<TestHost>().map_or(0, |h| h.out.len());
            let a = args.bind(&Signature::new(vec![ParamSpec::required("name")]), "count")?;
            Ok(Value::tuple(vec![
                a[0].clone().unwrap(),
                Value::Int(n as i64),
            ]))
        },
    );
    m.constant("VERSION", Value::Int(1));
    m.function("probe", Signature::any(), Doc::default(), |_, _| {
        Ok(Value::Object(std::rc::Rc::new(Probe)))
    });
    // How many references the first argument has: 1 when it was moved in.
    m.function("refs", Signature::any(), Doc::default(), |ctx, args| {
        let line = ctx.span.line as i64;
        let n = match &args.positional[0] {
            Value::Object(o) => std::rc::Rc::strong_count(o) as i64,
            _ => -1,
        };
        Ok(Value::tuple(vec![Value::Int(n), Value::Int(line)]))
    });
    m.function("keep", Signature::any(), Doc::default(), |_, mut args| {
        Ok(args.positional.swap_remove(0))
    });
    let mut mods = Modules::new();
    mods.register(m);
    let mut pyplot = ModuleDef::new("matplotlib.pyplot");
    pyplot.function("plot", Signature::any(), Doc::default(), |_, _| {
        Ok(Value::None)
    });
    mods.register(pyplot);
    mods
}

fn run_with(src: &str, host: &mut TestHost, options: &RunOptions) -> Result<(), ScriptError> {
    let modules = test_modules();
    let p = compile(src, &modules).unwrap_or_else(|d| {
        panic!(
            "does not compile: {}",
            d.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        )
    });
    p.run(host, &modules, options)
}

/// The printed output of `src`.
fn run(src: &str) -> String {
    let mut h = TestHost::default();
    if let Err(e) = run_with(src, &mut h, &RunOptions::default()) {
        panic!("{e}\noutput so far:\n{}", h.out);
    }
    h.out
}

/// The error `src` ends with.
fn run_err(src: &str) -> String {
    let mut h = TestHost::default();
    run_with(src, &mut h, &RunOptions::default())
        .expect_err("the script should fail")
        .to_string()
}

fn diagnostics(src: &str) -> Vec<String> {
    check(src, &test_modules())
        .iter()
        .map(|d| d.to_string())
        .collect()
}

// ------------------------------------------------------------ language

#[test]
fn arithmetic_and_printing() {
    assert_eq!(
        run("print(1 + 2 * 3, 7 // 2, -7 % 3, 2 ** 10, 10 / 4)"),
        "7 3 2 1024 2.5\n"
    );
    assert_eq!(
        run("print(0.1 + 0.2, 1e16, 1/3)"),
        "0.30000000000000004 1e+16 0.3333333333333333\n"
    );
    assert_eq!(run("print('a', 'b', sep='-', end='!')"), "a-b!");
}

#[test]
fn closures_share_cells() {
    let src = "
def counter():
    n = [0]
    def inc():
        n[0] += 1
        return n[0]
    return inc
c = counter()
c(); c()
print(c())
def outer():
    x = 1
    f = lambda: x
    x = 2
    return f()
print(outer())
";
    assert_eq!(run(src), "3\n2\n");
}

#[test]
fn comprehension_variables_do_not_leak() {
    let src = "
x = 'outer'
ys = [x * 2 for x in range(3)]
print(x, ys)
fs = [lambda: i for i in range(3)]
print([f() for f in fs])
print({k: v for k, v in zip('ab', [1, 2])}, {c for c in 'aab'})
print(sum(i for i in range(5) if i % 2))
";
    assert_eq!(
        run(src),
        "outer [0, 2, 4]\n[2, 2, 2]\n{'a': 1, 'b': 2} {'a', 'b'}\n4\n"
    );
}

#[test]
fn exceptions_are_caught_by_class() {
    let src = "
def f(d):
    try:
        return d['x']
    except KeyError as e:
        print('missing', e)
        raise ValueError('bad') from e
    finally:
        print('finally')
try:
    f({})
except (TypeError, ValueError) as e:
    print(type(e).__name__, e.args)
try:
    1 / 0
except ArithmeticError:
    print('arith')
else:
    print('no')
";
    assert_eq!(
        run(src),
        "missing 'x'\nfinally\nValueError ('bad',)\narith\n"
    );
}

#[test]
fn uncaught_errors_name_the_line() {
    assert_eq!(
        run_err("x = 1\ny = [1][5]"),
        "line 2: IndexError: list index out of range"
    );
    assert_eq!(
        run_err("def f():\n    return x\n    x = 1\nf()"),
        "line 2: UnboundLocalError: cannot access local variable 'x' where it is not associated with a value"
    );
    assert_eq!(run_err("raise KeyError('k')"), "line 1: KeyError: 'k'");
    assert_eq!(run_err("assert 1 == 2"), "line 1: AssertionError");
    assert_eq!(
        run_err("def f(a, b=1):\n    pass\nf(1, 2, 3)"),
        "line 3: TypeError: f() takes from 1 to 2 positional arguments but 3 were given"
    );
}

#[test]
fn integer_overflow_is_an_error() {
    assert!(run_err("print(2 ** 64)").contains("OverflowError"));
    assert!(run_err("x = 9223372036854775807\nx += 1").contains("OverflowError"));
}

#[test]
fn aliasing_matches_python() {
    let src = "
a = [1]
b = a
b += [2]
b.append(3)
print(a, a is b)
t = (a, 1)
a.append(4)
print(t)
s = {1}
s |= {2}
print(s)
";
    assert_eq!(run(src), "[1, 2, 3] True\n([1, 2, 3, 4], 1)\n{1, 2}\n");
}

#[test]
fn unpacking_and_slicing() {
    let src = "
a, *b, c = range(5)
print(a, b, c)
x = list(range(10))
print(x[::3], x[-3:], x[8:2:-2])
x[1:4] = ['a']
del x[::2]
print(x, 'héllo'[1:3], 'abc'[::-1])
";
    assert_eq!(
        run(src),
        "0 [1, 2, 3] 4\n[0, 3, 6, 9] [7, 8, 9] [8, 6, 4]\n['a', 5, 7, 9] él cba\n"
    );
}

// ------------------------------------------------------------ modules

#[test]
fn module_functions_are_called_by_name() {
    let src = "
import evanalyzer as eva
from evanalyzer import gaussian_blur as gb
print(eva.gaussian_blur(kernel_size=5), gb(), eva.VERSION)
try:
    eva.gaussian_blur(kernel_size=4)
except ValueError as e:
    print('error:', e)
print(eva.count('x'))
";
    assert_eq!(
        run(src),
        "blurred(5) blurred(3) 1\nerror: kernel_size must be odd\n('x', 55)\n"
    );
}

#[test]
fn star_import_binds_public_members() {
    assert_eq!(
        run("from evanalyzer import *\nprint(gaussian_blur(kernel_size=7))"),
        "blurred(7)\n"
    );
}

#[test]
fn packages_resolve_to_submodules() {
    assert_eq!(
        run(
            "import matplotlib.pyplot as plt\nimport matplotlib.pyplot\nprint(plt.plot(1), matplotlib.pyplot.plot())"
        ),
        "None None\n"
    );
}

#[test]
fn references_list_the_commands_used() {
    let m = test_modules();
    let p = compile(
        "import evanalyzer as eva\neva.gaussian_blur()\nx = eva.VERSION",
        &m,
    )
    .ok()
    .unwrap();
    let names: Vec<String> = p
        .references()
        .iter()
        .map(|r| format!("{}.{}", r.module, r.member))
        .collect();
    assert_eq!(names, ["evanalyzer.gaussian_blur", "evanalyzer.VERSION"]);
}

// ------------------------------------------------------------ static check

#[test]
fn static_check_finds_every_problem_before_running() {
    let d = diagnostics(
        "import evanalyzer as eva\nimport pandas\nprint(prnt)\neva.gausian_blur()\neva.gaussian_blur(kernal_size=3)\neva.count()\n",
    );
    assert_eq!(
        d,
        [
            "line 2, column 8: module 'pandas' is not supported internally",
            "line 3, column 7: name 'prnt' is not defined - did you mean 'print'?",
            "line 4, column 1: module 'evanalyzer' has no attribute 'gausian_blur' - did you mean 'gaussian_blur'?",
            "line 5, column 19: gaussian_blur() got an unexpected keyword argument 'kernal_size' - did you mean 'kernel_size'?",
            "line 6, column 1: count() missing required argument: 'name'",
        ]
    );
}

#[test]
fn unsupported_syntax_is_refused_with_its_place() {
    assert_eq!(
        diagnostics("class A:\n    pass"),
        ["line 1, column 1: 'class' is not supported internally"]
    );
    let d = diagnostics("x = 1\ndef f():\n    global x\n");
    assert_eq!(d.len(), 1);
    assert!(d[0].starts_with("line 3"), "{d:?}");
    assert!(diagnostics("open('x')")[0].contains("name 'open' is not defined"));
    assert!(diagnostics("x = (y := 1)")[0].contains("not supported internally"));
}

#[test]
fn control_flow_errors_are_static() {
    assert_eq!(
        diagnostics("break"),
        ["line 1, column 1: 'break' outside loop"]
    );
    assert_eq!(
        diagnostics("return 1"),
        ["line 1, column 1: 'return' outside function"]
    );
    assert!(diagnostics("for i in range(3):\n    def f():\n        continue").len() == 1);
}

#[test]
fn names_defined_later_in_a_function_are_fine() {
    assert_eq!(
        run("def f():\n    return g()\ndef g():\n    return 1\nprint(f())"),
        "1\n"
    );
}

// ------------------------------------------------------------ limits

#[test]
fn endless_loops_hit_the_operation_cap() {
    let mut h = TestHost::default();
    let mut o = RunOptions::default();
    o.limits.max_operations = Some(10_000);
    let e = run_with("while True:\n    pass", &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::OperationLimit));
    assert_eq!(e.line, 2);
}

#[test]
fn the_operation_cap_is_not_catchable() {
    let mut h = TestHost::default();
    let mut o = RunOptions::default();
    o.limits.max_operations = Some(1000);
    let e = run_with(
        "try:\n    while True:\n        pass\nexcept Exception:\n    print('caught')",
        &mut h,
        &o,
    )
    .unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::OperationLimit));
    assert_eq!(h.out, "");
}

/// Each within the size limits, together more than the memory limit - also
/// in one operation, and not to be caught.
#[test]
fn the_memory_of_all_values_is_capped() {
    let big = "b = [0] * 100000\n";
    for (what, source) in [
        (
            "lists",
            "x = []\nfor i in range(10000):\n    x.append([0] * 100000)",
        ),
        (
            "one literal",
            &format!("{big}x = [{}]", "b[:], ".repeat(1000)),
        ),
        (
            "arguments",
            &format!("{big}x = max({})", "b[:], ".repeat(1000)),
        ),
        (
            "copies",
            &format!("{big}x = [list(b) for i in range(10000)]"),
        ),
        (
            "tuples",
            &format!("{big}x = [tuple(b) for i in range(10000)]"),
        ),
        (
            "iterators",
            &format!("{big}x = [iter(tuple(b)) for i in range(10000)]"),
        ),
        (
            "growing lists",
            &format!("{big}x = [[] for i in range(10000)]\nfor y in x:\n    y += b"),
        ),
        (
            "extended lists",
            &format!("{big}x = [[] for i in range(10000)]\nfor y in x:\n    y.extend(b)"),
        ),
        (
            "slices set",
            &format!("{big}x = [[] for i in range(10000)]\nfor y in x:\n    y[0:0] = b"),
        ),
        (
            "dicts",
            "d = {i: i for i in range(10000)}\nx = [d.copy() for i in range(10000)]",
        ),
        (
            "updated dicts",
            "d = {i: i for i in range(10000)}\nx = [{} for i in range(10000)]\nfor y in x:\n    y.update(d)",
        ),
        (
            "sets",
            "d = set(range(10000))\nx = [d | {i} for i in range(10000)]",
        ),
        (
            "texts",
            "t = 'a' * 1000000\nx = [t + str(i) for i in range(10000)]",
        ),
        (
            "upper",
            "t = 'a' * 1000000\nx = [t.upper() for i in range(10000)]",
        ),
        (
            "caught",
            "x = []\ntry:\n    while True:\n        x.append([0] * 100000)\nexcept Exception:\n    print('caught')",
        ),
        (
            "a list in itself",
            "a = [0] * 1000\nb = [a] * 1000\nc = [b] * 1000\nt = str(c)\nt = 1",
        ),
        ("a wide text", "t = f'{1:>99999999999}'\nt = 1"),
    ] {
        let mut h = TestHost::default();
        let e = run_with(source, &mut h, &RunOptions::default()).expect_err(what);
        let refused = e.kind == ScriptErrorKind::Fatal(FatalKind::MemoryLimit)
            || (what == "a wide text" && e.message.contains("too large"));
        assert!(refused, "{what}: {e:?}");
        assert!(e.line > 0, "{what}");
        assert_eq!(h.out, "", "{what}");
    }
    let e = run_err("x = ('a' * 1000000).replace('a', 'b' * 1000000)");
    assert!(e.contains("string too long"), "{e}");
}

/// The next run starts from nothing, and export scripts have no cap.
#[test]
fn the_memory_is_counted_per_run() {
    let source = "x = [[0] * 100000 for i in range(20)]\nprint(len(x))";
    for _ in 0..5 {
        assert_eq!(run(source), "20\n");
    }
    let mut o = RunOptions::default();
    o.limits.max_memory = Some(1 << 20);
    assert!(run_with(source, &mut TestHost::default(), &o).is_err());
    o.limits = Limits::unlimited_operations();
    assert!(run_with(source, &mut TestHost::default(), &o).is_ok());
}

#[test]
fn cancelling_ends_the_run() {
    let mut h = TestHost {
        cancel_after: Some(3),
        ..TestHost::default()
    };
    let mut o = RunOptions::default();
    o.limits.max_operations = None;
    let e = run_with("while True:\n    pass", &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Cancelled));
    assert_eq!(h.polls, 3);
}

#[test]
fn deep_recursion_is_a_recursion_error() {
    let e = run_err("def f(n):\n    return f(n + 1)\nf(0)");
    assert_eq!(
        e,
        "line 2: RecursionError: maximum recursion depth exceeded"
    );
    assert_eq!(
        run("def f(n):\n    return 0 if n == 0 else 1 + f(n - 1)\nprint(f(60))"),
        "60\n"
    );
}

#[test]
fn export_limits_allow_deep_recursion_without_a_stack_overflow() {
    let mut h = TestHost::default();
    let o = RunOptions {
        limits: Limits::unlimited_operations(),
        ..RunOptions::default()
    };
    let src = "def f(n):\n    if n == 0:\n        return 0\n    return 1 + f(n - 1)\nprint(f(40))";
    if let Err(e) = run_with(src, &mut h, &o) {
        panic!("{e}, peak {}", crate::interp::STACK_PEAK.with(|p| p.get()));
    }
    let per_level = crate::interp::STACK_PEAK.with(|p| p.get()) / 40;
    eprintln!("stack per call level: {per_level} bytes");
    let src = "def f(n):\n    if n == 0:\n        return 0\n    return 1 + f(n - 1)\nf(100000)";
    let e = run_with(src, &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::RecursionError));
}

#[test]
fn the_deepest_allowed_nesting_runs() {
    let src = format!("x = {}1{}\nprint(x)", "(".repeat(45), ")".repeat(45));
    assert_eq!(run(&src), "1\n");
    let src = format!("x = [{}1{}]\nprint(x)", "[".repeat(45), "]".repeat(45));
    assert!(run(&src).starts_with("[[[[[[[[[[[["));
}

#[test]
fn huge_collections_are_refused() {
    let mut h = TestHost::default();
    let mut o = RunOptions::default();
    o.limits.max_collection_len = 1000;
    let e = run_with("x = [0] * 2000", &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::OverflowError));
    let e = run_with("x = [i for i in range(5000)]", &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::OverflowError));
    o.limits.max_string_len = 100;
    let e = run_with("s = 'ab' * 60", &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::OverflowError));
}

// ------------------------------------------------------------ debugger

const DEBUGGEE: &str = "x = 1
def f(a):
    b = a * 2
    return b
for i in range(2):
    y = f(i)
print(y)
";

fn debug(breakpoints: &[u32], actions: &[DebugAction]) -> TestHost {
    let mut h = TestHost {
        actions: actions.to_vec(),
        ..TestHost::default()
    };
    let o = RunOptions {
        breakpoints: breakpoints.to_vec(),
        ..RunOptions::default()
    };
    assert!(run_with(DEBUGGEE, &mut h, &o).is_ok());
    h
}

#[test]
fn breakpoints_pause_on_every_pass() {
    let h = debug(&[6], &[]);
    let lines: Vec<u32> = h.pauses.iter().map(|p| p.0).collect();
    assert_eq!(lines, [6, 6]);
    assert_eq!(h.pauses[1].3, ["x=1", "i=1", "y=0"]);
    assert_eq!(h.out, "2\n");
}

#[test]
fn breakpoints_in_functions_show_locals() {
    let h = debug(&[4], &[]);
    assert_eq!(h.pauses.len(), 2);
    assert_eq!(h.pauses[0].2, "f");
    assert_eq!(h.pauses[0].3, ["a=0", "b=0"]);
}

#[test]
fn step_over_stays_in_the_frame_and_step_into_enters_calls() {
    let h = debug(
        &[6],
        &[
            DebugAction::StepOver,
            DebugAction::StepOver,
            DebugAction::Continue,
        ],
    );
    let lines: Vec<u32> = h.pauses.iter().map(|p| p.0).collect();
    // 6 (bp), step over -> 5 (next iteration), step over -> 6, continue.
    assert_eq!(lines, [6, 5, 6]);
    let h = debug(&[6], &[DebugAction::StepInto, DebugAction::Continue]);
    let lines: Vec<(u32, String)> = h.pauses.iter().map(|p| (p.0, p.2.clone())).collect();
    assert_eq!(lines[1], (3, "f".to_string()));
}

#[test]
fn step_out_pauses_in_the_caller_and_continues_at_the_top() {
    // In f (line 4): out -> the caller's next line (the loop, 5), then out
    // at the top level runs on to the breakpoint's next pass.
    let h = debug(&[4], &[DebugAction::StepOut, DebugAction::StepOut]);
    let lines: Vec<(u32, String)> = h.pauses.iter().map(|p| (p.0, p.2.clone())).collect();
    assert_eq!(
        lines,
        [
            (4, "f".to_string()),
            (5, "<script>".to_string()),
            (4, "f".to_string())
        ]
    );
}

#[test]
fn stop_ends_the_run() {
    let mut h = TestHost {
        actions: vec![DebugAction::Stop],
        ..TestHost::default()
    };
    let o = RunOptions {
        breakpoints: vec![3],
        ..RunOptions::default()
    };
    let e = run_with(DEBUGGEE, &mut h, &o).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::Stopped));
    assert_eq!(h.out, "");
}

#[test]
fn stops_set_while_paused_are_hit_after_continue() {
    let src = "a = 1\nb = 2\nc = 3\nd = 4\n";
    let mut h = TestHost {
        new_stops: Some(vec![4]),
        ..TestHost::default()
    };
    let o = RunOptions {
        breakpoints: vec![1],
        ..RunOptions::default()
    };
    run_with(src, &mut h, &o).unwrap();
    let lines: Vec<u32> = h.pauses.iter().map(|p| p.0).collect();
    assert_eq!(lines, [1, 4], "line 1 no longer stops, line 4 does");
}

// ------------------------------------------------------------ conformance

fn conformance_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance")
}

fn name_of(script: &std::path::Path) -> String {
    script.file_name().unwrap().to_string_lossy().to_string()
}

fn conformance_scripts() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(conformance_dir())
        .expect("tests/conformance exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    v.sort();
    v
}

#[test]
fn conformance_scripts_print_what_cpython_prints() {
    let scripts = conformance_scripts();
    assert!(!scripts.is_empty());
    let mut failures = Vec::new();
    for script in scripts {
        let src = std::fs::read_to_string(&script).unwrap();
        let expected = std::fs::read_to_string(script.with_extension("out"))
            .unwrap_or_else(|_| panic!("{} has no .out file", script.display()));
        let mut modules = Modules::new();
        crate::register_stdlib(
            &mut modules,
            &crate::StdlibOptions {
                argv: vec![name_of(&script)],
            },
        );
        let mut h = TestHost::default();
        let result = match compile(&src, &modules) {
            Ok(p) => p
                .run(
                    &mut h,
                    &modules,
                    &RunOptions {
                        dunder_name: Some("__main__".into()),
                        ..RunOptions::default()
                    },
                )
                .map_err(|e| e.to_string()),
            Err(d) => Err(d
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")),
        };
        let name = script.file_name().unwrap().to_string_lossy().to_string();
        if let Err(e) = result {
            failures.push(format!("{name}: {e}"));
            continue;
        }
        if h.out != expected {
            let line = h
                .out
                .lines()
                .zip(expected.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(h.out.lines().count().min(expected.lines().count()));
            failures.push(format!(
                "{name}: output differs at line {}\n  got:      {:?}\n  expected: {:?}",
                line + 1,
                h.out.lines().nth(line).unwrap_or("<end>"),
                expected.lines().nth(line).unwrap_or("<end>"),
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Writes `<name>.out` for every script, by running it in CPython.
#[test]
#[ignore = "needs python3; run after adding or changing a conformance script"]
fn regenerate_conformance_outputs() {
    for script in conformance_scripts() {
        let out = std::process::Command::new("python3")
            .arg("-I")
            .arg(&script)
            .output()
            .expect("python3 runs");
        assert!(
            out.status.success(),
            "{}: {}",
            script.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::write(script.with_extension("out"), out.stdout).unwrap();
    }
}

#[test]
fn print_and_native_calls_know_their_line() {
    let mut h = TestHost::default();
    run_with(
        "import evanalyzer as eva\nprint('a')\n\nx = eva.refs(eva.probe())\nprint(x)\n",
        &mut h,
        &RunOptions::default(),
    )
    .unwrap();
    assert_eq!(h.out, "a\n(1, 4)\n");
    assert_eq!(h.lines, vec![2, 5]);
}

#[test]
fn a_value_moves_into_a_call_on_its_last_use() {
    let src = "import evanalyzer as eva
p = eva.probe()
p = eva.refs(p)
print(p)
q = eva.probe()
r = eva.refs(q)
print(r[0])
def f():
    a = eva.probe()
    a = eva.refs(a)
    b = eva.probe()
    b = eva.refs(b, b)
    c = eva.probe()
    try:
        c = eva.refs(c)
    except ValueError:
        pass
    return a[0], b[0], c[0]
print(f())
";
    // Moved; kept (other target); moved in a function, used twice, in try.
    assert_eq!(run(src), "(1, 3)\n2\n(1, 3, 2)\n");
}

#[test]
fn a_global_moves_only_when_nothing_else_runs() {
    let src = "import evanalyzer as eva
def g():
    return 0
p = eva.probe()
p = eva.refs(p, g())
print(p[0])
p = eva.probe()
p = eva.keep(p)
print(type(p).__name__)
";
    assert_eq!(run(src), "2\nProbe\n");
}

#[test]
fn native_objects_answer_comparisons() {
    let src = "import evanalyzer as eva
p = eva.probe()
print(p < 5)
print(2 >= p)
print(p == p, p is p)
";
    assert_eq!(
        run(src),
        "probe Lt 5\n2 GtE probe\nprobe Eq <Probe object> True\n"
    );
}

#[test]
fn a_call_with_module_calls_in_its_arguments_is_recorded_too() {
    let src = "import evanalyzer as eva\neva.gaussian_blur(eva.gaussian_blur(), kernel_size=5)\n";
    let p = compile(src, &test_modules()).unwrap();
    let outer = p
        .references()
        .iter()
        .find(|r| r.span.col == 1 && r.span.line == 2)
        .unwrap();
    let call = outer.call.as_deref().expect("the outer call is recorded");
    assert_eq!(call.keywords[0].1, Lit::Int(5));
    assert_eq!(call.args, vec![Lit::Other]);
}

#[test]
fn top_level_tells_calls_from_other_statements() {
    let src = "import evanalyzer as eva\nfrom evanalyzer import count\neva.gaussian_blur()\nx = 1\nif x:\n    count(\"a\")\n";
    let p = compile(src, &test_modules()).unwrap();
    let top = p.top_level();
    assert_eq!(top.len(), 5);
    assert_eq!(&top[..2], &[TopLevel::Import, TopLevel::Import]);
    let TopLevel::Call(span) = top[2] else {
        panic!("{top:?}")
    };
    // The span its CallSite has.
    assert!(
        p.references()
            .iter()
            .any(|r| r.call.as_ref().is_some_and(|c| c.span == span))
    );
    assert!(matches!(top[3], TopLevel::Other(s) if s.line == 4));
    assert!(matches!(top[4], TopLevel::Other(s) if s.line == 5));
}

#[test]
fn references_record_what_a_call_passes() {
    let src = "import evanalyzer as eva
from evanalyzer import gaussian_blur
x = eva.gaussian_blur(None, kernel_size=-5)
y = gaussian_blur(kernel_size=[1, (2.5, 'a')])
eva.gaussian_blur(*[x])
def f(v):
    return eva.gaussian_blur(v, kernel_size=v + 1)
";
    let p = compile(src, &test_modules()).unwrap();
    let calls: Vec<&CallSite> = p
        .references()
        .iter()
        .filter_map(|r| r.call.as_deref())
        .collect();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0].args, vec![Lit::None]);
    assert_eq!(calls[0].keywords[0].0.as_ref(), "kernel_size");
    assert_eq!(calls[0].keywords[0].1, Lit::Int(-5));
    assert_eq!(calls[0].target.as_deref(), Some("x"));
    assert!(!calls[0].in_function);
    assert_eq!(
        calls[1].keywords[0].1,
        Lit::List(vec![
            Lit::Int(1),
            Lit::Tuple(vec![Lit::Float(2.5), Lit::Str("a".into())])
        ])
    );
    assert_eq!(calls[1].target.as_deref(), Some("y"));
    assert!(calls[1].keywords[0].1.is_known());
    assert!(calls[2].has_splat);
    assert_eq!(calls[2].target, None);
    assert!(calls[3].in_function);
    assert_eq!(calls[3].args, vec![Lit::Name("v".into())]);
    assert_eq!(calls[3].keywords[0].1, Lit::Other);
}

/// What an export script can import.
fn hostile_modules() -> Modules {
    let mut m = Modules::new();
    register_stdlib(&mut m, &StdlibOptions { argv: Vec::new() });
    register_pandas(&mut m);
    register_matplotlib(&mut m);
    register_scipy(&mut m);
    m
}

/// Runs `source` as an export does, on a thread with the app's stack.
fn run_hostile(source: &str, max_memory: Option<usize>) -> Result<String, ScriptError> {
    let source = source.to_string();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let mut h = TestHost::default();
            let mut o = RunOptions::default();
            o.limits = Limits::unlimited_operations();
            o.limits.max_memory = max_memory;
            let m = hostile_modules();
            let program = compile(&source, &m).expect("compiles");
            program.run(&mut h, &m, &o).map(|()| h.out)
        })
        .unwrap()
        .join()
        .expect("no panic")
}

#[test]
fn values_nested_without_end_dont_overflow_the_stack() {
    let nest = "a = []\nfor i in range(200000):\n    a = [a]\n";
    let tuples = "a = ()\nfor i in range(200000):\n    a = (a,)\n";
    let dicts = "a = {}\nfor i in range(200000):\n    a = {1: a}\n";
    // Dropping them is fine, in every container.
    for source in [nest, tuples, dicts] {
        assert_eq!(
            run_hostile(&format!("{source}a = None\nprint('ok')"), None).unwrap(),
            "ok\n"
        );
    }
    let maps = "a = [1]\nfor i in range(100000):\n    a = map(str, a)\n";
    assert_eq!(
        run_hostile(&format!("{maps}a = None\nprint('ok')"), None).unwrap(),
        "ok\n"
    );
    let e = run_hostile(&format!("{maps}print(list(a))"), None).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::RecursionError));
    let both = format!("{nest}b = []\nfor i in range(200000):\n    b = [b]\n");
    for source in [
        format!("{nest}print(a)"),
        format!("{nest}x = str(a)"),
        format!("{nest}x = f'{{a}}'"),
        format!("{both}x = a == b"),
        format!("{both}x = a < b"),
        format!("{tuples}x = {{a: 1}}"),
        format!("{tuples}x = hash(a)"),
        format!("{tuples}x = isinstance(1, a)"),
        format!("{nest}import json\nx = json.dumps(a)"),
        "a = []\na.append(a)\nb = []\nb.append(b)\nx = a == b".to_string(),
    ] {
        let e = run_hostile(&source, None).unwrap_err();
        let last = source.lines().last().unwrap();
        assert_eq!(
            e.kind,
            ScriptErrorKind::Fatal(FatalKind::NestingLimit),
            "{last}: {e}"
        );
        assert_eq!(e.line as usize, source.lines().count(), "{last}: {e}");
    }
}

#[test]
fn a_host_shows_any_value() {
    // 2^40 items printed, 40 lists in memory.
    let mut wide = Value::list(vec![Value::Int(0)]);
    for _ in 0..40 {
        wide = Value::list(vec![wide.clone(), wide]);
    }
    assert!((1 << 20..16 << 20).contains(&repr(&wide).len()));
    let mut deep = Value::list(Vec::new());
    for _ in 0..1000 {
        deep = Value::list(vec![deep]);
    }
    assert!(repr(&deep).starts_with("[[[["));
    assert_eq!(repr(&Value::Int(1)), "1");
}

#[test]
fn values_nested_deeply_still_work() {
    let source = "a = []\nfor i in range(150):\n    a = [a]\nprint(len(str(a)), a == a[:])";
    assert_eq!(run(source), "302 True\n");
}

#[test]
fn the_longest_chain_runs_in_the_deepest_call() {
    // The tallest tree, evaluated where the calls have used their stack.
    let source = format!(
        "def f(n):\n    try:\n        return f(n + 1)\n    except RecursionError:\n        return 1{}\nprint(f(0))",
        "+1".repeat(240)
    );
    assert_eq!(run_hostile(&source, None).unwrap(), "241\n");
    let source = format!(
        "def g(x):\n    return x\ndef f(n):\n    {}f(n + 1){}\nf(0)",
        "g(".repeat(40),
        ")".repeat(40)
    );
    let e = run_hostile(&source, None).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Exception(ExcKind::RecursionError));
}

#[test]
fn huge_single_values_are_refused() {
    for source in [
        "x = '{:>99999999999}'.format(1)",
        "x = f'{1:.99999999f}'",
        "x = '%99999999999d' % 1",
        "import json\nx = json.dumps([1], indent=99999999999)",
        "import matplotlib.pyplot as plt\nplt.hist([1, 2], bins=10**10)",
        "import matplotlib.pyplot as plt\nplt.subplots(10**5, 10**5)",
        "import statistics\nstatistics.quantiles([1], n=10**12)",
    ] {
        let e = run_hostile(source, None).unwrap_err();
        assert!(
            matches!(e.kind, ScriptErrorKind::Exception(_)),
            "{source}: {e}"
        );
    }
    assert_eq!(
        run_hostile("print(round(5, -10**18), round(5.0, -10**18))", None).unwrap(),
        "0 0.0\n"
    );
}

#[test]
fn tables_count_as_memory() {
    let source = "import pandas as pd\ndf = pd.DataFrame({'a': [1.5] * 100000})\n\
         keep = []\nwhile True:\n    df = pd.concat([df, df])\n    keep.append(df)";
    let e = run_hostile(source, Some(64 << 20)).unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::MemoryLimit));
    assert_eq!(e.line, 5);
}

/// Gives more memory `steps` times.
struct GenerousHost {
    steps: u32,
    asked: u32,
}

impl Host for GenerousHost {
    fn print(&mut self, _text: &str, _line: u32) {}

    fn more_memory(&mut self, created: usize) -> Option<usize> {
        self.asked += 1;
        (self.asked <= self.steps).then_some(created + (1 << 20))
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[test]
fn past_the_limit_the_host_is_asked_for_memory() {
    let mut o = RunOptions::default();
    o.limits = Limits::unlimited_operations();
    o.limits.max_memory = Some(1 << 20);
    o.limits.memory_from_host = true;
    let run = |source: &str, steps: u32| {
        let m = hostile_modules();
        let program = compile(source, &m).unwrap();
        let mut host = GenerousHost { steps, asked: 0 };
        let r = program.run(&mut host, &m, &o);
        (r, host.asked)
    };
    let (r, asked) = run(
        "x = []\nfor i in range(50):\n    x.append([0] * 10000)",
        100,
    );
    assert!(r.is_ok());
    assert!((5..=20).contains(&asked), "{asked}");
    let (r, asked) = run("x = []\nwhile True:\n    x.append([0] * 10000)", 3);
    let e = r.unwrap_err();
    assert_eq!(e.kind, ScriptErrorKind::Fatal(FatalKind::MemoryLimit));
    assert!(e.message.contains("than the computer has left"), "{e}");
    assert_eq!(asked, 4);
    // A single huge text is refused without asking.
    let (r, asked) = run("x = f'{1:>60000000}' * 1000", 100);
    assert!(r.is_err());
    assert!(asked < 100);
}

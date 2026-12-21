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
fn an_invalid_except_class_is_an_error_of_its_line() {
    assert_eq!(
        run_err("try:\n    1 / 0\nexcept 1:\n    pass"),
        "line 3: TypeError: catching classes that do not inherit from BaseException is not allowed"
    );
    // A class that matches is still fine, and an error of the body keeps its line.
    assert_eq!(
        run("try:\n    1 / 0\nexcept (ValueError, ZeroDivisionError):\n    print('caught')"),
        "caught\n"
    );
}

#[test]
fn z_is_only_for_floats() {
    assert_eq!(
        run_err("format(1, 'z')"),
        "line 1: ValueError: Negative zero coercion (z) not allowed in integer format specifier"
    );
    assert_eq!(
        run_err("format('a', 'z')"),
        "line 1: ValueError: Negative zero coercion (z) not allowed in string format specifier"
    );
    assert_eq!(
        run("print(format(-0.0, 'z.1f'), format(1, 'zf'))"),
        "0.0 1.000000\n"
    );
}

#[test]
fn iterators_and_views_have_the_type_names_of_python() {
    assert_eq!(
        run(
            "print(type(iter([])).__name__, type(iter(())).__name__, type(iter(range(2))).__name__, \
             type({}.keys()).__name__, type({}.values()).__name__, type({}.items()).__name__)\n\
             print(type(iter([])) == type(iter([1])), type({}.keys()) == type({}.values()))"
        ),
        "list_iterator tuple_iterator range_iterator dict_keys dict_values dict_items\nTrue False\n"
    );
}

#[test]
fn repr_escapes_what_python_does_not_print() {
    assert_eq!(
        run(
            "print(repr('\\u0378'), repr('\\u00e9'), repr('\\u200b'), repr('\\u3000'), \
             repr('\\U000e0001'), repr('\\U0001f600'), repr('\\u00a0'), repr('\\x7f'), repr(' ~'))"
        ),
        "'\\u0378' 'é' '\\u200b' '\\u3000' '\\U000e0001' '😀' '\\xa0' '\\x7f' ' ~'\n"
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

// ------------------------------------------------------------ edge cases against CPython

/// The output of a script, or how it fails (to compile or to run).
fn outcome(src: &str) -> Result<String, String> {
    let modules = test_modules();
    let p = compile(src, &modules).map_err(|d| {
        format!(
            "does not compile: {}",
            d.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        )
    })?;
    let mut h = TestHost::default();
    match p.run(&mut h, &modules, &RunOptions::default()) {
        Ok(()) => Ok(h.out),
        Err(e) => Err(e.to_string()),
    }
}

/// Scripts and what CPython 3.12 prints for them.
const PRINTS_LIKE_CPYTHON: &[(&str, &str)] = &[
    (
        "x = list(range(5))\ndel x[::-2]\nprint(x)\ny = list(range(5))\ny[::-2] = 'abc'\nprint(y)",
        "[1, 3]\n['c', 1, 'b', 3, 'a']\n",
    ),
    (
        "print([1, 2, 3][True], 'abc'[-1], (1, 2)[-2:], [1, 2, 3][-100:100])",
        "2 c (1, 2) [1, 2, 3]\n",
    ),
    (
        "def f(**k):\n    return k\nprint(f(a=1, **{'b': 2}))",
        "{'a': 1, 'b': 2}\n",
    ),
    (
        "x = [1]\nx[0] += 5\nd = {'a': 1}\nd['a'] -= 3\nprint(x, d)",
        "[6] {'a': -2}\n",
    ),
    ("a = b = [1]\na[0] = 2\nprint(b)", "[2]\n"),
    (
        "for (a, b) in [(1, 2), (3, 4)]:\n    print(a + b)",
        "3\n7\n",
    ),
    ("i = 5\nfor i in []:\n    pass\nelse:\n    print(i)", "5\n"),
    (
        "def f(x, y=[]):\n    y.append(x)\n    return y\nf(1)\nprint(f(2))",
        "[1, 2]\n",
    ),
    (
        "print(list(map(lambda a, b: a * b, [1, 2], [3, 4])), list(zip(*[(1, 2), (3, 4)])))",
        "[3, 8] [(1, 3), (2, 4)]\n",
    ),
    (
        "print([x for x in range(10) if x % 2 if x % 3], [(x, y) for x in range(2) for y in range(x)])",
        "[1, 5, 7] [(1, 0)]\n",
    ),
    (
        "print((5).bit_length(), True.bit_length(), (1.5).is_integer(), ''.capitalize(), 'abc'.strip('xyz'), 'ab'.startswith(('x', 'y')), 'abc'.rpartition('b'))",
        "3 1 False  abc False ('a', 'b', 'c')\n",
    ),
    (
        "print(sorted([2, 1, 2, 3, 1, 3, 2]), sorted('hello world'))",
        "[1, 1, 2, 2, 2, 3, 3] [' ', 'd', 'e', 'h', 'l', 'l', 'l', 'o', 'o', 'r', 'w']\n",
    ),
    (
        "print('a\\tbc\\td'.expandtabs(), 'x\\ty'.expandtabs(2))",
        "a       bc      d x y\n",
    ),
    (
        "x = [1, 2]\nx.extend(range(3))\ns = {1}\ns.update(range(3), [9])\nprint(x, sorted(s))",
        "[1, 2, 0, 1, 2] [0, 1, 2, 9]\n",
    ),
    (
        "try:\n    raise ModuleNotFoundError('m')\nexcept ImportError as e:\n    print(type(e).__name__, e)",
        "ModuleNotFoundError m\n",
    ),
    (
        "print(ValueError('a') == ValueError('a'), [ValueError] == [ValueError])",
        "False True\n",
    ),
    (
        "print([1] == (1,), {1: 2} == {1: 3}, {1: 2} == {2: 2}, {1: [2]} == {1: [2]})",
        "False False False True\n",
    ),
    (
        "d = {1: 2}\nprint(d.keys() == {1}, d.items() == {(1, 2)}, d.values() == d.values(), {1, 2} == d.keys())",
        "True True False False\n",
    ),
    (
        "print({1} < {1, 2}, {1, 2} > {1}, {1} <= {1}, {1} < {2}, {1} > {2}, {1: 0}.keys() < {1, 2})",
        "True True True False False True\n",
    ),
    (
        "print(range(0) == range(5, 5), range(1, 2) == range(1, 5, 10), range(0, 6, 2) == range(0, 5, 2), range(3) == range(1, 3))",
        "True True True False\n",
    ),
    (
        "print(1 < 1.5, 2 > float('inf'), 3 < float('-inf'), 1 < float('nan'), 2**62 < 1e19, -2**62 > -1e19, 5 == 5.0, True < 1.5)",
        "True False False False True True True True\n",
    ),
    (
        "print(7.5 // 0.5, -7.5 // 2.5, 0.0 // -1.0, divmod(-0.0, 1.0), 5.0 % -3.0, -5.0 % 3.0, 1e308 * 10 // 1 if False else 1)",
        "15.0 -3.0 -0.0 (-0.0, 0.0) -1.0 1.0 1\n",
    ),
    (
        "print(2.0 ** -1, (-2.0) ** 2, 4 ** 0.5, 0 ** 0.0, (-8.0) ** 3)",
        "0.5 4.0 2.0 1.0 -512.0\n",
    ),
    (
        "print(16 >> 70, -16 >> 70, 0 << 100, 3 >> 1, 9007199254740993 / 1, 2**60 / 3)",
        "0 -1 0 1 9007199254740992.0 3.843071682022823e+17\n",
    ),
    (
        "print([[1, 2], [1, 3]] < [[1, 3]], (1, 'a') < (1, 'b'), [1, 2] <= [1, 2], (2,) > (1, 5))",
        "True True True True\n",
    ),
    (
        "print(hash(1) == hash(True), {(1, (2, 3)): 4}[(1, (2, 3))], {1.0: 'f'}[1])",
        "True 4 f\n",
    ),
    (
        "x = [3, 1, 2]\nprint(sorted(x, key=lambda v: (v % 2, v)), max(x, key=lambda v: -v), min('bca', default='z'))",
        "[2, 1, 3] 1 a\n",
    ),
    (
        "def f(): pass\nprint(type(f).__name__, f.__name__, len.__name__)",
        "function f len\n",
    ),
    (
        "print(type(...).__name__, ..., repr(...))",
        "ellipsis Ellipsis Ellipsis\n",
    ),
    (
        "print(repr(len), type(len).__name__)",
        "<built-in function len> builtin_function_or_method\n",
    ),
    (
        "print(bool(set()), bool({1}), bool({}.keys()), bool({1: 1}.values()), bool(len))",
        "False True False True True\n",
    ),
    (
        "print(True == True, (1, 2) == (1, 2), () is (), len is len)",
        "True True True True\n",
    ),
    (
        "print(repr('\\x00\\x7f\\U000f0000  \\xad'))",
        "'\\x00\\x7f\\U000f0000\\u2028 \\xad'\n",
    ),
    (
        "print(repr('a\\'b'), repr(\"a'b\\\"c\"))",
        "\"a'b\" 'a\\'b\"c'\n",
    ),
    (
        "s = {len, print}\nprint(len in s, abs in s)",
        "True False\n",
    ),
    (
        "d = {len: 1, ...: 2, int: 3}\nprint(d[len], d[...], d[int])",
        "1 2 3\n",
    ),
    ("def f(): pass\nd = {f: 1}\nprint(d[f], f in d)", "1 True\n"),
    ("e = ValueError('x')\nd = {e: 1}\nprint(d[e])", "1\n"),
    (
        "t = (1, [2])\nprint(t == (1, [2]), t != (1, [3]))",
        "True True\n",
    ),
    (
        "print(+True, +3, +2.5, ~True, ~False, -True, ~5)",
        "1 3 2.5 -2 -1 -1 -6\n",
    ),
    (
        "x = [1, 2]\nx *= 0\nprint(x)\ny = [1]\ny *= -2\nprint(y)",
        "[]\n[]\n",
    ),
    ("x = [1, 2]\nx *= 2\nprint(x)", "[1, 2, 1, 2]\n"),
    (
        "s = {1, 2}\ns &= {2, 3}\nprint(s)\ns ^= {5}\nprint(sorted(s))\ns -= {2}\nprint(s)",
        "{2}\n[2, 5]\n{5}\n",
    ),
    (
        "d = {'a': 1}\nd |= {'b': 2}\nprint(d)",
        "{'a': 1, 'b': 2}\n",
    ),
    ("x = [1]\nx += (2, 3)\nprint(x)", "[1, 2, 3]\n"),
    ("for v in {3}:\n    print(v)", "3\n"),
    (
        "print(3 in iter([1, 2, 3]), 5 in iter([1]), 2 in map(int, '123'), 'x' in (c for c in 'xyz'))",
        "True False True True\n",
    ),
    (
        "print(1 in range(3), 2 in {2: 0}.values(), (1, 2) in {1: 2}.items())",
        "True False True\n",
    ),
    ("print({**{'a': 1}, 'b': 2})", "{'a': 1, 'b': 2}\n"),
    (
        "def f(*a, **k): return a, k\nprint(f(*[1, 2], **{'x': 3}))\nprint(f(*'ab', *(1,)))",
        "((1, 2), {'x': 3})\n(('a', 'b', 1), {})\n",
    ),
    (
        "print(round(2.5), round(1.23456, 2), round(1e300, 400), round(float('inf'), 2), round(1234.5, -2), round(1.5, -400))",
        "2 1.23 1e+300 inf 1200.0 0.0\n",
    ),
    (
        "print(round(15, -1), round(25, -1), round(7, 2))",
        "20 20 7\n",
    ),
    (
        "print(sum([1, 2.5, 3]), sum([1.5, True]), sum([0.1] * 10), sum([1, 2], 0.5))",
        "6.5 2.5 1.0 3.5\n",
    ),
    (
        "print(sum([1.5, 2, [1]][:2]), sum([[1], [2]], []))",
        "3.5 [1, 2]\n",
    ),
    (
        "print(divmod(7, 2), divmod(-7.5, 2), divmod(7, -2.0))",
        "(3, 1) (-4.0, 0.5) (-4.0, -1.0)\n",
    ),
    (
        "print(pow(2, 10, 1000), pow(3, 0, 7), pow(2, -1), pow(2.0, 0.5))",
        "24 1 0.5 1.4142135623730951\n",
    ),
    (
        "print(int('ff', 16), int('0x1f', 0), int(' 12 '), int(3.9), int(-3.9), int(True), int())",
        "255 31 12 3 -3 1 0\n",
    ),
    ("print(next(iter([]), 'd'), next(iter([5])))", "d 5\n"),
    (
        "it = iter([1, 2])\nprint(iter(it) is it, list(it))",
        "True [1, 2]\n",
    ),
    (
        "print(sorted([3, 1, 2], reverse=True), sorted('bca'), sorted([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]))",
        "[3, 2, 1] ['a', 'b', 'c'] [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]\n",
    ),
    (
        "print(sorted(list(range(40)), key=lambda x: -x)[:3])",
        "[39, 38, 37]\n",
    ),
    (
        "print(ascii('é'), repr(1.0), str(1e-5), 1e22, 1.5e-7)",
        "'\\xe9' 1.0 1e-05 1e+22 1.5e-07\n",
    ),
    ("print('%s|%r|%a' % ('é', 'é', 'é'))", "é|'é'|'\\xe9'\n"),
    (
        "print('%-5s|%5s|%.2s' % ('ab', 'cd', 'xyz'))",
        "ab   |   cd|xy\n",
    ),
    (
        "print('%5.3d|%-6.3d|%+.3d|% .3d|%.3i' % (7, 7, 7, 7, -7))",
        "  007|007   |+007| 007|-007\n",
    ),
    (
        "print('%*d|%-*d|%.*f' % (5, 1, 4, 2, 2, 3.14159))",
        "    1|2   |3.14\n",
    ),
    ("print('%*s|' % (-4, 'a'))", "a   |\n"),
    ("print('%(a)s-%(b)d' % {'a': 'x', 'b': 3})", "x-3\n"),
    (
        "print('%d%%' % 50, '%d' % 3.7, '%x %X %o' % (255, 255, 8), '%#x %#o' % (255, 8))",
        "50% 3 ff FF 10 0xff 0o10\n",
    ),
    (
        "print('%e %E %g %G' % (12345.678, 0.00012, 1e-10, 2.5))",
        "1.234568e+04 1.200000E-04 1e-10 2.5\n",
    ),
    (
        "print('%05d|%+d|% d|%-5d|' % (42, 42, 42, 42))",
        "00042|+42| 42|42   |\n",
    ),
    (
        "print('%5.1f|%-8.2f|%08.3f|%+.1f' % (3.14159, 2.5, -1.5, 2.0))",
        "  3.1|2.50    |-001.500|+2.0\n",
    ),
    ("print('%c%c' % (65, 'b'))", "Ab\n"),
    (
        "print(format(1234567.891, ',.2f'), format(1234567, '_d'), format(0.5, '%'), format(1e6, '.3e'), format(-0.0, 'z.1f'))",
        "1,234,567.89 1_234_567 50.000000% 1.000e+06 0.0\n",
    ),
    (
        "print(format(12.0, '#.0e'), format(1.5, 'g'), format(1e20, 'g'), format(1e-5, 'G'), format(2.0, '.3n'))",
        "1.e+01 1.5 1e+20 1E-05 2\n",
    ),
    (
        "print(format(12.5, '#g'), format(0.0001, '.2g'), format(123456789.0, '.3g'), format(100.0, '#.3g'))",
        "12.5000 0.0001 1.23e+08 100.\n",
    ),
    (
        "print(format(1234.5, '012,.1f'), format(-5.25, '+.1f'), format(5.25, ' .1f'), format(3.0, '<6.1f') + '|', format(3.0, '^7.1f') + '|')",
        "00,001,234.5 -5.2  5.2 3.0   |   3.0  |\n",
    ),
    (
        "print(format(float('nan'), '.2f'), format(float('inf'), ',.1f'), format(-float('inf'), 'e'))",
        "nan inf -inf\n",
    ),
    (
        "print(format('ab', '>4'), format('ab', '*^6'), format(True, ''), format(1, ''))",
        "  ab **ab** True 1\n",
    ),
    (
        "print(format(255, 'b'), format(255, '#b'), format(255, '08x'), format(-255, '#X'), format(65, 'c'), format(10, ','))",
        "11111111 0b11111111 000000ff -0XFF A 10\n",
    ),
    (
        "print('{0}{1}{0}'.format('a', 'b'), '{:>{w}}'.format('x', w=3), '{!r:>5}'.format('a'), '{x[1]}'.format(x=[1, 2]))",
        "aba   x   'a' 2\n",
    ),
    (
        "print('{}-{}'.format(*'ab'), '{{}}'.format(), '{0[k]}'.format({'k': 'v'}))",
        "a-b {} v\n",
    ),
    (
        "print(f'{3.14159:.2f} {\"x\"!r} {10:#x} {1/3:{5}.{2}}')",
        "3.14 'x' 0xa  0.33\n",
    ),
    ("def f(a, b, c): return a\nprint(f(1, c=3, b=2))", "1\n"),
    (
        "i = 0\nwhile i < 5:\n    i += 1\n    if i == 3:\n        break\nelse:\n    print('no')\nprint(i)",
        "3\n",
    ),
    (
        "def f():\n    i = 0\n    while True:\n        i += 1\n        if i > 2:\n            return i\nprint(f())",
        "3\n",
    ),
    (
        "i = 0\nwhile i < 2:\n    i += 1\nelse:\n    print('else', i)",
        "else 2\n",
    ),
    (
        "a = [1, 2, 3, 4, 5]\nprint(a[::-2], a[4:0:-1], a[0:4:-1], a[-10:10:2], a[10:-10:-3])",
        "[5, 3, 1] [5, 4, 3, 2] [] [1, 3, 5] [5, 2]\n",
    ),
    (
        "a = list(range(6))\na[::2] = ['x', 'y', 'z']\nprint(a)\ndel a[1:3]\nprint(a)",
        "['x', 1, 'y', 3, 'z', 5]\n['x', 3, 'z', 5]\n",
    ),
    ("a = [1, 2, 3]\na[1:2] += [9]\nprint(a)", "[1, 2, 9, 3]\n"),
    (
        "d = {'a': [1]}\nd['a'] += [2]\nd['b'] = d.get('b', 0) + 1\nprint(d)",
        "{'a': [1, 2], 'b': 1}\n",
    ),
    (
        "a = [1, 2, 3]\ndel a[-1]\nd = {'k': 1}\ndel d['k']\nprint(a, d)",
        "[1, 2] {}\n",
    ),
    (
        "x, (y, z) = 1, (2, 3)\n[p, q] = 'ab'\nprint(x, y, z, p, q)",
        "1 2 3 a b\n",
    ),
    (
        "try:\n    raise ValueError\nexcept ValueError as e:\n    print(repr(e), e.args)",
        "ValueError() ()\n",
    ),
    (
        "try:\n    try:\n        1/0\n    except ZeroDivisionError:\n        raise\nexcept ArithmeticError as e:\n    print('re', e)",
        "re division by zero\n",
    ),
    (
        "try:\n    {}['k']\nexcept LookupError as e:\n    print(type(e).__name__, e)",
        "KeyError 'k'\n",
    ),
    (
        "def g():\n    try:\n        return 1\n    finally:\n        print('fin')\nprint(g())",
        "fin\n1\n",
    ),
    (
        "for i in range(3):\n    try:\n        if i == 1:\n            continue\n        print(i)\n    finally:\n        print('f', i)",
        "0\nf 0\nf 1\n2\nf 2\n",
    ),
    (
        "print(type(1).__name__, type(None).__name__, type(type).__name__, type(int).__name__)",
        "int NoneType type type\n",
    ),
    (
        "print(isinstance(1, (str, int)), isinstance(True, int))",
        "True True\n",
    ),
    (
        "print(str(), list(), tuple(), dict(), set(), float(), bool(), str(1))",
        " [] () {} set() 0.0 False 1\n",
    ),
    (
        "print(list(enumerate('ab', 1)), list(zip('ab', [1, 2, 3])), dict(zip('ab', range(2))))",
        "[(1, 'a'), (2, 'b')] [('a', 1), ('b', 2)] {'a': 0, 'b': 1}\n",
    ),
    (
        "print(min([3, 1, 2]), max('abc'), min(3, 1, key=lambda x: -x), max([], default=0), min((1, 'a'), (1, 'b')))",
        "1 c 3 0 (1, 'a')\n",
    ),
    (
        "print(abs(-3), abs(-2.5), abs(False), hash(1) == hash(1.0), chr(97), ord('a'))",
        "3 2.5 0 True a 97\n",
    ),
    (
        "print(all([]), any([]), all([1, 0]), any([0, 2]))",
        "True False False True\n",
    ),
    (
        "print(list(reversed([1, 2, 3])), list(reversed('ab')), list(reversed(range(3))))",
        "[3, 2, 1] ['b', 'a'] [2, 1, 0]\n",
    ),
    (
        "print('-'.join(map(str, filter(lambda x: x % 2, range(7)))))",
        "1-3-5\n",
    ),
    (
        "print(bin(5), oct(8), hex(255), bin(-3))",
        "0b101 0o10 0xff -0b11\n",
    ),
    (
        "print(float('1e3'), float(' -2.5 '), float('inf'), float('-nan'), float(3))",
        "1000.0 -2.5 inf nan 3.0\n",
    ),
    (
        "print(1 < 2 < 3, 1 < 3 < 2, 'a' < 'b', [1, 2] < [1, 3], (1,) <= (1,), 2 >= 2.0, 3 > 1 > 2)",
        "True False True True True True False\n",
    ),
    (
        "print(None is None, 1 is not None, [] == [], {} != {1: 2})",
        "True True True True\n",
    ),
    (
        "print(7 // -2, -7 // 2, 7 % -3, 7.5 // 2, -7.5 % 2, 2 ** -1, 0 ** 0, (-8) ** (1/3) if False else 1)",
        "-4 -4 -2 3.0 0.5 0.5 1 1\n",
    ),
    (
        "print(1 / 3 * 3, 10 ** 18 // 7, 2 ** 62, -2 ** 2, (-2) ** 3)",
        "1.0 142857142857142857 4611686018427387904 -4 -8\n",
    ),
    (
        "print(3 << 2, -16 >> 2, 6 & 3, 6 | 3, 6 ^ 3, True + True, True & False, True | 2)",
        "12 -4 2 7 5 2 False 3\n",
    ),
    (
        "print('ab' * 3, 3 * [0], [1] + [2], (1,) + (2,), 'a' + 'b', 'x' * 0, [1] * -1)",
        "ababab [0, 0, 0] [1, 2] (1, 2) ab  []\n",
    ),
    (
        "print(1 == 1.0, 1 == True, 'a' == 'a', 1.5 != 1.5, None == 0, float('nan') == float('nan'))",
        "True True True False False False\n",
    ),
    (
        "print(sorted([(2, 'b'), (1, 'a'), (2, 'a')]), sorted([[2], [1, 5], [1]]))",
        "[(1, 'a'), (2, 'a'), (2, 'b')] [[1], [1, 5], [2]]\n",
    ),
    (
        "print(sorted({3: 0, 1: 0}), sorted({2, 1}), sorted([1.5, 1, True]))",
        "[1, 3] [1, 2] [1, True, 1.5]\n",
    ),
    (
        "print(callable(len), callable(1), callable(print), callable('x'))",
        "True False True False\n",
    ),
    (
        "print('abc'.upper(), 'ABC'.lower(), ' x '.strip(), 'a,b'.split(','), 'a b  c'.split(), 'x'.center(5, '*'))",
        "ABC abc x ['a', 'b'] ['a', 'b', 'c'] **x**\n",
    ),
    (
        "print('Hello World'.swapcase(), 'hello world'.title(), 'abc'.capitalize(), 'a\\tb'.expandtabs(4))",
        "hELLO wORLD Hello World Abc a   b\n",
    ),
    (
        "print('aXbXc'.split('X', 1), 'aXbXc'.rsplit('X', 1), 'abc'.partition('b'), 'abc'.rpartition('x'))",
        "['a', 'bXc'] ['aXb', 'c'] ('a', 'b', 'c') ('', '', 'abc')\n",
    ),
    (
        "print('abcabc'.find('c'), 'abcabc'.rfind('c'), 'abcabc'.index('b', 2), 'abcabc'.count('bc'), 'abc'.find('z'))",
        "2 5 4 2 -1\n",
    ),
    (
        "print('ab'.startswith(('x', 'a')), 'ab'.endswith('b', 0, 1), 'abc'.removeprefix('a'), 'abc'.removesuffix('c'))",
        "True False bc ab\n",
    ),
    (
        "print('12'.zfill(5), '-12'.zfill(5), '3'.isdigit(), 'a1'.isalnum(), 'ab'.isalpha(), ' '.isspace(), 'Ab'.istitle(), 'AB'.isupper(), 'ab'.islower())",
        "00012 -0012 True True True True True True True\n",
    ),
    (
        "print('a\\nb\\r\\nc'.splitlines(), 'a\\nb'.splitlines(True), 'x'.ljust(3, '.'), 'x'.rjust(3, '.'))",
        "['a', 'b', 'c'] ['a\\n', 'b'] x.. ..x\n",
    ),
    (
        "print('xxaxx'.lstrip('x'), 'xxaxx'.rstrip('x'), 'aaa'.replace('a', 'b', 2), 'abc'.translate({97: 'A'}) if False else 'ok')",
        "axx xxa bba ok\n",
    ),
    (
        "print('{:d}'.format(5), '{:5}|'.format('a'), '{:<5}|'.format(1), '{:+}'.format(1.5), '{:.0%}'.format(0.256))",
        "5 a    | 1    | +1.5 26%\n",
    ),
    (
        "l = [3, 1, 2]\nl.sort()\nl.reverse()\nl.insert(0, 9)\nl.extend([7])\nprint(l, l.pop(), l.pop(0), l.index(2), l.count(1))",
        "[3, 2, 1] 7 9 1 1\n",
    ),
    (
        "l = [1, 2, 3, 2]\nl.remove(2)\nc = l.copy()\nl.clear()\nprint(l, c)",
        "[] [1, 3, 2]\n",
    ),
    (
        "d = {'a': 1}\nprint(d.setdefault('b', 2), d.pop('a'), d.pop('z', 0), d.popitem(), d)",
        "2 1 0 ('b', 2) {}\n",
    ),
    (
        "d = dict(a=1)\nd.update({'b': 2}, c=3)\nprint(d, d.copy(), list(d.items()))",
        "{'a': 1, 'b': 2, 'c': 3} {'a': 1, 'b': 2, 'c': 3} [('a', 1), ('b', 2), ('c', 3)]\n",
    ),
    (
        "s = {1, 2}\ns.add(3)\ns.discard(9)\ns.remove(1)\nprint(s, s.union([5]), s.intersection({2}), s.difference({2}), s.symmetric_difference({2, 7}))",
        "{2, 3} {2, 3, 5} {2} {3} {3, 7}\n",
    ),
    (
        "s = {1, 2}\nprint(s.issubset({1, 2, 3}), s.issuperset({1}), s.isdisjoint({5}), s.pop() in (1, 2), s.copy())",
        "True True True True {2}\n",
    ),
    (
        "s = {1}\ns.update([2, 3])\nt = set()\nt.clear()\nprint(s, t)",
        "{1, 2, 3} set()\n",
    ),
    (
        "print((1, 2, 1).count(1), (1, 2).index(2), 'abc'.encode() if False else 'e')",
        "2 1 e\n",
    ),
];

/// Scripts and the error CPython 3.12 ends them with.
const FAILS_LIKE_CPYTHON: &[(&str, &str)] = &[
    (
        "x = 1\ndel x\nprint(x)",
        "line 3: NameError: name 'x' is not defined",
    ),
    (
        "def f():\n    x = 1\n    del x\n    return x\nf()",
        "line 4: UnboundLocalError: cannot access local variable 'x' where it is not associated with a value",
    ),
    ("d = {}\ndel d['k']", "line 2: KeyError: 'k'"),
    (
        "t = (1,)\ndel t[0]",
        "line 2: TypeError: 'tuple' object doesn't support item deletion",
    ),
    (
        "s = 'ab'\ndel s[0]",
        "line 2: TypeError: 'str' object doesn't support item deletion",
    ),
    (
        "a, *b = 1",
        "line 1: TypeError: cannot unpack non-iterable int object",
    ),
    (
        "x = [1, 2]\nx[5] = 1",
        "line 2: IndexError: list assignment index out of range",
    ),
    (
        "x = [1]\nprint(x['a'])",
        "line 2: TypeError: list indices must be integers or slices, not str",
    ),
    (
        "print('abc'[1.5])",
        "line 1: TypeError: string indices must be integers, not 'float'",
    ),
    (
        "x = [1, 2, 3]\nprint(x[::0])",
        "line 2: ValueError: slice step cannot be zero",
    ),
    (
        "x = [1, 2, 3]\nx[1:2] = 5",
        "line 2: TypeError: must assign iterable to extended slice",
    ),
    (
        "d = {}\nd[[1]] = 2",
        "line 2: TypeError: unhashable type: 'list'",
    ),
    (
        "def f(a, *, b): pass\nf(1, 2)",
        "line 2: TypeError: f() takes 1 positional argument but 2 were given",
    ),
    (
        "def f(*, a): pass\nf()",
        "line 2: TypeError: f() missing 1 required keyword-only argument: 'a'",
    ),
    (
        "def f(): pass\nf(**{'x': 1})",
        "line 2: TypeError: f() got an unexpected keyword argument 'x'",
    ),
    (
        "x = [1, 2, 3]\ndel x[5]",
        "line 2: IndexError: list assignment index out of range",
    ),
    ("x = {'a': 1}\nx.pop('b')", "line 2: KeyError: 'b'"),
    (
        "print([1].sort(key=1))",
        "line 1: TypeError: 'int' object is not callable",
    ),
    (
        "print(sorted([1, 'a']))",
        "line 1: TypeError: '<' not supported between instances of 'str' and 'int'",
    ),
    (
        "print(max([1, 'a']))",
        "line 1: TypeError: '>' not supported between instances of 'str' and 'int'",
    ),
    (
        "x = 1\nx[0] += 1",
        "line 2: TypeError: 'int' object is not subscriptable",
    ),
    (
        "print(None.x)",
        "line 1: AttributeError: 'NoneType' object has no attribute 'x'",
    ),
    (
        "print(len(5))",
        "line 1: TypeError: object of type 'int' has no len()",
    ),
    (
        "print(list(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(dict([1]))",
        "line 1: TypeError: cannot convert dictionary update sequence element #0 to a sequence",
    ),
    (
        "print(dict([(1, 2, 3)]))",
        "line 1: ValueError: dictionary update sequence element #0 has length 3; 2 is required",
    ),
    (
        "print(range('a'))",
        "line 1: TypeError: 'str' object cannot be interpreted as an integer",
    ),
    (
        "print(enumerate(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(zip(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(iter(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(reversed(1))",
        "line 1: TypeError: 'int' object is not reversible",
    ),
    (
        "print(abs('a'))",
        "line 1: TypeError: bad operand type for abs(): 'str'",
    ),
    (
        "print(round(1.5, 'a'))",
        "line 1: TypeError: 'str' object cannot be interpreted as an integer",
    ),
    (
        "print(chr('a'))",
        "line 1: TypeError: 'str' object cannot be interpreted as an integer",
    ),
    (
        "print(ord(1))",
        "line 1: TypeError: ord() expected string of length 1, but int found",
    ),
    (
        "print(sum(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(any(1))",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "print(bool([]) + 'a')",
        "line 1: TypeError: unsupported operand type(s) for +: 'bool' and 'str'",
    ),
    (
        "print(isinstance(1, 'a'))",
        "line 1: TypeError: isinstance() arg 2 must be a type, a tuple of types, or a union",
    ),
    (
        "print(hex(1.5))",
        "line 1: TypeError: 'float' object cannot be interpreted as an integer",
    ),
    (
        "print((1).foo())",
        "line 1: AttributeError: 'int' object has no attribute 'foo'",
    ),
    (
        "print('{1}'.format('a'))",
        "line 1: IndexError: Replacement index 1 out of range for positional args tuple",
    ),
    (
        "print('{:{:{}}}'.format(1, 2, 3))",
        "line 1: ValueError: Max string recursion exceeded",
    ),
    (
        "print('ab'.startswith((1,)))",
        "line 1: TypeError: tuple for startswith must only contain str, not int",
    ),
    (
        "print('ab'.removeprefix(1))",
        "line 1: TypeError: removeprefix() argument must be str, not int",
    ),
    (
        "print(0.0 ** -1)",
        "line 1: ZeroDivisionError: 0.0 cannot be raised to a negative power",
    ),
    ("print(1 >> -1)", "line 1: ValueError: negative shift count"),
    (
        "print({1} < [1])",
        "line 1: TypeError: '<' not supported between instances of 'set' and 'list'",
    ),
    (
        "print({(1, [2]): 3})",
        "line 1: TypeError: unhashable type: 'list'",
    ),
    (
        "print((1, (2, [3])) in {})",
        "line 1: TypeError: unhashable type: 'list'",
    ),
    (
        "print(1.0 // 0)",
        "line 1: ZeroDivisionError: float floor division by zero",
    ),
    (
        "print(1.0 % 0)",
        "line 1: ZeroDivisionError: float modulo by zero",
    ),
    (
        "print(int('0x', 16))",
        "line 1: ValueError: invalid literal for int() with base 16: '0x'",
    ),
    (
        "with 1:\n    pass",
        "line 1: TypeError: 'int' object does not support the context manager protocol",
    ),
    (
        "raise 1",
        "line 1: TypeError: exceptions must derive from BaseException",
    ),
    (
        "print(1[0])",
        "line 1: TypeError: 'int' object is not subscriptable",
    ),
    (
        "t = (1, 2)\nt[0] = 5",
        "line 2: TypeError: 'tuple' object does not support item assignment",
    ),
    (
        "'abc'[0] = 'x'",
        "line 1: TypeError: 'str' object does not support item assignment",
    ),
    (
        "print(int.nope)",
        "line 1: AttributeError: type object 'int' has no attribute 'nope'",
    ),
    (
        "def f(**k): pass\nf(**{1: 2})",
        "line 2: TypeError: keywords must be strings",
    ),
    (
        "print({**1})",
        "line 1: TypeError: 'int' object is not a mapping",
    ),
    (
        "print(+'a')",
        "line 1: TypeError: bad operand type for unary +: 'str'",
    ),
    (
        "print(~1.5)",
        "line 1: TypeError: bad operand type for unary ~: 'float'",
    ),
    (
        "print(-'a')",
        "line 1: TypeError: bad operand type for unary -: 'str'",
    ),
    (
        "def f(a, b, c): pass\nf()",
        "line 2: TypeError: f() missing 3 required positional arguments: 'a', 'b', and 'c'",
    ),
    (
        "def f(a, b): pass\nf()",
        "line 2: TypeError: f() missing 2 required positional arguments: 'a' and 'b'",
    ),
    (
        "def f(a): pass\nf()",
        "line 2: TypeError: f() missing 1 required positional argument: 'a'",
    ),
    (
        "def f(*, a, b): pass\nf()",
        "line 2: TypeError: f() missing 2 required keyword-only arguments: 'a' and 'b'",
    ),
    (
        "print(len(1, 2))",
        "line 1: TypeError: len() takes exactly one argument (2 given)",
    ),
    (
        "print(abs())",
        "line 1: TypeError: abs() takes exactly one argument (0 given)",
    ),
    (
        "print(int(1, base=2))",
        "line 1: TypeError: int() can't convert non-string with explicit base",
    ),
    (
        "print(int('12', 1))",
        "line 1: ValueError: int() base must be >= 2 and <= 36, or 0",
    ),
    (
        "print(int(base=2))",
        "line 1: TypeError: int() missing string argument",
    ),
    (
        "print(int('zz', 10))",
        "line 1: ValueError: invalid literal for int() with base 10: 'zz'",
    ),
    (
        "print(int(float('inf')))",
        "line 1: OverflowError: cannot convert float infinity to integer",
    ),
    (
        "print(pow(2, 2, 0))",
        "line 1: ValueError: pow() 3rd argument cannot be 0",
    ),
    (
        "print(divmod(1, 0))",
        "line 1: ZeroDivisionError: integer division or modulo by zero",
    ),
    (
        "print(next(1))",
        "line 1: TypeError: 'int' object is not an iterator",
    ),
    ("print(next(iter([])))", "line 1: StopIteration"),
    (
        "print(ord('ab'))",
        "line 1: TypeError: ord() expected a character, but string of length 2 found",
    ),
    (
        "print(sum(['a'], 'b'))",
        "line 1: TypeError: sum() can't sum strings [use ''.join(seq) instead]",
    ),
    (
        "print(1 // 0)",
        "line 1: ZeroDivisionError: integer division or modulo by zero",
    ),
    (
        "print(1 % 0)",
        "line 1: ZeroDivisionError: integer modulo by zero",
    ),
    (
        "print(1.0 / 0)",
        "line 1: ZeroDivisionError: float division by zero",
    ),
    ("print(1 << -1)", "line 1: ValueError: negative shift count"),
    (
        "print([1] < 'a')",
        "line 1: TypeError: '<' not supported between instances of 'list' and 'str'",
    ),
    (
        "print(1 < 'a')",
        "line 1: TypeError: '<' not supported between instances of 'int' and 'str'",
    ),
    (
        "print(None > None)",
        "line 1: TypeError: '>' not supported between instances of 'NoneType' and 'NoneType'",
    ),
    (
        "print('a' + 1)",
        "line 1: TypeError: can only concatenate str (not \"int\") to str",
    ),
    (
        "print([].nope)",
        "line 1: AttributeError: 'list' object has no attribute 'nope'",
    ),
    (
        "print('{0}'.format())",
        "line 1: IndexError: Replacement index 0 out of range for positional args tuple",
    ),
    (
        "print('%d' % 'x')",
        "line 1: TypeError: %d format: a real number is required, not str",
    ),
    (
        "print('%s %s' % (1,))",
        "line 1: TypeError: not enough arguments for format string",
    ),
    (
        "print('%(a)s' % (1,))",
        "line 1: TypeError: format requires a mapping",
    ),
    ("print('%(a)s' % {'b': 1})", "line 1: KeyError: 'a'"),
    ("print('%' % ())", "line 1: ValueError: incomplete format"),
    (
        "print('%5' % (1,))",
        "line 1: ValueError: incomplete format",
    ),
    (
        "print(format(1.5, 'd'))",
        "line 1: ValueError: Unknown format code 'd' for object of type 'float'",
    ),
    (
        "print(format('a', '+'))",
        "line 1: ValueError: Sign not allowed in string format specifier",
    ),
    (
        "print(format([1], 'x'))",
        "line 1: TypeError: unsupported format string passed to list.__format__",
    ),
    (
        "print(int('', 10))",
        "line 1: ValueError: invalid literal for int() with base 10: ''",
    ),
    (
        "print(chr(-1))",
        "line 1: ValueError: chr() arg not in range(0x110000)",
    ),
    (
        "print([1, 2].index(5))",
        "line 1: ValueError: 5 is not in list",
    ),
    ("print([].pop())", "line 1: IndexError: pop from empty list"),
    (
        "print({}.popitem())",
        "line 1: KeyError: 'popitem(): dictionary is empty'",
    ),
    ("s = set()\ns.remove(1)", "line 2: KeyError: 1"),
    (
        "print(set().pop())",
        "line 1: KeyError: 'pop from an empty set'",
    ),
    (
        "print('abc'.index('z'))",
        "line 1: ValueError: substring not found",
    ),
    ("print({'a': 1}['b'])", "line 1: KeyError: 'b'"),
    (
        "print(round('a'))",
        "line 1: TypeError: type str doesn't define __round__ method",
    ),
    (
        "print(min([]))",
        "line 1: ValueError: min() iterable argument is empty",
    ),
    (
        "print(max())",
        "line 1: TypeError: max expected at least 1 argument, got 0",
    ),
    (
        "print(float('abc'))",
        "line 1: ValueError: could not convert string to float: 'abc'",
    ),
    (
        "x = [1, 2, 3]\nx[0:3:2] = [1]",
        "line 2: ValueError: attempt to assign sequence of size 1 to extended slice of size 2",
    ),
    (
        "print('x'.join([1]))",
        "line 1: TypeError: sequence item 0: expected str instance, int found",
    ),
    (
        "print(list(range(1, 2, 0)))",
        "line 1: ValueError: range() arg 3 must not be zero",
    ),
    (
        "print(isinstance(1, 1))",
        "line 1: TypeError: isinstance() arg 2 must be a type, a tuple of types, or a union",
    ),
    (
        "print(hash([]))",
        "line 1: TypeError: unhashable type: 'list'",
    ),
    ("d = {[1]: 2}", "line 1: TypeError: unhashable type: 'list'"),
    (
        "print(1 in 1)",
        "line 1: TypeError: argument of type 'int' is not iterable",
    ),
    (
        "for x in 5:\n    pass",
        "line 1: TypeError: 'int' object is not iterable",
    ),
    (
        "a, b = [1, 2, 3]",
        "line 1: ValueError: too many values to unpack (expected 2)",
    ),
    (
        "a, b, c = [1, 2]",
        "line 1: ValueError: not enough values to unpack (expected 3, got 2)",
    ),
    (
        "print(chr(1114112))",
        "line 1: ValueError: chr() arg not in range(0x110000)",
    ),
    (
        "print(bool.nope)",
        "line 1: AttributeError: type object 'bool' has no attribute 'nope'",
    ),
    (
        "x = 5\nx()",
        "line 2: TypeError: 'int' object is not callable",
    ),
    ("assert False, 'msg'", "line 1: AssertionError: msg"),
    (
        "print('a'.center(1, 'ab'))",
        "line 1: TypeError: The fill character must be exactly one character long",
    ),
    (
        "print('ab'.split(''))",
        "line 1: ValueError: empty separator",
    ),
    (
        "print('a'.zfill('x'))",
        "line 1: TypeError: 'str' object cannot be interpreted as an integer",
    ),
];

/// Scripts whose error differs from CPython on purpose (64-bit integers,
/// what internal scripts do not support) or only in its wording: a part
/// of the message.
const FAILS_WITH_OWN_MESSAGE: &[(&str, &str)] = &[
    (
        "try:\n    1/0\nexcept 1:\n    pass",
        "TypeError: catching classes that do not inherit from BaseException is not allowed",
    ),
    (
        "def f(*a): pass\nf(*1)",
        "line 2: TypeError: argument after * must be an iterable, not int",
    ),
    (
        "def f(**k): pass\nf(**1)",
        "line 2: TypeError: argument after ** must be a mapping, not int",
    ),
    (
        "def f(a): pass\nf(a=1, **{'a': 2})",
        "line 2: TypeError: got multiple values for keyword argument 'a'",
    ),
    (
        "print(sorted([1], foo=1))",
        "line 1: TypeError: sorted() got an unexpected keyword argument 'foo'",
    ),
    (
        "print(type(1, 2, 3))",
        "line 1: TypeError: type() takes 1 argument (creating classes is not supported)",
    ),
    (
        "print('x', file=1)",
        "line 1: TypeError: print(file=...) is not supported internally",
    ),
    ("print(divmod(1.0, 0.0))", "line 1: ZeroDivisionError"),
    (
        "print(next())",
        "line 1: TypeError: next expected 1 or 2 arguments",
    ),
    ("print([1] * 'a')", "line 1: TypeError"),
    (
        "x = 1\nx.real += 1",
        "line 2: AttributeError: 'int' object attribute 'real' is read-only",
    ),
    (
        "print('{a.b}'.format(a=1))",
        "line 1: ValueError: attribute access in format fields is not supported internally",
    ),
    (
        "print(str.join())",
        "line 1: AttributeError: type object 'str' has no attribute 'join'",
    ),
    (
        "x = -9223372036854775807 - 1\nprint(-x)",
        "line 2: OverflowError: integer overflow (internal scripts use 64-bit integers)",
    ),
    ("print(int(1e300))", "line 1: OverflowError"),
    (
        "print(int('99999999999999999999'))",
        "line 1: OverflowError",
    ),
    (
        "print(int('99999999999999999999', 16))",
        "line 1: OverflowError",
    ),
    (
        "print(pow(2, -1, 5))",
        "line 1: ValueError: pow() with a negative exponent and a modulus is not supported internally",
    ),
    ("print(sum([2**62, 2**62, 2**62]))", "line 1: OverflowError"),
    (
        "print((-8) ** 0.5)",
        "line 1: ValueError: a negative number to a fractional power gives a complex number, which is not supported internally",
    ),
    ("print(2 ** 63)", "line 1: OverflowError"),
    ("print(9223372036854775807 * 2)", "line 1: OverflowError"),
    ("print(1 << 64)", "line 1: OverflowError"),
    (
        "print('ab'.strip(1))",
        "line 1: TypeError: strip arg must be None or str",
    ),
    (
        "print({}.get())",
        "line 1: TypeError: get() missing required argument 'key' (pos 1)",
    ),
];

#[test]
fn edge_cases_print_what_cpython_prints() {
    let bad: Vec<String> = PRINTS_LIKE_CPYTHON
        .iter()
        .filter_map(|(src, want)| match outcome(src) {
            Ok(got) if got == *want => None,
            got => Some(format!("{src:?}\n  want {want:?}\n  got  {got:?}")),
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn edge_cases_fail_like_cpython() {
    let bad: Vec<String> = FAILS_LIKE_CPYTHON
        .iter()
        .filter_map(|(src, want)| match outcome(src) {
            Err(got) if got == *want => None,
            got => Some(format!("{src:?}\n  want {want:?}\n  got  {got:?}")),
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn edge_cases_fail_with_their_own_message() {
    let bad: Vec<String> = FAILS_WITH_OWN_MESSAGE
        .iter()
        .filter_map(|(src, want)| match outcome(src) {
            Err(got) if got.contains(want) => None,
            got => Some(format!("{src:?}\n  want {want:?}\n  got  {got:?}")),
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

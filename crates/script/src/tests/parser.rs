//! # Tests: parser
//!
//! Tests of the parser: precedence, statements and refused constructs.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::*;
use crate::parser::*;

fn parse(src: &str) -> Vec<Stmt> {
    parse_module(src).unwrap_or_else(|d| panic!("{d}"))
}

fn error(src: &str) -> String {
    parse_module(src).unwrap_err().to_string()
}

fn expr(src: &str) -> Expr {
    match parse(src).remove(0).kind {
        StmtKind::Expr(e) => e,
        other => panic!("{other:?}"),
    }
}

#[test]
fn precedence_follows_python() {
    // -2 ** 2 is -(2 ** 2); 1 + 2 * 3 multiplies first.
    let ExprKind::UnaryOp {
        op: UnaryOp::Neg,
        operand,
    } = expr("-2 ** 2").kind
    else {
        panic!()
    };
    assert!(matches!(
        operand.kind,
        ExprKind::BinOp { op: BinOp::Pow, .. }
    ));
    let ExprKind::BinOp {
        op: BinOp::Add,
        right,
        ..
    } = expr("1 + 2 * 3").kind
    else {
        panic!()
    };
    assert!(matches!(right.kind, ExprKind::BinOp { op: BinOp::Mul, .. }));
    let ExprKind::BoolOp { and: false, values } = expr("a or b and not c").kind else {
        panic!()
    };
    assert!(matches!(values[1].kind, ExprKind::BoolOp { and: true, .. }));
    let ExprKind::Compare { ops, .. } = expr("a < b <= c is not d not in e").kind else {
        panic!()
    };
    let ops: Vec<CmpOp> = ops.iter().map(|o| o.0).collect();
    assert_eq!(ops, [CmpOp::Lt, CmpOp::LtE, CmpOp::IsNot, CmpOp::NotIn]);
}

#[test]
fn statements_parse() {
    let body = parse(
        "import a.b as c\nfrom x import (y, z as w)\nfor i, j in pairs:\n    pass\nelse:\n    pass\n\
         try:\n    pass\nexcept (A, B) as e:\n    raise\nfinally:\n    pass\n\
         def f(a, b=1, *args, k, **kw) -> int:\n    return a\nx: int = 3\ndel x[0], y\nwith open() as f:\n    pass\n",
    );
    assert_eq!(body.len(), 8);
    let StmtKind::FunctionDef { def, .. } = &body[4].kind else {
        panic!()
    };
    assert_eq!(def.params.args.len(), 2);
    assert!(def.params.vararg.is_some() && def.params.kwarg.is_some());
    assert_eq!(def.params.kwonly.len(), 1);
}

#[test]
fn unsupported_constructs_are_refused_with_their_place() {
    for (src, what) in [
        ("class A:\n    pass", "'class'"),
        ("@dec\ndef f():\n    pass", "a decorator"),
        ("async def f():\n    pass", "'async'"),
        ("def f():\n    global x", "'global'"),
        ("def f():\n    yield 1", "'yield'"),
        (
            "match x:\n    case 1:\n        pass",
            "the 'match' statement",
        ),
        ("x = (y := 1)", "the walrus operator"),
        ("from . import x", "a relative import"),
        (
            "def f(a, /):\n    pass",
            "a positional-only parameter marker",
        ),
        ("x = a @ b", "the '@' operator"),
        ("x.__class__", "__class__"),
    ] {
        let e = error(src);
        assert!(
            e.contains(what) && e.contains("not supported internally"),
            "{src:?}: {e}"
        );
    }
}

#[test]
fn match_as_a_name_still_works() {
    parse("match = 1\nprint(match)");
}

#[test]
fn syntax_errors_name_the_place() {
    assert_eq!(error("x = (1, 2"), error("x = (1, 2"));
    assert!(error("if x\n    pass").starts_with("line 1"));
    assert!(
        error("1 = x").contains("cannot assign"),
        "{}",
        error("1 = x")
    );
    assert!(
        error("f(x=1, 2)").contains("positional argument follows keyword argument"),
        "{}",
        error("f(x=1, 2)")
    );
}

#[test]
fn fstring_fields_are_parsed_in_place() {
    let ExprKind::FString(parts) = expr("f'{a + b:>{w}}'").kind else {
        panic!()
    };
    let FStrPart::Field { expr, spec, .. } = &parts[0] else {
        panic!()
    };
    assert!(matches!(expr.kind, ExprKind::BinOp { op: BinOp::Add, .. }));
    assert_eq!(expr.span.col, 4);
    assert_eq!(spec.as_ref().unwrap().len(), 2);
    let e = error("x = f'{a +}'");
    assert!(e.starts_with("line 1, column"), "{e}");
}

#[test]
fn implicit_concatenation_joins_strings() {
    let ExprKind::Const(Const::Str(s)) = expr("'a' 'b' \"c\"").kind else {
        panic!()
    };
    assert_eq!(&*s, "abc");
}

#[test]
fn deep_nesting_is_an_error_not_a_stack_overflow() {
    let deep = format!("x = {}1{}", "(".repeat(500), ")".repeat(500));
    assert!(
        error(&deep).contains("too deeply nested"),
        "{}",
        error(&deep)
    );
    assert!(error(&format!("x = {}1", "-".repeat(500))).contains("too deeply nested"));
    assert!(error(&format!("x = {}1", "not ".repeat(500))).contains("too deeply nested"));
    let mut blocks = String::new();
    for i in 0..60 {
        blocks.push_str(&format!("{}if x:\n", " ".repeat(i)));
    }
    blocks.push_str(&format!("{}pass\n", " ".repeat(60)));
    assert!(error(&blocks).contains("too deeply nested"));
}

#[test]
fn long_chains_are_an_error_not_a_stack_overflow() {
    // Each nests in the tree without a bracket.
    for (what, source) in [
        ("sum", format!("x = 1{}", "+1".repeat(100_000))),
        ("attributes", format!("x = y{}", ".a".repeat(100_000))),
        ("calls", format!("x = y{}", "()".repeat(100_000))),
        ("subscripts", format!("x = y{}", "[0]".repeat(100_000))),
        ("power", format!("x = 2{}", "**2".repeat(100_000))),
        ("signs", format!("x = 2{}", "**-2".repeat(100_000))),
        ("for", format!("x = [0 {}]", "for a in b ".repeat(100_000))),
        (
            "elif",
            format!("if a:\n    pass\n{}", "elif a:\n    pass\n".repeat(50_000)),
        ),
        (
            "format specs",
            format!("x = f'{}{}'", "{a:".repeat(50_000), "}".repeat(50_000)),
        ),
    ] {
        let e = error(&source);
        assert!(
            e.contains("too long a chain")
                || e.contains("too deeply nested")
                || e.contains("nested too deeply"),
            "{what}: {}",
            &e[..e.len().min(200)]
        );
    }
}

#[test]
fn long_scripts_and_lists_are_no_chain() {
    parse(&"x = 1 + 2 + 3\nif x:\n    y.a.b(1)[2]\nelif x:\n    pass\n".repeat(2000));
    parse(&format!(
        "def f():\n{}",
        "    x = a.b(1) + -1\n".repeat(2000)
    ));
    parse(&format!("x = [{}]", "-1 + a.b, ".repeat(2000)));
    parse(&format!("x = 1{}", " or not a.b".repeat(2000)));
    parse(&format!("x = f({})", "a.b(2 ** -1), ".repeat(2000)));
    parse(&format!("x = 1{}", "+1".repeat(249)));
}

/// Every case of `tests/diagnostics.json`: a source and what the check says
/// about it (nothing: it is accepted). CPython refuses the same sources, but
/// for what internal scripts do not offer.
#[test]
fn every_wrong_text_is_refused_where_it_is_wrong() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/diagnostics.json");
    let cases: Vec<(String, Vec<String>)> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert!(cases.len() > 150);
    let mut modules = crate::Modules::new();
    crate::register_stdlib(&mut modules, &crate::StdlibOptions::default());
    for (source, want) in cases {
        let got: Vec<String> = crate::check(&source, &modules)
            .iter()
            .map(|d| d.to_string())
            .collect();
        assert_eq!(got, want, "{source}");
    }
}

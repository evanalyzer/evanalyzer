//! # Tests: format
//!
//! Tests of repr/str and format specs against CPython's output.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::format::*;
use crate::value::Value;
use std::rc::Rc;

fn f(v: f64, spec: &str) -> String {
    format_value(&Value::Float(v), spec).unwrap()
}

fn i(v: i64, spec: &str) -> String {
    format_value(&Value::Int(v), spec).unwrap()
}

#[test]
fn float_repr_is_shortest_round_trip() {
    for (v, s) in [
        (0.1 + 0.2, "0.30000000000000004"),
        (1e16, "1e+16"),
        (1e15, "1000000000000000.0"),
        (1e-5, "1e-05"),
        (0.0001, "0.0001"),
        (-0.0, "-0.0"),
        (2.5e-7, "2.5e-07"),
        (1.2345678901234568e17, "1.2345678901234568e+17"),
        (f64::INFINITY, "inf"),
        (f64::NAN, "nan"),
        (100.0, "100.0"),
    ] {
        assert_eq!(float_repr(v), s);
    }
}

#[test]
fn repr_of_containers() {
    let l = Value::list(vec![
        Value::Int(1),
        Value::str("a'b"),
        Value::None,
        Value::Bool(true),
    ]);
    assert_eq!(repr(&l), "[1, \"a'b\", None, True]");
    assert_eq!(repr(&Value::tuple(vec![Value::Int(1)])), "(1,)");
    assert_eq!(repr(&Value::tuple(vec![])), "()");
    assert_eq!(str_repr("tab\t\u{1}é\\"), "'tab\\t\\x01é\\\\'");
    // A list holding itself prints [...].
    let Value::List(inner) = &l else {
        unreachable!()
    };
    inner.borrow_mut().push(l.clone());
    assert!(repr(&l).ends_with("True, [...]]"));
    inner.borrow_mut().clear();
    assert_eq!(to_str(&Value::Str(Rc::from("x"))), "x");
}

#[test]
fn float_specs_match_cpython() {
    assert_eq!(f(1.23456, ".2f"), "1.23");
    assert_eq!(f(1.23456, "10.3f"), "     1.235");
    assert_eq!(f(3.5, "08.3f"), "0003.500");
    assert_eq!(f(1234567.891, ",.2f"), "1,234,567.89");
    assert_eq!(f(123.0, ".3"), "1.23e+02");
    assert_eq!(f(12.0, ""), "12.0");
    assert_eq!(f(12.0, "g"), "12");
    assert_eq!(f(0.000123, "g"), "0.000123");
    assert_eq!(f(0.00001, "g"), "1e-05");
    assert_eq!(f(1234567.0, "g"), "1.23457e+06");
    assert_eq!(f(0.5, "%"), "50.000000%");
    assert_eq!(f(0.125, ".1%"), "12.5%");
    assert_eq!(f(2.5, ".0f"), "2");
    assert_eq!(f(1.5, "e"), "1.500000e+00");
    assert_eq!(f(-1.5, "+.1f"), "-1.5");
    assert_eq!(f(1.5, " .1f"), " 1.5");
}

#[test]
fn int_specs_match_cpython() {
    assert_eq!(i(42, "05d"), "00042");
    assert_eq!(i(255, "#x"), "0xff");
    assert_eq!(i(255, "X"), "FF");
    assert_eq!(i(5, "#b"), "0b101");
    assert_eq!(i(1234567, ","), "1,234,567");
    assert_eq!(i(1234567, "_"), "1_234_567");
    assert_eq!(i(-42, "=6"), "-   42");
    assert_eq!(i(42, "^6"), "  42  ");
    assert_eq!(i(65, "c"), "A");
    assert_eq!(i(3, ".2f"), "3.00");
}

#[test]
fn bad_specs_are_errors() {
    assert!(
        format_value(&Value::Float(1.5), "d")
            .unwrap_err()
            .contains("Unknown format code 'd'")
    );
    assert!(
        format_value(&Value::None, ".2f")
            .unwrap_err()
            .contains("NoneType.__format__")
    );
    assert!(
        format_value(&Value::str("s"), "+")
            .unwrap_err()
            .contains("Sign not allowed")
    );
}

#[test]
fn percent_formatting() {
    let args = Value::tuple(vec![Value::str("Ann"), Value::Int(30), Value::Float(99.5)]);
    assert_eq!(
        percent_format("%s is %d, %.2f%%", &args).unwrap(),
        "Ann is 30, 99.50%"
    );
    assert_eq!(
        percent_format(
            "%5s|%-5s|",
            &Value::tuple(vec![Value::str("a"), Value::str("b")])
        )
        .unwrap(),
        "    a|b    |"
    );
    assert_eq!(
        percent_format("%s %s", &Value::str("x")).unwrap_err().1,
        "not enough arguments for format string"
    );
}

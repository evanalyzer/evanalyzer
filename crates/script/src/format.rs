//! # format
//!
//! Values as text, exactly as CPython writes them: `repr` and `str`
//! (shortest float repr, string quoting), the format-spec mini-language of
//! f-strings and `format()`, `%`-formatting and `str.format`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod printable;

use crate::memory;
use crate::value::{Value, ViewKind};
use std::cell::RefCell;

thread_local! {
    /// Containers being printed - a list holding itself prints `[...]`.
    static PRINTING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// `str(v)`
pub fn to_str(v: &Value) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        Value::Exception(e) => e.message(),
        Value::Object(o) => o.str(),
        other => repr(other),
    }
}

/// The widest text a format spec pads to.
const MAX_WIDTH: usize = 64 << 20;
/// Digits after the point (Rust formats no more than `u16::MAX`).
const MAX_PRECISION: usize = 10_000;

/// `repr(v)` for a host showing a script's value: the text ends after a few
/// MB (lists in lists can print far longer than they are), and it doesn't
/// count for the run.
pub fn bounded_repr(v: &Value) -> String {
    let _own_count = memory::start(Some(4 << 20), false);
    repr(v)
}

/// `repr(v)`
pub fn repr(v: &Value) -> String {
    let mut out = String::new();
    write_repr(&mut out, v);
    out
}

fn guarded(out: &mut String, ptr: usize, open: &str, close: &str, body: impl FnOnce(&mut String)) {
    let seen = PRINTING.with(|p| p.borrow().contains(&ptr));
    if seen {
        out.push_str(open);
        out.push_str("...");
        out.push_str(close);
        return;
    }
    PRINTING.with(|p| p.borrow_mut().push(ptr));
    body(out);
    PRINTING.with(|p| {
        p.borrow_mut().pop();
    });
}

fn write_items(out: &mut String, items: &[Value]) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            // A list in itself many times over: the run ends anyway.
            if memory::would_exceed(out.len()) {
                return;
            }
            out.push_str(", ");
        }
        write_repr(out, item);
    }
}

fn write_repr(out: &mut String, v: &Value) {
    let _nested = match v {
        Value::None | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => None,
        _ => match memory::nested() {
            Some(nested) => Some(nested),
            None => return,
        },
    };
    match v {
        Value::None | Value::Unbound => out.push_str("None"),
        Value::Bool(true) => out.push_str("True"),
        Value::Bool(false) => out.push_str("False"),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Float(f) => out.push_str(&float_repr(*f)),
        Value::Str(s) => out.push_str(&str_repr(s)),
        Value::List(l) => guarded(out, l.as_ptr() as usize, "[", "]", |out| {
            out.push('[');
            let items = l.borrow().clone();
            write_items(out, &items);
            out.push(']');
        }),
        Value::Tuple(t) => {
            out.push('(');
            write_items(out, t);
            if t.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        Value::Dict(d) => guarded(out, d.as_ptr() as usize, "{", "}", |out| {
            out.push('{');
            let entries: Vec<(Value, Value)> = d.borrow().map.values().cloned().collect();
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    if memory::would_exceed(out.len()) {
                        break;
                    }
                    out.push_str(", ");
                }
                write_repr(out, k);
                out.push_str(": ");
                write_repr(out, v);
            }
            out.push('}');
        }),
        Value::Set(s) => {
            let items = s.borrow().items();
            if items.is_empty() {
                out.push_str("set()");
            } else {
                out.push('{');
                write_items(out, &items);
                out.push('}');
            }
        }
        Value::Range(r) => {
            let (a, b, c) = **r;
            if c == 1 {
                out.push_str(&format!("range({a}, {b})"));
            } else {
                out.push_str(&format!("range({a}, {b}, {c})"));
            }
        }
        Value::Function(f) => {
            out.push_str(&format!("<function {}>", f.def.name));
        }
        Value::Builtin(i) => {
            out.push_str(&format!(
                "<built-in function {}>",
                crate::builtins::NAMES[*i as usize]
            ));
        }
        Value::Native(f) => out.push_str(&format!("<built-in function {}>", f.name)),
        Value::BoundMethod(m) => out.push_str(&format!(
            "<built-in method {} of {} object>",
            m.1,
            m.0.type_name()
        )),
        Value::Type(t) => out.push_str(&format!("<class '{}'>", t.name())),
        Value::Exception(e) => {
            out.push_str(e.kind.name());
            out.push('(');
            write_items(out, &e.args);
            out.push(')');
        }
        Value::Module(m) => out.push_str(&format!("<module '{}'>", m.name)),
        Value::Iterator(it) => out.push_str(&format!("<{} object>", it.borrow().type_name())),
        Value::DictView(view) => {
            let d = view.1.borrow();
            let (name, items) = match view.0 {
                ViewKind::Keys => ("dict_keys", d.keys()),
                ViewKind::Values => ("dict_values", d.values()),
                ViewKind::Items => ("dict_items", d.items()),
            };
            drop(d);
            out.push_str(name);
            out.push_str("([");
            write_items(out, &items);
            out.push_str("])");
        }
        Value::Object(o) => out.push_str(&o.repr()),
        Value::Ellipsis => out.push_str("Ellipsis"),
        Value::Cell(c) => write_repr(out, &c.borrow()),
    }
}

/// A string literal as `repr` writes it.
pub fn str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c if !is_printable(c) => {
                let n = c as u32;
                if n <= 0xff {
                    out.push_str(&format!("\\x{n:02x}"));
                } else if n <= 0xffff {
                    out.push_str(&format!("\\u{n:04x}"));
                } else {
                    out.push_str(&format!("\\U{n:08x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python's `str.isprintable` for one character.
pub fn is_printable(c: char) -> bool {
    printable::is_printable(c)
}

/// The shortest repr of a float, as CPython writes it (`0.1`, `1e+16`,
/// `1.5e-05`, `inf`).
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let (neg, digits, exp) = shortest_digits(f);
    let mut s = String::new();
    if neg {
        s.push('-');
    }
    if (-4..16).contains(&exp) {
        s.push_str(&fixed_from_digits(&digits, exp, 1));
    } else {
        s.push_str(&sci_from_digits(&digits, exp, false));
    }
    s
}

/// Sign, significant digits and the decimal exponent of the first digit.
fn shortest_digits(f: f64) -> (bool, String, i32) {
    let e = format!("{:e}", f);
    let (mant, exp) = e.split_once('e').unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    (neg, digits, exp.parse().unwrap())
}

/// Digits placed for an exponent, with at least `min_frac` decimals.
fn fixed_from_digits(digits: &str, exp: i32, min_frac: usize) -> String {
    let n = digits.len() as i32;
    let mut s = String::new();
    if exp >= 0 {
        if n <= exp + 1 {
            s.push_str(digits);
            for _ in 0..(exp + 1 - n) {
                s.push('0');
            }
            if min_frac > 0 {
                s.push('.');
                for _ in 0..min_frac {
                    s.push('0');
                }
            }
        } else {
            s.push_str(&digits[..(exp + 1) as usize]);
            s.push('.');
            s.push_str(&digits[(exp + 1) as usize..]);
        }
    } else {
        s.push_str("0.");
        for _ in 0..(-exp - 1) {
            s.push('0');
        }
        s.push_str(digits);
    }
    s
}

fn sci_from_digits(digits: &str, exp: i32, keep_point: bool) -> String {
    let mut s = String::new();
    s.push_str(&digits[..1]);
    if digits.len() > 1 {
        s.push('.');
        s.push_str(&digits[1..]);
    } else if keep_point {
        s.push('.');
    }
    s.push('e');
    s.push(if exp < 0 { '-' } else { '+' });
    s.push_str(&format!("{:02}", exp.abs()));
    s
}

// ------------------------------------------------------------ format spec

#[derive(Debug, Default, Clone)]
struct Spec {
    fill: Option<char>,
    align: Option<char>,
    sign: Option<char>,
    z: bool,
    alt: bool,
    zero: bool,
    width: usize,
    grouping: Option<char>,
    precision: Option<usize>,
    ty: Option<char>,
}

/// What [`parse_spec`] says about characters left over.
const INVALID_SPEC: &str = "Invalid format specifier";

fn parse_spec(spec: &str) -> Result<Spec, String> {
    let chars: Vec<char> = spec.chars().collect();
    let mut i = 0;
    let mut s = Spec::default();
    let is_align = |c: char| matches!(c, '<' | '>' | '=' | '^');
    if chars.len() >= 2 && is_align(chars[1]) {
        s.fill = Some(chars[0]);
        s.align = Some(chars[1]);
        i = 2;
    } else if !chars.is_empty() && is_align(chars[0]) {
        s.align = Some(chars[0]);
        i = 1;
    }
    if i < chars.len() && matches!(chars[i], '+' | '-' | ' ') {
        s.sign = Some(chars[i]);
        i += 1;
    }
    if i < chars.len() && chars[i] == 'z' {
        s.z = true;
        i += 1;
    }
    if i < chars.len() && chars[i] == '#' {
        s.alt = true;
        i += 1;
    }
    // With a fill given, a leading 0 is just a part of the width.
    if i < chars.len() && chars[i] == '0' && s.fill.is_none() {
        s.zero = true;
        i += 1;
    }
    let mut w = String::new();
    while i < chars.len() && chars[i].is_ascii_digit() {
        w.push(chars[i]);
        i += 1;
    }
    if !w.is_empty() {
        s.width = w
            .parse()
            .map_err(|_| "Too many decimal digits in format string".to_string())?;
    }
    if i < chars.len() && matches!(chars[i], ',' | '_') {
        s.grouping = Some(chars[i]);
        i += 1;
    }
    if i < chars.len() && chars[i] == '.' {
        i += 1;
        let mut p = String::new();
        while i < chars.len() && chars[i].is_ascii_digit() {
            p.push(chars[i]);
            i += 1;
        }
        if p.is_empty() {
            return Err("Format specifier missing precision".into());
        }
        s.precision = Some(
            p.parse()
                .map_err(|_| "Too many decimal digits in format string".to_string())?,
        );
    }
    if i < chars.len() {
        s.ty = Some(chars[i]);
        i += 1;
    }
    if i < chars.len() {
        return Err(INVALID_SPEC.into());
    }
    Ok(s)
}

/// `format(v, spec)`; the error is a ValueError's message.
pub fn format_value(v: &Value, spec: &str) -> Result<String, String> {
    if spec.is_empty() {
        return Ok(to_str(v));
    }
    let s = parse_spec(spec).map_err(|e| {
        if e == INVALID_SPEC {
            invalid_spec(spec, v)
        } else {
            e
        }
    })?;
    if s.width > MAX_WIDTH || memory::would_exceed(s.width) {
        return Err("the width is too large".into());
    }
    if s.precision.is_some_and(|p| p > MAX_PRECISION) && !matches!(v, Value::Str(_)) {
        return Err("precision too big".into());
    }
    match v {
        Value::Int(_) | Value::Bool(_) => {
            let i = v.as_int().unwrap();
            match s.ty {
                None | Some('d' | 'n' | 'b' | 'o' | 'x' | 'X' | 'c') => format_int(i, &s),
                Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%') => format_float(i as f64, &s),
                Some(t) => Err(format!(
                    "Unknown format code '{t}' for object of type '{}'",
                    v.type_name()
                )),
            }
        }
        Value::Float(f) => match s.ty {
            None | Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%' | 'n') => format_float(*f, &s),
            Some(t) => Err(format!(
                "Unknown format code '{t}' for object of type 'float'"
            )),
        },
        Value::Str(text) => {
            if let Some(t) = s.ty.filter(|t| *t != 's') {
                return Err(format!(
                    "Unknown format code '{t}' for object of type 'str'"
                ));
            }
            if s.sign.is_some() {
                return Err("Sign not allowed in string format specifier".into());
            }
            if s.z {
                return Err(
                    "Negative zero coercion (z) not allowed in string format specifier".into(),
                );
            }
            if s.alt {
                return Err("Alternate form (#) not allowed in string format specifier".into());
            }
            if let Some(g) = s.grouping {
                return Err(format!("Cannot specify '{g}' with 's'."));
            }
            if s.align == Some('=') {
                return Err("'=' alignment not allowed in string format specifier".into());
            }
            let body: String = match s.precision {
                Some(p) => text.chars().take(p).collect(),
                None => text.to_string(),
            };
            Ok(pad(&body, "", &s, '<'))
        }
        Value::None => Err("unsupported format string passed to NoneType.__format__".into()),
        Value::List(_) | Value::Tuple(_) | Value::Dict(_) | Value::Set(_) | Value::Range(_) => {
            Err(format!(
                "unsupported format string passed to {}.__format__",
                v.type_name()
            ))
        }
        other => {
            // Other objects format their str() with the string rules.
            let text = to_str(other);
            if s.ty.is_some() || s.sign.is_some() {
                return Err(format!(
                    "unsupported format string passed to {}.__format__",
                    other.type_name()
                ));
            }
            Ok(pad(&text, "", &s, '<'))
        }
    }
}

/// The message of a spec that cannot be read, with the type it was for.
fn invalid_spec(spec: &str, v: &Value) -> String {
    format!(
        "Invalid format specifier '{spec}' for object of type '{}'",
        v.type_name()
    )
}

/// Pads `body` (with `prefix` = sign/base prefix placed before `=` padding).
fn pad(body: &str, prefix: &str, s: &Spec, default_align: char) -> String {
    let fill = s.fill.unwrap_or(if s.zero { '0' } else { ' ' });
    let align = s.align.unwrap_or(match default_align {
        '>' if s.zero => '=',
        a => a,
    });
    let len = prefix.chars().count() + body.chars().count();
    if len >= s.width {
        return format!("{prefix}{body}");
    }
    let n = s.width - len;
    let fills = |k: usize| std::iter::repeat_n(fill, k).collect::<String>();
    match align {
        '<' => format!("{prefix}{body}{}", fills(n)),
        '^' => format!("{}{prefix}{body}{}", fills(n / 2), fills(n - n / 2)),
        '=' => format!("{prefix}{}{body}", fills(n)),
        _ => format!("{}{prefix}{body}", fills(n)),
    }
}

fn sign_prefix(neg: bool, s: &Spec) -> &'static str {
    if neg {
        "-"
    } else {
        match s.sign {
            Some('+') => "+",
            Some(' ') => " ",
            _ => "",
        }
    }
}

fn group(digits: &str, sep: char, every: usize) -> String {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i).is_multiple_of(every) {
            out.push(sep);
        }
        out.push(*c);
    }
    out
}

/// `digits` grouped by `sep`, filled up with grouped zeros to `min` characters
/// where the spec pads with zeros (`08,d`).
fn group_padded(digits: &str, sep: char, every: usize, min: usize, s: &Spec) -> String {
    let zeros =
        s.fill.unwrap_or(if s.zero { '0' } else { ' ' }) == '0' && s.align.is_none_or(|a| a == '=');
    if !zeros {
        return group(digits, sep, every);
    }
    // The fewest digits whose grouped text is at least `min` long; a text
    // never starts with the separator, so it may become one longer.
    let mut n = digits.len();
    while n + (n - 1) / every < min {
        n += 1;
    }
    group(&format!("{digits:0>n$}"), sep, every)
}

fn format_int(i: i64, s: &Spec) -> Result<String, String> {
    if s.precision.is_some() {
        return Err("Precision not allowed in integer format specifier".into());
    }
    if s.z {
        return Err("Negative zero coercion (z) not allowed in integer format specifier".into());
    }
    if s.ty == Some('c') {
        if s.sign.is_some() {
            return Err("Sign not allowed with integer format specifier 'c'".into());
        }
        let c = char::from_u32(i as u32)
            .filter(|_| (0..=0x10ffff).contains(&i))
            .ok_or("%c arg not in range(0x110000)")?;
        return Ok(pad(&c.to_string(), "", s, '<'));
    }
    let neg = i < 0;
    let mag = i.unsigned_abs();
    let (digits, base_prefix, every) = match s.ty {
        Some('b') => (format!("{mag:b}"), "0b", 4),
        Some('o') => (format!("{mag:o}"), "0o", 4),
        Some('x') => (format!("{mag:x}"), "0x", 4),
        Some('X') => (format!("{mag:X}"), "0X", 4),
        _ => (mag.to_string(), "", 3),
    };
    let mut prefix = sign_prefix(neg, s).to_string();
    if s.alt {
        prefix.push_str(base_prefix);
    }
    let digits = match s.grouping {
        Some(g) => {
            if g == ',' && every == 4 {
                return Err(format!("Cannot specify ',' with '{}'.", s.ty.unwrap()));
            }
            let min = s.width.saturating_sub(prefix.len());
            group_padded(&digits, g, every, min, s)
        }
        None => digits,
    };
    Ok(pad(&digits, &prefix, s, '>'))
}

fn format_float(f: f64, s: &Spec) -> Result<String, String> {
    let mut f = f;
    let mut neg = f.is_sign_negative() && !f.is_nan();
    if neg {
        f = -f;
    }
    let ty = s.ty;
    let upper = matches!(ty, Some('E' | 'F' | 'G'));
    let mut body = if f.is_nan() || f.is_infinite() {
        let t = if f.is_nan() { "nan" } else { "inf" };
        let t = if upper {
            t.to_uppercase()
        } else {
            t.to_string()
        };
        if ty == Some('%') { format!("{t}%") } else { t }
    } else {
        match ty {
            Some('f' | 'F' | '%') => {
                let percent = ty == Some('%');
                let p = s.precision.unwrap_or(6);
                let mut t = format!("{:.*}", p, if percent { f * 100.0 } else { f });
                if s.alt && p == 0 {
                    t.push('.');
                }
                if percent {
                    t.push('%');
                }
                t
            }
            Some('e' | 'E') => {
                let p = s.precision.unwrap_or(6);
                let t = format!("{:.*e}", p, f);
                let (m, e) = t.split_once('e').unwrap();
                let e: i32 = e.parse().unwrap();
                let mut m = m.to_string();
                if s.alt && p == 0 {
                    m.push('.');
                }
                let t = format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
                if upper { t.to_uppercase() } else { t }
            }
            Some('g' | 'G' | 'n') => {
                let t = general(f, s.precision.unwrap_or(6), s.alt, false);
                if upper { t.to_uppercase() } else { t }
            }
            None => match s.precision {
                None => float_repr(f),
                Some(p) => general(f, p, s.alt, true),
            },
            Some(t) => {
                return Err(format!(
                    "Unknown format code '{t}' for object of type 'float'"
                ));
            }
        }
    };
    if s.z
        && neg
        && body
            .chars()
            .all(|c| matches!(c, '0' | '.' | '%' | 'e' | '+' | '-'))
    {
        neg = false;
    }
    let prefix = sign_prefix(neg, s);
    if let Some(g) = s.grouping.filter(|_| f.is_finite()) {
        let (int_part, rest) = match body.find(|c: char| !c.is_ascii_digit()) {
            Some(i) => body.split_at(i),
            None => (body.as_str(), ""),
        };
        let min = s.width.saturating_sub(prefix.len() + rest.len());
        body = format!("{}{rest}", group_padded(int_part, g, 3, min, s));
    }
    Ok(pad(&body, prefix, s, '>'))
}

/// The `g` presentation (`repr_style`: the no-type variant with precision,
/// which keeps one decimal in fixed notation).
fn general(f: f64, precision: usize, alt: bool, repr_style: bool) -> String {
    let p = precision.max(1);
    if f == 0.0 {
        let mut t = "0".to_string();
        if alt {
            t.push('.');
            t.push_str(&"0".repeat(p - 1));
        } else if repr_style {
            t.push_str(".0");
        }
        return t;
    }
    let sci = format!("{:.*e}", p - 1, f);
    let (m, e) = sci.split_once('e').unwrap();
    let exp: i32 = e.parse().unwrap();
    let digits: String = m.chars().filter(|c| c.is_ascii_digit()).collect();
    let switch = if repr_style {
        exp >= p as i32 - 1
    } else {
        exp >= p as i32
    };
    if exp < -4 || switch {
        let mut d = digits.clone();
        if !alt {
            d = d.trim_end_matches('0').to_string();
            if d.is_empty() {
                d.push('0');
            }
        }
        sci_from_digits(&d, exp, alt)
    } else {
        let decimals = (p as i32 - 1 - exp).max(0) as usize;
        let mut t = format!("{:.*}", decimals, f);
        if !alt && t.contains('.') {
            t = t.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        if alt && !t.contains('.') {
            t.push('.');
        } else if repr_style && !t.contains('.') {
            t.push_str(".0");
        }
        t
    }
}

// ------------------------------------------------------------ % formatting

/// `fmt % args`; the error is (exception is a TypeError, message).
pub fn percent_format(fmt: &str, args: &Value) -> Result<String, (bool, String)> {
    let items: Vec<Value> = match args {
        Value::Tuple(t) => t.to_vec(),
        other => vec![other.clone()],
    };
    let dict = match args {
        Value::Dict(d) => Some(d.clone()),
        _ => None,
    };
    let mut out = String::new();
    let mut next = 0usize;
    let chars: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '%' {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        if i >= chars.len() {
            return Err((false, "incomplete format".into()));
        }
        let mut key = None;
        if chars[i] == '(' {
            let start = i + 1;
            let end = chars[start..]
                .iter()
                .position(|c| *c == ')')
                .ok_or((false, "incomplete format key".to_string()))?
                + start;
            key = Some(chars[start..end].iter().collect::<String>());
            i = end + 1;
        }
        let mut spec = String::new();
        while i < chars.len() && matches!(chars[i], '-' | '+' | ' ' | '#' | '0') {
            spec.push(match chars[i] {
                '-' => '<',
                c => c,
            });
            i += 1;
        }
        // `*`: the width or precision is the next argument.
        let mut star = |i: &mut usize| -> Result<Option<i64>, (bool, String)> {
            if chars.get(*i) != Some(&'*') {
                return Ok(None);
            }
            *i += 1;
            let n = items
                .get(next)
                .ok_or((true, "not enough arguments for format string".to_string()))?
                .as_int()
                .ok_or((true, "* wants int".to_string()))?;
            next += 1;
            Ok(Some(n))
        };
        let mut width = String::new();
        if let Some(n) = star(&mut i)? {
            if n < 0 {
                spec.push('<');
            }
            width = n.unsigned_abs().to_string();
        }
        while i < chars.len() && chars[i].is_ascii_digit() {
            width.push(chars[i]);
            i += 1;
        }
        if width
            .parse::<usize>()
            .map_or(!width.is_empty(), |w| w > MAX_WIDTH)
        {
            return Err((false, "the width is too large".into()));
        }
        let mut prec = String::new();
        if i < chars.len() && chars[i] == '.' {
            i += 1;
            prec.push('.');
            if let Some(n) = star(&mut i)? {
                prec.push_str(&n.max(0).to_string());
            }
            while i < chars.len() && chars[i].is_ascii_digit() {
                prec.push(chars[i]);
                i += 1;
            }
            if prec == "." {
                prec.push('0');
            }
        }
        if i >= chars.len() {
            return Err((false, "incomplete format".into()));
        }
        let conv = chars[i];
        i += 1;
        if conv == '%' {
            out.push('%');
            continue;
        }
        let arg = if let Some(k) = &key {
            let Some(d) = &dict else {
                return Err((true, "format requires a mapping".into()));
            };
            let d = d.borrow();
            d.get(&crate::value::Key::Str(k.as_str().into()))
                .cloned()
                .ok_or((false, format!("KEY:{k}")))?
        } else {
            let a = items
                .get(next)
                .cloned()
                .ok_or((true, "not enough arguments for format string".to_string()))?;
            next += 1;
            a
        };
        let left = spec.contains('<');
        let plus = spec.contains('+');
        let space = spec.contains(' ');
        let zero = spec.contains('0') && !left;
        let alt = spec.contains('#');
        let mut py_spec = String::new();
        if left {
            py_spec.push('<');
        }
        if plus {
            py_spec.push('+');
        } else if space {
            py_spec.push(' ');
        }
        if alt {
            py_spec.push('#');
        }
        if zero {
            py_spec.push('0');
        }
        py_spec.push_str(&width);
        let text = match conv {
            's' | 'r' | 'a' => {
                let t = if conv == 's' {
                    to_str(&arg)
                } else if conv == 'r' {
                    repr(&arg)
                } else {
                    crate::interp::ascii(&repr(&arg))
                };
                let t = match prec.strip_prefix('.') {
                    Some(p) => t.chars().take(p.parse().unwrap_or(0)).collect(),
                    None => t,
                };
                let w: usize = width.parse().unwrap_or(0);
                let n = t.chars().count();
                if n >= w {
                    t
                } else if left {
                    format!("{t}{}", " ".repeat(w - n))
                } else {
                    format!("{}{t}", " ".repeat(w - n))
                }
            }
            'd' | 'i' | 'u' => {
                let n = match &arg {
                    Value::Float(f) => f.trunc() as i64,
                    v => v.as_int().ok_or((
                        true,
                        format!(
                            "%{conv} format: a real number is required, not {}",
                            arg.type_name()
                        ),
                    ))?,
                };
                // A precision is the least number of digits.
                let digits: usize = prec.get(1..).and_then(|p| p.parse().ok()).unwrap_or(0);
                if digits > n.unsigned_abs().to_string().len() {
                    if digits > MAX_WIDTH {
                        return Err((false, "precision too big".into()));
                    }
                    let sign = if n < 0 {
                        "-"
                    } else if plus {
                        "+"
                    } else if space {
                        " "
                    } else {
                        ""
                    };
                    let t = format!("{sign}{:0>digits$}", n.unsigned_abs());
                    let w: usize = width.parse().unwrap_or(0);
                    if left {
                        format!("{t:<w$}")
                    } else {
                        format!("{t:>w$}")
                    }
                } else {
                    format_value(&Value::Int(n), &py_spec).map_err(|e| (false, e))?
                }
            }
            'x' | 'X' | 'o' => {
                let n = arg.as_int().ok_or((
                    true,
                    format!(
                        "%{conv} format: an integer is required, not {}",
                        arg.type_name()
                    ),
                ))?;
                format_value(&Value::Int(n), &format!("{py_spec}{conv}")).map_err(|e| (false, e))?
            }
            'e' | 'E' | 'f' | 'F' | 'g' | 'G' => {
                let f = arg.as_f64().ok_or((
                    true,
                    format!("must be real number, not {}", arg.type_name()),
                ))?;
                let p = if prec.is_empty() {
                    ".6".to_string()
                } else {
                    prec.clone()
                };
                format_value(&Value::Float(f), &format!("{py_spec}{p}{conv}"))
                    .map_err(|e| (false, e))?
            }
            'c' => match &arg {
                Value::Str(s) if s.chars().count() == 1 => s.to_string(),
                v => match v.as_int().and_then(|i| char::from_u32(i as u32)) {
                    Some(c) => c.to_string(),
                    None => return Err((true, "%c requires int or char".into())),
                },
            },
            other => {
                return Err((
                    false,
                    format!(
                        "unsupported format character '{other}' (0x{:x}) at index {}",
                        other as u32,
                        i - 1
                    ),
                ));
            }
        };
        out.push_str(&text);
    }
    // Whatever can be indexed by a key may be left unused (`'x' % [1]`).
    let keyed = matches!(
        args,
        Value::Dict(_) | Value::List(_) | Value::Range(_) | Value::Object(_)
    );
    if !keyed && next < items.len() {
        return Err((
            true,
            "not all arguments converted during string formatting".into(),
        ));
    }
    Ok(out)
}

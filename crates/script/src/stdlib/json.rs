//! # json
//!
//! `json.dumps` (CPython's text: `", "` / `": "` separators, `indent`,
//! `sort_keys`, `ensure_ascii`, `NaN`/`Infinity`) and `json.loads`
//! (objects keep their order; whole numbers become `int`). Files go
//! through `pathlib.Path.read_text` / `write_text`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, flag, integer, str_value};
use crate::host::{ModuleDef, NativeError, ParamSpec, Signature};
use crate::memory;
use crate::value::{Dict, Key, Value};
use std::fmt::Write;

struct Opts {
    indent: Option<String>,
    sort_keys: bool,
    ensure_ascii: bool,
    item_sep: String,
    key_sep: String,
}

fn quote(s: &str, ascii: bool, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (ascii && c as u32 >= 0x7f) => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{u:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn float_text(f: f64) -> String {
    if f.is_nan() {
        "NaN".into()
    } else if f.is_infinite() {
        if f > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else {
        crate::format::float_repr(f)
    }
}

fn key_text(k: &Value) -> Result<String, NativeError> {
    Ok(match k {
        Value::Str(s) => s.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float_text(*f),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::None => "null".into(),
        other => {
            return Err(NativeError::type_error(format!(
                "keys must be str, int, float, bool or None, not {}",
                other.type_name()
            )));
        }
    })
}

fn dump(v: &Value, o: &Opts, level: usize, out: &mut String) -> Result<(), NativeError> {
    let newline = |out: &mut String, level: usize| {
        if let Some(ind) = &o.indent {
            out.push('\n');
            for _ in 0..level {
                out.push_str(ind);
            }
        }
    };
    let Some(_nested) = memory::nested() else {
        return Ok(());
    };
    if memory::would_exceed(out.len()) {
        return Ok(());
    }
    match v {
        Value::None => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Float(f) => out.push_str(&float_text(*f)),
        Value::Str(s) => quote(s, o.ensure_ascii, out),
        Value::List(_) | Value::Tuple(_) => {
            let items: Vec<Value> = match v {
                Value::List(l) => l.borrow().clone(),
                Value::Tuple(t) => t.to_vec(),
                _ => Vec::new(),
            };
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&o.item_sep);
                }
                newline(out, level + 1);
                dump(it, o, level + 1, out)?;
            }
            newline(out, level);
            out.push(']');
        }
        Value::Dict(d) => {
            let mut items: Vec<(String, Value)> = Vec::new();
            for kv in d.borrow().items() {
                if let Value::Tuple(t) = &kv {
                    items.push((key_text(&t[0])?, t[1].clone()));
                }
            }
            if items.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            if o.sort_keys {
                items.sort_by(|a, b| a.0.cmp(&b.0));
            }
            out.push('{');
            for (i, (k, it)) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&o.item_sep);
                }
                newline(out, level + 1);
                quote(k, o.ensure_ascii, out);
                out.push_str(&o.key_sep);
                dump(it, o, level + 1, out)?;
            }
            newline(out, level);
            out.push('}');
        }
        other => {
            return Err(NativeError::type_error(format!(
                "Object of type {} is not JSON serializable",
                other.type_name()
            )));
        }
    }
    Ok(())
}

/// Starts the texts [`mark_special`] puts in (a private-use character).
const SPECIAL: char = '\u{f8ff}';

/// `NaN`, `Infinity` and `-Infinity` - which `dumps` writes and Python reads,
/// but which are no JSON - as marked texts.
fn mark_special(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("NaN") && !text.contains("Infinity") {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    let mut in_text = false;
    while let Some(c) = rest.chars().next() {
        let word = ["NaN", "Infinity", "-Infinity"]
            .into_iter()
            .find(|w| !in_text && rest.starts_with(w));
        let len = match word {
            Some(w) => {
                out.push('"');
                out.push(SPECIAL);
                out.push_str(w);
                out.push('"');
                w.len()
            }
            None => {
                // An escape in a text is one unit: `\"` does not end it.
                let len = match rest[c.len_utf8()..].chars().next() {
                    Some(n) if in_text && c == '\\' => 1 + n.len_utf8(),
                    _ => c.len_utf8(),
                };
                in_text ^= c == '"';
                out.push_str(&rest[..len]);
                len
            }
        };
        rest = &rest[len..];
    }
    out.into()
}

fn from_json(v: serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::None,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap_or(f64::NAN)),
        },
        serde_json::Value::String(s) => match s.strip_prefix(SPECIAL) {
            Some("NaN") => Value::Float(f64::NAN),
            Some("Infinity") => Value::Float(f64::INFINITY),
            Some("-Infinity") => Value::Float(f64::NEG_INFINITY),
            _ => str_value(s),
        },
        serde_json::Value::Array(a) => Value::list(a.into_iter().map(from_json).collect()),
        serde_json::Value::Object(m) => {
            let mut d = Dict::default();
            for (k, v) in m {
                let key: std::rc::Rc<str> = std::rc::Rc::from(k.as_str());
                d.insert(Key::Str(key.clone()), Value::Str(key), from_json(v));
            }
            Value::dict(d)
        }
    }
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("json");
    m.doc = "JSON text to values and back.".into();
    m.function(
        "dumps",
        Signature::new(vec![
            ParamSpec::required("obj"),
            ParamSpec::keyword("indent", "None"),
            ParamSpec::keyword("sort_keys", "False"),
            ParamSpec::keyword("ensure_ascii", "True"),
            ParamSpec::keyword("separators", "None"),
        ]),
        doc("The value as JSON text.", "json"),
        |ctx, args| {
            let a = bind(
                args,
                "dumps",
                &["obj", "indent", "sort_keys", "ensure_ascii", "separators"],
                1,
            )?;
            let indent = match &a[1] {
                Value::None => None,
                Value::Str(s) => Some(s.to_string()),
                v => {
                    let n = integer(v, "")?.max(0) as usize;
                    if n > 1000 {
                        return Err(NativeError::value_error(
                            "indent is too large (at most 1000)",
                        ));
                    }
                    Some(" ".repeat(n))
                }
            };
            let (mut item_sep, mut key_sep) = if indent.is_some() {
                (",".to_string(), ": ".to_string())
            } else {
                (", ".to_string(), ": ".to_string())
            };
            if !matches!(a[4], Value::None) {
                let seps = ctx.collect(&a[4])?;
                if seps.len() != 2 {
                    return Err(NativeError::value_error(
                        "separators must be (item_separator, key_separator)",
                    ));
                }
                item_sep = crate::format::to_str(&seps[0]);
                key_sep = crate::format::to_str(&seps[1]);
            }
            let o = Opts {
                indent,
                sort_keys: flag(&a[2], false),
                ensure_ascii: flag(&a[3], true),
                item_sep,
                key_sep,
            };
            let mut out = String::new();
            dump(&a[0], &o, 0, &mut out)?;
            crate::ops::check_str_len(out.len(), ctx.limits())?;
            Ok(str_value(out))
        },
    );
    m.function(
        "loads",
        Signature::new(vec![ParamSpec::required("s")]),
        doc("The value the JSON text describes.", "json"),
        |_, args| {
            let a = bind(args, "loads", &["s"], 1)?;
            let Some(text) = a[0].as_str() else {
                return Err(NativeError::type_error(format!(
                    "the JSON object must be str, bytes or bytearray, not {}",
                    a[0].type_name()
                )));
            };
            let v: serde_json::Value = serde_json::from_str(&mark_special(text))
                .map_err(|e| NativeError::value_error(format!("json.JSONDecodeError: {e}")))?;
            Ok(from_json(v))
        },
    );
    m
}

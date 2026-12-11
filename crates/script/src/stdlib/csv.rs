//! # csv
//!
//! `csv.reader` and `csv.DictReader` over lines of text (what
//! `Path.read_text().splitlines()` gives): quoted fields, doubled quotes,
//! `delimiter` and `quotechar`. Tables are written with pandas `to_csv`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, str_value};
use crate::host::{CallCtx, ModuleDef, NativeError, ParamSpec, Signature};
use crate::value::{Dict, Key, Value};
use std::rc::Rc;

/// One line's fields.
fn split_line(line: &str, delim: char, quote: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    let mut at_start = true;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == quote {
                if chars.peek() == Some(&quote) {
                    chars.next();
                    cur.push(quote);
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
            continue;
        }
        if c == quote && at_start {
            in_quotes = true;
            at_start = false;
        } else if c == delim {
            fields.push(std::mem::take(&mut cur));
            at_start = true;
        } else {
            cur.push(c);
            at_start = false;
        }
    }
    fields.push(cur);
    fields
}

fn one_char(v: &Value, default: char, what: &str) -> Result<char, NativeError> {
    match v {
        Value::None => Ok(default),
        Value::Str(s) if s.chars().count() == 1 => Ok(s.chars().next().unwrap_or(default)),
        _ => Err(NativeError::type_error(format!(
            "\"{what}\" must be a 1-character string"
        ))),
    }
}

fn rows(
    ctx: &mut CallCtx<'_>,
    lines: &Value,
    delim: &Value,
    quote: &Value,
) -> Result<Vec<Vec<String>>, NativeError> {
    let delim = one_char(delim, ',', "delimiter")?;
    let quote = one_char(quote, '"', "quotechar")?;
    let mut out = Vec::new();
    for line in ctx.collect(lines)? {
        let Some(text) = line.as_str() else {
            return Err(NativeError::new(
                crate::value::ExcKind::Exception,
                format!("iterator should return strings, not {}", line.type_name()),
            ));
        };
        let text = text.strip_suffix('\n').unwrap_or(text);
        let text = text.strip_suffix('\r').unwrap_or(text);
        out.push(if text.is_empty() {
            Vec::new()
        } else {
            split_line(text, delim, quote)
        });
    }
    Ok(out)
}

fn iterator(items: Vec<Value>) -> Value {
    Value::Iterator(Rc::new(std::cell::RefCell::new(
        crate::iter::ValueIter::seq(items, "_csv.reader"),
    )))
}

pub(super) fn module() -> ModuleDef {
    let mut m = ModuleDef::new("csv");
    m.doc = "Reading comma-separated lines.".into();
    m.function(
        "reader",
        Signature::new(vec![
            ParamSpec::required("csvfile"),
            ParamSpec::keyword("delimiter", "','"),
            ParamSpec::keyword("quotechar", "'\"'"),
        ]),
        doc("The rows of the lines, each a list of texts.", "csv"),
        |ctx, args| {
            let a = bind(args, "reader", &["csvfile", "delimiter", "quotechar"], 1)?;
            let rows = rows(ctx, &a[0], &a[1], &a[2])?;
            Ok(iterator(
                rows.into_iter()
                    .map(|r| Value::list(r.into_iter().map(str_value).collect()))
                    .collect(),
            ))
        },
    );
    m.function(
        "DictReader",
        Signature::new(vec![
            ParamSpec::required("f"),
            ParamSpec::optional("fieldnames", "None"),
            ParamSpec::keyword("delimiter", "','"),
            ParamSpec::keyword("quotechar", "'\"'"),
        ]),
        doc(
            "The rows as dicts, by the first row's names (or fieldnames).",
            "csv",
        ),
        |ctx, args| {
            let a = bind(
                args,
                "DictReader",
                &["f", "fieldnames", "delimiter", "quotechar"],
                1,
            )?;
            let mut rows = rows(ctx, &a[0], &a[2], &a[3])?
                .into_iter()
                .filter(|r| !r.is_empty());
            let names: Vec<String> = match &a[1] {
                Value::None => rows.next().unwrap_or_default(),
                v => ctx.collect(v)?.iter().map(crate::format::to_str).collect(),
            };
            let mut out = Vec::new();
            for row in rows {
                let mut d = Dict::default();
                for (i, name) in names.iter().enumerate() {
                    let key: Rc<str> = Rc::from(name.as_str());
                    let v = row.get(i).map_or(Value::None, str_value);
                    d.insert(Key::Str(key.clone()), Value::Str(key), v);
                }
                if row.len() > names.len() {
                    let rest = row[names.len()..].iter().map(str_value).collect();
                    d.insert(Key::None, Value::None, Value::list(rest));
                }
                out.push(Value::dict(d));
            }
            Ok(iterator(out))
        },
    );
    m
}

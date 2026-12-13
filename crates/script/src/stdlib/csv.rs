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

/// The rows of lines; a quoted field may go on over several of them.
struct Rows {
    delim: char,
    quote: char,
    rows: Vec<Vec<String>>,
    fields: Vec<String>,
    field: String,
    in_quotes: bool,
}

impl Rows {
    fn line(&mut self, line: &str) {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let text = text.strip_suffix('\r').unwrap_or(text);
        if text.is_empty() && !self.in_quotes {
            self.rows.push(Vec::new());
            return;
        }
        let mut chars = text.chars().peekable();
        let mut at_start = !self.in_quotes;
        while let Some(c) = chars.next() {
            if self.in_quotes {
                if c != self.quote {
                    self.field.push(c);
                } else if chars.peek() == Some(&self.quote) {
                    chars.next();
                    self.field.push(c);
                } else {
                    self.in_quotes = false;
                }
            } else if c == self.quote && at_start {
                self.in_quotes = true;
                at_start = false;
            } else if c == self.delim {
                self.fields.push(std::mem::take(&mut self.field));
                at_start = true;
            } else {
                self.field.push(c);
                at_start = false;
            }
        }
        if self.in_quotes {
            self.field.push_str(&line[text.len()..]);
        } else {
            self.end_row();
        }
    }

    fn end_row(&mut self) {
        self.fields.push(std::mem::take(&mut self.field));
        self.rows.push(std::mem::take(&mut self.fields));
    }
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
    let mut out = Rows {
        delim: one_char(delim, ',', "delimiter")?,
        quote: one_char(quote, '"', "quotechar")?,
        rows: Vec::new(),
        fields: Vec::new(),
        field: String::new(),
        in_quotes: false,
    };
    for line in ctx.collect(lines)? {
        let Some(text) = line.as_str() else {
            return Err(NativeError::new(
                crate::value::ExcKind::Exception,
                format!(
                    "iterator should return strings, not {} (the file should be opened in text mode)",
                    line.type_name()
                ),
            ));
        };
        out.line(text);
    }
    if out.in_quotes {
        out.end_row();
    }
    Ok(out.rows)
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

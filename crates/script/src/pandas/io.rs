//! # io
//!
//! `pd.read_csv` and `to_csv` like pandas' C parser and CSV writer:
//! column types guessed per column (int64, float64 when a value is
//! missing or has a fraction, bool, else object), pandas' missing-value
//! texts, `a.1` for a repeated header name; written with the index,
//! minimal quoting, floats as Python's repr and missing values empty.
//! Files go through the host, so the sandbox decides.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, nan};
use super::fmt::csv_value;
use super::frame::{FrameData, new_frame};
use super::index::Index;
use super::series::SeriesData;
use crate::host::{Args, CallCtx, NativeError};
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::Value;

/// The texts pandas reads as missing.
const NA_TEXTS: [&str; 19] = [
    "", "#N/A", "#N/A N/A", "#NA", "-1.#IND", "-1.#QNAN", "-NaN", "-nan", "1.#IND", "1.#QNAN",
    "<NA>", "N/A", "NA", "NULL", "NaN", "None", "n/a", "nan", "null",
];

/// The records of a CSV text (quoted fields may span lines); blank
/// lines are skipped. Each record with its 1-based line number.
fn records(text: &str, sep: char) -> Vec<(usize, Vec<String>)> {
    let mut out = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut at_start = true;
    let mut line = 1usize;
    let mut start_line = 1usize;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                cur.push(c);
            }
            continue;
        }
        match c {
            '"' if at_start => {
                in_quotes = true;
                at_start = false;
                any = true;
            }
            '\r' => {}
            '\n' => {
                if any || !cur.is_empty() || !fields.is_empty() {
                    fields.push(std::mem::take(&mut cur));
                    out.push((start_line, std::mem::take(&mut fields)));
                }
                any = false;
                at_start = true;
                line += 1;
                start_line = line;
            }
            c if c == sep => {
                fields.push(std::mem::take(&mut cur));
                at_start = true;
                any = true;
            }
            c => {
                cur.push(c);
                at_start = false;
                any = true;
            }
        }
    }
    if any || !cur.is_empty() || !fields.is_empty() {
        fields.push(cur);
        out.push((start_line, fields));
    }
    out
}

fn parse_int(t: &str) -> Option<i64> {
    let t = t.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<i64>().ok()
}

fn parse_f64(t: &str) -> Option<f64> {
    let t = t.trim();
    let lower = t.to_ascii_lowercase();
    match lower.trim_start_matches(['+', '-']) {
        "inf" | "infinity" => {
            return Some(if lower.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            });
        }
        _ => {}
    }
    if t.is_empty()
        || !t
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    t.parse::<f64>().ok()
}

fn parse_bool(t: &str) -> Option<bool> {
    match t {
        "True" | "TRUE" | "true" => Some(true),
        "False" | "FALSE" | "false" => Some(false),
        _ => None,
    }
}

/// A column from its texts, typed like pandas guesses.
fn infer(texts: Vec<Option<String>>) -> Col {
    let present: Vec<&str> = texts.iter().flatten().map(String::as_str).collect();
    let missing = present.len() < texts.len();
    if present.is_empty() {
        return Col::Float(vec![f64::NAN; texts.len()]);
    }
    if present.iter().all(|t| parse_int(t).is_some()) {
        if missing {
            return Col::Float(
                texts
                    .iter()
                    .map(|t| {
                        t.as_deref()
                            .and_then(parse_int)
                            .map_or(f64::NAN, |i| i as f64)
                    })
                    .collect(),
            );
        }
        return Col::Int(present.iter().filter_map(|t| parse_int(t)).collect());
    }
    if present.iter().all(|t| parse_f64(t).is_some()) {
        return Col::Float(
            texts
                .iter()
                .map(|t| t.as_deref().and_then(parse_f64).unwrap_or(f64::NAN))
                .collect(),
        );
    }
    if present.iter().all(|t| parse_bool(t).is_some()) {
        if !missing {
            return Col::Bool(present.iter().filter_map(|t| parse_bool(t)).collect());
        }
        return Col::Obj(
            texts
                .iter()
                .map(|t| {
                    t.as_deref()
                        .and_then(parse_bool)
                        .map_or_else(nan, Value::Bool)
                })
                .collect(),
        );
    }
    Col::Obj(
        texts
            .into_iter()
            .map(|t| t.map_or_else(nan, str_value))
            .collect(),
    )
}

/// `pd.read_csv(path, sep, usecols, index_col, nrows, skiprows)`.
pub(crate) fn read_csv(ctx: &mut CallCtx<'_>, args: Args) -> Result<Value, NativeError> {
    let a = bind(
        args,
        "read_csv",
        &[
            "filepath_or_buffer",
            "sep",
            "usecols",
            "index_col",
            "nrows",
            "skiprows",
        ],
        1,
    )?;
    let path = crate::stdlib::path::path_text(&a[0])?;
    let bytes = ctx.host_dyn().read_file(&path)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| NativeError::value_error(format!("'{path}' is not UTF-8 text")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let sep = match &a[1] {
        Value::None => ',',
        Value::Str(s) if s.chars().count() == 1 => s.chars().next().unwrap_or(','),
        Value::Str(s) if &**s == "\\t" => '\t',
        other => {
            return Err(NativeError::value_error(format!(
                "sep must be one character in internal scripts, not {}",
                crate::format::repr(other)
            )));
        }
    };
    let mut recs = records(text, sep);
    // skiprows: the first n lines, or the listed line numbers (0-based).
    match &a[5] {
        Value::None => {}
        Value::Int(n) => recs.retain(|(l, _)| *l as i64 > *n),
        v => {
            let skip: Vec<i64> = ctx
                .collect(v)?
                .iter()
                .map(|x| integer(x, ""))
                .collect::<Result<_, _>>()?;
            recs.retain(|(l, _)| !skip.contains(&(*l as i64 - 1)));
        }
    }
    if recs.is_empty() {
        return Err(NativeError::new(
            crate::value::ExcKind::ValueError,
            "No columns to parse from file",
        ));
    }
    let (_, header) = recs.remove(0);
    let mut names: Vec<String> = Vec::with_capacity(header.len());
    for (i, h) in header.iter().enumerate() {
        let base = if h.is_empty() {
            format!("Unnamed: {i}")
        } else {
            h.clone()
        };
        let mut name = base.clone();
        let mut k = 1;
        while names.contains(&name) {
            name = format!("{base}.{k}");
            k += 1;
        }
        names.push(name);
    }
    if let Value::Int(n) = &a[4] {
        recs.truncate((*n).max(0) as usize);
    }
    let width = names.len();
    let mut texts: Vec<Vec<Option<String>>> = vec![Vec::with_capacity(recs.len()); width];
    for (line, r) in recs {
        if r.len() > width {
            return Err(NativeError::new(
                crate::value::ExcKind::ValueError,
                format!(
                    "Error tokenizing data. C error: Expected {width} fields in line {line}, saw {}",
                    r.len()
                ),
            ));
        }
        let mut r = r.into_iter();
        for col in texts.iter_mut() {
            let t = r.next();
            col.push(t.filter(|t| !NA_TEXTS.contains(&t.as_str())));
        }
    }
    let mut cols: Vec<(Value, Col)> = names
        .iter()
        .zip(texts)
        .map(|(n, t)| (str_value(n.as_str()), infer(t)))
        .collect();
    if !matches!(a[2], Value::None) {
        let want: Vec<Value> = ctx.collect(&a[2])?;
        for w in &want {
            if !cols.iter().any(|(l, _)| crate::ops::eq(l, w)) {
                return Err(NativeError::value_error(format!(
                    "Usecols do not match columns, columns expected but not found: [{}]",
                    crate::format::repr(w)
                )));
            }
        }
        cols.retain(|(l, _)| want.iter().any(|w| crate::ops::eq(l, w)));
    }
    let n = cols.first().map_or(0, |(_, c)| c.len());
    let mut f = FrameData {
        cols,
        index: Index::range(n),
        columns_name: None,
    };
    match &a[3] {
        Value::None => {}
        Value::Bool(false) => {}
        v => {
            let label = match v {
                Value::Int(i) => f
                    .cols
                    .get(*i as usize)
                    .map(|c| c.0.clone())
                    .ok_or_else(|| NativeError::index_error("index_col out of range"))?,
                other => other.clone(),
            };
            let p = f
                .position(&label)
                .ok_or_else(|| NativeError::missing_key(label.clone()))?;
            let (l, c) = f.cols.remove(p);
            f.index = Index::values(c.values(), Some(crate::format::to_str(&l)));
        }
    }
    let FrameData { cols, index, .. } = f;
    Ok(new_frame(cols, index))
}

/// One CSV field with minimal quoting.
fn field(text: String, sep: char) -> String {
    if text.contains(sep) || text.contains('"') || text.contains('\n') || text.contains('\r') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

struct CsvOptions {
    path: Value,
    sep: char,
    index: bool,
    header: bool,
    float_format: Option<String>,
    na_rep: String,
}

fn options(args: Args, name: &str) -> Result<(CsvOptions, Value), NativeError> {
    let a = bind(
        args,
        name,
        &[
            "path_or_buf",
            "sep",
            "index",
            "header",
            "float_format",
            "na_rep",
            "columns",
        ],
        0,
    )?;
    let sep = match &a[1] {
        Value::None => ',',
        Value::Str(s) if s.chars().count() == 1 => s.chars().next().unwrap_or(','),
        other => {
            return Err(NativeError::type_error(format!(
                "\"delimiter\" must be a 1-character string, not {}",
                crate::format::repr(other)
            )));
        }
    };
    let float_format = match &a[4] {
        Value::None => None,
        Value::Str(s) => Some(s.to_string()),
        _ => {
            return Err(NativeError::type_error(
                "float_format must be a format text like '%.3f' in internal scripts",
            ));
        }
    };
    Ok((
        CsvOptions {
            path: a[0].clone(),
            sep,
            index: flag(&a[2], true),
            header: flag(&a[3], true),
            float_format,
            na_rep: a[5].as_str().unwrap_or("").to_string(),
        },
        a[6].clone(),
    ))
}

fn value_text(v: &Value, o: &CsvOptions) -> String {
    if super::col::is_missing(v) {
        return o.na_rep.clone();
    }
    csv_value(v, o.float_format.as_deref())
}

fn write(ctx: &mut CallCtx<'_>, o: &CsvOptions, text: String) -> Result<Value, NativeError> {
    match &o.path {
        Value::None => Ok(str_value(text)),
        p => {
            let path = crate::stdlib::path::path_text(p)?;
            ctx.host_dyn().write_file(&path, text.as_bytes())?;
            Ok(Value::None)
        }
    }
}

fn table_text(cols: &[(Value, &Col)], index: &Index, o: &CsvOptions) -> String {
    let mut out = String::new();
    let sep = o.sep.to_string();
    if o.header {
        let mut head: Vec<String> = Vec::new();
        if o.index {
            for n in &index.names {
                head.push(field(n.clone().unwrap_or_default(), o.sep));
            }
        }
        head.extend(
            cols.iter()
                .map(|(l, _)| field(crate::format::to_str(l), o.sep)),
        );
        out.push_str(&head.join(&sep));
        out.push('\n');
    }
    for i in 0..index.len() {
        let mut row: Vec<String> = Vec::new();
        if o.index {
            let label = index.get(i);
            match (&label, index.levels()) {
                (Value::Tuple(t), l) if l > 1 => {
                    row.extend(t.iter().map(|v| field(value_text(v, o), o.sep)))
                }
                _ => row.push(field(value_text(&label, o), o.sep)),
            }
        }
        row.extend(
            cols.iter()
                .map(|(_, c)| field(value_text(&c.get(i), o), o.sep)),
        );
        if row.len() == 1 && row[0].is_empty() {
            // An empty line would be no row at all.
            row[0].push_str("\"\"");
        }
        out.push_str(&row.join(&sep));
        out.push('\n');
    }
    out
}

/// `df.to_csv(path_or_buf=None, sep, index, header, float_format, na_rep, columns)`.
pub(crate) fn frame_to_csv(
    f: &FrameData,
    ctx: &mut CallCtx<'_>,
    args: Args,
) -> Result<Value, NativeError> {
    let (o, columns) = options(args, "to_csv")?;
    let cols: Vec<(Value, &Col)> = match &columns {
        Value::None => f.cols.iter().map(|(l, c)| (l.clone(), c)).collect(),
        v => {
            let want = ctx.collect(v)?;
            want.iter()
                .map(|w| f.column(w).map(|c| (w.clone(), c)))
                .collect::<Result<_, _>>()?
        }
    };
    let text = table_text(&cols, &f.index, &o);
    write(ctx, &o, text)
}

/// `s.to_csv(...)`: the index and the values (header: the name or `0`).
pub(crate) fn series_to_csv(
    s: &SeriesData,
    ctx: &mut CallCtx<'_>,
    args: Args,
) -> Result<Value, NativeError> {
    let (o, _) = options(args, "to_csv")?;
    let name = if matches!(s.name, Value::None) {
        str_value("0")
    } else {
        s.name.clone()
    };
    let text = table_text(&[(name, &s.col)], &s.index, &o);
    write(ctx, &o, text)
}

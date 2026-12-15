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

use super::col::{Col, DType};
use super::csv_reader::CsvReader;
use super::fmt::csv_value;
use super::frame::{FrameData, new_frame};
use super::index::Index;
use super::series::SeriesData;
use super::table::{Building, Table};
use crate::host::{Args, CallCtx, NativeError};
use crate::stdlib::{bind, flag, integer, str_value};
use crate::value::{ExcKind, Value};

/// The texts pandas reads as missing.
const NA_TEXTS: [&str; 19] = [
    "", "#N/A", "#N/A N/A", "#NA", "-1.#IND", "-1.#QNAN", "-NaN", "-nan", "1.#IND", "1.#QNAN",
    "<NA>", "N/A", "NA", "NULL", "NaN", "None", "n/a", "nan", "null",
];

pub(super) fn parse_int(t: &str) -> Option<i64> {
    let t = t.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<i64>().ok()
}

pub(super) fn parse_f64(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty()
        || !t
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        let name = t.trim_start_matches(['+', '-']);
        return (name.eq_ignore_ascii_case("inf") || name.eq_ignore_ascii_case("infinity"))
            .then_some(if t.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            });
    }
    t.parse::<f64>().ok()
}

pub(super) fn parse_bool(t: &str) -> Option<bool> {
    match t {
        "True" | "TRUE" | "true" => Some(true),
        "False" | "FALSE" | "false" => Some(false),
        _ => None,
    }
}

pub(super) fn is_na_text(t: &str) -> bool {
    // The longest of them has nine letters.
    t.len() <= 9 && NA_TEXTS.contains(&t)
}

/// The type pandas guesses for a column whose texts (without the missing
/// ones) `all` tests; `Obj` also for bools with gaps.
pub(super) fn guess(all: impl Fn(&dyn Fn(&str) -> bool) -> bool, missing: bool) -> DType {
    if all(&|t| parse_int(t).is_some()) {
        if missing { DType::Float } else { DType::Int }
    } else if all(&|t| parse_f64(t).is_some()) {
        DType::Float
    } else if !missing && all(&|t| parse_bool(t).is_some()) {
        DType::Bool
    } else {
        DType::Obj
    }
}

/// The columns' names: an empty one numbered, a repeated one with `.1`.
pub(super) fn unique_names(header: &[String]) -> Vec<String> {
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
    names
}

/// `skiprows`: the first n lines, or the listed ones (from 0).
enum Skip {
    None,
    First(i64),
    Lines(Vec<i64>),
}

impl Skip {
    /// The line `line` (from 1).
    fn skips(&self, line: usize) -> bool {
        match self {
            Skip::None => false,
            Skip::First(n) => line as i64 <= *n,
            Skip::Lines(lines) => lines.contains(&(line as i64 - 1)),
        }
    }
}

/// Which of `names` `usecols` asks for; an error for one that isn't there.
fn wanted(names: &[String], usecols: Option<&[Value]>) -> Result<Vec<bool>, NativeError> {
    let Some(usecols) = usecols else {
        return Ok(vec![true; names.len()]);
    };
    let is = |w: &Value, n: &String| w.as_str() == Some(n.as_str());
    for w in usecols {
        if !names.iter().any(|n| is(w, n)) {
            return Err(NativeError::value_error(format!(
                "Usecols do not match columns, columns expected but not found: [{}]",
                crate::format::repr(w)
            )));
        }
    }
    Ok(names
        .iter()
        .map(|n| usecols.iter().any(|w| is(w, n)))
        .collect())
}

/// Reads the file at `path` into columns, record by record. A column
/// starts as what its first value is; one that turns out to be texts after
/// numbers is read again as texts, with the next pass over the file. The
/// columns `usecols` leaves out are not kept (they come back empty).
fn read_table(
    ctx: &mut CallCtx<'_>,
    path: &str,
    sep: char,
    usecols: Option<&[Value]>,
    nrows: Option<usize>,
    skip: &Skip,
) -> Result<Table, NativeError> {
    let no_text = || NativeError::value_error(format!("'{path}' is not UTF-8 text"));
    let io = |e: std::io::Error| NativeError::new(ExcKind::OSError, format!("{e}: '{path}'"));
    let mut done: Option<(Vec<String>, Vec<Building>)> = None;
    loop {
        let mut reader = CsvReader::new(ctx.host_dyn().open_file(path)?, sep);
        let header = loop {
            if !reader.next().map_err(io)? {
                return Err(NativeError::new(
                    ExcKind::ValueError,
                    "No columns to parse from file",
                ));
            }
            if !skip.skips(reader.record_line()) {
                let mut header = Vec::with_capacity(reader.len());
                while let Some(name) = reader.field(header.len()) {
                    header.push(name.map_err(|_| no_text())?.to_string());
                }
                break header;
            }
        };
        let (names, mut cols) = match done.take() {
            Some(done) => done,
            None => {
                let names = unique_names(&header);
                let cols = wanted(&names, usecols)?
                    .into_iter()
                    .map(|w| {
                        if w {
                            Building::Missing(0)
                        } else {
                            Building::Left
                        }
                    })
                    .collect();
                (names, cols)
            }
        };
        // Which columns this pass reads: all, then those to read again.
        let reading: Vec<usize> = (0..cols.len())
            .filter(|i| cols[*i].len() == Some(0))
            .collect();
        let mut rows = 0;
        while nrows.is_none_or(|n| rows < n) && reader.next().map_err(io)? {
            if skip.skips(reader.record_line()) {
                continue;
            }
            if reader.len() > names.len() {
                return Err(NativeError::new(
                    ExcKind::ValueError,
                    format!(
                        "Error tokenizing data. C error: Expected {} fields in line {}, saw {}",
                        names.len(),
                        reader.record_line(),
                        reader.len()
                    ),
                ));
            }
            for i in &reading {
                match reader.field(*i) {
                    Some(text) => cols[*i].read(text.map_err(|_| no_text())?),
                    None => cols[*i].missing(),
                }
            }
            rows += 1;
        }
        let mut again = false;
        for col in &mut cols {
            if matches!(col, Building::Again) {
                *col = Building::Text(Default::default());
                again = true;
            }
        }
        if again && rows > 0 {
            done = Some((names, cols));
            continue;
        }
        return Ok(Table {
            names,
            cols: cols.into_iter().map(Building::finish).collect(),
        });
    }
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
    let want = match &a[2] {
        Value::None => None,
        v => Some(ctx.collect(v)?),
    };
    let nrows = match &a[4] {
        Value::Int(n) => Some((*n).max(0) as usize),
        _ => None,
    };
    let skip = match &a[5] {
        Value::None => Skip::None,
        Value::Int(n) => Skip::First(*n),
        v => Skip::Lines(
            ctx.collect(v)?
                .iter()
                .map(|x| integer(x, ""))
                .collect::<Result<_, _>>()?,
        ),
    };
    let table = match ctx.host_dyn().table(&path) {
        Some(table) => {
            let table = table?;
            if sep != ',' || !matches!(skip, Skip::None | Skip::First(0)) {
                return Err(NativeError::value_error(format!(
                    "'{path}' has ',' between its columns and no lines to skip: \
                     read it without sep and skiprows"
                )));
            }
            let table = match nrows {
                Some(n) if n < table.rows() => table.head(n),
                _ => table,
            };
            wanted(&table.names, want.as_deref())?;
            table
        }
        None => read_table(ctx, &path, sep, want.as_deref(), nrows, &skip)?,
    };
    let mut cols: Vec<(Value, Col)> = table
        .names
        .iter()
        .map(|n| str_value(n.as_str()))
        .zip(table.cols)
        .collect();
    if let Some(want) = &want {
        cols.retain(|(l, _)| want.iter().any(|w| crate::ops::eq(l, w)));
    }
    for (_, c) in &cols {
        match c {
            Col::Obj(v) => crate::memory::items(v.len()),
            c => crate::memory::cells(c.len()),
        }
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

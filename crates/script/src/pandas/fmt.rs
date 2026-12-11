//! # fmt
//!
//! How pandas 2.2 prints a frame and a series (`print(df)`), so a script
//! prints the same text inside the app and in CPython: values formatted
//! per column (floats with 6 decimals, the common trailing zeros cut;
//! scientific when a value is tiny or a long one huge), a space before
//! every value, right-aligned columns, a left-aligned index, a row with
//! the index's name, more than 60 rows cut to the first and last 5 with
//! a `...` row, more than 20 columns cut to the first and last 10, and
//! lines wider than 80 characters wrapped with `\`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::Col;
use super::index::Index;
use crate::value::Value;

const PRECISION: usize = 6;
const MAX_ROWS: usize = 60;
const MIN_ROWS: usize = 10;
const MAX_COLS: usize = 20;
const LINE_WIDTH: usize = 80;

fn width(s: &str) -> usize {
    s.chars().count()
}

fn rjust(s: &str, w: usize) -> String {
    let n = width(s);
    if n >= w {
        s.to_string()
    } else {
        format!("{}{s}", " ".repeat(w - n))
    }
}

fn ljust(s: &str, w: usize) -> String {
    let n = width(s);
    if n >= w {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(w - n))
    }
}

fn center(s: &str, w: usize) -> String {
    let n = width(s);
    if n >= w {
        return s.to_string();
    }
    // Python's str.center: the extra space goes right when odd... like
    // CPython: left = pad // 2 + (pad & w & 1).
    let pad = w - n;
    let left = pad / 2 + (pad & w & 1);
    format!("{}{s}{}", " ".repeat(left), " ".repeat(pad - left))
}

/// A text as pandas shows it in a cell (tabs and line ends escaped).
fn cell_text(v: &Value) -> String {
    match v {
        Value::None => "None".into(),
        Value::Float(f) if f.is_nan() => "NaN".into(),
        Value::Str(s) => s
            .replace('\t', "\\t")
            .replace('\r', "\\r")
            .replace('\n', "\\n"),
        Value::List(_) | Value::Tuple(_) => seq_text(v),
        other => crate::format::to_str(other),
    }
}

/// pandas' `pprint_thing` for a list or tuple in a cell: items as `str`,
/// so texts lose their quotes (`[a, b]`); dicts keep their repr.
fn seq_text(v: &Value) -> String {
    let item = |x: &Value| match x {
        Value::List(_) | Value::Tuple(_) => seq_text(x),
        other => crate::format::to_str(other),
    };
    match v {
        Value::List(l) => format!(
            "[{}]",
            l.borrow().iter().map(item).collect::<Vec<_>>().join(", ")
        ),
        Value::Tuple(t) if t.len() == 1 => format!("({},)", item(&t[0])),
        Value::Tuple(t) => format!("({})", t.iter().map(item).collect::<Vec<_>>().join(", ")),
        other => crate::format::to_str(other),
    }
}

/// Cuts the trailing zeros all numbers share, keeping one decimal.
fn trim_zeros(values: &mut [String]) {
    let is_num = |s: &str| {
        let t = s.trim_start();
        let t = t.strip_prefix(['-', '+']).unwrap_or(t);
        match t.split_once('.') {
            Some((a, b)) => {
                !a.is_empty()
                    && a.bytes().all(|c| c.is_ascii_digit())
                    && b.bytes().all(|c| c.is_ascii_digit())
            }
            None => false,
        }
    };
    loop {
        let nums: Vec<&String> = values.iter().filter(|s| is_num(s)).collect();
        if nums.is_empty() || !nums.iter().all(|s| s.ends_with('0')) {
            break;
        }
        for s in values.iter_mut() {
            if is_num(s) {
                s.pop();
            }
        }
    }
    for s in values.iter_mut() {
        if is_num(s) && s.ends_with('.') {
            s.push('0');
        }
    }
}

fn fixed(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 {
            " inf".into()
        } else {
            "-inf".into()
        };
    }
    let s = format!("{f:.PRECISION$}");
    if s.starts_with('-') {
        s
    } else {
        format!(" {s}")
    }
}

/// Python's `'{: .6e}'.format(f)`.
fn sci(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 {
            " inf".into()
        } else {
            "-inf".into()
        };
    }
    let s = format!("{f:.PRECISION$e}");
    // Rust: 1.234568e6 → Python: 1.234568e+06
    let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = exp.parse().unwrap_or(0);
    let body = format!("{mant}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    if body.starts_with('-') {
        body
    } else {
        format!(" {body}")
    }
}

/// A float column's cells (with the sign space).
pub(crate) fn float_cells(values: &[f64]) -> Vec<String> {
    let mut cells: Vec<String> = values.iter().map(|f| fixed(*f)).collect();
    trim_zeros(&mut cells);
    let maxlen = cells.iter().map(|s| width(s)).max().unwrap_or(0);
    let too_long = maxlen > PRECISION + 6;
    let large = values.iter().any(|f| f.abs() > 1e6 && f.is_finite());
    let small = values
        .iter()
        .any(|f| f.abs() < 10f64.powi(-(PRECISION as i32)) && *f != 0.0);
    if small || (too_long && large) {
        return values.iter().map(|f| sci(*f)).collect();
    }
    cells
}

/// A float alone (in an object column): `_trim_zeros_single_float`.
fn single_float(f: f64) -> String {
    let mut s = fixed(f);
    while s.ends_with('0') && !s.ends_with(".0") {
        s.pop();
    }
    if s.ends_with('.') {
        s.push('0');
    }
    s
}

/// A column's cells, unpadded, each with pandas' leading space.
pub(crate) fn cells(col: &Col) -> Vec<String> {
    match col {
        Col::Float(v) => float_cells(v),
        Col::Int(v) => v
            .iter()
            .map(|x| {
                if *x < 0 {
                    x.to_string()
                } else {
                    format!(" {x}")
                }
            })
            .collect(),
        Col::Bool(v) => v
            .iter()
            .map(|b| if *b { " True".into() } else { " False".into() })
            .collect(),
        Col::Obj(v) => v
            .iter()
            .map(|x| match x {
                Value::Float(f) if !f.is_nan() => single_float(*f),
                other => format!(" {}", cell_text(other)),
            })
            .collect(),
    }
}

/// Strips the leading spaces all cells share.
fn trim_front(mut cells: Vec<String>) -> Vec<String> {
    while !cells.is_empty() && cells.iter().all(|s| s.starts_with(' ')) {
        for s in cells.iter_mut() {
            s.remove(0);
        }
    }
    cells
}

/// An index level's labels as pandas prints them.
fn label_cells(labels: &[Value]) -> Vec<String> {
    let col = Col::from_values(labels.to_vec());
    match col {
        Col::Obj(v) => v.iter().map(cell_text).collect(),
        other => trim_front(cells(&other)),
    }
}

/// An index label inside `Index([...])`.
pub(crate) fn index_item_repr(v: &Value) -> String {
    match v {
        Value::Float(f) if f.is_nan() => "nan".into(),
        other => crate::format::repr(other),
    }
}

/// The index as text columns (one per level), sparsified like pandas,
/// with the names on top when `with_names`.
fn index_columns(index: &Index, rows: &[usize], with_names: bool) -> Vec<Vec<String>> {
    let levels = index.levels();
    let mut out = Vec::new();
    let all_labels: Vec<Vec<Value>> = (0..levels)
        .map(|l| {
            let lv = index.level(l);
            rows.iter().map(|r| lv[*r].clone()).collect()
        })
        .collect();
    for (l, labels) in all_labels.iter().enumerate() {
        let mut col = label_cells(labels);
        if levels > 1 && l + 1 < levels {
            // Sparsify: a label equal to the one above (and all outer
            // levels equal too) is left out.
            for r in (1..rows.len()).rev() {
                let same =
                    (0..=l).all(|k| crate::ops::eq(&all_labels[k][r], &all_labels[k][r - 1]));
                if same {
                    col[r] = String::new();
                }
            }
        }
        if with_names {
            col.insert(0, index.names[l].clone().unwrap_or_default());
        }
        let w = col.iter().map(|s| width(s)).max().unwrap_or(0);
        out.push(col.iter().map(|s| ljust(s, w)).collect());
    }
    out
}

/// pandas' `adjoin`: the columns side by side, each padded to its width
/// plus `space` (the last to its width), shorter ones padded on top.
fn adjoin(space: usize, cols: &[Vec<String>]) -> Vec<String> {
    let n = cols.iter().map(Vec::len).max().unwrap_or(0);
    let mut lines = vec![String::new(); n];
    for (k, col) in cols.iter().enumerate() {
        let w = col.iter().map(|s| width(s)).max().unwrap_or(0)
            + if k + 1 < cols.len() { space } else { 0 };
        let pad = n - col.len();
        for (i, line) in lines.iter_mut().enumerate() {
            let cell = if i < pad { "" } else { &col[i - pad] };
            line.push_str(&ljust(cell, w));
        }
    }
    lines
}

/// The rows shown: all, or the first and last `MIN_ROWS / 2` (and where
/// the `...` row goes).
fn shown_rows(n: usize) -> (Vec<usize>, Option<usize>) {
    if n <= MAX_ROWS {
        return ((0..n).collect(), None);
    }
    let half = MIN_ROWS / 2;
    ((0..half).chain(n - half..n).collect(), Some(half))
}

/// `print(df)`.
pub(crate) fn frame_to_string(
    columns: &[(String, &Col)],
    index: &Index,
    columns_name: Option<&str>,
    truncate: bool,
) -> String {
    let n = index.len();
    if columns.is_empty() || n == 0 {
        let names: Vec<String> = columns.iter().map(|(c, _)| c.clone()).collect();
        let idx: Vec<String> = label_cells(&index.all());
        return format!(
            "Empty DataFrame\nColumns: [{}]\nIndex: [{}]",
            names.join(", "),
            idx.join(", ")
        );
    }
    let (rows, dot_row) = if truncate {
        shown_rows(n)
    } else {
        ((0..n).collect(), None)
    };
    // Columns shown: all, or the first and last 10.
    let ncols = columns.len();
    let (shown_cols, dot_col): (Vec<usize>, Option<usize>) = if truncate && ncols > MAX_COLS {
        let half = MAX_COLS / 2;
        ((0..half).chain(ncols - half..ncols).collect(), Some(half))
    } else {
        ((0..ncols).collect(), None)
    };
    let show_row_names = index.has_names();
    let show_col_name = columns_name.is_some();

    // The index column(s): the header row(s) on top.
    let idx_cols = index_columns(index, &rows, show_row_names);
    let mut idx_lines = adjoin(1, &idx_cols);
    let col_header = if show_col_name {
        columns_name.unwrap_or("").to_string()
    } else {
        String::new()
    };
    idx_lines.insert(0, col_header);
    let idx_w = idx_lines.iter().map(|s| width(s)).max().unwrap_or(0);
    let mut idx_col: Vec<String> = idx_lines.iter().map(|s| ljust(s, idx_w)).collect();

    let mut strcols: Vec<Vec<String>> = Vec::new();
    for &c in &shown_cols {
        let (name, col) = &columns[c];
        let taken = col.take(&rows);
        let values = cells(&taken);
        let header = if col.dtype().numeric() {
            format!(" {name}")
        } else {
            name.clone()
        };
        let w = values
            .iter()
            .map(|s| width(s))
            .max()
            .unwrap_or(0)
            .max(width(&header));
        let mut out = vec![rjust(&header, w)];
        if show_row_names {
            out.push(" ".repeat(w));
        }
        out.extend(values.iter().map(|s| rjust(s, w)));
        strcols.push(out);
    }
    let header_rows = 1 + usize::from(show_row_names);
    // The `...` column.
    if let Some(dc) = dot_col {
        strcols.insert(dc, vec![" ...".to_string(); header_rows + rows.len()]);
    }
    // The `...` row.
    if let Some(dr) = dot_row {
        let at = dr + header_rows;
        let w = width(&idx_col[dr]);
        let dots = if w > 3 { "..." } else { ".." };
        idx_col.insert(at, ljust(dots, w));
        for (k, col) in strcols.iter_mut().enumerate() {
            let is_dot_col = dot_col == Some(k);
            let mut w = width(&col[dr]);
            let dots = if w > 3 || is_dot_col { "..." } else { ".." };
            if is_dot_col {
                w = 4;
            }
            col.insert(at, rjust(dots, w));
        }
    }
    let mut text = join_wrapped(idx_col, strcols);
    if dot_row.is_some() || dot_col.is_some() {
        text.push_str(&format!("\n\n[{n} rows x {ncols} columns]"));
    }
    text
}

/// The columns beside the index, wrapped into blocks when wider than
/// the line (pandas' `_join_multiline`).
fn join_wrapped(idx: Vec<String>, strcols: Vec<Vec<String>>) -> String {
    let all: Vec<Vec<String>> = std::iter::once(idx.clone())
        .chain(strcols.iter().cloned())
        .collect();
    let total = adjoin(1, &all).iter().map(|s| width(s)).max().unwrap_or(0);
    if total <= LINE_WIDTH {
        return adjoin(1, &all).join("\n");
    }
    let lwidth = LINE_WIDTH - idx.iter().map(|s| width(s)).max().unwrap_or(0) - 1;
    let col_widths: Vec<usize> = strcols
        .iter()
        .map(|c| c.iter().map(|s| width(s)).max().unwrap_or(0))
        .collect();
    // _binify
    let mut bins = Vec::new();
    let mut curr = 0;
    let last = col_widths.len().saturating_sub(1);
    for (i, w) in col_widths.iter().enumerate() {
        let wa = w + 1;
        curr += wa;
        let wrap = if i == last {
            curr + 1 > lwidth && i > 0
        } else {
            curr + 2 > lwidth && i > 0
        };
        if wrap {
            bins.push(i);
            curr = wa;
        }
    }
    bins.push(col_widths.len());
    let nbins = bins.len();
    let mut blocks = Vec::new();
    let mut start = 0;
    for (i, &end) in bins.iter().enumerate() {
        let mut row: Vec<Vec<String>> = vec![idx.clone()];
        row.extend(strcols[start..end].iter().cloned());
        if nbins > 1 {
            let nrows = row.last().map_or(0, Vec::len);
            if end <= strcols.len() && i < nbins - 1 {
                let mut c = vec![" \\".to_string()];
                c.extend(std::iter::repeat_n(
                    "  ".to_string(),
                    nrows.saturating_sub(1),
                ));
                row.push(c);
            } else {
                row.push(vec![" ".to_string(); nrows]);
            }
        }
        blocks.push(adjoin(1, &row).join("\n"));
        start = end;
    }
    blocks.join("\n\n")
}

/// `print(series)`.
pub(crate) fn series_to_string(
    col: &Col,
    index: &Index,
    name: Option<&str>,
    truncate: bool,
) -> String {
    let n = col.len();
    let mut footer = String::new();
    if let Some(nm) = name {
        footer.push_str(&format!("Name: {}", nm.replace('\n', "\\n")));
    }
    let (rows, dot_row) = if truncate {
        shown_rows(n)
    } else {
        ((0..n).collect(), None)
    };
    if dot_row.is_some() {
        if !footer.is_empty() {
            footer.push_str(", ");
        }
        footer.push_str(&format!("Length: {n}"));
    }
    if !footer.is_empty() {
        footer.push_str(", ");
    }
    footer.push_str(&format!("dtype: {}", col.dtype().name()));
    if n == 0 {
        return format!("Series([], {footer})");
    }
    let have_header = index.has_names();
    let mut fmt_index = if index.levels() > 1 {
        adjoin(2, &index_columns(index, &rows, true))
    } else {
        // A flat index (`_format_flat`): the name on its own line, the
        // labels only as wide as the widest label.
        let labels: Vec<Value> = rows.iter().map(|r| index.get(*r)).collect();
        let cells = label_cells(&labels);
        let w = cells.iter().map(|s| width(s)).max().unwrap_or(0);
        let mut col = vec![index.names[0].clone().unwrap_or_default()];
        col.extend(cells.iter().map(|s| ljust(s, w)));
        col
    };
    let taken = col.take(&rows);
    let raw = cells(&taken);
    let w = raw.iter().map(|s| width(s)).max().unwrap_or(0);
    let mut values: Vec<String> = raw.iter().map(|s| rjust(s, w)).collect();
    if let Some(dr) = dot_row {
        let vw = width(&values[dr - 1]);
        let dots = if vw > 3 { "..." } else { ".." };
        values.insert(dr, center(dots, vw));
        fmt_index.insert(dr + 1, String::new());
    }
    let body = adjoin(3, &[fmt_index[1..].to_vec(), values]).join("\n");
    let mut out = String::new();
    if have_header {
        out.push_str(&fmt_index[0]);
        out.push('\n');
    }
    out.push_str(&body);
    out.push('\n');
    out.push_str(&footer);
    out
}

/// numpy's `str(array)` / `repr(array)` for what `unique()` and
/// `.values` give.
pub(crate) fn ndarray_text(col: &Col, repr: bool) -> String {
    let (items, sep): (Vec<String>, &str) = match col {
        Col::Int(v) => (
            v.iter().map(i64::to_string).collect(),
            if repr { ", " } else { " " },
        ),
        Col::Bool(v) => (
            v.iter()
                .map(|b| if *b { "True".into() } else { "False".into() })
                .collect(),
            if repr { ", " } else { " " },
        ),
        Col::Float(v) => (numpy_floats(v), if repr { ", " } else { " " }),
        Col::Obj(v) => (
            v.iter()
                .map(|x| match x {
                    Value::Float(f) if f.is_nan() => "nan".into(),
                    other => crate::format::repr(other),
                })
                .collect(),
            if repr { ", " } else { " " },
        ),
    };
    // numpy pads every item to the same width (right-aligned).
    let w = items.iter().map(|s| width(s)).max().unwrap_or(0);
    let padded: Vec<String> = match col {
        Col::Obj(_) => items.clone(),
        Col::Float(_) => items
            .iter()
            .map(|s| ljust(s, w))
            .collect::<Vec<_>>()
            .iter()
            .map(|s| s.to_string())
            .collect(),
        _ => items.iter().map(|s| rjust(s, w)).collect(),
    };
    let body = padded.join(sep);
    if repr {
        let dtype = match col {
            Col::Obj(_) => ", dtype=object",
            _ => "",
        };
        format!("array([{body}]{dtype})")
    } else {
        format!("[{body}]")
    }
}

/// numpy's float items: the shortest text, integral ones as `2.`, all
/// with as many decimals as the longest (padded with spaces).
fn numpy_floats(v: &[f64]) -> Vec<String> {
    let texts: Vec<String> = v
        .iter()
        .map(|f| {
            if f.is_nan() {
                "nan".into()
            } else if f.is_infinite() {
                if *f > 0.0 {
                    "inf".into()
                } else {
                    "-inf".into()
                }
            } else {
                let r = crate::format::float_repr(*f);
                r.strip_suffix(".0").map_or(r.clone(), |s| format!("{s}."))
            }
        })
        .collect();
    let decimals = |s: &str| s.split_once('.').map_or(0, |(_, d)| d.len());
    let maxd = texts.iter().map(|s| decimals(s)).max().unwrap_or(0);
    texts
        .iter()
        .map(|s| {
            if s.contains('.') {
                format!("{s}{}", " ".repeat(maxd - decimals(s)))
            } else {
                s.clone()
            }
        })
        .collect()
}

/// `df.to_csv()`'s text of one value.
pub(crate) fn csv_value(v: &Value, float_format: Option<&str>) -> String {
    match v {
        Value::None => String::new(),
        Value::Float(f) if f.is_nan() => String::new(),
        Value::Float(f) => match float_format {
            Some(spec) => crate::format::percent_format(spec, &Value::Float(*f))
                .unwrap_or_else(|_| crate::format::float_repr(*f)),
            None => {
                if f.is_infinite() {
                    if *f > 0.0 {
                        "inf".into()
                    } else {
                        "-inf".into()
                    }
                } else {
                    crate::format::float_repr(*f)
                }
            }
        },
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => crate::format::to_str(other),
    }
}

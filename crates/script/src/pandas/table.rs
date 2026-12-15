//! # table
//!
//! A table the host hands to a script instead of a CSV file
//! ([`crate::Host::table`]): built row by row, column by column in memory,
//! `pd.read_csv` gives it to the script as if it had read the file - the
//! same names, types, values and missing values
//! ([`TableBuilder::number`] and [`TableBuilder::text`] take what a CSV
//! writer would write). A text repeated in a column is stored once.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::col::{Col, DType, is_missing, nan};
use super::io::{guess, is_na_text, parse_bool, parse_f64, parse_int, unique_names};
use crate::value::Value;
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A finished table ([`TableBuilder`]).
pub struct Table {
    pub(crate) names: Vec<String>,
    pub(crate) cols: Vec<Col>,
}

impl Table {
    /// The columns' names as the script sees them.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn rows(&self) -> usize {
        self.cols.first().map_or(0, Col::len)
    }

    /// About what it takes in memory, in bytes.
    pub fn bytes(&self) -> usize {
        self.cols
            .iter()
            .map(|c| match c {
                Col::Int(_) | Col::Float(_) => c.len() * 8,
                Col::Bool(_) => c.len(),
                Col::Obj(_) => c.len() * size_of::<Value>(),
            })
            .sum()
    }

    /// The first `n` rows as texts, as `print` shows a value; empty: none.
    pub fn first_rows(&self, n: usize) -> Vec<Vec<String>> {
        (0..n.min(self.rows()))
            .map(|row| {
                let cell = |col: &Col| match col.get(row) {
                    v if is_missing(&v) => String::new(),
                    v => crate::format::to_str(&v),
                };
                self.cols.iter().map(cell).collect()
            })
            .collect()
    }

    /// What `nrows=n` reads: the first `n` rows, typed by these alone.
    pub(crate) fn head(&self, n: usize) -> Table {
        let mut b = TableBuilder::new(self.names.clone());
        for row in 0..n.min(self.rows()) {
            for col in &self.cols {
                match col.get(row) {
                    v if is_missing(&v) => b.missing(),
                    Value::Int(i) => b.int(i),
                    Value::Float(f) => b.number(f),
                    Value::Bool(v) => b.text(if v { "True" } else { "False" }),
                    v => b.text(v.as_str().unwrap_or_default()),
                }
            }
        }
        b.finish()
    }
}

/// A [`Table`] being filled: a cell after the other, row by row.
pub struct TableBuilder {
    names: Vec<String>,
    cols: Vec<Building>,
    at: usize,
}

impl TableBuilder {
    /// The columns by their header (a repeated name gets `.1`, as
    /// `read_csv` names it).
    pub fn new(header: Vec<String>) -> Self {
        let names = unique_names(&header);
        TableBuilder {
            cols: names.iter().map(|_| Building::Missing(0)).collect(),
            names,
            at: 0,
        }
    }

    fn next(&mut self) -> Option<&mut Building> {
        let width = self.cols.len();
        let col = self.cols.get_mut(self.at);
        self.at = if self.at + 1 >= width { 0 } else { self.at + 1 };
        col
    }

    /// An empty cell.
    pub fn missing(&mut self) {
        if let Some(col) = self.next() {
            col.missing();
        }
    }

    /// A number written in full: a whole one reads back as an `int64`.
    pub fn number(&mut self, v: f64) {
        // i64::MIN..=i64::MAX; a larger whole number reads as a float.
        const LIMIT: f64 = 9_223_372_036_854_775_808.0;
        let Some(col) = self.next() else { return };
        if v.is_nan() {
            col.missing();
        } else if v.fract() == 0.0 && (-LIMIT..LIMIT).contains(&v) {
            col.int(v as i64);
        } else {
            col.float(v);
        }
    }

    fn int(&mut self, v: i64) {
        if let Some(col) = self.next() {
            col.int(v);
        }
    }

    /// A text; one pandas takes for missing (`NA`, `null`, ...) is.
    pub fn text(&mut self, t: &str) {
        let Some(col) = self.next() else { return };
        if is_na_text(t) {
            col.missing();
        } else {
            col.text(t);
        }
    }

    /// The table; a last row not filled to its end is filled with missing
    /// values.
    pub fn finish(mut self) -> Table {
        while self.at != 0 {
            self.missing();
        }
        Table {
            names: self.names,
            cols: self.cols.into_iter().map(Building::finish).collect(),
        }
    }
}

/// A column so far, in the smallest form that holds it.
pub(super) enum Building {
    /// Nothing but `n` missing values yet.
    Missing(usize),
    Int(Vec<i64>),
    /// Also whole numbers with gaps.
    Float(Vec<f64>),
    Text(Texts),
    /// A file's column with a text after numbers, whose texts are no
    /// longer known (`007`): to be read again.
    Again,
    /// A file's column that isn't asked for.
    Left,
}

pub(super) struct Texts {
    rows: Vec<Value>,
    /// The different texts; given up (`None`) where hardly any repeats.
    seen: Option<FxHashMap<Rc<str>, ()>>,
}

impl Default for Texts {
    fn default() -> Self {
        Texts {
            rows: Vec::new(),
            seen: Some(FxHashMap::default()),
        }
    }
}

impl Texts {
    fn push(&mut self, t: &str) {
        // Mostly the text of the row before.
        if let Some(last @ Value::Str(s)) = self.rows.last()
            && &**s == t
        {
            let last = last.clone();
            self.rows.push(last);
            return;
        }
        let text = match &mut self.seen {
            Some(seen) => match seen.get_key_value(t) {
                Some((s, ())) => s.clone(),
                None => {
                    crate::memory::text(t.len());
                    let s: Rc<str> = Rc::from(t);
                    seen.insert(s.clone(), ());
                    if seen.len() > 10_000 && seen.len() > self.rows.len() / 2 {
                        self.seen = None;
                    }
                    s
                }
            },
            None => {
                crate::memory::text(t.len());
                Rc::from(t)
            }
        };
        self.rows.push(Value::Str(text));
    }

    /// Every different text (with repeats where `seen` was given up).
    fn all(&self, test: impl Fn(&str) -> bool) -> bool {
        match &self.seen {
            Some(seen) => seen.keys().all(|t| test(t)),
            None => self.rows.iter().filter_map(Value::as_str).all(test),
        }
    }
}

impl Building {
    /// The rows so far; `None` where none are kept.
    pub(super) fn len(&self) -> Option<usize> {
        match self {
            Building::Missing(n) => Some(*n),
            Building::Int(v) => Some(v.len()),
            Building::Float(v) => Some(v.len()),
            Building::Text(t) => Some(t.rows.len()),
            Building::Again | Building::Left => None,
        }
    }

    /// A cell of a file, as it is written there.
    pub(super) fn read(&mut self, t: &str) {
        if is_na_text(t) {
            return self.missing();
        }
        match self {
            Building::Text(texts) => texts.push(t),
            Building::Again | Building::Left => {}
            _ => {
                if let Some(i) = parse_int(t) {
                    self.int(i);
                } else if let Some(f) = parse_f64(t) {
                    self.float(f);
                } else if matches!(self, Building::Missing(_)) {
                    self.text(t);
                } else {
                    *self = Building::Again;
                }
            }
        }
    }

    pub(super) fn missing(&mut self) {
        match self {
            Building::Again | Building::Left => {}
            Building::Missing(n) => *n += 1,
            Building::Int(v) => {
                let mut v: Vec<f64> = std::mem::take(v).into_iter().map(|i| i as f64).collect();
                v.push(f64::NAN);
                *self = Building::Float(v);
            }
            Building::Float(v) => v.push(f64::NAN),
            Building::Text(t) => t.rows.push(nan()),
        }
    }

    fn int(&mut self, i: i64) {
        match self {
            Building::Again | Building::Left => {}
            Building::Missing(0) => *self = Building::Int(vec![i]),
            Building::Missing(_) => self.float(i as f64),
            Building::Int(v) => v.push(i),
            Building::Float(v) => v.push(i as f64),
            Building::Text(t) => t.push(&i.to_string()),
        }
    }

    fn float(&mut self, f: f64) {
        match self {
            Building::Again | Building::Left => {}
            Building::Missing(n) => {
                let mut v = vec![f64::NAN; *n];
                v.push(f);
                *self = Building::Float(v);
            }
            Building::Int(v) => {
                let mut v: Vec<f64> = std::mem::take(v).into_iter().map(|i| i as f64).collect();
                v.push(f);
                *self = Building::Float(v);
            }
            Building::Float(v) => v.push(f),
            Building::Text(t) => t.push(&f.to_string()),
        }
    }

    fn text(&mut self, text: &str) {
        if let Building::Text(t) = self {
            return t.push(text);
        }
        // Numbers before a text: what they were written as.
        let mut t = Texts::default();
        match self {
            Building::Missing(n) => t.rows.resize(*n, nan()),
            Building::Int(v) => v.iter().for_each(|i| t.push(&i.to_string())),
            Building::Float(v) => v.iter().for_each(|f| match f.is_nan() {
                true => t.rows.push(nan()),
                false => t.push(&f.to_string()),
            }),
            Building::Text(_) | Building::Again | Building::Left => return,
        }
        t.push(text);
        *self = Building::Text(t);
    }

    pub(super) fn finish(self) -> Col {
        let t = match self {
            Building::Again | Building::Left => return Col::Float(Vec::new()),
            Building::Missing(n) => return Col::Float(vec![f64::NAN; n]),
            Building::Int(v) => return Col::Int(v),
            Building::Float(v) => return Col::Float(v),
            Building::Text(t) => t,
        };
        // Texts that all are numbers read back as numbers.
        let missing = t.rows.iter().any(is_missing);
        match guess(|test| t.all(test), missing) {
            DType::Int => Col::Int(
                t.rows
                    .iter()
                    .filter_map(|v| v.as_str().and_then(parse_int))
                    .collect(),
            ),
            DType::Float => Col::Float(
                t.rows
                    .iter()
                    .map(|v| v.as_str().and_then(parse_f64).unwrap_or(f64::NAN))
                    .collect(),
            ),
            DType::Bool => Col::Bool(
                t.rows
                    .iter()
                    .filter_map(|v| v.as_str().and_then(parse_bool))
                    .collect(),
            ),
            DType::Obj if missing && t.all(|t| parse_bool(t).is_some()) => Col::Obj(
                t.rows
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .and_then(parse_bool)
                            .map_or_else(nan, Value::Bool)
                    })
                    .collect(),
            ),
            DType::Obj => Col::Obj(t.rows),
        }
    }
}

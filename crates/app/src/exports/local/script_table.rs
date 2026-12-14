//! # script_table
//!
//! A `TABLE` for a script of the app, without a file: the rows the CSV
//! export writes, kept as columns. `pd.read_csv` gives them to the script
//! as if it had read that CSV (`evanalyzer_script::Table`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::table::{Out, Part, Sink, as_printed, push_csv_line, rows_of};
use crate::exports::jobs::TableExport;
use crate::results::{Grouping, ResultsSource};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::export_settings::ExportSettings;
use evanalyzer_script::{Table, TableBuilder};
use std::sync::atomic::AtomicBool;

/// The table `table` of `export` as a script reads it from the CSV file of
/// the same export (one file: `table.split` is ignored). Without
/// `object_id` that column is left out: different in every row, it takes
/// the most memory.
pub fn script_table(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    object_id: bool,
    cancel: &AtomicBool,
) -> Result<Table, InternalErrors> {
    let mut sink = ColumnSink {
        object_id,
        left_out: None,
        table: None,
    };
    write_rows(results, export, table, grouping, &mut sink, cancel)?;
    Ok(sink
        .table
        .unwrap_or_else(|| TableBuilder::new(Vec::new()))
        .finish())
}

/// [`script_table`] as the bytes of a CSV file: read by an installed
/// Python, it gives the same table.
pub fn script_table_csv(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    object_id: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, InternalErrors> {
    let mut sink = TextSink {
        object_id,
        left_out: None,
        text: Vec::new(),
    };
    write_rows(results, export, table, grouping, &mut sink, cancel)?;
    Ok(sink.text)
}

/// Every row of `table` into one `sink`.
fn write_rows(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    sink: &mut dyn Sink,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let rows = rows_of(results, export, table, grouping, &mut Vec::new())?;
    let part = Part {
        suffix: None,
        images: rows.images().to_vec(),
        classes: rows.classes(),
    };
    rows.write_part(results, &part, sink, cancel)
}

/// Where a table's `header` has the objects' ids.
fn place_of_ids(header: &[Out]) -> Option<usize> {
    header
        .iter()
        .position(|cell| matches!(cell, Out::Text(name) if name == "object_id"))
}

struct TextSink {
    object_id: bool,
    /// Where `object_id` is, if it is left out.
    left_out: Option<usize>,
    /// Empty before the header.
    text: Vec<u8>,
}

impl Sink for TextSink {
    fn object_ids(&self) -> bool {
        self.object_id
    }

    fn row(&mut self, cells: &[Out]) -> Result<(), InternalErrors> {
        if self.text.is_empty() && !self.object_id {
            self.left_out = place_of_ids(cells);
        }
        match self.left_out {
            Some(at) => push_csv_line(&mut self.text, cells[..at].iter().chain(&cells[at + 1..])),
            None => push_csv_line(&mut self.text, cells),
        }
        Ok(())
    }
}

struct ColumnSink {
    object_id: bool,
    /// Where `object_id` is, if it is left out.
    left_out: Option<usize>,
    /// From the header on.
    table: Option<TableBuilder>,
}

impl Sink for ColumnSink {
    fn object_ids(&self) -> bool {
        self.object_id
    }

    fn row(&mut self, cells: &[Out]) -> Result<(), InternalErrors> {
        let Some(table) = &mut self.table else {
            let mut header: Vec<String> = cells
                .iter()
                .map(|cell| match cell {
                    Out::Text(name) => name.clone(),
                    _ => String::new(),
                })
                .collect();
            if !self.object_id {
                self.left_out = place_of_ids(cells);
                if let Some(at) = self.left_out {
                    header.remove(at);
                }
            }
            self.table = Some(TableBuilder::new(header));
            return Ok(());
        };
        for (i, cell) in cells.iter().enumerate() {
            if self.left_out == Some(i) {
                continue;
            }
            match cell {
                Out::Empty => table.missing(),
                Out::Text(text) => table.text(text),
                Out::Number(v) => table.number(*v),
                Out::Single(v) => table.number(as_printed(*v)),
            }
        }
        Ok(())
    }
}

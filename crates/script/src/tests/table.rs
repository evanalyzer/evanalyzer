//! # table tests
//!
//! A table the host hands over reads as the CSV file it stands for, and a
//! CSV file reads the same however it is cut into pieces.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    Host, Modules, NativeError, RunOptions, StdlibOptions, Table, TableBuilder, compile, no_files,
    register_pandas, register_stdlib,
};
use std::any::Any;

/// A cell as a CSV writer gets it.
#[derive(Clone, Copy)]
enum C {
    No,
    T(&'static str),
    N(f64),
}
use C::{N, No, T};

struct TableHost {
    out: String,
    header: Vec<String>,
    rows: Vec<Vec<C>>,
    /// Hand the table over; else its CSV text, in pieces of this size.
    piece: Option<usize>,
}

/// Reads at most `.1` bytes at once.
struct Pieces(std::io::Cursor<Vec<u8>>, usize);

impl std::io::Read for Pieces {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(self.1);
        self.0.read(&mut buf[..n])
    }
}

impl Host for TableHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn open_file<'a>(&'a mut self, path: &str) -> Result<Box<dyn std::io::Read + 'a>, NativeError> {
        let Some(piece) = self.piece else {
            return Err(no_files(path));
        };
        let field = |t: &str| match t.contains([',', '"', '\n', '\r']) {
            true => format!("\"{}\"", t.replace('"', "\"\"")),
            false => t.to_string(),
        };
        let mut text: Vec<String> = vec![
            self.header
                .iter()
                .map(|h| field(h))
                .collect::<Vec<_>>()
                .join(","),
        ];
        for row in &self.rows {
            let cells: Vec<String> = row
                .iter()
                .map(|c| match c {
                    No => String::new(),
                    T(t) => field(t),
                    N(v) => v.to_string(),
                })
                .collect();
            text.push(cells.join(","));
        }
        let text = std::io::Cursor::new(text.join("\n").into_bytes());
        Ok(Box::new(Pieces(text, piece)))
    }

    fn table(&mut self, path: &str) -> Option<Result<Table, NativeError>> {
        if self.piece.is_some() || path != "chart.csv" {
            return None;
        }
        let mut b = TableBuilder::new(self.header.clone());
        for cell in self.rows.iter().flatten() {
            match cell {
                No => b.missing(),
                T(t) => b.text(t),
                N(v) => b.number(*v),
            }
        }
        Some(Ok(b.finish()))
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn run(
    header: &[&str],
    rows: &[Vec<C>],
    options: &str,
    piece: Option<usize>,
) -> Result<String, String> {
    let mut m = Modules::new();
    register_stdlib(&mut m, &StdlibOptions { argv: Vec::new() });
    register_pandas(&mut m);
    let src = format!(
        "import pandas as pd\nt = pd.read_csv(\"chart.csv\"{options})\nprint(t.dtypes)\nprint(t.to_csv())\n"
    );
    let program = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut host = TableHost {
        out: String::new(),
        header: header.iter().map(|h| h.to_string()).collect(),
        rows: rows.to_vec(),
        piece,
    };
    program
        .run(&mut host, &m, &RunOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(host.out)
}

#[test]
fn a_table_of_the_host_reads_as_its_csv_file() {
    let header = [
        "text",
        "na",
        "digits",
        "gap",
        "whole",
        "float",
        "none",
        "mixed",
        "large",
        "bool",
        "late",
        "late",
        "é, \"q\"",
    ];
    let rows = vec![
        vec![
            T("a,\"b\"\nc"),
            T("NA"),
            T("1"),
            N(1.0),
            N(-3.0),
            N(0.1),
            No,
            N(1.0),
            N(1e18),
            T("True"),
            No,
            No,
            T("ü"),
        ],
        vec![
            T("a"),
            T("Spot"),
            T("2"),
            No,
            N(4.0),
            N(2.0),
            No,
            N(2.5),
            N(1e19),
            T("false"),
            No,
            No,
            T("007"),
        ],
        vec![
            T("a"),
            T("null"),
            T("2"),
            N(3.0),
            N(-0.0),
            N(f64::INFINITY),
            No,
            T("x"),
            N(3.0),
            T("TRUE"),
            N(5.0),
            T("z"),
            T("1.50"),
        ],
        vec![
            T(" b"),
            T("n/a"),
            T("3"),
            N(4.0),
            N(0.0),
            N(1e-7),
            No,
            No,
            N(f64::NAN),
            T("False"),
            N(6.5),
            N(1.0),
            No,
        ],
    ];
    for options in [
        "",
        ", nrows=0",
        ", nrows=1",
        ", nrows=2",
        ", usecols=[\"gap\", \"mixed\"]",
        ", index_col=\"text\"",
    ] {
        let table = run(&header, &rows, options, None).unwrap();
        for piece in [1, 2, 7, 100_000] {
            let file = run(&header, &rows, options, Some(piece)).unwrap();
            assert_eq!(table, file, "{options}, pieces of {piece}");
        }
    }
    // Both refuse a column that isn't there; a separator the table doesn't
    // have is an error, not one wide column.
    for piece in [None, Some(5)] {
        let e = run(&header, &rows, ", usecols=[\"area\"]", piece).unwrap_err();
        assert!(e.contains("not found: ['area']"), "{e}");
    }
    let e = run(&header, &rows, ", sep=\";\"", None).unwrap_err();
    assert!(e.contains("has ',' between"), "{e}");
}

/// Many different texts: they are no longer looked up, the values stay.
#[test]
fn texts_different_in_every_row_stay_as_they_are() {
    let mut b = TableBuilder::new(vec!["id".into()]);
    for i in 0..30_000 {
        b.text(&format!("id{i}"));
    }
    let table = b.finish();
    assert_eq!(table.rows(), 30_000);
    for i in [0, 9_999, 10_001, 29_999] {
        assert_eq!(
            table.cols[0].get(i).as_str(),
            Some(format!("id{i}").as_str())
        );
    }
}

/// Numbers before a text become the texts they were written as; a column
/// of `True`/`False` is one byte a row.
#[test]
fn a_column_turns_to_texts_at_its_first_text() {
    let mut b = TableBuilder::new(["f", "i", "b", "m", "f"].map(String::from).to_vec());
    for row in [
        [N(1.5), N(1.0), T("True"), No, No],
        [No, N(2.0), T("False"), N(3.0), No],
        [T("x"), T("a"), T("True"), N(4.5), No],
        [N(2.5), N(7.0), T("False"), T("y"), No],
    ] {
        for c in row {
            match c {
                No => b.missing(),
                T(t) => b.text(t),
                N(v) => b.number(v),
            }
        }
    }
    let t = b.finish();
    assert_eq!(t.names(), ["f", "i", "b", "m", "f.1"]);
    assert_eq!(t.rows(), 4);
    assert_eq!(t.bytes(), 3 * 4 * size_of::<crate::Value>() + 4 + 4 * 8);
    let s = |r: &[&str]| r.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        t.first_rows(9),
        [
            s(&["1.5", "1", "True", "", ""]),
            s(&["", "2", "False", "3", ""]),
            s(&["x", "a", "True", "4.5", ""]),
            s(&["2.5", "7", "False", "y", ""]),
        ]
    );
    assert!(t.first_rows(0).is_empty());
}

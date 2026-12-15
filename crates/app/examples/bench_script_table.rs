//! # bench_script_table
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// Benchmark: a script reading the objects table of an existing `.evadb` -
// handed over directly (`exports::script_table`), or through a CSV file:
// the export writes it, or the script reads the one written before. Time
// and peak RSS; one mode per process, so the peak is its own.
//
// Usage: cargo build-linux -p evanalyzer_app -p evanalyzer_bin --example bench_script_table
//   bench_script_table <path.evadb> <dir> --mode direct|export|read
//       [--columns area_px,circularity] [--object-id] [--rows OBJECTS|IMAGES]
//       [--images <n>] (only the first n) [--code <script.py>]
//       [--link <parent class>:<child class>] (the children's count and
//       averages, the parent's id and values)

use evanalyzer_app::backend::Backend;
use evanalyzer_app::backend::local::LocalBackend;
use evanalyzer_app::exports::internal_script::{modules, options};
use evanalyzer_app::exports::jobs::{Job, jobs_of};
use evanalyzer_app::exports::{ExportRun, ScriptPermission, script_table};
use evanalyzer_app::results::ResultsSource;
use evanalyzer_cfg::settings::export_settings::{ExportEntry, ExportSettings};
use evanalyzer_script::{Host, NativeError, Table, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).cloned()
}

fn rss_mb(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .unwrap_or(0)
        / 1024
}

struct BenchHost<'a> {
    results: &'a dyn ResultsSource,
    export: &'a ExportSettings,
    object_id: bool,
    csv: Option<PathBuf>,
}

impl Host for BenchHost<'_> {
    fn print(&mut self, text: &str, _line: u32) {
        print!("{text}");
    }

    fn more_memory(&mut self, created: usize) -> Option<usize> {
        Some(created * 2)
    }

    fn open_file<'a>(
        &'a mut self,
        _path: &str,
    ) -> Result<Box<dyn std::io::Read + 'a>, NativeError> {
        let path = self.csv.as_ref().expect("a file");
        Ok(Box::new(std::fs::File::open(path).expect("the CSV file")))
    }

    fn table(&mut self, _path: &str) -> Option<Result<Table, NativeError>> {
        if self.csv.is_some() {
            return None;
        }
        let ExportEntry::Data(data) = &self.export.entries[0] else {
            unreachable!()
        };
        let Some((_, Job::Table(table))) = jobs_of(data).into_iter().next() else {
            unreachable!()
        };
        let start = Instant::now();
        let made = script_table(
            self.results,
            self.export,
            &table,
            &Default::default(),
            self.object_id,
            &AtomicBool::new(false),
        )
        .expect("the table");
        println!(
            "table: {} rows, {} MB, {:.2} s",
            made.rows(),
            made.bytes() >> 20,
            start.elapsed().as_secs_f64()
        );
        Some(Ok(made))
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        unreachable!()
    }
}

fn main() {
    let db = PathBuf::from(std::env::args().nth(1).expect("path.evadb"));
    let dir = PathBuf::from(std::env::args().nth(2).expect("dir"));
    let mode = arg("--mode").expect("--mode");
    let columns = arg("--columns").unwrap_or_else(|| "area_px".into());
    let rows = arg("--rows").unwrap_or_else(|| "OBJECTS".into());
    let object_id = std::env::args().any(|a| a == "--object-id");
    let code = arg("--code").map_or_else(
        || "import pandas as pd\ndf = pd.read_csv('chart.csv')\nprint(len(df))\n".to_string(),
        |path| std::fs::read_to_string(path).expect("the script"),
    );

    let results = LocalBackend::default()
        .open_results(&db)
        .expect("open results");
    let only: Option<Vec<String>> = arg("--images").map(|n| {
        let images = results.get_images().expect("images");
        let n = n.parse().expect("a number");
        images
            .iter()
            .take(n)
            .map(|i| i.rel_path.to_string_lossy().into_owned())
            .collect()
    });
    let link: Option<(u32, u32)> = arg("--link").map(|link| {
        let (parent, child) = link.split_once(':').expect("parent:child");
        (parent.parse().unwrap(), child.parse().unwrap())
    });
    let export: ExportSettings = serde_json::from_value(serde_json::json!({
        "id": 1, "name": "bench", "entries": [{ "kind": "DATA", "outputs": [rows],
            "columns": columns.split(',').collect::<Vec<_>>(), "onlyImages": only,
            "children": link.iter().map(|(parent, child)| serde_json::json!({
                "parent": parent, "child": child })).collect::<Vec<_>>(),
            "parents": link.iter().map(|(parent, _)| *parent).collect::<Vec<_>>() }]
    }))
    .expect("an export");
    let opened = rss_mb("VmRSS:");
    let start = Instant::now();
    if mode == "export" {
        std::fs::create_dir_all(&dir).unwrap();
        let report = results
            .run_export(
                &ExportRun {
                    export,
                    project_dir: dir.clone(),
                    results_dir: dir.clone(),
                    output: Some(dir),
                    scripts: ScriptPermission::Skip,
                    interpreters: Default::default(),
                    drawing: None,
                    grouping: Default::default(),
                },
                &AtomicBool::new(false),
                &mut |_, _, _| {},
            )
            .expect("the export");
        assert!(report.all_written(), "{report:?}");
    } else {
        let mut host = BenchHost {
            results: results.as_ref(),
            export: &export,
            object_id,
            csv: (mode == "read").then(|| dir.join(format!("{}.csv", rows.to_lowercase()))),
        };
        let modules = modules(Vec::new());
        let program = compile(&code, &modules).expect("a script");
        program
            .run(&mut host, &modules, &options())
            .unwrap_or_else(|e| panic!("{e}"));
    }
    println!(
        "{mode}: {:.2} s, opened {opened} MB, now {} MB, peak {} MB",
        start.elapsed().as_secs_f64(),
        rss_mb("VmRSS:"),
        rss_mb("VmHWM:")
    );
}

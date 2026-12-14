//! # bench_chart_script
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// Benchmark: a Script chart on the objects of an existing `.evadb` - an
// example script or a file -, its figures drawn as pixels too. Time and
// peak RSS; one script per process, so the peak is its own.
//
// Usage: cargo build-linux -p evanalyzer_app -p evanalyzer_bin --example bench_chart_script
//   bench_chart_script <path.evadb> <histogram|scatter|boxplot|script.py>
//       [--images <n>] (only the first n) [--save <figure.png>]

use evanalyzer_app::backend::Backend;
use evanalyzer_app::backend::local::LocalBackend;
use evanalyzer_app::charts::export::plot_png;
use evanalyzer_app::charts::script::{ChartData, Example, run};
use evanalyzer_app::exports::jobs::{Job, jobs_of};
use evanalyzer_cfg::settings::export_settings::{ExportEntry, ExportSettings};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn peak_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .unwrap_or(0)
        / 1024
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let values = ["area_px", "circularity"];
    let code = match args[2].as_str() {
        "histogram" => Example::Histogram.code(&values).unwrap(),
        "scatter" => Example::Scatter.code(&values).unwrap(),
        "boxplot" => Example::BoxPlot.code(&values).unwrap(),
        file => std::fs::read_to_string(file).expect("the script"),
    };
    let results = LocalBackend::default()
        .open_results(&PathBuf::from(&args[1]))
        .expect("open results");
    let only: Option<Vec<String>> = args.iter().position(|a| a == "--images").map(|at| {
        let n = args[at + 1].parse().expect("a number");
        let images = results.get_images().expect("images");
        let path = |i: &evanalyzer_app::results::ImageEntry| i.rel_path.to_string_lossy().into();
        images.iter().take(n).map(path).collect()
    });
    let export: ExportSettings = serde_json::from_value(serde_json::json!({
        "id": 1, "name": "bench", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"],
            "columns": values, "onlyImages": only }]
    }))
    .expect("an export");
    let ExportEntry::Data(data) = &export.entries[0] else {
        unreachable!()
    };
    let Some((_, Job::Table(table))) = jobs_of(data).into_iter().next() else {
        unreachable!()
    };
    let data = ChartData {
        export: &export,
        table: &table,
        grouping: &Default::default(),
        object_id: false,
    };
    let opened = peak_mb();
    let start = Instant::now();
    let done = run(results.as_ref(), &code, &data, &AtomicBool::new(false));
    let ran = start.elapsed().as_secs_f64();
    let peak = peak_mb();
    let start = Instant::now();
    let svg: usize = done.figures.iter().map(|f| f.svg.len()).sum();
    for f in &done.figures {
        let pixels = |points: f64| (points / 72.0 * f.dpi) as u32;
        let picture = plot_png(&f.svg, pixels(f.width), pixels(f.height), f.dpi);
        let picture = picture.expect("a picture");
        if let Some(at) = args.iter().position(|a| a == "--save") {
            std::fs::write(&args[at + 1], picture).expect("save the picture");
        }
    }
    println!(
        "{:?} {} rows: run {ran:.3} s, peak {peak} MB (opened {opened}); {} figures, \
         {} KB SVG, drawn in {:.3} s, peak {} MB {}",
        done.outcome,
        done.table.map_or(0, |t| t.rows),
        done.figures.len(),
        svg / 1024,
        start.elapsed().as_secs_f64(),
        peak_mb(),
        done.hint.unwrap_or_default(),
    );
}

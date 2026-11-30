//! # bench_scan
//!
//! Times the image folder scan: `bench_scan <folder> [--iters N]` runs
//! `collect_images_at_root` N times and prints each run's wall and CPU time,
//! the images found and the peak RSS.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_app::backend::LocalBackend;
use evanalyzer_app::project::collect_images_at_root;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("bench_scan <folder> [--iters N]"));
    let mut iters = 5;
    while let Some(arg) = args.next() {
        if arg == "--iters" {
            iters = args.next().and_then(|n| n.parse().ok()).expect("--iters N");
        }
    }
    let backend = LocalBackend::default();
    for i in 0..iters {
        let cpu = cpu_seconds();
        let start = Instant::now();
        let found = collect_images_at_root(&backend, &folder);
        println!(
            "run {i}: {:.1} ms wall, {:.1} ms cpu, {} images",
            start.elapsed().as_secs_f64() * 1000.0,
            (cpu_seconds() - cpu) * 1000.0,
            found.len()
        );
    }
    println!("peak RSS {} MB", peak_rss_kb() / 1024);
}

/// User + system CPU time of this process.
fn cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map(|(_, rest)| rest.split_whitespace().collect())
        .unwrap_or_default();
    let ticks: f64 = fields
        .get(11..13)
        .map(|f| f.iter().filter_map(|v| v.parse::<f64>().ok()).sum())
        .unwrap_or(0.0);
    ticks / 100.0
}

fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

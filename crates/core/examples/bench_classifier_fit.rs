//! # bench_classifier_fit
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Times a classifier's fit as the training jobs run it, on made-up
//! samples: wall time, CPU time and the process' peak RAM. `--held-back 0`
//! without `--groups` is the fit as it was before held back existed (every
//! row trained, no group per row); `--held-back 0.2` the fit with its check.
//! One case per process, so the peak RAM is the case's own.
//!
//! ```text
//! cargo build-linux -p evanalyzer_core --example bench_classifier_fit
//! RAYON_NUM_THREADS=1 target/x86_64-unknown-linux-gnu/release/examples/bench_classifier_fit \
//!     --rows 50000 --features 10 --classes 3 --object-px 500 --held-back 0.2
//! ```

use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningBackendSettings, KNNAlgorithmName, KNNDistanceMetric, KNNWeightFunction, KnnSettings,
    MlpSettings, RandomForestSettings,
};
use evanalyzer_core::ai_learning::training_job::{HeldBack, fit_and_check, fit_classifier};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Args {
    rows: usize,
    features: usize,
    classes: usize,
    object_px: usize,
    held_back: f32,
    groups: bool,
    model: String,
}

fn parse() -> Args {
    let mut args = Args {
        rows: 50_000,
        features: 10,
        classes: 3,
        object_px: 500,
        held_back: 0.0,
        groups: false,
        model: "rf".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().expect("a value after the flag");
        match flag.as_str() {
            "--rows" => args.rows = value().parse().unwrap(),
            "--features" => args.features = value().parse().unwrap(),
            "--classes" => args.classes = value().parse().unwrap(),
            "--object-px" => args.object_px = value().parse().unwrap(),
            "--held-back" => args.held_back = value().parse().unwrap(),
            "--groups" => args.groups = true,
            "--model" => args.model = value(),
            other => panic!("unknown flag {other}"),
        }
    }
    // A check needs the groups (as the jobs keep them).
    args.groups |= args.held_back > 0.0;
    args
}

/// Samples like a pixel classifier's: drawn objects of `object_px` rows,
/// one class each, its features a noisy cluster per class.
fn samples(args: &Args) -> (Vec<f32>, Vec<u32>, Vec<u32>) {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut noise = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    let mut rows = Vec::with_capacity(args.rows * args.features);
    let mut labels = Vec::with_capacity(args.rows);
    let mut groups = if args.groups {
        Vec::with_capacity(args.rows)
    } else {
        Vec::new()
    };
    for r in 0..args.rows {
        let group = r / args.object_px.max(1);
        let class = (group % args.classes) as u32;
        for f in 0..args.features {
            rows.push(class as f32 * 0.6 + (f as f32 * 0.1) + noise() * 1.5);
        }
        labels.push(class);
        if args.groups {
            groups.push(group as u32);
        }
    }
    (rows, labels, groups)
}

/// The process' peak RAM (VmHWM) in MB and its CPU time (user + system)
/// in seconds, from /proc.
fn peak_mb_and_cpu_s() -> (f64, f64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak_kb: f64 = status
        .lines()
        .find(|l| l.starts_with("VmHWM:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // Fields after the command name (which is in parentheses).
    let after = stat.rsplit(')').next().unwrap_or("");
    let fields: Vec<&str> = after.split_whitespace().collect();
    let ticks = |i: usize| {
        fields
            .get(i)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    // utime and stime are fields 14 and 15 of the whole line: 11 and 12 here.
    let cpu = (ticks(11) + ticks(12)) / 100.0;
    (peak_kb / 1024.0, cpu)
}

fn main() {
    let args = parse();
    let backend = match args.model.as_str() {
        "rf" => AiLearningBackendSettings::RandomForest(RandomForestSettings {
            n_trees: 50,
            max_depth: Some(20),
            min_samples_leaf: 1,
            min_samples_split: 2,
            seed: 1,
            ..Default::default()
        }),
        "knn" => AiLearningBackendSettings::Knn(KnnSettings {
            k: 5,
            algorithm: KNNAlgorithmName::CoverTree,
            weight: KNNWeightFunction::Distance,
            distance: KNNDistanceMetric::Euclidean,
        }),
        "mlp" => AiLearningBackendSettings::Mlp(MlpSettings {
            hidden_layers: vec![64, 32],
            epochs: 50,
            learning_rate: 0.001,
            batch_size: 32,
            epsilon: 0.001,
            seed: 1,
            ..Default::default()
        }),
        other => panic!("unknown model {other}"),
    };
    let (mut rows, mut labels, mut groups) = samples(&args);
    let (progress, _events) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (_, cpu_before) = peak_mb_and_cpu_s();
    let start = Instant::now();
    let checked = if args.groups {
        let (_, _, check) = fit_and_check(
            &backend,
            &mut rows,
            args.features,
            &mut labels,
            &mut groups,
            args.classes,
            HeldBack {
                fraction: args.held_back,
                seed: 1,
            },
            &progress,
            &cancel,
        )
        .expect("fit");
        // The share right over every class (as the training panel shows it).
        check.and_then(|c| {
            let (right, held) = c
                .classes
                .iter()
                .fold((0, 0), |(r, h), k| (r + k.right, h + k.held_back));
            (held > 0).then(|| right as f32 / held as f32)
        })
    } else {
        fit_classifier(
            &backend,
            &rows,
            args.features,
            &labels,
            args.classes,
            &progress,
            &cancel,
        )
        .expect("fit");
        None
    };
    let wall = start.elapsed().as_secs_f64();
    let (peak, cpu_after) = peak_mb_and_cpu_s();
    println!(
        "model={} rows={} features={} held_back={} groups={} wall_s={wall:.3} cpu_s={:.2} peak_mb={peak:.1} accuracy={}",
        args.model,
        args.rows,
        args.features,
        args.held_back,
        args.groups,
        cpu_after - cpu_before,
        checked.map_or("-".into(), |a| format!("{a:.3}")),
    );
}

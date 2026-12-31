//! # bench_whole_slide
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// Benchmark for the whole-slide merge: one tiled slide through the same path
// as `evanalyzer cli analyze` (folder scan, then `start_analysis`), pipeline
// max projection -> Gaussian blur -> Otsu -> objects -> Voronoi cells (a
// whole-image step after the tile merge). Reports wall time, peak RSS and the
// peak size of the image cache's spill files (named ones in the temp folder
// and unnamed ones the process holds open).
//
// The spill files go to the system temp folder - set TMPDIR to an empty
// folder so its size is the image cache's alone.
//
// Usage: TMPDIR=<empty dir> cargo run --release -p evanalyzer_app --example bench_whole_slide -- \
//     <images dir> <work dir> [--threads N] [--channel C] [--coloc 1] [--trace 1] \
//     [--max-threads N] [--max-ram MB]
//
// `--max-threads` / `--max-ram`: the app's resource limits (as its options).
//
// `--cells propagation` grows the cells with Propagation (growth channel
// `--channel`, regularization 0.05, no mask) instead of Voronoi.
// `--cells grow` with Grow Regions (growth channel `--channel`, Intensity,
// half maximum, separate, reach `--voronoi-radius`; `--grow-sigma N`
// smooths the channel with a Gaussian of N px first; `--grow-source
// channel|step|memory`: channel `--channel` (the default, as before), the
// pipeline's image at its step, or memory slot 1 an Image Cache step stores
// right before it).
// `--image-coloc 1` / `--image-texture 1` add Measure Image Colocalization
// (channels 0 and 1) / Measure Image Texture (channel `--channel`).
//
// `--coloc 1` adds Measure Object Colocalization of the Voronoi cells
// (channels 0 and 1, threshold 15 %, Costes "Faster"). `--voronoi-radius R`
// (default 50 px; 0: no limit - the cells cover the whole slide).

use evanalyzer_app::backend::Backend;
use evanalyzer_app::backend::local::LocalBackend;
use evanalyzer_app::jobs::AnalysisRequest;
use evanalyzer_app::project::{ImageListExt, ProjectWithRuntime};
use evanalyzer_cfg::core_types::{
    ImageAddress, ImageChannelIdx, MemoryId, ObjectClass, PipelineId, SegmentationClass, SizeUnits,
    StepId,
};
use evanalyzer_cfg::settings::classification_settings::Class;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::{
    ExtractObjectsSettings, GaussianBlurSettings, GrowRegionsSettings, ImageCacheSettings,
    LoadChannelSettings, MathImageCacheImageCacheModeSettings,
    MathLoadChannelChannelZProjectionSettings, MeasureColocalizationCostesMethodSettings,
    MeasureImageColocalizationSettings, MeasureImageTextureSettings,
    MeasureObjectColocalizationSettings, ObjectGrowRegionsGrowChannelSettings,
    ObjectGrowRegionsSmoothingSettings, PropagationSettings,
    SegmentationThresholdThresholdMethodSettings, ThresholdEntrySettings, ThresholdSettings,
    VoronoiSettings,
};
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSettings, PipelineStepSettings, StepContent,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn arg(name: &str, default: usize) -> usize {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn proc_status_mb(key: &str) -> u64 {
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

fn arg_str(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// User + system CPU seconds of this process so far (Linux, 100 ticks/s).
fn cpu_seconds() -> f64 {
    std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| {
            // The fields after the command name (which may hold spaces).
            let rest = s.rsplit_once(')')?.1;
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let ticks =
                fields.get(11)?.parse::<f64>().ok()? + fields.get(12)?.parse::<f64>().ok()?;
            Some(ticks / 100.0)
        })
        .unwrap_or(0.0)
}

fn dir_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_bytes(&e.path()),
            _ => e.metadata().map(|m| m.len()).unwrap_or(0),
        })
        .sum()
}

/// Unnamed (already deleted) files under `dir` this process holds open -
/// spill files the OS deletes by itself, invisible to `dir_bytes`. Linux.
fn open_deleted_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir("/proc/self/fd") else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            std::fs::read_link(e.path()).is_ok_and(|target| {
                target.starts_with(dir) && target.to_string_lossy().ends_with(" (deleted)")
            })
        })
        .map(|e| std::fs::metadata(e.path()).map(|m| m.len()).unwrap_or(0))
        .sum()
}

fn main() {
    let images_dir = PathBuf::from(std::env::args().nth(1).expect("images dir"));
    let workdir = PathBuf::from(std::env::args().nth(2).expect("work dir"));
    let threads = arg("--threads", 0);
    let trace = arg("--trace", 0) == 1;
    evanalyzer_app::backend::local::set_resource_limits(
        evanalyzer_app::backend::local::ResourceLimits {
            max_threads: Some(arg("--max-threads", 0)).filter(|&n| n > 0),
            max_ram_mb: Some(arg("--max-ram", 0) as u64).filter(|&mb| mb > 0),
        },
    );
    let channel = arg("--channel", 0) as u32;
    let coloc = arg("--coloc", 0) == 1;
    let voronoi_radius = arg("--voronoi-radius", 50) as f32;
    let cells = arg_str("--cells");
    let propagation = cells.as_deref() == Some("propagation");
    let grow = cells.as_deref() == Some("grow");
    let image_coloc = arg("--image-coloc", 0) == 1;
    let image_texture = arg("--image-texture", 0) == 1;
    std::fs::create_dir_all(&workdir).unwrap();
    let backend = LocalBackend::default();

    let mut project = ProjectWithRuntime::default();
    project.images.root = Some(images_dir);
    project.scan_image_folder_and_add(&backend);
    for entry in project.images.list.values() {
        for (idx, series) in &entry.series {
            println!(
                "{:?} series {idx}: {} x {}, {} channel(s)",
                entry.rel_path,
                series.image_width,
                series.image_height,
                series.channels.len()
            );
        }
    }
    let classes = project.classification.classes_mut();
    for (id, name) in [(1, "Nuclei"), (2, "Cells")] {
        classes.push(Class {
            id,
            color: 0xFF0000,
            name: name.into(),
            notes: String::new(),
            results: Default::default(),
        });
    }
    let step = |command| PipelineStepSettings {
        id: StepId::UNASSIGNED,
        enabled: true,
        content: StepContent::Command(command),
        note: String::new(),
    };
    project.pipelines.push(PipelineSettings {
        id: PipelineId(1),
        name: "bench".into(),
        description: None,
        image_source: ImageAddress::None,
        enabled: true,
        steps: vec![
            step(PipelineCommand::LoadChannel(LoadChannelSettings {
                channel: ImageChannelIdx(channel),
                projection: MathLoadChannelChannelZProjectionSettings::MaxIntensity,
                z_index: 0,
            })),
            step(PipelineCommand::GaussianBlur(GaussianBlurSettings {
                kernel_size: 5,
                sigma: 1.0,
            })),
            step(PipelineCommand::Threshold(ThresholdSettings {
                // Measured as in a project (its steps get an ID).
                id: "threshold_01".into(),
                thresholds: vec![ThresholdEntrySettings {
                    method: SegmentationThresholdThresholdMethodSettings::Otsu {
                        classes: Default::default(),
                    },
                    max_threshold: 65535.0,
                    segmentation_class: SegmentationClass(1),
                    ..Default::default()
                }],
            })),
            step(PipelineCommand::ConnectedComponents(Default::default())),
            step(PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                max_objects_before_fail: 10_000_000,
                ..Default::default()
            })),
            if grow {
                step(PipelineCommand::GrowRegions(GrowRegionsSettings {
                    seeds: ObjectClass::Global(1),
                    growth_channel: match arg_str("--grow-source").as_deref() {
                        None | Some("channel") => {
                            ObjectGrowRegionsGrowChannelSettings::ImageChannel(ImageChannelIdx(
                                channel,
                            ))
                        }
                        Some("step") => ObjectGrowRegionsGrowChannelSettings::PipelineStep,
                        Some("memory") => ObjectGrowRegionsGrowChannelSettings::Memory(
                            MemoryId::PipelineContext(1),
                        ),
                        Some(other) => panic!("--grow-source channel|step|memory, not {other}"),
                    },
                    max_distance: voronoi_radius.max(1.0),
                    output_class: ObjectClass::Global(2),
                    // `--grow-sigma N`: smoothed with a Gaussian of N px (0: off).
                    smoothing: match arg("--grow-sigma", 0) {
                        0 => ObjectGrowRegionsSmoothingSettings::None,
                        sigma => ObjectGrowRegionsSmoothingSettings::Gaussian {
                            sigma: sigma as f32,
                            unit: SizeUnits::Pixels,
                        },
                    },
                    ..Default::default()
                }))
            } else if propagation {
                step(PipelineCommand::Propagation(PropagationSettings {
                    seeds: ObjectClass::Global(1),
                    growth_channel: ImageChannelIdx(channel),
                    mask: ObjectClass::Unset,
                    regularization: 0.05,
                    output_class: ObjectClass::Global(2),
                    exclude_at_edges: false,
                }))
            } else {
                step(PipelineCommand::Voronoi(VoronoiSettings {
                    centers: ObjectClass::Global(1),
                    mask: ObjectClass::Unset,
                    output_class: ObjectClass::Global(2),
                    unit: SizeUnits::Pixels,
                    max_radius: voronoi_radius,
                    ..Default::default()
                }))
            },
        ]
        .into_iter()
        .chain(image_coloc.then(|| {
            step(PipelineCommand::MeasureImageColocalization(
                MeasureImageColocalizationSettings {
                    id: "image_coloc_01".into(),
                    channel_a: ImageChannelIdx(0),
                    channel_b: ImageChannelIdx(1),
                    threshold_percent: 15.0,
                    costes: MeasureColocalizationCostesMethodSettings::Faster,
                },
            ))
        }))
        .chain(image_texture.then(|| {
            step(PipelineCommand::MeasureImageTexture(
                MeasureImageTextureSettings {
                    id: "image_texture_01".into(),
                    channel: ImageChannelIdx(channel),
                    ..Default::default()
                },
            ))
        }))
        .chain(coloc.then(|| {
            step(PipelineCommand::MeasureObjectColocalization(
                MeasureObjectColocalizationSettings {
                    id: "object_coloc_01".into(),
                    objects: ObjectClass::Global(2),
                    channel_a: ImageChannelIdx(0),
                    channel_b: ImageChannelIdx(1),
                    threshold_percent: 15.0,
                    costes: MeasureColocalizationCostesMethodSettings::Faster,
                },
            ))
        }))
        .collect(),
        sections: Vec::new(),
        runs_on: Default::default(),
    });
    // `--grow-source memory`: the image Grow Regions reads stored in memory
    // slot 1 right before it (the last step but the measurements after it).
    if grow && arg_str("--grow-source").as_deref() == Some("memory") {
        let steps = &mut project.pipelines.last_mut().unwrap().steps;
        let at = steps
            .iter()
            .position(|s| {
                matches!(
                    s.content,
                    StepContent::Command(PipelineCommand::GrowRegions(_))
                )
            })
            .unwrap();
        steps.insert(
            at,
            step(PipelineCommand::ImageCache(ImageCacheSettings {
                mode: MathImageCacheImageCacheModeSettings::Store,
                address: ImageAddress::Memory(MemoryId::PipelineContext(1)),
            })),
        );
    }

    // The spill files' peak, sampled while the run goes on.
    let tmp = std::env::temp_dir();
    let spill_peak = Arc::new(AtomicU64::new(0));
    // DuckDB's own memory (`duckdb_memory()`) of the results file, sampled
    // too - once the run created it.
    let duckdb_peak = Arc::new(AtomicU64::new(0));
    let results_dir: Arc<std::sync::Mutex<Option<PathBuf>>> = Default::default();
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (spill_peak, stop) = (spill_peak.clone(), stop.clone());
        let (duckdb_peak, results_dir) = (duckdb_peak.clone(), results_dir.clone());
        std::thread::spawn(move || {
            // `--trace 1`: RSS and spill size over time, on stderr.
            let start = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let spill = dir_bytes(&tmp) + open_deleted_bytes(&tmp);
                spill_peak.fetch_max(spill, Ordering::Relaxed);
                let db = results_dir.lock().unwrap().as_ref().and_then(|dir| {
                    std::fs::read_dir(dir)
                        .ok()?
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.extension().is_some_and(|e| e == "evadb"))
                });
                if let Some(db) = db
                    && let Ok(conn) = evanalyzer_core::open_results_database(&db)
                    && let Ok(bytes) = conn.query_row(
                        "SELECT sum(memory_usage_bytes)::BIGINT FROM duckdb_memory()",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                {
                    duckdb_peak.fetch_max(bytes as u64, Ordering::Relaxed);
                }
                if trace {
                    eprintln!(
                        "trace t={:.1}s rss={} MB spill={} MB",
                        start.elapsed().as_secs_f64(),
                        proc_status_mb("VmRSS:"),
                        spill / 1_000_000
                    );
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })
    };

    let start = Instant::now();
    let job = backend
        .start_analysis(AnalysisRequest {
            settings: project.settings.clone(),
            project_path: workdir.clone(),
            job_name: Some("bench_whole_slide".into()),
            threads: (threads > 0).then_some(threads),
            base_results: None,
        })
        .unwrap();
    println!("threads: {}", job.parallelism());
    let output = job.output_path().clone();
    *results_dir.lock().unwrap() = Some(output.clone());
    for _ in job.events() {}
    let result = job.wait();
    let elapsed = start.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();

    let db = std::fs::read_dir(&output)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "evadb"))
        .expect("a results database");
    // The results file as the run left it (the process still running, as
    // the app after a run).
    let file_mb = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) / 1_000_000;
    let mut wal = db.clone().into_os_string();
    wal.push(".wal");
    println!(
        "results: file={} MB wal={} MB duckdb_peak={} MB",
        file_mb(&db),
        file_mb(Path::new(&wal)),
        duckdb_peak.load(Ordering::Relaxed) / 1_000_000
    );
    let conn = duckdb::Connection::open(&db).unwrap();
    let (objects, area): (i64, i64) = conn
        .query_row(
            "SELECT count(*), coalesce(sum(area_px), 0)::BIGINT FROM objects",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    // To compare runs: identical inputs must give identical values.
    let (values, value_sum): (i64, f64) = conn
        .query_row(
            "SELECT count(*), coalesce(sum(value) FILTER (WHERE isfinite(value)), 0) FROM measurements",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0.0));
    // Exact and independent of the row order (the sum above isn't).
    let value_hash: u64 = conn
        .query_row(
            "SELECT coalesce(bit_xor(hash(image_rel_path, key, value::VARCHAR)), 0) FROM measurements",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    println!("measurements={values} sum={value_sum:.9} hash={value_hash:016x}");
    // Every object row exactly, the random ids left out.
    let rows_hash: u64 = conn
        .query_row(
            "SELECT coalesce(bit_xor(hash(t)), 0) FROM \
             (SELECT * EXCLUDE (object_id, parent_ids, coloc_partner_ids) FROM objects) t",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("rows_hash={rows_hash:016x}");
    // The objects' geometry and intensities, without their (random) ids,
    // per class.
    let mut stmt = conn
        .prepare(
            "SELECT object_class_id::VARCHAR, count(*), \
             coalesce(bit_xor(hash(image_rel_path, seg_class_id, bbox_xmin_px, bbox_ymin_px, \
             bbox_xmax_px, bbox_ymax_px, area_px, mask)), 0), \
             coalesce(bit_xor(hash(image_rel_path, bbox_xmin_px, bbox_ymin_px, intensity_sum_gray::VARCHAR, \
             intensity_median_gray::VARCHAR, intensity_std_gray::VARCHAR)), 0) \
             FROM objects GROUP BY ALL ORDER BY 1",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, u64>(2)?,
                r.get::<_, u64>(3)?,
            ))
        })
        .unwrap();
    for row in rows {
        let (class, count, geometry, intensities) = row.unwrap();
        println!(
            "object_hash class={class} count={count} geometry={geometry:016x} intensities={intensities:016x}"
        );
    }
    println!(
        "result={:?} time={elapsed:.1}s cpu={:.1}s peak_rss={} MB spill_peak={} MB objects={objects} sum_area_px={area}",
        result.err(),
        cpu_seconds(),
        proc_status_mb("VmHWM:"),
        spill_peak.load(Ordering::Relaxed) / 1_000_000,
    );
}

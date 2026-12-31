//! # bench_pipeline
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// TEMPORARY benchmark for the performance review: synthetic 16-bit images
// with cell-like spots, pipeline Gaussian blur -> threshold -> extract
// objects, run through the real job generator + JobExecutor.
//
// Usage: cargo run --release -p evanalyzer_core --example bench_pipeline -- \
//     <workdir> [--images N] [--size PX] [--threads N] [--spots N] [--classify N]
//
// `--classify N` adds N Classify Objects steps (class filtering by size).
// `--max-ram MB` plans with that much RAM at most.
// `--hessian N` adds N Hessian steps before the blur (an expensive command:
// 16 bytes per tile pixel beyond the worker's buffers), then loads the
// channel again. Without `--threads`: the app's planned threads.
// `--source 1` starts from the scratchpad, `--source 2` from no image, both
// with a Load Image Channel step first (0: the channel itself, the default).
// `--shared 1`: pipeline 1 stores channel 0 in shared memory slot 1, the
// detection pipeline starts from that slot (an image passed between pipelines).
// `--module 1` adds a module instance that turns the larger objects
// into local (internal) objects - they don't reach the results.
// `--spot-size circle|grow`: a spot pipeline instead of the threshold -
// blur, Find Maxima (radius 4, 5 × noise), Extract Objects, then each spot's
// area from Transform Objects › Draw Circle (10 px) or Grow Regions (half
// maximum, `--grow-reach` px (default 15), separate; `--grow-sigma N`
// smooths the channel with a Gaussian of N px first).
// `--grow-source channel|step|memory`: what Grow Regions grows through -
// channel 0 (the default, as before), the pipeline's image at its step, or
// memory slot 1 an Image Cache step stores right before it.
// `--script FILE`: a Script step with the source in FILE instead of the
// blurs (for comparing script languages).
// `--script-only FILE`: the whole pipeline is a Script step with that
// source; `--as-steps 1` runs the steps it converts to instead.
// `--wavelet paper|finest|intensity|first2`: a Wavelet Spots step before
// the spot pipeline (with `--spot-size`, `--blurs 0`); without
// `--spot-size` the pipeline ends after it (no objects).

use evanalyzer_cfg::core_types::{ImageAddress, SegmentationClass};
use evanalyzer_cfg::core_types::{ObjectClass, SizeUnits};
use evanalyzer_cfg::settings::images_settings::ImageEntry;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::{
    ClassifyObjectsSettings, ExtractObjectsSettings, GaussianBlurSettings,
    ObjectClassifyObjectsClassifyMatchHandlingSettings, ThresholdEntrySettings, ThresholdSettings,
};
use evanalyzer_cfg::settings::pipeline_settings::{PipelineSettings, PipelineStepSettings};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn arg(name: &str, default: usize) -> usize {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn make_image(path: &PathBuf, size: u32, spots: u32, seed: u64) {
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    let mut rnd = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    let mut img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::new(size, size);
    for p in img.pixels_mut() {
        p.0[0] = 200 + (rnd() % 100) as u16;
    }
    for _ in 0..spots {
        let (cx, cy) = (rnd() % size, rnd() % size);
        let r = 4 + (rnd() % 8);
        for y in cy.saturating_sub(r)..(cy + r).min(size) {
            for x in cx.saturating_sub(r)..(cx + r).min(size) {
                let (dx, dy) = (x as i64 - cx as i64, y as i64 - cy as i64);
                if dx * dx + dy * dy <= (r * r) as i64 {
                    img.get_pixel_mut(x, y).0[0] = 3000 + (rnd() % 500) as u16;
                }
            }
        }
    }
    img.save(path).unwrap();
}

/// The script in `file` as a Script step, or as the steps it converts to.
fn script_pipeline(file: &str, as_steps: bool) -> Vec<PipelineCommand> {
    use evanalyzer_core::script_convert::{PyBlock, script_to_blocks};
    let settings = evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings {
        source: std::fs::read_to_string(file).expect("script file"),
        ..Default::default()
    };
    if !as_steps {
        return vec![PipelineCommand::Script(settings)];
    }
    let mut slot = 0;
    let steps = script_to_blocks(&settings, &[], || {
        slot += 1;
        evanalyzer_cfg::core_types::MemoryId::PipelineContext(slot)
    });
    steps
        .unwrap_or_else(|e| panic!("{e}"))
        .blocks
        .into_iter()
        .filter_map(|block| match block {
            PyBlock::Step { command, .. } => Some(command),
            _ => None,
        })
        .inspect(|command| println!("step: {}", command.key()))
        .collect()
}

fn main() {
    env_logger::init();
    let workdir = PathBuf::from(std::env::args().nth(1).expect("workdir"));
    let images = arg("--images", 8);
    let size = arg("--size", 4096) as u32;
    let threads = arg("--threads", 0);
    let spots = arg("--spots", 20000) as u32;
    let blurs = arg("--blurs", 1);
    let hessians = arg("--hessian", 0);
    // `--max-ram MB`: plan as if the computer had no more RAM (as the app's
    // option).
    let max_ram = arg("--max-ram", 0) as u64;
    if max_ram > 0 {
        evanalyzer_core::memory::set_resource_limits(evanalyzer_core::memory::ResourceLimits {
            max_threads: None,
            max_ram_mb: Some(max_ram),
        });
    }
    let classify = arg("--classify", 0);
    let module = arg("--module", 0);
    let source = arg("--source", 0);
    let shared = arg("--shared", 0);
    let spot_size = std::env::args()
        .collect::<Vec<_>>()
        .windows(2)
        .find(|w| w[0] == "--spot-size")
        .map(|w| w[1].clone());
    let images_dir = workdir.join(format!("images_{size}_{spots}"));
    std::fs::create_dir_all(&images_dir).unwrap();

    let mut project = ProjectSettings::default();
    // `BENCH_MASKS=0`: the results don't store the objects' masks.
    project.results_storage.store_object_masks = std::env::var("BENCH_MASKS").as_deref() != Ok("0");
    project.images.root = Some(images_dir.clone());
    for i in 0..images {
        let name = PathBuf::from(format!("img_{i:03}.tif"));
        let path = images_dir.join(&name);
        if !path.exists() {
            make_image(&path, size, spots, i as u64 + 1);
        }
        std::sync::Arc::make_mut(&mut project.images.list.0).insert(
            name.clone(),
            // Its size and channel, as the app's folder scan finds them (the
            // planner sizes threads and caches by them).
            std::sync::Arc::new(ImageEntry {
                rel_path: name,
                series: [(
                    0,
                    evanalyzer_cfg::settings::images_settings::SeriesSettings {
                        image_width: size as u64,
                        image_height: size as u64,
                        channels: [(0, Default::default())].into_iter().collect(),
                        ..Default::default()
                    },
                )]
                .into_iter()
                .collect(),
                ..Default::default()
            }),
        );
    }
    project.classification.classes_mut().push(
        evanalyzer_cfg::settings::classification_settings::Class {
            id: 1,
            color: 0xFF0000,
            name: "Spots".into(),
            notes: String::new(),
            results: Default::default(),
        },
    );
    if spot_size.is_some() {
        project.classification.classes_mut().push(
            evanalyzer_cfg::settings::classification_settings::Class {
                id: 2,
                color: 0x00FF00,
                name: "Spot areas".into(),
                notes: String::new(),
                results: Default::default(),
            },
        );
    }
    let step = |command| PipelineStepSettings {
        id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
        enabled: true,
        content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(command),
        note: String::new(),
    };
    project.pipelines.push(PipelineSettings {
        id: evanalyzer_cfg::core_types::PipelineId(1),
        name: "bench".into(),
        description: None,
        image_source: match source {
            _ if shared > 0 => {
                ImageAddress::Memory(evanalyzer_cfg::core_types::MemoryId::ProjectCache(1))
            }
            1 => ImageAddress::Scratchpad,
            2 => ImageAddress::None,
            _ => ImageAddress::Channel(0),
        },
        enabled: true,
        steps: (source > 0)
            .then(|| {
                step(PipelineCommand::LoadChannel(
                    evanalyzer_cfg::settings::pipeline_command_settings::LoadChannelSettings {
                        channel: evanalyzer_cfg::core_types::ImageChannelIdx(0),
                        projection: evanalyzer_cfg::settings::pipeline_command_settings::MathLoadChannelChannelZProjectionSettings::Auto,
                        z_index: 0,
                    },
                ))
            })
            .into_iter()
            .chain((0..hessians).map(|_| step(PipelineCommand::Hessian(Default::default()))))
            // Back to the channel: the objects as without the Hessian.
            .chain((hessians > 0).then(|| {
                step(PipelineCommand::LoadChannel(
                    evanalyzer_cfg::settings::pipeline_command_settings::LoadChannelSettings {
                        channel: evanalyzer_cfg::core_types::ImageChannelIdx(0),
                        projection: evanalyzer_cfg::settings::pipeline_command_settings::MathLoadChannelChannelZProjectionSettings::Auto,
                        z_index: 0,
                    },
                ))
            }))
            .chain((0..blurs).filter(|_| arg_text("--script").is_none()).map(|_| {
                step(PipelineCommand::GaussianBlur(GaussianBlurSettings {
                    kernel_size: 5,
                    sigma: 1.0,
                }))
            }))
            // `--script FILE`: a Script step with that source in place of the blurs.
            .chain(arg_text("--script").map(|file| {
                step(PipelineCommand::Script(
                    evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings {
                        source: std::fs::read_to_string(file).expect("script file"),
                        ..Default::default()
                    },
                ))
            }))
            .chain(arg_text("--wavelet").map(|m| step(PipelineCommand::WaveletSpots(wavelet(&m)))))
            .chain(spot_size.iter().flat_map(|how| spot_steps(how)).map(step))
            .chain((spot_size.is_none() && arg_text("--wavelet").is_none()).then(|| [
                step(PipelineCommand::Threshold(ThresholdSettings {
                    // Measured as in a project (its steps get an ID).
                    id: "threshold_01".into(),
                    thresholds: vec![ThresholdEntrySettings {
                        min_threshold: 1500.0,
                        segmentation_class: SegmentationClass(1),
                        ..Default::default()
                    }],
                })),
                step(PipelineCommand::ConnectedComponents(Default::default())),
                step(PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                    max_objects_before_fail: 100000,
                    ..Default::default()
                })),
            ]).into_iter().flatten())
            .chain((0..classify).map(|i| {
                step(PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                    input_classes: vec![ObjectClass::Global(1)],
                    match_handling:
                        ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch,
                    output_class: ObjectClass::Global(2 + i as u32),
                    size_unit: SizeUnits::Pixels,
                    min_size: 100.0,
                    ..Default::default()
                }))
            }))
            .chain((module > 0).then(|| PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Module(
                    evanalyzer_cfg::settings::modules::ModuleInstance {
                        key: "INTERNAL".into(),
                        values: Default::default(),
                    },
                ),
                note: String::new(),
            }))
            .collect(),
        sections: Vec::new(),
        runs_on: Default::default(),
    });
    if let Some(file) = arg_text("--script-only") {
        project.pipelines[0].steps = script_pipeline(&file, arg("--as-steps", 0) > 0)
            .into_iter()
            .map(step)
            .collect();
        project.classification.classes_mut().push(
            evanalyzer_cfg::settings::classification_settings::Class {
                id: 2,
                color: 0x00FF00,
                name: "Large".into(),
                notes: String::new(),
                results: Default::default(),
            },
        );
    }
    if module > 0 {
        project.modules.push(internal_objects_module());
    }
    if shared > 0 {
        // The storing pipeline runs first.
        project.pipelines.insert(
            0,
            PipelineSettings {
                id: evanalyzer_cfg::core_types::PipelineId(2),
                name: "store".into(),
                description: None,
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: vec![step(PipelineCommand::ImageCache(
                    evanalyzer_cfg::settings::pipeline_command_settings::ImageCacheSettings {
                        mode: evanalyzer_cfg::settings::pipeline_command_settings::MathImageCacheImageCacheModeSettings::Store,
                        address: ImageAddress::Memory(evanalyzer_cfg::core_types::MemoryId::ProjectCache(1)),
                    },
                ))],
                sections: Vec::new(), runs_on: Default::default(), },
        );
    }

    let build = Instant::now();
    let job = evanalyzer_core::generate_analyze_job_from_project_settings(
        project,
        workdir.clone(),
        Some(format!("bench_t{threads}")),
    )
    .unwrap();
    println!("job build: {:.2} ms", build.elapsed().as_secs_f64() * 1e3);
    // As the app: the planner's threads (cores, RAM, the commands).
    let parallelism = if threads == 0 {
        job.recommended_parallelism()
    } else {
        threads
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let start = Instant::now();
    let result = job.run(parallelism, tx, Arc::new(AtomicBool::new(false)));
    let elapsed = start.elapsed().as_secs_f64();
    drop(rx);
    drop(job);
    let db = std::fs::read_dir(workdir.join("results"))
        .unwrap()
        .flatten()
        .filter(|d| d.path().is_dir())
        .flat_map(|d| std::fs::read_dir(d.path()).unwrap().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "evadb"))
        .max_by_key(|p| std::fs::metadata(p).unwrap().modified().unwrap())
        .unwrap();
    let conn = duckdb::Connection::open(&db).unwrap();
    let objects: i64 = conn
        .query_row("SELECT count(*) FROM objects", [], |r| r.get(0))
        .unwrap();
    println!("objects in db: {objects}");
    // To compare runs: identical inputs must give identical sums.
    let (area, intensity): (i64, f64) = conn
        .query_row(
            "SELECT coalesce(sum(area_px), 0)::BIGINT, coalesce(sum(list_sum(intensity_sum_gray)), 0) FROM objects",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    println!("sum area_px: {area}  sum intensity: {intensity:.6}");
    // Every row exactly, the random ids left out, independent of the order.
    let rows_hash: u64 = conn
        .query_row(
            "SELECT coalesce(bit_xor(hash(t)), 0) FROM \
             (SELECT * EXCLUDE (object_id, parent_ids, coloc_partner_ids) FROM objects) t",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("rows hash: {rows_hash:016x}");
    let mpx = images as f64 * (size as f64 * size as f64) / 1e6;
    println!(
        "threads={parallelism} images={images} size={size} result={:?} time={elapsed:.2}s  {:.2} img/s  {:.1} MPx/s",
        result.err(),
        images as f64 / elapsed,
        mpx / elapsed
    );
    println!(
        "peak_rss={} MB cpu={:.2}s",
        proc_status_kb("VmHWM:") / 1024,
        cpu_seconds()
    );
}

/// A `/proc/self/status` value in kB (Linux; 0 elsewhere).
fn proc_status_kb(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        })
        .unwrap_or(0)
}

/// User + system CPU seconds of this process so far (Linux, 100 ticks/s).
fn cpu_seconds() -> f64 {
    std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| {
            let rest = s.rsplit_once(')')?.1;
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let ticks =
                fields.get(11)?.parse::<f64>().ok()? + fields.get(12)?.parse::<f64>().ok()?;
            Some(ticks / 100.0)
        })
        .unwrap_or(0.0)
}

/// The spot pipeline of `--spot-size`: maxima as class 1, their areas as
/// class 2.
fn spot_steps(how: &str) -> Vec<PipelineCommand> {
    use evanalyzer_cfg::settings::pipeline_command_settings::*;
    let area = match how {
        "circle" => PipelineCommand::TransformObjects(TransformObjectsSettings {
            function: ObjectTransformObjectsTransformFunctionSettings::DrawCircle {
                diameter: 10.0,
                unit: SizeUnits::Pixels,
            },
            input_class: ObjectClass::Global(1),
            output_class: ObjectClass::Global(2),
        }),
        "grow" => PipelineCommand::GrowRegions(GrowRegionsSettings {
            seeds: ObjectClass::Global(1),
            growth_channel: grow_source(),
            max_distance: arg("--grow-reach", 15) as f32,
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
        }),
        other => panic!("--spot-size circle|grow, not {other}"),
    };
    let store = (how == "grow" && arg_text("--grow-source").as_deref() == Some("memory"))
        .then_some({
            PipelineCommand::ImageCache(ImageCacheSettings {
                mode: MathImageCacheImageCacheModeSettings::Store,
                address: ImageAddress::Memory(
                    evanalyzer_cfg::core_types::MemoryId::PipelineContext(1),
                ),
            })
        });
    vec![
        PipelineCommand::FindMaxima(FindMaximaSettings {
            radius: 4.0,
            cutoff: SegmentationFindMaximaMaximaCutoffSettings::Noise { noise_factor: 5.0 },
            segmentation_class: SegmentationClass(1),
            ..Default::default()
        }),
        PipelineCommand::ExtractObjects(ExtractObjectsSettings {
            max_objects_before_fail: 100000,
            ..Default::default()
        }),
    ]
    .into_iter()
    .chain(store)
    .chain([area])
    .collect()
}

/// `--wavelet paper|finest|intensity|first2`: a Wavelet Spots step (3
/// levels) before the spot pipeline. From JSON, so a build without the
/// newer settings ignores them (before/after comparisons).
fn wavelet(
    mode: &str,
) -> evanalyzer_cfg::settings::pipeline_command_settings::WaveletSpotsSettings {
    let extra = match mode {
        "paper" => serde_json::json!({}),
        "finest" => serde_json::json!({ "noise": "FINEST_LEVEL" }),
        "intensity" => serde_json::json!({ "output": "INTENSITY" }),
        "first2" => serde_json::json!({ "firstLevel": 2 }),
        other => panic!("--wavelet paper|finest|intensity|first2, not {other}"),
    };
    let mut json = serde_json::json!({ "levels": 3, "noiseFactor": 3.0 });
    json.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(json).unwrap()
}

fn arg_text(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// `--grow-source channel|step|memory` (see the usage above).
fn grow_source()
-> evanalyzer_cfg::settings::pipeline_command_settings::ObjectGrowRegionsGrowChannelSettings {
    use evanalyzer_cfg::settings::pipeline_command_settings::ObjectGrowRegionsGrowChannelSettings as Source;
    match arg_text("--grow-source").as_deref() {
        None | Some("channel") => {
            Source::ImageChannel(evanalyzer_cfg::core_types::ImageChannelIdx(0))
        }
        Some("step") => Source::PipelineStep,
        Some("memory") => Source::Memory(evanalyzer_cfg::core_types::MemoryId::PipelineContext(1)),
        Some(other) => panic!("--grow-source channel|step|memory, not {other}"),
    }
}

/// A module that reclassifies the larger objects into a local class and
/// classifies those once more - internal objects only.
fn internal_objects_module() -> evanalyzer_cfg::settings::modules::ModuleDefinition {
    let classify = |id: u32, input: ObjectClass, handling, output: ObjectClass, min_size: f32| {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(id),
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                    input_classes: vec![input],
                    match_handling: handling,
                    output_class: output,
                    size_unit: SizeUnits::Pixels,
                    min_size,
                    ..Default::default()
                }),
            ),
            note: String::new(),
        }
    };
    let local_class = |id: u32| evanalyzer_cfg::settings::classification_settings::Class {
        id,
        color: 0,
        name: format!("Local {id}"),
        notes: String::new(),
        results: Default::default(),
    };
    evanalyzer_cfg::settings::modules::ModuleDefinition {
        key: "INTERNAL".into(),
        meta: Default::default(),
        classes: vec![local_class(1), local_class(2)],
        steps: vec![
            classify(
                1,
                ObjectClass::Global(1),
                ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch,
                ObjectClass::Local(1),
                100.0,
            ),
            classify(
                2,
                ObjectClass::Local(1),
                ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch,
                ObjectClass::Local(2),
                150.0,
            ),
        ],
        parameters: vec![],
        origin: None,
    }
}

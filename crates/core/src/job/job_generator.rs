//! # job_generator
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::pipeline::step_roles::RoleTracker;
use crate::{
    DuckDbExporter, MemoryExporter,
    algos::{
        EndScope, ExecutionScope, FreeImage, KeepImage, ShowImage, TileMerge,
        script::script_recorder::{After, CommandPhase, command_phase},
    },
    dataset::DatasetAlgorithm,
    image::PixelSizes,
    image_groups::restricted_pipelines,
    job::{
        algos_from_config::into_pipeline_step,
        job_executor::{JobExecutor, TILE_MERGE_PIPELINE_ID},
        measurement_names::MeasurementNamer,
        modules::{ExpandedCommand, ScopeCounter, ScriptOrigin, UseId, expand_step},
        pipeline_step::PipelineStep,
        pixel_size::NeedsPixelSize,
    },
    pipeline::pipeline::{
        CommandDebug, CorePipelineSettings, LineEnd, Pipeline, PlaceEnd, StepPlace,
    },
    pipeline::pipeline_cache::{KeptImage, KeptSource},
    pipeline::scope::Scope,
    storage::PipelineResultExporter,
};
use chrono::Utc;
use evanalyzer_cfg::core_types::{BreakKind, Breakpoint, PipelineId};
use evanalyzer_cfg::{
    PROJECT_FILE_EXTENSIONS, RESULTS_FILE_EXTENSION,
    core_types::{ImageAddress, is_contained_rel_path, is_valid_measurement_id},
};
use evanalyzer_cfg::{
    core_types::{InternalErrors, ObjectClass, StepId},
    settings::{
        classification_settings::{Class, ClassResults},
        images_settings::ImageEntry,
        modules::ModuleDefinition,
        object_settings::ObjectMetricSettings,
        pipeline_command::{CommandCategory, PipelineCommand},
        pipeline_command_settings::{
            AiSegmentationSpotnetSpotReferenceSettings, MathImageCacheImageCacheModeSettings,
        },
        pipeline_settings::{PipelineSettings, PipelineStepSettings},
        project_settings::ProjectSettings,
    },
};
use log::{error, info, warn};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Generate a job just for preview
///
/// No output data are written to disk, results are just stored in memory -
/// the returned `Arc<Mutex<Vec<ObjectMetricSettings>>>` is that in-memory
/// store, filled in by `MemoryExporter::export` once the job's whole-image
/// phase (including `TileMerge`, if enabled) finishes for each image. The
/// caller must read *this* after the job completes to get the final,
/// correctly-merged object set - the per-tile `ProgressEvent::TileCompleted`
/// events streamed during the run carry each tile's own objects *before*
/// tile-merge has run, so accumulating those alone leaves cross-tile
/// fragments unmerged.
pub fn generate_preview_job_from_project_settings(
    config: ProjectSettings,
    project_path: PathBuf,
) -> Result<(JobExecutor, PreviewOutput), InternalErrors> {
    generate_preview_job_with_breakpoints(config, project_path, &[])
}

/// [`generate_preview_job_from_project_settings`] with `breakpoints`:
/// each command knows the step places that end
/// after it - the lines of a Script step too -, so the run can show and
/// pause there and step from place to place. Without breakpoints the commands carry
/// nothing, as in an analysis.
pub fn generate_preview_job_with_breakpoints(
    mut config: ProjectSettings,
    project_path: PathBuf,
    breakpoints: &[Breakpoint],
) -> Result<(JobExecutor, PreviewOutput), InternalErrors> {
    // A skipped folder's images stay out of an analysis, not a preview.
    config.images.skipped_folders.clear();
    check_series(&config)?;
    check_pipeline_channels(&config)?;
    let output = PreviewOutput::default();
    let memory_storage = Arc::new(MemoryExporter {
        out_objects: output.objects.clone(),
        out_measurements: output.measurements.clone(),
        ..Default::default()
    });

    let output_path = project_path.join("results").join("preview");
    if let Err(e) = std::fs::create_dir_all(&output_path) {
        error!("Failed to create preview output directory: {e}");
        return Err(InternalErrors::Io(format!("{e}")));
    }
    // The scan never lists the control images written here.
    crate::storage::evaignore::mark_folder_ignored(&project_path.join("results"));

    let mut job = generate_job_from_project_settings_intenal(
        config,
        project_path,
        output_path,
        memory_storage,
        breakpoints,
    )?;
    job.breakpoints = breakpoints.to_vec();
    // A preview analyses one frame of the visible tiles - too little for a
    // step over all images and frames, which would only show a misleading
    // result (e.g. a tracker with nothing to link).
    job.dataset_steps.clear();
    job.needs_pixel_size.retain(|n| !n.dataset);
    Ok((job, output))
}

/// What a preview job leaves in memory (see `MemoryExporter`): its final
/// objects and its measurements per plane - read once the job finished.
#[derive(Clone, Default)]
pub struct PreviewOutput {
    pub objects: Arc<Mutex<Vec<ObjectMetricSettings>>>,
    pub measurements: Arc<Mutex<Vec<evanalyzer_cfg::core_types::PipelineMeasurements>>>,
}

/// Generates a job for a full analysis.
///
/// `job_name` is used verbatim (after sanitizing for filesystem-illegal
/// characters) as both the results-subdirectory suffix and the `.evadb`
/// filename. Pass `None` (or an empty/whitespace-only string) to fall back to
/// a randomly generated two-word name, as before this parameter existed.
///
/// Also writes a full copy of `config` (the exact settings this run used,
/// images included) next to the `.evadb` file as `<job_name>.evaproj`, so a
/// user can reopen it later to see - or restore - exactly what produced
/// these results.
pub fn generate_analyze_job_from_project_settings(
    mut config: ProjectSettings,
    project_path: PathBuf,
    job_name: Option<String>,
) -> Result<JobExecutor, InternalErrors> {
    // Before anything is created on disk: a refused start leaves no empty
    // results folder behind.
    check_series(&config)?;
    check_dataset_steps_run_on_every_image(&config)?;
    check_pipeline_channels(&config)?;
    // The intermediate classes aren't results: neither in the file's
    // classes nor in its objects (see `DuckDbExporter::with_intermediate_classes`).
    let is_intermediate = |c: &&Class| c.results == ClassResults::Intermediate;
    let class_names: std::collections::HashMap<_, _> = config
        .classification
        .classes()
        .iter()
        .filter(|c| !is_intermediate(c))
        .map(|c| (c.global(), (c.name.clone(), c.color)))
        .collect();
    let intermediate: Vec<u32> = config
        .classification
        .classes()
        .iter()
        .filter(is_intermediate)
        .map(|c| c.id)
        .collect();

    let (output_path, job_name) = create_results_dir(&project_path, job_name)?;

    config.meta.app_version = env!("CARGO_PKG_VERSION").to_string();

    let db_out_name = output_path.join(format!("{job_name}.{RESULTS_FILE_EXTENSION}"));
    let database_storage = match DuckDbExporter::new(&db_out_name, class_names, &config.meta) {
        Ok(exp) => Arc::new(
            exp.with_masks(config.results_storage.store_object_masks)
                .with_intermediate_classes(intermediate),
        ),
        Err(e) => {
            error!(
                "Failed to open result database {}: {e}",
                db_out_name.display()
            );
            return Err(e);
        }
    };

    write_project_snapshot(&config, &output_path, &job_name);

    generate_job_from_project_settings_intenal(
        config,
        project_path,
        output_path,
        database_storage,
        &[],
    )
}

/// Generates a job that runs only the dataset steps, on the objects of an
/// earlier analysis - the image phase is skipped.
///
/// The earlier analysis is never changed: its results folder (the one
/// holding `base_results_db`, which must lie in the project's `results`
/// folder) is copied to a new one, named like a full analysis's
/// (`job_name`, or a random name if `None`), and the dataset steps write
/// into that copy. The copy's `.evaproj` is this run's settings as usual;
/// the earlier analysis's is kept beside it as `<job_name>.base.evaproj`.
pub fn generate_dataset_job_from_project_settings(
    mut config: ProjectSettings,
    project_path: PathBuf,
    job_name: Option<String>,
    base_results_db: &Path,
) -> Result<JobExecutor, InternalErrors> {
    // Before anything is created on disk.
    check_dataset_steps_run_on_every_image(&config)?;
    if dataset_steps_from_project_settings(&config)?.is_empty() {
        return Err(InternalErrors::InvalidArgument(
            "The project has no enabled dataset steps to run".into(),
        ));
    }
    let base_dir = checked_base_results_dir(&project_path, base_results_db)?;
    let base_name = base_results_db
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| InternalErrors::InvalidArgument("Invalid results database name".into()))?
        .to_string();

    let (output_path, job_name) = create_results_dir(&project_path, job_name)?;
    let job = (|| {
        copy_results_folder(&base_dir, &base_name, &output_path, &job_name)?;
        config.meta.app_version = env!("CARGO_PKG_VERSION").to_string();
        let db = output_path.join(format!("{job_name}.{RESULTS_FILE_EXTENSION}"));
        let storage = Arc::new(DuckDbExporter::continue_run(&db, &config.meta)?);
        write_project_snapshot(&config, &output_path, &job_name);
        let mut job = generate_job_from_project_settings_intenal(
            config,
            project_path,
            output_path.clone(),
            storage,
            &[],
        )?;
        job.skip_image_phase = true;
        Ok(job)
    })();
    if job.is_err() {
        // A failed start leaves no half-copied results behind.
        let _ = std::fs::remove_dir_all(&output_path);
    }
    job
}

/// A random job name ("brave_otter") - what a run without a name gets; the
/// run dialog shows it before, so the results' name is known.
pub fn random_job_name() -> String {
    petname::petname(2, "_").expect("Problem in random job name generator")
}

/// Creates `<project_path>/results/<date>__<job_name>` for a new run; a
/// blank `job_name` gets a random one. Returns the folder and the name.
fn create_results_dir(
    project_path: &Path,
    job_name: Option<String>,
) -> Result<(PathBuf, String), InternalErrors> {
    let file_date = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let job_name = job_name
        .as_deref()
        .map(sanitize_job_name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(random_job_name);
    let output_path = project_path
        .join("results")
        .join(format!("{file_date}__{job_name}"));
    info!("Creating output directory: {:?}", output_path);
    if let Err(e) = std::fs::create_dir_all(&output_path) {
        error!("Failed to create output directory: {e}");
        return Err(InternalErrors::Io(format!("{e}")));
    }
    // The scan never lists the control images and exports written here.
    crate::storage::evaignore::mark_folder_ignored(&project_path.join("results"));
    Ok((output_path, job_name))
}

/// The folder of `base_results_db` - refused unless it is an existing
/// results database inside the project's `results` folder (on a server, the
/// path comes from a client).
fn checked_base_results_dir(
    project_path: &Path,
    base_results_db: &Path,
) -> Result<PathBuf, InternalErrors> {
    let refuse = |why: &str| {
        InternalErrors::InvalidArgument(format!(
            "Can't use {} as the basis: {why}",
            base_results_db.display()
        ))
    };
    if base_results_db.extension().and_then(|e| e.to_str()) != Some(RESULTS_FILE_EXTENSION) {
        return Err(refuse("not a results database"));
    }
    let db = base_results_db
        .canonicalize()
        .map_err(|_| refuse("it doesn't exist"))?;
    let results = project_path
        .join("results")
        .canonicalize()
        .map_err(|_| refuse("the project has no results"))?;
    match db.parent() {
        Some(dir) if dir.starts_with(&results) && dir != results => Ok(dir.to_path_buf()),
        _ => Err(refuse("it isn't one of this project's results")),
    }
}

/// Copies the files of the results folder `from` into `to`, renaming the
/// run's own files from `from_name` to `to_name` (`<name>.evadb`,
/// `<name>.evadb.wal`, ...). The earlier run's settings snapshot becomes
/// `<to_name>.base.<ext>`.
fn copy_results_folder(
    from: &Path,
    from_name: &str,
    to: &Path,
    to_name: &str,
) -> Result<(), InternalErrors> {
    let io = |e: std::io::Error| InternalErrors::Io(format!("Copying the results failed: {e}"));
    for entry in std::fs::read_dir(from).map_err(io)? {
        let entry = entry.map_err(io)?;
        if !entry.file_type().map_err(io)?.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let target = match file_name.strip_prefix(&format!("{from_name}.")) {
            Some(PROJECT_FILE_EXTENSIONS) => format!("{to_name}.base.{PROJECT_FILE_EXTENSIONS}"),
            Some(rest) => format!("{to_name}.{rest}"),
            None => file_name,
        };
        std::fs::copy(entry.path(), to.join(target)).map_err(io)?;
    }
    Ok(())
}

/// Refuses to start when an enabled pipeline reads an image channel some of
/// the images don't have - such a pipeline would silently produce nothing
/// for them (the image reader skips channels an image lacks). Checked against
/// the channels stored for each image in the project; images without that
/// information are left to the run itself.
pub fn check_pipeline_channels(config: &ProjectSettings) -> Result<(), InternalErrors> {
    const LISTED: usize = 5;
    let mut problems = Vec::new();
    let restricted = restricted_pipelines(config);
    for pipeline in config.pipelines.iter().filter(|p| p.enabled) {
        // Only the images it runs on need its channels.
        let takes = restricted.get(&pipeline.id);
        for channel in pipeline_channels(pipeline, &config.modules) {
            let missing: Vec<String> = config
                .images
                .list
                .0
                .values()
                .enumerate()
                .filter(|(i, _)| takes.is_none_or(|takes| takes[*i]))
                .filter_map(|(_, image)| {
                    let active = active_series(image, config.images.settings.selected_series);
                    let series = image.series.get(&active)?;
                    if series.channels.is_empty() || series.channels.contains_key(&channel) {
                        return None;
                    }
                    let available: Vec<String> =
                        series.channels.keys().map(|c| c.to_string()).collect();
                    Some(format!(
                        "{} (channels {})",
                        image.rel_path.display(),
                        available.join(", ")
                    ))
                })
                .collect();
            if missing.is_empty() {
                continue;
            }
            let mut listed = missing
                .iter()
                .take(LISTED)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if missing.len() > LISTED {
                listed.push_str(&format!(" and {} more", missing.len() - LISTED));
            }
            let message = format!(
                "pipeline '{}' reads channel {channel}, which {} image(s) don't have: {listed}",
                pipeline.name,
                missing.len()
            );
            warn!("{message}");
            problems.push(message);
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(InternalErrors::InvalidArgument(format!(
        "Cannot start: {}. Change the pipeline's image source or load steps, or remove those \
         images.",
        problems.join("; ")
    )))
}

/// The image channels `pipeline` reads: its image source's and those its
/// steps load (Load Image Channel, Image Cache Load, Image Math's second
/// image, AI SpotNet's reference channel) - also inside modules, with the instances' values. A module
/// that can't be expanded is skipped here; building the job reports it.
pub fn pipeline_channels(
    pipeline: &PipelineSettings,
    modules: &[ModuleDefinition],
) -> BTreeSet<i32> {
    let mut channels = BTreeSet::new();
    if let ImageAddress::Channel(channel) = pipeline.image_source {
        channels.insert(channel);
    }
    for step in pipeline.steps.iter().filter(|s| s.enabled) {
        let Ok(commands) = expand_step(step, modules, &mut ScopeCounter::default()) else {
            continue;
        };
        for ExpandedCommand { command, .. } in commands {
            channels.extend(loaded_channel(&command));
        }
    }
    channels
}

/// The project classes `pipeline`'s enabled steps use - also inside command
/// modules, with the instances' values (a module's own classes aren't project
/// classes and are left out). A module that can't be expanded is skipped.
pub fn pipeline_classes(
    pipeline: &PipelineSettings,
    modules: &[ModuleDefinition],
) -> BTreeSet<ObjectClass> {
    pipeline
        .steps
        .iter()
        .filter(|s| s.enabled)
        .filter_map(|step| expand_step(step, modules, &mut ScopeCounter::default()).ok())
        .flatten()
        .flat_map(|ExpandedCommand { command, .. }| crate::command_classes(&command))
        .collect()
}

/// The image channel `command` reads, if it reads one.
fn loaded_channel(command: &PipelineCommand) -> Option<i32> {
    match command {
        PipelineCommand::LoadChannel(s) => Some(s.channel.0 as i32),
        PipelineCommand::ImageCache(s)
            if matches!(s.mode, MathImageCacheImageCacheModeSettings::Load) =>
        {
            match s.address {
                ImageAddress::Channel(channel) => Some(channel),
                _ => None,
            }
        }
        PipelineCommand::ImageMath(s) => match s.second_image_address {
            ImageAddress::Channel(channel) => Some(channel),
            _ => None,
        },
        PipelineCommand::Spotnet(s) => match s.reference {
            AiSegmentationSpotnetSpotReferenceSettings::Channel { channel } => {
                Some(channel.0 as i32)
            }
            AiSegmentationSpotnetSpotReferenceSettings::None => None,
        },
        _ => None,
    }
}

/// Whether `command` replaces the current image with a loaded one - what a
/// pipeline without an image source must start with.
fn loads_image(command: &PipelineCommand) -> bool {
    match command {
        PipelineCommand::LoadChannel(_) => true,
        PipelineCommand::ImageCache(s) => {
            matches!(s.mode, MathImageCacheImageCacheModeSettings::Load)
                && s.address != ImageAddress::None
        }
        _ => false,
    }
}

/// The series that counts for `image`: the project-wide choice
/// `project_series` (`images.settings.selected_series`) if there is one,
/// else the image's own, else its first series. The one place this is
/// decided - analysis, preview, training and the GUI all ask here.
pub fn active_series(image: &ImageEntry, project_series: Option<i32>) -> i32 {
    if let Some(series) = project_series {
        return series;
    }
    match image.series.keys().next() {
        Some(first) if !image.series.contains_key(&image.selected_series) => *first,
        _ => image.selected_series,
    }
}

/// Refuses to start when the project-wide series (`images.settings
/// .selected_series`) is one some images don't
/// have: they would fail one by one, or - worse - be measured on another
/// series. Images whose series haven't been read yet are left to the run.
pub fn check_series(config: &ProjectSettings) -> Result<(), InternalErrors> {
    const LISTED: usize = 5;
    let Some(series) = config.images.settings.selected_series else {
        return Ok(());
    };
    let missing: Vec<String> = config
        .images
        .list
        .0
        .values()
        .filter(|image| !image.series.is_empty() && !image.series.contains_key(&series))
        .map(|image| {
            let available: Vec<String> = image.series.keys().map(|s| (s + 1).to_string()).collect();
            format!(
                "{} (series {})",
                image.rel_path.display(),
                available.join(", ")
            )
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let mut listed = missing
        .iter()
        .take(LISTED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if missing.len() > LISTED {
        listed.push_str(&format!(" and {} more", missing.len() - LISTED));
    }
    let message = format!(
        "Cannot start: series {} is selected, which {} image(s) don't have: {listed}. \
         Select another series, or remove those images.",
        series + 1,
        missing.len()
    );
    warn!("{message}");
    Err(InternalErrors::InvalidArgument(message))
}

/// Refuses a project with an image path that leaves its image folder
/// (absolute, a drive, `..`): a shared project - or a client's, on a
/// server - would make the job read that file, and Save Image write next
/// to it. Checked on the string, the same on every system.
pub fn check_image_paths(config: &ProjectSettings) -> Result<(), InternalErrors> {
    match config
        .images
        .list
        .0
        .keys()
        .find(|path| !is_contained_rel_path(&path.to_string_lossy()))
    {
        None => Ok(()),
        Some(path) => Err(InternalErrors::InvalidArgument(format!(
            "Cannot start: the image path \"{}\" is outside the image folder",
            path.display()
        ))),
    }
}

/// Writes a full copy of `config` as `<job_name>.evaproj` next to the run's
/// `.evadb` file. Best-effort: a snapshot failure is logged, not propagated -
/// it must never fail an otherwise-successful analysis run.
fn write_project_snapshot(config: &ProjectSettings, output_path: &Path, job_name: &str) {
    let snapshot_path = output_path.join(format!("{job_name}.{PROJECT_FILE_EXTENSIONS}"));
    let json = match serde_json::to_string_pretty(config) {
        Ok(json) => json,
        Err(e) => {
            warn!("Failed to serialize project snapshot: {e}");
            return;
        }
    };
    if let Err(e) = std::fs::write(&snapshot_path, json) {
        warn!(
            "Failed to write project snapshot {}: {e}",
            snapshot_path.display()
        );
    }
}

/// Replaces filesystem-illegal characters with `_` and trims whitespace, so a
/// user-provided job name is always safe to use as a directory/file name.
/// Returns an empty string if nothing usable remains (e.g. the input was
/// blank or made up entirely of illegal characters) - the caller treats that
/// the same as "no name given" and falls back to a random one.
fn sanitize_job_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.chars().all(|c| c == '_') {
        String::new()
    } else {
        cleaned
    }
}

/// Why a dataset step isn't allowed in a pipeline for some images only.
pub const DATASET_STEP_RESTRICTED: &str = "works on the results of all images, but its pipeline \
     only runs on some - move it to a pipeline that runs on every image";

/// Refuses an analysis with a dataset step in an enabled pipeline that runs
/// on some of the images only: it would work on the results of all of them.
fn check_dataset_steps_run_on_every_image(config: &ProjectSettings) -> Result<(), InternalErrors> {
    let restricted = |p: &&PipelineSettings| p.enabled && !p.runs_on.is_every_image();
    for pipeline in config.pipelines.iter().filter(restricted) {
        for step in pipeline.steps.iter().filter(|s| s.enabled) {
            let expanded = step_commands(
                pipeline,
                step,
                &config.modules,
                &mut ScopeCounter::default(),
            )?;
            let dataset = expanded
                .iter()
                .find(|e| matches!(e.command.category(), CommandCategory::Dataset));
            if let Some(dataset) = dataset {
                return Err(InternalErrors::InvalidArgument(format!(
                    "Pipeline \"{}\": {} {DATASET_STEP_RESTRICTED}",
                    pipeline.name,
                    dataset.command.name()
                ))
                .in_step(pipeline.id, step.id));
            }
        }
    }
    Ok(())
}

fn generate_job_from_project_settings_intenal(
    config: ProjectSettings,
    project_path: PathBuf,
    output_path: PathBuf,
    result_storage: Arc<dyn PipelineResultExporter>,
    breakpoints: &[Breakpoint],
) -> Result<JobExecutor, InternalErrors> {
    check_image_paths(&config)?;
    // The images of skipped folders stay out of the run, and those no
    // pipeline runs on: they would show up in the results as empty.
    let skipped = &config.images.skipped_folders;
    let mut only_on = restricted_pipelines(&config);
    let on_every_image = only_on.is_empty()
        || config
            .pipelines
            .iter()
            .any(|p| p.enabled && p.runs_on.is_every_image());
    let analyzed: Vec<bool> = config
        .images
        .list
        .0
        .keys()
        .enumerate()
        .map(|(i, path)| {
            let is_skipped =
                !skipped.is_empty() && skipped.contains(path.parent().unwrap_or(Path::new("")));
            !is_skipped && (on_every_image || only_on.values().any(|takes| takes[i]))
        })
        .collect();
    for takes in only_on.values_mut() {
        let mut analyzed = analyzed.iter();
        takes.retain(|_| analyzed.next() == Some(&true));
    }
    let Some(image_base_path) = config.images.root else {
        return Err(InternalErrors::InvalidArgument(
            "No image base path set".into(),
        ));
    };

    let pixel_sizes = config
        .images
        .settings
        .pixel_sizes
        .as_ref()
        .map(|data| PixelSizes {
            px_size_x: data.x,
            px_size_y: data.y,
            // 0: unknown, as the image reader's.
            px_size_z: data.z.unwrap_or(0.0),
        });

    let class_colors = config
        .classification
        .classes()
        .iter()
        .map(|c| (c.global(), c.color))
        .collect();

    // Names the measurements made inside module uses.
    let mut namer = MeasurementNamer::new(config.classification.classes());

    let mut job = JobExecutor::new(
        project_path,
        output_path,
        std::sync::Arc::unwrap_or_clone(config.images.list.0)
            .into_iter()
            .zip(analyzed)
            .filter(|(_, analyzed)| *analyzed)
            .map(|((path, entry), _)| (path, std::sync::Arc::unwrap_or_clone(entry)))
            .collect(),
        image_base_path,
        config.images.settings,
        result_storage,
        pixel_sizes,
        Arc::new(class_colors),
    );
    job.only_on = only_on;

    // If tile merged is enabled, add this command as first post process pipeline.
    // This command must run before any other object command
    if config.tile_merge.enabled {
        let mut tile_merge_pipeline = Pipeline::new(
            TILE_MERGE_PIPELINE_ID,
            CorePipelineSettings {
                start_image: ImageAddress::Scratchpad,
            },
        );
        tile_merge_pipeline.add_command(Box::new(TileMerge {
            classes_to_not_merge: config.tile_merge.classes_to_not_merge.clone(),
            connectivity: config.tile_merge.connectivity.into(),
            max_fragments_per_group: config.tile_merge.max_fragments_per_group,
        }));
        job.add_post_process_pipeline(tile_merge_pipeline);
    }

    // Now generate the pipelines from the user settings
    let mut scopes = ScopeCounter::default();
    scopes.debug = !breakpoints.is_empty();
    scopes.log_prints = true;
    // The measurement steps' IDs, with their pipeline's: unique in the run.
    let mut measurement_ids: Vec<(String, &str)> = Vec::new();
    // The images the tile pass keeps for whole-image commands: one id each.
    let mut kept_images: u32 = 0;
    for pipeline_setting in &config.pipelines {
        if !pipeline_setting.enabled {
            continue;
        }

        let mut pipeline_pre_process = Pipeline::new(
            pipeline_setting.id,
            CorePipelineSettings {
                start_image: pipeline_setting.image_source,
            },
        );

        let mut pipeline_post_process = Pipeline::new(
            pipeline_setting.id,
            CorePipelineSettings {
                start_image: ImageAddress::Scratchpad,
            },
        );

        // A pipeline without an image source must load one first.
        let mut needs_image = pipeline_setting.image_source == ImageAddress::None;
        // Each module use's last command, per phase (index in that list).
        let mut last_tile: BTreeMap<UseId, usize> = BTreeMap::new();
        let mut last_whole_image: BTreeMap<UseId, usize> = BTreeMap::new();
        // The role each command runs in - the rule the editor colours the
        // steps by (`step_roles`), over the commands in the order they run.
        let mut roles = RoleTracker::new();
        for step in pipeline_setting.steps.iter().filter(|s| s.enabled) {
            // A module runs as its commands.
            let mut expanded = step_commands(pipeline_setting, step, &config.modules, &mut scopes)?;
            name_measurements(&mut namer, pipeline_setting, step, &mut expanded, &scopes)?;
            let mut debug = if breakpoints.is_empty() {
                Vec::new()
            } else {
                commands_debug(pipeline_setting.id, step.id, &expanded, breakpoints)
            }
            .into_iter();
            for ExpandedCommand {
                step_id,
                scope,
                uses,
                command,
                script,
                ..
            } in expanded
            {
                let mut debug = debug.next().flatten();
                // A Threshold without an ID measures nothing (one a script or
                // another command runs) - no name to check.
                let unmeasured =
                    matches!(&command, PipelineCommand::Threshold(t) if t.id.is_empty());
                if let Some(name) = command.measurement_id().filter(|_| !unmeasured) {
                    measurement_ids.push((name.to_string(), pipeline_setting.name.as_str()));
                }
                let loads = loads_image(&command);
                let line = script.as_ref().map_or(0, |s| s.place.line);
                job.needs_pixel_size.extend(NeedsPixelSize::of(
                    &command,
                    pipeline_setting.id,
                    step_id,
                    line,
                ));
                let mut place = StepPlace {
                    scope,
                    role: Some(roles.run(&command)),
                    kept: None,
                    debug: None,
                    line,
                };
                match into_pipeline_step(command)? {
                    // Kept with its id: what a breakpoint targets.
                    PipelineStep::Image(algo) => match algo.execution_scope() {
                        ExecutionScope::Tile => {
                            if needs_image && !loads {
                                return Err(InternalErrors::InvalidArgument(format!(
                                    "Pipeline \"{}\" has no image source, so its first step \
                                     must load one (Load Image Channel) - \"{}\" needs an image",
                                    pipeline_setting.name,
                                    algo.name()
                                )));
                            }
                            needs_image = false;
                            pipeline_pre_process.add_step(step_id, place, algo);
                            let shows = script.as_ref().map_or(&[][..], |s| &s.after);
                            add_shows(&mut pipeline_pre_process, scope, shows);
                            // After what the script shows there, before an
                            // image a variable stands for is freed.
                            if let Some(debug) = debug.take() {
                                let index = pipeline_pre_process.debug.len() as u32;
                                pipeline_pre_process.debug.push(debug);
                                if let Some((_, place, _)) =
                                    pipeline_pre_process.commands.last_mut()
                                {
                                    place.debug = Some(index);
                                }
                            }
                            let index = pipeline_pre_process.commands.len() - 1;
                            last_tile.extend(uses.iter().map(|id| (*id, index)));
                        }
                        ExecutionScope::WholeImage => {
                            // Reads an image the tile pass drops: kept there,
                            // tile by tile, at this place.
                            if let Some(source) = algo.kept_image() {
                                if needs_image && source == KeptSource::PipelineStep {
                                    return Err(InternalErrors::InvalidArgument(format!(
                                        "Pipeline \"{}\" has no image source, so its first \
                                         step must load one (Load Image Channel) - \"{}\" \
                                         grows through the pipeline's image",
                                        pipeline_setting.name,
                                        algo.name()
                                    )));
                                }
                                let id = KeptImage(kept_images);
                                kept_images += 1;
                                pipeline_pre_process.add_step(
                                    StepId::UNASSIGNED,
                                    place,
                                    Box::new(KeepImage {
                                        id,
                                        source,
                                        command: algo.name(),
                                    }),
                                );
                                place.kept = Some(id);
                            }
                            if let Some(debug) = debug.take() {
                                place.debug = Some(pipeline_post_process.debug.len() as u32);
                                pipeline_post_process.debug.push(debug);
                            }
                            pipeline_post_process.add_step(step_id, place, algo);
                            let index = pipeline_post_process.commands.len() - 1;
                            last_whole_image.extend(uses.iter().map(|id| (*id, index)));
                        }
                    },
                    // Runs once after every image, whatever its place in the pipeline.
                    PipelineStep::Dataset(step) => job.add_dataset_step(step),
                }
                if let Some(script) = script {
                    add_frees(&mut pipeline_pre_process, scope, &script.after);
                }
            }
        }

        end_uses(
            &mut pipeline_pre_process,
            &mut pipeline_post_process,
            &last_tile,
            &last_whole_image,
            &scopes,
        );
        job.add_pre_process_pipeline(pipeline_pre_process);
        job.add_post_process_pipeline(pipeline_post_process);
    }
    check_measurement_ids(&measurement_ids)?;

    Ok(job)
}

/// Adds what a script's `show` shows after its last command.
fn add_shows(pipeline: &mut Pipeline, scope: Scope, after: &[After]) {
    for after in after {
        if let After::Show { image, line, label } = after {
            let place = StepPlace {
                scope,
                ..StepPlace::GLOBAL
            };
            let show = ShowImage {
                slot: image.slot,
                line: *line,
                label: label.clone(),
            };
            pipeline.add_step(StepId::UNASSIGNED, place, Box::new(show));
        }
    }
}

/// Frees the images a script doesn't read after its last command any more -
/// in the tile pass, where they are.
fn add_frees(pipeline: &mut Pipeline, scope: Scope, after: &[After]) {
    for after in after {
        if let After::Free(slot) = after {
            let place = StepPlace {
                scope,
                ..StepPlace::GLOBAL
            };
            pipeline.add_step(
                StepId::UNASSIGNED,
                place,
                Box::new(FreeImage { slot: *slot }),
            );
        }
    }
}

/// Refuses a run with a measurement ID that isn't valid or is used twice
/// (`names`: each with its pipeline's name) - a name starts its
/// measurements' keys. The editor reports the same while editing.
fn check_measurement_ids(names: &[(String, &str)]) -> Result<(), InternalErrors> {
    let mut seen = BTreeSet::new();
    for (name, pipeline) in names {
        if !is_valid_measurement_id(name) {
            return Err(InternalErrors::InvalidArgument(format!(
                "Pipeline \"{pipeline}\": the measurement ID \"{name}\" may only have \
                 letters, digits and _"
            )));
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(InternalErrors::InvalidArgument(format!(
                "Pipeline \"{pipeline}\": the measurement ID \"{name}\" is used more than \
                 once - each measurement step needs its own (a module used twice: make the \
                 name its parameter)"
            )));
        }
    }
    Ok(())
}

/// Adds an [`EndScope`] right after each module use's last command
/// across both phases: in the whole-image list if the use has a command
/// there (it runs after every tile command), else in the tile list - where
/// it frees the use's objects tile by tile, before they're ever merged into
/// the whole image. A use nested in another ends before the one around it.
fn end_uses(
    tile: &mut Pipeline,
    whole_image: &mut Pipeline,
    last_tile: &BTreeMap<UseId, usize>,
    last_whole_image: &BTreeMap<UseId, usize>,
    scopes: &ScopeCounter,
) {
    let in_tiles: BTreeMap<UseId, usize> = last_tile
        .iter()
        .filter(|(id, _)| !last_whole_image.contains_key(id))
        .map(|(id, index)| (*id, *index))
        .collect();
    for (pipeline, ends, phase) in [
        (tile, &in_tiles, ExecutionScope::Tile),
        (whole_image, last_whole_image, ExecutionScope::WholeImage),
    ] {
        let mut ends: Vec<(UseId, usize)> = ends.iter().map(|(id, i)| (*id, *i)).collect();
        // Back to front, so the earlier positions stay valid; at one position
        // the outer use (numbered first) first - the nested one then goes in
        // before it.
        ends.sort_by_key(|(id, index)| (std::cmp::Reverse(*index), *id));
        for (id, index) in ends {
            let Some(end) = scopes.end_of(id) else {
                continue;
            };
            pipeline.commands.insert(
                index + 1,
                (
                    StepId::UNASSIGNED,
                    StepPlace::GLOBAL,
                    Box::new(EndScope {
                        end: end.clone(),
                        phase,
                    }),
                ),
            );
        }
    }
}

/// What each of `expanded` (the commands of pipeline step `step_id`) does
/// about `breakpoints`: the places that end after it, deepest first, with
/// whether the Show is there. A place ends after its last command in the
/// order they run: the tile commands, then the whole-image ones. The Show
/// needs an image, so it is after the place's last tile command if it has
/// one. `None` for a command that ends none; dataset commands never do.
fn commands_debug(
    pipeline_id: PipelineId,
    step_id: StepId,
    expanded: &[ExpandedCommand],
    breakpoints: &[Breakpoint],
) -> Vec<Option<CommandDebug>> {
    let show = breakpoints
        .iter()
        .find(|b| b.kind == BreakKind::Show && b.place.pipeline_id == pipeline_id)
        .map(|b| &b.place);
    let phases: Vec<Option<CommandPhase>> = expanded
        .iter()
        .map(|c| {
            command_phase(&c.command)
                .ok()
                .filter(|p| *p != CommandPhase::Dataset)
        })
        .collect();
    let paths: Vec<Vec<StepId>> = expanded
        .iter()
        .map(|c| {
            let mut path = vec![step_id];
            path.extend_from_slice(&c.path);
            path
        })
        .collect();
    let mut ends = place_ends(expanded, &phases, &paths);
    if let Some(show) = show {
        for end in ends.iter_mut().flatten() {
            end.show = end.at(pipeline_id).has(show);
        }
        // Those that end with whole-image commands: the Show moves to their
        // last tile command.
        let late: Vec<(Vec<StepId>, Option<u32>)> = ends
            .iter()
            .zip(&phases)
            .filter(|(_, phase)| **phase == Some(CommandPhase::WholeImage))
            .flat_map(|(ends, _)| ends)
            .filter(|end| end.show)
            .map(|end| (end.path.clone(), end.line.as_ref().map(|l| l.line)))
            .collect();
        if !late.is_empty() {
            let in_tiles: Vec<Option<CommandPhase>> = phases
                .iter()
                .map(|p| p.filter(|p| *p == CommandPhase::Tile))
                .collect();
            let is_late = |end: &PlaceEnd| {
                late.iter().any(|(path, line)| {
                    end.path == *path && end.line.as_ref().map(|l| l.line) == *line
                })
            };
            let earlier = place_ends(expanded, &in_tiles, &paths);
            if earlier.iter().flatten().any(is_late) {
                for end in ends.iter_mut().flatten() {
                    end.show = false;
                }
                for (ends, earlier) in ends.iter_mut().zip(earlier) {
                    ends.extend(earlier.into_iter().filter(is_late).map(|end| PlaceEnd {
                        show: true,
                        show_only: true,
                        ..end
                    }));
                }
            }
        }
    }
    ends.into_iter()
        .map(|ends| (!ends.is_empty()).then_some(CommandDebug { ends }))
        .collect()
}

/// The places that end after each of `expanded`, deepest first. `phases`:
/// when each runs (`None`: it ends nothing).
fn place_ends(
    expanded: &[ExpandedCommand],
    phases: &[Option<CommandPhase>],
    paths: &[Vec<StepId>],
) -> Vec<Vec<PlaceEnd>> {
    let mut ends = line_ends(expanded, phases, paths);
    let mut order: Vec<usize> = (0..expanded.len())
        .filter(|i| phases[*i].is_some())
        .collect();
    order.sort_by_key(|i| (phases[*i], *i));
    for (n, i) in order.iter().enumerate() {
        let path = &paths[*i];
        // A step ends here when no command that runs later is inside it.
        for len in (1..=path.len()).rev() {
            let prefix = &path[..len];
            if !order[n + 1..].iter().any(|k| paths[*k].starts_with(prefix)) {
                ends[*i].push(PlaceEnd::step(prefix.to_vec(), false));
            }
        }
    }
    ends
}

/// Per command of `expanded` the lines of its script that end after it,
/// deepest first: the line that called it, then the lines whose function
/// calls are over.
fn line_ends(
    expanded: &[ExpandedCommand],
    phases: &[Option<CommandPhase>],
    paths: &[Vec<StepId>],
) -> Vec<Vec<PlaceEnd>> {
    let mut ends: Vec<Vec<PlaceEnd>> = expanded.iter().map(|_| Vec::new()).collect();
    // Each call of a script and the command its line ends after: of those
    // that belong to the call (a module has several) the one that runs last.
    let mut calls: Vec<(usize, &ScriptOrigin)> = Vec::new();
    for (i, command) in expanded.iter().enumerate() {
        let Some(origin) = command.script.as_deref().filter(|s| s.is_call) else {
            continue;
        };
        let at = (0..=i)
            .rev()
            .take_while(|k| {
                *k == i
                    || expanded[*k]
                        .script
                        .as_deref()
                        .is_some_and(|s| Arc::ptr_eq(&s.place, &origin.place))
            })
            .filter(|k| phases[*k].is_some())
            .max_by_key(|k| (phases[*k], *k));
        calls.extend(at.map(|at| (at, origin)));
    }
    // In the order they run.
    calls.sort_by_key(|(at, _)| (phases[*at], *at));
    // The lines that end, per script: a breakpoint on another line acts at
    // the next of these, after the last one at that.
    let mut lines: BTreeMap<&[StepId], BTreeSet<u32>> = BTreeMap::new();
    for (at, origin) in &calls {
        let of_script = lines.entry(paths[*at].as_slice()).or_default();
        of_script.insert(origin.place.line);
        of_script.extend(origin.place.frames.iter().map(|f| f.line));
    }
    for (n, (at, origin)) in calls.iter().enumerate() {
        let path = &paths[*at];
        let of_script = &lines[path.as_slice()];
        let frames = &origin.place.frames;
        for level in (0..=frames.len()).rev() {
            let line = match frames.get(level) {
                None => origin.place.line,
                Some(frame) => {
                    // Over when no later call is made in it.
                    let goes_on = calls[n + 1..].iter().any(|(later, o)| {
                        paths[*later] == *path
                            && o.place.frames.get(level).map(|f| f.call) == Some(frame.call)
                    });
                    if goes_on {
                        break;
                    }
                    frame.line
                }
            };
            let after = of_script.range(..line).next_back().copied().unwrap_or(0);
            let until = if of_script.last() == Some(&line) {
                u32::MAX
            } else {
                line
            };
            ends[*at].push(PlaceEnd {
                path: path.clone(),
                line: Some(LineEnd {
                    line,
                    lines: (after, until),
                    level,
                    function: match level.checked_sub(1) {
                        None => "<script>".to_string(),
                        Some(outer) => frames[outer].function.to_string(),
                    },
                    variables: origin.variables.get(level).cloned().unwrap_or_default(),
                }),
                show: false,
                show_only: false,
            });
        }
    }
    ends
}

/// The commands `step` runs, with their scopes (see [`expand_step`]) - a
/// module's error says which pipeline and step it is.
fn step_commands(
    pipeline: &PipelineSettings,
    step: &PipelineStepSettings,
    definitions: &[ModuleDefinition],
    scopes: &mut ScopeCounter,
) -> Result<Vec<ExpandedCommand>, InternalErrors> {
    expand_step(step, definitions, scopes).map_err(|e| {
        InternalErrors::InvalidArgument(format!(
            "Pipeline \"{}\", step {}: {e}",
            pipeline.name, step.id
        ))
        .in_step(pipeline.id, step.id)
    })
}

/// Names the measurements `expanded` (pipeline step `step`) makes inside
/// module uses and points the settings picking them there.
fn name_measurements(
    namer: &mut MeasurementNamer,
    pipeline: &PipelineSettings,
    step: &PipelineStepSettings,
    expanded: &mut [ExpandedCommand],
    scopes: &ScopeCounter,
) -> Result<(), InternalErrors> {
    namer
        .name_step(pipeline.id, step.id, expanded, scopes)
        .map_err(|e| {
            InternalErrors::InvalidArgument(format!(
                "Pipeline \"{}\", step {}: {e}",
                pipeline.name, step.id
            ))
        })
}

/// The enabled dataset steps of `config`'s enabled pipelines, in pipeline
/// and step order. Image steps aren't built here.
pub(crate) fn dataset_steps_from_project_settings(
    config: &ProjectSettings,
) -> Result<Vec<Box<dyn DatasetAlgorithm>>, InternalErrors> {
    let mut steps = Vec::new();
    // Dataset steps have no scope: they only use project classes.
    let mut scopes = ScopeCounter::default();
    let mut namer = MeasurementNamer::new(config.classification.classes());
    for pipeline in config.pipelines.iter().filter(|p| p.enabled) {
        for step in pipeline.steps.iter().filter(|s| s.enabled) {
            let mut expanded = step_commands(pipeline, step, &config.modules, &mut scopes)?;
            name_measurements(&mut namer, pipeline, step, &mut expanded, &scopes)?;
            for ExpandedCommand { command, .. } in expanded {
                if !matches!(command.category(), CommandCategory::Dataset) {
                    continue;
                }
                if let PipelineStep::Dataset(step) = into_pipeline_step(command)? {
                    steps.push(step);
                }
            }
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
    use evanalyzer_cfg::settings::images_settings::PixelSizeSettings;
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_command_settings::BlurSettings;
    use evanalyzer_cfg::settings::pipeline_settings::{PipelineSettings, PipelineStepSettings};

    fn blur_step(enabled: bool) -> PipelineStepSettings {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::Blur(BlurSettings::default()),
            ),
            note: String::new(),
        }
    }

    fn pipeline(id: u32, enabled: bool, steps: Vec<PipelineStepSettings>) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(id),
            name: "".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled,
            steps,
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    fn project_with(root: Option<PathBuf>, pipelines: Vec<PipelineSettings>) -> ProjectSettings {
        let mut project = ProjectSettings::default();
        project.images.root = root;
        project.pipelines = pipelines;
        project
    }

    // ---- pipelines reading channels the images don't have ----

    /// An image with the series `keys` (empty = not read yet).
    fn image_with_series(
        name: &str,
        keys: &[i32],
    ) -> evanalyzer_cfg::settings::images_settings::ImageEntry {
        evanalyzer_cfg::settings::images_settings::ImageEntry {
            rel_path: PathBuf::from(name),
            series: keys.iter().map(|k| (*k, Default::default())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_series_comes_from_the_project_then_the_image_then_its_first_one() {
        let mut image = image_with_series("a.vsi", &[0, 1, 2]);
        image.selected_series = 1;
        assert_eq!(active_series(&image, None), 1, "the image's own");
        assert_eq!(active_series(&image, Some(2)), 2, "the project's wins");
        assert_eq!(
            active_series(&image, Some(7)),
            7,
            "even one the image lacks - check_series refuses that"
        );

        let mut stale = image_with_series("b.vsi", &[3, 4]);
        stale.selected_series = 0;
        assert_eq!(active_series(&stale, None), 3, "its first series");
        let mut unread = image_with_series("c.vsi", &[]);
        unread.selected_series = 5;
        assert_eq!(active_series(&unread, None), 5, "series not read yet");
    }

    /// An image path leaving the image folder refuses the start - also of
    /// a preview, before anything is read.
    #[test]
    fn an_image_path_outside_the_image_folder_refuses_the_start() {
        let project_with_image = |path: &str| {
            let mut project = project_with(Some(PathBuf::from("/data/images")), Vec::new());
            Arc::make_mut(&mut project.images.list.0)
                .insert(PathBuf::from(path), Arc::new(image_with_series(path, &[])));
            project
        };
        for inside in ["a.tif", "plate 1/A01.tif"] {
            assert!(
                check_image_paths(&project_with_image(inside)).is_ok(),
                "{inside}"
            );
        }
        for outside in [
            "/etc/passwd",
            "../other/a.tif",
            r"..\other\a.tif",
            "C:/a.tif",
        ] {
            let project = project_with_image(outside);
            let error = check_image_paths(&project).unwrap_err().to_string();
            assert!(error.contains("outside the image folder"), "{error}");

            let dir = tempfile::tempdir().unwrap();
            let job = generate_preview_job_from_project_settings(project, dir.path().to_path_buf());
            assert!(job.is_err(), "{outside}: the preview doesn't start");
        }
    }

    #[test]
    fn project_files_without_a_project_wide_series_still_load() {
        let settings: evanalyzer_cfg::settings::images_settings::GlobalImageSettings =
            serde_json::from_str(r#"{"channels":{}}"#).unwrap();
        assert_eq!(settings.selected_series, None);
    }

    #[test]
    fn a_project_wide_series_some_images_lack_refuses_the_start() {
        let mut project = ProjectSettings::default();
        for (name, keys) in [
            ("a.vsi", &[0, 1][..]),
            ("b.vsi", &[0][..]),
            ("c.vsi", &[][..]),
        ] {
            Arc::make_mut(&mut project.images.list.0)
                .insert(PathBuf::from(name), Arc::new(image_with_series(name, keys)));
        }
        assert!(check_series(&project).is_ok(), "no project-wide series");

        project.images.settings.selected_series = Some(0);
        assert!(check_series(&project).is_ok(), "all have series 1");

        project.images.settings.selected_series = Some(1);
        let error = check_series(&project).unwrap_err().to_string();
        assert!(error.contains("series 2 is selected"), "{error}");
        assert!(error.contains("b.vsi (series 1)"), "{error}");
        assert!(!error.contains("a.vsi"), "{error}");
        assert!(!error.contains("c.vsi"), "not read yet: {error}");
    }

    /// An image whose selected series has the given channels (empty = no
    /// channel information stored).
    fn image(
        name: &str,
        channels: &[i32],
    ) -> evanalyzer_cfg::settings::images_settings::ImageEntry {
        use evanalyzer_cfg::settings::images_settings::{
            ChannelSettings, ImageEntry, SeriesSettings,
        };
        let series = SeriesSettings {
            channels: channels
                .iter()
                .map(|&c| {
                    (
                        c,
                        ChannelSettings {
                            name: format!("C{c}"),
                            emission_wave_length: None,
                            visible: None,
                            histogram: None,
                        },
                    )
                })
                .collect(),
            ..Default::default()
        };
        ImageEntry {
            review: Default::default(),
            rel_path: PathBuf::from(name),
            file_size: 0,
            selected_series: 0,
            series: std::collections::BTreeMap::from([(0, series)]),
        }
    }

    fn named(id: u32, name: &str, source: ImageAddress, enabled: bool) -> PipelineSettings {
        PipelineSettings {
            name: name.into(),
            image_source: source,
            ..pipeline(id, enabled, vec![blur_step(true)])
        }
    }

    fn project_with_images(
        pipelines: Vec<PipelineSettings>,
        images: Vec<evanalyzer_cfg::settings::images_settings::ImageEntry>,
    ) -> ProjectSettings {
        let mut project = project_with(None, pipelines);
        for img in images {
            std::sync::Arc::make_mut(&mut project.images.list.0)
                .insert(img.rel_path.clone(), std::sync::Arc::new(img));
        }
        project
    }

    #[test]
    fn a_pipeline_reading_a_missing_channel_is_refused_with_a_clear_message() {
        let project = project_with_images(
            vec![named(1, "Spots", ImageAddress::Channel(2), true)],
            vec![image("a.tif", &[0, 1, 2]), image("b.tif", &[0, 1])],
        );
        let err = check_pipeline_channels(&project).unwrap_err();
        let InternalErrors::InvalidArgument(message) = err else {
            panic!("expected InvalidArgument");
        };
        assert!(
            message.contains("pipeline 'Spots' reads channel 2"),
            "{message}"
        );
        assert!(message.contains("b.tif (channels 0, 1)"), "{message}");
        assert!(!message.contains("a.tif"), "a.tif has channel 2: {message}");
    }

    #[test]
    fn only_enabled_channel_pipelines_against_known_channels_are_checked() {
        use evanalyzer_cfg::core_types::MemoryId;
        let project = project_with_images(
            vec![
                named(1, "Off", ImageAddress::Channel(5), false),
                named(2, "Scratch", ImageAddress::Scratchpad, true),
                named(
                    3,
                    "Memory",
                    ImageAddress::Memory(MemoryId::PipelineContext(1)),
                    true,
                ),
                named(4, "Fine", ImageAddress::Channel(0), true),
            ],
            vec![image("a.tif", &[0]), image("unknown.tif", &[])],
        );
        assert!(check_pipeline_channels(&project).is_ok());
    }

    fn load_channel_step(channel: u32) -> PipelineStepSettings {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::LoadChannel(
                    evanalyzer_cfg::settings::pipeline_command_settings::LoadChannelSettings {
                        channel: evanalyzer_cfg::core_types::ImageChannelIdx(channel),
                        projection: evanalyzer_cfg::settings::pipeline_command_settings::MathLoadChannelChannelZProjectionSettings::Auto,
                        z_index: 0,
                    },
                ),
            ),
            note: String::new(),
        }
    }

    #[test]
    fn a_pipelines_classes_are_its_enabled_steps_and_its_modules_project_classes() {
        use evanalyzer_cfg::core_types::ObjectClass;
        use evanalyzer_cfg::settings::pipeline_command_settings::TransformObjectsSettings;
        let transform = |input: ObjectClass, output: u32, enabled: bool| PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::TransformObjects(TransformObjectsSettings {
                    input_class: input,
                    output_class: ObjectClass::Global(output),
                    ..Default::default()
                }),
            ),
            note: String::new(),
        };
        let mut pipeline = named(1, "Cells", ImageAddress::Channel(0), true);
        pipeline.steps = vec![
            transform(ObjectClass::Global(1), 10, true),
            transform(ObjectClass::Global(3), 11, false),
            module_step("INNER"),
        ];
        let mut inner = module("INNER", vec![transform(ObjectClass::Local(1), 12, true)]);
        inner.steps[0].id = evanalyzer_cfg::core_types::StepId(1);
        inner.classes = vec![evanalyzer_cfg::settings::classification_settings::Class {
            id: 1,
            ..Default::default()
        }];
        assert_eq!(
            pipeline_classes(&pipeline, &[inner]),
            BTreeSet::from([1, 10, 12].map(ObjectClass::Global)),
            "disabled steps and the module's own class left out"
        );
    }

    #[test]
    fn the_channels_a_pipeline_reads_include_its_load_steps_also_in_modules() {
        let mut pipeline = named(1, "Cells", ImageAddress::Channel(0), true);
        pipeline.steps = vec![load_channel_step(3), module_step("LOADS")];
        let modules = [module("LOADS", vec![load_channel_step(5)])];
        assert_eq!(
            pipeline_channels(&pipeline, &modules),
            BTreeSet::from([0, 3, 5])
        );
    }

    #[test]
    fn the_channels_a_pipeline_reads_include_spotnets_reference_channel() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            AiSegmentationSpotnetSpotReferenceSettings as Reference, SpotnetSettings,
        };
        let spotnet = |reference| PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::Spotnet(SpotnetSettings {
                    reference,
                    ..Default::default()
                }),
            ),
            note: String::new(),
        };
        let mut pipeline = named(1, "Spots", ImageAddress::Channel(0), true);
        pipeline.steps = vec![
            spotnet(Reference::None),
            spotnet(Reference::Channel {
                channel: evanalyzer_cfg::core_types::ImageChannelIdx(3),
            }),
        ];
        assert_eq!(pipeline_channels(&pipeline, &[]), BTreeSet::from([0, 3]));
    }

    #[test]
    fn a_load_step_in_a_module_reading_a_missing_channel_is_refused() {
        let mut pipeline = named(1, "Cells", ImageAddress::None, true);
        pipeline.steps = vec![module_step("LOADS")];
        let mut project = project_with_images(
            vec![pipeline],
            vec![image("a.tif", &[0, 1]), image("b.tif", &[0, 1, 2])],
        );
        project
            .modules
            .push(module("LOADS", vec![load_channel_step(2)]));
        let message = check_pipeline_channels(&project).unwrap_err().to_string();
        assert!(
            message.contains("pipeline 'Cells' reads channel 2"),
            "{message}"
        );
        assert!(message.contains("a.tif (channels 0, 1)"), "{message}");
    }

    #[test]
    fn a_pipeline_without_an_image_source_must_load_one_first() {
        let image_root = tempfile::tempdir().unwrap();
        let project_dir = tempfile::tempdir().unwrap();
        let mut pipeline = named(1, "Cells", ImageAddress::None, true);
        pipeline.steps = vec![blur_step(true), load_channel_step(0)];
        let project = project_with(Some(image_root.path().to_path_buf()), vec![pipeline]);
        let Err(error) =
            generate_preview_job_from_project_settings(project.clone(), project_dir.path().into())
        else {
            panic!("a blur without an image must be refused");
        };
        let error = error.to_string();
        assert!(
            error.contains("has no image source") && error.contains("\"Blur\" needs an image"),
            "{error}"
        );

        let mut fine = project;
        fine.pipelines[0].steps = vec![load_channel_step(0), blur_step(true)];
        assert!(
            generate_preview_job_from_project_settings(fine, project_dir.path().into()).is_ok()
        );
    }

    #[test]
    fn many_affected_images_are_summarized() {
        let images = (0..8)
            .map(|i| image(&format!("img{i}.tif"), &[0]))
            .collect();
        let project = project_with_images(
            vec![named(1, "Red", ImageAddress::Channel(1), true)],
            images,
        );
        let InternalErrors::InvalidArgument(message) =
            check_pipeline_channels(&project).unwrap_err()
        else {
            panic!("expected InvalidArgument");
        };
        assert!(message.contains("8 image(s)"), "{message}");
        assert!(message.contains("and 3 more"), "{message}");
    }

    #[test]
    fn a_refused_analysis_leaves_no_results_folder_behind() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with_images(
            vec![named(1, "Spots", ImageAddress::Channel(3), true)],
            vec![image("a.tif", &[0])],
        );
        project.images.root = Some(image_root.path().to_path_buf());

        assert!(
            generate_analyze_job_from_project_settings(
                project.clone(),
                project_dir.path().to_path_buf(),
                None
            )
            .is_err()
        );
        assert!(!project_dir.path().join("results").exists());
        assert!(
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .is_err(),
            "the preview is refused as well"
        );
    }

    #[test]
    fn missing_image_root_is_rejected_with_invalid_argument() {
        let dir = tempfile::tempdir().unwrap();
        let project = project_with(None, vec![]);

        let err = generate_preview_job_from_project_settings(project, dir.path().to_path_buf())
            .err()
            .expect("no image root must be an error");

        assert!(matches!(err, InternalErrors::InvalidArgument(_)));
    }

    #[test]
    fn preview_job_creates_the_results_preview_directory_and_forwards_paths() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(Some(image_root.path().to_path_buf()), vec![]);

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .expect("valid config with an image root must succeed");

        let expected_output = project_dir.path().join("results").join("preview");
        assert!(
            expected_output.is_dir(),
            "preview output directory must be created on disk"
        );
        assert_eq!(job.output_path, expected_output);
        assert_eq!(job.project_path, project_dir.path());
        assert_eq!(job.image_base_path, image_root.path());
        assert!(job.pipelines_pre_process.is_empty());
    }

    #[test]
    fn disabled_pipelines_are_skipped_entirely() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![
                pipeline(1, false, vec![blur_step(true)]),
                pipeline(2, true, vec![blur_step(true)]),
            ],
        );

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        assert_eq!(
            job.pipelines_pre_process.len(),
            1,
            "only the enabled pipeline must be added"
        );
        assert!(job.pipelines_pre_process.contains_key(&PipelineId(2)));
        assert!(!job.pipelines_pre_process.contains_key(&PipelineId(1)));
    }

    #[test]
    fn disabled_steps_within_an_enabled_pipeline_are_skipped() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(
                1,
                true,
                vec![blur_step(true), blur_step(false), blur_step(true)],
            )],
        );

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        let built = job
            .pipelines_pre_process
            .get(&PipelineId(1))
            .expect("pipeline 1 must exist");
        assert_eq!(
            built.commands.len(),
            2,
            "only the two enabled steps must become commands"
        );
    }

    #[test]
    fn pixel_size_override_is_forwarded_when_set() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(Some(image_root.path().to_path_buf()), vec![]);
        project.images.settings.pixel_sizes = Some(PixelSizeSettings {
            x: 1.5,
            y: 2.5,
            z: Some(3.5),
        });

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        let sizes = job
            .override_pixel_sizes
            .expect("pixel size override must be forwarded");
        assert_eq!(sizes.px_size_x, 1.5);
        assert_eq!(sizes.px_size_y, 2.5);
        assert_eq!(sizes.px_size_z, 3.5);
    }

    #[test]
    fn pixel_size_override_is_none_when_unset() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(Some(image_root.path().to_path_buf()), vec![]);

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        assert!(job.override_pixel_sizes.is_none());
    }

    #[test]
    fn analyze_job_creates_a_timestamped_results_database() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![blur_step(true)])],
        );

        let job = generate_analyze_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            None,
        )
        .expect("valid config with an image root must succeed");

        assert_eq!(job.pipelines_pre_process.len(), 1);
        assert!(
            job.output_path
                .starts_with(project_dir.path().join("results")),
            "the analyze job's output directory must live under <project>/results"
        );
        assert!(job.output_path.is_dir());

        let db_files: Vec<_> = std::fs::read_dir(&job.output_path)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path().extension().and_then(|s| s.to_str())
                    == Some(evanalyzer_cfg::RESULTS_FILE_EXTENSION)
            })
            .collect();
        assert_eq!(db_files.len(), 1, "exactly one .evadb file must be created");
    }

    /// An intermediate class isn't a result: not among the file's classes,
    /// and an object only in it isn't written.
    #[test]
    fn analyze_job_leaves_the_intermediate_classes_out_of_the_results() {
        use crate::object::{Object, ObjectInit};
        use crate::pipeline::pipeline_cache::GlobalPipelineCache;
        use evanalyzer_cfg::core_types::ObjectId;

        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![blur_step(true)])],
        );
        for (id, results) in [(7, ClassResults::Objects), (8, ClassResults::Intermediate)] {
            project.classification.classes_mut().push(Class {
                id,
                color: 0,
                name: format!("c{id}"),
                notes: String::new(),
                results,
            });
        }
        let job = generate_analyze_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            None,
        )
        .unwrap();
        let mut cache = GlobalPipelineCache {
            image_rel_path: PathBuf::from("a.tif"),
            ..Default::default()
        };
        cache.image_meta.nr_of_bits = 8;
        for (id, class) in [(1u128, 7u32), (2, 8)] {
            cache.object_cache.insert(
                ObjectId(id),
                Object::new(ObjectInit {
                    id: ObjectId(id),
                    object_class: [ObjectClass::Global(class)].into(),
                    area: 1,
                    bbox: [0, 0, 1, 1],
                    ..Default::default()
                }),
            );
        }
        job.result_storage.export(&cache).unwrap();

        let db = std::fs::read_dir(&job.output_path)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().and_then(|s| s.to_str()) == Some(RESULTS_FILE_EXTENSION))
            .unwrap();
        let conn = crate::storage::duckdb::shared_connection(&db).unwrap();
        let classes: Vec<i64> = conn
            .prepare("SELECT class_id FROM classes ORDER BY class_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(classes, [0, 7]);
        let objects: i64 = conn
            .query_row("SELECT count(*) FROM objects", [], |r| r.get(0))
            .unwrap();
        assert_eq!(objects, 1);
    }

    #[test]
    fn analyze_job_writes_a_project_snapshot_beside_the_database_stamped_with_the_app_version() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![blur_step(true)])],
        );

        let job = generate_analyze_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            Some("snapshot_run".to_string()),
        )
        .unwrap();

        let snapshot_path = job.output_path.join("snapshot_run.evaproj");
        let content = std::fs::read_to_string(&snapshot_path)
            .unwrap_or_else(|e| panic!("expected a snapshot at {snapshot_path:?}: {e}"));
        let restored: ProjectSettings = serde_json::from_str(&content)
            .expect("the snapshot must deserialize back into ProjectSettings");

        assert_eq!(restored.meta.app_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            restored.pipelines.len(),
            1,
            "the snapshot must carry the pipelines this run actually used"
        );
    }

    #[test]
    fn analyze_job_uses_the_provided_job_name_for_the_output_folder_and_database() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(Some(image_root.path().to_path_buf()), vec![]);

        let job = generate_analyze_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            Some("dose_response_1".to_string()),
        )
        .unwrap();

        let folder_name = job
            .output_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            folder_name.ends_with("__dose_response_1"),
            "the timestamp prefix must still be kept alongside the custom name, got {folder_name}"
        );
        assert!(job.output_path.join("dose_response_1.evadb").is_file());
    }

    #[test]
    fn analyze_job_sanitizes_a_job_name_with_path_separators() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(Some(image_root.path().to_path_buf()), vec![]);

        let job = generate_analyze_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            Some("../../etc/passwd".to_string()),
        )
        .unwrap();

        // Must stay a single path segment directly under <project>/results,
        // never escape it via the sanitized name.
        assert_eq!(
            job.output_path.parent().unwrap(),
            project_dir.path().join("results")
        );
    }

    #[test]
    fn analyze_job_falls_back_to_a_random_name_for_blank_or_illegal_only_input() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();

        for blank in ["", "   ", "///"] {
            let project = project_with(Some(image_root.path().to_path_buf()), vec![]);
            let job = generate_analyze_job_from_project_settings(
                project,
                project_dir.path().to_path_buf(),
                Some(blank.to_string()),
            )
            .unwrap();
            let folder_name = job
                .output_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            assert!(
                !folder_name.ends_with("__"),
                "blank/illegal-only input {blank:?} must fall back to a random name, got {folder_name}"
            );
        }
    }

    #[test]
    fn sanitize_job_name_replaces_illegal_characters_and_trims() {
        assert_eq!(sanitize_job_name("well A1/rep 2"), "well A1_rep 2");
        assert_eq!(sanitize_job_name("  padded  "), "padded");
        assert_eq!(sanitize_job_name("///"), "");
        assert_eq!(sanitize_job_name(""), "");
    }

    // ---- dataset steps ----

    fn tracker_step(enabled: bool) -> PipelineStepSettings {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(PipelineCommand::TrackNearestNeighbor(
                evanalyzer_cfg::settings::pipeline_command_settings::TrackNearestNeighborSettings::default(
                ),
            )),
            note: String::new(),
        }
    }

    fn project_with_dataset_steps(root: PathBuf) -> ProjectSettings {
        project_with(
            Some(root),
            vec![
                pipeline(
                    1,
                    true,
                    vec![blur_step(true), tracker_step(true), tracker_step(false)],
                ),
                pipeline(2, false, vec![tracker_step(true)]),
            ],
        )
    }

    fn module_step(key: &str) -> PipelineStepSettings {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(4),
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Module(
                evanalyzer_cfg::settings::modules::ModuleInstance {
                    key: key.into(),
                    values: Default::default(),
                },
            ),
            note: String::new(),
        }
    }

    #[test]
    fn a_module_runs_as_its_commands() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![module_step("TWO_BLURS")])],
        );
        project
            .modules
            .push(evanalyzer_cfg::settings::modules::ModuleDefinition {
                key: "TWO_BLURS".into(),
                meta: Default::default(),
                classes: vec![],
                steps: vec![blur_step(true), blur_step(true)],
                parameters: vec![],
                origin: None,
            });

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().into()).unwrap();

        let commands = &job.pipelines_pre_process[&PipelineId(1)].commands;
        assert_eq!(
            command_names(&job.pipelines_pre_process[&PipelineId(1)]),
            ["Blur", "Blur", "End Scope"],
            "the module's two blurs, then its scope ends"
        );
        assert_eq!(
            commands[1].0,
            evanalyzer_cfg::core_types::StepId(4),
            "a breakpoint on the module stops after it"
        );
    }

    #[test]
    fn a_preview_with_breakpoints_knows_where_each_step_ends() {
        use evanalyzer_cfg::core_types::{BreakPlace, StepId};
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![module_step("TWO_BLURS")])],
        );
        let blur = |id| PipelineStepSettings {
            id: StepId(id),
            ..blur_step(true)
        };
        project
            .modules
            .push(evanalyzer_cfg::settings::modules::ModuleDefinition {
                key: "TWO_BLURS".into(),
                meta: Default::default(),
                classes: vec![],
                steps: vec![blur(1), blur(2)],
                parameters: vec![],
                origin: None,
            });
        let module_id = StepId(4);
        let show = Breakpoint {
            place: BreakPlace::step(PipelineId(1), vec![module_id, StepId(1)]),
            kind: BreakKind::Show,
        };

        let (job, _) = generate_preview_job_with_breakpoints(
            project.clone(),
            project_dir.path().into(),
            std::slice::from_ref(&show),
        )
        .unwrap();
        assert_eq!(job.breakpoints, [show]);
        let pipeline = &job.pipelines_pre_process[&PipelineId(1)];
        let ends: Vec<Vec<(Vec<StepId>, bool)>> = pipeline
            .commands
            .iter()
            .map(|(_, place, _)| {
                place
                    .debug
                    .map(|i| {
                        let ends = &pipeline.debug[i as usize].ends;
                        assert!(ends.iter().all(|e| e.line.is_none()));
                        ends.iter().map(|e| (e.path.clone(), e.show)).collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(
            ends,
            [
                vec![(vec![module_id, StepId(1)], true)],
                vec![
                    (vec![module_id, StepId(2)], false),
                    (vec![module_id], false)
                ],
                vec![],
            ],
            "the inner steps, then the module after its last one; End Scope ends nothing"
        );

        // Without breakpoints the commands carry nothing, as in an analysis.
        let (job, _) =
            generate_preview_job_from_project_settings(project, project_dir.path().into()).unwrap();
        let pipeline = &job.pipelines_pre_process[&PipelineId(1)];
        assert!(pipeline.debug.is_empty());
        assert!(pipeline.commands.iter().all(|(_, p, _)| p.debug.is_none()));
    }

    fn command_names(pipeline: &Pipeline) -> Vec<&'static str> {
        pipeline.commands.iter().map(|(_, _, c)| c.name()).collect()
    }

    fn module(key: &str, steps: Vec<PipelineStepSettings>) -> ModuleDefinition {
        ModuleDefinition {
            key: key.into(),
            meta: Default::default(),
            classes: vec![],
            steps,
            parameters: vec![],
            origin: None,
        }
    }

    fn classify_step() -> PipelineStepSettings {
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(9),
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::ClassifyObjects(Default::default()),
            ),
            note: String::new(),
        }
    }

    /// The tile and whole-image command names of pipeline 1 of `project`.
    fn phases(project: ProjectSettings) -> (Vec<&'static str>, Vec<&'static str>) {
        let project_dir = tempfile::tempdir().unwrap();
        let (job, _) =
            generate_preview_job_from_project_settings(project, project_dir.path().into()).unwrap();
        (
            command_names(&job.pipelines_pre_process[&PipelineId(1)]),
            command_names(&job.pipelines_post_process[&PipelineId(1)]),
        )
    }

    /// Each built step carries the role it runs in: Morphological on the
    /// image before the threshold, on the mask after it - a disabled step
    /// doesn't count, a utility step is looked past.
    #[test]
    fn each_step_runs_in_its_role() {
        use evanalyzer_cfg::settings::pipeline_settings::StepContent;
        let step = |id: u32, key: &str, enabled: bool| PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(id),
            enabled,
            content: StepContent::Command(PipelineCommand::default_for_key(key).unwrap()),
            note: String::new(),
        };
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(
                1,
                true,
                vec![
                    step(1, "morphological_command", true),
                    step(2, "threshold", true),
                    step(3, "save_image", true),
                    step(4, "morphological_command", true),
                    step(5, "threshold", false),
                    step(6, "connected_components", true),
                ],
            )],
        );
        let project_dir = tempfile::tempdir().unwrap();
        let (job, _) =
            generate_preview_job_from_project_settings(project, project_dir.path().into()).unwrap();
        let roles: Vec<_> = job.pipelines_pre_process[&PipelineId(1)]
            .commands
            .iter()
            .map(|(_, place, _)| place.role)
            .collect();
        assert_eq!(
            roles,
            [
                Some(CommandCategory::Preprocess),
                Some(CommandCategory::Segment),
                Some(CommandCategory::Utility),
                Some(CommandCategory::InstanceSegmentation),
                Some(CommandCategory::InstanceSegmentation),
            ]
        );
    }

    /// Grow Regions on the pipeline's image (the default) or a memory slot
    /// runs after every tile command: the tile pass keeps that image at the
    /// step's place, under an id only this step reads. On a channel nothing
    /// is kept.
    #[test]
    fn the_tile_pass_keeps_the_image_grow_regions_reads() {
        use evanalyzer_cfg::core_types::{ImageChannelIdx, MemoryId};
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            GrowRegionsSettings, ObjectGrowRegionsGrowChannelSettings as Source,
        };
        use evanalyzer_cfg::settings::pipeline_settings::StepContent;
        let grow = |id: u32, growth_channel: Source| PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(id),
            enabled: true,
            content: StepContent::Command(PipelineCommand::GrowRegions(GrowRegionsSettings {
                growth_channel,
                ..Default::default()
            })),
            note: String::new(),
        };
        assert_eq!(Source::default(), Source::PipelineStep);
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(
                1,
                true,
                vec![
                    blur_step(true),
                    grow(2, Source::PipelineStep),
                    blur_step(true),
                    grow(4, Source::ImageChannel(ImageChannelIdx(0))),
                    grow(5, Source::Memory(MemoryId::ProjectCache(1))),
                ],
            )],
        );
        let project_dir = tempfile::tempdir().unwrap();
        let (job, _) =
            generate_preview_job_from_project_settings(project, project_dir.path().into()).unwrap();
        let tiles = &job.pipelines_pre_process[&PipelineId(1)];
        let whole_image = &job.pipelines_post_process[&PipelineId(1)];
        assert_eq!(
            command_names(tiles),
            ["Blur", "Keep Image", "Blur", "Keep Image"]
        );
        assert!(
            tiles
                .commands
                .iter()
                .all(|(_, place, _)| place.kept.is_none())
        );
        let kept: Vec<_> = whole_image
            .commands
            .iter()
            .map(|(_, place, _)| place.kept)
            .collect();
        assert_eq!(
            kept,
            [Some(KeptImage(0)), None, Some(KeptImage(1))],
            "{:?}",
            command_names(whole_image)
        );
    }

    #[test]
    fn grow_regions_on_the_pipelines_image_needs_an_image_source() {
        use evanalyzer_cfg::settings::pipeline_settings::StepContent;
        let image_root = tempfile::tempdir().unwrap();
        let project_dir = tempfile::tempdir().unwrap();
        let mut pipeline = named(1, "Spots", ImageAddress::None, true);
        pipeline.steps = vec![PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(1),
            enabled: true,
            content: StepContent::Command(
                PipelineCommand::default_for_key("grow_regions").unwrap(),
            ),
            note: String::new(),
        }];
        let project = project_with(Some(image_root.path().to_path_buf()), vec![pipeline]);
        let Err(error) =
            generate_preview_job_from_project_settings(project, project_dir.path().into())
        else {
            panic!("growing through a pipeline without an image must be refused");
        };
        let error = error.to_string();
        assert!(
            error.contains("has no image source") && error.contains("\"Grow Regions\""),
            "{error}"
        );
    }

    #[test]
    fn a_modules_scope_ends_after_its_last_command_across_both_phases() {
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(
                1,
                true,
                vec![
                    module_step("BLUR_CLASSIFY"),
                    blur_step(true),
                    classify_step(),
                ],
            )],
        );
        project.modules.push(module(
            "BLUR_CLASSIFY",
            vec![blur_step(true), classify_step()],
        ));

        let (tiles, whole_image) = phases(project);
        // The blur after the module is a tile command, but the module's last
        // command (Classify) runs in the whole-image phase - it ends there.
        assert_eq!(tiles, ["Blur", "Blur"]);
        assert_eq!(
            whole_image,
            ["Classify Objects", "End Scope", "Classify Objects"]
        );
    }

    #[test]
    fn a_nested_module_ends_before_the_module_around_it() {
        let image_root = tempfile::tempdir().unwrap();
        let mut project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![module_step("OUTER")])],
        );
        project.modules.push(module(
            "OUTER",
            vec![
                PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId(1),
                    ..module_step("INNER")
                },
                classify_step(),
            ],
        ));
        project.modules.push(module("INNER", vec![classify_step()]));

        let (_, whole_image) = phases(project);
        assert_eq!(
            whole_image,
            [
                "Classify Objects",
                "End Scope",
                "Classify Objects",
                "End Scope"
            ]
        );
    }

    #[test]
    fn a_pipeline_without_modules_gets_no_scope_end() {
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![blur_step(true), classify_step()])],
        );
        let (tiles, whole_image) = phases(project);
        assert_eq!(tiles, ["Blur"]);
        assert_eq!(whole_image, ["Classify Objects"]);
    }

    #[test]
    fn a_module_the_project_doesnt_define_is_refused_with_a_clear_error() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(
                1,
                true,
                vec![blur_step(true), module_step("MISSING")],
            )],
        );

        let err = generate_preview_job_from_project_settings(project, project_dir.path().into())
            .err()
            .expect("refused")
            .to_string();
        assert!(
            err.contains("Pipeline") && err.contains("step 4") && err.contains("MISSING"),
            "{err}"
        );
    }

    #[test]
    fn an_analysis_leaves_out_the_images_right_in_a_skipped_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project_with(Some(dir.path().to_path_buf()), vec![]);
        for path in ["top.tif", "A/a.tif", "A/sub/s.tif", "B/b.tif"] {
            let image = evanalyzer_cfg::settings::images_settings::ImageEntry {
                rel_path: PathBuf::from(path),
                ..Default::default()
            };
            std::sync::Arc::make_mut(&mut project.images.list.0)
                .insert(image.rel_path.clone(), std::sync::Arc::new(image));
        }
        project.images.skipped_folders = [PathBuf::from("A")].into_iter().collect();

        let job = generate_job_from_project_settings_intenal(
            project.clone(),
            dir.path().to_path_buf(),
            dir.path().to_path_buf(),
            Arc::new(MemoryExporter::default()),
            &[],
        )
        .unwrap();
        let analysed: Vec<_> = job
            .images
            .keys()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(
            analysed,
            ["top.tif", "A/sub/s.tif", "B/b.tif"],
            "not its subfolders"
        );

        // A preview may look at any image.
        let (preview, _) =
            generate_preview_job_from_project_settings(project, dir.path().to_path_buf()).unwrap();
        assert_eq!(preview.images.len(), 4);
    }

    fn only_on(groups: &[&str]) -> evanalyzer_cfg::settings::pipeline_settings::RunsOn {
        evanalyzer_cfg::settings::pipeline_settings::RunsOn::Groups(
            groups.iter().map(|g| g.to_string()).collect(),
        )
    }

    /// Images no pipeline runs on stay out; the rest keep which pipelines
    /// are theirs. A skipped folder shifts the indices.
    #[test]
    fn pipelines_for_some_groups_get_their_images_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project_with_images(
            vec![
                pipeline(1, true, vec![blur_step(true)]),
                pipeline(2, true, vec![blur_step(true)]),
            ],
            [
                "A/control_00.tif",
                "x.tif",
                "control_01.tif",
                "sample_01.tif",
                "control_02.tif",
            ]
            .map(|name| image(name, &[0]))
            .to_vec(),
        );
        project.images.root = Some(dir.path().to_path_buf());
        project.images.skipped_folders = [PathBuf::from("A")].into_iter().collect();
        project.pipelines[0].runs_on = only_on(&["control"]);
        project.pipelines[1].runs_on = only_on(&["sample"]);
        let job = |project: &ProjectSettings| {
            generate_job_from_project_settings_intenal(
                project.clone(),
                dir.path().to_path_buf(),
                dir.path().to_path_buf(),
                Arc::new(MemoryExporter::default()),
                &[],
            )
            .unwrap()
        };
        let two_groups = job(&project);
        let images: Vec<_> = two_groups.images.keys().collect();
        assert_eq!(
            images,
            ["control_01.tif", "sample_01.tif", "control_02.tif"]
                .map(PathBuf::from)
                .iter()
                .collect::<Vec<_>>()
        );
        assert_eq!(two_groups.only_on[&PipelineId(1)], [true, false, true]);
        assert_eq!(two_groups.only_on[&PipelineId(2)], [false, true, false]);

        project.pipelines[1].runs_on = Default::default();
        let with_every_image = job(&project);
        assert_eq!(with_every_image.images.len(), 4);
        assert_eq!(with_every_image.only_on.len(), 1);
    }

    #[test]
    fn a_pipelines_channels_are_checked_on_its_images_only() {
        let mut project = project_with_images(
            vec![named(1, "Spots", ImageAddress::Channel(1), true)],
            vec![
                image("control_01.tif", &[0]),
                image("sample_01.tif", &[0, 1]),
            ],
        );
        assert!(check_pipeline_channels(&project).is_err());
        project.pipelines[0].runs_on = only_on(&["sample"]);
        assert!(check_pipeline_channels(&project).is_ok());
    }

    #[test]
    fn a_dataset_step_in_a_pipeline_for_some_images_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project_with_dataset_steps(dir.path().to_path_buf());
        project.pipelines[0].runs_on = only_on(&["control"]);
        let result = generate_analyze_job_from_project_settings(
            project,
            dir.path().to_path_buf(),
            Some("run".into()),
        );
        let error = result.err().expect("refused").to_string();
        assert!(error.contains(DATASET_STEP_RESTRICTED), "{error}");
        assert!(!dir.path().join("results").exists(), "nothing left behind");
    }

    #[test]
    fn dataset_steps_are_collected_apart_from_the_image_pipelines() {
        let dir = tempfile::tempdir().unwrap();
        let project = project_with_dataset_steps(dir.path().to_path_buf());

        let job = generate_job_from_project_settings_intenal(
            project.clone(),
            dir.path().to_path_buf(),
            dir.path().to_path_buf(),
            Arc::new(MemoryExporter {
                out_objects: Arc::new(Mutex::new(Vec::new())),
                ..Default::default()
            }),
            &[],
        )
        .unwrap();

        assert_eq!(
            job.dataset_steps.len(),
            1,
            "enabled ones of enabled pipelines"
        );
        assert_eq!(
            job.pipelines_pre_process[&PipelineId(1)].commands.len(),
            1,
            "blur"
        );
        assert_eq!(
            dataset_steps_from_project_settings(&project).unwrap().len(),
            1
        );
    }

    #[test]
    fn each_command_keeps_the_id_of_its_project_step() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let mut steps = vec![blur_step(true), blur_step(false), blur_step(true)];
        for (i, step) in steps.iter_mut().enumerate() {
            step.id = evanalyzer_cfg::core_types::StepId(i as u32 + 1);
        }
        let ids = [steps[0].id, steps[2].id];
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, steps)],
        );

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        let built: Vec<_> = job.pipelines_pre_process[&PipelineId(1)]
            .commands
            .iter()
            .map(|(id, _, _)| *id)
            .collect();
        assert_eq!(
            built, ids,
            "what a breakpoint targets, whatever the position"
        );
    }

    /// Two measurement steps with the same ID can't run: their values would
    /// mix in the results.
    #[test]
    fn a_job_with_two_measurement_steps_of_one_id_is_refused() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let pearson = || {
            let mut command =
                PipelineCommand::default_for_key("measure_image_colocalization").unwrap();
            *command.measurement_id_mut().unwrap() = "coloc".into();
            PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(command),
                note: String::new(),
            }
        };
        let project = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![pearson(), pearson()])],
        );
        let Err(err) =
            generate_preview_job_from_project_settings(project, project_dir.path().into())
        else {
            panic!("refused");
        };
        assert!(
            err.to_string().contains("\"coloc\" is used more than once"),
            "{err}"
        );
    }

    #[test]
    fn a_run_with_a_measurement_id_used_twice_or_not_valid_is_refused() {
        let named = |names: &[&str]| -> Vec<(String, &'static str)> {
            names.iter().map(|n| (n.to_string(), "Nuclei")).collect()
        };
        assert!(check_measurement_ids(&named(&["pearson_01", "texture_01"])).is_ok());
        let twice = check_measurement_ids(&named(&["pearson_01", "PEARSON_01"]))
            .unwrap_err()
            .to_string();
        assert!(
            twice.contains("\"PEARSON_01\" is used more than once"),
            "{twice}"
        );
        let bad = check_measurement_ids(&named(&["coloc nuclei"]))
            .unwrap_err()
            .to_string();
        assert!(bad.contains("only have letters, digits and _"), "{bad}");
        assert!(check_measurement_ids(&named(&[""])).is_err(), "no ID");
    }

    #[test]
    fn a_preview_runs_no_dataset_steps() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let project = project_with_dataset_steps(image_root.path().to_path_buf());

        let (job, _out_objects) =
            generate_preview_job_from_project_settings(project, project_dir.path().to_path_buf())
                .unwrap();

        assert!(job.dataset_steps.is_empty());
    }

    /// An earlier analysis `results/<date>__base/` with three objects, its
    /// settings snapshot and one more file. Returns its database.
    fn earlier_analysis(project_dir: &Path) -> PathBuf {
        use crate::object::{Object, ObjectInit};
        use crate::pipeline::pipeline_cache::GlobalPipelineCache;
        use evanalyzer_cfg::core_types::ObjectId;

        let dir = project_dir.join("results").join("20260101T000000Z__base");
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join(format!("base.{RESULTS_FILE_EXTENSION}"));
        let exporter = DuckDbExporter::new(&db, Default::default(), &Default::default()).unwrap();
        let mut cache = GlobalPipelineCache {
            image_rel_path: PathBuf::from("a.tif"),
            ..Default::default()
        };
        cache.image_meta.nr_of_bits = 8;
        for id in 1..=3u128 {
            cache.object_cache.insert(
                ObjectId(id),
                Object::new(ObjectInit {
                    id: ObjectId(id),
                    object_class: [evanalyzer_cfg::core_types::ObjectClass::Global(1)].into(),
                    area: 1,
                    bbox: [0, 0, 1, 1],
                    ..Default::default()
                }),
            );
        }
        exporter.export(&cache).unwrap();
        exporter.finish_run(&Ok(())).unwrap();
        drop(exporter);
        std::fs::write(dir.join(format!("base.{PROJECT_FILE_EXTENSIONS}")), "{}").unwrap();
        std::fs::write(dir.join("notes.txt"), "kept").unwrap();
        db
    }

    fn run_status(db: &Path) -> String {
        crate::storage::duckdb::shared_connection(db)
            .unwrap()
            .query_row("SELECT status FROM run", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_dataset_only_run_works_on_a_renamed_copy_of_the_earlier_results() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let base_db = earlier_analysis(project_dir.path());
        let project = project_with_dataset_steps(image_root.path().to_path_buf());

        let mut job = generate_dataset_job_from_project_settings(
            project,
            project_dir.path().to_path_buf(),
            Some("tracked".into()),
            &base_db,
        )
        .unwrap();
        assert!(job.skip_image_phase);
        assert_eq!(job.dataset_steps.len(), 1, "the project's tracker");

        // The tracker can't run yet - record what a dataset step sees instead.
        let seen = Arc::new(Mutex::new(Vec::new()));
        job.dataset_steps = vec![Box::new(crate::dataset::test_support::RecordingStep {
            seen: seen.clone(),
            fail: false,
        })];
        let copy = job.output_path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        job.run(1, tx, Arc::new(std::sync::atomic::AtomicBool::new(false)))
            .unwrap();

        assert_eq!(*seen.lock().unwrap(), [3], "the earlier analysis's objects");
        let started = rx.into_iter().find_map(|e| match e {
            crate::ProgressEvent::Started { total } => Some(total),
            _ => None,
        });
        assert_eq!(started, Some(0), "no image analysed");

        let name = copy.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.ends_with("__tracked") && name != "20260101T000000Z__tracked");
        let new_db = copy.join(format!("tracked.{RESULTS_FILE_EXTENSION}"));
        assert_eq!(run_status(&new_db), "finished");
        assert!(
            copy.join(format!("tracked.{PROJECT_FILE_EXTENSIONS}"))
                .is_file()
        );
        assert_eq!(
            std::fs::read_to_string(copy.join(format!("tracked.base.{PROJECT_FILE_EXTENSIONS}")))
                .unwrap(),
            "{}",
            "the earlier run's settings"
        );
        assert!(copy.join("notes.txt").is_file());
        assert!(base_db.is_file(), "the earlier analysis is untouched");
        assert_eq!(run_status(&base_db), "finished");
    }

    #[test]
    fn a_dataset_only_run_is_refused_before_anything_is_created() {
        let project_dir = tempfile::tempdir().unwrap();
        let image_root = tempfile::tempdir().unwrap();
        let base_db = earlier_analysis(project_dir.path());
        let results = project_dir.path().join("results");
        let runs = || std::fs::read_dir(&results).unwrap().count();
        let start = |project: ProjectSettings, base: &Path| {
            generate_dataset_job_from_project_settings(
                project,
                project_dir.path().to_path_buf(),
                None,
                base,
            )
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
        };

        let no_dataset_steps = project_with(
            Some(image_root.path().to_path_buf()),
            vec![pipeline(1, true, vec![blur_step(true)])],
        );
        assert!(start(no_dataset_steps, &base_db).contains("no enabled dataset steps"));

        let project = project_with_dataset_steps(image_root.path().to_path_buf());
        let elsewhere = image_root
            .path()
            .join(format!("other.{RESULTS_FILE_EXTENSION}"));
        std::fs::write(&elsewhere, "").unwrap();
        assert!(start(project.clone(), &elsewhere).contains("isn't one of this project's results"));
        let missing = results
            .join("x")
            .join(format!("x.{RESULTS_FILE_EXTENSION}"));
        assert!(start(project, &missing).contains("doesn't exist"));

        assert_eq!(runs(), 1, "only the earlier analysis");
    }

    /// A module written by hand into the project file - local
    /// classes, a module parameter bound to an inner setting, an instance with
    /// its value - loads like a saved project and runs: the objects the module
    /// extracts internally (`L1`) leave it reclassified into the project class
    /// the instance chose.
    #[test]
    fn a_hand_written_module_loads_and_runs() {
        use evanalyzer_cfg::core_types::{ObjectClass, SegmentationClass};
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ClassifyObjectsSettings, ExtractClassMappingSettings, ExtractObjectsSettings,
            ObjectClassifyObjectsClassifyMatchHandlingSettings, ThresholdEntrySettings,
            ThresholdSettings,
        };
        use serde_json::json;
        let command = |command: PipelineCommand| serde_json::to_value(command).unwrap();
        let threshold = command(PipelineCommand::Threshold(ThresholdSettings {
            id: String::new(),
            thresholds: vec![ThresholdEntrySettings {
                segmentation_class: SegmentationClass(1),
                ..Default::default()
            }],
        }));
        let components = command(PipelineCommand::ConnectedComponents(Default::default()));
        let extract = command(PipelineCommand::ExtractObjects(ExtractObjectsSettings {
            class_mapping: vec![ExtractClassMappingSettings {
                segmentation_class: SegmentationClass(1),
                object_class: ObjectClass::Local(1),
            }],
            ..Default::default()
        }));
        let reclassify = command(PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
            input_classes: vec![ObjectClass::Local(1)],
            match_handling: ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch,
            output_class: ObjectClass::Global(5),
            ..Default::default()
        }));

        let mut project = project_with(
            Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests"))),
            vec![],
        );
        let image = evanalyzer_cfg::settings::images_settings::ImageEntry {
            rel_path: PathBuf::from("multi-channel-4D-series.ome.tif"),
            series: std::collections::BTreeMap::from([(0, Default::default())]),
            ..Default::default()
        };
        std::sync::Arc::make_mut(&mut project.images.list.0)
            .insert(image.rel_path.clone(), std::sync::Arc::new(image));
        let mut raw = serde_json::to_value(&project).unwrap();
        raw["schemaVersion"] = json!(evanalyzer_cfg::CURRENT_PROJECT_SCHEMA_VERSION);
        // Written by hand: no step ids in the pipeline, the module's steps
        // numbered because the binding names them.
        raw["pipelines"] = json!([{
            "id": 1, "name": "Cells", "imageSource": {"channel": 0}, "enabled": true,
            "steps": [
                {"enabled": true, "command": threshold},
                {"enabled": true, "command": components},
                {"enabled": true, "module": {"key": "CELLS", "values": {"cell_class": 7}}}
            ]
        }]);
        raw["modules"] = json!([{
            "key": "CELLS",
            "meta": serde_json::to_value(evanalyzer_cfg::settings::meta_data::MetaData::default()).unwrap(),
            "classes": [{"id": 1, "color": "#FF0000", "name": "Candidates", "notes": ""}],
            "steps": [
                {"id": 1, "enabled": true, "command": extract},
                {"id": 2, "enabled": true, "command": reclassify}
            ],
            "parameters": [{
                "key": "cell_class", "label": "Cell class", "default": 5,
                "bindings": [{"step": 2, "param": "output_class"}]
            }]
        }]);

        let loaded =
            evanalyzer_cfg::load_project_settings(raw).expect("the hand-written project loads");
        let project_dir = tempfile::tempdir().unwrap();
        let (job, out_objects) =
            generate_preview_job_from_project_settings(loaded, project_dir.path().into()).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        job.run(1, tx, Arc::new(std::sync::atomic::AtomicBool::new(false)))
            .unwrap();

        let objects = out_objects.objects.lock().unwrap();
        assert!(!objects.is_empty(), "the fixture image has objects");
        for object in objects.iter() {
            assert_eq!(
                object.object_class,
                std::collections::BTreeSet::from([ObjectClass::Global(7)]),
                "reclassified into the instance's class, nothing local left"
            );
        }
    }

    /// An outer module hands its own classes into a module nested in
    /// it: the inner one moves the outer one's L1 objects into a class of
    /// its own, then into the outer one's L2 - which survive the inner one's
    /// end and leave the outer one reclassified into the project class.
    #[test]
    fn an_outer_modules_classes_go_into_a_nested_module_and_back() {
        use evanalyzer_cfg::core_types::{ObjectClass, SegmentationClass};
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ClassifyObjectsSettings, ExtractClassMappingSettings, ExtractObjectsSettings,
            ObjectClassifyObjectsClassifyMatchHandlingSettings, ThresholdEntrySettings,
            ThresholdSettings,
        };
        use serde_json::json;
        let command = |command: PipelineCommand| serde_json::to_value(command).unwrap();
        let reclassify = |from: ObjectClass, to: ObjectClass| {
            command(PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                input_classes: vec![from],
                match_handling:
                    ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch,
                output_class: to,
                ..Default::default()
            }))
        };
        let threshold = command(PipelineCommand::Threshold(ThresholdSettings {
            id: String::new(),
            thresholds: vec![ThresholdEntrySettings {
                segmentation_class: SegmentationClass(1),
                ..Default::default()
            }],
        }));
        let components = command(PipelineCommand::ConnectedComponents(Default::default()));
        let extract = command(PipelineCommand::ExtractObjects(ExtractObjectsSettings {
            class_mapping: vec![ExtractClassMappingSettings {
                segmentation_class: SegmentationClass(1),
                object_class: ObjectClass::Local(1),
            }],
            ..Default::default()
        }));

        let mut project = project_with(
            Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests"))),
            vec![],
        );
        let image = evanalyzer_cfg::settings::images_settings::ImageEntry {
            rel_path: PathBuf::from("multi-channel-4D-series.ome.tif"),
            series: std::collections::BTreeMap::from([(0, Default::default())]),
            ..Default::default()
        };
        std::sync::Arc::make_mut(&mut project.images.list.0)
            .insert(image.rel_path.clone(), std::sync::Arc::new(image));
        let mut raw = serde_json::to_value(&project).unwrap();
        raw["schemaVersion"] = json!(evanalyzer_cfg::CURRENT_PROJECT_SCHEMA_VERSION);
        let meta =
            serde_json::to_value(evanalyzer_cfg::settings::meta_data::MetaData::default()).unwrap();
        raw["pipelines"] = json!([{
            "id": 1, "name": "Cells", "imageSource": {"channel": 0}, "enabled": true,
            "steps": [
                {"enabled": true, "command": threshold},
                {"enabled": true, "command": components},
                {"enabled": true, "module": {"key": "OUTER", "values": {"cell_class": 7}}}
            ]
        }]);
        raw["modules"] = json!([
            {
                "key": "OUTER", "meta": meta,
                "classes": [
                    {"id": 1, "color": "#FF0000", "name": "Candidates", "notes": ""},
                    {"id": 2, "color": "#00FF00", "name": "Kept", "notes": ""}
                ],
                "steps": [
                    {"id": 1, "enabled": true, "command": extract},
                    {"id": 2, "enabled": true, "module": {"key": "PASS_THROUGH"}},
                    {"id": 3, "enabled": true,
                     "command": reclassify(ObjectClass::Local(2), ObjectClass::Global(5))}
                ],
                "parameters": [
                    {"key": "from", "label": "From", "default": "L1",
                     "bindings": [{"step": 2, "param": "from"}]},
                    {"key": "to", "label": "To", "default": "L2",
                     "bindings": [{"step": 2, "param": "to"}]},
                    {"key": "cell_class", "label": "Cell class", "default": 5,
                     "bindings": [{"step": 3, "param": "output_class"}]}
                ]
            },
            {
                "key": "PASS_THROUGH", "meta": meta,
                "classes": [{"id": 1, "color": "#0000FF", "name": "Between", "notes": ""}],
                "steps": [
                    {"id": 1, "enabled": true,
                     "command": reclassify(ObjectClass::Global(5), ObjectClass::Local(1))},
                    {"id": 2, "enabled": true,
                     "command": reclassify(ObjectClass::Local(1), ObjectClass::Global(6))}
                ],
                "parameters": [
                    {"key": "from", "label": "From", "default": 5,
                     "bindings": [{"step": 1, "param": "input_classes"}]},
                    {"key": "to", "label": "To", "default": 6,
                     "bindings": [{"step": 2, "param": "output_class"}]}
                ]
            }
        ]);

        let loaded =
            evanalyzer_cfg::load_project_settings(raw).expect("the hand-written project loads");
        let project_dir = tempfile::tempdir().unwrap();
        let (job, out_objects) =
            generate_preview_job_from_project_settings(loaded, project_dir.path().into()).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        job.run(1, tx, Arc::new(std::sync::atomic::AtomicBool::new(false)))
            .unwrap();

        let objects = out_objects.objects.lock().unwrap();
        assert!(
            !objects.is_empty(),
            "the objects survive the nested module's end"
        );
        for object in objects.iter() {
            assert_eq!(
                object.object_class,
                std::collections::BTreeSet::from([ObjectClass::Global(7)]),
                "through the nested module and back, nothing local left"
            );
        }
    }

    /// Only an existing results database in a run folder of the
    /// project's `results` folder can be the basis of a run.
    #[test]
    fn a_base_results_database_must_be_one_of_the_projects_results() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        let refused = |db: &Path| {
            checked_base_results_dir(&project, db)
                .unwrap_err()
                .to_string()
        };
        std::fs::create_dir_all(&project).unwrap();
        let ext = RESULTS_FILE_EXTENSION;

        let e = refused(&project.join("notes.txt"));
        assert!(e.contains("not a results database"), "{e}");
        let e = refused(&project.join(format!("missing.{ext}")));
        assert!(e.contains("it doesn't exist"), "{e}");

        let outside = dir.path().join(format!("other.{ext}"));
        std::fs::write(&outside, b"").unwrap();
        let e = refused(&outside);
        assert!(e.contains("the project has no results"), "{e}");

        let run = project.join("results").join("run 1");
        std::fs::create_dir_all(&run).unwrap();
        let e = refused(&outside);
        assert!(e.contains("it isn't one of this project's results"), "{e}");
        // Directly in `results` (not in a run's folder): refused too.
        let loose = project.join("results").join(format!("loose.{ext}"));
        std::fs::write(&loose, b"").unwrap();
        let e = refused(&loose);
        assert!(e.contains("it isn't one of this project's results"), "{e}");

        let db = run.join(format!("run 1.{ext}"));
        std::fs::write(&db, b"").unwrap();
        assert_eq!(
            checked_base_results_dir(&project, &db).unwrap(),
            run.canonicalize().unwrap()
        );
    }
}

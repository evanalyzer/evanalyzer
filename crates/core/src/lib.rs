//! # evanalyzer_core
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

#![allow(dead_code)]

pub mod ai_devices;
pub mod ai_learning;
mod algos;
mod dataset;
mod image;
pub mod image_groups;
mod job;
pub mod memory;
mod object;
mod pipeline;
mod storage;
mod utils;

#[cfg(test)]
mod tests;

/// The library's tests count the RAM in use (see `tests::whole_image_ram`).
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: tests::counting_allocator::CountingAllocator =
    tests::counting_allocator::CountingAllocator;

// System resource sizing (parallelism, reader pool size) based on available RAM
pub use crate::ai_devices::gpus;
/// What an AI step's model file is - for its card in the step settings.
pub use crate::algos::ai_segmentation::model_file;
pub use crate::algos::libs::linear_filters::resize_nearest;
pub use crate::algos::script::script_convert;
pub use crate::algos::script::script_debug::{DebugSession, DebugStep, Paused, PausedVariable};
pub use crate::algos::script::script_executor::script_works;
pub use crate::algos::script::script_outline;
pub use crate::algos::script::script_recorder::Work;
pub use crate::job::job_generator::{check_image_paths, random_job_name};
pub use crate::memory::analysis::{MAX_TILE_SIZE, estimate_ram_budget, recommended_parallelism};
pub use crate::memory::cpu_ram_diagnostics;
pub use crate::object::shape::{StoredObjectShape, stored_object_shape};
pub use crate::pipeline::pipeline_context::ShownImage;
pub use crate::storage::duckdb::shared_connection as open_results_database;
pub use crate::storage::duckdb::{
    RESULTS_SCHEMA_VERSION, ResultsConnection, add_review_columns, reject_newer_results,
};
pub use crate::storage::evaignore::mark_folder_ignored;
pub use crate::storage::mask_codec::{decode_mask, encode_mask, for_each_mask_run};
pub use evanalyzer_nn::GpuInfo;

// Image reader
pub use crate::image::ChannelInfo;
pub use crate::image::F32Gray;
pub use crate::image::F32Rgb;
pub use crate::image::ImageChannel;
pub use crate::image::ImageContainer;
pub use crate::image::ImageInfo;
pub use crate::image::ImageMeta;
pub use crate::image::ImageReader;
pub use crate::image::ImageTypeMarker;
pub use crate::image::ManagedImage;
pub use crate::image::Point2d;
pub use crate::image::PyramidInfo;
pub use crate::image::ReadMode;
pub use crate::image::supported_image_formats;
pub use crate::image::{
    DeviceInfo, ElectronMicroscopyInfo, EnvironmentInfo, ExperimenterInfo, FilterInfo,
    LightSourceInfo,
};
pub use crate::image::{Image, ImageSize};
pub use evanalyzer_cfg::core_types::ImageDimensionality;
pub use evanalyzer_cfg::core_types::ImagePlane;
pub use evanalyzer_cfg::core_types::ImageTile;
pub use evanalyzer_cfg::core_types::ZProjection;

// Object
pub use crate::ai_learning::utils::{bbox_overlaps_tile, tile_grid};
pub use crate::object::Intensity;
pub use crate::object::Object;
pub use crate::object::ObjectClasses;
pub use crate::object::ObjectInit;
pub use crate::object::Track;
pub use crate::object::annotation_plane::ObjectMetricSettingsExt;
pub use crate::object::intensities::{ChannelTile, IntensityAccumulator, MaskIntensities};
pub use crate::object::regions::{measure_on_planes, ring_of};
pub use crate::pipeline::pipeline_cache::{AnalysedPlane, GlobalPipelineCache};
pub use crate::pipeline::pipeline_cache::{channel_pixel_slice, sample_channel_pixel};
pub use crate::pipeline::step_roles::{RoleTracker, run_commands, step_roles, tracker_after};

// Job execution
pub use crate::algos::rgb_to_hsv;
pub use crate::algos::{
    CommandPhase, ParamDecl, ParamKind, ScriptFunctionDoc, ScriptProblem, ScriptType, ScriptValue,
    apply_command_param, command_classes, command_local_classes, command_parameters, command_phase,
    declared_script_params, module_functions, script_functions, script_keyword_name,
    script_problems, script_problems_with, script_setting, script_type_members,
};
pub use crate::job::algos_from_config::{into_algorithm, into_pipeline_step};
/// Docs of the script language's built-ins (for the script editor).
pub use evanalyzer_script::{BUILTIN_DOCS, BuiltinDoc};

/// What `command` measures (its `ImageAlgorithm::measurement_outputs`) -
/// none for a step that doesn't measure, nor for a dataset step (its values
/// come after every image: no image step can use them). A step of another
/// category may measure too (Subtract Reference Channel: its factor and
/// shift). The settings become the step for it: a plain copy, nothing is
/// loaded.
pub fn measurement_outputs(
    command: &evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
) -> Vec<evanalyzer_cfg::core_types::MeasurementInfo> {
    use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
    if *command.category() == CommandCategory::Dataset {
        return Vec::new();
    }
    into_algorithm(command.clone())
        .map(|step| step.measurement_outputs())
        .unwrap_or_default()
}
pub use crate::job::job_executor::JobExecutor;
pub use crate::job::job_executor::PreviewTileSettings;
pub use crate::job::job_executor::ProgressEvent;
pub use crate::job::job_generator::DATASET_STEP_RESTRICTED;
pub use crate::job::job_generator::active_series;
pub use crate::job::job_generator::check_pipeline_channels;
pub use crate::job::job_generator::generate_analyze_job_from_project_settings;
pub use crate::job::job_generator::generate_dataset_job_from_project_settings;
pub use crate::job::job_generator::pipeline_channels;
pub use crate::job::job_generator::pipeline_classes;
pub use crate::job::job_generator::{
    PreviewOutput, generate_preview_job_from_project_settings,
    generate_preview_job_with_breakpoints,
};
pub use crate::job::measurement_names::{
    MeasurementNamer, UseMeasurement, measurement_names, use_reference,
};
pub use crate::job::modules::{
    ExpandedCommand, ScopeCounter, ScriptOrigin, UseEnd, UseId, UseNaming, expand_step,
    module_parameters, module_steps_with_values, own_numbers, pipeline_memory_slots, renumbered,
    set_module_parameter, value_from_text,
};
pub use crate::job::pipeline_step::PipelineStep;
pub use crate::storage::duckdb::DuckDbExporter;
pub use crate::storage::file::CsvExporter;
pub use crate::storage::memory::MemoryExporter;
pub use crate::storage::{ChannelSummary, ImageSummary, PipelineResultExporter};

// Dataset
pub use crate::dataset::DatasetAlgorithm;
pub use crate::dataset::DatasetContext;
/// A track's MSD over lag as Measure Track Motion fits it (Results' MSD plot).
pub use crate::dataset::libs::track_motion::{TrackPoint as MotionPoint, msd_curve};
pub use crate::dataset::{
    MeasureTrackMotion, MergeSplitAmount, TrackKalman, TrackLap, TrackNearestNeighbor, TrackOverlap,
};
pub use crate::storage::stored_object::{ObjectFilter, StoredObject, TrackAssignment};
pub use crate::storage::{DatasetStore, DatasetValue, DatasetValueAbout};

// AI classifier training
pub use crate::ai_learning::model::SavedClassifier;
pub use crate::ai_learning::model::{
    load_from_file as load_classifier_from_file, save_to_file as save_classifier_to_file,
};
pub use crate::ai_learning::training::deep_learning::{
    DeepLearningClasses, DeepLearningModel, DeepLearningTrainingJob, TrainedModel, TrainedNetwork,
};
pub use crate::ai_learning::training::object::ObjectTrainingJob;
pub use crate::ai_learning::training::pixel::PixelTrainingJob;
pub use crate::ai_learning::training_job::TrainingImage;

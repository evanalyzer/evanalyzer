//! # storage
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    pipeline::pipeline_cache::GlobalPipelineCache,
    storage::stored_object::{ObjectFilter, StoredObject, TrackAssignment},
};
use evanalyzer_cfg::core_types::{InternalErrors, MeasurementInfo, ObjectClass};
pub mod duckdb;
pub mod evaignore;
pub mod file;
pub mod mask_codec;
pub mod memory;
pub mod stored_object;

/// A channel of an analysed image, as [`ImageSummary::channels`] lists it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChannelSummary<'a> {
    /// Its index, from 0 - as the results number the intensities (`ch0`).
    pub channel: u32,
    /// `None`: the image has no name for it.
    pub name: Option<&'a str>,
    /// `None`: unknown.
    pub emission_wavelength_nm: Option<f64>,
}

/// What an analysed image was, as [`PipelineResultExporter::finalize_image`]
/// records it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ImageSummary<'a> {
    pub width: u32,
    pub height: u32,
    /// The image's own sizes.
    pub nr_c_stacks: u32,
    pub nr_z_stacks: u32,
    pub nr_t_stacks: u32,
    /// The image's channels as the results number them - a colour image is
    /// one.
    pub channels: &'a [ChannelSummary<'a>],
    /// The time points and z-planes the run analysed of it (every time
    /// point × every z-plane) - also those where nothing was found, so the
    /// results tell an empty plane from one never analysed.
    pub t_stacks_analyzed: &'a [i32],
    pub z_stacks_analyzed: &'a [i32],
    /// Seconds between two time points: the project's frame interval, else
    /// the image's own (its metadata); `None` unknown.
    pub frame_interval_s: Option<f64>,
    /// Why "Exclude Image" excluded the image (`None`: it isn't) - it is
    /// written disabled, with this reason.
    pub excluded: Option<&'a str>,
    /// The user's note, marker and left out from the project, copied into
    /// the results (`None`: none).
    pub review: Option<&'a evanalyzer_cfg::settings::images_settings::ImageReview>,
}

pub trait PipelineResultExporter: Send + Sync {
    fn export(&self, cache: &GlobalPipelineCache) -> Result<(), InternalErrors>;

    /// The exported objects for dataset steps to read - `None` for storage
    /// that can't be read back (e.g. a CSV file). Default `None`.
    fn dataset_store(&self) -> Option<&dyn DatasetStore> {
        None
    }

    /// Called once per image, after every tile/plane `export()` call for that
    /// image has completed, so an image that produced zero objects is still
    /// recorded somewhere — otherwise it leaves no trace at all (an exporter
    /// backed by a per-object table has nothing to insert a row *into* when
    /// there are no objects). Default no-op: only exporters that keep a
    /// separate per-image summary (e.g. `DuckDbExporter`'s `images` table)
    /// need to override this.
    fn finalize_image(
        &self,
        _image_rel_path: &std::path::Path,
        _summary: &ImageSummary,
        _error: Option<&str>,
    ) -> Result<(), InternalErrors> {
        Ok(())
    }

    /// Called once before a run analyses several images (`images`, on
    /// `threads` workers) - a storage may then write them in groups instead
    /// of one by one; [`Self::finish_run`] ends the run. Not called for one
    /// image, a dataset-steps-only run or a writer used outside a run.
    /// Default no-op.
    fn begin_run(&self, _images: usize, _threads: usize) {}

    /// Called once after the run's images, before its dataset steps: writes
    /// what a storage still keeps of them (see [`Self::begin_run`]). An
    /// error names images whose results couldn't be written - though they
    /// were reported done. Default no-op.
    fn end_images(&self) -> Result<(), InternalErrors> {
        Ok(())
    }

    /// Called once when the run is over, with how it ended - so storage can
    /// tell a complete run from a cancelled, failed or interrupted one
    /// (a crash or a killed process never gets here). Default no-op.
    fn finish_run(&self, _outcome: &Result<(), InternalErrors>) -> Result<(), InternalErrors> {
        Ok(())
    }

    /// RAM the storage itself may use while the run writes into it - kept
    /// out of the image cache's budget. Default 0.
    fn reserved_memory_bytes(&self) -> u64 {
        0
    }
}

/// The analysed objects, as dataset steps read them - typed, so steps don't
/// depend on the storage's table layout and can be tested in memory.
pub trait DatasetStore: Send + Sync {
    /// The objects matching `filter`, ordered by image, frame and object id.
    fn get_objects(&self, filter: &ObjectFilter) -> Result<Vec<StoredObject>, InternalErrors>;

    /// The images that have objects of `class`, sorted - for a step that
    /// works image by image instead of reading every object at once.
    fn image_rel_paths(&self, class: ObjectClass) -> Result<Vec<String>, InternalErrors>;

    /// Sets the track and parent tracks of each listed object. Objects not
    /// listed keep theirs.
    fn set_track_ids(&self, tracks: &[TrackAssignment]) -> Result<(), InternalErrors>;

    /// The highest track id of the objects that don't carry `class` - `0`
    /// if none is tracked - so a step tracking `class` can number its
    /// tracks after theirs without reading every object.
    fn max_track_id_except(&self, class: ObjectClass) -> Result<u64, InternalErrors>;

    /// The values of the dataset step with ID `step` (each about a track or
    /// an image's plane), described by `infos` - the step's earlier values
    /// (of a run before) are replaced: its tracks may have changed.
    fn write_measurements(
        &self,
        step: &str,
        infos: &[MeasurementInfo],
        values: &[DatasetValue],
    ) -> Result<(), InternalErrors>;
}

/// A value a dataset step measured (see [`DatasetStore::write_measurements`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DatasetValue {
    pub image_rel_path: String,
    pub z_stack: i32,
    /// A track's first time point; an image value's own.
    pub t_stack: i32,
    pub about: DatasetValueAbout,
    /// Which of the step's measurements: an index into its `infos`.
    pub info: usize,
    /// Not a number (NaN): stored as NULL.
    pub value: f64,
}

/// What a [`DatasetValue`] is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DatasetValueAbout {
    /// A track of objects of `class`.
    Track { track_id: u64, class: ObjectClass },
    /// The whole image plane (e.g. the drift at a time point).
    Image,
}

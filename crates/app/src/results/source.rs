//! # source
//!
//! What a backend offers of an analysis' results: [`ResultsSource`] - read
//! in this process (`local`) or on a server (through `crate::remote`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{
    BoxplotFilter, BoxplotResult, ColumnEntry, DatabaseResult, GroupedByImageFilter,
    HistogramFilter, HistogramResult, ImageEntry, ImageHeatmapFilter, ImageReviewChange,
    ListFilter, ObjectColumns, ObjectColumnsFilter, PlateFilter, RunStatus, ScatterFilter,
    ScatterResult, TimeCourseFilter, TimeCourseResult, View, WellFilter,
};
use crate::backend::ExportProgressFn;
use evanalyzer_cfg::core_types::{InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::classification_settings::Class;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

pub trait ResultsSource: Send + Sync {
    fn get_object_list(&self, filter: &ListFilter) -> Result<DatabaseResult, InternalErrors>;
    /// The rows of [`ResultsSource::get_object_list`] column by column, only
    /// the columns asked for: for a table of all objects, many times faster
    /// than its pages. `None`: these results (older ones) don't have
    /// one of the columns in this form - read the pages.
    fn get_object_columns(
        &self,
        filter: &ObjectColumnsFilter,
    ) -> Result<Option<ObjectColumns>, InternalErrors>;
    /// Where object `object_id` lies in the object list `filter` asks for:
    /// the start (the `object_id` a page comes after) of every page before
    /// its own - it is on page `len()`, 0 the first. `None`: the list
    /// doesn't hold it, or its rows aren't objects (transposed).
    /// `filter.page.after` is ignored, `filter.page.limit` is the page size.
    fn object_list_page_starts(
        &self,
        filter: &ListFilter,
        object_id: &str,
    ) -> Result<Option<Vec<String>>, InternalErrors>;
    fn get_grouped_by_image(
        &self,
        filter: &GroupedByImageFilter,
    ) -> Result<DatabaseResult, InternalErrors>;
    fn get_group_by_plate(
        &self,
        filter: &PlateFilter,
        view: &View,
    ) -> Result<DatabaseResult, InternalErrors>;
    fn get_group_by_well(
        &self,
        filter: &WellFilter,
        view: &View,
    ) -> Result<DatabaseResult, InternalErrors>;
    fn get_image_heatmap(
        &self,
        filter: &ImageHeatmapFilter,
        view: &View,
    ) -> Result<DatabaseResult, InternalErrors>;
    fn get_images(&self) -> Result<Vec<ImageEntry>, InternalErrors>;
    /// Marks an image as excluded from (`disable`) or included in the
    /// results - persisted in the database.
    fn enable_image(&self, image_rel_path: &str, disable: bool) -> Result<(), InternalErrors>;
    /// Changes the note, marker or left-out reason of an image in these
    /// results (not in the project).
    fn change_image_review(
        &self,
        image_rel_path: &str,
        change: ImageReviewChange,
    ) -> Result<(), InternalErrors>;
    fn get_object_classes(&self) -> Result<Vec<Class>, InternalErrors>;
    fn get_available_columns(&self) -> Result<Vec<ColumnEntry>, InternalErrors>;
    /// The name of each channel (its index from 0, as in `..._ch0`) as the
    /// images had it at the run - only where every image that names the
    /// channel names it the same. Empty for results from before the run
    /// recorded them.
    fn get_channel_names(&self) -> Result<BTreeMap<u32, String>, InternalErrors>;
    fn get_nr_of_z_stacks(&self) -> u32;
    fn get_nr_of_t_stacks(&self) -> u32;
    /// The planes (time point, z-plane) the results have objects in, time
    /// point by time point - what an export or view over "all" covers.
    fn get_planes(&self) -> Result<Vec<crate::results::PlaneFilter>, InternalErrors>;
    /// How the analysis that wrote the database ended.
    fn run_status(&self) -> Result<RunStatus, InternalErrors>;
    /// The regex `grouping` uses on this database's images - for
    /// `Grouping::Auto` the pattern it detected.
    fn grouping_regex(&self, grouping: &crate::results::Grouping)
    -> Result<String, InternalErrors>;
    fn boxplot(&self, filter: &BoxplotFilter) -> Result<BoxplotResult, InternalErrors>;
    fn histogram(&self, filter: &HistogramFilter) -> Result<HistogramResult, InternalErrors>;
    fn scatter(&self, filter: &ScatterFilter) -> Result<ScatterResult, InternalErrors>;
    /// Per time point, statistics over each line's objects (`TimeCourseFilter`).
    fn time_course(&self, filter: &TimeCourseFilter) -> Result<TimeCourseResult, InternalErrors>;
    /// [`ResultsSource::time_course`] point by point as they come - a time
    /// course per track has millions (an export writes them as it goes).
    /// Here: all at once; the local results stream.
    fn time_course_each(
        &self,
        filter: &TimeCourseFilter,
        each: &mut dyn FnMut(&crate::results::TimeCoursePoint) -> Result<(), InternalErrors>,
    ) -> Result<(), InternalErrors> {
        for point in &self.time_course(filter)?.points {
            each(point)?;
        }
        Ok(())
    }
    /// The profile measurements (a value per object and position, e.g. the
    /// Sholl intersections per radius) - Charts › Profile's picker.
    fn profile_columns(&self) -> Result<Vec<crate::results::MeasurementColumn>, InternalErrors>;
    /// Per position, statistics of a profile over each line's objects
    /// (`ProfileFilter`).
    fn profile(
        &self,
        filter: &crate::results::ProfileFilter,
    ) -> Result<crate::results::ProfileResult, InternalErrors>;
    /// One object's profile: (position, value), by position.
    fn object_profile(&self, key: &str, object_id: &str)
    -> Result<Vec<(f64, f64)>, InternalErrors>;
    /// Steps through the objects with a profile (`ProfileStepFilter`).
    fn profile_step(
        &self,
        filter: &crate::results::ProfileStepFilter,
    ) -> Result<crate::results::ProfileStep, InternalErrors>;
    /// The results hold traced neurons (Trace Filaments - Results › Trees
    /// is offered).
    fn has_trees(&self) -> Result<bool, InternalErrors>;
    /// The traced neurons of `images` (`None`: all) with their Measure
    /// Filament Tree values.
    fn tree_neurons(
        &self,
        images: Option<Vec<String>>,
    ) -> Result<crate::results::TreeNeurons, InternalErrors>;
    /// The segments of the neuron with soma `soma_id`.
    fn tree_segments(
        &self,
        soma_id: &str,
    ) -> Result<Vec<crate::results::TreeSegment>, InternalErrors>;
    /// The objects of one image (Results › Split with image).
    fn image_objects(
        &self,
        filter: &crate::results::ImageObjectsFilter,
    ) -> Result<Vec<crate::results::ResultObject>, InternalErrors>;
    /// A row per track (`TrackSummaryFilter`).
    fn track_summary(
        &self,
        filter: &crate::results::TrackSummaryFilter,
    ) -> Result<Vec<crate::results::TrackSummary>, InternalErrors>;
    /// A page of the measurement values one by one (an export's table of
    /// measurements).
    fn measurement_rows(
        &self,
        filter: &crate::results::MeasurementRowsFilter,
    ) -> Result<Vec<crate::results::MeasurementRow>, InternalErrors>;
    /// A sample of the tracks, each from its start (Results › Paths).
    fn track_paths(
        &self,
        filter: &crate::results::TrackPathsFilter,
    ) -> Result<crate::results::TrackPaths, InternalErrors>;
    /// Some of the objects are tracked (Results › Tracks is offered).
    fn has_tracks(&self) -> Result<bool, InternalErrors>;
    /// How many objects the results hold of `classes` (`None`: all), in
    /// every image and plane.
    fn count_objects(&self, classes: Option<Vec<ObjectClass>>) -> Result<u64, InternalErrors>;
    /// A tracking step recorded divisions or fusions (the tracks' history
    /// is offered).
    fn has_lineage(&self) -> Result<bool, InternalErrors>;
    /// One image's tracks, their points by time (Results › Tracks).
    fn image_tracks(
        &self,
        filter: &crate::results::ImageTracksFilter,
    ) -> Result<crate::results::ImageTracks, InternalErrors>;
    /// Writes the raw tables as Parquet files into `out_dir` (on the
    /// backend's machine - see `ResultsGenerator::export_parquet`). Blocks;
    /// stops early with `Cancelled` once `cancel` is set.
    fn export_parquet(
        &self,
        out_dir: &std::path::Path,
        cancel: &AtomicBool,
        on_progress: ExportProgressFn,
    ) -> Result<(), InternalErrors>;
    // -- Only where the results are: what an export (which always runs
    // there, see `run_export`) needs beyond the views' queries --

    /// The plate's wells for several (class, column) combinations at once.
    fn get_group_by_plate_multi(
        &self,
        _filter: &super::PlateFilterMulti,
        _view: &View,
    ) -> Result<Vec<DatabaseResult>, InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// Every well's fields for several (class, column) combinations at once.
    fn get_wells_for_plate_multi(
        &self,
        _filter: &super::WellsBatchFilterMulti,
        _view: &View,
    ) -> Result<Vec<std::collections::HashMap<String, DatabaseResult>>, InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// The planes `(z, t)` an image's analysis ran on (see
    /// `ResultsGenerator::analysed_planes`).
    fn analysed_planes(&self, _rel_path: &str) -> Result<Vec<(u32, u32)>, InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// Each object of an image's plane, one at a time, for its picture.
    fn for_each_drawn_object(
        &self,
        _rel_path: &str,
        _plane: (u32, u32),
        _wanted: Option<&[u32]>,
        _each: &mut dyn FnMut(super::DrawnObject) -> Result<(), InternalErrors>,
    ) -> Result<(), InternalErrors> {
        Err(only_where_the_results_are())
    }

    /// The classes (ids) that have objects, and whether the objects' masks
    /// are stored (also true without any object) - for label images.
    fn label_classes(&self) -> Result<(Vec<u32>, bool), InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// An image's width and height in pixels, as analysed.
    fn image_size(&self, _rel_path: &str) -> Result<Option<(u32, u32)>, InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// The highest label `scope` needs.
    fn count_label_objects(&self, _scope: super::LabelScope) -> Result<u64, InternalErrors> {
        Err(only_where_the_results_are())
    }
    /// Each object of `scope` whose box starts in the rows `from..to`, in
    /// the order the labels count: from the top, then from the left.
    fn for_each_label_object(
        &self,
        _scope: super::LabelScope,
        _rows: (u32, u32),
        _each: &mut dyn FnMut(super::LabelObject) -> Result<(), InternalErrors>,
    ) -> Result<(), InternalErrors> {
        Err(only_where_the_results_are())
    }

    /// Runs a project's export on these results (on the backend's
    /// machine, next to them - see `crate::exports`). Blocks; stops early
    /// with `Cancelled` once `cancel` is set.
    fn run_export(
        &self,
        _run: &crate::exports::ExportRun,
        _cancel: &AtomicBool,
        _on_progress: ExportProgressFn,
    ) -> Result<crate::exports::ExportReport, InternalErrors> {
        Err(InternalErrors::Internal(
            "exports can't run on these results here yet".into(),
        ))
    }
}

/// A query only the results themselves answer (an export's, which runs
/// where they are) asked of results elsewhere.
fn only_where_the_results_are() -> InternalErrors {
    InternalErrors::Internal("this runs only where the results are".into())
}

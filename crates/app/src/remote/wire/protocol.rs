//! # protocol
//!
//! Messages exchanged between client and server, and the conversions between
//! in-memory types and their wire form (pixels split off into frame blobs).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::backend::SystemInfo;
use crate::backend::TemplateFolders;
use crate::files::DirEntry;
use crate::files::Place;
use crate::images::ImageChannel;
use crate::images::ImageMeta;
use crate::images::TileRequest;
use crate::jobs::AnalysisRequest;
use crate::jobs::JobInfo;
use crate::jobs::JobOutput;
use crate::jobs::PreviewRequest;
use crate::jobs::ProgressEvent;
use crate::remote::wire::pixels::RawImageInfo;
use crate::remote::wire::pixels::image_from_raw;
use crate::remote::wire::pixels::image_to_raw;
use crate::training::TrainingItems;
use crate::training::{NetworkTrainingRequest, TrainingRequest};
use crate::user::settings::AppSettings;
use crate::user::trust::ScriptTrust;
use evanalyzer_cfg::core_types::{InternalErrors, PipelineId, StepId, TrainingProgressEvent};
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

/// What decides whether a client and a worker can talk: they must speak the
/// same protocol version - their app versions may differ.
///
/// Bump it on every incompatible change to
/// - the messages below (`ClientMsg`, `Request`, `ServerMsg`, `Reply`, ...):
///   a renamed, removed or retyped variant or field. They travel as JSON, so
///   a new field with `#[serde(default)]` is compatible;
/// - any type that travels as postcard - [`ResultsQuery`](crate::remote::results::ResultsQuery), [`ResultsAnswer`](crate::remote::results::ResultsAnswer)
///   with everything in them. Postcard isn't
///   self-describing: *any* change there is incompatible, and the other side
///   misreads it instead of failing. The test
///   `the_binary_wire_format_only_changes_with_the_protocol_version` (with
///   `postcard_format.json`) catches a change without a bump.
///
/// The app's settings types (`ProjectSettings` & co.) travel as JSON like
/// the project files, so the rules that keep older project files loadable
/// keep requests between versions working too. Something one side doesn't
/// know (a new pipeline command, say) fails that one request with a clear
/// error, not the connection.
// 46: `ImageSettings::skipped_folders` - an older server would ignore it
// and analyse the skipped folders' images too.
// 47: image reviews - `ImageEntry::review` in the project (an older server
// would analyse a left-out image into the numbers), the results'
// `ImageEntry` note/marker/disabled_by and `ResultsQuery::ChangeImageReview`.
// 50: `BoxplotBox::whisker_low` / `whisker_high` (postcard: the boxes of an
// older side would be misread).
// 51: `ColumnEntry::coloc_group`.
// 52: `BoxplotFilter::per_image`, `BoxplotBox::image_values` / `image_count`.
// 53: `BoxplotBox::mean` / `sd`.
// 54: `HistogramFilter::full_range`, `HistogramResult::below` / `above` /
// `data_min` / `data_max`.
// 55: `DrawnImages::image_paths` (the images whose folder changed since the
// run).
// 56: one query and one answer variant per results call, from the list in
// `remote/results.rs` (the answers were shared: `Table`, `Count`, ...).
// 58: the trusted scripts (`LoadScriptTrust` / `SaveScriptTrust`, a
// `ScriptTrust` in `ScriptPermission::Trusted`) - no longer hashes in the
// app settings.
// 59: `ListFilter::images` / `GroupedByImageFilter::images` are an
// `ImageSet` (all, enabled, listed, a block of enabled images) - an export
// of all images sends no list of paths per page.
// 60: `ExportResults` (the old results export, a `ResultExport`) is
// `ExportParquet` (a folder): the tables are written by `RunExport`.
// 61: `SystemInfo::gpus` (every GPU, its name, whether AI runs on it)
// replaces `cuda_available`.
// 62: `ReadFileStart` (the first bytes of a file - an AI model's header
// for its card, without the weights).
// 63: `StartNetworkTraining` (a deep-learning network's training),
// `TrainingStats::Network`, `TrainingProgressEvent::Epoch::held_back`.
// 64: `TrainingProgressEvent::BestSpots`, `NetworkTrainingRequest::preview`
// (a network's best spots so far on the image shown), `DeepLearningSettings::device`.
// 65: `DeepLearningSettings::excluded_images` (images left out of a
// network's training).
// 66: `ImageReview::training` (an image's training role) and
// `TrainingRequest::images` / `NetworkTrainingRequest::images` (the marked
// images or only one) replace `DeepLearningSettings::excluded_images`.
// 67: `NetworkCheck::NoAnnotations` (a network held back nothing annotated:
// trained unchecked).
// 68: the training's live preview removed: `TrainingProgressEvent::BestSpots`,
// `NetworkTrainingRequest::preview` and `NetworkPreview` are gone.
// 69: `DeepLearningSettings::sets` (one model from several classes and
// channels) replaces `classes.objects` + `channels`; per-set checks in
// `TrainingProgressEvent::Epoch::held_back_sets` and
// `NetworkCheck::Scored::sets`.
// 70: the prediction overlay removed: `PreviewRequest::prediction` and the
// `PredictionReached` / `ObjectPredictionReached` progress events are gone.
// 71: a classifier training holds examples back to check itself:
// `PixelTrainingParams::held_back` / `held_back_seed`, and
// `TrainingProgressEvent::Finished::check`.
// 72: `TrainingProgressEvent::Checking` (a classifier checks itself).
// 73: `ExportRun::grouping` (the project's grouping; exports used Auto).
// 74: project schema 6: `ProjectSettings::grouping` replaces
// `plate.groupingMode` / `plate.groupingRegex`; wells of a grouping are
// groups: `BoxplotGroup::Group`, `ProfileLines::Group`, `TimeCourseLines`
// `Group` (was `Well`) and `Folder` (was `Group`), `DataOutput::Groups`,
// `TableRows::Group`.
// 75: `MorphologicalCommandSettings::size` (Radius | KernelSize width x
// height) replaces `kernel_size`; `KernelShapes` Disk, Ellipse, Square,
// Rectangle, Diamond, Octagon, Star, Cross and four lines (Box is Square)
// (project schema 6, unreleased).
// 76: `ObjectTransformObjectsTransformFunctionSettings::BoundingBox`.
// 77: `ObjectTransformObjectsTransformFunctionSettings::Split` (direction,
// count Manual | Auto).
// 78: `Column::CentroidXPx` / `CentroidYPx` / `CentroidXNm` / `CentroidYNm`
// (after `Extent`: the later variants' indices move).
// 82: `BreakpointReached::shown` (the Script step's `show()` images).
// 83: `BreakpointSettings::lines` (a Script step's line breakpoints).
// 84: `PreviewRequest::breakpoints` (`Breakpoint` place + Stop | Show)
// replaces `breakpoint: Option<BreakpointSettings>`.
// 85: `ScriptSettings::classes` removed (read from the script).
// 86: `ResultsQuery::ChannelNames` (the channels' names at the run).
// 87: `ExportSettings::channel_names`.
// 88: `ResultsQuery::ObjectColumns`; `CellValue::Integer` holds an `i64`.
// 89: `ResultsQuery::CountObjects`.
// 90: `PipelineSettings::runs_on` (project schema 8) - an older server would
// run the pipeline on every image.
pub const PROTOCOL_VERSION: u32 = 90;

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize)]
pub(crate) enum ClientMsg {
    Hello {
        protocol_version: u32,
        app_version: String,
        token: String,
    },
    Request {
        id: u64,
        /// Boxed: one request is much bigger than every other message (on the
        /// wire a `Box` is the value itself).
        request: Box<Request>,
    },
    Cancel {
        id: u64,
    },
    CloseImage {
        handle: u64,
    },
    CloseResults {
        handle: u64,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    /// Runs on the worker independent of this connection: it continues when
    /// the client disconnects (see `job_registry`). At most one at a time.
    StartAnalysis(AnalysisRequest),
    /// The worker's analyses: running and recently finished.
    ListJobs,
    /// Follow analysis `job_id` as if this connection had started it:
    /// answered like `StartAnalysis`.
    AttachJob {
        job_id: String,
    },
    /// Forget finished analysis `job_id`.
    ForgetJob {
        job_id: String,
    },
    StartPreview(PreviewRequest),
    StartTraining(TrainingRequest),
    /// A deep-learning network's training - its replies are a training's
    /// (`TrainingStarted`, `TrainingEvent`, `TrainingDone` with the model
    /// file as blob 0).
    StartNetworkTraining(NetworkTrainingRequest),
    OpenImage {
        path: PathBuf,
    },
    ReadTile {
        handle: u64,
        tile: TileRequest,
    },
    ReadImageMeta {
        path: PathBuf,
    },
    /// The file's own metadata of one series (Image info › Format
    /// metadata). An older server fails just this request.
    ReadFormatMetadata {
        path: PathBuf,
        series: i32,
    },
    OpenResults {
        path: PathBuf,
    },
    /// A postcard-encoded [`ResultsQuery`](crate::remote::results::ResultsQuery) follows as blob 0.
    QueryResults {
        handle: u64,
    },
    /// A postcard-encoded `PathBuf` (the folder to write into) follows as
    /// blob 0: the results' raw tables as Parquet; progress streams back
    /// until `ExportDone`.
    ExportParquet {
        handle: u64,
    },
    /// A JSON-encoded `exports::ExportRun` follows as blob 0 (its entries
    /// are a tagged enum postcard can't carry); progress
    /// streams back (`ExportProgress`) until `ExportRunDone`.
    RunExport {
        handle: u64,
    },
    TemplateFolders,
    Places,
    ListDir {
        path: PathBuf,
    },
    Stat {
        path: PathBuf,
    },
    ReadFile {
        path: PathBuf,
    },
    /// The first `len` bytes of the file (all of a shorter one).
    ReadFileStart {
        path: PathBuf,
        len: u64,
    },
    /// The file's contents follow as blob 0.
    WriteFile {
        path: PathBuf,
    },
    CreateDir {
        path: PathBuf,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    RemoveAll {
        path: PathBuf,
    },
    /// The worker machine's [`SystemInfo`].
    SystemInfo,
    /// The user's app preferences, stored in their user folder there.
    LoadAppSettings,
    SaveAppSettings(AppSettings),
    /// The folders and scripts the user trusts, in their user folder there.
    LoadScriptTrust,
    SaveScriptTrust(ScriptTrust),
}

pub(crate) fn to_postcard<T: Serialize>(value: &T) -> Result<Vec<u8>, InternalErrors> {
    postcard::to_allocvec(value)
        .map_err(|e| InternalErrors::Internal(format!("failed to encode message: {e}")))
}

pub(crate) fn from_postcard<T: serde::de::DeserializeOwned>(
    bytes: Option<&Vec<u8>>,
) -> Result<T, InternalErrors> {
    let bytes = bytes.ok_or_else(|| InternalErrors::Internal("message payload missing".into()))?;
    postcard::from_bytes(bytes)
        .map_err(|e| InternalErrors::Internal(format!("malformed message payload: {e}")))
}

#[derive(Serialize, Deserialize)]
pub(crate) enum ServerMsg {
    Welcome {
        app_version: String,
        /// The worker's [`Backend::image_formats`](crate::backend::Backend::image_formats),
        /// so the client knows them without asking.
        image_formats: Vec<String>,
    },
    Rejected {
        reason: String,
    },
    Reply {
        id: u64,
        /// Boxed like [`ClientMsg::Request`]'s request.
        reply: Box<Reply>,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Reply {
    JobStarted {
        output_path: PathBuf,
        parallelism: usize,
        /// Set for analyses, which the worker keeps track of.
        job_id: Option<String>,
    },
    Jobs(Vec<JobInfo>),
    PreviewTooManyTiles {
        tiles: usize,
        max: usize,
    },
    /// Pixels of a `BreakpointReached` event follow as blobs.
    JobEvent(WireProgressEvent),
    JobDone(Result<JobOutput, WireError>),
    TrainingStarted {
        items: TrainingItems,
    },
    NoTrainingData,
    TrainingEvent(TrainingProgressEvent),
    /// On success the trained model follows as blob 0.
    TrainingDone(Result<(), WireError>),
    ImageOpened {
        handle: u64,
        meta: ImageMeta,
    },
    /// One blob of pixels per channel, in order.
    Tile(Vec<WireChannel>),
    ImageMeta(ImageMeta),
    FormatMetadata(Vec<(String, String)>),
    ResultsOpened {
        handle: u64,
    },
    /// A postcard-encoded [`ResultsAnswer`](crate::remote::results::ResultsAnswer) follows as blob 0.
    ResultsAnswer,
    ExportProgress {
        message: String,
        current: usize,
        total: usize,
    },
    ExportDone(Result<(), WireError>),
    ExportRunDone(Result<crate::exports::ExportReport, WireError>),
    TemplateFolders(TemplateFolders),
    SystemInfo(SystemInfo),
    AppSettings(AppSettings),
    ScriptTrust(ScriptTrust),
    Places(Vec<Place>),
    DirEntries(Vec<DirEntry>),
    Stat(Option<DirEntry>),
    /// The file's contents follow as blob 0.
    FileData,
    /// A request without a result value succeeded.
    Done,
    /// The request failed without producing its normal reply.
    Failed(WireError),
}

/// An `InternalErrors` reduced to what survives the trip: whether it was a
/// cancel (front ends treat that differently), its message, and the
/// pipeline step it happened in with what went wrong there
/// ([`InternalErrors::step`] / [`InternalErrors::message`]) - both
/// `serde(default)`: a server before them sends neither.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct WireError {
    cancelled: bool,
    message: String,
    /// (pipeline id, step id).
    #[serde(default)]
    step: Option<(u32, u32)>,
    #[serde(default)]
    detail: String,
}

impl From<&InternalErrors> for WireError {
    fn from(e: &InternalErrors) -> Self {
        WireError {
            cancelled: matches!(e, InternalErrors::Cancelled),
            message: e.to_string(),
            step: e.step().map(|(pipeline, step)| (pipeline.0, step.0)),
            detail: e.message(),
        }
    }
}

impl WireError {
    pub(crate) fn message(message: impl Into<String>) -> Self {
        WireError {
            cancelled: false,
            message: message.into(),
            step: None,
            detail: String::new(),
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    pub(crate) fn text(&self) -> &str {
        &self.message
    }

    pub(crate) fn into_internal(self) -> InternalErrors {
        match self.step {
            _ if self.cancelled => InternalErrors::Cancelled,
            // The step it failed in, as in a local run.
            Some((pipeline, step)) => InternalErrors::InStep {
                pipeline: PipelineId(pipeline),
                step: StepId(step),
                source: Box::new(InternalErrors::Internal(format!("Server: {}", self.detail))),
            },
            None => InternalErrors::Internal(format!("Server: {}", self.message)),
        }
    }
}

// `BreakpointReached` (the images' sizes and the `show()` list) is the big
// one, sent once per breakpoint - as in `ProgressEvent`, not boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum WireProgressEvent {
    Started {
        total: usize,
    },
    TilesScheduled {
        total_tiles: usize,
    },
    TileCompleted {
        tile_index: usize,
        total_tiles: usize,
        objects: Vec<ObjectMetricSettings>,
    },
    WholeImagePhaseCompleted {
        completed: usize,
        total_tiles: usize,
    },
    ImageCompleted {
        index: usize,
        total: usize,
        path: PathBuf,
    },
    ImageFailed {
        path: PathBuf,
    },
    Finished,
    ImageStarted {
        path: PathBuf,
    },
    /// Blobs: `image`, then `segmentation` and `instances` if present,
    /// then each of `shown`.
    BreakpointReached {
        image: RawImageInfo,
        segmentation: Option<RawImageInfo>,
        instances: Option<RawImageInfo>,
        tile_offset_x: usize,
        tile_offset_y: usize,
        tile_width: usize,
        tile_height: usize,
        nr_bits: u16,
        channel_idx: Option<i32>,
        shown: Vec<WireShownImage>,
    },
}

/// A `show()` image without its pixels (those travel as a blob).
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct WireShownImage {
    line: u32,
    label: String,
    image: RawImageInfo,
}

pub(crate) fn event_to_wire(event: ProgressEvent) -> (WireProgressEvent, Vec<Vec<u8>>) {
    let wire = match event {
        ProgressEvent::Started { total } => WireProgressEvent::Started { total },
        ProgressEvent::TilesScheduled { total_tiles } => {
            WireProgressEvent::TilesScheduled { total_tiles }
        }
        ProgressEvent::TileCompleted {
            tile_index,
            total_tiles,
            objects,
        } => WireProgressEvent::TileCompleted {
            tile_index,
            total_tiles,
            objects,
        },
        ProgressEvent::WholeImagePhaseCompleted {
            completed,
            total_tiles,
        } => WireProgressEvent::WholeImagePhaseCompleted {
            completed,
            total_tiles,
        },
        ProgressEvent::ImageCompleted { index, total, path } => {
            WireProgressEvent::ImageCompleted { index, total, path }
        }
        ProgressEvent::ImageStarted { path } => WireProgressEvent::ImageStarted { path },
        ProgressEvent::ImageFailed { path } => WireProgressEvent::ImageFailed { path },
        ProgressEvent::Finished => WireProgressEvent::Finished,
        ProgressEvent::BreakpointReached {
            image,
            segmentation,
            instances,
            tile_offset_x,
            tile_offset_y,
            tile_width,
            tile_height,
            nr_bits,
            channel_idx,
            shown,
        } => {
            let mut blobs = Vec::new();
            let mut push = |(info, bytes): (RawImageInfo, Vec<u8>)| {
                blobs.push(bytes);
                info
            };
            let image_info = push(image_to_raw(&image));
            let segmentation = segmentation
                .as_ref()
                .map(|l| push(super::pixels::labels_to_raw(l, &image)));
            let instances = instances
                .as_ref()
                .map(|l| push(super::pixels::labels_to_raw(l, &image)));
            let shown = shown
                .iter()
                .map(|s| WireShownImage {
                    line: s.line,
                    label: s.label.clone(),
                    image: push(image_to_raw(&s.image)),
                })
                .collect();
            let image = image_info;
            return (
                WireProgressEvent::BreakpointReached {
                    image,
                    segmentation,
                    instances,
                    tile_offset_x,
                    tile_offset_y,
                    tile_width,
                    tile_height,
                    nr_bits,
                    channel_idx,
                    shown,
                },
                blobs,
            );
        }
    };
    (wire, Vec::new())
}

pub(crate) fn event_from_wire(
    event: WireProgressEvent,
    blobs: Vec<Vec<u8>>,
) -> Result<ProgressEvent, InternalErrors> {
    Ok(match event {
        WireProgressEvent::Started { total } => ProgressEvent::Started { total },
        WireProgressEvent::TilesScheduled { total_tiles } => {
            ProgressEvent::TilesScheduled { total_tiles }
        }
        WireProgressEvent::TileCompleted {
            tile_index,
            total_tiles,
            objects,
        } => ProgressEvent::TileCompleted {
            tile_index,
            total_tiles,
            objects,
        },
        WireProgressEvent::WholeImagePhaseCompleted {
            completed,
            total_tiles,
        } => ProgressEvent::WholeImagePhaseCompleted {
            completed,
            total_tiles,
        },
        WireProgressEvent::ImageCompleted { index, total, path } => {
            ProgressEvent::ImageCompleted { index, total, path }
        }
        WireProgressEvent::ImageStarted { path } => ProgressEvent::ImageStarted { path },
        WireProgressEvent::ImageFailed { path } => ProgressEvent::ImageFailed { path },
        WireProgressEvent::Finished => ProgressEvent::Finished,
        WireProgressEvent::BreakpointReached {
            image,
            segmentation,
            instances,
            tile_offset_x,
            tile_offset_y,
            tile_width,
            tile_height,
            nr_bits,
            channel_idx,
            shown,
        } => {
            let mut blobs = blobs.into_iter();
            let mut next = || {
                blobs
                    .next()
                    .ok_or_else(|| InternalErrors::Internal("missing breakpoint image".into()))
            };
            let image = std::sync::Arc::new(image_from_raw(&image, &next()?)?);
            let mut labels = |info: &Option<RawImageInfo>| {
                info.as_ref()
                    .map(|info| {
                        super::pixels::labels_from_raw(info, &next()?).map(std::sync::Arc::new)
                    })
                    .transpose()
            };
            let segmentation = labels(&segmentation)?;
            let instances = labels(&instances)?;
            let mut pull = |info: &RawImageInfo| image_from_raw(info, &next()?);
            ProgressEvent::BreakpointReached {
                image,
                segmentation,
                instances,
                tile_offset_x,
                tile_offset_y,
                tile_width,
                tile_height,
                nr_bits,
                channel_idx,
                shown: shown
                    .iter()
                    .map(|s| {
                        Ok(evanalyzer_core::ShownImage {
                            line: s.line,
                            label: s.label.clone(),
                            image: std::sync::Arc::new(pull(&s.image)?),
                        })
                    })
                    .collect::<Result<_, InternalErrors>>()?,
            }
        }
    })
}

/// An `ImageChannel` without its pixels (those travel as a blob).
#[derive(Serialize, Deserialize)]
pub(crate) struct WireChannel {
    image: RawImageInfo,
    color: [f32; 3],
    is_visible: bool,
    c_stack: i32,
    name: String,
    is_rgb: bool,
}

pub(crate) fn channels_to_wire(channels: &[ImageChannel]) -> (Vec<WireChannel>, Vec<Vec<u8>>) {
    channels
        .iter()
        .map(|channel| {
            let (image, bytes) = image_to_raw(&channel.image);
            let wire = WireChannel {
                image,
                color: channel.color,
                is_visible: channel.is_visible,
                c_stack: channel.c_stack,
                name: channel.name.clone(),
                is_rgb: channel.is_rgb,
            };
            (wire, bytes)
        })
        .unzip()
}

pub(crate) fn channels_from_wire(
    channels: Vec<WireChannel>,
    blobs: Vec<Vec<u8>>,
) -> Result<Vec<ImageChannel>, InternalErrors> {
    if channels.len() != blobs.len() {
        return Err(InternalErrors::Internal(format!(
            "tile has {} channels but {} pixel blobs",
            channels.len(),
            blobs.len()
        )));
    }
    channels
        .into_iter()
        .zip(blobs)
        .map(|(channel, bytes)| {
            Ok(ImageChannel {
                image: Arc::new(image_from_raw(&channel.image, &bytes)?),
                color: channel.color,
                is_visible: channel.is_visible,
                c_stack: channel.c_stack,
                name: channel.name,
                is_rgb: channel.is_rgb,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::results::{ResultsAnswer, ResultsQuery};
    use crate::results::ScatterResult;
    use evanalyzer_cfg::settings::classification_settings::Class;

    /// A step's error keeps its step across the wire (the GUI points at it
    /// in remote mode too); a server from before the field sends none.
    #[test]
    fn a_step_error_keeps_its_step_across_the_wire() {
        let error = InternalErrors::Generic("no plugin".into())
            .in_step(PipelineId(2), StepId(5))
            .in_image("a.tif".into());
        let json = serde_json::to_string(&WireError::from(&error)).unwrap();
        let back = serde_json::from_str::<WireError>(&json)
            .unwrap()
            .into_internal();
        assert_eq!(back.step(), Some((PipelineId(2), StepId(5))));
        assert_eq!(back.message(), "Server: no plugin");

        let older = r#"{"cancelled":false,"message":"boom"}"#;
        let back = serde_json::from_str::<WireError>(older)
            .unwrap()
            .into_internal();
        assert_eq!(back.step(), None);
        assert_eq!(back.to_string(), "Internal error: Server: boom");
    }
    use evanalyzer_cfg::core_types::ImageDimensionality;

    /// The serde format of every type that travels as postcard - the
    /// results view's queries, answers and exports. Postcard isn't
    /// self-describing: a changed field there is misread rather than
    /// rejected, so any change needs a new [`PROTOCOL_VERSION`]. The
    /// snapshot file pins the format to the version.
    #[test]
    fn the_binary_wire_format_only_changes_with_the_protocol_version() {
        use serde_reflection::{Samples, Tracer, TracerConfig};
        let mut tracer = Tracer::new(TracerConfig::default().record_samples_for_structs(true));
        let mut samples = Samples::new();
        // Types that deserialize from a string with a format (the hex
        // color) need a real value to trace.
        tracer.trace_value(&mut samples, &Class::default()).unwrap();
        // Enums inside the traced types: each traced on its own, so all
        // their variants are seen. A new one shows up as `MissingVariants`
        // - add it here.
        tracer
            .trace_simple_type::<crate::results::Aggregation>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::BoxplotGroup>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ObjectValues>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::CellValue>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ColorScale>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ColorSchema>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ChildValue>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ParentValue>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::RelatedTo>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ColocMatch>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::Column>()
            .unwrap();
        tracer
            .trace_simple_type::<evanalyzer_cfg::core_types::ObjectClass>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::PlateSize>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::Grouping>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::RunStatus>()
            .unwrap();
        tracer.trace_simple_type::<crate::results::View>().unwrap();
        tracer
            .trace_simple_type::<crate::results::TimeCourseLines>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::TimeCourseNormalize>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::TimeCourseStat>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::TimeCourseLayout>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::SpeedUnit>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::TrackHistory>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ProfileLines>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::DrawStyle>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::DrawBrightness>()
            .unwrap();
        tracer
            .trace_simple_type::<evanalyzer_cfg::core_types::ZProjection>()
            .unwrap();
        tracer
            .trace_simple_type::<evanalyzer_cfg::settings::images_settings::ImageMarker>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ImageReviewChange>()
            .unwrap();
        tracer
            .trace_simple_type::<crate::results::ImageSet>()
            .unwrap();
        tracer.trace_type::<ResultsQuery>(&samples).unwrap();
        tracer.trace_type::<ResultsAnswer>(&samples).unwrap();
        let registry = tracer.registry().unwrap();
        let current = serde_json::to_string_pretty(&serde_json::json!({
            "protocol_version": PROTOCOL_VERSION,
            "postcard_types": registry,
        }))
        .unwrap()
            + "\n";

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/remote/wire/postcard_format.json");
        if std::env::var_os("UPDATE_WIRE_FORMAT").is_some() {
            std::fs::write(&path, &current).unwrap();
            return;
        }
        let stored = std::fs::read_to_string(&path).unwrap_or_default();
        if stored == current {
            return;
        }
        let stored_version = serde_json::from_str::<serde_json::Value>(&stored)
            .ok()
            .and_then(|stored| stored["protocol_version"].as_u64());
        if stored_version == Some(u64::from(PROTOCOL_VERSION)) {
            panic!(
                "The binary wire format changed (a type in ResultsQuery or ResultsAnswer) \
                 without a new protocol version: clients and workers of \
                 different builds would misread each other. Bump PROTOCOL_VERSION in \
                 protocol.rs, then update {} with\n  \
                 UPDATE_WIRE_FORMAT=1 cargo test -p evanalyzer_app --lib wire_format",
                path.display()
            );
        }
        panic!(
            "PROTOCOL_VERSION is {PROTOCOL_VERSION}, {} describes version {stored_version:?}. \
             Update it with\n  UPDATE_WIRE_FORMAT=1 cargo test -p evanalyzer_app --lib wire_format",
            path.display()
        );
    }
    use crate::images::ImageContainer;
    use crate::images::ManagedImage;
    use crate::images::Point2d;
    use evanalyzer_cfg::core_types::ImagePlane;

    fn gray(values: Vec<f32>) -> ImageContainer {
        ImageContainer::F32Gray(ManagedImage {
            data: evanalyzer_core::Image::new(
                evanalyzer_core::ImageSize {
                    width: 2,
                    height: 2,
                },
                values,
            )
            .unwrap(),
            tile_offset: Point2d { x: 256, y: 0 },
            plane: Some(ImagePlane { z: 0, c: 1, t: 0 }),
            dimensionality: ImageDimensionality::Planar,
        })
    }

    fn labels(values: Vec<u32>) -> std::sync::Arc<evanalyzer_core::Image<u32, 1>> {
        std::sync::Arc::new(
            evanalyzer_core::Image::new(
                evanalyzer_core::ImageSize {
                    width: 2,
                    height: 2,
                },
                values,
            )
            .unwrap(),
        )
    }

    #[test]
    fn breakpoint_images_survive_the_wire_in_the_right_slots() {
        let event = ProgressEvent::BreakpointReached {
            image: std::sync::Arc::new(gray(vec![0.0, 0.25, 0.5, 1.0])),
            segmentation: None,
            instances: Some(labels(vec![0, 1, 1, 2])),
            tile_offset_x: 256,
            tile_offset_y: 0,
            tile_width: 2,
            tile_height: 2,
            nr_bits: 12,
            channel_idx: Some(1),
            shown: vec![evanalyzer_core::ShownImage {
                line: 7,
                label: "blurred".into(),
                image: std::sync::Arc::new(gray(vec![1.0, 2.0, 3.0, 4.0])),
            }],
        };
        let (wire, blobs) = event_to_wire(event);
        assert_eq!(blobs.len(), 3);
        let ProgressEvent::BreakpointReached {
            image,
            segmentation,
            instances,
            tile_offset_x,
            nr_bits,
            channel_idx,
            shown,
            ..
        } = event_from_wire(wire, blobs).unwrap()
        else {
            panic!("expected a breakpoint event");
        };
        assert_eq!(image.as_f32_slice(), Some(&[0.0, 0.25, 0.5, 1.0][..]));
        assert_eq!(image.plane(), Some(ImagePlane { z: 0, c: 1, t: 0 }));
        assert!(segmentation.is_none());
        let Some(instances) = instances else {
            panic!("expected the instance labels");
        };
        assert_eq!(instances.as_slice(), &[0, 1, 1, 2]);
        assert_eq!((tile_offset_x, nr_bits, channel_idx), (256, 12, Some(1)));
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].line, shown[0].label.as_str()), (7, "blurred"));
        assert_eq!(
            shown[0].image.as_f32_slice(),
            Some(&[1.0, 2.0, 3.0, 4.0][..])
        );
    }

    #[test]
    fn a_breakpoint_event_missing_its_pixels_is_an_error() {
        let (wire, _) = event_to_wire(ProgressEvent::BreakpointReached {
            image: std::sync::Arc::new(gray(vec![0.0; 4])),
            segmentation: None,
            instances: None,
            tile_offset_x: 0,
            tile_offset_y: 0,
            tile_width: 2,
            tile_height: 2,
            nr_bits: 8,
            channel_idx: None,
            shown: vec![],
        });
        assert!(event_from_wire(wire, Vec::new()).is_err());
    }

    #[test]
    fn results_answers_keep_nan_and_infinity_which_json_cannot_carry() {
        let answer = ResultsAnswer::Scatter(ScatterResult {
            points: vec![crate::results::ScatterPoint {
                x: f64::NAN,
                y: 1.5,
                image: 0,
                bbox_px: [1, 2, 3, 4],
            }],
            images: vec!["a.tif".into()],
            x_min: f64::INFINITY,
            x_max: f64::NEG_INFINITY,
            y_min: -0.0,
            y_max: f64::MAX,
            total_object_count: 1,
        });
        let bytes = to_postcard(&answer).unwrap();
        let ResultsAnswer::Scatter(back) = from_postcard(Some(&bytes)).unwrap() else {
            panic!("expected a scatter answer");
        };
        assert!(back.points[0].x.is_nan());
        assert_eq!(back.points[0].y, 1.5);
        assert_eq!(back.x_min, f64::INFINITY);
        assert_eq!(back.x_max, f64::NEG_INFINITY);
        assert_eq!(back.y_max, f64::MAX);
        // JSON would have turned those into `null` and failed to read them.
        assert!(serde_json::from_str::<f64>(&serde_json::to_string(&f64::NAN).unwrap()).is_err());
    }

    #[test]
    fn a_missing_or_garbled_payload_is_an_error_not_a_panic() {
        assert!(from_postcard::<ResultsAnswer>(None).is_err());
        assert!(from_postcard::<ResultsAnswer>(Some(&vec![255, 255, 255])).is_err());
    }

    #[test]
    fn cancelled_errors_stay_cancelled_and_others_name_the_server() {
        let cancelled = WireError::from(&InternalErrors::Cancelled).into_internal();
        assert!(matches!(cancelled, InternalErrors::Cancelled));
        let other = WireError::from(&InternalErrors::Io("disk full".into())).into_internal();
        assert!(other.to_string().contains("Server"), "{other}");
        assert!(other.to_string().contains("disk full"), "{other}");
    }

    /// A failed image arrives as failed, naming the same image, without
    /// any blob.
    #[test]
    fn a_failed_image_survives_the_wire() {
        let (wire, blobs) = event_to_wire(ProgressEvent::ImageFailed {
            path: "plate/a.tif".into(),
        });
        assert!(blobs.is_empty());
        let ProgressEvent::ImageFailed { path } = event_from_wire(wire, blobs).unwrap() else {
            panic!("expected a failed image");
        };
        assert_eq!(path, std::path::PathBuf::from("plate/a.tif"));
    }

    /// A tile whose pixel blobs don't match its channels is refused, not
    /// read with the wrong pixels.
    #[test]
    fn a_tile_with_more_blobs_than_channels_is_refused() {
        let error =
            channels_from_wire(Vec::new(), vec![vec![0u8; 4]]).expect_err("a blob too many");
        assert!(
            matches!(&error, InternalErrors::Internal(m) if m == "tile has 0 channels but 1 pixel blobs"),
            "{error}"
        );
    }
}

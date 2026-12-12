//! # jobs
//!
//! Analysis and preview runs as front ends see them: what to ask for, and
//! the handle to a running job (events, cancel, result) - the same whether
//! it runs in this process or on a server.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::{
    core_types::{BreakKind, Breakpoint, InternalErrors},
    settings::{object_settings::ObjectMetricSettings, project_settings::ProjectSettings},
};
pub use evanalyzer_core::{
    DebugSession, DebugStep, Paused, PausedVariable, ProgressEvent, ShownImage,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

/// The visible area a preview is restricted to, in screen pixels.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct PreviewViewport {
    /// Current pan offset (screen pixels from the image's top-left corner).
    pub offset_x: f32,
    pub offset_y: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    /// Current zoom level (1.0 = 100 %).
    pub zoom: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PreviewRequest {
    pub settings: ProjectSettings,
    pub project_path: PathBuf,
    pub viewport: PreviewViewport,
    /// The breakpoints (docs/breakpoints_plan.md): the Show streams its
    /// image back via `ProgressEvent::BreakpointReached`, a Stop pauses
    /// (with `script_debugger`). Ignored for the whole image.
    pub breakpoints: Vec<Breakpoint>,
    /// Previews covering more tiles are rejected (at low zoom a whole slide
    /// spans hundreds). `None`: what the computer running it can take
    /// ([`ViewportMemorySettings::auto_preview_tiles`]); a server also caps
    /// a number asked for at that.
    ///
    /// [`ViewportMemorySettings::auto_preview_tiles`]: crate::user::settings::ViewportMemorySettings::auto_preview_tiles
    pub max_visible_tiles: Option<u32>,
    /// How many tiles send their breakpoint image (the visible ones nearest
    /// the viewport centre) - they are kept where the window is, so the
    /// window's computer decides.
    pub breakpoint_tiles: u32,
    /// The whole image instead of the viewport: the visible tiles first, then
    /// the others - the counts of the whole image. No tile limit: the whole
    /// image means all of it, also a whole slide (`max_visible_tiles` is
    /// for the viewport only).
    pub whole_image: bool,
    /// The debugger: the run pauses at the Stops and waits for the
    /// answer. Only in this process - a server's preview doesn't pause
    /// (see [`PreviewRequest::breakpoints_to_run`]).
    #[serde(skip)]
    pub script_debugger: Option<Arc<evanalyzer_core::DebugSession>>,
}

impl PreviewRequest {
    /// The breakpoints the run acts on: none for the whole image; without
    /// a debugger (a server) a Stop can't wait, so the first one shows
    /// instead, if no Show is set.
    pub fn breakpoints_to_run(&self) -> Vec<Breakpoint> {
        if self.whole_image {
            return Vec::new();
        }
        let mut breakpoints = self.breakpoints.clone();
        if self.script_debugger.is_none()
            && !breakpoints.iter().any(|b| b.kind == BreakKind::Show)
            && let Some(first) = breakpoints.iter_mut().find(|b| b.kind == BreakKind::Stop)
        {
            first.kind = BreakKind::Show;
        }
        breakpoints
    }
}

#[derive(Debug)]
pub enum StartPreviewError {
    /// The viewport covers more than `max` tiles (see
    /// [`PreviewRequest::max_visible_tiles`]) - the user has to zoom in
    /// first. Never for a whole-image preview.
    TooManyTiles {
        tiles: usize,
        max: usize,
    },
    Failed(InternalErrors),
}

impl From<InternalErrors> for StartPreviewError {
    fn from(e: InternalErrors) -> Self {
        StartPreviewError::Failed(e)
    }
}
/// Cloneable handle to request cancellation of a [`RunningJob`] or
/// [`RunningTraining`](crate::training::RunningTraining) from another thread (a Cancel
/// button, a Ctrl+C handler). The job stops after in-flight work finishes and
/// its `wait` returns `InternalErrors::Cancelled`.
///
/// Locally the job polls the shared flag; a remote backend additionally
/// registers `on_cancel` to forward the request to the server.
#[derive(Clone)]
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
    on_cancel: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl std::fmt::Debug for CancelHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CancelHandle")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl CancelHandle {
    pub(crate) fn new(flag: Arc<AtomicBool>) -> Self {
        Self {
            flag,
            on_cancel: None,
        }
    }

    /// For backends whose job doesn't poll a local flag: `on_cancel` runs
    /// (once per `cancel` call) in addition to setting the flag.
    pub fn with_callback(on_cancel: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            on_cancel: Some(Arc::new(on_cancel)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        if let Some(on_cancel) = &self.on_cancel {
            on_cancel();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// What a job produced once it has finished successfully.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct JobOutput {
    /// Preview runs only: the final, tile-merged object set. Replaces the
    /// per-tile objects streamed earlier via `ProgressEvent::TileCompleted`,
    /// which are sent *before* the whole-image phase's `TileMerge` ran and so
    /// still contain cross-tile fragments. `None` for analysis runs.
    pub preview_objects: Option<Vec<ObjectMetricSettings>>,
    /// Preview runs only: the measurements, per plane - like the objects.
    #[serde(default)]
    pub preview_measurements: Option<Vec<evanalyzer_cfg::core_types::PipelineMeasurements>>,
}

/// An analysis a backend keeps track of: running, or finished not long ago.
/// A server's analyses outlive the client connection that started them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: String,
    /// Directory the analysis writes its results into; its last component
    /// is the job name.
    pub output_path: PathBuf,
    pub started_at: std::time::SystemTime,
    pub state: JobState,
}

impl JobInfo {
    /// The job's name: its results folder's.
    pub fn name(&self) -> String {
        self.output_path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state, JobState::Running { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum JobState {
    /// `done` of `total` images processed (`total` is 0 until known).
    Running {
        done: usize,
        total: usize,
    },
    Succeeded,
    Cancelled,
    Failed(String),
}

/// Blocks until a job has finished and yields its result - a local job
/// joins its thread, a remote one waits for the server's final message.
pub type JobCompletion = Box<dyn FnOnce() -> Result<JobOutput, InternalErrors> + Send>;

/// A running job, wherever it runs. Drain [`events`](Self::events) until it
/// closes, then call [`wait`](Self::wait) for the result.
pub struct RunningJob {
    events: Receiver<ProgressEvent>,
    cancel: CancelHandle,
    output_path: PathBuf,
    parallelism: usize,
    completion: JobCompletion,
    id: Option<String>,
}
impl RunningJob {
    /// Assembles a job run by some other backend (e.g. on a server). The
    /// `events` channel must close once the job is over, like a local job's.
    pub fn from_parts(
        events: Receiver<ProgressEvent>,
        cancel: CancelHandle,
        output_path: PathBuf,
        parallelism: usize,
        completion: JobCompletion,
    ) -> Self {
        Self {
            events,
            cancel,
            output_path,
            parallelism,
            completion,
            id: None,
        }
    }

    /// The job as one the backend keeps track of under `id` - see
    /// [`Backend::list_jobs`](crate::backend::Backend::list_jobs).
    pub fn with_id(mut self, id: String) -> Self {
        self.id = Some(id);
        self
    }

    /// Under which id the backend tracks the job, if it does: a server's
    /// analyses keep running when the connection drops, and can be attached
    /// to again with this id.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Progress events, in order. The channel closes once the job is over,
    /// so `for event in job.events()` ends by itself.
    pub fn events(&self) -> &Receiver<ProgressEvent> {
        &self.events
    }

    pub fn cancel_handle(&self) -> CancelHandle {
        self.cancel.clone()
    }

    /// Directory the job writes its results into.
    pub fn output_path(&self) -> &PathBuf {
        &self.output_path
    }

    /// Number of parallel workers the job was started with.
    pub fn parallelism(&self) -> usize {
        self.parallelism
    }

    /// Blocks until the job is over and returns its result.
    ///
    /// A panic inside a local job thread (e.g. a malformed tile at the image
    /// edge) is returned as `InternalErrors::Internal` instead of being
    /// re-raised, so the calling worker survives to run the next job.
    pub fn wait(self) -> Result<JobOutput, InternalErrors> {
        (self.completion)()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AnalysisRequest {
    pub settings: ProjectSettings,
    /// Directory the project file lives in; results go below it.
    pub project_path: PathBuf,
    pub job_name: Option<String>,
    /// Worker count override; `None` picks it from the backend host's CPU
    /// cores and RAM.
    pub threads: Option<usize>,
    /// Run only the dataset steps, on a copy of this earlier analysis's
    /// results (its `.evadb`, in the project's `results` folder) - no image
    /// is analysed. `None`: a full analysis.
    #[serde(default)]
    pub base_results: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(breakpoints: Vec<Breakpoint>, debugger: bool, whole_image: bool) -> PreviewRequest {
        PreviewRequest {
            settings: ProjectSettings::default(),
            project_path: PathBuf::new(),
            viewport: PreviewViewport::default(),
            breakpoints,
            max_visible_tiles: None,
            breakpoint_tiles: 1,
            whole_image,
            script_debugger: debugger.then(|| Arc::new(DebugSession::new(vec![], |_| {}))),
        }
    }

    #[test]
    fn without_a_debugger_the_first_stop_shows_and_the_whole_image_has_none() {
        use evanalyzer_cfg::core_types::{BreakPlace, PipelineId, StepId};
        let at = |step, kind| Breakpoint {
            place: BreakPlace::step(PipelineId(1), vec![StepId(step)]),
            kind,
        };
        let stops = vec![at(1, BreakKind::Stop), at(2, BreakKind::Stop)];
        assert_eq!(
            preview(stops.clone(), true, false).breakpoints_to_run(),
            stops,
            "a debugger waits at them"
        );
        assert_eq!(
            preview(stops.clone(), false, false).breakpoints_to_run(),
            [at(1, BreakKind::Show), at(2, BreakKind::Stop)],
            "a server's preview can't wait"
        );
        let with_show = vec![at(1, BreakKind::Stop), at(3, BreakKind::Show)];
        assert_eq!(
            preview(with_show.clone(), false, false).breakpoints_to_run(),
            with_show,
            "one Show at a time"
        );
        assert!(preview(stops, true, true).breakpoints_to_run().is_empty());
    }

    #[test]
    fn cancel_handle_clones_share_one_flag() {
        let handle = CancelHandle::new(Arc::new(AtomicBool::new(false)));
        let clone = handle.clone();
        assert!(!handle.is_cancelled());
        clone.cancel();
        assert!(handle.is_cancelled());
    }

    #[test]
    fn a_callback_cancel_handle_runs_its_callback_and_reports_cancelled() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let handle = CancelHandle::with_callback(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!handle.is_cancelled());
        handle.clone().cancel();
        assert!(handle.is_cancelled());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_analysis_request_without_base_results_is_a_full_analysis() {
        let request = AnalysisRequest {
            settings: ProjectSettings::default(),
            project_path: PathBuf::from("/data/project"),
            job_name: Some("run".into()),
            threads: Some(2),
            base_results: Some(PathBuf::from("/data/project/results/a.evadb")),
        };
        let mut json = serde_json::to_value(&request).unwrap();
        json.as_object_mut().unwrap().remove("base_results");

        let parsed: AnalysisRequest = serde_json::from_value(json).unwrap();

        assert_eq!(parsed.base_results, None);
        assert_eq!(parsed.project_path, request.project_path);
        assert_eq!(parsed.job_name.as_deref(), Some("run"));
        assert_eq!(parsed.threads, Some(2));
    }
}

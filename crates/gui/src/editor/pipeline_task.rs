//! # pipeline_task
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::path::PathBuf;

use evanalyzer_cfg::{core_types::Breakpoint, settings::project_settings::ProjectSettings};

#[derive(Debug, Default)]
pub struct PipelineTask {
    pub project_settings: ProjectSettings,
    pub project_path: PathBuf,
    pub preview: bool,
    /// A preview of the whole image, not just the part in view.
    pub whole_image: bool,
    /// The breakpoints of a preview (docs/breakpoints_plan.md).
    pub breakpoints: Vec<Breakpoint>,
    /// Optional user-chosen name for a full (non-preview) run, forwarded to
    /// `generate_analyze_job_from_project_settings`. Ignored for preview runs.
    pub job_name: Option<String>,
    /// Instead of starting an analysis, follow the one with this id that is
    /// already running on the server (started before this window existed,
    /// or before the connection dropped).
    pub attach: Option<String>,
    /// Run only the dataset steps, on a copy of this earlier analysis's
    /// results database - see `AnalysisRequest::base_results`.
    pub base_results: Option<PathBuf>,
    /// The preview's debugger, when a Stop is set (or run to cursor asks).
    pub script_debugger: Option<std::sync::Arc<evanalyzer_app::jobs::DebugSession>>,
}

impl PipelineTask {}

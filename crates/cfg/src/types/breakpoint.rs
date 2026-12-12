//! # breakpoint
//!
//! The breakpoints of a preview run (docs/breakpoints_plan.md) - part of
//! what a front end sends to `evanalyzer_app::job::start_preview`, so they
//! live here rather than in core (see `events.rs` for the same reasoning on
//! the response side).
//!
//! A breakpoint is a place - a pipeline step, a step inside a module, or a
//! line of a Script step - and a kind: Stop pauses the run there, Show
//! keeps the image there to compare and the run goes on. Steps and lines
//! work alike and mix: one run order, one debugger.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::types::ids::{PipelineId, StepId};
use serde::{Deserialize, Serialize};

/// What a breakpoint does when the run gets there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BreakKind {
    /// The run pauses there (a preview's debugger: continue, step, stop).
    Stop,
    /// The image there is kept to compare with the original; the run goes
    /// on. One at a time.
    Show,
}

/// Where a breakpoint is.
#[derive(Clone, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub struct BreakPlace {
    pub pipeline_id: PipelineId,
    /// The pipeline's step, then the id of a step inside the module that
    /// step is, and so on - so the breakpoint stays on its step when steps
    /// are inserted, moved or removed. A step place means after the step
    /// (after a whole module on a module step).
    pub path: Vec<StepId>,
    /// A line of the Script step at `path` (before it runs); `None`: the
    /// step itself.
    #[serde(default)]
    pub line: Option<u32>,
}

impl BreakPlace {
    /// After step `path` of pipeline `pipeline_id`.
    pub fn step(pipeline_id: PipelineId, path: Vec<StepId>) -> Self {
        Self {
            pipeline_id,
            path,
            line: None,
        }
    }

    /// Before line `line` of the Script step at `path`.
    pub fn line(pipeline_id: PipelineId, path: Vec<StepId>, line: u32) -> Self {
        Self {
            pipeline_id,
            path,
            line: Some(line),
        }
    }

    /// How deep it is in the run: 1 for a pipeline step, one more per
    /// module level, one more for a line (inside its step).
    pub fn depth(&self) -> usize {
        self.path.len() + usize::from(self.line.is_some())
    }
}

/// A breakpoint: a place and what happens there.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Breakpoint {
    pub place: BreakPlace,
    pub kind: BreakKind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_as_deep_as_its_path_and_a_line_one_more() {
        let step = BreakPlace::step(PipelineId(1), vec![StepId(4)]);
        assert_eq!(step.depth(), 1);
        let inner = BreakPlace::step(PipelineId(1), vec![StepId(4), StepId(2)]);
        assert_eq!(inner.depth(), 2);
        let line = BreakPlace::line(PipelineId(1), vec![StepId(4)], 9);
        assert_eq!(line.depth(), 2);
    }
}

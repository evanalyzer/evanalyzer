//! # script_debug
//!
//! The Script step's debugger in a preview (R49, Stop): the script pauses
//! before a line, the front end gets what is there (line, variables, the
//! images) and answers how to go on - continue, step over, step into or
//! stop. The script's thread waits for the answer; cancelling the preview
//! ends the wait. Run to cursor (R47) is a one-off Stop line: from a pause
//! the script steps on by itself until it gets there (or to a Stop line).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::ImageContainer;
use crate::pipeline::pipeline_context::ShownImage;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How a paused script goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugStep {
    /// To the next Stop line.
    Continue,
    /// To the next line of this function (or its caller).
    StepOver,
    /// To the next line, inside a called function too.
    StepInto,
    /// To the next line of the caller (at the top level: to the next Stop
    /// line).
    StepOut,
    /// The run ends.
    Stop,
}

/// A name bound where the script paused, for the Variables panel.
#[derive(Debug, Clone, PartialEq)]
pub struct PausedVariable {
    pub name: String,
    pub type_name: String,
    /// Its `repr`, at most [`VALUE_CHARS`] characters.
    pub value: String,
}

/// The longest value text sent to the Variables panel.
pub const VALUE_CHARS: usize = 200;

/// What the front end shows while the script waits.
#[derive(Clone)]
pub struct ScriptPaused {
    pub line: u32,
    /// The function paused in (`<script>` at the top level).
    pub function: String,
    /// A Stop line (else a step).
    pub at_breakpoint: bool,
    pub variables: Vec<PausedVariable>,
    /// The image variables, by name.
    pub images: Vec<ShownImage>,
    /// The step's image as it is now.
    pub image: Arc<ImageContainer>,
    pub tile_offset_x: usize,
    pub tile_offset_y: usize,
    pub tile_width: usize,
    pub tile_height: usize,
    pub nr_bits: u16,
}

/// One preview's debugger: the lines that stop, where a pause is reported
/// and the answer to it.
pub struct DebugSession {
    stop_lines: Vec<u32>,
    /// Run to cursor (R47): the line to pause at next; 0 none.
    run_to: AtomicU32,
    answer: Mutex<Option<DebugStep>>,
    answered: Condvar,
    on_pause: Box<dyn Fn(ScriptPaused) + Send + Sync>,
}

impl std::fmt::Debug for DebugSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugSession")
            .field("stop_lines", &self.stop_lines)
            .finish_non_exhaustive()
    }
}

impl DebugSession {
    /// Stops before `stop_lines`; `on_pause` hears of each pause (on the
    /// script's thread - it must not wait itself).
    pub fn new(
        stop_lines: Vec<u32>,
        on_pause: impl Fn(ScriptPaused) + Send + Sync + 'static,
    ) -> Self {
        Self {
            stop_lines,
            run_to: AtomicU32::new(0),
            answer: Mutex::new(None),
            answered: Condvar::new(),
            on_pause: Box::new(on_pause),
        }
    }

    pub fn stops_at(&self, line: u32) -> bool {
        self.stop_lines.contains(&line) || self.run_to.load(Ordering::Relaxed) == line
    }

    /// Run to cursor (R47): the next pause is before `line` (or at a Stop
    /// line on the way). From a pause, answer [`DebugStep::StepInto`]:
    /// the script steps on by itself until then.
    pub fn run_to(&self, line: u32) {
        self.run_to.store(line, Ordering::Relaxed);
    }

    /// The front end's answer to the pause.
    pub fn answer(&self, step: DebugStep) {
        *self.answer.lock().expect("Poisoned") = Some(step);
        self.answered.notify_all();
    }

    /// Reports `paused` and waits for the answer - [`DebugStep::Stop`] once
    /// `cancel` is set.
    pub(crate) fn wait(&self, paused: ScriptPaused, cancel: Option<&AtomicBool>) -> DebugStep {
        // Running to the cursor: on until its line or a Stop line.
        let target = self.run_to.load(Ordering::Relaxed);
        if target != 0 {
            if paused.line != target && !self.stop_lines.contains(&paused.line) {
                return DebugStep::StepInto;
            }
            self.run_to.store(0, Ordering::Relaxed);
        }
        *self.answer.lock().expect("Poisoned") = None;
        (self.on_pause)(paused);
        let mut answer = self.answer.lock().expect("Poisoned");
        loop {
            if let Some(step) = answer.take() {
                return step;
            }
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return DebugStep::Stop;
            }
            answer = self
                .answered
                .wait_timeout(answer, Duration::from_millis(100))
                .expect("Poisoned")
                .0;
        }
    }
}

/// `text` cut to [`VALUE_CHARS`] characters (an ellipsis marks the cut).
pub(crate) fn short_value(text: String) -> String {
    match text.char_indices().nth(VALUE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_values_are_cut() {
        assert_eq!(short_value("abc".into()), "abc");
        let long = "x".repeat(VALUE_CHARS + 5);
        let cut = short_value(long);
        assert_eq!(cut.chars().count(), VALUE_CHARS + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_cancelled_preview_ends_the_wait() {
        let session = DebugSession::new(vec![3], |_| {});
        let cancel = AtomicBool::new(true);
        let image = Arc::new(ImageContainer::F32Gray(crate::image::ManagedImage {
            data: crate::image::Image::new(
                crate::image::ImageSize {
                    width: 1,
                    height: 1,
                },
                vec![0.0],
            )
            .unwrap(),
            tile_offset: crate::image::Point2d::default(),
            plane: None,
            dimensionality: crate::ImageDimensionality::Planar,
        }));
        let paused = ScriptPaused {
            line: 3,
            function: "<script>".into(),
            at_breakpoint: true,
            variables: vec![],
            images: vec![],
            image,
            tile_offset_x: 0,
            tile_offset_y: 0,
            tile_width: 1,
            tile_height: 1,
            nr_bits: 8,
        };
        assert_eq!(session.wait(paused, Some(&cancel)), DebugStep::Stop);
        assert!(session.stops_at(3) && !session.stops_at(4));
    }
}

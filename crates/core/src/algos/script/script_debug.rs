//! # script_debug
//!
//! A preview's debugger (docs/breakpoints_plan.md): the run pauses after a
//! pipeline step or before a line of a Script step, the front end gets what
//! is there (the place, the image, a line's variables) and answers how to
//! go on - continue, step over, step into, step out or stop. The paused
//! tile's thread waits for the answer; cancelling the preview ends the
//! wait. Steps and lines are one run order: a step is one level deeper per
//! module around it, a line one deeper than its step and one more per call.
//! Run to cursor (R47) is a one-off Stop: the run steps on by itself until
//! it gets there (or to a Stop on the way).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::ImageContainer;
use crate::pipeline::pipeline_context::ShownImage;
use evanalyzer_cfg::core_types::{BreakPlace, PipelineId, StepId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How a paused run goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugStep {
    /// To the next Stop.
    Continue,
    /// To the next step or line at this level (or one around it).
    StepOver,
    /// To the next step or line, inside a module, Script step or function
    /// too.
    StepInto,
    /// To the next step or line around this one: after the module, after
    /// the Script step, back in the caller.
    StepOut,
    /// The run ends (cancelled).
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

/// What the front end shows while the run waits.
#[derive(Clone)]
pub struct Paused {
    /// After a step (`line` `None`) or before a line of a Script step.
    pub place: BreakPlace,
    /// The function paused in (`<script>` at a script's top level, empty
    /// after a step).
    pub function: String,
    /// At a Stop (else a step of the debugger).
    pub at_breakpoint: bool,
    /// A line's variables (none after a step).
    pub variables: Vec<PausedVariable>,
    /// A line's image variables, by name.
    pub images: Vec<ShownImage>,
    /// The image as it is now.
    pub image: Arc<ImageContainer>,
    /// The label maps after a step, if the pipeline made them by then.
    pub segmentation: Option<Arc<crate::image::Image<u32, 1>>>,
    pub instances: Option<Arc<crate::image::Image<u32, 1>>>,
    /// The channel the paused pipeline starts from, if it is one.
    pub channel_idx: Option<i32>,
    pub tile_offset_x: usize,
    pub tile_offset_y: usize,
    pub tile_width: usize,
    pub tile_height: usize,
    pub nr_bits: u16,
}

/// Where the run pauses next, besides the Stops (by depth, see the module
/// docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    None,
    Into,
    /// At a place at most this deep.
    Over(usize),
    /// At a place less deep.
    Out(usize),
}

impl Request {
    fn wants(self, depth: usize) -> bool {
        match self {
            Request::None => false,
            Request::Into => true,
            Request::Over(d) => depth <= d,
            Request::Out(d) => depth < d,
        }
    }
}

/// One preview's debugger: the Stops, where a pause is reported and the
/// answer to it.
pub struct DebugSession {
    /// Changed while paused by [`DebugSession::set_stops`].
    stops: Mutex<Vec<BreakPlace>>,
    /// Run to cursor (R47): the place to pause at next.
    run_to: Mutex<Option<BreakPlace>>,
    request: Mutex<Request>,
    answer: Mutex<Option<DebugStep>>,
    answered: Condvar,
    on_pause: Box<dyn Fn(Paused) + Send + Sync>,
}

impl std::fmt::Debug for DebugSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugSession")
            .field("stops", &*self.stops.lock().expect("Poisoned"))
            .finish_non_exhaustive()
    }
}

/// `place` is at `pipeline_id`, `path`, `line`.
fn is_at(place: &BreakPlace, pipeline_id: PipelineId, path: &[StepId], line: Option<u32>) -> bool {
    place.pipeline_id == pipeline_id && place.line == line && place.path == path
}

impl DebugSession {
    /// Pauses at `stops`; `on_pause` hears of each pause (on the paused
    /// tile's thread - it must not wait itself).
    pub fn new(stops: Vec<BreakPlace>, on_pause: impl Fn(Paused) + Send + Sync + 'static) -> Self {
        Self {
            stops: Mutex::new(stops),
            run_to: Mutex::new(None),
            request: Mutex::new(Request::None),
            answer: Mutex::new(None),
            answered: Condvar::new(),
            on_pause: Box::new(on_pause),
        }
    }

    /// A Stop (or the run-to place) is at `pipeline_id`, `path`, `line`.
    pub fn stops_at(&self, pipeline_id: PipelineId, path: &[StepId], line: Option<u32>) -> bool {
        self.stops
            .lock()
            .expect("Poisoned")
            .iter()
            .any(|p| is_at(p, pipeline_id, path, line))
            || self
                .run_to
                .lock()
                .expect("Poisoned")
                .as_ref()
                .is_some_and(|p| is_at(p, pipeline_id, path, line))
    }

    /// The Stop lines of the Script step at `path`.
    pub(crate) fn stop_lines(&self, pipeline_id: PipelineId, path: &[StepId]) -> Vec<u32> {
        let mut lines: Vec<u32> = self
            .stops
            .lock()
            .expect("Poisoned")
            .iter()
            .filter(|p| p.pipeline_id == pipeline_id && p.path == path)
            .filter_map(|p| p.line)
            .collect();
        if let Some(p) = self.run_to.lock().expect("Poisoned").as_ref()
            && p.pipeline_id == pipeline_id
            && p.path == path
            && let Some(line) = p.line
        {
            lines.push(line);
        }
        lines
    }

    /// Whether the run pauses after step `path` (`path.len()` deep).
    pub(crate) fn pauses_after(&self, pipeline_id: PipelineId, path: &[StepId]) -> bool {
        self.request.lock().expect("Poisoned").wants(path.len())
            || self.stops_at(pipeline_id, path, None)
    }

    /// Whether a script at `depth` (its lines') starts stepping: the
    /// debugger steps into it.
    pub(crate) fn steps_into(&self, depth: usize) -> bool {
        self.request.lock().expect("Poisoned").wants(depth)
    }

    /// The Stops changed while the run waits: it goes on with these (no
    /// new run - a script re-reads its lines after each pause).
    pub fn set_stops(&self, stops: Vec<BreakPlace>) {
        *self.stops.lock().expect("Poisoned") = stops;
    }

    /// Run to cursor (R47): the next pause is at `place` (or at a Stop on
    /// the way). From a pause, answer [`DebugStep::StepInto`]: the run
    /// steps on by itself until then.
    pub fn run_to(&self, place: BreakPlace) {
        *self.run_to.lock().expect("Poisoned") = Some(place);
    }

    /// The front end's answer to the pause.
    pub fn answer(&self, step: DebugStep) {
        *self.answer.lock().expect("Poisoned") = Some(step);
        self.answered.notify_all();
    }

    /// Reports `paused` (`depth` deep in the run) and waits for the answer
    /// - [`DebugStep::Stop`] once `cancel` is set.
    pub(crate) fn wait(
        &self,
        paused: Paused,
        depth: usize,
        cancel: Option<&AtomicBool>,
    ) -> DebugStep {
        let step = self.wait_answer(paused, cancel);
        *self.request.lock().expect("Poisoned") = match step {
            DebugStep::Continue | DebugStep::Stop => Request::None,
            DebugStep::StepOver => Request::Over(depth),
            DebugStep::StepInto => Request::Into,
            DebugStep::StepOut => Request::Out(depth),
        };
        step
    }

    fn wait_answer(&self, paused: Paused, cancel: Option<&AtomicBool>) -> DebugStep {
        // Running to the cursor: on until its place or a Stop.
        {
            let mut run_to = self.run_to.lock().expect("Poisoned");
            if let Some(target) = run_to.as_ref() {
                let here = &paused.place;
                if target != here
                    && !self
                        .stops
                        .lock()
                        .expect("Poisoned")
                        .iter()
                        .any(|p| is_at(p, here.pipeline_id, &here.path, here.line))
                {
                    return DebugStep::StepInto;
                }
                *run_to = None;
            }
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

    fn one_pixel() -> Arc<ImageContainer> {
        Arc::new(ImageContainer::F32Gray(crate::image::ManagedImage {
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
        }))
    }

    fn paused(place: BreakPlace) -> Paused {
        Paused {
            place,
            function: String::new(),
            at_breakpoint: true,
            variables: vec![],
            images: vec![],
            image: one_pixel(),
            segmentation: None,
            instances: None,
            channel_idx: None,
            tile_offset_x: 0,
            tile_offset_y: 0,
            tile_width: 1,
            tile_height: 1,
            nr_bits: 8,
        }
    }

    #[test]
    fn a_cancelled_preview_ends_the_wait() {
        let line = BreakPlace::line(PipelineId(1), vec![StepId(2)], 3);
        let session = DebugSession::new(vec![line.clone()], |_| {});
        let cancel = AtomicBool::new(true);
        assert_eq!(
            session.wait(paused(line), 2, Some(&cancel)),
            DebugStep::Stop
        );
        assert!(session.stops_at(PipelineId(1), &[StepId(2)], Some(3)));
        assert!(!session.stops_at(PipelineId(1), &[StepId(2)], Some(4)));
        assert!(!session.stops_at(PipelineId(1), &[StepId(2)], None));
        assert_eq!(session.stop_lines(PipelineId(1), &[StepId(2)]), vec![3]);
    }

    /// Answers each pause with the next of `answers`.
    fn answering(stops: Vec<BreakPlace>, answers: Vec<DebugStep>) -> Arc<DebugSession> {
        let answers = Mutex::new(answers.into_iter());
        let session: Arc<Mutex<Option<Arc<DebugSession>>>> = Arc::default();
        let slot = session.clone();
        let s = Arc::new(DebugSession::new(stops, move |_| {
            if let Some(s) = slot.lock().unwrap().as_ref()
                && let Some(a) = answers.lock().unwrap().next()
            {
                s.answer(a);
            }
        }));
        *session.lock().unwrap() = Some(s.clone());
        s
    }

    #[test]
    fn stops_set_while_paused_count_from_then_on() {
        let p = PipelineId(1);
        let session = DebugSession::new(vec![BreakPlace::step(p, vec![StepId(2)])], |_| {});
        session.set_stops(vec![BreakPlace::line(p, vec![StepId(3)], 7)]);
        assert!(!session.pauses_after(p, &[StepId(2)]));
        assert!(session.stops_at(p, &[StepId(3)], Some(7)));
        assert_eq!(session.stop_lines(p, &[StepId(3)]), vec![7]);
    }

    #[test]
    fn stepping_pauses_by_depth() {
        let p = PipelineId(1);
        let module = BreakPlace::step(p, vec![StepId(4)]);
        let s = answering(vec![], vec![DebugStep::StepOver]);
        // Not asked: only a Stop pauses.
        assert!(!s.pauses_after(p, &[StepId(4)]));
        assert_eq!(s.wait(paused(module.clone()), 1, None), DebugStep::StepOver);
        // Over at depth 1: the next step, not the steps inside a module.
        assert!(s.pauses_after(p, &[StepId(5)]));
        assert!(!s.pauses_after(p, &[StepId(5), StepId(1)]));
        assert!(!s.steps_into(2), "a script's lines are one deeper");

        let s = answering(vec![], vec![DebugStep::StepInto]);
        s.wait(paused(module.clone()), 1, None);
        assert!(s.pauses_after(p, &[StepId(5), StepId(1)]));
        assert!(s.steps_into(2));

        let s = answering(vec![], vec![DebugStep::StepOut]);
        s.wait(paused(BreakPlace::line(p, vec![StepId(4)], 7)), 2, None);
        assert!(
            s.pauses_after(p, &[StepId(4)]),
            "out of a script: after its step"
        );

        let s = answering(vec![], vec![DebugStep::Continue]);
        s.wait(paused(module), 1, None);
        assert!(!s.pauses_after(p, &[StepId(5)]));
    }

    #[test]
    fn run_to_steps_on_until_its_place() {
        let p = PipelineId(1);
        let s = answering(vec![], vec![DebugStep::Continue]);
        let target = BreakPlace::step(p, vec![StepId(6)]);
        s.run_to(target.clone());
        assert!(s.stops_at(p, &[StepId(6)], None));
        // Elsewhere it steps on by itself, without asking.
        assert_eq!(
            s.wait(paused(BreakPlace::step(p, vec![StepId(5)])), 1, None),
            DebugStep::StepInto
        );
        assert_eq!(s.wait(paused(target), 1, None), DebugStep::Continue);
        assert!(!s.stops_at(p, &[StepId(6)], None), "a one-off");
    }
}

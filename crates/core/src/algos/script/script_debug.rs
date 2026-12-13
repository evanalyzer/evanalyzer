//! # script_debug
//!
//! A preview's debugger (docs/breakpoints_plan.md): the run pauses after a
//! pipeline step or a line of a Script step, the front end gets what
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
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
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
    /// After a step (`line` `None`) or after what a line of a Script step
    /// called. The variables are the script's as it built the pipeline.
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
    /// After a whole-image command (every tile is done): the whole image's
    /// objects as they are now. The image is then the breakpoint tile's
    /// last one. `None` while the tiles run.
    pub objects: Option<Vec<ObjectMetricSettings>>,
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

/// The place a run is at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DebugPlace<'a> {
    pub pipeline_id: PipelineId,
    pub path: &'a [StepId],
    /// At a line of the Script step: the lines (after, until] whose
    /// breakpoints act here - the line itself and those before it that call
    /// no command, where the run never is.
    pub line: Option<(u32, u32)>,
}

impl DebugPlace<'_> {
    /// Whether the breakpoint at `place` acts here.
    pub(crate) fn has(&self, place: &BreakPlace) -> bool {
        place.pipeline_id == self.pipeline_id
            && place.path == self.path
            && match (place.line, self.line) {
                (None, None) => true,
                (Some(line), Some((after, until))) => line > after && line <= until,
                _ => false,
            }
    }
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

    /// Where the run pauses: its Stops and the run-to place.
    pub fn stops(&self) -> Vec<BreakPlace> {
        let mut stops = self.stops.lock().expect("Poisoned").clone();
        stops.extend(self.run_to.lock().expect("Poisoned").clone());
        stops
    }

    /// A Stop (or the run-to place) acts `here`.
    pub(crate) fn stops_at(&self, here: &DebugPlace) -> bool {
        self.stop_at(here)
            || self
                .run_to
                .lock()
                .expect("Poisoned")
                .as_ref()
                .is_some_and(|p| here.has(p))
    }

    fn stop_at(&self, here: &DebugPlace) -> bool {
        self.stops
            .lock()
            .expect("Poisoned")
            .iter()
            .any(|p| here.has(p))
    }

    /// Whether the run pauses `here`, `depth` deep.
    pub(crate) fn pauses_after(&self, here: &DebugPlace, depth: usize) -> bool {
        self.request.lock().expect("Poisoned").wants(depth) || self.stops_at(here)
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
        here: &DebugPlace,
        depth: usize,
        cancel: Option<&AtomicBool>,
    ) -> DebugStep {
        let step = self.wait_answer(paused, here, cancel);
        *self.request.lock().expect("Poisoned") = match step {
            DebugStep::Continue | DebugStep::Stop => Request::None,
            DebugStep::StepOver => Request::Over(depth),
            DebugStep::StepInto => Request::Into,
            DebugStep::StepOut => Request::Out(depth),
        };
        step
    }

    fn wait_answer(
        &self,
        paused: Paused,
        here: &DebugPlace,
        cancel: Option<&AtomicBool>,
    ) -> DebugStep {
        // Running to the cursor: on until its place or a Stop.
        {
            let mut run_to = self.run_to.lock().expect("Poisoned");
            if let Some(target) = run_to.as_ref() {
                if !here.has(target) && !self.stop_at(here) {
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
            objects: None,
            channel_idx: None,
            tile_offset_x: 0,
            tile_offset_y: 0,
            tile_width: 1,
            tile_height: 1,
            nr_bits: 8,
        }
    }

    /// The place after step `path`, or at `line` of it.
    fn at<'a>(path: &'a [StepId], line: Option<(u32, u32)>) -> DebugPlace<'a> {
        DebugPlace {
            pipeline_id: PipelineId(1),
            path,
            line,
        }
    }

    #[test]
    fn a_cancelled_preview_ends_the_wait() {
        let line = BreakPlace::line(PipelineId(1), vec![StepId(2)], 3);
        let session = DebugSession::new(vec![line.clone()], |_| {});
        let cancel = AtomicBool::new(true);
        let path = [StepId(2)];
        assert_eq!(
            session.wait(paused(line), &at(&path, Some((2, 3))), 2, Some(&cancel)),
            DebugStep::Stop
        );
    }

    /// A breakpoint acts at its line, or at the next one that calls a
    /// command.
    #[test]
    fn a_line_stop_acts_at_the_next_line_the_run_gets_to() {
        let stop = |line| {
            DebugSession::new(
                vec![BreakPlace::line(PipelineId(1), vec![StepId(2)], line)],
                |_| {},
            )
        };
        let path = [StepId(2)];
        let here = at(&path, Some((3, 7)));
        assert!(stop(7).stops_at(&here));
        assert!(stop(4).stops_at(&here), "line 4 calls nothing");
        assert!(!stop(3).stops_at(&here), "it has commands of its own");
        assert!(!stop(8).stops_at(&here));
        assert!(!stop(7).stops_at(&at(&path, None)), "not the step's end");
        assert!(!stop(7).stops_at(&at(&[StepId(3)], Some((3, 7)))));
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
        assert!(!session.pauses_after(&at(&[StepId(2)], None), 1));
        assert!(session.pauses_after(&at(&[StepId(3)], Some((6, 7))), 2));
    }

    #[test]
    fn stepping_pauses_by_depth() {
        let p = PipelineId(1);
        let module = BreakPlace::step(p, vec![StepId(4)]);
        let (four, five) = ([StepId(4)], [StepId(5)]);
        let here = at(&four, None);
        let s = answering(vec![], vec![DebugStep::StepOver]);
        // Not asked: only a Stop pauses.
        assert!(!s.pauses_after(&here, 1));
        assert_eq!(
            s.wait(paused(module.clone()), &here, 1, None),
            DebugStep::StepOver
        );
        // Over at depth 1: the next step, not what is inside it.
        assert!(s.pauses_after(&at(&five, None), 1));
        assert!(!s.pauses_after(&at(&[StepId(5), StepId(1)], None), 2));
        assert!(!s.pauses_after(&at(&five, Some((0, 1))), 2));

        let s = answering(vec![], vec![DebugStep::StepInto]);
        s.wait(paused(module.clone()), &here, 1, None);
        assert!(s.pauses_after(&at(&[StepId(5), StepId(1)], None), 2));
        assert!(s.pauses_after(&at(&five, Some((0, 1))), 2));

        let s = answering(vec![], vec![DebugStep::StepOut]);
        let line = BreakPlace::line(p, vec![StepId(4)], 7);
        s.wait(paused(line), &at(&four, Some((6, 7))), 2, None);
        assert!(!s.pauses_after(&at(&four, Some((7, 8))), 2));
        assert!(s.pauses_after(&here, 1), "out of a script: after its step");

        let s = answering(vec![], vec![DebugStep::Continue]);
        s.wait(paused(module), &here, 1, None);
        assert!(!s.pauses_after(&at(&five, None), 1));
    }

    #[test]
    fn run_to_steps_on_until_its_place() {
        let p = PipelineId(1);
        let s = answering(vec![], vec![DebugStep::Continue]);
        let target = BreakPlace::step(p, vec![StepId(6)]);
        let (five, six) = ([StepId(5)], [StepId(6)]);
        s.run_to(target.clone());
        assert!(s.stops_at(&at(&six, None)));
        // Elsewhere it steps on by itself, without asking.
        assert_eq!(
            s.wait(
                paused(BreakPlace::step(p, vec![StepId(5)])),
                &at(&five, None),
                1,
                None
            ),
            DebugStep::StepInto
        );
        assert_eq!(
            s.wait(paused(target), &at(&six, None), 1, None),
            DebugStep::Continue
        );
        assert!(!s.stops_at(&at(&six, None)), "a one-off");
    }
}

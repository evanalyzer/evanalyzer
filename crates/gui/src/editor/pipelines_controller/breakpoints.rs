//! # breakpoints
//!
//! The preview's breakpoints: one store for
//! pipeline steps, steps inside modules and lines of Script steps, kept in
//! RAM per project while the app runs (never in the project file). A click
//! on an empty number sets a Stop, Alt+click a Show, a right-click opens
//! the menu (Stop, Show, Remove), a click on a set one removes it. Any number of Stops, one Show (a new one moves
//! it). A Stop pauses the preview; the debugger steps on from there, from
//! step to step and into modules and scripts. The floating bar over the
//! image shows where the run waits, the buttons and all breakpoints.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-12
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{PipelinesController, step_label};
use crate::{DebugMark, DebugState, PipelinesPanelState};
use evanalyzer_cfg::core_types::{BreakKind, BreakPlace, Breakpoint, PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_settings::{PipelineStepSettings, StepContent};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Weak};

/// The pause after a click on a number before the preview runs.
pub(super) const BREAK_DEBOUNCE_MS: u64 = 350;

/// The breakpoints of one project.
#[derive(Debug, Default)]
pub(super) struct BreakStore {
    project: Option<PathBuf>,
    list: Vec<Breakpoint>,
}

/// The marks the breakpoints put on the shown steps.
#[derive(Debug, Default, PartialEq)]
pub(super) struct BreakpointMarks {
    /// Breakpoints can be set on the shown steps.
    pub(super) can_break: bool,
    /// Per shown step: 0 none, 1 Stop, 2 Show, 3 inside it (a ring).
    pub(super) marks: Vec<i32>,
    /// Per shown step: the ring's tip ("" for none).
    pub(super) tips: Vec<String>,
    /// Where the Show is now ("step 3"), "" for none.
    pub(super) show_from: String,
    /// The shown step the run waits after (-1 none).
    pub(super) paused_row: i32,
}

/// The kind a front end's number means: 1 Stop, 2 Show, else none.
pub(super) fn kind_of(kind: i32) -> Option<BreakKind> {
    match kind {
        1 => Some(BreakKind::Stop),
        2 => Some(BreakKind::Show),
        _ => None,
    }
}

/// The steps of `place` from its pipeline down (`None` where one is gone).
fn resolve<'a>(
    project: &'a ProjectSettings,
    place: &BreakPlace,
) -> Option<Vec<(usize, &'a PipelineStepSettings)>> {
    let mut steps = &project
        .pipelines
        .iter()
        .find(|p| p.id == place.pipeline_id)?
        .steps;
    let mut out = Vec::new();
    for (i, id) in place.path.iter().enumerate() {
        let (at, step) = steps.iter().enumerate().find(|(_, s)| s.id == *id)?;
        out.push((at, step));
        if i + 1 < place.path.len() {
            let StepContent::Module(instance) = &step.content else {
                return None;
            };
            steps = &project
                .modules
                .iter()
                .find(|d| d.key == instance.key)?
                .steps;
        }
    }
    Some(out)
}

/// "3", "4 › 2": the ids of `place`'s steps.
fn ids_text(place: &BreakPlace) -> String {
    place
        .path
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(" › ")
}

/// Where `place` is, for the overview: "after 3 · Threshold", "Script
/// (step 5) · line 9".
pub(super) fn place_text(project: &ProjectSettings, place: &BreakPlace) -> String {
    let ids = ids_text(place);
    let label = resolve(project, place)
        .and_then(|steps| steps.last().map(|(_, s)| step_label(project, s)))
        .unwrap_or_default();
    match (place.line, label.is_empty()) {
        (None, false) => format!("after {ids} · {label}"),
        (None, true) => format!("after {ids}"),
        (Some(line), false) => format!("{label} (step {ids}) · line {line}"),
        (Some(line), true) => format!("step {ids} · line {line}"),
    }
}

/// Where `place` is, short: "step 3", "line 6 of step 5".
pub(super) fn place_short(place: &BreakPlace) -> String {
    match place.line {
        None => format!("step {}", ids_text(place)),
        Some(line) => format!("line {line} of step {}", ids_text(place)),
    }
}

/// Where `place` is in the run: the pipeline's place, its steps' places,
/// the line (a step's own place is after its lines).
fn run_order(project: &ProjectSettings, place: &BreakPlace) -> Vec<usize> {
    let mut key = vec![
        project
            .pipelines
            .iter()
            .position(|p| p.id == place.pipeline_id)
            .unwrap_or(usize::MAX),
    ];
    match resolve(project, place) {
        Some(steps) => key.extend(steps.iter().map(|(at, _)| *at)),
        None => key.push(usize::MAX),
    }
    key.push(place.line.map_or(usize::MAX, |l| l as usize));
    key
}

/// [`BreakpointMarks`] for the steps shown at `shown` (the ids of the
/// module steps opened from the pipeline down to them; `None`: a module
/// not viewed from a pipeline step, where no breakpoint can be set).
pub(super) fn breakpoint_marks(
    project: &ProjectSettings,
    pipeline_id: PipelineId,
    steps: &[PipelineStepSettings],
    shown: Option<&[StepId]>,
    breakpoints: &[Breakpoint],
    paused: Option<&BreakPlace>,
) -> BreakpointMarks {
    let show_from = breakpoints
        .iter()
        .find(|b| b.kind == BreakKind::Show)
        .map(|b| place_short(&b.place))
        .unwrap_or_default();
    let Some(shown) = shown else {
        return BreakpointMarks {
            show_from,
            paused_row: -1,
            ..Default::default()
        };
    };
    let mut marks = BreakpointMarks {
        can_break: true,
        show_from,
        paused_row: -1,
        ..Default::default()
    };
    for (row, step) in steps.iter().enumerate() {
        let mut full = shown.to_vec();
        full.push(step.id);
        let here = |b: &&Breakpoint| b.place.pipeline_id == pipeline_id;
        let own = breakpoints
            .iter()
            .filter(here)
            .find(|b| b.place.line.is_none() && b.place.path == full);
        let inside: Vec<&Breakpoint> = breakpoints
            .iter()
            .filter(here)
            .filter(|b| {
                b.place.path.starts_with(&full)
                    && (b.place.path.len() > full.len() || b.place.line.is_some())
            })
            .collect();
        let (mark, tip) = match (own, inside.is_empty()) {
            (Some(b), _) => (if b.kind == BreakKind::Stop { 1 } else { 2 }, String::new()),
            (None, false) => (3, inside_tip(project, &inside)),
            (None, true) => (0, String::new()),
        };
        marks.marks.push(mark);
        marks.tips.push(tip);
        if paused.is_some_and(|p| p.pipeline_id == pipeline_id && p.path == full) {
            marks.paused_row = row as i32;
        }
    }
    marks
}

/// The tip of a ring: "Stops at lines 4, 9 · Shows at line 6" for a
/// script, the places inside a module.
fn inside_tip(project: &ProjectSettings, inside: &[&Breakpoint]) -> String {
    let lines = |kind| {
        inside
            .iter()
            .filter(|b| b.kind == kind)
            .filter_map(|b| b.place.line)
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
    };
    if inside.iter().all(|b| b.place.line.is_some()) {
        let (stops, shows) = (lines(BreakKind::Stop), lines(BreakKind::Show));
        let mut parts = Vec::new();
        if !stops.is_empty() {
            let s = if stops.len() == 1 { "line" } else { "lines" };
            parts.push(format!("Stops at {s} {}", stops.join(", ")));
        }
        if !shows.is_empty() {
            parts.push(format!("Shows at line {}", shows.join(", ")));
        }
        return parts.join(" · ");
    }
    let places: Vec<String> = inside
        .iter()
        .map(|b| {
            let kind = if b.kind == BreakKind::Stop {
                "stop"
            } else {
                "show"
            };
            format!("{kind} {}", place_text(project, &b.place))
        })
        .collect();
    format!("Breakpoints inside: {}", places.join(" · "))
}

impl PipelinesController {
    /// The open project's file (`None` unsaved).
    fn project_key(&self) -> Option<PathBuf> {
        self.app_state
            .get_project()
            .tmp_settings
            .current_project
            .clone()
    }

    /// The open project's breakpoints, in run order.
    pub(crate) fn breakpoints(&self) -> Vec<Breakpoint> {
        let key = self.project_key();
        let mut list = {
            let store = self.break_store.lock().unwrap();
            if store.project == key {
                store.list.clone()
            } else {
                Vec::new()
            }
        };
        let project = self.app_state.get_project();
        list.sort_by_cached_key(|b| run_order(&project.settings, &b.place));
        list
    }

    /// Changes the open project's breakpoints with `edit`.
    fn edit_breakpoints(&self, edit: impl FnOnce(&mut Vec<Breakpoint>)) {
        let key = self.project_key();
        let mut store = self.break_store.lock().unwrap();
        if store.project != key {
            store.project = key;
            store.list.clear();
        }
        edit(&mut store.list);
    }

    /// Sets the breakpoint at `place` (`kind` `None` removes it): a Show
    /// moves the one there was. The pause ends; the preview runs again.
    pub(crate) fn set_break(self: &Arc<Self>, place: BreakPlace, kind: Option<BreakKind>) {
        let show_of = |list: &[Breakpoint]| {
            list.iter()
                .find(|b| b.kind == BreakKind::Show)
                .map(|b| b.place.clone())
        };
        let show_before = show_of(&self.breakpoints());
        self.edit_breakpoints(|list| {
            list.retain(|b| b.place != place);
            if let Some(kind) = kind {
                if kind == BreakKind::Show {
                    list.retain(|b| b.kind != BreakKind::Show);
                }
                list.push(Breakpoint { place, kind });
            }
        });
        // Paused and only the Stops changed: the run goes on with them
        // (no new run - the user keeps their place).
        let list = self.breakpoints();
        if show_of(&list) == show_before
            && self.paused_place.lock().unwrap().is_some()
            && let Some(session) = self.debug_session.lock().unwrap().clone()
        {
            session.set_stops(
                list.iter()
                    .filter(|b| b.kind == BreakKind::Stop)
                    .map(|b| b.place.clone())
                    .collect(),
            );
            self.publish_breakpoints();
            return;
        }
        self.breakpoints_changed();
    }

    /// After the breakpoints changed: the marks, the overview; a pause is
    /// outdated (it holds the worker). With auto preview on the preview runs
    /// again after a short pause, else the toolbar's ▶ (F5) starts it.
    pub(super) fn breakpoints_changed(self: &Arc<Self>) {
        self.publish_breakpoints();
        let list = self.breakpoints();
        if !list.iter().any(|b| b.kind == BreakKind::Show) && !self.draft_shows() {
            // Its images go too (up to ~190 MB a tile).
            self.viewport_controller.clear_breakpoint();
        }
        // Another place's image: its histogram window anew.
        self.viewport_controller.set_breakpoint_histogram(None);
        self.end_debug_session();
        // With auto preview off ▶ (F5) starts it.
        if self.image_shown() && *self.auto_preview_enabled.lock().expect("Poisoned") {
            self.schedule_preview_in(BREAK_DEBOUNCE_MS);
        }
    }

    /// A number's breakpoint in the steps panel: shown step `step_id`
    /// (text) of the active pipeline; 0 removes it, 1 Stop, 2 Show.
    pub(super) fn set_step_break(self: &Arc<Self>, step_id: &str, kind: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id();
        let Ok(id) = step_id.parse::<u32>() else {
            return;
        };
        let path = {
            let project = self.app_state.get_project();
            self.shown_step_path(&project, pipeline_id as u32)
        };
        let Some(mut path) = path else {
            return;
        };
        path.push(StepId(id));
        self.set_break(
            BreakPlace::step(PipelineId(pipeline_id as u32), path),
            kind_of(kind),
        );
    }

    /// The breakpoints of step `step_id` of pipeline `pipeline_id` (and
    /// of what is inside it) go with it.
    pub(super) fn drop_breakpoints_of(self: &Arc<Self>, pipeline_id: u32, step_id: StepId) {
        let mut dropped = false;
        self.edit_breakpoints(|list| {
            let before = list.len();
            list.retain(|b| {
                !(b.place.pipeline_id.0 == pipeline_id && b.place.path.first() == Some(&step_id))
            });
            dropped = list.len() != before;
        });
        if dropped {
            self.publish_breakpoints();
        }
    }

    /// The marks of the shown pipeline's steps.
    pub(super) fn current_breakpoint_marks(&self, pipeline_id: u32) -> BreakpointMarks {
        let breakpoints = self.breakpoints();
        let paused = self.paused_place.lock().unwrap().clone();
        let project = self.app_state.get_project();
        let Some(steps) = self.shown_steps(&project, pipeline_id) else {
            return BreakpointMarks {
                paused_row: -1,
                ..Default::default()
            };
        };
        let shown = self.shown_step_path(&project, pipeline_id);
        breakpoint_marks(
            &project.settings,
            PipelineId(pipeline_id),
            steps,
            shown.as_deref(),
            &breakpoints,
            paused.as_ref(),
        )
    }

    /// Puts the breakpoints everywhere they show: the steps' marks, the
    /// script's lines, the floating bar's overview.
    pub(super) fn publish_breakpoints(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        let marks = self.current_breakpoint_marks(state.get_active_pipeline_id() as u32);
        set_breakpoint_marks(&state, marks);
        self.publish_line_marks();
        let list = self.breakpoints();
        let project = self.app_state.get_project();
        let debug = ui.global::<DebugState>();
        let rows: Vec<DebugMark> = list
            .iter()
            .map(|b| DebugMark {
                key: place_key(&b.place).into(),
                text: place_text(&project.settings, &b.place).into(),
                stop: b.kind == BreakKind::Stop,
            })
            .collect();
        debug.set_stops(list.iter().filter(|b| b.kind == BreakKind::Stop).count() as i32);
        debug.set_shows(list.iter().filter(|b| b.kind == BreakKind::Show).count() as i32);
        debug.set_marks(ModelRc::new(VecModel::from(rows)));
    }

    /// The breakpoint whose [`place_key`] is `key`.
    fn break_at_key(&self, key: &str) -> Option<Breakpoint> {
        self.breakpoints()
            .into_iter()
            .find(|b| place_key(&b.place) == key)
    }

    /// The overview's entry: its step shown and selected (a line: the
    /// step; the code editor shows its lines).
    pub(super) fn go_to_break(self: &Arc<Self>, key: &str) {
        let Some(b) = self.break_at_key(key) else {
            return;
        };
        self.reveal_place(&b.place);
    }

    /// Shows the step of `place` in the panel when it is one of the shown
    /// steps (selected), else its pipeline's step.
    fn reveal_place(&self, place: &BreakPlace) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        if state.get_active_pipeline_id() != place.pipeline_id.0 as i32 {
            return;
        }
        let project = self.app_state.get_project();
        let pipeline_id = place.pipeline_id.0;
        let (Some(steps), Some(shown)) = (
            self.shown_steps(&project, pipeline_id),
            self.shown_step_path(&project, pipeline_id),
        ) else {
            return;
        };
        let full_len = shown.len() + 1;
        if place.path.len() < full_len || !place.path.starts_with(&shown) {
            return;
        }
        let id = place.path[shown.len()];
        if let Some(row) = steps.iter().position(|s| s.id == id) {
            state.set_selected_step_id(row as i32);
        }
    }

    /// Removes the overview's Stops (`stops`) or its Show.
    pub(super) fn remove_breaks(self: &Arc<Self>, kind: BreakKind) {
        self.edit_breakpoints(|list| list.retain(|b| b.kind != kind));
        self.breakpoints_changed();
    }

    /// The code editor's step place (pipeline, path), when its script can
    /// have line breakpoints (viewed from a pipeline step).
    pub(super) fn draft_place(&self) -> Option<(PipelineId, Vec<StepId>)> {
        self.script_draft
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|d| d.place.clone())
    }

    /// A line number's breakpoint in the code editor: 0 removes it, 1
    /// Stop, 2 Show.
    pub(super) fn set_line_break(self: &Arc<Self>, line: u32, kind: i32) {
        let Some((pipeline_id, path)) = self.draft_place() else {
            return;
        };
        self.set_break(BreakPlace::line(pipeline_id, path, line), kind_of(kind));
    }

    /// The edited script's line marks in the code editor.
    pub(super) fn publish_line_marks(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let place = self.draft_place();
        let list = self.breakpoints();
        let lines = |kind: BreakKind| -> Vec<u32> {
            place.as_ref().map_or(Vec::new(), |(pipeline_id, path)| {
                list.iter()
                    .filter(|b| b.kind == kind)
                    .filter(|b| b.place.pipeline_id == *pipeline_id && b.place.path == *path)
                    .filter_map(|b| b.place.line)
                    .collect()
            })
        };
        let (stops, shows) = (lines(BreakKind::Stop), lines(BreakKind::Show));
        let last = stops.iter().chain(&shows).max().copied().unwrap_or(0) as usize;
        let mut per_line = vec![0; last];
        for l in &stops {
            per_line[*l as usize - 1] = 1;
        }
        for l in &shows {
            per_line[*l as usize - 1] = 2;
        }
        let model = |lines: Vec<i32>| -> ModelRc<i32> { Rc::new(VecModel::from(lines)).into() };
        let state = ui.global::<crate::CodeEditorState>();
        state.set_line_stops(model(stops.iter().map(|l| *l as i32).collect()));
        state.set_line_shows(model(shows.iter().map(|l| *l as i32).collect()));
        state.set_line_marks(model(per_line));
        state.set_show_from(
            list.iter()
                .find(|b| b.kind == BreakKind::Show)
                .map(|b| place_short(&b.place))
                .unwrap_or_default()
                .into(),
        );
    }

    /// The breakpoints a preview runs with: the user's; while the code
    /// editor is open and the user has no Show, a Show at the edited step
    /// (its result and its `show()` images to compare).
    pub(super) fn preview_breakpoints(&self) -> Vec<Breakpoint> {
        let mut list = self.breakpoints();
        if !list.iter().any(|b| b.kind == BreakKind::Show)
            && let Some((pipeline_id, path)) = self.draft_place()
        {
            list.push(Breakpoint {
                place: BreakPlace::step(pipeline_id, path),
                kind: BreakKind::Show,
            });
        }
        list
    }

    /// The code editor's step shows (it is open on a step that can).
    fn draft_shows(&self) -> bool {
        self.draft_place().is_some()
    }

    /// The preview's debugger: only when a Stop is set or run to cursor
    /// asks for one.
    pub(super) fn debugger_for(
        &self,
        breakpoints: &[Breakpoint],
    ) -> Option<Arc<evanalyzer_app::jobs::DebugSession>> {
        let run_to = self
            .script_draft
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|d| d.run_to.take().map(|line| (d.place.clone(), line)));
        let run_to = run_to
            .and_then(|(place, line)| place.map(|(id, path)| BreakPlace::line(id, path, line)));
        let stops: Vec<BreakPlace> = breakpoints
            .iter()
            .filter(|b| b.kind == BreakKind::Stop)
            .map(|b| b.place.clone())
            .collect();
        if stops.is_empty() && run_to.is_none() {
            *self.debug_session.lock().unwrap() = None;
            return None;
        }
        let ui = self.ui.clone();
        let viewport = self.viewport_controller.clone();
        let me = self.me.get().cloned().unwrap_or_default();
        let session = Arc::new(evanalyzer_app::jobs::DebugSession::new(
            stops,
            move |paused| {
                show_pause(&ui, &viewport, &me, paused);
            },
        ));
        if let Some(place) = run_to {
            session.run_to(place);
        }
        *self.debug_session.lock().unwrap() = Some(session.clone());
        Some(session)
    }

    /// On the UI thread: the run waits at `place` - the floating bar, the
    /// paused step's row, a line in the code editor (opened on it when it
    /// is closed).
    fn paused_at(self: &Arc<Self>, place: BreakPlace, at_line: bool) {
        *self.paused_place.lock().unwrap() = Some(place.clone());
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let debug = ui.global::<DebugState>();
        let editor = ui.global::<crate::CodeEditorState>();
        let editor_open = editor.get_is_open();
        debug.set_paused_at_line(at_line && !editor_open);
        debug.set_paused(true);
        self.publish_breakpoints();
        if at_line && !editor_open {
            self.open_editor_at(&place);
        }
    }

    /// Opens the code editor on the Script step of `place` (shown in the
    /// panel): its card opens, its script field opens the editor.
    pub(super) fn open_editor_at(&self, place: &BreakPlace) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        self.reveal_place(place);
        let project = self.app_state.get_project();
        let pipeline_id = place.pipeline_id.0;
        let Some(shown) = self.shown_step_path(&project, pipeline_id) else {
            return;
        };
        if place.path.len() != shown.len() + 1 || !place.path.starts_with(&shown) {
            return;
        }
        let state = ui.global::<PipelinesPanelState>();
        if state.get_active_pipeline_id() != pipeline_id as i32 {
            return;
        }
        let id = place.path[shown.len()];
        let debug = ui.global::<DebugState>();
        debug.set_open_script_step(id.to_string().into());
        debug.set_open_script_count(debug.get_open_script_count() + 1);
        // Its card opens (the script field is in it).
        let commands = state.get_active_commands();
        let key = id.to_string();
        if let Some((row, mut command)) = commands
            .iter()
            .enumerate()
            .find(|(_, c)| c.step_id.as_str() == key)
            .filter(|(_, c)| !c.expanded)
        {
            command.expanded = true;
            commands.set_row_data(row, command);
        }
    }

    /// The pause ended (answered, stopped or outdated).
    pub(super) fn pause_ended(&self) {
        *self.paused_place.lock().unwrap() = None;
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<DebugState>().set_paused(false);
            ui.global::<DebugState>().set_paused_at_line(false);
            ui.global::<crate::CodeEditorState>().set_paused(false);
            ui.global::<PipelinesPanelState>().set_paused_row(-1);
        }
    }
}

/// A key of `place` for the front end: "1:4/2:9" (pipeline, path, line).
fn place_key(place: &BreakPlace) -> String {
    format!(
        "{}:{}:{}",
        place.pipeline_id.0,
        place
            .path
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join("/"),
        place.line.unwrap_or(0)
    )
}

/// Puts `marks` on the shown steps.
pub(super) fn set_breakpoint_marks(state: &PipelinesPanelState<'_>, marks: BreakpointMarks) {
    state.set_module_can_break(marks.can_break);
    state.set_step_marks(ModelRc::new(VecModel::from(marks.marks)));
    state.set_step_mark_tips(ModelRc::new(VecModel::from(
        marks
            .tips
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    )));
    state.set_show_from(marks.show_from.into());
    state.set_paused_row(marks.paused_row);
}

/// Shows a pause (on the paused tile's thread): its image to compare; a
/// line's image variables and variables in the code editor; then the rest
/// on the UI thread.
pub(super) fn show_pause(
    ui: &slint::Weak<crate::AppWindow>,
    viewport: &Arc<crate::editor::viewport_controller::ViewportController>,
    me: &Weak<PipelinesController>,
    paused: evanalyzer_app::jobs::Paused,
) {
    let image_names: Vec<String> = paused.images.iter().map(|i| i.label.clone()).collect();
    viewport.add_breakpoint_tile(
        crate::editor::viewport_controller::BreakpointChannelData {
            image: paused.image.clone(),
            segmentation: paused.segmentation.clone(),
            instances: paused.instances.clone(),
            tile_offset_x: paused.tile_offset_x,
            tile_offset_y: paused.tile_offset_y,
            tile_width: paused.tile_width,
            tile_height: paused.tile_height,
            nr_bits: paused.nr_bits,
            channel_idx: paused.channel_idx,
            shown: paused.images.clone(),
        },
        true,
    );
    let variables: Vec<crate::CodeVariable> = paused
        .variables
        .iter()
        .map(|v| crate::CodeVariable {
            name: v.name.clone().into(),
            type_name: v.type_name.clone().into(),
            value: v.value.clone().into(),
            image: image_names
                .iter()
                .position(|n| *n == v.name)
                .map_or(-1, |i| i as i32),
        })
        .collect();
    if let Some(objects) = paused.objects
        && let Some(me) = me.upgrade()
        && let Some(show) = me.show_paused_objects.get()
    {
        show(objects);
    }
    let line = paused.place.line;
    let place_note = if paused.function == "<script>" || paused.function.is_empty() {
        String::new()
    } else {
        format!(" in {}()", paused.function)
    };
    let place = paused.place;
    let ui = ui.clone();
    let me = me.clone();
    crate::helper::ui_thread::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade()
            && let Some(line) = line
        {
            let state = ui.global::<crate::CodeEditorState>();
            state.set_paused_line(line as i32);
            state.set_paused_where(place_note.into());
            state.set_variables(Rc::new(VecModel::from(variables)).into());
            state.set_paused(true);
        }
        if let Some(me) = me.upgrade() {
            me.paused_at(place, line.is_some());
        }
    })
    .ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::core_types::ImageAddress;
    use evanalyzer_cfg::settings::modules::{ModuleDefinition, ModuleInstance};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_settings::PipelineSettings;

    fn command_step(id: u32, command: PipelineCommand) -> PipelineStepSettings {
        PipelineStepSettings {
            id: StepId(id),
            enabled: true,
            content: StepContent::Command(command),
            note: String::new(),
        }
    }

    /// Pipeline 1: step 1 a Script, step 2 module "M" (inner steps 1, 2).
    fn project() -> ProjectSettings {
        let mut project = ProjectSettings::default();
        project.modules.push(ModuleDefinition {
            key: "M".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![
                command_step(1, PipelineCommand::Script(Default::default())),
                command_step(2, PipelineCommand::Script(Default::default())),
            ],
            parameters: vec![],
            origin: None,
        });
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "P".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![
                command_step(1, PipelineCommand::Script(Default::default())),
                PipelineStepSettings {
                    id: StepId(2),
                    enabled: true,
                    content: StepContent::Module(ModuleInstance {
                        key: "M".into(),
                        values: Default::default(),
                    }),
                    note: String::new(),
                },
            ],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        project
    }

    fn at(path: &[u32], line: Option<u32>, kind: BreakKind) -> Breakpoint {
        let path = path.iter().map(|i| StepId(*i)).collect();
        Breakpoint {
            place: BreakPlace {
                pipeline_id: PipelineId(1),
                path,
                line,
            },
            kind,
        }
    }

    #[test]
    fn steps_show_their_kind_and_a_ring_for_breakpoints_inside() {
        let project = project();
        let steps = &project.pipelines[0].steps;
        let list = [
            at(&[1], Some(4), BreakKind::Stop),
            at(&[1], Some(9), BreakKind::Stop),
            at(&[2, 1], None, BreakKind::Show),
        ];
        let marks = breakpoint_marks(&project, PipelineId(1), steps, Some(&[]), &list, None);
        assert_eq!(marks.marks, [3, 3], "the script's lines, the module's step");
        assert_eq!(marks.tips[0], "Stops at lines 4, 9");
        assert!(marks.tips[1].starts_with("Breakpoints inside: show after 2 › 1"));
        assert_eq!(marks.show_from, "step 2 › 1");

        // Viewed inside the module: its own step's Show.
        let inner = &project.modules[0].steps;
        let paused = at(&[2, 2], None, BreakKind::Stop).place;
        let marks = breakpoint_marks(
            &project,
            PipelineId(1),
            inner,
            Some(&[StepId(2)]),
            &list,
            Some(&paused),
        );
        assert_eq!(marks.marks, [2, 0]);
        assert_eq!(marks.paused_row, 1);

        // A module opened to edit (no one use): no breakpoints.
        let marks = breakpoint_marks(&project, PipelineId(1), inner, None, &list, None);
        assert!(!marks.can_break && marks.marks.is_empty());
    }

    #[test]
    fn places_read_as_the_steps_and_lines_they_are() {
        let project = project();
        assert_eq!(
            place_text(&project, &at(&[1], Some(9), BreakKind::Stop).place),
            "Script (step 1) · line 9"
        );
        assert_eq!(
            place_text(&project, &at(&[2, 2], None, BreakKind::Stop).place),
            "after 2 › 2 · Script"
        );
        assert_eq!(
            place_short(&at(&[1], Some(6), BreakKind::Show).place),
            "line 6 of step 1"
        );
        // The run order: a step's lines before its own place, then the next step.
        let mut keys = [
            at(&[2], None, BreakKind::Stop),
            at(&[1], None, BreakKind::Stop),
            at(&[1], Some(3), BreakKind::Stop),
        ]
        .map(|b| run_order(&project, &b.place));
        keys.sort();
        assert_eq!(
            keys,
            [
                run_order(&project, &at(&[1], Some(3), BreakKind::Stop).place),
                run_order(&project, &at(&[1], None, BreakKind::Stop).place),
                run_order(&project, &at(&[2], None, BreakKind::Stop).place),
            ]
        );
    }
}

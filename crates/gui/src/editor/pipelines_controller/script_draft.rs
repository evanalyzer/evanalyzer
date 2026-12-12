//! # script_draft
//!
//! The draft preview of the code editor (R37-R39): while a Script step's
//! script is edited, the preview runs the editor's text, not yet applied.
//! The draft goes only into the preview's own copy of the settings - never
//! into the project (file) before Apply; Cancel drops it and the next
//! preview runs the applied script again. A draft runs after a pause in
//! typing, only when the check passes (the editor sends nothing else) and
//! only when its code changed - not just its comments, blank lines or
//! spacing. A new edit stops a running preview.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{PREVIEW_DEBOUNCE, PipelinesController};
use crate::PreviewRunState;
use crate::editor::code_editor_controller::code_signature;
use evanalyzer_cfg::core_types::{BreakpointMode, BreakpointSettings, StepId};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::ComponentHandle;
use std::sync::Arc;

/// The pause in typing before a draft runs (R38).
const DRAFT_DEBOUNCE_MS: u64 = 600;
/// The pause after a click on a line number before the preview runs.
const BREAK_DEBOUNCE_MS: u64 = 350;

/// A script while the project is open: the project file, its pipeline,
/// the opened module, the step and the setting.
pub(super) type ScriptKey = (
    Option<std::path::PathBuf>,
    u32,
    Option<String>,
    StepId,
    String,
);

/// The step setting the code editor edits, and its draft.
#[derive(Debug, Clone)]
pub(super) struct ScriptDraft {
    pipeline_id: u32,
    /// The opened module the step is in (its definition's key).
    module: Option<String>,
    step_id: StepId,
    param: String,
    /// The text to preview; `None` until it was edited.
    source: Option<String>,
    /// [`code_signature`] of the text the preview last got (at first the
    /// applied one): an edit that keeps it runs nothing.
    signature: String,
    /// A snapshot at the step, for a preview without a breakpoint of the
    /// user's (R40); `None` in a module opened to edit (no one use).
    breakpoint: Option<BreakpointSettings>,
    /// Its line breakpoints (R49).
    breaks: LineBreaks,
    /// Run to cursor (R47): the next preview pauses before this line once.
    run_to: Option<u32>,
}

/// A script's line breakpoints (R49): all of them, sorted, and those of
/// them that stop (the others snapshot).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LineBreaks {
    pub(super) lines: Vec<u32>,
    pub(super) stops: Vec<u32>,
}

impl LineBreaks {
    /// Like a step's breakpoint: none → Stop → Snapshot → none.
    fn cycle(&mut self, line: u32) {
        match (
            self.lines.binary_search(&line),
            self.stops.binary_search(&line),
        ) {
            (Err(i), _) => {
                self.lines.insert(i, line);
                if let Err(j) = self.stops.binary_search(&line) {
                    self.stops.insert(j, line);
                }
            }
            (Ok(_), Ok(j)) => {
                self.stops.remove(j);
            }
            (Ok(i), Err(_)) => {
                self.lines.remove(i);
            }
        }
    }
}

impl ScriptDraft {
    fn key(&self, project: Option<std::path::PathBuf>) -> ScriptKey {
        (
            project,
            self.pipeline_id,
            self.module.clone(),
            self.step_id,
            self.param.clone(),
        )
    }
}

impl PipelinesController {
    /// The code editor opened for setting `param` (now `applied`) of step
    /// `step_idx` of the steps the panel shows for `pipeline_id`.
    pub(super) fn set_script_draft_target(
        &self,
        pipeline_id: u32,
        step_idx: usize,
        param: &str,
        applied: &str,
    ) {
        let (step_id, path, project_path) = {
            let project = self.app_state.get_project();
            let step_id = self
                .shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(step_idx))
                .map(|step| step.id);
            (
                step_id,
                self.shown_step_path(&project, pipeline_id),
                project.tmp_settings.current_project.clone(),
            )
        };
        let (width, height) = *self
            .viewport_controller
            .full_image_size
            .lock()
            .expect("Poisoned");
        if let Some(ui) = self.ui.upgrade() {
            let state = ui.global::<crate::CodeEditorState>();
            // The rail of the folded steps panel lifts it (R43).
            state.set_edited_step(step_id.map_or(String::new(), |id| id.0.to_string()).into());
            // How the script runs on the shown image (R51).
            state.set_scope_note(scope_note(width, height).into());
        }
        let draft = step_id.map(|step_id| ScriptDraft {
            pipeline_id,
            module: self.open_module_key(pipeline_id),
            step_id,
            param: param.to_string(),
            source: None,
            signature: code_signature(applied),
            breakpoint: path.map(|path| {
                let mut ids = path.into_iter().chain([step_id]);
                let first = ids.next().expect("the step itself");
                BreakpointSettings {
                    pipeline_id: evanalyzer_cfg::core_types::PipelineId(pipeline_id),
                    step_id: first,
                    inner: ids.collect(),
                    mode: BreakpointMode::Snapshot,
                    lines: vec![],
                }
            }),
            breaks: LineBreaks::default(),
            run_to: None,
        });
        let draft = draft.map(|mut d| {
            d.breaks = self
                .script_line_breaks
                .lock()
                .unwrap()
                .get(&d.key(project_path))
                .cloned()
                .unwrap_or_default();
            d
        });
        self.publish_line_breaks(&draft.as_ref().map(|d| d.breaks.clone()).unwrap_or_default());
        *self.script_draft.lock().unwrap() = draft;
    }

    /// A click on line number `line` (R49): a Stop breakpoint there, then a
    /// Snapshot, then none - kept for the script while the app runs; the
    /// preview runs again (also with auto preview off).
    pub(super) fn toggle_script_line_break(self: &Arc<Self>, line: u32) {
        let project_path = self
            .app_state
            .get_project()
            .tmp_settings
            .current_project
            .clone();
        let breaks = {
            let mut draft = self.script_draft.lock().unwrap();
            let Some(draft) = draft.as_mut() else {
                return;
            };
            draft.breaks.cycle(line);
            let mut all = self.script_line_breaks.lock().unwrap();
            if draft.breaks.lines.is_empty() {
                all.remove(&draft.key(project_path));
            } else {
                all.insert(draft.key(project_path), draft.breaks.clone());
            }
            draft.breaks.clone()
        };
        self.publish_line_breaks(&breaks);
        // A breakpoint asks to see the run there: the preview runs again
        // after a short pause (a few clicks through the kinds run once),
        // with auto preview off too - else the old pause and its images
        // would stay. A pause is outdated at once: it ends now.
        self.end_debug_session();
        if self.image_shown() {
            self.schedule_preview_in(BREAK_DEBOUNCE_MS);
        }
    }

    fn publish_line_breaks(&self, breaks: &LineBreaks) {
        if let Some(ui) = self.ui.upgrade() {
            let model = |lines: &[u32]| -> slint::ModelRc<i32> {
                let lines: Vec<i32> = lines.iter().map(|l| *l as i32).collect();
                std::rc::Rc::new(slint::VecModel::from(lines)).into()
            };
            let state = ui.global::<crate::CodeEditorState>();
            state.set_line_breaks(model(&breaks.lines));
            state.set_line_stops(model(&breaks.stops));
        }
    }

    /// The edited script's Stop lines for a preview with `breakpoint`: a
    /// debugger when the breakpoint carries them (R49).
    pub(super) fn script_debugger_for(
        &self,
        breakpoint: Option<&BreakpointSettings>,
    ) -> Option<Arc<evanalyzer_app::jobs::DebugSession>> {
        let (stops, run_to) = self
            .script_draft
            .lock()
            .unwrap()
            .as_mut()
            .map(|d| (d.breaks.stops.clone(), d.run_to.take()))
            .unwrap_or_default();
        let carried = |l: &u32| breakpoint.is_some_and(|b| b.lines.contains(l));
        if !stops.iter().chain(run_to.iter()).any(carried) {
            *self.debug_session.lock().unwrap() = None;
            return None;
        }
        let ui = self.ui.clone();
        let viewport = self.viewport_controller.clone();
        let session = Arc::new(evanalyzer_app::jobs::DebugSession::new(
            stops,
            move |paused| {
                show_pause(&ui, &viewport, paused);
            },
        ));
        if let Some(line) = run_to {
            session.run_to(line);
        }
        *self.debug_session.lock().unwrap() = Some(session.clone());
        Some(session)
    }

    /// Ends the last preview's debugger: a run paused in the script holds
    /// the preview's worker, so a new preview would wait behind it (the
    /// old image stays, e.g. after a breakpoint moved). It stops and its
    /// preview is cancelled, as an edit of the code does.
    pub(super) fn end_debug_session(&self) {
        let old = self.debug_session.lock().unwrap().take();
        if let Some(old) = old {
            old.answer(evanalyzer_app::jobs::DebugStep::Stop);
            self.cancel_running_preview();
        }
    }

    /// Run to cursor (R47): while paused the script steps on by itself to
    /// `line`; else the next preview (Ctrl+F10 sends the draft) pauses
    /// there once.
    pub(super) fn run_script_to(&self, line: u32) {
        let paused = self
            .ui
            .upgrade()
            .is_some_and(|ui| ui.global::<crate::CodeEditorState>().get_paused());
        // Cloned first: `answer_pause` locks the session again.
        let session = self.debug_session.lock().unwrap().clone();
        if paused && let Some(session) = session {
            session.run_to(line);
            self.answer_pause(2);
            return;
        }
        if let Some(draft) = self.script_draft.lock().unwrap().as_mut() {
            draft.run_to = Some(line);
        }
    }

    /// The answer to the pause (R49): 0 continue, 1 step over, 2 step
    /// into, 4 step out, 3 stop - stop also cancels the preview.
    pub(super) fn answer_pause(&self, action: i32) {
        use evanalyzer_app::jobs::DebugStep;
        let step = match action {
            0 => DebugStep::Continue,
            1 => DebugStep::StepOver,
            2 => DebugStep::StepInto,
            4 => DebugStep::StepOut,
            _ => DebugStep::Stop,
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<crate::CodeEditorState>().set_paused(false);
        }
        if let Some(session) = self.debug_session.lock().unwrap().as_ref() {
            session.answer(step);
        }
        if step == DebugStep::Stop {
            self.cancel_running_preview();
        }
    }

    /// The breakpoint a preview takes: the user's, else while the code
    /// editor is open a snapshot at the edited step (R40) - on that step
    /// with the editor's line breakpoints (R49).
    pub(super) fn script_draft_breakpoint(
        &self,
        user: Option<BreakpointSettings>,
    ) -> Option<BreakpointSettings> {
        let draft = self.script_draft.lock().unwrap();
        let Some(own) = draft.as_ref().and_then(|d| d.breakpoint.as_ref()) else {
            return user;
        };
        let lines = draft.as_ref().map_or(Vec::new(), |d| {
            let mut lines = d.breaks.lines.clone();
            if let Some(line) = d.run_to
                && let Err(at) = lines.binary_search(&line)
            {
                lines.insert(at, line);
            }
            lines
        });
        match user {
            None => Some(BreakpointSettings {
                lines,
                ..own.clone()
            }),
            Some(user)
                if (user.pipeline_id, user.step_id, &user.inner)
                    == (own.pipeline_id, own.step_id, &own.inner) =>
            {
                Some(BreakpointSettings { lines, ..user })
            }
            Some(user) => Some(user),
        }
    }

    /// The editor's text changed and passes the check: with auto preview
    /// on it runs after a pause - `now` (Ctrl+Enter) at once, also with
    /// auto preview off and without a code change. On the UI thread.
    pub(crate) fn script_draft_changed(self: &Arc<Self>, source: String, now: bool) {
        let signature = code_signature(&source);
        {
            let mut draft = self.script_draft.lock().unwrap();
            let Some(draft) = draft.as_mut() else {
                return;
            };
            if !now && draft.signature == signature {
                return;
            }
            draft.signature = signature;
            draft.source = Some(source);
        }
        // What runs is outdated now.
        self.cancel_running_preview();
        if now {
            self.trigger_pipeline_preview_execution();
        } else if *self.auto_preview_enabled.lock().expect("Poisoned") && self.image_shown() {
            if let Some(ui) = self.ui.upgrade() {
                ui.global::<PreviewRunState>().set_draft_waiting(true);
            }
            self.schedule_preview_in(DRAFT_DEBOUNCE_MS);
        }
    }

    /// The editor closed (Apply or Cancel): the draft goes. When a draft
    /// was previewed, the preview runs the applied script again.
    pub(crate) fn script_draft_ended(self: &Arc<Self>) {
        let draft = self.script_draft.lock().unwrap().take();
        let previewed = draft.as_ref().is_some_and(|d| d.source.is_some());
        // The step's snapshot and its `show()` images go with the editor
        // (a breakpoint of the user's keeps its own).
        if let Some(draft) = &draft {
            self.viewport_controller.set_shown_choice(None);
            if draft.breakpoint.is_some() && self.breakpoint.lock().unwrap().is_none() {
                self.viewport_controller.clear_breakpoint();
            }
        }
        if let Some(ui) = self.ui.upgrade() {
            let preview = ui.global::<PreviewRunState>();
            // The pill that only said "outdated" goes with the editor.
            if preview.get_draft_broken() && preview.get_done() && !preview.get_has_error() {
                preview.set_shown(false);
            }
            preview.set_draft_waiting(false);
            preview.set_draft_broken(false);
        }
        if previewed {
            PREVIEW_DEBOUNCE.with(|timer| timer.stop());
            self.schedule_auto_preview_of_shown_image();
        }
    }

    /// Puts the draft into the preview's copy of the settings; false when
    /// there is none (or its step is gone).
    pub(super) fn apply_script_draft(&self, settings: &mut ProjectSettings) -> bool {
        let Some(draft) = self.script_draft.lock().unwrap().clone() else {
            return false;
        };
        let Some(source) = &draft.source else {
            return false;
        };
        let steps = match &draft.module {
            Some(key) => settings
                .modules
                .iter_mut()
                .find(|d| d.key == *key)
                .map(|d| &mut d.steps),
            None => settings
                .pipelines
                .iter_mut()
                .find(|p| p.id.0 == draft.pipeline_id)
                .map(|p| &mut p.steps),
        };
        let Some(command) = steps
            .and_then(|steps| steps.iter_mut().find(|s| s.id == draft.step_id))
            .and_then(|step| step.command_mut())
        else {
            return false;
        };
        evanalyzer_app::modules::apply_command_param(command, &draft.param, source);
        true
    }

    /// Stops the preview that runs (if one does).
    pub(super) fn cancel_running_preview(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let preview = ui.global::<PreviewRunState>();
        if preview.get_shown()
            && !preview.get_done()
            && let Some(cancel) = self.preview_cancel_flag.lock().unwrap().as_ref()
        {
            cancel.cancel();
        }
    }

    /// A saved project with an image shown: the preview can run without
    /// asking for either.
    fn image_shown(&self) -> bool {
        let project = self.app_state.get_project();
        project.tmp_settings.current_project.is_some()
            && project.get_current_image_path_cloned().is_some()
    }
}

/// How a Script step runs on an image of `width` x `height` (R51): whole,
/// or per analysis tile - what `check_tile_scope` holds the commands to.
/// Empty without an image.
fn scope_note(width: i64, height: i64) -> String {
    let tile = evanalyzer_app::memory::MAX_TILE_SIZE as i64;
    if width <= 0 || height <= 0 {
        String::new()
    } else if width.max(height) <= tile {
        format!("Runs on the whole image ({width} × {height})")
    } else {
        format!("Runs per tile ({tile} × {tile}) - the image is {width} × {height}")
    }
}

/// Shows a pause (R49; on the script's thread): the step's image and the
/// image variables to compare, the line and the variables in the editor.
fn show_pause(
    ui: &slint::Weak<crate::AppWindow>,
    viewport: &Arc<crate::editor::viewport_controller::ViewportController>,
    paused: evanalyzer_app::jobs::ScriptPaused,
) {
    let image_names: Vec<String> = paused.images.iter().map(|i| i.label.clone()).collect();
    viewport.add_breakpoint_tile(
        crate::editor::viewport_controller::BreakpointChannelData {
            image: paused.image.clone(),
            segmentation: None,
            instances: None,
            tile_offset_x: paused.tile_offset_x,
            tile_offset_y: paused.tile_offset_y,
            tile_width: paused.tile_width,
            tile_height: paused.tile_height,
            nr_bits: paused.nr_bits,
            channel_idx: None,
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
    let line = paused.line as i32;
    let place = if paused.function == "<script>" {
        String::new()
    } else {
        format!(" in {}()", paused.function)
    };
    let ui = ui.clone();
    crate::helper::ui_thread::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade() {
            let state = ui.global::<crate::CodeEditorState>();
            state.set_paused_line(line);
            state.set_paused_where(place.into());
            state.set_variables(std::rc::Rc::new(slint::VecModel::from(variables)).into());
            state.set_paused(true);
        }
    })
    .ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppWindow;
    use crate::editor::pipelines_controller::tests::make_controller;
    use crate::editor::test_support::test_ui_window;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
    use evanalyzer_cfg::settings::pipeline_settings::{
        PipelineSettings, PipelineStepSettings, StepContent,
    };
    use slint::Model;

    /// A controller whose project has pipeline 1 with one Script step.
    fn with_script_step(source: &str) -> (AppWindow, Arc<PipelinesController>) {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        ui_state.get_project_write().add_pipeline(PipelineSettings {
            id: PipelineId(1),
            name: "Pipeline 1".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![PipelineStepSettings {
                id: StepId::UNASSIGNED,
                enabled: true,
                content: StepContent::Command(PipelineCommand::Script(ScriptSettings {
                    source: source.into(),
                    ..Default::default()
                })),
                note: String::new(),
            }],
            sections: Vec::new(),
        });
        (ui, controller)
    }

    fn source_of(settings: &ProjectSettings) -> String {
        match settings.pipelines[0].steps[0].command() {
            Some(PipelineCommand::Script(s)) => s.source.clone(),
            _ => String::new(),
        }
    }

    #[test]
    fn the_draft_goes_only_into_the_previews_copy() {
        let (_ui, controller) = with_script_step("x = 1\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\n");
        let mut copy = controller.app_state.get_project().settings.clone();
        // Not edited yet: nothing to put in.
        assert!(!controller.apply_script_draft(&mut copy));

        controller
            .script_draft
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .source = Some("x = 2\n".into());
        assert!(controller.apply_script_draft(&mut copy));
        assert_eq!(source_of(&copy), "x = 2\n");
        // The project keeps the applied script.
        assert_eq!(
            source_of(&controller.app_state.get_project().settings),
            "x = 1\n"
        );
    }

    #[test]
    fn an_edit_of_only_comments_or_spacing_runs_nothing() {
        let (_ui, controller) = with_script_step("x = 1\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\n");
        controller.script_draft_changed("x=1  # same\n\n".into(), false);
        assert!(
            controller
                .script_draft
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .source
                .is_none()
        );
        controller.script_draft_changed("x = 2\n".into(), false);
        let draft = controller.script_draft.lock().unwrap().clone().unwrap();
        assert_eq!(draft.source.as_deref(), Some("x = 2\n"));
        // Closing the editor drops it.
        controller.script_draft_ended();
        assert!(controller.script_draft.lock().unwrap().is_none());
    }

    #[test]
    fn the_edited_step_gets_a_snapshot_only_while_the_editor_is_open() {
        let (_ui, controller) = with_script_step("x = 1\n");
        assert!(controller.script_draft_breakpoint(None).is_none());
        controller.set_script_draft_target(1, 0, "source", "x = 1\n");
        let step_id = controller.app_state.get_project().settings.pipelines[0].steps[0].id;
        assert_eq!(
            controller.script_draft_breakpoint(None),
            Some(BreakpointSettings {
                pipeline_id: PipelineId(1),
                step_id,
                inner: vec![],
                mode: BreakpointMode::Snapshot,
                lines: vec![],
            })
        );
        controller.script_draft_ended();
        assert!(controller.script_draft_breakpoint(None).is_none());
    }

    #[test]
    fn line_breakpoints_ride_on_the_steps_snapshot_and_stay_with_the_script() {
        let (_ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.toggle_script_line_break(2);
        controller.toggle_script_line_break(1);
        let lines = |c: &PipelinesController, user| {
            c.script_draft_breakpoint(user)
                .map(|b: BreakpointSettings| b.lines)
        };
        assert_eq!(lines(&controller, None), Some(vec![1, 2]));
        // Stop → Snapshot → none.
        controller.toggle_script_line_break(2);
        assert_eq!(lines(&controller, None), Some(vec![1, 2]));
        controller.toggle_script_line_break(2);
        assert_eq!(lines(&controller, None), Some(vec![1]));

        // The user's breakpoint on another step keeps none; on this step
        // it gets them (and keeps its own mode).
        let own = controller.script_draft_breakpoint(None).unwrap();
        let other = BreakpointSettings {
            step_id: StepId(own.step_id.0 + 7),
            mode: BreakpointMode::Stop,
            lines: vec![],
            ..own.clone()
        };
        assert_eq!(lines(&controller, Some(other)), Some(vec![]));
        let same = BreakpointSettings {
            mode: BreakpointMode::Stop,
            lines: vec![],
            ..own
        };
        let merged = controller.script_draft_breakpoint(Some(same)).unwrap();
        assert_eq!((merged.lines, merged.mode), (vec![1], BreakpointMode::Stop));

        // Closed and opened again: still there.
        controller.script_draft_ended();
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        assert_eq!(lines(&controller, None), Some(vec![1]));
    }

    #[test]
    fn a_line_cycles_stop_snapshot_none() {
        let mut breaks = LineBreaks::default();
        breaks.cycle(5);
        breaks.cycle(2);
        assert_eq!(
            (breaks.lines.clone(), breaks.stops.clone()),
            (vec![2, 5], vec![2, 5])
        );
        breaks.cycle(5);
        assert_eq!(
            (breaks.lines.clone(), breaks.stops.clone()),
            (vec![2, 5], vec![2])
        );
        breaks.cycle(5);
        assert_eq!(
            (breaks.lines.clone(), breaks.stops.clone()),
            (vec![2], vec![2])
        );
    }

    #[test]
    fn a_debugger_only_comes_for_a_stop_line_the_run_carries() {
        let (ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert!(
            controller.script_debugger_for(Some(&own)).is_none(),
            "no lines yet"
        );

        controller.toggle_script_line_break(2);
        let state = ui.global::<crate::CodeEditorState>();
        assert_eq!(state.get_line_stops().row_count(), 1);
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert!(controller.script_debugger_for(Some(&own)).is_some());
        assert!(controller.debug_session.lock().unwrap().is_some());
        // A breakpoint on another step carries none of the lines.
        let other = BreakpointSettings {
            step_id: StepId(own.step_id.0 + 7),
            lines: vec![],
            ..own.clone()
        };
        assert!(controller.script_debugger_for(Some(&other)).is_none());
        assert!(controller.debug_session.lock().unwrap().is_none());

        // Snapshot only: no debugger.
        controller.toggle_script_line_break(2);
        assert_eq!(state.get_line_stops().row_count(), 0);
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert_eq!(own.lines, vec![2]);
        assert!(controller.script_debugger_for(Some(&own)).is_none());
    }

    #[test]
    fn run_to_cursor_pauses_the_next_preview_once() {
        let (_ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.run_script_to(2);
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert_eq!(own.lines, vec![2]);
        let session = controller.script_debugger_for(Some(&own)).unwrap();
        assert!(session.stops_at(2));
        // Once: the next preview neither carries nor stops at it.
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert!(own.lines.is_empty());
        assert!(controller.script_debugger_for(Some(&own)).is_none());
    }

    #[test]
    fn run_to_cursor_while_paused_steps_the_session_on() {
        let (ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.toggle_script_line_break(1);
        let own = controller.script_draft_breakpoint(None).unwrap();
        let session = controller.script_debugger_for(Some(&own)).unwrap();
        ui.global::<crate::CodeEditorState>().set_paused(true);
        // Returns (no lock held twice), answers and is no longer paused.
        controller.run_script_to(2);
        assert!(session.stops_at(2));
        assert!(!ui.global::<crate::CodeEditorState>().get_paused());
        // Not for the next preview: the session got it.
        assert_eq!(
            controller.script_draft_breakpoint(None).unwrap().lines,
            vec![1]
        );
    }

    #[test]
    fn a_new_preview_ends_the_paused_session() {
        let (_ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.toggle_script_line_break(1);
        let own = controller.script_draft_breakpoint(None).unwrap();
        assert!(controller.script_debugger_for(Some(&own)).is_some());
        // The breakpoint moves: the old session goes before the next run.
        controller.end_debug_session();
        assert!(controller.debug_session.lock().unwrap().is_none());
        // Nothing to end: no panic, still none.
        controller.end_debug_session();
        assert!(controller.debug_session.lock().unwrap().is_none());
    }

    #[test]
    fn the_scope_note_says_whole_image_or_per_tile() {
        assert_eq!(scope_note(0, 0), "");
        assert_eq!(
            scope_note(1024, 768),
            "Runs on the whole image (1024 × 768)"
        );
        assert_eq!(
            scope_note(4096, 100),
            "Runs on the whole image (4096 × 100)"
        );
        assert_eq!(
            scope_note(20000, 15000),
            "Runs per tile (4096 × 4096) - the image is 20000 × 15000"
        );
    }

    #[test]
    fn a_step_that_is_gone_takes_no_draft() {
        let (_ui, controller) = with_script_step("x = 1\n");
        controller.set_script_draft_target(1, 5, "source", "");
        assert!(controller.script_draft.lock().unwrap().is_none());
    }
}

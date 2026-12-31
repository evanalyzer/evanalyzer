//! # script_draft
//!
//! The draft preview of the code editor: while a Script step's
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
use evanalyzer_cfg::core_types::{PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::ComponentHandle;
use std::sync::Arc;

/// The pause in typing before a draft runs.
const DRAFT_DEBOUNCE_MS: u64 = 600;

/// The step setting the code editor edits, and its draft.
#[derive(Debug, Clone)]
pub(super) struct ScriptDraft {
    pub(super) pipeline_id: u32,
    /// The opened module the step is in (its definition's key).
    pub(super) module: Option<String>,
    pub(super) step_id: StepId,
    pub(super) param: String,
    /// The text to preview; `None` until it was edited.
    pub(super) source: Option<String>,
    /// [`code_signature`] of the text the preview last got (at first the
    /// applied one): an edit that keeps it runs nothing.
    pub(super) signature: String,
    /// The step's place in the run (pipeline, path - see `BreakPlace`):
    /// where its line breakpoints are and where it shows without a Show
    /// of the user's; `None` in a module opened to edit (no one use).
    pub(super) place: Option<(PipelineId, Vec<StepId>)>,
    /// Run to cursor: the next preview pauses after this line once.
    pub(super) run_to: Option<u32>,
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
        let (step_id, values, path) = {
            let project = self.app_state.get_project();
            let step = self
                .shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(step_idx));
            let values = match step.and_then(|step| step.command()) {
                Some(PipelineCommand::Script(script)) => script.values.clone(),
                _ => Default::default(),
            };
            let step_id = step.map(|step| step.id);
            (step_id, values, self.shown_step_path(&project, pipeline_id))
        };
        // The editor checks the script with them.
        self.app_state.set_edited_script_values(values);
        if let Some(ui) = self.ui.upgrade() {
            // The rail of the folded steps panel lifts it.
            ui.global::<crate::CodeEditorState>()
                .set_edited_step(step_id.map_or(String::new(), |id| id.0.to_string()).into());
        }
        let draft = step_id.map(|step_id| ScriptDraft {
            pipeline_id,
            module: self.open_module_key(pipeline_id),
            step_id,
            param: param.to_string(),
            source: None,
            signature: code_signature(applied),
            place: path.map(|mut path| {
                path.push(step_id);
                (PipelineId(pipeline_id), path)
            }),
            run_to: None,
        });
        *self.script_draft.lock().unwrap() = draft;
        self.publish_line_marks();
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
        if self.paused_place.lock().unwrap().is_some() {
            self.pause_ended();
        }
    }

    /// Run to cursor: while paused the script steps on by itself to
    /// `line`; else the next preview (Ctrl+F10 sends the draft) pauses
    /// there once.
    pub(super) fn run_script_to(self: &Arc<Self>, line: u32) {
        let paused = self
            .ui
            .upgrade()
            .is_some_and(|ui| ui.global::<crate::CodeEditorState>().get_paused());
        // Cloned first: `answer_pause` locks the session again.
        let session = self.debug_session.lock().unwrap().clone();
        if paused
            && let Some(session) = session
            && let Some((pipeline_id, path)) = self.draft_place()
        {
            session.run_to(evanalyzer_cfg::core_types::BreakPlace::line(
                pipeline_id,
                path,
                line,
            ));
            self.answer_pause(2);
            return;
        }
        if let Some(draft) = self.script_draft.lock().unwrap().as_mut() {
            draft.run_to = Some(line);
        }
    }

    /// The answer to the pause: 0 continue, 1 step over, 2 step into, 4
    /// step out, 3 stop - stop also cancels the preview; 5 restart (the
    /// preview again from the top).
    pub(super) fn answer_pause(self: &Arc<Self>, action: i32) {
        use evanalyzer_app::jobs::DebugStep;
        let waiting = self.paused_place.lock().unwrap().is_some();
        // Restart, or ▶ with nothing waiting: the preview runs (to the
        // first Stop).
        if action == 5 || (action == 0 && !waiting) {
            self.end_debug_session();
            self.trigger_pipeline_preview_execution();
            return;
        }
        let step = match action {
            0 => DebugStep::Continue,
            1 => DebugStep::StepOver,
            2 => DebugStep::StepInto,
            4 => DebugStep::StepOut,
            _ => DebugStep::Stop,
        };
        self.pause_ended();
        if let Some(session) = self.debug_session.lock().unwrap().as_ref() {
            session.answer(step);
        }
        if step == DebugStep::Stop {
            self.cancel_running_preview();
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
        // The step's image and its `show()` images go with the editor (a
        // Show of the user's keeps its own).
        if let Some(draft) = &draft {
            self.viewport_controller.set_shown_choice(None);
            if draft.place.is_some()
                && !self
                    .breakpoints()
                    .iter()
                    .any(|b| b.kind == evanalyzer_cfg::core_types::BreakKind::Show)
            {
                self.viewport_controller.clear_breakpoint();
            }
        }
        self.publish_line_marks();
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
    pub(super) fn image_shown(&self) -> bool {
        let project = self.app_state.get_project();
        project.tmp_settings.current_project.is_some()
            && project.get_current_image_path_cloned().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppWindow;
    use crate::editor::pipelines_controller::tests::make_controller;
    use crate::editor::test_support::test_ui_window;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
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
            runs_on: Default::default(),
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

    use evanalyzer_cfg::core_types::{BreakKind, BreakPlace};

    /// The Script step's place (pipeline 1, its step).
    fn step_place(controller: &PipelinesController) -> (PipelineId, Vec<StepId>) {
        let id = controller.app_state.get_project().settings.pipelines[0].steps[0].id;
        (PipelineId(1), vec![id])
    }

    #[test]
    fn the_edited_step_shows_only_while_the_editor_is_open_and_no_show_is_set() {
        let (_ui, controller) = with_script_step("x = 1\n");
        assert!(controller.preview_breakpoints().is_empty());
        controller.set_script_draft_target(1, 0, "source", "x = 1\n");
        let (pipeline_id, path) = step_place(&controller);
        assert_eq!(
            controller.preview_breakpoints(),
            [evanalyzer_cfg::core_types::Breakpoint {
                place: BreakPlace::step(pipeline_id, path.clone()),
                kind: BreakKind::Show,
            }]
        );
        // The user's Show wins (one at a time).
        let show = BreakPlace::line(pipeline_id, path, 1);
        controller.set_break(show.clone(), Some(BreakKind::Show));
        let list = controller.preview_breakpoints();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].place, show);
        controller.script_draft_ended();
        assert_eq!(controller.preview_breakpoints().len(), 1);
    }

    #[test]
    fn line_breakpoints_live_in_the_one_store_and_stay_with_the_script() {
        let (ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.set_line_break(2, 1);
        controller.set_line_break(1, 2);
        let state = ui.global::<crate::CodeEditorState>();
        let ints = |m: slint::ModelRc<i32>| m.iter().collect::<Vec<_>>();
        assert_eq!(ints(state.get_line_stops()), [2]);
        assert_eq!(ints(state.get_line_shows()), [1]);
        assert_eq!(ints(state.get_line_marks()), [2, 1]);
        // A step's Show moves the line's (one Show).
        let (pipeline_id, path) = step_place(&controller);
        controller.set_break(BreakPlace::step(pipeline_id, path), Some(BreakKind::Show));
        assert!(ints(state.get_line_shows()).is_empty());
        assert_eq!(controller.breakpoints().len(), 2);

        // Closed and opened again: still there.
        controller.script_draft_ended();
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        assert_eq!(ints(state.get_line_stops()), [2]);
        // Removed with 0.
        controller.set_line_break(2, 0);
        assert!(ints(state.get_line_stops()).is_empty());
    }

    #[test]
    fn a_debugger_only_comes_for_a_stop() {
        let (_ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        let list = controller.preview_breakpoints();
        assert!(controller.debugger_for(&list).is_none(), "a Show only");

        controller.set_line_break(2, 1);
        let list = controller.preview_breakpoints();
        let session = controller.debugger_for(&list).unwrap();
        let (pipeline_id, path) = step_place(&controller);
        assert!(
            session
                .stops()
                .contains(&BreakPlace::line(pipeline_id, path, 2))
        );
        assert!(controller.debug_session.lock().unwrap().is_some());
    }

    #[test]
    fn run_to_cursor_pauses_the_next_preview_once() {
        let (_ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.run_script_to(2);
        let list = controller.preview_breakpoints();
        let session = controller.debugger_for(&list).unwrap();
        let (pipeline_id, path) = step_place(&controller);
        assert!(
            session
                .stops()
                .contains(&BreakPlace::line(pipeline_id, path, 2))
        );
        // Once: the next preview gets no debugger.
        assert!(controller.debugger_for(&list).is_none());
    }

    #[test]
    fn run_to_cursor_while_paused_steps_the_session_on() {
        let (ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.set_line_break(1, 1);
        let list = controller.preview_breakpoints();
        let session = controller.debugger_for(&list).unwrap();
        ui.global::<crate::CodeEditorState>().set_paused(true);
        // Returns (no lock held twice), answers and is no longer paused.
        controller.run_script_to(2);
        let (pipeline_id, path) = step_place(&controller);
        assert!(
            session
                .stops()
                .contains(&BreakPlace::line(pipeline_id, path, 2))
        );
        assert!(!ui.global::<crate::CodeEditorState>().get_paused());
    }

    #[test]
    fn a_new_preview_ends_the_paused_session() {
        let (ui, controller) = with_script_step("x = 1\ny = 2\n");
        controller.set_script_draft_target(1, 0, "source", "x = 1\ny = 2\n");
        controller.set_line_break(1, 1);
        let list = controller.preview_breakpoints();
        assert!(controller.debugger_for(&list).is_some());
        *controller.paused_place.lock().unwrap() =
            Some(BreakPlace::line(PipelineId(1), vec![StepId(1)], 1));
        ui.global::<crate::DebugState>().set_paused(true);
        // The breakpoint moves: the old session goes before the next run.
        controller.end_debug_session();
        assert!(controller.debug_session.lock().unwrap().is_none());
        assert!(!ui.global::<crate::DebugState>().get_paused());
        // Nothing to end: no panic, still none.
        controller.end_debug_session();
        assert!(controller.debug_session.lock().unwrap().is_none());
    }

    /// The editor's check runs the script with the step's values.
    #[test]
    fn the_check_takes_the_edited_steps_values() {
        let source = "import evanalyzer as eva\nn = eva.param(1)\nfor _ in range(n):\n    eva.fill_holes()\n";
        let (_ui, controller) = with_script_step(source);
        if let Some(PipelineCommand::Script(script)) =
            controller.app_state.get_project_write().pipelines[0].steps[0].command_mut()
        {
            script.values.insert(
                "n".into(),
                evanalyzer_cfg::settings::modules::ParamValue::Int(3),
            );
        }
        controller.set_script_draft_target(1, 0, "source", source);
        let values = controller.app_state.edited_script_values();
        assert_eq!(values.len(), 1);
        let outline = evanalyzer_app::modules::script_outline::outline(
            &ScriptSettings {
                source: source.into(),
                values,
            },
            &[],
        );
        assert_eq!(outline.commands, 3);
    }

    #[test]
    fn a_step_that_is_gone_takes_no_draft() {
        let (_ui, controller) = with_script_step("x = 1\n");
        controller.set_script_draft_target(1, 5, "source", "");
        assert!(controller.script_draft.lock().unwrap().is_none());
    }
}

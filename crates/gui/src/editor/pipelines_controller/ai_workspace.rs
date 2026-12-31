//! # ai_workspace
//!
//! What the AI assistant learns of where the user is (a request's
//! `workspace`): the pipeline shown, where new steps go, the module open
//! and the script open in the code editor. And the code editor following
//! its step: a Build's preview, Apply, Discard, Undo or Redo that changes
//! the step's script shows in the editor, and the editor's Apply goes to
//! the step by its id - also after the steps were rebuilt or reordered.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-20
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::script_draft::ScriptDraft;
use super::{PipelinesController, step_label};
use crate::editor::code_editor_controller::code_signature;
use crate::{CodeEditorState, PipelinesPanelState};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_settings::PipelineStepSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::ComponentHandle;
use std::fmt::Write;
use std::sync::Arc;

/// The editor's note when a change elsewhere replaced its script.
pub(crate) const SCRIPT_FOLLOWED: &str =
    "The step's script was changed (AI assistant, undo) - shown as it is now.";
/// The editor's note when the step's script changed under unapplied edits.
pub(crate) const SCRIPT_CHANGED_UNDER_EDITS: &str = "The step's script was changed meanwhile - Apply puts yours in its place, Cancel keeps the new one.";
/// The editor's note when its step is gone.
pub(crate) const SCRIPT_STEP_GONE: &str =
    "This step is gone (AI assistant, undo) - Apply has nowhere to go; Cancel closes.";

impl PipelinesController {
    /// Where the user is, for the AI assistant: the pipeline shown (or
    /// the module open in it), where new steps go, and the script open in
    /// the editor with the cursor's line - with its text if it has
    /// changes not applied. "" with no pipeline shown.
    pub(crate) fn ai_workspace(&self) -> String {
        let Some(ui) = self.ui.upgrade() else {
            return String::new();
        };
        let panel = ui.global::<PipelinesPanelState>();
        let pipeline_id = panel.get_active_pipeline_id();
        if pipeline_id <= 0 {
            return String::new();
        }
        let pipeline_id = pipeline_id as u32;
        let project = self.app_state.get_project();
        let project = &project.settings;
        let Some(pipeline) = project.pipelines.iter().find(|p| p.id.0 == pipeline_id) else {
            return String::new();
        };
        let mut text = String::new();
        let module = self
            .open_module_key(pipeline_id)
            .and_then(|key| project.modules.iter().find(|d| d.key == key));
        match module {
            Some(module) if self.viewing(pipeline_id) => {
                let _ = writeln!(
                    text,
                    "- Shown: module \"{}\" (key {}) of pipeline \"{}\" (id {}), only viewed (read-only). Change pipeline {} unless the request names another one.",
                    module.meta.name, module.key, pipeline.name, pipeline_id, pipeline_id
                );
            }
            Some(module) => {
                let _ = writeln!(
                    text,
                    "- Shown: module \"{}\" (key {}), opened from pipeline \"{}\" (id {}). Change this module's steps unless the request names another place.",
                    module.meta.name, module.key, pipeline.name, pipeline_id
                );
            }
            None => {
                let _ = writeln!(
                    text,
                    "- Shown: pipeline \"{}\" (id {}). Change this pipeline unless the request names another one.",
                    pipeline.name, pipeline_id
                );
            }
        }
        if !self.viewing(pipeline_id)
            && let Some(steps) = self.shown_steps(project, pipeline_id)
        {
            let after = usize::try_from(self.cursor_after(project, pipeline_id)).ok();
            let place = match after.and_then(|i| steps.get(i)) {
                Some(step) => format!(
                    "after the step with id {} (\"{}\")",
                    step.id.0,
                    step_label(project, step)
                ),
                None => "at the start, before every step".to_string(),
            };
            let _ = writeln!(
                text,
                "- The step cursor: new steps go {place}, unless the request says where."
            );
        }
        if let Some(script) = self.open_script(&ui, project) {
            text.push_str(&script);
        }
        text
    }

    /// The script open in the code editor, for [`Self::ai_workspace`].
    fn open_script(&self, ui: &crate::AppWindow, project: &ProjectSettings) -> Option<String> {
        let editor = ui.global::<CodeEditorState>();
        if !editor.get_is_open() {
            return None;
        }
        let draft = self.script_draft.lock().unwrap().clone()?;
        let step = draft_step(project, &draft)?;
        let editor_text = editor.get_text().to_string();
        let (line, line_text) = cursor_line(&editor_text, editor.get_cursor().max(0) as usize);
        let mut text = format!(
            "- The script editor is open: the `{}` of the step with id {} (\"{}\"), the cursor on line {line}: `{}`\n",
            draft.param,
            step.id.0,
            step_label(project, step),
            line_text.trim()
        );
        if editor.get_dirty() {
            let _ = write!(
                text,
                "- The editor holds changes not applied yet; the script as it is in the editor:\n```python\n{}\n```\n",
                editor_text.trim_end()
            );
        }
        Some(text)
    }

    /// After the project changed elsewhere (a Build's preview, Apply,
    /// Discard, Undo, Redo): the code editor shows its step's script as it
    /// is now - unless it has changes not applied, which stay, with a note.
    /// A step that is gone gets a note too.
    pub(crate) fn follow_script_editor(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let editor = ui.global::<CodeEditorState>();
        if !editor.get_is_open() {
            return;
        }
        let Some(draft) = self.script_draft.lock().unwrap().clone() else {
            return;
        };
        let now = {
            let project = self.app_state.get_project();
            draft_step(&project.settings, &draft).map(|step| script_param(step, &draft.param))
        };
        match now {
            None => editor.set_notice(SCRIPT_STEP_GONE.into()),
            Some(None) => {}
            Some(Some(script)) if script == editor.get_source().as_str() => {}
            Some(Some(_)) if editor.get_dirty() => {
                editor.set_notice(SCRIPT_CHANGED_UNDER_EDITS.into());
            }
            Some(Some(script)) => {
                if let Some(draft) = self.script_draft.lock().unwrap().as_mut() {
                    draft.signature = code_signature(&script);
                    draft.source = None;
                }
                editor.set_source(script.as_str().into());
                editor.set_text(script.as_str().into());
                editor.invoke_reset_history(script.as_str().into());
                editor.set_load_token(editor.get_load_token() + 1);
                editor.set_notice(SCRIPT_FOLLOWED.into());
            }
        }
    }

    /// The code editor's Apply: `text` into its step, found by its id -
    /// through the panel when the step is shown (one undo step, its card
    /// updated), else straight into the project. Then a run if Apply and
    /// run asked for one. On the UI thread, before the draft ends.
    pub(crate) fn apply_script_editor(self: &Arc<Self>, text: String) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let Some(draft) = self.script_draft.lock().unwrap().clone() else {
            return;
        };
        let panel = ui.global::<PipelinesPanelState>();
        let shown_here = panel.get_active_pipeline_id() == draft.pipeline_id as i32
            && self.open_module_key(draft.pipeline_id) == draft.module
            && !self.viewing(draft.pipeline_id);
        let index = {
            let project = self.app_state.get_project();
            self.shown_steps(&project.settings, draft.pipeline_id)
                .and_then(|steps| steps.iter().position(|s| s.id == draft.step_id))
        };
        match index {
            Some(index) if shown_here => {
                panel.invoke_param_changed(index as i32, draft.param.as_str().into(), text.into());
            }
            _ => {
                let written = {
                    let mut project = self.app_state.get_project_write();
                    let steps = draft_steps_mut(&mut project.settings, &draft);
                    match steps
                        .and_then(|steps| steps.iter_mut().find(|s| s.id == draft.step_id))
                        .and_then(|step| step.command_mut())
                    {
                        Some(command) => {
                            evanalyzer_app::modules::apply_command_param(
                                command,
                                &draft.param,
                                &text,
                            );
                            true
                        }
                        None => false,
                    }
                };
                if !written {
                    return;
                }
                self.app_state.mark_dirty();
                self.pipeline_settings_changed();
            }
        }
        let editor = ui.global::<CodeEditorState>();
        if editor.get_run_after_apply() {
            editor.set_run_after_apply(false);
            panel.invoke_run_all();
        }
    }
}

/// The step `draft` edits, in the pipeline or module it is in.
fn draft_step<'p>(
    project: &'p ProjectSettings,
    draft: &ScriptDraft,
) -> Option<&'p PipelineStepSettings> {
    let steps = match draft.module.as_deref() {
        Some(key) => project
            .modules
            .iter()
            .find(|d| d.key == key)
            .map(|d| &d.steps),
        None => project
            .pipelines
            .iter()
            .find(|p| p.id.0 == draft.pipeline_id)
            .map(|p| &p.steps),
    };
    steps?.iter().find(|s| s.id == draft.step_id)
}

fn draft_steps_mut<'p>(
    project: &'p mut ProjectSettings,
    draft: &ScriptDraft,
) -> Option<&'p mut Vec<PipelineStepSettings>> {
    match draft.module.as_deref() {
        Some(key) => project
            .modules
            .iter_mut()
            .find(|d| d.key == key)
            .map(|d| &mut d.steps),
        None => project
            .pipelines
            .iter_mut()
            .find(|p| p.id.0 == draft.pipeline_id)
            .map(|p| &mut p.steps),
    }
}

/// The script setting `param` of `step` (a Script step's `source`);
/// `None` for another command.
fn script_param(step: &PipelineStepSettings, param: &str) -> Option<String> {
    match step.command()? {
        PipelineCommand::Script(script) if param == "source" => Some(script.source.clone()),
        _ => None,
    }
}

/// The 1-based line of byte `offset` in `text`, and that line.
fn cursor_line(text: &str, offset: usize) -> (usize, &str) {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |i| offset + i);
    let line = text[..offset].matches('\n').count() + 1;
    (line, &text[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppWindow;
    use crate::editor::pipelines_controller::tests::make_controller;
    use crate::editor::test_support::test_ui_window;
    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId, StepId};
    use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
    use evanalyzer_cfg::settings::pipeline_settings::{PipelineSettings, StepContent};

    fn script(source: &str) -> PipelineStepSettings {
        PipelineStepSettings {
            id: StepId::UNASSIGNED,
            enabled: true,
            content: StepContent::Command(PipelineCommand::Script(ScriptSettings {
                source: source.into(),
                ..Default::default()
            })),
            note: String::new(),
        }
    }

    /// Pipelines 1 and 2 ("Nuclei", "Spots"), each with two Script steps;
    /// pipeline 2 shown, the code editor open on its second step.
    fn with_editor_open() -> (AppWindow, Arc<PipelinesController>) {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        for (id, name) in [(1, "Nuclei"), (2, "Spots")] {
            ui_state.get_project_write().add_pipeline(PipelineSettings {
                id: PipelineId(id),
                name: name.into(),
                description: None,
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: vec![script("a = 1\n"), script("x = 1\nmask = 2\n")],
                sections: Vec::new(),
                runs_on: Default::default(),
            });
        }
        controller.attach_callbacks();
        let panel = ui.global::<PipelinesPanelState>();
        panel.set_active_pipeline_id(2);
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(2), true);
        drain_ui_queue();
        controller.set_script_draft_target(2, 1, "source", "x = 1\nmask = 2\n");
        let editor = ui.global::<CodeEditorState>();
        editor.invoke_open(
            "Script".into(),
            "x = 1\nmask = 2\n".into(),
            1,
            crate::CodeEditorUse::PipelineScript,
        );
        editor.set_text("x = 1\nmask = 2\n".into());
        (ui, controller)
    }

    fn source_of(controller: &PipelinesController, pipeline: usize, step: usize) -> String {
        let project = controller.app_state.get_project();
        script_param(&project.settings.pipelines[pipeline].steps[step], "source").unwrap()
    }

    fn set_source(controller: &PipelinesController, pipeline: usize, step: usize, source: &str) {
        let mut project = controller.app_state.get_project_write();
        if let Some(PipelineCommand::Script(s)) =
            project.settings.pipelines[pipeline].steps[step].command_mut()
        {
            s.source = source.into();
        }
    }

    /// The model is told the pipeline shown, where new steps go and the
    /// open script with the cursor's line - and the editor's text only
    /// with changes not applied.
    #[test]
    fn the_workspace_names_pipeline_cursor_and_script() {
        let (ui, controller) = with_editor_open();
        let ids: Vec<u32> = controller.app_state.get_project().settings.pipelines[1]
            .steps
            .iter()
            .map(|s| s.id.0)
            .collect();
        let editor = ui.global::<CodeEditorState>();
        editor.set_cursor(8);
        let text = controller.ai_workspace();
        assert!(
            text.contains("pipeline \"Spots\" (id 2). Change this pipeline"),
            "{text}"
        );
        assert!(
            text.contains("new steps go after the step with id"),
            "{text}"
        );
        assert!(
            text.contains(&format!("the `source` of the step with id {}", ids[1])),
            "{text}"
        );
        assert!(text.contains("the cursor on line 2: `mask = 2`"), "{text}");
        assert!(!text.contains("```python"), "{text}");

        editor.set_dirty(true);
        editor.set_text("x = 1\nmask = 3\n".into());
        let text = controller.ai_workspace();
        assert!(text.contains("```python\nx = 1\nmask = 3\n```"), "{text}");

        editor.invoke_cancel();
        assert!(!controller.ai_workspace().contains("script editor"));
    }

    /// A change elsewhere shows in the editor without edits of its own;
    /// with them, they stay and a note says so; a step gone gets a note.
    #[test]
    fn the_editor_follows_its_step() {
        let (ui, controller) = with_editor_open();
        let editor = ui.global::<CodeEditorState>();
        set_source(&controller, 1, 1, "x = 9\n");
        controller.follow_script_editor();
        assert_eq!(editor.get_source(), "x = 9\n");
        assert_eq!(editor.get_text(), "x = 9\n");
        assert_eq!(editor.get_notice(), SCRIPT_FOLLOWED);

        editor.set_dirty(true);
        editor.set_text("mine\n".into());
        set_source(&controller, 1, 1, "x = 10\n");
        controller.follow_script_editor();
        assert_eq!(editor.get_text(), "mine\n");
        assert_eq!(editor.get_notice(), SCRIPT_CHANGED_UNDER_EDITS);

        controller.app_state.get_project_write().settings.pipelines[1]
            .steps
            .remove(1);
        controller.follow_script_editor();
        assert_eq!(editor.get_notice(), SCRIPT_STEP_GONE);
    }

    /// Apply finds its step by id: a step put before it moves nothing to
    /// the wrong step.
    #[test]
    fn apply_goes_to_the_step_by_its_id() {
        let (ui, controller) = with_editor_open();
        controller.app_state.get_project_write().settings.pipelines[1]
            .steps
            .insert(0, script("new = 0\n"));
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(2), false);
        drain_ui_queue();
        ui.global::<CodeEditorState>()
            .invoke_apply("x = 1\nmask = 5\n".into());
        drain_ui_queue();
        assert_eq!(source_of(&controller, 1, 2), "x = 1\nmask = 5\n");
        assert_eq!(source_of(&controller, 1, 0), "new = 0\n");
        assert_eq!(source_of(&controller, 1, 1), "a = 1\n");
        assert_eq!(source_of(&controller, 0, 1), "x = 1\nmask = 2\n");
    }

    #[test]
    fn the_cursor_s_line_is_found_by_its_byte_offset() {
        let text = "a = 1\nmask = é(2)\n";
        assert_eq!(cursor_line(text, 0), (1, "a = 1"));
        assert_eq!(cursor_line(text, 8), (2, "mask = é(2)"));
        // Inside the two bytes of "é": still that line.
        assert_eq!(cursor_line(text, 14), (2, "mask = é(2)"));
        assert_eq!(cursor_line(text, 999), (3, ""));
    }
}

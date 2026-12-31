//! # pipelines_controller
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::AppWindow;
use crate::DialogType;
use crate::FileRequest;
use crate::editor::focus_controller::FocusController;
use crate::editor::pipeline_task::PipelineTask;
use crate::editor::template_controller::TemplateController;
use crate::editor::viewport_controller::ViewportController;
use crate::{
    AddedStep, CardTable, CardTableRow, ClassItemData, CommandDef, CommandParameter,
    CommandPickerState, CreateModuleState, DefaultParamPreview, ExposeChoiceState, GlobalAppState,
    GroupItem, InPlaceCopyState, LeafParam, ModelFileCard, ModuleBindingRow, ModuleClassRow,
    ModuleClassesState, ModuleParamRow, ModuleSettingsState, ModuleUpdateState, ParamType,
    Pipeline, PipelineCommand as SlintPipelineCommand, PipelineStatus, PipelinesPanelState,
    ProblemItem, RunAnalysisState, SectionEditState, SectionView, StepCategory, TunedSetting,
    UiState, WarningState,
};
use crate::{PipelineDeleteConfirmState, PipelineEditState, PipelineRunningState, PreviewRunState};
use crate::{ResultItemData, ResultsListState};
use evanalyzer_app::ai::learning::load_classifier_settings;
use evanalyzer_app::ai::model_file;
use evanalyzer_app::files::FileSystem;
use evanalyzer_app::modules::ClassRole;
use evanalyzer_app::modules::{step_roles, tracker_after};
use evanalyzer_app::project::ImageEntryExt;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::templates::load_module_templates;
use evanalyzer_cfg::core_types::MemorySlot;
use evanalyzer_cfg::core_types::ModuleParamKey;
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_cfg::core_types::PipelineId;
use evanalyzer_cfg::core_types::SegmentationClass;
use evanalyzer_cfg::core_types::StepId;
use evanalyzer_cfg::core_types::{ImageAddress, MemoryId};
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningClassifierSettings, AiLearningSettings, ObjectClassLabel, PixelClassLabel,
    PixelInputColor,
};
use evanalyzer_cfg::settings::images_settings::{
    ImageEntry, ImageSettings, TStackHandling, TStackSettings,
};
use evanalyzer_cfg::settings::meta_data::AuthorInformation;
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ParamValue};
use evanalyzer_cfg::settings::parameter_def::{ParamType as CfgParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::CommandMeta;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command::{
    CommandCategory, all_command_meta, default_command,
};
use evanalyzer_cfg::settings::pipeline_command_settings::{
    AiObjectClassifierSettings, ClassificationMappingSettings, PixelClassifierSettings,
    SegmentationMappingSettings,
};
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::{PinnedSetting, ProjectSettings};
use evanalyzer_cfg::settings::templates::ModuleTemplate;
use evanalyzer_gui_slint::CommandAuthor;
use log::debug;
use log::info;
use log::warn;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::{Condvar, Mutex};

mod ai_workspace;
mod breakpoints;
mod insert_cursor;
mod runs_on;
mod script_draft;
use breakpoints::set_breakpoint_marks;

/// Quiet period (in ms) the user must pause editing before an auto preview
/// runs. Resets on every parameter change. See `pipeline_settings_changed`.
const PREVIEW_DEBOUNCE_MS: u64 = 400;

thread_local! {
    /// Single-shot debounce timer for auto preview execution.
    ///
    /// Kept in a thread-local rather than on `PipelinesController` because
    /// `slint::Timer` is `!Send`/`!Sync`, while the controller is shared with
    /// the pipeline worker thread. `pipeline_settings_changed` only runs on the
    /// Slint event-loop thread, so the thread-local is always valid there.
    static PREVIEW_DEBOUNCE: slint::Timer = slint::Timer::default();
}

/// Takes the objects to show in the viewport and the list.
type ShowObjects =
    Box<dyn Fn(Vec<evanalyzer_cfg::settings::object_settings::ObjectMetricSettings>) + Send + Sync>;

pub struct PipelinesController {
    pub(crate) ui: slint::Weak<AppWindow>,
    pub(crate) app_state: Arc<UiState>,
    pub(crate) viewport_controller: Arc<ViewportController>,
    pub(crate) template_controller: Arc<TemplateController>,
    pub(crate) task_request: Arc<(Mutex<Option<PipelineTask>>, Condvar)>,
    /// Cancels the running analysis.
    pub(crate) pipeline_cancel_flag: Arc<Mutex<Option<evanalyzer_app::jobs::CancelHandle>>>,
    /// Cancels the running preview - it may run while an analysis does.
    pub(crate) preview_cancel_flag: Arc<Mutex<Option<evanalyzer_app::jobs::CancelHandle>>>,
    /// An analysis (not a preview) is running - closing the window asks
    /// what to do with it.
    pub(crate) analysis_running: Arc<std::sync::atomic::AtomicBool>,
    /// The preview's breakpoints - steps and script lines, one store per
    /// project, while the app runs (see `breakpoints`).
    break_store: Mutex<breakpoints::BreakStore>,
    /// Where the preview's run waits now (`None` not paused).
    paused_place: Mutex<Option<evanalyzer_cfg::core_types::BreakPlace>>,
    /// Shows the objects of a pause after a whole-image command - the
    /// worker's, which shows those of the tiles.
    pub(crate) show_paused_objects: std::sync::OnceLock<ShowObjects>,
    /// This controller, for what runs later (a pause on a worker thread).
    me: std::sync::OnceLock<std::sync::Weak<PipelinesController>>,

    /// If true the trigger_pipeline_preview_execution is called on parameter change
    auto_preview_enabled: Mutex<bool>,

    /// Pipeline focus, told about every pipeline change (see
    /// `pipeline_settings_changed`).
    pub(crate) focus_controller: Arc<FocusController>,

    /// The modules opened in the panel ("Edit"/"View" on a module card):
    /// (pipeline id, the path from the module opened from the pipeline to
    /// the one shown - a module opened inside an opened one goes on top).
    /// The panel shows and edits the last one's steps - its definition, so
    /// every use of the module - instead of the pipeline's; "‹ Back" goes
    /// one level up.
    open_module: Mutex<Option<(u32, Vec<OpenModule>)>>,

    /// While "Edit in place" asks for the copy's name: (pipeline id, step index).
    pending_in_place: Mutex<Option<(u32, usize)>>,

    /// Where new steps go in each pipeline's shown steps (see `insert_cursor`).
    cursors: Mutex<insert_cursor::Cursors>,

    /// "Runs on" of the edit dialog, while it is open.
    runs_on_draft: Mutex<Option<runs_on::RunsOnDraft>>,

    /// A setting waiting for "Expose setting": (pipeline id, step index,
    /// setting path, the parameters it could be added to).
    pending_expose: Mutex<Option<(u32, usize, String, Vec<ModuleParamKey>)>>,

    /// What the AI steps' model files are (their headers, read once per
    /// file and kind - a few hundred bytes each): the card below the file
    /// field. A file that couldn't be read isn't kept (it may come).
    model_notes: Mutex<
        std::collections::HashMap<
            (model_file::ModelKind, std::path::PathBuf),
            model_file::ModelFileNote,
        >,
    >,

    /// The module library: `.evamodule` files of the templates folders,
    /// reloaded whenever the picker is opened.
    module_library: Mutex<Vec<(PathBuf, ModuleTemplate)>>,

    /// A module waiting for "Update": (its key, index into `module_library`).
    pending_update: Mutex<Option<(String, usize)>>,

    /// The opened module as it was when a parameter was opened to edit in
    /// its settings dialog (✎) - what Cancel goes back to.
    parameter_edit_snapshot: Mutex<Option<ModuleDefinition>>,

    /// What the checks found when the panel was last filled - the problems
    /// `show-problem`/`fix-problem` refer to by their index.
    last_problems: Mutex<Vec<evanalyzer_app::modules::ModuleProblem>>,

    /// Debug mode (toolbar): settings show what they're wired to.
    debug_mode: std::sync::atomic::AtomicBool,

    /// The open sections of module cards: (pipeline, step id, section).
    /// The others show their values on one line.
    open_sections: Mutex<std::collections::HashSet<(u32, String, String)>>,

    /// The folded pipeline sections: (pipeline, the section's first step).
    /// Only how the list is shown - not saved.
    folded_sections: Mutex<std::collections::HashSet<(u32, StepId)>>,

    /// The Script step setting the code editor edits and its draft, which
    /// the preview runs instead of the applied script.
    script_draft: Mutex<Option<script_draft::ScriptDraft>>,
    /// The running preview's debugger, to answer its pause.
    debug_session: Mutex<Option<Arc<evanalyzer_app::jobs::DebugSession>>>,
}

/// One level of [`PipelinesController::open_module`].
#[derive(Debug, Clone)]
struct OpenModule {
    key: String,
    /// Only looked at ("View" on a module card): the index of the card it was
    /// opened from in the level below, for "Edit" in the bar. Nothing can be
    /// changed meanwhile - also not in modules opened inside it.
    viewing_from: Option<usize>,
}

impl PipelinesController {
    pub fn new(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        viewport_controller: Arc<ViewportController>,
        template_controller: Arc<TemplateController>,
        focus_controller: Arc<FocusController>,
    ) -> Self {
        Self {
            ui,
            app_state: app_state.clone(),
            viewport_controller,
            template_controller,
            task_request: Arc::new((Mutex::new(None), Condvar::new())),
            pipeline_cancel_flag: Arc::new(Mutex::new(None)),
            preview_cancel_flag: Arc::new(Mutex::new(None)),
            analysis_running: Arc::default(),
            break_store: Mutex::default(),
            paused_place: Mutex::new(None),
            show_paused_objects: Default::default(),
            me: std::sync::OnceLock::new(),
            auto_preview_enabled: Mutex::new(false),
            focus_controller,
            open_module: Mutex::new(None),
            runs_on_draft: Mutex::new(None),
            pending_expose: Mutex::new(None),
            model_notes: Mutex::default(),
            pending_in_place: Mutex::new(None),
            cursors: Mutex::default(),
            module_library: Mutex::new(Vec::new()),
            pending_update: Mutex::new(None),
            parameter_edit_snapshot: Mutex::new(None),
            last_problems: Mutex::new(Vec::new()),
            debug_mode: std::sync::atomic::AtomicBool::new(false),
            open_sections: Mutex::new(std::collections::HashSet::new()),
            folded_sections: Mutex::new(std::collections::HashSet::new()),
            script_draft: Mutex::new(None),
            debug_session: Mutex::new(None),
        }
    }

    pub fn attach_callbacks(self: &Arc<Self>) {
        let _ = self.me.set(Arc::downgrade(self));
        // Another image or series shown: the auto preview runs for it. Weak:
        // `UiState` keeps the listener, and this controller keeps `UiState`.
        let weak = Arc::downgrade(self);
        self.app_state.on_image_opened(move || {
            let weak = weak.clone();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(manager) = weak.upgrade() {
                    manager.whole_image_preview_outdated(true);
                    // The last image's breakpoint image would be compared
                    // with this one: it goes (compare stays on, and shows
                    // again with this image's - after its preview).
                    manager.viewport_controller.clear_breakpoint();
                    manager.schedule_auto_preview();
                }
            })
            .ok();
        });

        // Another frame, z-slice or z-projection: the auto preview runs for
        // it, a whole-image preview is outdated.
        let weak = Arc::downgrade(self);
        self.app_state.on_analyzed_plane_changed(move || {
            let weak = weak.clone();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(manager) = weak.upgrade() {
                    manager.whole_image_preview_outdated(false);
                    // The last plane's breakpoint image goes, as for
                    // another image (compare stays on).
                    manager.viewport_controller.clear_breakpoint();
                    manager.schedule_auto_preview();
                }
            })
            .ok();
        });

        // A pipeline added elsewhere (the AI training panel's "Add to
        // pipeline"): shown, selected, previewed.
        let weak = Arc::downgrade(self);
        self.app_state.on_pipeline_added(move |id| {
            let weak = weak.clone();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(manager) = weak.upgrade() {
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                    manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(id), true);
                    if let Some(ui) = manager.ui.upgrade() {
                        ui.global::<PipelinesPanelState>()
                            .set_active_pipeline_id(id as i32);
                    }
                }
            })
            .ok();
        });

        // A model trained and saved (retrained: the same file, which the
        // steps reload): with auto preview on, the preview shows its result.
        let weak = Arc::downgrade(self);
        self.app_state.on_model_saved(move || {
            let weak = weak.clone();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(manager) = weak.upgrade() {
                    manager.whole_image_preview_outdated(true);
                    manager.schedule_auto_preview();
                }
            })
            .ok();
        });

        let ui_handle = self.ui.clone();
        if let Some(ui) = ui_handle.upgrade() {
            // The remembered "Always show advanced settings"
            ui.global::<PipelinesPanelState>().set_always_show_advanced(
                self.app_state
                    .load_app_settings()
                    .always_show_advanced_settings,
            );

            // Save pipeline as module
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_save_as_module(move |pipeline_id| {
                    manager.save_pipeline_as_module(PipelineId(pipeline_id as u32));
                });

            // Dry run pipeline
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_dry_run(move || {
                manager.trigger_pipeline_preview_execution();
            });

            // The whole image previewed
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_preview_whole_image(move || {
                    manager.trigger_whole_image_preview();
                });

            // Auto preview toggled
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_auto_preview(move |auto_preview| {
                    *manager.auto_preview_enabled.lock().expect("Poisned") = auto_preview;
                    // Turned on: the preview is brought up to date.
                    manager.schedule_auto_preview_of_shown_image();
                });

            // A step's breakpoint (B2): 0 removes it, 1 Stop, 2 Show.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_set_step_break(move |step_id, kind| {
                    manager.set_step_break(&step_id, kind);
                });

            // The floating bar: the debugger's answers and the overview.
            let manager = self.clone();
            ui.global::<crate::DebugState>()
                .on_debug(move |action| manager.answer_pause(action));
            let manager = self.clone();
            ui.global::<crate::DebugState>()
                .on_go_to_mark(move |key| manager.go_to_break(&key));
            let manager = self.clone();
            ui.global::<crate::DebugState>()
                .on_remove_all_stops(move || {
                    manager.remove_breaks(evanalyzer_cfg::core_types::BreakKind::Stop)
                });
            let manager = self.clone();
            ui.global::<crate::DebugState>().on_remove_show(move || {
                manager.remove_breaks(evanalyzer_cfg::core_types::BreakKind::Show)
            });
            let manager = self.clone();
            ui.global::<crate::DebugState>().on_open_in_editor(move || {
                let place = manager.paused_place.lock().unwrap().clone();
                if let Some(place) = place {
                    manager.open_editor_at(&place);
                }
            });

            // Compare the breakpoint image with the original (shown or not).
            let manager = self.clone();
            ui.global::<crate::ViewportObjectState>()
                .on_compare_changed(move |on| {
                    manager.viewport_controller.set_compare(on);
                });

            // Breakpoint buffer picker: 0 = processed image, 1 = segmentation,
            // 2 = instances.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_breakpoint_view_mode_changed(move |mode| {
                    manager.viewport_controller.set_breakpoint_view_mode(mode);
                });

            // A line's breakpoint in the code editor (B2): 0 removes it,
            // 1 Stop, 2 Show.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_set_line_break(move |line, kind| {
                    if line > 0 {
                        manager.set_line_break(line as u32, kind);
                    }
                });

            // The answer to a pause in the debugger.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_debug(move |action| manager.answer_pause(action));
            // Run to cursor.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_run_to(move |line| {
                    if line > 0 {
                        manager.run_script_to(line as u32);
                    }
                });

            // A `show()` image picked: the compare shows it.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_pick_shown(move |line, label| {
                    let choice = (line > 0).then(|| (line as u32, label.to_string()));
                    manager.viewport_controller.set_shown_choice(choice);
                });

            // Full run pipeline - opens the job-name confirm dialog first
            // rather than dispatching immediately (see `open_run_analysis_dialog`).
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_run_all(move || {
                // No analysis while a training runs (Run is hidden then;
                // the command palette could still ask).
                let training = manager.ui.upgrade().is_some_and(|ui| {
                    ui.global::<crate::AiLearningState>()
                        .get_training_in_progress()
                });
                if !training {
                    manager.open_run_analysis_dialog();
                }
            });

            // Run-analysis dialog confirmed: read back the (optional) job
            // name and actually dispatch the run.
            let manager = self.clone();
            ui.global::<RunAnalysisState>().on_confirm(move || {
                manager.on_run_analysis_confirmed();
            });

            // Run-analysis dialog cancelled: just close it, nothing to run.
            // Afterwards: an export switched off (or on) for this run.
            let weak = ui.as_weak();
            ui.global::<RunAnalysisState>()
                .on_export_toggled(move |index, on| {
                    let Some(ui) = weak.upgrade() else {
                        return;
                    };
                    let rows = ui.global::<RunAnalysisState>().get_exports();
                    if let Ok(index) = usize::try_from(index)
                        && let Some(mut row) = rows.row_data(index)
                    {
                        row.on = on;
                        rows.set_row_data(index, row);
                    }
                });

            let manager = self.clone();
            ui.global::<RunAnalysisState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // Selected pipeline
            // Expand/collapse a step's advanced settings
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_toggle_advanced(move |step_id| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    let commands = state.get_active_commands();
                    for i in 0..commands.row_count() {
                        if let Some(mut cmd) = commands.row_data(i)
                            && cmd.id == step_id
                        {
                            cmd.show_advanced = !cmd.show_advanced;
                            commands.set_row_data(i, cmd);
                        }
                    }
                    let pipeline_id = PipelineId(state.get_active_pipeline_id() as u32);
                    manager.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                });

            // ⤢ on a step card: its settings in the larger dialog.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_open_step_settings(move |step_id| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    // Its advanced settings are only sent while shown - the
                    // dialog has them on a page of their own and searches them.
                    let commands = state.get_active_commands();
                    let mut opened_advanced = false;
                    for i in 0..commands.row_count() {
                        if let Some(mut cmd) = commands.row_data(i) {
                            if cmd.step_id == step_id {
                                state.set_settings_step_name(cmd.name.clone());
                            }
                            if cmd.step_id == step_id && !cmd.show_advanced {
                                cmd.show_advanced = true;
                                commands.set_row_data(i, cmd);
                                opened_advanced = true;
                            }
                        }
                    }
                    if opened_advanced && !state.get_always_show_advanced() {
                        let pipeline_id = PipelineId(state.get_active_pipeline_id() as u32);
                        manager.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                    }
                    state.set_settings_step_id(step_id);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::StepSettings);
                });

            // Debug mode (user preference): settings show their wiring.
            let debug_mode = self.app_state.load_app_settings().debug_mode;
            self.debug_mode
                .store(debug_mode, std::sync::atomic::Ordering::Relaxed);
            ui.global::<PipelinesPanelState>()
                .set_debug_mode(debug_mode);
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_debug_mode_toggled(move |on| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    state.set_debug_mode(on);
                    manager
                        .debug_mode
                        .store(on, std::sync::atomic::Ordering::Relaxed);
                    manager
                        .app_state
                        .update_app_settings(|settings| settings.debug_mode = on);
                    let pipeline_id = PipelineId(state.get_active_pipeline_id() as u32);
                    manager.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                });

            // "Always show advanced settings" (user preference)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_always_show_advanced_toggled(move |on| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    state.set_always_show_advanced(on);
                    manager.app_state.update_app_settings(|settings| {
                        settings.always_show_advanced_settings = on
                    });
                    let pipeline_id = PipelineId(state.get_active_pipeline_id() as u32);
                    manager.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                });

            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_select_pipeline(move |pipeline_id| {
                    // Another pipeline: an opened module is closed.
                    if manager.open_module_key(pipeline_id as u32).is_none() {
                        manager.close_open_module();
                    }
                    manager.sync_steps_of_selected_pipeline_to_slint(
                        PipelineId(pipeline_id as u32),
                        true,
                    );
                });

            // Toggle pipeline
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_toggle_pipeline(move |pipeline_id| {
                    let enabled = {
                        let project = manager.app_state.get_project();
                        project
                            .pipelines
                            .iter()
                            .find(|p| p.id.0 == pipeline_id as u32)
                            .map(|p| !p.enabled)
                            .unwrap_or(false)
                    };
                    {
                        let mut project = manager.app_state.get_project_write();
                        project.enable_pipeline(enabled, PipelineId(pipeline_id as u32));
                    }
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                });

            // Move pipeline up
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_move_pipeline_up(move |pipeline_id| {
                    {
                        let mut project = manager.app_state.get_project_write();
                        project.move_pipeline_up(PipelineId(pipeline_id as u32));
                    }
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                });

            // Move pipeline down
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_move_pipeline_down(move |pipeline_id| {
                    {
                        let mut project = manager.app_state.get_project_write();
                        project.move_pipeline_down(PipelineId(pipeline_id as u32));
                    }
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                });

            // Move a pipeline by several places (dragged)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_move_pipeline_by(move |pipeline_id, places| {
                    {
                        let mut project = manager.app_state.get_project_write();
                        for _ in 0..places.unsigned_abs() {
                            if places < 0 {
                                project.move_pipeline_up(PipelineId(pipeline_id as u32));
                            } else {
                                project.move_pipeline_down(PipelineId(pipeline_id as u32));
                            }
                        }
                    }
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                });

            // New pipeline (at the end)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_new_pipeline(move || {
                manager.new_pipeline_at(None);
            });

            // New pipeline at a place in the order (the insert line, New
            // above / below)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_insert_pipeline(move |index| {
                    manager.new_pipeline_at(Some(index.max(0) as usize));
                });

            // Move a pipeline to a place in the order (Move to top / bottom)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_move_pipeline_to(move |pipeline_id, index| {
                    let moved = {
                        let mut project = manager.app_state.get_project_write();
                        let id = PipelineId(pipeline_id as u32);
                        move_pipeline_to(&mut project.pipelines, id, index.max(0) as usize)
                    };
                    if moved {
                        manager.pipeline_settings_changed();
                        manager.sync_pipelines_to_slint();
                    }
                });

            // The previous / next pipeline (‹ ›, Ctrl+PgUp/PgDn)
            let ui_weak = self.ui.clone();
            ui.global::<PipelinesPanelState>()
                .on_switch_pipeline(move |delta| {
                    let Some(ui) = ui_weak.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    let pipelines = state.get_pipelines();
                    let ids: Vec<i32> = pipelines.iter().map(|p| p.id).collect();
                    let Some(next) =
                        neighbour_pipeline(&ids, state.get_active_pipeline_id(), delta)
                    else {
                        return;
                    };
                    state.set_active_pipeline_id(next);
                    state.invoke_select_pipeline(next);
                    ui.global::<crate::PipelineFocusState>()
                        .invoke_pipeline_selected(next);
                });

            // Edit pipeline - open edit dialog
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_pipeline_more(move |pipeline_id| {
                    let state = {
                        let project = manager.app_state.get_project();
                        project
                            .pipelines
                            .iter()
                            .find(|p| p.id.0 == pipeline_id as u32)
                            .map(|p| {
                                let (stype, slot, ch) = match p.image_source {
                                    ImageAddress::Scratchpad => (0i32, 1i32, 0i32),
                                    ImageAddress::Memory(MemoryId::PipelineContext(s)) => {
                                        (1, s as i32, 0)
                                    }
                                    ImageAddress::Memory(MemoryId::ProjectCache(s))
                                    | ImageAddress::Memory(MemoryId::ModuleContext(s)) => {
                                        (1, s as i32, 0)
                                    }
                                    ImageAddress::Channel(c) => (2, 1, c),
                                    ImageAddress::None => (3, 1, 0),
                                };
                                (p.name.clone(), stype, slot, ch, p.runs_on.clone())
                            })
                    };
                    let Some((name, stype, slot, ch, runs_on)) = state else {
                        return;
                    };
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let edit = ui.global::<PipelineEditState>();
                    edit.set_pipeline_id(pipeline_id);
                    edit.set_new_at(-1);
                    edit.set_pipeline_name(name.into());
                    edit.set_source_type(stype);
                    edit.set_source_slot(slot);
                    edit.set_source_channel(ch);
                    manager.open_runs_on(&edit, &runs_on);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::PipelineEdit);
                });

            // Duplicate pipeline
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_duplicate_pipeline(move |pipeline_id| {
                    let new_pipeline = {
                        let project = manager.app_state.get_project();
                        project
                            .pipelines
                            .iter()
                            .find(|p| p.id.0 == pipeline_id as u32)
                            .map(|p| {
                                let next_id =
                                    project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
                                let mut clone = p.clone();
                                clone.id = PipelineId(next_id);
                                // Keeps its step ids: they're unique per pipeline.
                                clone.name = format!("{} (Copy)", p.name);
                                clone
                            })
                    };
                    let Some(new_p) = new_pipeline else { return };
                    let new_id = new_p.id.0;
                    {
                        let mut project = manager.app_state.get_project_write();
                        project.pipelines.push(new_p);
                    }
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                    manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(new_id), true);
                    let ui_weak = manager.ui.clone();
                    crate::helper::ui_thread::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_weak.upgrade() {
                            ui.global::<PipelinesPanelState>()
                                .set_active_pipeline_id(new_id as i32);
                        }
                    })
                    .ok();
                });

            // Delete pipeline - open confirm dialog
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_delete_pipeline(move |pipeline_id| {
                    let pipeline_name: String = {
                        let project = manager.app_state.get_project();
                        project
                            .pipelines
                            .iter()
                            .find(|p| p.id.0 == pipeline_id as u32)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| format!("Pipeline {}", pipeline_id))
                    };
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let confirm = ui.global::<PipelineDeleteConfirmState>();
                    confirm.set_pipeline_id(pipeline_id);
                    confirm.set_pipeline_name(pipeline_name.into());
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::PipelineDeleteConfirm);
                });

            // Delete pipeline confirm
            let manager = self.clone();
            ui.global::<PipelineDeleteConfirmState>()
                .on_confirm(move || {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelineDeleteConfirmState>().get_pipeline_id() as u32;
                    let next_active = {
                        let mut project = manager.app_state.get_project_write();
                        if let Some(idx) =
                            project.pipelines.iter().position(|p| p.id.0 == pipeline_id)
                        {
                            project.pipelines.remove(idx);
                        }
                        project.pipelines.first().map(|p| p.id.0)
                    };
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                    manager.pipeline_settings_changed();
                    manager.sync_pipelines_to_slint();
                    match next_active {
                        Some(nid) => {
                            manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(nid), true);
                            let ui_weak = manager.ui.clone();
                            crate::helper::ui_thread::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_weak.upgrade() {
                                    ui.global::<PipelinesPanelState>()
                                        .set_active_pipeline_id(nid as i32);
                                }
                            })
                            .ok();
                        }
                        None => {
                            let ui_weak = manager.ui.clone();
                            crate::helper::ui_thread::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_weak.upgrade() {
                                    let ps = ui.global::<PipelinesPanelState>();
                                    ps.set_active_pipeline_id(-1);
                                    ps.set_active_pipeline_name("".into());
                                    ps.set_active_pipeline_image_source("".into());
                                    ps.set_active_commands(ModelRc::default());
                                }
                            })
                            .ok();
                        }
                    }
                });

            // Delete pipeline cancel
            let manager = self.clone();
            ui.global::<PipelineDeleteConfirmState>()
                .on_cancel(move || {
                    if let Some(ui) = manager.ui.upgrade() {
                        ui.global::<GlobalAppState>()
                            .set_active_dialog(DialogType::None);
                    }
                });

            // Edit dialog: save changes
            let manager = self.clone();
            ui.global::<PipelineEditState>().on_confirm(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let edit = ui.global::<PipelineEditState>();
                let pipeline_id = edit.get_pipeline_id() as u32;
                let name = edit.get_pipeline_name().to_string();
                let stype = edit.get_source_type();
                let slot = edit.get_source_slot() as MemorySlot;
                let ch = edit.get_source_channel();
                let display_name = if name.is_empty() {
                    format!("Pipeline {}", pipeline_id)
                } else {
                    name.clone()
                };
                let image_source = match stype {
                    0 => ImageAddress::Scratchpad,
                    // A start from a memory slot reads the shared one.
                    1 => ImageAddress::Memory(MemoryId::ProjectCache(slot.max(1))),
                    2 => ImageAddress::Channel(ch),
                    3 => ImageAddress::None,
                    _ => ImageAddress::default(),
                };
                let runs_on = manager.take_runs_on().unwrap_or_default();
                // A new pipeline: made now, at its place.
                let new_at = edit.get_new_at();
                if new_at >= 0 {
                    edit.set_new_at(-1);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                    manager.add_new_pipeline(new_at as usize, display_name, image_source, runs_on);
                    return;
                }
                {
                    let mut project = manager.app_state.get_project_write();
                    if let Some(p) = project.pipelines.iter_mut().find(|p| p.id.0 == pipeline_id) {
                        p.name = name;
                        p.image_source = image_source;
                        p.runs_on = runs_on;
                    }
                }
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
                // Update the "EDITING" bar immediately if this is the active pipeline.
                let ps = ui.global::<PipelinesPanelState>();
                if ps.get_active_pipeline_id() as u32 == pipeline_id {
                    ps.set_active_pipeline_name(display_name.into());
                    let image_source_str: slint::SharedString = match image_source {
                        ImageAddress::Scratchpad => "Scratchpad".into(),
                        ImageAddress::Memory(
                            MemoryId::PipelineContext(s) | MemoryId::ProjectCache(s),
                        ) => format!("Shared[{s}]").into(),
                        ImageAddress::Memory(MemoryId::ModuleContext(s)) => {
                            format!("Module[{s}]").into()
                        }
                        ImageAddress::None => "None".into(),
                        ImageAddress::Channel(c) => format!("Channel {c}").into(),
                    };
                    ps.set_active_pipeline_image_source(image_source_str);
                }
                manager.pipeline_settings_changed();
                manager.sync_pipelines_to_slint();
            });

            // Edit dialog: cancel
            let manager = self.clone();
            ui.global::<PipelineEditState>().on_cancel(move || {
                manager.take_runs_on();
                if let Some(ui) = manager.ui.upgrade() {
                    // A new pipeline not added: none is made.
                    ui.global::<PipelineEditState>().set_new_at(-1);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // Running dialog: cancel analysis
            let manager = self.clone();
            ui.global::<PipelineRunningState>().on_cancel(move || {
                if let Some(cancel) = manager.pipeline_cancel_flag.lock().unwrap().as_ref() {
                    cancel.cancel();
                }
                // Its last step, the exports run after analysis: stopped too.
                if let Some(ui) = manager.ui.upgrade()
                    && ui.global::<PipelineRunningState>().get_exporting()
                {
                    ui.global::<crate::ExportsState>().invoke_cancel();
                }
            });

            // The finished analysis' note closed (or timed out).
            let manager = self.clone();
            ui.global::<PipelineRunningState>().on_close(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    manager.end_analysis_progress(&ui);
                }
            });

            // Preview overlay: cancel the preview
            let manager = self.clone();
            ui.global::<PreviewRunState>().on_cancel(move || {
                if let Some(cancel) = manager.preview_cancel_flag.lock().unwrap().as_ref() {
                    cancel.cancel();
                }
            });

            // Preview overlay: show the step a failed preview failed in
            let manager = self.clone();
            ui.global::<PreviewRunState>().on_show_step(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let preview = ui.global::<PreviewRunState>();
                let step = StepId(preview.get_failed_step() as u32);
                if step != StepId::UNASSIGNED {
                    manager.show_step(
                        PipelineId(preview.get_failed_pipeline() as u32),
                        Some(step),
                        false,
                    );
                }
            });

            // Preview overlay: close after done
            let manager = self.clone();
            ui.global::<PreviewRunState>().on_close(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    let preview = ui.global::<PreviewRunState>();
                    preview.set_done(false);
                    preview.set_status_message("".into());
                    preview.set_shown(false);
                }
            });

            // Toggle step
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_toggle_step(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    if manager.open_module_key(pipeline_id).is_some() {
                        let mut project = manager.app_state.get_project_write();
                        if let Some(step) = manager
                            .shown_steps_mut(&mut project, pipeline_id)
                            .and_then(|steps| steps.get_mut(step_idx as usize))
                        {
                            step.enabled = !step.enabled;
                        }
                    } else {
                        let enabled = {
                            let project = manager.app_state.get_project();
                            project
                                .pipelines
                                .iter()
                                .find(|p| p.id.0 == pipeline_id)
                                .and_then(|p| p.steps.get(step_idx as usize))
                                .map(|s| !s.enabled)
                                .unwrap_or(false)
                        };
                        let mut project = manager.app_state.get_project_write();
                        project.enable_pipeline_step(
                            enabled,
                            PipelineId(pipeline_id),
                            step_idx as usize,
                        );
                    }
                    manager.pipeline_settings_changed();
                    manager
                        .sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
                });

            // Expand step
            let _manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_expand_step(move |_step_idx| {});

            // Remove step
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_remove_step(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    manager.remove_step_at(pipeline_id, step_idx);
                });

            // Duplicate step
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_duplicate_step(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    {
                        let mut project = manager.app_state.get_project_write();
                        if let Some(steps) = manager.shown_steps_mut(&mut project, pipeline_id) {
                            let idx = step_idx as usize;
                            if idx < steps.len() {
                                let mut cloned = steps[idx].clone();
                                cloned.id = evanalyzer_cfg::core_types::StepId::UNASSIGNED;
                                // A copy measures under a name of its own (given
                                // in `pipeline_settings_changed`).
                                if let evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(command) =
                                    &mut cloned.content
                                    && let Some(name) = command.measurement_id_mut()
                                {
                                    name.clear();
                                }
                                steps.insert(idx + 1, cloned);
                                evanalyzer_app::project::utils::assign_step_ids(steps);
                                // The copy is in the original's section.
                                manager.place_new_steps(&mut project, pipeline_id, idx + 1, 1);
                            }
                        }
                    }
                    manager.pipeline_settings_changed();
                    manager
                        .sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
                });

            // Move a step up (-1) or down (+1)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_move_step(move |step_idx, delta| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return step_idx;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) || step_idx < 0 {
                        return step_idx;
                    }
                    // Where the step is now: a step at a section's edge
                    // leaves or joins it in place; the only step of a
                    // section moves past a whole section.
                    let moved = {
                        let mut project = manager.app_state.get_project_write();
                        if manager.open_module_key(pipeline_id).is_none() {
                            project
                                .pipelines
                                .iter_mut()
                                .find(|p| p.id.0 == pipeline_id)
                                .and_then(|pipeline| {
                                    let id = pipeline.steps.get(step_idx as usize)?.id;
                                    evanalyzer_app::project::sections::move_step(
                                        pipeline,
                                        step_idx as usize,
                                        delta,
                                    )
                                    .then(|| {
                                        pipeline.steps.iter().position(|s| s.id == id).unwrap_or(0)
                                            as i32
                                    })
                                })
                        } else {
                            manager
                                .shown_steps_mut(&mut project, pipeline_id)
                                .is_some_and(|steps| move_step(steps, step_idx, delta))
                                .then_some(step_idx + delta)
                        }
                    };
                    match moved {
                        Some(now) => {
                            manager.pipeline_settings_changed();
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline_id),
                                false,
                            );
                            now
                        }
                        None => step_idx,
                    }
                });

            // Insert step - open command picker
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_insert_step(
                move |pipeline_id, step_after_idx| {
                    // The cursor goes there too: it stays there after Done.
                    if let Ok(id) = u32::try_from(pipeline_id) {
                        manager.place_cursor(id, step_after_idx);
                    }
                    let (pipeline_name, total_steps, context_cat, suggested_filter) = {
                        let project = manager.app_state.get_project();
                        if let Some(p) = project
                            .pipelines
                            .iter()
                            .find(|p| p.id.0 == pipeline_id as u32)
                        {
                            let name = p.name.clone();
                            let (ctx_cat, suggested) =
                                picker_suggestion(&p.steps, &project.modules, step_after_idx);
                            (name, p.steps.len() as i32, ctx_cat, suggested)
                        } else {
                            (String::new(), 0, -1i32, [false; 7])
                        }
                    };
                    manager.reload_module_library_async();
                    if let Some(ui) = manager.ui.upgrade() {
                        let picker = ui.global::<CommandPickerState>();
                        picker.set_pipeline_id(pipeline_id);
                        picker.set_insert_after_idx(step_after_idx);
                        picker.set_target_pipeline(pipeline_name.into());
                        picker.set_total_steps(total_steps);
                        picker.set_query("".into());
                        picker.set_filter_modules(false);
                        set_picker_suggestion(&picker, context_cat, suggested_filter);
                        picker.set_selected_id(-1);
                        picker.set_last_added("".into());
                        // Apply the filter immediately so the list matches the chips.
                        manager.apply_picker_filter(&ui, "");
                        ui.global::<GlobalAppState>()
                            .set_active_dialog(DialogType::CommandSelectionDialog);
                    }
                },
            );

            // Picker: query changed - re-filter (also called by category chips)
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_query_changed(move |query| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    manager.apply_picker_filter(&ui, query.as_str());
                });

            // Picker: select - update detail pane
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_select(move |command_id| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    ui.global::<CommandPickerState>()
                        .set_detail_removable(false);
                    if command_id >= LIBRARY_MODULE_PICKER_ID_BASE {
                        let idx = (command_id - LIBRARY_MODULE_PICKER_ID_BASE) as usize;
                        let library = manager.module_library.lock().expect("Poisoned");
                        if let Some((path, template)) = library.get(idx) {
                            let picker = ui.global::<CommandPickerState>();
                            picker.set_detail(library_module_to_command_def(idx, path, template));
                            picker.set_has_detail(true);
                        }
                        return;
                    }
                    if command_id >= MODULE_PICKER_ID_BASE {
                        let project = manager.app_state.get_project();
                        let idx = (command_id - MODULE_PICKER_ID_BASE) as usize;
                        if let Some(definition) = project.modules.get(idx) {
                            let detail = module_to_command_def(idx, definition, &project);
                            let picker = ui.global::<CommandPickerState>();
                            picker.set_detail(detail);
                            picker.set_has_detail(true);
                            picker.set_detail_removable(
                                evanalyzer_app::modules::unused_modules(&project)
                                    .contains(&definition.key),
                            );
                        }
                        return;
                    }
                    if let Some(detail) = manager.command_detail(command_id) {
                        let picker = ui.global::<CommandPickerState>();
                        picker.set_detail(detail);
                        picker.set_has_detail(true);
                    }
                });

            // A command's details for the AI assistant, as the picker
            // shows them.
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_describe(move |command_id| {
                    manager.command_detail(command_id).unwrap_or_default()
                });
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_library_modules(move || {
                    ModelRc::new(VecModel::from(manager.library_modules()))
                });

            // The AI assistant's "+" and its Undo.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_add_command(move |command_id| manager.add_command(command_id));
            // Where the user is, for the AI assistant's requests.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_ai_workspace(move || manager.ai_workspace().into());
            // The code editor's Apply: into its step, by the step's id.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_apply_script(move |text| manager.apply_script_editor(text.to_string()));
            // A click between two steps (or on one): the cursor moves.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_place_cursor(move |after| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id();
                    if let Ok(pipeline_id) = u32::try_from(pipeline_id) {
                        manager.place_cursor(pipeline_id, after);
                    }
                });
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_remove_added_step(move |pipeline_id, step_id| {
                    manager.remove_added_step(pipeline_id, step_id)
                });

            // Picker: confirm - insert the command. The picker stays open for
            // the next step, which goes in after this one.
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_confirm(move |command_id| manager.picker_confirm(command_id, false));
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_confirm_steps(move |command_id| manager.picker_confirm(command_id, true));

            // "Open" on a module card: its steps in the panel - asking first
            // if other steps use the module too.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_open_module(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        return;
                    }
                    let shown = manager.open_module_path(pipeline_id);
                    manager.edit_module(pipeline_id, shown, step_idx as usize);
                });

            // "‹ Back" from an opened module: the steps it was opened from
            // again - the module's it's nested in, or the pipeline's.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_close_module(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                manager.close_module_level();
                let pipeline_id =
                    ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), true);
            });

            // "View" on a module card: its steps in the panel, read only.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_view_module(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    manager.open_module_in_panel(pipeline_id, step_idx as usize, true);
                });

            // A problem in the panel's list: its pipeline, with the card of its
            // step expanded - for a module's own, the first step using it,
            // opened.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_show_problem(move |index| manager.show_problem(index as usize));

            // A row of the Measurements panel: the step that measured it.
            let manager = self.clone();
            ui.global::<crate::MeasurementsState>()
                .on_show_step(move |name| manager.show_measurement_step(&name));

            // ▸ / ▾ of a module card's section: open or close it - in
            // place, the card isn't rebuilt.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_toggle_pin({
                let manager = manager.clone();
                move |step_idx, name| manager.toggle_pin(step_idx, &name)
            });
            ui.global::<PipelinesPanelState>().on_toggle_pin_section({
                let manager = manager.clone();
                move |step_idx, section| manager.toggle_pin_section(step_idx, &section)
            });
            ui.global::<PipelinesPanelState>().on_toggle_pin_step({
                let manager = manager.clone();
                move |step_idx| manager.toggle_pin_step(step_idx)
            });
            // The Tuning dock's "Find a setting".
            ui.global::<PipelinesPanelState>().on_tuning_query_changed({
                let manager = manager.clone();
                move |_| {
                    if let Some(ui) = manager.ui.upgrade() {
                        let pipeline = ui.global::<PipelinesPanelState>().get_active_pipeline_id();
                        if pipeline >= 0 {
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline as u32),
                                false,
                            );
                        }
                    }
                }
            });
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_toggle_section(move |step_idx, section| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let state = ui.global::<PipelinesPanelState>();
                    let pipeline_id = state.get_active_pipeline_id() as u32;
                    let Some(card) = state.get_active_commands().row_data(step_idx as usize) else {
                        return;
                    };
                    let key = (pipeline_id, card.step_id.to_string(), section.to_string());
                    let open = {
                        let mut open_sections = manager.open_sections.lock().expect("Poisoned");
                        if open_sections.remove(&key) {
                            false
                        } else {
                            open_sections.insert(key);
                            true
                        }
                    };
                    let views = card.section_views.clone();
                    for i in 0..views.row_count() {
                        if let Some(mut view) = views.row_data(i)
                            && view.name == section
                        {
                            view.open = open;
                            views.set_row_data(i, view);
                        }
                    }
                });

            // A problem's fix ("Add class 1").
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_fix_problem(move |index| manager.fix_problem(index as usize));

            // "Settings" in the opened module's bar: the module settings dialog.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_open_module_settings(move || {
                    manager.show_module_settings(None);
                });

            // ✎ next to an exposed setting: the dialog at its parameter.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_edit_exposed(move |step_idx, path| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    let Some(key) = manager.open_module_key(pipeline_id) else {
                        return;
                    };
                    let id = {
                        let project = manager.app_state.get_project();
                        project
                            .modules
                            .iter()
                            .find(|d| d.key == key)
                            .and_then(|definition| {
                                let step = definition.steps.get(step_idx as usize)?;
                                evanalyzer_app::modules::parameter_for_setting(
                                    definition, step.id, &path,
                                )
                            })
                    };
                    if id.is_some() {
                        manager.show_module_settings(id);
                    }
                });

            // The dialog's name and description. No refill: the line being
            // typed in keeps its focus.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_name_edited(move |name| {
                    manager.edit_open_module_definition(|definition| {
                        let name = name.trim();
                        if name.is_empty() {
                            return false;
                        }
                        definition.meta.name = name.to_string();
                        true
                    });
                });
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_description_edited(move |description| {
                    manager.edit_open_module_definition(|definition| {
                        definition.meta.short_description = description.to_string();
                        true
                    });
                });

            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_long_description_edited(move |description| {
                    manager.edit_open_module_definition(|definition| {
                        definition.meta.description = description.to_string();
                        true
                    });
                });

            // The first author: both empty removes it.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_author_edited(move |name, organization| {
                    manager.edit_open_module_definition(|definition| {
                        set_first_author(&mut definition.meta.authors, &name, &organization);
                        true
                    });
                });

            // "Reset help text": the bound setting's own help again.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_help_reset(move |id| {
                    let id = ModuleParamKey::from(id.as_str());
                    if manager.edit_open_module_definition(|definition| {
                        let Some(label) = definition
                            .parameters
                            .iter()
                            .find(|p| p.key == id)
                            .map(|p| p.label.clone())
                        else {
                            return false;
                        };
                        evanalyzer_app::modules::edit_parameter(definition, &id, &label, "")
                    }) {
                        manager.fill_module_settings(-1);
                    }
                });

            // A parameter renamed or its help text edited - no refill either
            // (the field keeps the text typed); only its row follows, so the
            // list and the form show it when it's chosen again.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_name_edited(move |id, label| {
                    let key = ModuleParamKey::from(id.as_str());
                    if manager.edit_open_module_definition(|definition| {
                        let Some(description) = definition
                            .parameters
                            .iter()
                            .find(|p| p.key == key)
                            .map(|p| p.description.clone())
                        else {
                            return false;
                        };
                        evanalyzer_app::modules::edit_parameter(
                            definition,
                            &key,
                            &label,
                            &description,
                        )
                    }) {
                        manager.update_parameter_row(&id, |row| row.label = label);
                    }
                });
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_help_edited(move |id, description| {
                    let key = ModuleParamKey::from(id.as_str());
                    if manager.edit_open_module_definition(|definition| {
                        let Some(label) = definition
                            .parameters
                            .iter()
                            .find(|p| p.key == key)
                            .map(|p| p.label.clone())
                        else {
                            return false;
                        };
                        evanalyzer_app::modules::edit_parameter(
                            definition,
                            &key,
                            &label,
                            &description,
                        )
                    }) {
                        manager.update_parameter_row(&id, |row| row.description = description);
                    }
                });

            // The parameter's section on the module card - no refill while
            // typing either; the card shows it on close.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_section_edited(move |id, section| {
                    if manager.edit_open_module_definition(|definition| {
                        evanalyzer_app::modules::set_parameter_section(
                            definition,
                            &ModuleParamKey::from(id.as_str()),
                            &section,
                        )
                    }) {
                        let section = section.trim().into();
                        manager.update_parameter_row(&id, |row| row.section = section);
                    }
                });

            // ↑/↓: the parameter's place on the module card.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_moved(move |id, delta| {
                    if manager.edit_open_module_definition(|definition| {
                        evanalyzer_app::modules::move_parameter(
                            definition,
                            &ModuleParamKey::from(id.as_str()),
                            delta,
                        )
                    }) {
                        manager.fill_module_settings(-1);
                    }
                });

            // ✕: the parameter is no longer exposed.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_removed(move |id| {
                    if manager.edit_open_module_definition(|definition| {
                        evanalyzer_app::modules::remove_parameter(
                            definition,
                            &ModuleParamKey::from(id.as_str()),
                        )
                    }) {
                        manager.pipeline_settings_changed();
                        manager.fill_module_settings(-1);
                    }
                });

            // ✕ next to what a parameter sets: it no longer sets it.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_binding_removed(move |id, step_id, path| {
                    if manager.edit_open_module_definition(|definition| {
                        evanalyzer_app::modules::remove_binding(
                            definition,
                            &ModuleParamKey::from(id.as_str()),
                            evanalyzer_cfg::core_types::StepId(step_id as u32),
                            &path,
                        )
                    }) {
                        manager.pipeline_settings_changed();
                        manager.fill_module_settings(manager.editing_parameter(&id));
                    }
                });

            // "Also set…": the parameter sets that setting too.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_binding_added(move |id, index| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    let Some(key) = manager.open_module_key(pipeline_id) else {
                        return;
                    };
                    let parameter = ModuleParamKey::from(id.as_str());
                    let target = evanalyzer_app::modules::bindable_settings(
                        &manager.app_state.get_project().modules,
                        &key,
                        &parameter,
                    )
                    .into_iter()
                    .nth(index as usize);
                    let Some((step_id, path, _)) = target else {
                        return;
                    };
                    if manager.edit_open_module_definition(|definition| {
                        evanalyzer_app::modules::add_binding(definition, &parameter, step_id, &path)
                            .is_ok()
                    }) {
                        manager.pipeline_settings_changed();
                        manager.fill_module_settings(manager.editing_parameter(&id));
                    }
                });

            // ✎: what changes from now on can be undone with Cancel.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_edit_started(move |_key| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    let Some(key) = manager.open_module_key(pipeline_id) else {
                        return;
                    };
                    *manager.parameter_edit_snapshot.lock().expect("Poisoned") = manager
                        .app_state
                        .get_project()
                        .modules
                        .iter()
                        .find(|d| d.key == key)
                        .cloned();
                });

            // Apply: the changes stay.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_edit_applied(move || {
                    *manager.parameter_edit_snapshot.lock().expect("Poisoned") = None;
                    manager.rekey_open_module();
                    manager.fill_module_settings(-1);
                });

            // Cancel: the module as it was at ✎.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>()
                .on_parameter_edit_cancelled(move || {
                    let Some(snapshot) = manager
                        .parameter_edit_snapshot
                        .lock()
                        .expect("Poisoned")
                        .take()
                    else {
                        return;
                    };
                    if manager.edit_open_module_definition(|definition| {
                        if definition.key != snapshot.key {
                            return false;
                        }
                        *definition = snapshot;
                        true
                    }) {
                        manager.pipeline_settings_changed();
                    }
                    manager.fill_module_settings(-1);
                });

            // Close: the panel shows the new name and ◆/◇. A parameter still
            // opened keeps its changes.
            let manager = self.clone();
            ui.global::<ModuleSettingsState>().on_close(move || {
                *manager.parameter_edit_snapshot.lock().expect("Poisoned") = None;
                manager.rekey_open_module();
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
                let pipeline_id =
                    ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
            });

            // "Edit in place" on a module card: a module of its own
            // with the step's values, opened - other uses untouched. A copy
            // (others use the module) is named first; the only use is
            // edited at once.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_edit_module_in_place(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        return;
                    }
                    let copy = {
                        let mut project = manager.app_state.get_project_write();
                        evanalyzer_app::modules::in_place_copy(
                            &mut project,
                            &manager.shown_list(pipeline_id),
                            step_idx as usize,
                        )
                    };
                    match copy {
                        Ok(Some(copy)) => {
                            *manager.pending_in_place.lock().expect("Poisoned") =
                                Some((pipeline_id, step_idx as usize));
                            let state = ui.global::<InPlaceCopyState>();
                            state.set_module_name(copy.module.into());
                            state.set_other_uses(copy.other_uses as i32);
                            state.set_from_library(copy.from_library);
                            state.set_name(copy.suggested_name.into());
                            state.set_error("".into());
                            ui.global::<GlobalAppState>()
                                .set_active_dialog(DialogType::InPlaceCopy);
                        }
                        Ok(None) => {
                            manager.edit_in_place(&ui, pipeline_id, step_idx as usize, None)
                        }
                        Err(e) => show_in_place_failure(&ui, &e),
                    }
                });

            // The copy's name typed: whether it can be taken.
            let manager = self.clone();
            ui.global::<InPlaceCopyState>().on_name_edited(move |name| {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let problem = evanalyzer_app::modules::copy_name_problem(
                    &manager.app_state.get_project(),
                    &name,
                );
                ui.global::<InPlaceCopyState>()
                    .set_error(problem.unwrap_or_default().into());
            });

            // "Create copy and edit".
            let manager = self.clone();
            ui.global::<InPlaceCopyState>().on_confirm(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let state = ui.global::<InPlaceCopyState>();
                let name = state.get_name().to_string();
                if let Some(problem) = evanalyzer_app::modules::copy_name_problem(
                    &manager.app_state.get_project(),
                    &name,
                ) {
                    state.set_error(problem.into());
                    return;
                }
                let Some((pipeline_id, step_idx)) =
                    manager.pending_in_place.lock().expect("Poisoned").take()
                else {
                    return;
                };
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
                manager.edit_in_place(&ui, pipeline_id, step_idx, Some(&name));
            });

            let manager = self.clone();
            ui.global::<InPlaceCopyState>().on_cancel(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                *manager.pending_in_place.lock().expect("Poisoned") = None;
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
            });

            // "Expand" on a module card: its steps in its place.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_expand_module(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    let result = {
                        let mut project = manager.app_state.get_project_write();
                        evanalyzer_app::modules::expand_module(
                            &mut project,
                            manager.shown_list(pipeline_id),
                            step_idx as usize,
                        )
                    };
                    if let Err(e) = result {
                        let warning = ui.global::<WarningState>();
                        warning.set_info(false);
                        warning.set_title("Cannot expand the module".into());
                        warning.set_message(e.to_string().into());
                        ui.global::<GlobalAppState>()
                            .set_active_dialog(DialogType::Warning);
                        return;
                    }
                    manager.pipeline_settings_changed();
                    manager
                        .sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
                });

            // ◇/◆ on a setting inside an opened module: hide it if exposed; else
            // expose it - asking first if existing parameters could set it.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_toggle_exposed(move |step_idx, path| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    let Some(key) = manager.open_module_key(pipeline_id) else {
                        return;
                    };
                    let step_idx = step_idx as usize;
                    let path = path.to_string();
                    let ask = {
                        let mut project = manager.app_state.get_project_write();
                        let definitions = project.modules.clone();
                        let Some(definition) = project.modules.iter_mut().find(|d| d.key == key)
                        else {
                            return;
                        };
                        let Some((step_id, (setting, label))) =
                            definition.steps.get(step_idx).and_then(|step| {
                                Some((
                                    step.id,
                                    evanalyzer_app::modules::step_setting(
                                        &definitions,
                                        step,
                                        &path,
                                    )?,
                                ))
                            })
                        else {
                            return;
                        };
                        let exposed =
                            evanalyzer_app::modules::exposed_settings(definition, step_id)
                                .contains(&path);
                        let candidates = if exposed {
                            Vec::new()
                        } else {
                            evanalyzer_app::modules::compatible_parameters(
                                &definitions,
                                &key,
                                &setting,
                            )
                        };
                        if candidates.is_empty() {
                            evanalyzer_app::modules::toggle_exposed(
                                definition,
                                step_id,
                                &path,
                                &label,
                                &setting.value,
                            );
                            None
                        } else {
                            Some((label, candidates))
                        }
                    };
                    match ask {
                        None => {
                            manager.pipeline_settings_changed();
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline_id),
                                false,
                            );
                        }
                        Some((label, candidates)) => {
                            // Each with what it sets already - parameters of equal
                            // steps are often named alike.
                            let (choices, details): (
                                Vec<slint::SharedString>,
                                Vec<slint::SharedString>,
                            ) = {
                                let project = manager.app_state.get_project();
                                std::iter::once(("New parameter".to_string(), String::new()))
                                    .chain(candidates.iter().map(|(id, l)| {
                                        (
                                            format!("Add to “{l}”"),
                                            parameter_target(&project, &key, id)
                                                .map(|target| format!("sets {target}"))
                                                .unwrap_or_default(),
                                        )
                                    }))
                                    .map(|(choice, detail)| (choice.into(), detail.into()))
                                    .unzip()
                            };
                            *manager.pending_expose.lock().expect("Poisoned") = Some((
                                pipeline_id,
                                step_idx,
                                path,
                                candidates.into_iter().map(|(id, _)| id).collect(),
                            ));
                            let choice = ui.global::<ExposeChoiceState>();
                            choice.set_setting_name(label.into());
                            choice.set_choices(ModelRc::new(VecModel::from(choices)));
                            choice.set_details(ModelRc::new(VecModel::from(details)));
                            ui.global::<GlobalAppState>()
                                .set_active_dialog(DialogType::ExposeChoice);
                        }
                    }
                });

            // "Expose setting": 0 = a new parameter, else the n-th candidate.
            let manager = self.clone();
            ui.global::<ExposeChoiceState>().on_chosen(move |choice| {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
                let Some((pipeline_id, step_idx, path, candidates)) =
                    manager.pending_expose.lock().expect("Poisoned").take()
                else {
                    return;
                };
                let Some(key) = manager.open_module_key(pipeline_id) else {
                    return;
                };
                {
                    let mut project = manager.app_state.get_project_write();
                    let definitions = project.modules.clone();
                    let Some(definition) = project.modules.iter_mut().find(|d| d.key == key) else {
                        return;
                    };
                    let Some((step_id, (setting, label))) =
                        definition.steps.get(step_idx).and_then(|step| {
                            Some((
                                step.id,
                                evanalyzer_app::modules::step_setting(&definitions, step, &path)?,
                            ))
                        })
                    else {
                        return;
                    };
                    match candidates.get((choice as usize).wrapping_sub(1)) {
                        Some(key) if choice > 0 => {
                            if let Err(e) = evanalyzer_app::modules::add_binding(
                                definition, key, step_id, &path,
                            ) {
                                warn!("Could not add the setting to the parameter: {e}");
                            }
                        }
                        _ => {
                            evanalyzer_app::modules::toggle_exposed(
                                definition,
                                step_id,
                                &path,
                                &label,
                                &setting.value,
                            );
                        }
                    }
                }
                manager.pipeline_settings_changed();
                manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
            });

            let manager = self.clone();
            ui.global::<ExposeChoiceState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    *manager.pending_expose.lock().expect("Poisoned") = None;
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // "Save to library…" on a module card: the template dialog.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_save_module_to_library(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    let found = {
                        let project = manager.app_state.get_project();
                        manager
                            .shown_steps(&project, pipeline_id)
                            .and_then(|steps| steps.get(step_idx as usize))
                            .and_then(|step| match &step.content {
                                StepContent::Module(instance) => project
                                    .modules
                                    .iter()
                                    .find(|d| d.key == instance.key)
                                    .map(|d| (d.key.clone(), d.meta.clone())),
                                StepContent::Command(_) => None,
                            })
                    };
                    if let Some((key, meta)) = found {
                        manager
                            .template_controller
                            .start_module_template_save(key, meta);
                    }
                });

            // "Update to vN" on a module card: asks, then takes the library's
            // version.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_update_module(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    let found = {
                        let project = manager.app_state.get_project();
                        let library = manager.module_library.lock().expect("Poisoned");
                        manager
                            .shown_steps(&project, pipeline_id)
                            .and_then(|steps| steps.get(step_idx as usize))
                            .and_then(|step| match &step.content {
                                StepContent::Module(instance) => {
                                    project.modules.iter().find(|d| d.key == instance.key)
                                }
                                StepContent::Command(_) => None,
                            })
                            .and_then(|definition| {
                                let (index, version) = evanalyzer_app::modules::update_available(
                                    definition, &library,
                                )?;
                                Some((
                                    definition.key.clone(),
                                    definition.meta.name.clone(),
                                    definition.origin.as_ref().map_or(0, |o| o.version),
                                    version,
                                    evanalyzer_app::modules::modified_since_inserted(
                                        definition,
                                        &project.modules,
                                    ),
                                    index,
                                ))
                            })
                    };
                    let Some((key, name, from, to, changed_here, index)) = found else {
                        return;
                    };
                    *manager.pending_update.lock().expect("Poisoned") = Some((key, index));
                    let state = ui.global::<ModuleUpdateState>();
                    state.set_module_name(name.into());
                    state.set_versions(format!("v{from} → v{to}").into());
                    state.set_changed_here(changed_here);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::ModuleUpdate);
                });

            let manager = self.clone();
            ui.global::<ModuleUpdateState>().on_confirm(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
                let Some((key, index)) = manager.pending_update.lock().expect("Poisoned").take()
                else {
                    return;
                };
                let Some((path, template)) = manager
                    .module_library
                    .lock()
                    .expect("Poisoned")
                    .get(index)
                    .cloned()
                else {
                    return;
                };
                let result = {
                    let mut project = manager.app_state.get_project_write();
                    evanalyzer_app::modules::update_from_library(
                        &mut project,
                        &key,
                        &template,
                        &evanalyzer_app::modules::library_name(&path),
                    )
                };
                if let Err(e) = result {
                    warn!("Could not update the module: {e}");
                    return;
                }
                manager.pipeline_settings_changed();
                let pipeline_id =
                    ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
            });

            let manager = self.clone();
            ui.global::<ModuleUpdateState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    *manager.pending_update.lock().expect("Poisoned") = None;
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // "Create module…" on a step card: the dialog, starting with that step.
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_create_module(move |step_idx| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    // The steps shown: the pipeline's or an opened module's.
                    let names: Vec<slint::SharedString> = {
                        let project = manager.app_state.get_project();
                        let Some(steps) = manager.shown_steps(&project, pipeline_id) else {
                            return;
                        };
                        // As the cards show them: by their ids.
                        steps
                            .iter()
                            .map(|step| step_ref(&project, step).into())
                            .collect()
                    };
                    let state = ui.global::<CreateModuleState>();
                    state.set_pipeline_id(pipeline_id as i32);
                    state.set_step_names(ModelRc::new(VecModel::from(names)));
                    state.set_name("".into());
                    manager.refresh_module_plan(&ui, step_idx, step_idx);
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::CreateModule);
                });

            let manager = self.clone();
            ui.global::<CreateModuleState>()
                .on_range_changed(move |from, to| {
                    if let Some(ui) = manager.ui.upgrade() {
                        manager.refresh_module_plan(&ui, from.min(to), from.max(to));
                    }
                });

            let manager = self.clone();
            ui.global::<CreateModuleState>()
                .on_role_changed(move |row, role| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let rows = ui.global::<CreateModuleState>().get_classes();
                    if let Some(mut data) = rows.row_data(row as usize) {
                        data.role = role;
                        rows.set_row_data(row as usize, data);
                    }
                });

            let manager = self.clone();
            ui.global::<CreateModuleState>().on_confirm(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let state = ui.global::<CreateModuleState>();
                let pipeline_id = PipelineId(state.get_pipeline_id() as u32);
                let range = state.get_from_step() as usize..=state.get_to_step() as usize;
                let roles: Vec<(ObjectClass, ClassRole)> = state
                    .get_classes()
                    .iter()
                    .filter_map(|row| {
                        let class = ObjectClass::from_text(row.class_text.as_str())?;
                        let role = match row.role {
                            0 => ClassRole::Local,
                            1 => ClassRole::Parameter,
                            _ => ClassRole::Fixed,
                        };
                        Some((class, role))
                    })
                    .collect();
                let result = {
                    let mut project = manager.app_state.get_project_write();
                    evanalyzer_app::modules::create_module(
                        &mut project,
                        manager.shown_list(pipeline_id.0),
                        range,
                        state.get_name().as_str(),
                        &roles,
                    )
                };
                match result {
                    Ok(key) => {
                        // The user (app settings) is the new module's author.
                        let author = manager
                            .app_state
                            .app_settings
                            .lock()
                            .expect("Poisoned")
                            .author
                            .clone();
                        if let Some(author) = author
                            && let Some(definition) = manager
                                .app_state
                                .get_project_write()
                                .modules
                                .iter_mut()
                                .find(|d| d.key == key)
                        {
                            set_first_author(
                                &mut definition.meta.authors,
                                &author.full_name,
                                &author.organization,
                            );
                        }
                        ui.global::<GlobalAppState>()
                            .set_active_dialog(DialogType::None);
                        manager.pipeline_settings_changed();
                        manager.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                    }
                    Err(e) => state.set_error(e.to_string().into()),
                }
            });

            let manager = self.clone();
            ui.global::<CreateModuleState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            self.register_section_callbacks(&ui);
            self.register_runs_on(&ui);

            // Picker: "Remove from project" on an unused module.
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_remove_module(move |command_id| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    if !(MODULE_PICKER_ID_BASE..LIBRARY_MODULE_PICKER_ID_BASE).contains(&command_id)
                    {
                        return;
                    }
                    let idx = (command_id - MODULE_PICKER_ID_BASE) as usize;
                    let result = {
                        let mut project = manager.app_state.get_project_write();
                        match project.modules.get(idx).map(|d| d.key.clone()) {
                            Some(key) => evanalyzer_app::modules::remove_module(&mut project, &key),
                            None => return,
                        }
                    };
                    if let Err(e) = result {
                        warn!("Could not remove the module: {e}");
                        return;
                    }
                    manager.after_modules_removed(&ui);
                });

            // Picker: "Remove" next to "N modules no pipeline uses".
            let manager = self.clone();
            ui.global::<CommandPickerState>()
                .on_remove_unused_modules(move || {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let removed = evanalyzer_app::modules::remove_unused_modules(
                        &mut manager.app_state.get_project_write(),
                    );
                    if !removed.is_empty() {
                        manager.after_modules_removed(&ui);
                    }
                });

            // Picker: cancel - close dialog
            let manager = self.clone();
            ui.global::<CommandPickerState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // The code editor's draft.
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_draft(move |text, now| manager.script_draft_changed(text.into(), now));
            let manager = self.clone();
            ui.global::<crate::CodeEditorState>()
                .on_draft_ended(move || manager.script_draft_ended());

            // Step parameter changed
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_param_changed(
                move |step_idx, parameter_name, value| {
                    let Some(ui) = manager.ui.upgrade() else {
                        return;
                    };
                    let pipeline_id =
                        ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                    // The code editor opened for this setting: only which
                    // step its draft is for, nothing changes.
                    if let Some(applied) = value.strip_prefix("draft-target:") {
                        manager.set_script_draft_target(
                            pipeline_id,
                            step_idx.max(0) as usize,
                            &parameter_name,
                            applied,
                        );
                        return;
                    }
                    if manager.viewing(pipeline_id) {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        return;
                    }
                    let param_name = parameter_name.as_str().to_owned();
                    let value_str = value.as_str().to_owned();

                    // Apply the change and capture the new summary + the updated value
                    // (so we can write it back into the UI model - otherwise the next
                    // re-bind from set_row_data would revert the displayed value to the
                    // pre-change one and dropdown/spinner selections appear "lost").
                    //
                    // Parameter names are either flat ("kernel_size", "criteria.min_size")
                    // or group-item paths ("thresholds.0.method") where the middle segment
                    // is a numeric index into the module. We resolve both shapes from the
                    // ParameterDef tree returned by to_parameters().
                    let is_toggle = value_str.starts_with("toggle:");
                    let nested_path: Option<(String, usize, String)> = {
                        let mut parts = param_name.splitn(3, '.');
                        match (parts.next(), parts.next(), parts.next()) {
                            (Some(g), Some(i), Some(f)) => i
                                .parse::<usize>()
                                .ok()
                                .map(|idx| (g.to_string(), idx, f.to_string())),
                            _ => None,
                        }
                    };

                    // A Script step's `param` lines that don't parse.
                    let mut script_problem: Option<String> = None;
                    let (new_summary, params_now, needs_full_resync) = {
                        let mut project = manager.app_state.get_project_write();
                        let definitions = project.modules.clone();
                        // A measurement setting is picked by label - in an
                        // opened module among the module's own.
                        let measurements = match manager.open_module_key(pipeline_id) {
                            Some(key) => evanalyzer_app::modules::module_measurement_choices(
                                &project, &key,
                            ),
                            None => evanalyzer_app::modules::measurement_choices(&project),
                        };
                        let Some(step) = manager
                            .shown_steps_mut(&mut project, pipeline_id)
                            .and_then(|steps| steps.get_mut(step_idx as usize))
                        else {
                            return;
                        };
                        // A module: its parameter is named by its key.
                        let step_id = step.id;
                        if let StepContent::Module(instance) = &mut step.content {
                            if let Err(e) = evanalyzer_app::modules::set_module_parameter(
                                instance,
                                &definitions,
                                &ModuleParamKey::from(param_name.as_str()),
                                &value_str,
                            ) {
                                warn!("Module parameter {param_name}: {e}");
                            }
                            // Inside an opened module, a parameter of it may
                            // set this one: the value becomes its default.
                            if let Some(key) = manager.open_module_key(pipeline_id)
                                && let Some(definition) =
                                    project.modules.iter_mut().find(|d| d.key == key)
                            {
                                evanalyzer_app::modules::bound_setting_edited(
                                    definition,
                                    &definitions,
                                    step_id,
                                    &param_name,
                                );
                            }
                            drop(project);
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline_id),
                                false,
                            );
                            manager.pipeline_settings_changed();
                            return;
                        }
                        let Some(command) = step.command_mut() else {
                            return;
                        };
                        let classes_before = script_classes(command);
                        let value_str = evanalyzer_app::modules::measurement_setting_text(
                            command,
                            &param_name,
                            &value_str,
                            &measurements,
                        );
                        evanalyzer_app::modules::apply_command_param(
                            command,
                            &param_name,
                            &value_str,
                        );

                        // A PixelClassifier/AiObjectClassifier's `segmentation_mapping`
                        // row count is driven by the loaded model's own class count,
                        // not something the user adds/removes rows for - resize it to
                        // match whenever the model changes. This changes the module's
                        // row count (not just one value), so the single-value patch
                        // below can't reflect it; fall back to a full resync instead,
                        // same as a changed field set does.
                        let mut needs_full_resync = false;
                        if param_name == "model_path" {
                            match command {
                                PipelineCommand::PixelClassifier(settings) => {
                                    reconcile_pixel_classifier_mapping(
                                        manager.app_state.backend().files(),
                                        settings,
                                    );
                                    needs_full_resync = true;
                                }
                                PipelineCommand::AiObjectClassifier(settings) => {
                                    reconcile_ai_object_classifier_mapping(
                                        manager.app_state.backend().files(),
                                        settings,
                                    );
                                    needs_full_resync = true;
                                }
                                // The card below the file field (or its
                                // warning) is for the new file now.
                                PipelineCommand::UNet(_)
                                | PipelineCommand::Stardist(_)
                                | PipelineCommand::Cellpose(_)
                                | PipelineCommand::Spotnet(_) => {
                                    needs_full_resync = true;
                                }
                                _ => {}
                            }
                        }

                        // A class param: the script's card names its classes.
                        if classes_before != script_classes(command) {
                            needs_full_resync = true;
                        }

                        // A new script: its `param`s are the step's settings now.
                        if param_name == "source"
                            && let PipelineCommand::Script(settings) = command
                        {
                            needs_full_resync = true;
                            if let Err(e) =
                                evanalyzer_app::modules::declared_script_params(&settings.source)
                            {
                                script_problem = Some(e);
                            }
                        }
                        let mut parameters =
                            evanalyzer_app::modules::command_parameters(command);
                        // The ranges of the sizes beside a unit follow it.
                        if parameters.iter().any(|p| {
                            p.name == param_name && p.param_type == CfgParamType::SizeUnits
                        }) {
                            needs_full_resync = true;
                        }
                        evanalyzer_app::modules::show_measurement_choices(
                            &mut parameters,
                            &measurements,
                        );
                        let mut result = (command.to_summary(), parameters, needs_full_resync);
                        // A setting of the opened module a parameter sets: the
                        // new value becomes the parameter's default (else it
                        // would never run), and the other settings it sets
                        // show it too.
                        if let Some(key) = manager.open_module_key(pipeline_id)
                            && let Some(definition) =
                                project.modules.iter_mut().find(|d| d.key == key)
                            && evanalyzer_app::modules::bound_setting_edited(
                                definition,
                                &definitions,
                                step_id,
                                &param_name,
                            )
                        {
                            result.2 = true;
                        }
                        result
                    }; // write lock dropped here

                    if let Some(problem) = script_problem {
                        manager.show_warning_titled(
                            "Script parameters",
                            &format!(
                                "A param of the script has a problem, so the step shows no settings for its params:\n{problem}"
                            ),
                        );
                    }

                    if needs_full_resync {
                        manager.sync_steps_of_selected_pipeline_to_slint(
                            PipelineId(pipeline_id),
                            false,
                        );
                        manager.pipeline_settings_changed();
                        return;
                    }

                    // Update the affected step in the Slint model: summary + the
                    // changed param's value (and, for multi-select toggles, its flags).
                    let model = ui.global::<PipelinesPanelState>().get_active_commands();
                    let Some(mut cmd) = model.row_data(step_idx as usize) else {
                        return;
                    };
                    cmd.summary = new_summary.into();
                    let params = cmd.parameters.clone();
                    let advanced_ui = cmd.advanced_parameters.clone();
                    // Compare/patch against the settings exactly as displayed: advanced
                    // ones split off (and left out while collapsed).
                    let show_advanced = ui
                        .global::<PipelinesPanelState>()
                        .get_always_show_advanced()
                        || cmd.show_advanced;
                    cmd.advanced_changed = advanced_stats(&params_now).1 as i32;
                    // A Color Filter's range editor follows its values.
                    if cmd.hsv.row_count() > 0 {
                        cmd.hsv = ModelRc::new(VecModel::from(color_filter_range(
                            &cmd.name,
                            &params_now,
                        )));
                    }
                    let params_now = filter_for_display(params_now, show_advanced);

                    if let Some((group_name, idx, field_name)) = nested_path {
                        // Nested group field: find the group CommandParameter, then either
                        // patch fields[k].value inside group_items[idx], or - if changing this
                        // field altered *which* fields that group item has (e.g. a
                        // "thresholds.0.method" switch to Otsu adding a "method.classes"
                        // dropdown, or a "thresholds.0.method.classes" switch to Three adding
                        // "method.classes.middleClass") - fall back to a full resync, the same
                        // "field set changed" guard the flat (non-grouped) case below already
                        // has. Without this, a nested rich-enum variant switch inside a group
                        // item only took effect after some *other*, unrelated change happened
                        // to trigger a full resync.
                        let new_group_fields = params_now
                            .iter()
                            .find(|p| p.name == group_name)
                            .and_then(|p| p.groups.get(idx));
                        let new_field_names: Vec<String> = new_group_fields
                            .map(|fields| fields.iter().map(|fd| fd.name.clone()).collect())
                            .unwrap_or_default();

                        let mut old_field_names = Vec::new();
                        let mut old_fields_model = None;
                        for i in 0..params.row_count() {
                            if let Some(p) = params.row_data(i)
                                && p.name.as_str() == group_name {
                                    if let Some(item) = p.group_items.row_data(idx) {
                                        let fields = item.fields.clone();
                                        old_field_names = (0..fields.row_count())
                                            .filter_map(|k| {
                                                fields.row_data(k).map(|fd| fd.name.to_string())
                                            })
                                            .collect();
                                        old_fields_model = Some(fields);
                                    }
                                    break;
                                }
                        }

                        if old_field_names != new_field_names {
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline_id),
                                false,
                            );
                            manager.pipeline_settings_changed();
                            return;
                        }

                        let (new_param_value, new_options) = new_group_fields
                            .and_then(|item| item.iter().find(|fd| fd.name == field_name))
                            .map(|fd| (fd.value.clone(), options_following_value(fd)))
                            .unwrap_or_default();
                        if let Some(fields) = old_fields_model {
                            for k in 0..fields.row_count() {
                                if let Some(mut lp) = fields.row_data(k)
                                    && lp.name.as_str() == field_name {
                                        lp.value = new_param_value.clone().into();
                                        if let Some(options) = &new_options {
                                            lp.options = string_model(options);
                                        }
                                        fields.set_row_data(k, lp);
                                        break;
                                    }
                            }
                        }
                        // The Tuning panel's copy, if pinned.
                        patch_tuned_value(
                            &ui.global::<PipelinesPanelState>(),
                            step_idx,
                            &param_name,
                            &new_param_value,
                        );
                        model.set_row_data(step_idx as usize, cmd);
                    } else {
                        // Some fields (e.g. a "function" dropdown backed by a Rust enum whose
                        // variants each carry their own sub-fields) change *which* parameters
                        // exist, not just one value, when switched. Patching a single row in
                        // that case would leave stale fields on screen or miss new ones, so
                        // detect a changed field set and fall back to a full resync — the same
                        // thing add_group_item/remove_group_item already do for the other case
                        // where the parameter list's shape can change.
                        let old_names: Vec<String> = (0..params.row_count())
                            .filter_map(|i| params.row_data(i).map(|p| p.name.to_string()))
                            .chain((0..advanced_ui.row_count()).filter_map(|i| {
                                advanced_ui.row_data(i).map(|p| p.name.to_string())
                            }))
                            .collect();
                        let new_names: Vec<String> = params_now
                            .iter()
                            .filter(|p| !p.advanced)
                            .chain(params_now.iter().filter(|p| p.advanced && show_advanced))
                            .map(|p| p.name.clone())
                            .collect();
                        if old_names != new_names {
                            manager.sync_steps_of_selected_pipeline_to_slint(
                                PipelineId(pipeline_id),
                                false,
                            );
                            manager.pipeline_settings_changed();
                            return;
                        }

                        // Flat parameter, field set unchanged: patch the single value (and
                        // flags for multi-select) in place.
                        let (new_param_value, new_options) = params_now
                            .into_iter()
                            .find(|p| p.name == param_name)
                            .map(|p| {
                                let options = options_following_value(&p);
                                (p.value, options)
                            })
                            .unwrap_or_default();
                        'patch: for list in [&params, &advanced_ui] {
                            for i in 0..list.row_count() {
                                if let Some(mut p) = list.row_data(i)
                                    && p.name.as_str() == param_name {
                                        p.value = new_param_value.clone().into();
                                        if let Some(options) = &new_options {
                                            p.options = string_model(options);
                                        }
                                        if is_toggle {
                                            let selected: std::collections::HashSet<u32> =
                                                new_param_value
                                                    .split(',')
                                                    .filter_map(|s| s.trim().parse::<u32>().ok())
                                                    .collect();
                                            let selected_local: Vec<&str> =
                                                new_param_value.split(',').map(str::trim).collect();
                                            let new_flags: Vec<SharedString> = (0u32..33u32)
                                                .map(|idx| selected.contains(&idx))
                                                // Then the opened module's classes.
                                                .chain(
                                                    manager
                                                        .open_module_class_ids(pipeline_id)
                                                        .into_iter()
                                                        .map(|id| {
                                                            selected_local.contains(
                                                                &ObjectClass::Local(id)
                                                                    .to_text()
                                                                    .as_str(),
                                                            )
                                                        }),
                                                )
                                                .map(|on| if on { "1" } else { "0" }.into())
                                                .collect();
                                            p.options = ModelRc::new(VecModel::from(new_flags));
                                        }
                                        // The rows show copies: they take it too,
                                        // and the Tuning panel's.
                                        patch_card_copies(&cmd, &p);
                                        patch_tuned_copy(
                                            &ui.global::<PipelinesPanelState>(),
                                            step_idx,
                                            &p,
                                        );
                                        list.set_row_data(i, p);
                                        break 'patch;
                                    }
                            }
                        }
                        model.set_row_data(step_idx as usize, cmd);
                    }
                    manager.pipeline_settings_changed();
                },
            );

            // Add group item
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_add_group_item(move |step_id, param_name| {
                    if let Some(ui) = manager.ui.upgrade() {
                        let pipeline_id =
                            ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                        manager.modify_group_item(
                            pipeline_id,
                            step_id as usize,
                            param_name.as_str(),
                            true,
                            None,
                        );
                        manager.pipeline_settings_changed();
                    }
                });

            // Remove group item
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_remove_group_item(
                move |step_id, param_name, item_idx| {
                    if let Some(ui) = manager.ui.upgrade() {
                        let pipeline_id =
                            ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
                        manager.modify_group_item(
                            pipeline_id,
                            step_id as usize,
                            param_name.as_str(),
                            false,
                            Some(item_idx as usize),
                        );
                        manager.pipeline_settings_changed();
                    }
                },
            );

            // Show a PixelClassifier/AiObjectClassifier step's loaded model info
            // (metadata + classes)
            let manager = self.clone();
            ui.global::<PipelinesPanelState>()
                .on_show_model_info(move |step_id| {
                    manager.show_classifier_model_info(step_id as usize);
                });

            // Browse for a file (e.g. a model file) - opens the
            // file browser filtered by the given comma-separated extensions,
            // starting next to `current_path`. The result goes back to the
            // row that asked via its `token` (see `browse-file` in Slint).
            let manager = self.clone();
            ui.global::<PipelinesPanelState>().on_browse_file(
                move |extensions_csv, current_path, token| {
                    let extensions: Vec<&str> = extensions_csv
                        .split(',')
                        .map(str::trim)
                        .filter(|e| !e.is_empty())
                        .collect();
                    let mut request =
                        FileRequest::open_file("Choose file").start_in(current_path.as_str());
                    if !extensions.is_empty() {
                        request = request.filter("Allowed files", &extensions);
                    }
                    let ui_weak = manager.ui.clone();
                    manager.app_state.file_browser.open(request, move |path| {
                        let (Some(path), Some(ui)) = (path, ui_weak.upgrade()) else {
                            return;
                        };
                        let state = ui.global::<PipelinesPanelState>();
                        state.set_browse_result_path(path.to_string_lossy().as_ref().into());
                        state.set_browse_result_token(token);
                    });
                },
            );
        }

        // Must be called onece at startup
        self.sync_commands_to_selection_dialog_slint();
        // The module library, for "Update" on module cards.
        self.reload_module_library_async();
    }

    /// Builds the `ProjectSettings` for a single-image preview run.
    ///
    /// Clones every project-level field except `images.list`: that map holds
    /// one `ImageEntry` per project image, each carrying its own
    /// `SeriesSettings::objects` (full `ObjectMetricSettings`, mask data included) - so a
    /// naive `ProjectSettings::clone()` followed by `list.clear()` pays to
    /// clone every other image's object results just to immediately discard
    /// them. Building `list` fresh with only the preview image skips that
    /// entirely.
    fn build_preview_project_settings(
        project: &ProjectSettings,
        image_path: PathBuf,
        mut image_settings: ImageEntry,
    ) -> ProjectSettings {
        // Preview must only ever analyze the single time frame currently
        // shown in the viewer - never every t-stack. The viewer forces
        // `TStackHandling::AllStacks` into the project's global settings on
        // every channel/z/t interaction (see `update_channel_options_in_project`
        // in viewport_image_controller.rs) so the *real* run always
        // processes every frame regardless of whatever the viewer last
        // happened to show (see `trigger_pipeline_full_run`) - but that
        // same global setting is what Preview would otherwise inherit
        // unchanged, silently previewing every frame instead of just the
        // one being looked at. `job_executor::prepare_t_stack_iterator`
        // checks the image's own series override before falling back to
        // the project-wide setting, so both are forced to `SingleStack`
        // here to guarantee one frame either way, keeping whichever t index
        // was actually active.
        let active = image_settings.active_series(&project.images.settings);
        let effective_t = image_settings
            .series
            .get(&active)
            .and_then(|series| series.t_stack.clone())
            .or_else(|| project.images.settings.t_stack.clone())
            .unwrap_or_default();
        let single_stack_t = TStackSettings {
            stack_handling: TStackHandling::SingleStack,
            ..effective_t
        };
        if let Some(series) = image_settings.series.get_mut(&active) {
            series.t_stack = Some(single_stack_t.clone());
        }
        let mut settings = project.images.settings.clone();
        settings.t_stack = Some(single_stack_t);

        let mut list = indexmap::IndexMap::with_capacity(1);
        list.insert(image_path, image_settings);
        ProjectSettings {
            schema_version: project.schema_version,
            meta: project.meta.clone(),
            classification: project.classification.clone(),
            grouping: project.grouping.clone(),
            plate: project.plate.clone(),
            images: ImageSettings {
                root: project.images.root.clone(),
                list: evanalyzer_cfg::settings::images_settings::ImageList::from_entries(list),
                settings,
                // A preview looks at any image.
                skipped_folders: Default::default(),
                collapsed_folders: Default::default(),
                skipped_formats: None,
            },
            pipelines: project.pipelines.clone(),
            tile_merge: project.tile_merge.clone(),
            results_storage: project.results_storage.clone(),
            modules: project.modules.clone(),
            // The preview needs none of the editor's state.
            editor: Default::default(),
            results_views: Default::default(),
            exports: Default::default(),
        }
    }

    /// Forces a real (non-preview) analysis run to always process every
    /// t-stack, regardless of whatever `TStackHandling` the viewer last left
    /// in the project's settings. The viewer writes
    /// `TStackHandling::AllStacks` into the project's global settings on
    /// every channel/z/t interaction (see `update_channel_options_in_project`
    /// in viewport_image_controller.rs) - which happened to make a full run
    /// already process every frame, but only as an accidental side effect of
    /// that same write, not because a full run actually asked for it. Forcing
    /// it explicitly here means a full run's time coverage no longer depends
    /// on what the viewer happened to be showing (or a future fix to that
    /// viewer behavior - see `build_preview_project_settings`, which forces
    /// the opposite, a single frame, the same explicit way). Both the
    /// project-wide default and any per-image series override are forced,
    /// since `job_executor::prepare_t_stack_iterator` checks the series
    /// override first.
    fn force_all_t_stacks(settings: &mut ProjectSettings) {
        let (playback_speed, frame_interval) = settings
            .images
            .settings
            .t_stack
            .as_ref()
            .map(|t| (t.playback_speed, t.frame_interval))
            .unwrap_or_default();
        settings.images.settings.t_stack = Some(TStackSettings {
            stack_handling: TStackHandling::AllStacks,
            playback_speed,
            t_stack: 0,
            // The project's frame interval goes into the analysis as set.
            frame_interval,
        });
        for image in settings.images.list.values_mut() {
            for series in image.series.values_mut() {
                if let Some(t_stack) = series.t_stack.as_mut() {
                    t_stack.stack_handling = TStackHandling::AllStacks;
                }
            }
        }
    }

    /// Dispatches a lightweight, single-image pipeline execution task for real-time UI preview.
    ///
    /// This function acts as a safety-gated entry point for the preview system. It validates
    /// that a valid project layout and an active target image are loaded, isolates the selected
    /// image into a temporary project scope to avoid processing the entire dataset, updates the global
    /// UI progress state, and offloads the workflow to the background worker thread.
    ///
    /// # Behavior & Side Effects
    /// 1. **Early Return Guardrails**: Logs a `warn!` message and aborts immediately if the project path,
    ///    target image path, or structural image metadata cannot be resolved.
    /// 2. **Isolates Preview Scope**: Clones project settings but wipes the multi-image queue, inserting
    ///    *only* the currently active image to minimize processing times.
    /// 3. **UI State Transition**: Mutates global Slint/UI properties to reset progress tracking metrics
    ///    to zero and shows the preview's pill over the image.
    /// 4. **Asynchronous Dispatch**: Offloads the generated `PipelineTask` directly to the pipeline worker.
    pub fn trigger_pipeline_preview_execution(&self) {
        self.start_preview(false);
    }

    /// The preview of the whole image (the visible part first): the counts
    /// of all its objects. Replaced by the next preview, cancelled by a
    /// change (see [`Self::whole_image_preview_outdated`]).
    pub fn trigger_whole_image_preview(&self) {
        self.start_preview(true);
    }

    /// A change the whole-image preview doesn't show: a running one is
    /// cancelled - it would take long for a result that is already wrong -
    /// and a finished one marked outdated, or its note closed when
    /// `another_image` is shown. On the UI thread.
    fn whole_image_preview_outdated(&self, another_image: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let preview = ui.global::<PreviewRunState>();
        if !preview.get_whole_image() || !preview.get_shown() {
            return;
        }
        if preview.get_done() {
            if another_image {
                preview.set_shown(false);
            } else {
                preview.set_outdated(true);
            }
        } else if let Some(cancel) = self.preview_cancel_flag.lock().unwrap().as_ref() {
            cancel.cancel();
        }
    }

    fn start_preview(&self, whole_image: bool) {
        // Dialogs don't block the window, and the preview's pill isn't a
        // dialog: it runs with one open (e.g. the step settings while
        // tuning) - except while an analysis runs with the steps locked
        // (it may need the computer's memory).
        if let Some(ui) = self.app_state.ui_handle.upgrade() {
            let running = ui.global::<PipelineRunningState>();
            if running.get_active()
                && !running.get_done()
                && ui.global::<PipelinesPanelState>().get_run_locked()
            {
                debug!("Skipping the preview - an analysis runs with the steps locked");
                return;
            }
        }

        let project = self.app_state.get_project();

        let Some(current_project) = &project.tmp_settings.current_project else {
            warn!("No project path set, please save project first!");
            self.show_warning(
                "No project is open. Please save the project first before running a preview.",
            );
            return;
        };

        let Some(current_image_path) = project.get_current_rel_image_path_cloned() else {
            warn!("Selected image not found in project!");
            self.show_warning(
                "No image is selected. Please select an image before running a preview.",
            );
            return;
        };

        let Some(current_image_settings) = project.get_current_image_settings() else {
            warn!("Selected image not found in project!");
            self.show_warning("The selected image could not be found in the project. Please select a valid image before running a preview.");
            return;
        };

        log::debug!("Started preview for {:?}", current_image_path);

        // Only the selected image is needed for a preview - build the settings
        // fresh instead of cloning every other image's settings (and their
        // stored object results) just to discard them.
        let mut project_tmp = Self::build_preview_project_settings(
            &project.settings,
            current_image_path.clone(),
            current_image_settings.clone(),
        );
        runs_on::resolve_for_image(&mut project_tmp, &project.settings, &current_image_path);
        // The code editor's script, not yet applied.
        let draft = self.apply_script_draft(&mut project_tmp);

        // The user's breakpoints; without a Show the code editor's step
        // shows (its result and its `show()` images to compare).
        let breakpoints = self.preview_breakpoints();
        // A paused run holds the preview's worker.
        self.end_debug_session();
        // A Stop: the run pauses there.
        let script_debugger = self.debugger_for(&breakpoints);
        self.pause_ended();

        let task: PipelineTask = PipelineTask {
            project_settings: project_tmp,
            project_path: current_project
                .parent()
                .unwrap_or(current_project)
                .to_path_buf(),
            preview: true,
            whole_image,
            breakpoints,
            job_name: None,
            attach: None,
            base_results: None,
            script_debugger,
        };
        drop(project);

        if let Some(ui) = self.app_state.ui_handle.upgrade() {
            let preview = ui.global::<PreviewRunState>();
            preview.set_processed(0);
            preview.set_total(0);
            preview.set_done(false);
            preview.set_has_error(false);
            preview.set_whole_image(whole_image);
            preview.set_outdated(false);
            preview.set_objects(0);
            preview.set_failed_where("".into());
            preview.set_failed_pipeline(0);
            preview.set_failed_step(0);
            preview.set_draft(draft);
            preview.set_draft_waiting(false);
            preview.set_cancelled(false);
            preview.set_shown(true);
        }

        self.dispatch_worker_task(task);
    }

    /// Pins the setting `name` of the step at `step_idx` of the shown
    /// pipeline into the Tuning panel - or unpins it.
    pub(crate) fn toggle_pin(self: &Arc<Self>, step_idx: i32, name: &str) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        let pipeline_id = state.get_active_pipeline_id() as u32;
        let Some(card) = state.get_active_commands().row_data(step_idx as usize) else {
            return;
        };
        let key = (pipeline_id, card.step_id.to_string(), name.to_string());
        {
            let mut pins = self.pins();
            if !pins.remove(&key) {
                pins.insert(key);
            }
            self.set_pins(pins);
        }
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// The settings pinned into the Tuning panel: (pipeline id, step id,
    /// setting name) - kept with the project.
    fn pins(&self) -> std::collections::HashSet<(u32, String, String)> {
        self.app_state
            .get_project()
            .editor
            .pins
            .iter()
            .map(|pin| (pin.pipeline, pin.step.clone(), pin.setting.clone()))
            .collect()
    }

    /// Keeps `pins` with the project (an undo step; the project changed).
    fn set_pins(&self, pins: std::collections::HashSet<(u32, String, String)>) {
        let mut pins: Vec<PinnedSetting> = pins
            .into_iter()
            .map(|(pipeline, step, setting)| PinnedSetting {
                pipeline,
                step,
                setting,
            })
            .collect();
        pins.sort_by(|a, b| {
            (a.pipeline, &a.step, &a.setting).cmp(&(b.pipeline, &b.step, &b.setting))
        });
        self.app_state.get_project_write().editor.pins = pins;
        self.app_state.mark_dirty();
    }

    /// Pins the settings of `section` of the step at `step_idx` - a row of
    /// its table - or, if all are pinned, unpins them.
    pub(crate) fn toggle_pin_section(self: &Arc<Self>, step_idx: i32, section: &str) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        let pipeline_id = state.get_active_pipeline_id() as u32;
        let Some(card) = state.get_active_commands().row_data(step_idx as usize) else {
            return;
        };
        let names: Vec<String> = card
            .card_tables
            .iter()
            .flat_map(|table| table.rows.iter().collect::<Vec<_>>())
            .filter(|row| row.name == section)
            .flat_map(|row| {
                row.cells
                    .iter()
                    .map(|cell| cell.name.to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        if names.is_empty() {
            return;
        }
        {
            let mut pins = self.pins();
            let key = |name: &String| (pipeline_id, card.step_id.to_string(), name.clone());
            if names.iter().all(|name| pins.contains(&key(name))) {
                for name in &names {
                    pins.remove(&key(name));
                }
            } else {
                for name in &names {
                    pins.insert(key(name));
                }
            }
            self.set_pins(pins);
        }
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// Pins every setting of the step at `step_idx` (lists and scripts
    /// aside) into the Tuning panel - or, when all are pinned, unpins them.
    pub(crate) fn toggle_pin_step(self: &Arc<Self>, step_idx: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        let pipeline_id = state.get_active_pipeline_id() as u32;
        let Some(card) = state.get_active_commands().row_data(step_idx as usize) else {
            return;
        };
        let names: Vec<String> = card
            .parameters
            .iter()
            .chain(card.advanced_parameters.iter())
            .filter(|p| !matches!(p.param_type, ParamType::Group | ParamType::Script))
            .map(|p| p.name.to_string())
            .collect();
        if names.is_empty() {
            return;
        }
        {
            let mut pins = self.pins();
            let key = |name: &String| (pipeline_id, card.step_id.to_string(), name.clone());
            if names.iter().all(|name| pins.contains(&key(name))) {
                for name in &names {
                    pins.remove(&key(name));
                }
            } else {
                for name in &names {
                    pins.insert(key(name));
                }
            }
            self.set_pins(pins);
        }
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// Shows a starting analysis' progress in the top bar; the window stays
    /// usable. The steps start locked (read-only, no previews competing with
    /// the analysis); the Steps panel's "Unlock" lets a power user tune them
    /// during the run - it runs a copy, edits apply to the next run.
    pub(crate) fn show_analysis_progress(&self, ui: &AppWindow) {
        let running = ui.global::<PipelineRunningState>();
        running.set_processed(0);
        running.set_total(0);
        running.set_images_done(0);
        running.set_images_total(0);
        running.set_tiles_done(0);
        running.set_tiles_total(0);
        running.set_current_image("".into());
        running.set_eta("".into());
        running.set_done(false);
        running.set_has_error(false);
        running.set_status_message("".into());
        running.set_exporting(false);
        running.set_export_text("".into());
        running.set_export_fraction(0.0);
        running.set_export_note("".into());
        running.set_export_problem(false);
        running.set_active(true);
        ui.global::<PipelinesPanelState>().set_run_locked(true);
    }

    /// The analysis ended (done, cancelled or failed): the steps are
    /// unlocked and - with auto preview on - the shown image previewed
    /// again, as no preview ran during the locked run.
    pub(crate) fn analysis_ended(&self, ui: &AppWindow) {
        ui.global::<PipelinesPanelState>().set_run_locked(false);
        if *self.auto_preview_enabled.lock().expect("Poisoned")
            && self
                .app_state
                .get_project()
                .get_current_image_path_cloned()
                .is_some()
        {
            self.trigger_pipeline_preview_execution();
        }
    }

    /// The analysis' progress closed: no lock.
    pub(crate) fn end_analysis_progress(self: &Arc<Self>, ui: &AppWindow) {
        let running = ui.global::<PipelineRunningState>();
        running.set_done(false);
        running.set_status_message("".into());
        running.set_active(false);
        let panel = ui.global::<PipelinesPanelState>();
        panel.set_run_locked(false);
        let pipeline = panel.get_active_pipeline_id();
        if pipeline >= 0 {
            self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline as u32), false);
        }
    }

    /// Opens the "Run Analysis" confirm dialog (job name, optional) before
    /// actually starting a full run. Bails out immediately - same as the old
    /// pre-dialog behavior - if there's no saved project to run against, so
    /// the user isn't asked for a job name only to hit that error afterward.
    pub fn open_run_analysis_dialog(self: &Arc<Self>) {
        // One analysis at a time.
        if self
            .analysis_running
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            self.show_warning(
                "An analysis is already running. Wait for it to finish, or cancel it first.",
            );
            return;
        }
        let has_project_path = self
            .app_state
            .get_project()
            .tmp_settings
            .current_project
            .is_some();
        if !has_project_path {
            warn!("No project path set, please save project first!");
            self.show_warning(
                "No project is open. Please save the project first before starting an analysis.",
            );
            return;
        }

        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let has_dataset_steps = self
            .app_state
            .get_project()
            .settings
            .pipelines
            .iter()
            .filter(|p| p.enabled)
            .flat_map(|p| &p.steps)
            .any(|s| {
                s.enabled
                    && s.command()
                        .is_some_and(|c| matches!(c.category(), CommandCategory::Dataset))
            });
        // The earlier analyses, as the results list shows them (newest
        // first); the one open there is the default basis.
        let results = ui.global::<ResultsListState>();
        let earlier: Vec<ResultItemData> = results.get_results_list().iter().collect();
        let open = usize::try_from(results.get_selected_result_index())
            .ok()
            .filter(|i| *i < earlier.len())
            .unwrap_or(0);
        let names: Vec<SharedString> = earlier
            .iter()
            .map(|r| format!("{} ({})", r.name, r.modified).into())
            .collect();
        let paths: Vec<SharedString> = earlier.iter().map(|r| r.path.clone()).collect();

        let state = ui.global::<RunAnalysisState>();
        state.set_job_name("".into());
        state.set_job_name_placeholder(evanalyzer_app::jobs::random_job_name().into());
        state.set_dataset_only(false);
        state.set_has_dataset_steps(has_dataset_steps);
        state.set_base_names(ModelRc::new(VecModel::from(names)));
        state.set_base_paths(ModelRc::new(VecModel::from(paths)));
        state.set_base_index(open as i32);
        // Afterwards: the exports set to run after analysis, all on.
        let exports: Vec<crate::RunExportRow> = self
            .app_state
            .get_project()
            .settings
            .exports
            .iter()
            .filter(|export| export.run_after_analysis)
            .map(|export| crate::RunExportRow {
                id: export.id as i32,
                name: export.name.as_str().into(),
                summary: crate::editor::exports_controller::summary(export).into(),
                on: true,
            })
            .collect();
        state.set_exports(ModelRc::new(VecModel::from(exports)));
        let parts = {
            let project = self.app_state.get_project();
            let mut run = project.settings.clone();
            crate::editor::images_list_controller::apply_group_ticks(
                &mut run,
                ui.global::<crate::ImagesListState>().get_by_groups(),
                &project.tmp_settings.skipped_groups,
            );
            runs_on::run_part_rows(&project, &run)
        };
        state.set_parts(ModelRc::new(VecModel::from(parts)));
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::RunAnalysisConfirm);
    }

    /// The "Run Analysis" dialog was confirmed: read back the (optional) job
    /// name, close the dialog, and start the run.
    fn on_run_analysis_confirmed(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        // One at a time: no analysis while an export runs.
        if ui.global::<crate::ExportsState>().get_running() {
            self.show_warning("An export is running - wait for it or stop it in the Exports tab.");
            return;
        }
        let state = ui.global::<RunAnalysisState>();
        let job_name = state.get_job_name().to_string();
        // Left blank: the name the dialog showed.
        let job_name = match job_name.trim().is_empty() {
            true => state.get_job_name_placeholder().to_string(),
            false => job_name,
        };
        let base_results = state
            .get_dataset_only()
            .then(|| {
                state
                    .get_base_paths()
                    .row_data(state.get_base_index() as usize)
            })
            .flatten()
            .map(|path| PathBuf::from(path.as_str()));
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);
        // The exports left on run when it is done.
        let exports: Vec<u32> = state
            .get_exports()
            .iter()
            .filter(|row| row.on)
            .filter_map(|row| u32::try_from(row.id).ok())
            .collect();
        self.app_state.set_exports_for_run(Some(exports));

        let job_name = (!job_name.trim().is_empty()).then_some(job_name);
        self.trigger_pipeline_full_run(job_name, base_results);
    }

    /// Starts a full analysis - or, with `base_results`, a run of only the
    /// dataset steps on a copy of that earlier analysis's results.
    fn trigger_pipeline_full_run(&self, job_name: Option<String>, base_results: Option<PathBuf>) {
        let project = self.app_state.get_project();

        let Some(current_project) = &project.tmp_settings.current_project else {
            warn!("No project path set, please save project first!");
            self.show_warning(
                "No project is open. Please save the project first before starting an analysis.",
            );
            return;
        };

        if let Err(e) = evanalyzer_app::project::check_runs_on(&project.settings) {
            self.show_warning(&e.to_string());
            return;
        }
        let mut project_settings = project.settings.clone();
        Self::force_all_t_stacks(&mut project_settings);
        // Listed by groups: only the ticked groups' images (not a dataset
        // run - it analyses no image).
        if base_results.is_none() {
            let by_groups = self
                .ui
                .upgrade()
                .is_some_and(|ui| ui.global::<crate::ImagesListState>().get_by_groups());
            crate::editor::images_list_controller::apply_group_ticks(
                &mut project_settings,
                by_groups,
                &project.tmp_settings.skipped_groups,
            );
            let part = evanalyzer_app::project::check_part_groups(&project, &project_settings);
            if let Err(e) = part {
                self.show_warning(&e.to_string());
                return;
            }
        }

        // User settings from app settings if available
        if let Some(user_info) = &self.app_state.app_settings.lock().expect("Poisened").author {
            project_settings.meta.authors.push(AuthorInformation {
                full_name: user_info.full_name.clone(),
                organization: user_info.organization.clone(),
            });
        }

        let task: PipelineTask = PipelineTask {
            project_settings,
            project_path: current_project
                .parent()
                .unwrap_or(current_project)
                .to_path_buf(),
            preview: false,
            whole_image: false,
            breakpoints: Vec::new(),
            job_name,
            attach: None,
            base_results,
            script_debugger: None,
        };
        drop(project);

        if let Some(ui) = self.ui.upgrade() {
            self.show_analysis_progress(&ui);
        }

        // A local analysis gets the RAM of the viewport caches; a server's
        // doesn't need this computer's.
        if !self.app_state.backend().is_remote() {
            self.viewport_controller
                .release_preview_memory_for_analysis();
        }

        self.dispatch_worker_task(task);
    }

    /// "Save pipeline as module" for the active pipeline: the metadata
    /// dialog, then the file. A pipeline without steps has nothing to save.
    fn save_pipeline_as_module(self: &Arc<Self>, pipeline_id: PipelineId) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let name = self
            .app_state
            .get_project()
            .pipelines
            .iter()
            .find(|p| p.id == pipeline_id && !p.steps.is_empty())
            .map(|p| p.name.clone());
        let Some(name) = name else {
            let warning = ui.global::<WarningState>();
            warning.set_info(true);
            warning.set_title("Nothing to save".into());
            warning.set_message("The pipeline has no steps yet.".into());
            ui.global::<GlobalAppState>()
                .set_active_dialog(DialogType::Warning);
            return;
        };
        self.template_controller
            .start_pipeline_module_save(pipeline_id, name);
    }

    /// A pipeline setting has been changed
    ///
    /// Marks the settings as dirty and triggers a preview update if
    /// auto preview is enabled.
    ///
    /// The preview execution is debounced: each change cancels any pending
    /// preview and restarts a single-shot timer, so the (expensive) preview
    /// only runs once the user has stopped editing for `PREVIEW_DEBOUNCE_MS`.
    /// This avoids a flood of preview refreshes while the user is still typing.
    /// Connects the pipeline focus (see `focus_controller`).
    /// The project's modules changed outside the pipelines (a module file
    /// opened): the checks and the lists showing them.
    pub(crate) fn modules_changed(self: &Arc<Self>) {
        self.refresh_problems();
        self.sync_pipelines_to_slint();
    }

    fn pipeline_settings_changed(self: &Arc<Self>) {
        // Values for parameters a module no longer has go; a measurement step
        // added gets its name.
        {
            let mut project = self.app_state.get_project_write();
            evanalyzer_app::modules::prune_module_values(&mut project);
            evanalyzer_app::project::utils::assign_measurement_ids(&mut project);
        }
        self.app_state.mark_dirty();
        self.focus_controller.refresh();
        self.refresh_problems();
        if let Some(ui) = self.ui.upgrade() {
            crate::editor::measurements_panel::sync(&ui, &self.app_state);
        }

        self.whole_image_preview_outdated(false);
        self.schedule_auto_preview();
    }

    /// [`Self::schedule_auto_preview`] for a change that doesn't imply an
    /// image (auto preview turned on, a breakpoint set): only with a saved
    /// project and an image shown, so none of the preview's "save the
    /// project / pick an image" warnings appear for it.
    fn schedule_auto_preview_of_shown_image(self: &Arc<Self>) {
        let ready = {
            let project = self.app_state.get_project();
            project.tmp_settings.current_project.is_some()
                && project.get_current_image_path_cloned().is_some()
        };
        if ready {
            self.schedule_auto_preview();
        }
    }

    /// With auto preview on: the preview, once nothing has changed for
    /// `PREVIEW_DEBOUNCE_MS` (each call restarts the wait). On the UI thread.
    fn schedule_auto_preview(self: &Arc<Self>) {
        let auto_preview = *self.auto_preview_enabled.lock().expect("Poisned");
        if auto_preview {
            self.schedule_preview_in(PREVIEW_DEBOUNCE_MS);
        }
    }

    /// The preview in `ms`, unless something changes before (each call
    /// restarts the wait). On the UI thread.
    fn schedule_preview_in(self: &Arc<Self>, ms: u64) {
        let this = self.clone();
        PREVIEW_DEBOUNCE.with(|timer| {
            // Cancel any fire still pending from a previous change
            timer.stop();
            timer.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_millis(ms),
                move || {
                    debug!("Auto preview triggered (debounced)!");
                    this.trigger_pipeline_preview_execution();
                },
            );
        });
    }

    /// Dispatches a drawing task to the background worker threads based on the specified scope.
    ///
    /// This method manages the distribution of rendering work to either the low-resolution
    /// preview pipeline, the high-resolution production pipeline, or both. It uses a
    /// condition variable pattern to wake up waiting worker threads after updating
    /// the atomic task counters.
    ///
    /// ### Arguments
    /// * `task` - The `DrawingTask` containing the parameters and data required for the render.
    ///   should receive the task.
    ///
    /// ### Implementation Details
    /// The function uses an internal helper closure `notify` to:
    /// 1. Acquire the mutex lock on a task slot.
    /// 2. Inject the new task into the slot.
    /// 3. Signal the `Condvar` to wake up a blocked worker thread.
    fn dispatch_worker_task(&self, task: PipelineTask) {
        let notify = |pair: &Arc<(Mutex<Option<PipelineTask>>, Condvar)>, t: PipelineTask| {
            let (lock, cvar) = &**pair;
            let mut slot = lock.lock().unwrap();
            *slot = Some(t);
            cvar.notify_one();
        };

        notify(&self.task_request, task);
    }

    /// On a server: follows the analysis running there, as if this window had
    /// started it - one started before the window opened, or before the
    /// connection dropped. Silently: the running dialog just appears. And
    /// tells about analyses that ended while no window was following them.
    /// Runs the server queries off the UI thread.
    pub(crate) fn follow_server_analyses(self: &Arc<Self>) {
        let backend = self.app_state.backend();
        if !backend.is_remote() {
            return;
        }
        let manager = Arc::clone(self);
        crate::helper::ui_thread::spawn(move || {
            let jobs = match backend.list_jobs() {
                Ok(jobs) => jobs,
                Err(e) => return warn!("Could not list the server's analyses: {e}"),
            };
            let ended: Vec<_> = jobs.iter().filter(|job| !job.is_running()).collect();
            if !ended.is_empty() {
                let lines: Vec<String> = ended
                    .iter()
                    .map(|job| format!("'{}': {}", job.name(), describe_end(&job.state)))
                    .collect();
                manager.show_info(
                    "Analyses on the server",
                    &format!(
                        "While no window was following them, these analyses ended:\n\n{}\n\n\
                         Their results are in the project's results folder.",
                        lines.join("\n")
                    ),
                );
                for job in &ended {
                    let _ = backend.forget_job(&job.id);
                }
            }
            if let Some(running) = jobs.iter().find(|job| job.is_running()) {
                info!("Following analysis {} running on the server", running.id);
                let id = running.id.clone();
                let manager = Arc::clone(&manager);
                let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
                    if let Some(ui) = manager.app_state.ui_handle.upgrade() {
                        manager.show_analysis_progress(&ui);
                    }
                    manager.dispatch_worker_task(PipelineTask {
                        attach: Some(id),
                        ..PipelineTask::default()
                    });
                });
            }
        });
    }

    /// Shows the generic warning dialog as an information.
    fn show_info(&self, title: &str, message: &str) {
        let (title, message) = (title.to_owned(), message.to_owned());
        let ui_weak = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let warning = ui.global::<WarningState>();
                warning.set_info(true);
                warning.set_title(title.into());
                warning.set_message(message.into());
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
            }
        });
    }

    /// Shows the generic warning dialog with `message`.
    ///
    /// Used at the early-return guard points in the pipeline trigger functions so
    /// the user gets visible feedback instead of a silent log-only `warn!`.
    fn show_warning(&self, message: &str) {
        self.show_warning_titled("Cannot start analysis", message);
    }

    fn show_warning_titled(&self, title: &str, message: &str) {
        let title = title.to_owned();
        let message = message.to_owned();
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let warning = ui.global::<WarningState>();
                warning.set_info(false);
                warning.set_title(title.into());
                warning.set_message(message.into());
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
            }
        }) {
            warn!("Failed to show warning dialog: {e}");
        }
    }

    /// Turns auto-preview off, e.g. when a preview run is rejected for covering
    /// too many tiles - otherwise the next debounced settings change would
    /// immediately retrigger and get rejected again while the user is still
    /// zoomed out.
    pub(crate) fn disable_auto_preview(&self) {
        *self.auto_preview_enabled.lock().expect("Poisned") = false;
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<PipelinesPanelState>()
                    .set_auto_preview_enabled(false);
            }
        }) {
            warn!("Failed to disable auto-preview toggle in Slint: {e}");
        }
    }

    /// Loads the model currently set on a `PixelClassifier`/`AiObjectClassifier`
    /// step's `model_path` and shows its metadata via the shared warning/info
    /// dialog - see `pipelines_controller`'s module doc comment on why this
    /// reuses that dialog instead of a bespoke one.
    /// What an AI segmentation step's model file is: its card, or why it
    /// doesn't fit the step (the box at the file field); `None` for other
    /// steps and no file.
    fn step_model_note(
        &self,
        command: &evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
    ) -> Option<model_file::ModelFileNote> {
        use evanalyzer_cfg::settings::pipeline_command::PipelineCommand as C;
        let path = match command {
            C::UNet(s) => &s.model_path,
            C::Stardist(s) => &s.model_path,
            C::Cellpose(s) => &s.model_path,
            C::Spotnet(s) => &s.model_path,
            _ => return None,
        };
        let kind = model_file::ModelKind::of_step(command.name())?;
        if path.as_os_str().is_empty() {
            return None;
        }
        Some(self.model_file_note(kind, path))
    }

    /// What model file `path` of a step running `kind` models is - from its
    /// header only (Cellpose-SAM's file is 1.2 GB), kept per file and kind.
    fn model_file_note(
        &self,
        kind: model_file::ModelKind,
        path: &std::path::Path,
    ) -> model_file::ModelFileNote {
        let key = (kind, path.to_path_buf());
        if let Some(note) = self.model_notes.lock().unwrap().get(&key) {
            return note.clone();
        }
        let backend = self.app_state.backend();
        let files = backend.files();
        let read = |len: usize| files.read_file_start(path, len).map_err(|e| e.to_string());
        let start = read(model_file::FIRST_READ).and_then(|start| {
            match model_file::header_size(&start) {
                // A header larger than the first read: read again, all of it.
                Ok(size) if size > start.len() && start.len() == model_file::FIRST_READ => {
                    read(size)
                }
                _ => Ok(start),
            }
        });
        let readable = start.is_ok();
        let note = model_file::model_file_note(kind, path, start.as_deref().map_err(Clone::clone));
        if readable {
            self.model_notes.lock().unwrap().insert(key, note.clone());
        }
        note
    }

    /// The modules opened in pipeline `pipeline_id`'s panel, outermost
    /// first; empty if none.
    fn open_module_path(&self, pipeline_id: u32) -> Vec<OpenModule> {
        self.open_module
            .lock()
            .expect("Poisoned")
            .as_ref()
            .filter(|(pipeline, _)| *pipeline == pipeline_id)
            .map(|(_, path)| path.clone())
            .unwrap_or_default()
    }

    /// The key of the module shown in pipeline `pipeline_id`'s panel, if any.
    /// The pipeline sections' callbacks: fold, the eye, the ⋯ menu and
    /// the "Group into section" / "Edit section" dialog.
    fn register_section_callbacks(self: &Arc<Self>, ui: &AppWindow) {
        use evanalyzer_app::project::sections;
        let panel = ui.global::<PipelinesPanelState>();

        // A step's note (the pipeline's or an opened module's step): only
        // for readers, so no preview again.
        let manager = self.clone();
        panel.on_set_step_note(move |step_idx, text| {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
            let note = text.trim().to_owned();
            let changed = {
                let mut project = manager.app_state.get_project_write();
                manager
                    .shown_steps_mut(&mut project, pipeline_id)
                    .and_then(|steps| steps.get_mut(step_idx as usize))
                    .filter(|step| step.note != note)
                    .map(|step| step.note = note)
                    .is_some()
            };
            if changed {
                manager.app_state.mark_dirty();
            }
            manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
        });

        // Fold / unfold: only how the list shows it.
        let manager = self.clone();
        panel.on_toggle_section_fold(move |n| {
            let Some(pipeline_id) = manager.sections_pipeline() else {
                return;
            };
            let first = {
                let project = manager.app_state.get_project();
                project
                    .pipelines
                    .iter()
                    .find(|p| p.id.0 == pipeline_id)
                    .and_then(|p| p.sections.get(n as usize))
                    .and_then(|s| s.steps.first().copied())
            };
            if let Some(first) = first {
                let mut folded = manager.folded_sections.lock().expect("Poisoned");
                if !folded.remove(&(pipeline_id, first)) {
                    folded.insert((pipeline_id, first));
                }
            }
            manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
        });

        // The eye: any step on - all off; else all on.
        let manager = self.clone();
        panel.on_toggle_section_enabled(move |n| {
            manager.edit_sections(|pipeline| {
                let any_on = pipeline.sections.get(n as usize).is_some_and(|s| {
                    pipeline
                        .steps
                        .iter()
                        .any(|step| step.enabled && s.steps.contains(&step.id))
                });
                sections::set_enabled(pipeline, n as usize, !any_on)
            });
        });

        let manager = self.clone();
        panel.on_ungroup_section(move |n| {
            manager.edit_sections(|pipeline| sections::ungroup(pipeline, n as usize));
        });

        let manager = self.clone();
        panel.on_move_section(move |n, delta| {
            manager.edit_sections(|pipeline| sections::move_section(pipeline, n as usize, delta));
        });

        // Its steps a module: "Create module" with their range.
        let manager = self.clone();
        panel.on_section_create_module(move |n| {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let Some((from, to)) = manager.section_range(n) else {
                return;
            };
            ui.global::<PipelinesPanelState>()
                .invoke_create_module(from);
            manager.refresh_module_plan(&ui, from, to);
        });

        // Steps ↔ script.
        let manager = self.clone();
        panel.on_is_script_step(move |idx| {
            manager
                .pipeline_step(idx, |step| {
                    matches!(step.command(), Some(PipelineCommand::Script(_)))
                })
                .unwrap_or(false)
        });

        let manager = self.clone();
        panel.on_script_to_steps(move |idx| {
            use evanalyzer_app::project::script_steps::{ScriptConversion, script_conversion};
            let modules = manager.app_state.get_project().modules.clone();
            let found = manager
                .pipeline_step(idx, |step| {
                    step.command().and_then(|c| script_conversion(c, &modules))
                })
                .flatten();
            let (problem, recorded) = match found {
                Some(Err(problem)) => (problem, false),
                Some(Ok(how)) => (String::new(), how == ScriptConversion::Recorded),
                None => (String::new(), false),
            };
            crate::ScriptToSteps {
                problem: problem.into(),
                recorded,
            }
        });

        let manager = self.clone();
        panel.on_can_convert_pipeline(move |id| {
            manager.app_state.get_project().pipelines.iter().any(|p| {
                i64::from(p.id.0) == i64::from(id)
                    && evanalyzer_app::project::script_steps::can_convert_pipeline(p)
            })
        });

        let manager = self.clone();
        panel.on_convert_pipeline_to_script(move |id| {
            let Ok(id) = u32::try_from(id).map(PipelineId) else {
                return;
            };
            // Shown then: what became of it.
            manager.sync_steps_of_selected_pipeline_to_slint(id, true);
            manager.convert_steps_of(id, "Cannot convert to a script", |project, id| {
                evanalyzer_app::project::script_steps::convert_pipeline_to_script(project, id)
                    .map(|()| 0)
            });
        });

        let manager = self.clone();
        panel.on_section_convert_to_script_step(move |n| {
            let Some((from, to)) = manager.section_range(n) else {
                return;
            };
            manager.convert_steps("Cannot convert to a Script step", |project, pipeline_id| {
                evanalyzer_app::project::script_steps::convert_to_script_step(
                    project,
                    pipeline_id,
                    from as usize..=to as usize,
                )
            });
        });

        let manager = self.clone();
        panel.on_convert_script_to_steps(move |idx| {
            manager.convert_steps("Cannot convert to steps", |project, pipeline_id| {
                evanalyzer_app::project::script_steps::convert_script_to_steps(
                    project,
                    pipeline_id,
                    usize::try_from(idx).map_err(|_| "no such step")?,
                )
                .map(|_| idx as usize)
            });
        });

        let manager = self.clone();
        panel.on_pipeline_python(move |id| {
            let project = manager.app_state.get_project();
            u32::try_from(id)
                .ok()
                .and_then(|id| {
                    evanalyzer_app::project::script_steps::pipeline_python(&project, PipelineId(id))
                })
                .map(|p| p.text)
                .unwrap_or_default()
                .into()
        });

        let manager = self.clone();
        panel.on_python_copied(move |id| {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let (name, warnings) = {
                let project = manager.app_state.get_project();
                let Some(pipeline) = project
                    .pipelines
                    .iter()
                    .find(|p| i64::from(p.id.0) == i64::from(id))
                else {
                    return;
                };
                let warnings =
                    evanalyzer_app::project::script_steps::pipeline_python(&project, pipeline.id)
                        .map(|p| p.warnings)
                        .unwrap_or_default();
                (pipeline.name.clone(), warnings)
            };
            let state = ui.global::<PipelinesPanelState>();
            let text = match warnings.as_slice() {
                [] => format!("“{name}” copied as Python"),
                [one] => format!("“{name}” copied as Python - {one}"),
                more => format!(
                    "“{name}” copied as Python - {} steps can't run in a Script step",
                    more.len()
                ),
            };
            state.set_python_toast_warn(!warnings.is_empty());
            state.set_python_toast(text.into());
        });

        let manager = self.clone();
        panel.on_group_into_section(move |step_idx| {
            manager.open_section_dialog(-1, step_idx, step_idx, "", "");
        });

        let manager = self.clone();
        panel.on_edit_section(move |n| {
            let Some((from, to)) = manager.section_range(n) else {
                return;
            };
            let (title, note) = {
                let project = manager.app_state.get_project();
                let Some(pipeline_id) = manager.sections_pipeline() else {
                    return;
                };
                project
                    .pipelines
                    .iter()
                    .find(|p| p.id.0 == pipeline_id)
                    .and_then(|p| p.sections.get(n as usize))
                    .map(|s| (s.title.clone(), s.note.clone()))
                    .unwrap_or_default()
            };
            manager.open_section_dialog(n, from, to, &title, &note);
        });

        // The dialog: a new section, or the edited one with its new
        // title, note and steps.
        let manager = self.clone();
        ui.global::<SectionEditState>().on_confirm(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let state = ui.global::<SectionEditState>();
            let Some(pipeline_id) = manager.sections_pipeline() else {
                return;
            };
            let (from, to) = (state.get_from_step(), state.get_to_step());
            if from < 0 || to < 0 {
                return;
            }
            let result = {
                let mut project = manager.app_state.get_project_write();
                let Some(pipeline) = project.pipelines.iter_mut().find(|p| p.id.0 == pipeline_id)
                else {
                    return;
                };
                // On a copy: a refused change leaves it as it was.
                let mut changed = pipeline.clone();
                if state.get_section() >= 0 {
                    sections::ungroup(&mut changed, state.get_section() as usize);
                }
                sections::group(
                    &mut changed,
                    from.min(to) as usize..=from.max(to) as usize,
                    state.get_title().as_str(),
                    state.get_note().as_str(),
                )
                .map(|_| *pipeline = changed)
            };
            match result {
                Ok(()) => {
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                    manager.pipeline_settings_changed();
                    manager
                        .sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
                }
                Err(e) => state.set_error(e.to_string().into()),
            }
        });

        let manager = self.clone();
        ui.global::<SectionEditState>().on_cancel(move || {
            if let Some(ui) = manager.ui.upgrade() {
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::None);
            }
        });
    }

    /// The shown pipeline, if its own steps are shown and can be changed:
    /// only they have sections (not an opened module's, nor a viewed one).
    fn sections_pipeline(&self) -> Option<u32> {
        let ui = self.ui.upgrade()?;
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id();
        let pipeline_id = u32::try_from(pipeline_id).ok()?;
        (!self.viewing(pipeline_id) && self.open_module_key(pipeline_id).is_none())
            .then_some(pipeline_id)
    }

    /// Changes the shown pipeline's sections with `edit`; when it says it
    /// changed something, the project is marked changed and the list
    /// filled again.
    fn edit_sections(
        self: &Arc<Self>,
        edit: impl FnOnce(&mut evanalyzer_cfg::settings::pipeline_settings::PipelineSettings) -> bool,
    ) {
        let Some(pipeline_id) = self.sections_pipeline() else {
            return;
        };
        let changed = {
            let mut project = self.app_state.get_project_write();
            project
                .pipelines
                .iter_mut()
                .find(|p| p.id.0 == pipeline_id)
                .is_some_and(edit)
        };
        if changed {
            self.pipeline_settings_changed();
            self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
        }
    }

    /// `f` of the step at `idx` of the shown pipeline (its own steps, no
    /// module opened); `None` for none.
    fn pipeline_step<R>(
        &self,
        idx: i32,
        f: impl FnOnce(&evanalyzer_cfg::settings::pipeline_settings::PipelineStepSettings) -> R,
    ) -> Option<R> {
        let pipeline_id = self.sections_pipeline()?;
        let project = self.app_state.get_project();
        let pipeline = project.pipelines.iter().find(|p| p.id.0 == pipeline_id)?;
        pipeline.steps.get(usize::try_from(idx).ok()?).map(f)
    }

    /// One steps ↔ script change of the shown pipeline as an undo
    /// step of its own: `edit` returns the step to select, or why it can't
    /// (a warning titled `title`; nothing changed).
    fn convert_steps(
        self: &Arc<Self>,
        title: &str,
        edit: impl FnOnce(
            &mut evanalyzer_cfg::settings::project_settings::ProjectSettings,
            PipelineId,
        ) -> Result<usize, String>,
    ) {
        if let Some(pipeline_id) = self.sections_pipeline() {
            self.convert_steps_of(PipelineId(pipeline_id), title, edit);
        }
    }

    /// [`Self::convert_steps`] of pipeline `pipeline_id`, the one shown.
    fn convert_steps_of(
        self: &Arc<Self>,
        pipeline_id: PipelineId,
        title: &str,
        edit: impl FnOnce(
            &mut evanalyzer_cfg::settings::project_settings::ProjectSettings,
            PipelineId,
        ) -> Result<usize, String>,
    ) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        self.app_state.begin_undo_step();
        let result = {
            let mut project = self.app_state.get_project_write();
            edit(&mut project, pipeline_id)
        };
        match result {
            Ok(at) => {
                self.pipeline_settings_changed();
                self.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
                ui.global::<PipelinesPanelState>()
                    .set_selected_step_id(at as i32);
            }
            Err(e) => {
                let warning = ui.global::<WarningState>();
                warning.set_info(false);
                warning.set_title(title.into());
                warning.set_message(e.into());
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
            }
        }
    }

    /// The positions of section `n`'s first and last step in the shown
    /// pipeline.
    fn section_range(&self, n: i32) -> Option<(i32, i32)> {
        let pipeline_id = self.sections_pipeline()?;
        let project = self.app_state.get_project();
        let pipeline = project.pipelines.iter().find(|p| p.id.0 == pipeline_id)?;
        let span = evanalyzer_app::project::sections::span(pipeline, usize::try_from(n).ok()?)?;
        Some((*span.start() as i32, *span.end() as i32))
    }

    /// Opens "Group into section" (`section` -1) or "Edit section" over
    /// steps `from`..=`to` of the shown pipeline.
    fn open_section_dialog(
        self: &Arc<Self>,
        section: i32,
        from: i32,
        to: i32,
        title: &str,
        note: &str,
    ) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let Some(pipeline_id) = self.sections_pipeline() else {
            return;
        };
        let names: Vec<SharedString> = {
            let project = self.app_state.get_project();
            let Some(pipeline) = project.pipelines.iter().find(|p| p.id.0 == pipeline_id) else {
                return;
            };
            // As the cards show them: by their ids.
            pipeline
                .steps
                .iter()
                .map(|step| step_ref(&project, step).into())
                .collect()
        };
        let state = ui.global::<SectionEditState>();
        state.set_section(section);
        state.set_step_names(ModelRc::new(VecModel::from(names)));
        state.set_from_step(from);
        state.set_to_step(to);
        state.set_title(title.into());
        state.set_note(note.into());
        state.set_error("".into());
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::SectionEdit);
    }

    /// Steps `count` just inserted at `index` of the shown steps join the
    /// section of the step before them - only the pipeline's own steps have
    /// sections, an opened module's don't.
    fn place_new_steps(
        &self,
        project: &mut ProjectSettings,
        pipeline_id: u32,
        index: usize,
        count: usize,
    ) {
        if self.open_module_key(pipeline_id).is_some() {
            return;
        }
        if let Some(pipeline) = project.pipelines.iter_mut().find(|p| p.id.0 == pipeline_id) {
            evanalyzer_app::project::sections::place_new_steps(pipeline, index, count);
        }
    }

    fn open_module_key(&self, pipeline_id: u32) -> Option<String> {
        self.open_module_path(pipeline_id)
            .pop()
            .map(|level| level.key)
    }

    /// The ids of the module steps opened from pipeline `pipeline_id` down to
    /// the shown steps (empty: the pipeline itself) - `None` where a module
    /// isn't viewed from a pipeline step (opened to edit: no one use, so no
    /// breakpoint).
    fn shown_step_path(
        &self,
        project: &ProjectSettings,
        pipeline_id: u32,
    ) -> Option<Vec<evanalyzer_cfg::core_types::StepId>> {
        let path = self.open_module_path(pipeline_id);
        let mut steps = &project
            .pipelines
            .iter()
            .find(|p| p.id.0 == pipeline_id)?
            .steps;
        let mut ids = Vec::new();
        for level in &path {
            let step = steps.get(level.viewing_from?)?;
            let StepContent::Module(instance) = &step.content else {
                return None;
            };
            if instance.key != level.key {
                return None;
            }
            ids.push(step.id);
            steps = &project.modules.iter().find(|d| d.key == level.key)?.steps;
        }
        Some(ids)
    }

    /// Whether pipeline `pipeline_id`'s panel shows a module only to look at.
    fn viewing(&self, pipeline_id: u32) -> bool {
        self.open_module_path(pipeline_id)
            .iter()
            .any(|level| level.viewing_from.is_some())
    }

    /// The steps shown in pipeline `pipeline_id`'s panel, as a
    /// [`StepList`](evanalyzer_app::modules::StepList).
    fn shown_list(&self, pipeline_id: u32) -> evanalyzer_app::modules::StepList {
        match self.open_module_key(pipeline_id) {
            Some(key) => evanalyzer_app::modules::StepList::Module(key),
            None => evanalyzer_app::modules::StepList::Pipeline(PipelineId(pipeline_id)),
        }
    }

    /// The classes (their numbers) of the module shown in pipeline
    /// `pipeline_id`'s panel - none in a pipeline.
    fn open_module_class_ids(&self, pipeline_id: u32) -> Vec<u32> {
        let Some(key) = self.open_module_key(pipeline_id) else {
            return Vec::new();
        };
        self.app_state
            .get_project()
            .modules
            .iter()
            .find(|d| d.key == key)
            .map(|d| d.classes.iter().map(|c| c.id).collect())
            .unwrap_or_default()
    }

    /// Closes every opened module, if any.
    fn close_open_module(&self) {
        *self.open_module.lock().expect("Poisoned") = None;
    }

    /// Opens exactly the modules `path` (outermost first; empty: none).
    fn set_open_path(&self, pipeline_id: u32, path: Vec<OpenModule>) {
        *self.open_module.lock().expect("Poisoned") =
            (!path.is_empty()).then_some((pipeline_id, path));
    }

    /// "Edit module" on module card `step_idx` of the steps shown
    /// with the modules `base` opened (empty: the pipeline's): opens the
    /// module itself to edit - every step using it follows. Changing one
    /// use only is "Edit in place".
    fn edit_module(self: &Arc<Self>, pipeline_id: u32, base: Vec<OpenModule>, step_idx: usize) {
        let shown = self.open_module_path(pipeline_id);
        self.set_open_path(pipeline_id, base);
        let is_module = {
            let project = self.app_state.get_project();
            self.shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(step_idx))
                .is_some_and(|step| matches!(step.content, StepContent::Module(_)))
        };
        if is_module {
            self.open_module_in_panel(pipeline_id, step_idx, false);
        } else {
            self.set_open_path(pipeline_id, shown);
        }
    }

    /// "Edit in place" on module card `step_idx` (asked first if it
    /// copies - `copy_name` the copy's name): the step gets a module of
    /// its own with its values, opened.
    fn edit_in_place(
        self: &Arc<Self>,
        ui: &AppWindow,
        pipeline_id: u32,
        step_idx: usize,
        copy_name: Option<&str>,
    ) {
        self.app_state.begin_undo_step();
        let result = {
            let mut project = self.app_state.get_project_write();
            evanalyzer_app::modules::module_in_place_for_step(
                &mut project,
                &self.shown_list(pipeline_id),
                step_idx,
                copy_name,
            )
        };
        match result {
            Ok(_) => {
                self.pipeline_settings_changed();
                self.open_module_in_panel(pipeline_id, step_idx, false);
            }
            Err(e) => show_in_place_failure(ui, &e),
        }
    }

    /// "‹ Back": closes the shown module - the one it was opened in, or the
    /// pipeline, is shown again.
    fn close_module_level(&self) {
        let mut open = self.open_module.lock().expect("Poisoned");
        if let Some((_, path)) = open.as_mut() {
            path.pop();
            if path.is_empty() {
                *open = None;
            }
        }
    }

    /// Opens the module settings dialog for the opened module - read only
    /// while it's only viewed - at parameter `focus`, if given.
    fn show_module_settings(&self, focus: Option<ModuleParamKey>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
        // Only for a module opened to edit.
        if self.viewing(pipeline_id) {
            return;
        }
        let Some(key) = self.open_module_key(pipeline_id) else {
            return;
        };
        let focus_index = {
            let project = self.app_state.get_project();
            let Some(definition) = project.modules.iter().find(|d| d.key == key) else {
                return;
            };
            let state = ui.global::<ModuleSettingsState>();
            state.set_name(definition.meta.name.clone().into());
            state.set_description(definition.meta.short_description.clone().into());
            state.set_long_description(definition.meta.description.clone().into());
            let author = definition.meta.authors.first();
            state.set_author_name(
                author
                    .map(|a| a.full_name.clone())
                    .unwrap_or_default()
                    .into(),
            );
            state.set_author_organization(
                author
                    .map(|a| a.organization.clone())
                    .unwrap_or_default()
                    .into(),
            );
            focus
                .and_then(|key| definition.parameters.iter().position(|p| p.key == key))
                .map_or(-1, |index| index as i32)
        };
        // Opened at a parameter (✎ next to an exposed setting): it's being
        // edited from the start.
        *self.parameter_edit_snapshot.lock().expect("Poisoned") = if focus_index >= 0 {
            self.app_state
                .get_project()
                .modules
                .iter()
                .find(|d| d.key == key)
                .cloned()
        } else {
            None
        };
        self.fill_module_settings(focus_index);
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::ModuleSettings);
    }

    /// The module settings dialog's parameter rows, from the opened module.
    /// Gives the opened module's parameters the keys their sections and
    /// labels make - its uses follow (see `rekey_parameters`). Done when a
    /// parameter's edit is done, not while: the settings dialog's rows name
    /// the parameters by their keys.
    fn rekey_open_module(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
        if self.viewing(pipeline_id) {
            return;
        }
        let Some(key) = self.open_module_key(pipeline_id) else {
            return;
        };
        let renamed = evanalyzer_app::modules::rekey_parameters(
            &mut self.app_state.get_project_write(),
            &key,
        );
        if renamed > 0 {
            self.app_state.mark_dirty();
        }
    }

    fn fill_module_settings(&self, focus_index: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
        let Some(key) = self.open_module_key(pipeline_id) else {
            return;
        };
        let project = self.app_state.get_project();
        let Some(definition) = project.modules.iter().find(|d| d.key == key) else {
            return;
        };
        let rows: Vec<ModuleParamRow> = definition
            .parameters
            .iter()
            .map(|parameter| ModuleParamRow {
                key: parameter.key.to_string().into(),
                label: parameter.label.clone().into(),
                section: parameter.section.clone().into(),
                description: parameter.description.clone().into(),
                default_value: param_value_display(&parameter.default).into(),
                default_description: parameter
                    .bindings
                    .first()
                    .and_then(|binding| {
                        let step = definition.steps.iter().find(|s| s.id == binding.step)?;
                        let (setting, _) = evanalyzer_app::modules::step_setting(
                            &project.modules,
                            step,
                            &binding.param,
                        )?;
                        // One line, shortened in the dialog.
                        Some(
                            setting
                                .description
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join(" "),
                        )
                    })
                    .unwrap_or_default()
                    .into(),
                sets: parameter
                    .bindings
                    .iter()
                    .filter_map(|binding| {
                        let step = definition.steps.iter().find(|s| s.id == binding.step)?;
                        let (_, label) = evanalyzer_app::modules::step_setting(
                            &project.modules,
                            step,
                            &binding.param,
                        )?;
                        Some(format!("{} › {label}", step_ref(&project, step)))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into(),
                bindings: ModelRc::new(VecModel::from(
                    parameter
                        .bindings
                        .iter()
                        .filter_map(|binding| {
                            let step = definition.steps.iter().find(|s| s.id == binding.step)?;
                            let (_, label) = evanalyzer_app::modules::step_setting(
                                &project.modules,
                                step,
                                &binding.param,
                            )?;
                            Some(ModuleBindingRow {
                                text: format!("{} › {label}", step_ref(&project, step)).into(),
                                step_id: binding.step.0 as i32,
                                path: binding.param.clone().into(),
                            })
                        })
                        .collect::<Vec<_>>(),
                )),
                addable: {
                    let addable = evanalyzer_app::modules::bindable_settings(
                        &project.modules,
                        &key,
                        &parameter.key,
                    );
                    let labels: Vec<SharedString> = addable
                        .iter()
                        .filter_map(|(step_id, _, label)| {
                            let step = definition.steps.iter().find(|s| s.id == *step_id)?;
                            Some(format!("{} › {label}", step_ref(&project, step)).into())
                        })
                        .collect();
                    // "Also set…" first, as the choice's prompt.
                    let all: Vec<SharedString> = if labels.is_empty() {
                        Vec::new()
                    } else {
                        std::iter::once("Also set…".into()).chain(labels).collect()
                    };
                    ModelRc::new(VecModel::from(all))
                },
            })
            .collect();
        let state = ui.global::<ModuleSettingsState>();
        state.set_focus_index(focus_index);
        state.set_parameters(ModelRc::new(VecModel::from(rows)));
    }

    /// Changes the settings dialog's row of parameter `key` in place,
    /// keeping the other rows and what the fields show.
    fn update_parameter_row(&self, key: &str, change: impl FnOnce(&mut ModuleParamRow)) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let rows = ui.global::<ModuleSettingsState>().get_parameters();
        let Some(index) =
            (0..rows.row_count()).find(|&i| rows.row_data(i).is_some_and(|r| r.key == key))
        else {
            return;
        };
        let Some(mut row) = rows.row_data(index) else {
            return;
        };
        change(&mut row);
        rows.set_row_data(index, row);
    }

    /// The row of the opened module's parameter `key` in the settings
    /// dialog, or -1 - to keep it open after a change refills the rows.
    fn editing_parameter(&self, key: &str) -> i32 {
        let Some(ui) = self.ui.upgrade() else {
            return -1;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
        let Some(open) = self.open_module_key(pipeline_id) else {
            return -1;
        };
        self.app_state
            .get_project()
            .modules
            .iter()
            .find(|d| d.key == open)
            .and_then(|d| d.parameters.iter().position(|p| p.key.to_string() == key))
            .map_or(-1, |i| i as i32)
    }

    /// Applies `edit` to the opened module's definition - not while it's only
    /// viewed. Returns whether it changed something (the project is then
    /// marked as changed).
    fn edit_open_module_definition(
        &self,
        edit: impl FnOnce(&mut ModuleDefinition) -> bool,
    ) -> bool {
        let Some(ui) = self.ui.upgrade() else {
            return false;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
        if self.viewing(pipeline_id) {
            return false;
        }
        let Some(key) = self.open_module_key(pipeline_id) else {
            return false;
        };
        let edited = {
            let mut project = self.app_state.get_project_write();
            project
                .modules
                .iter_mut()
                .find(|d| d.key == key)
                .is_some_and(edit)
        };
        if edited {
            self.app_state.mark_dirty();
        }
        edited
    }

    /// The steps the panel shows for pipeline `pipeline_id`: an opened
    /// module's, else the pipeline's.
    fn shown_steps<'a>(
        &self,
        project: &'a ProjectSettings,
        pipeline_id: u32,
    ) -> Option<&'a Vec<PipelineStepSettings>> {
        match self.open_module_key(pipeline_id) {
            Some(key) => project
                .modules
                .iter()
                .find(|d| d.key == key)
                .map(|d| &d.steps),
            None => project
                .pipelines
                .iter()
                .find(|p| p.id.0 == pipeline_id)
                .map(|p| &p.steps),
        }
    }

    /// Checks the project again and patches what the checks found into the
    /// panel in place - its problem list, the opened module's, each
    /// card's and its settings' - without rebuilding the cards, so a field
    /// being edited keeps its focus. Edits that only patch their card (a
    /// changed setting) would leave the old problems up otherwise.
    fn refresh_problems(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<PipelinesPanelState>();
        let pipeline_id = PipelineId(state.get_active_pipeline_id() as u32);
        let debug_mode = self.debug_mode.load(std::sync::atomic::Ordering::Relaxed);
        let open_module = self.open_module_key(pipeline_id.0);
        let viewed_from = self.viewed_from(pipeline_id);
        let (data, open_problem, marks) = {
            let project = self.app_state.get_project();
            let problems = evanalyzer_app::modules::check_project(&project);
            let data = problem_data(&project, &problems, debug_mode);
            let open_definition = open_module
                .as_ref()
                .and_then(|key| project.modules.iter().find(|d| &d.key == key));
            let open_problem = open_definition
                .map(|d| {
                    problems
                        .iter()
                        .filter(|p| p.step.is_none() && p.module.as_deref() == Some(&d.key))
                        .map(|p| p.message.clone())
                        .collect::<Vec<_>>()
                        .join("\n⚠ ")
                })
                .unwrap_or_default();
            let shown: Vec<PipelineStepSettings> = self
                .viewed_steps(&project, pipeline_id.0)
                .or_else(|| open_definition.map(evanalyzer_app::modules::apply_defaults))
                .or_else(|| {
                    project
                        .pipelines
                        .iter()
                        .find(|p| p.id == pipeline_id)
                        .map(|p| p.steps.clone())
                })
                .unwrap_or_default();
            let context = Marks {
                project: &project,
                problems: &problems,
                data: &data,
                pipeline_id,
                in_pipeline: open_module.is_none(),
                open_definition,
                viewed_from,
                debug_mode,
            };
            let marks: Vec<(
                SharedString,
                Vec<ProblemData>,
                std::collections::HashMap<String, ParamNote>,
            )> = shown
                .iter()
                .map(|step| {
                    let (problems, notes) = step_marks(&context, step);
                    (step_id_text(step.id), problems, notes)
                })
                .collect();
            *self.last_problems.lock().expect("Poisoned") = problems;
            (data, open_problem, marks)
        };

        state.set_open_module_problem(open_problem.into());
        state.set_project_problem_errors(data.iter().filter(|p| p.error).count() as i32);
        state.set_project_problems(ModelRc::new(VecModel::from(
            data.into_iter().map(problem_item).collect::<Vec<_>>(),
        )));
        let cards = state.get_active_commands();
        // A problem at a setting the cards don't show (an advanced one,
        // collapsed): the cards are filled again - with it in view.
        let mut hidden_problem = false;
        for (i, (step_id, problems, notes)) in marks.into_iter().enumerate() {
            let Some(mut card) = cards.row_data(i) else {
                continue;
            };
            if card.step_id != step_id {
                continue;
            }
            let mut changed = false;
            let mut seen: Vec<String> = Vec::new();
            // The settings, and the copies a module card's sections and
            // tables show (see `card_layout`).
            let mut lists = vec![card.parameters.clone(), card.advanced_parameters.clone()];
            lists.extend(card.section_views.iter().map(|v| v.params));
            for table in card.card_tables.iter() {
                lists.extend(table.rows.iter().map(|r| r.cells));
            }
            for list in lists {
                for k in 0..list.row_count() {
                    let Some(mut parameter) = list.row_data(k) else {
                        continue;
                    };
                    seen.push(parameter.name.to_string());
                    let note = notes
                        .get(parameter.name.as_str())
                        .cloned()
                        .unwrap_or_default();
                    if parameter.wiring != note.wiring.as_str()
                        || parameter.problem != note.problem.as_str()
                        || parameter.problem_error != note.error
                    {
                        parameter.wiring = note.wiring.into();
                        parameter.problem = note.problem.into();
                        parameter.problem_error = note.error;
                        list.set_row_data(k, parameter);
                    }
                }
            }
            hidden_problem |= notes.iter().any(|(name, note)| {
                !note.problem.is_empty()
                    && !seen
                        .iter()
                        .any(|shown| name == shown || name.starts_with(&format!("{shown}.")))
            });
            refresh_section_problems(&card);
            let shown: Vec<(SharedString, bool, SharedString)> = card
                .problems
                .iter()
                .map(|p| (p.text, p.error, p.fix_label))
                .collect();
            let now: Vec<(SharedString, bool, SharedString)> = problems
                .iter()
                .map(|p| (p.text.as_str().into(), p.error, p.fix_label.as_str().into()))
                .collect();
            if shown != now || card.problems.row_count() != problems.len() {
                card.problem_errors = problems.iter().filter(|p| p.error).count() as i32;
                card.problems = ModelRc::new(VecModel::from(
                    problems.into_iter().map(problem_item).collect::<Vec<_>>(),
                ));
                changed = true;
            } else {
                // Same problems, maybe at other places in the list.
                for (k, p) in problems.into_iter().enumerate() {
                    if let Some(mut item) = card.problems.row_data(k)
                        && item.index != p.index
                    {
                        item.index = p.index;
                        card.problems.set_row_data(k, item);
                    }
                }
            }
            if changed {
                cards.set_row_data(i, card);
            }
        }
        if hidden_problem {
            self.sync_steps_of_selected_pipeline_to_slint(pipeline_id, false);
        }
    }

    /// Shows problem `index` of the panel's list (see `last_problems`): its
    /// pipeline, the card of its step expanded. A module's own problem:
    /// the first pipeline step using the module, opened to edit.
    fn show_problem(self: &Arc<Self>, index: usize) {
        let Some(problem) = self
            .last_problems
            .lock()
            .expect("Poisoned")
            .get(index)
            .cloned()
        else {
            return;
        };
        let target: Option<(PipelineId, Option<StepId>, bool)> =
            match (problem.step, &problem.module) {
                (Some((pipeline, step)), _) => Some((pipeline, Some(step), false)),
                (None, Some(key)) => self.app_state.get_project().pipelines.iter().find_map(|p| {
                    p.steps
                        .iter()
                        .find(|s| matches!(&s.content, StepContent::Module(i) if &i.key == key))
                        .map(|s| (p.id, Some(s.id), true))
                }),
                (None, None) => None,
            };
        let Some((pipeline_id, step_id, open)) = target else {
            return;
        };
        self.show_step(pipeline_id, step_id, open);
    }

    /// Shows the measurement step named `name` (`measurement_id`): its
    /// pipeline, and the step - or, inside a module, the module opened.
    fn show_measurement_step(self: &Arc<Self>, name: &str) {
        let target = {
            let project = self.app_state.get_project();
            project.pipelines.iter().find_map(|pipeline| {
                pipeline.steps.iter().find_map(|step| {
                    evanalyzer_app::modules::resolved_commands(step, &project.modules)
                        .iter()
                        .any(|c| c.command.measurement_id() == Some(name))
                        .then(|| {
                            let in_module = matches!(step.content, StepContent::Module(_));
                            (pipeline.id, Some(step.id), in_module)
                        })
                })
            })
        };
        if let Some((pipeline_id, step_id, open)) = target {
            self.show_step(pipeline_id, step_id, open);
        }
    }

    /// Shows step `step_id` of pipeline `pipeline_id`: the pipeline, the
    /// step's card unfolded - or, `open`, its module opened in the panel.
    fn show_step(self: &Arc<Self>, pipeline_id: PipelineId, step_id: Option<StepId>, open: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        self.close_open_module();
        ui.global::<PipelinesPanelState>()
            .set_active_pipeline_id(pipeline_id.0 as i32);
        self.sync_steps_of_selected_pipeline_to_slint(pipeline_id, true);
        let Some(step_id) = step_id.filter(|s| *s != StepId::UNASSIGNED) else {
            return;
        };
        if open {
            let index = self
                .app_state
                .get_project()
                .pipelines
                .iter()
                .find(|p| p.id == pipeline_id)
                .and_then(|p| p.steps.iter().position(|s| s.id == step_id));
            if let Some(index) = index {
                self.open_module_in_panel(pipeline_id.0, index, false);
            }
            return;
        }
        // After the sync above (the event loop runs them in order).
        let ui_weak = self.ui.clone();
        let wanted = step_id_text(step_id);
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let commands = ui.global::<PipelinesPanelState>().get_active_commands();
            for i in 0..commands.row_count() {
                if let Some(mut command) = commands.row_data(i)
                    && command.step_id == wanted
                {
                    command.expanded = true;
                    commands.set_row_data(i, command);
                }
            }
        }) {
            warn!("Failed to show a problem's step: {e}");
        }
    }

    /// Makes the fix of problem `index` of the panel's list (see `last_problems`).
    fn fix_problem(self: &Arc<Self>, index: usize) {
        let Some(fix) = self
            .last_problems
            .lock()
            .expect("Poisoned")
            .get(index)
            .and_then(|p| p.fix.clone())
        else {
            return;
        };
        let fixed =
            evanalyzer_app::modules::apply_fix(&mut self.app_state.get_project_write(), &fix);
        if !fixed {
            return;
        }
        self.pipeline_settings_changed();
        // A class added, or stored again (its "not stored" pill goes).
        if matches!(
            fix,
            evanalyzer_app::modules::ProblemFix::AddClass(_)
                | evanalyzer_app::modules::ProblemFix::StoreClass(_)
        ) {
            self.focus_controller.classes_changed();
        }
        if let Some(ui) = self.ui.upgrade() {
            let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;
            self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
        }
    }

    /// The pipeline step the module shown in pipeline `pipeline_id`'s
    /// panel is only viewed from - when it's the first level opened.
    fn viewed_from(&self, pipeline_id: PipelineId) -> Option<(PipelineId, StepId)> {
        match self.open_module_path(pipeline_id.0).as_slice() {
            [level] => level.viewing_from.and_then(|idx| {
                self.app_state
                    .get_project()
                    .pipelines
                    .iter()
                    .find(|p| p.id == pipeline_id)
                    .and_then(|p| p.steps.get(idx))
                    .map(|step| (pipeline_id, step.id))
            }),
            _ => None,
        }
    }

    /// The steps of the module shown in pipeline `pipeline_id`'s panel
    /// with the values of the step it's viewed from - when it and each
    /// module around it are only viewed, from a pipeline step on. `None`
    /// otherwise: then it shows its defaults.
    fn viewed_steps(
        &self,
        project: &ProjectSettings,
        pipeline_id: u32,
    ) -> Option<Vec<PipelineStepSettings>> {
        let path = self.open_module_path(pipeline_id);
        if path.is_empty() {
            return None;
        }
        let mut steps = project
            .pipelines
            .iter()
            .find(|p| p.id.0 == pipeline_id)?
            .steps
            .clone();
        for level in &path {
            let StepContent::Module(instance) = &steps.get(level.viewing_from?)?.content else {
                return None;
            };
            if instance.key != level.key {
                return None;
            }
            steps = evanalyzer_app::modules::module_steps_with_values(instance, &project.modules)
                .ok()?;
        }
        Some(steps)
    }

    /// [`Self::shown_steps`], to edit - `None` while a module is only viewed.
    fn shown_steps_mut<'a>(
        &self,
        project: &'a mut ProjectSettings,
        pipeline_id: u32,
    ) -> Option<&'a mut Vec<PipelineStepSettings>> {
        if self.viewing(pipeline_id) {
            return None;
        }
        match self.open_module_key(pipeline_id) {
            Some(key) => project
                .modules
                .iter_mut()
                .find(|d| d.key == key)
                .map(|d| &mut d.steps),
            None => project
                .pipelines
                .iter_mut()
                .find(|p| p.id.0 == pipeline_id)
                .map(|p| &mut p.steps),
        }
    }

    /// Opens module step `step_idx` of the steps pipeline `pipeline_id`'s
    /// panel shows (the pipeline's or an opened module's) in the panel - to
    /// edit, or with `read_only` only to look at. Inside a module opened
    /// only to look at, the nested one is only looked at too.
    fn open_module_in_panel(self: &Arc<Self>, pipeline_id: u32, step_idx: usize, read_only: bool) {
        let key = {
            let project = self.app_state.get_project();
            let Some(StepContent::Module(instance)) = self
                .shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(step_idx))
                .map(|s| &s.content)
            else {
                return;
            };
            instance.key.clone()
        };
        let read_only = read_only || self.viewing(pipeline_id);
        let mut path = self.open_module_path(pipeline_id);
        path.push(OpenModule {
            key,
            viewing_from: read_only.then_some(step_idx),
        });
        *self.open_module.lock().expect("Poisoned") = Some((pipeline_id, path));
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), true);
    }

    fn show_classifier_model_info(self: &Arc<Self>, step_idx: usize) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let pipeline_id = ui.global::<PipelinesPanelState>().get_active_pipeline_id() as u32;

        let model_path = {
            let project = self.app_state.get_project();
            let Some(step) = self
                .shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(step_idx))
            else {
                return;
            };
            match step.command() {
                Some(PipelineCommand::PixelClassifier(settings)) => settings.model_path.clone(),
                Some(PipelineCommand::AiObjectClassifier(settings)) => settings.model_path.clone(),
                _ => return,
            }
        };

        let (title, message) =
            match load_classifier_settings(self.app_state.backend().files(), &model_path) {
                Ok(settings) => (
                    "AI Classifier Model".to_string(),
                    format_classifier_model_info(&settings),
                ),
                Err(e) => (
                    "Could not load model".to_string(),
                    format!("Could not load '{}':\n\n{e}", model_path.display()),
                ),
            };

        let warning = ui.global::<WarningState>();
        warning.set_info(true);
        warning.set_title(title.into());
        warning.set_message(message.into());
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::Warning);
    }

    fn modify_group_item(
        self: &Arc<Self>,
        pipeline_id: u32,
        step_idx: usize,
        param_name: &str,
        add: bool,
        remove_idx: Option<usize>,
    ) {
        let param_name = param_name.to_owned();
        {
            let mut project = self.app_state.get_project_write();
            let mut removed_from: Option<evanalyzer_cfg::core_types::StepId> = None;
            if let Some(steps) = self.shown_steps_mut(&mut project, pipeline_id)
                && let Some(step) = steps.get_mut(step_idx)
            {
                let step_id = step.id;
                if let Some(command) = step.command_mut() {
                    if add {
                        command.add_group_item(&param_name);
                    } else if let Some(idx) = remove_idx {
                        command.remove_group_item(&param_name, idx);
                        removed_from = Some(step_id);
                    }
                }
            }
            // Inside an opened module: bindings to later entries move up.
            if let (Some(step_id), Some(idx), Some(key)) =
                (removed_from, remove_idx, self.open_module_key(pipeline_id))
                && let Some(definition) = project.modules.iter_mut().find(|d| d.key == key)
            {
                evanalyzer_app::modules::list_entry_removed(definition, step_id, &param_name, idx);
            }
        }
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// Synchronizes the pipeline list from project settings into the Slint UI.
    ///
    /// Reads `project.pipelines`, maps each `PipelineSettings` to a Slint `Pipeline`
    /// struct, and pushes the result to `PipelinesPanelState` via the event loop.
    /// Also updates `enabled_pipeline_count`.
    ///
    /// The project lock is released before `invoke_from_event_loop` is called, so
    /// this method is safe to call from any thread.
    ///
    /// Logs a `warn!` if the Slint event loop is unreachable.
    /// Another project: no pipeline shown (the panel lists them) - also
    /// when its pipeline ids match the last project's.
    pub fn project_switched(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(manager) = weak.upgrade() else {
                return;
            };
            if let Some(ui) = manager.ui.upgrade() {
                let state = ui.global::<PipelinesPanelState>();
                state.set_active_pipeline_id(-1);
                state.set_active_pipeline_name("".into());
                state.set_active_pipeline_image_source("".into());
                state.set_active_commands(ModelRc::default());
                state.set_tuned_settings(ModelRc::default());
            }
            // The new project's problems: the old ones stayed when no
            // pipeline gets shown (they are only set with a pipeline's steps).
            manager.refresh_problems();
        })
        .ok();
        self.sync_pipelines_to_slint();
    }

    /// Opens the edit dialog for a new pipeline at `index` in the order
    /// (`None`: the end). It is made only on Add (`add_new_pipeline`);
    /// Cancel / Esc make none - a slip on an insert line costs nothing.
    fn new_pipeline_at(self: &Arc<Self>, index: Option<usize>) {
        let (next_id, at, runs_on) = {
            let project = self.app_state.get_project();
            let next_id = project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
            let at = index
                .unwrap_or(project.pipelines.len())
                .min(project.pipelines.len());
            (next_id, at, Self::runs_on_at(&project, at))
        };
        let manager = self.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = manager.ui.upgrade() {
                let edit = ui.global::<PipelineEditState>();
                edit.set_pipeline_id(next_id as i32);
                edit.set_new_at(at as i32);
                edit.set_pipeline_name(format!("Pipeline {next_id}").into());
                edit.set_source_type(2); // Channel
                edit.set_source_slot(1);
                edit.set_source_channel(0);
                manager.open_runs_on(&edit, &runs_on);
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::PipelineEdit);
            }
        })
        .ok();
    }

    /// Makes the new pipeline of the edit dialog at `at` in the order and
    /// shows it.
    fn add_new_pipeline(
        self: &Arc<Self>,
        at: usize,
        name: String,
        image_source: ImageAddress,
        runs_on: evanalyzer_cfg::settings::pipeline_settings::RunsOn,
    ) {
        let new_id = {
            let mut project = self.app_state.get_project_write();
            let new_id = project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
            project.add_pipeline(PipelineSettings {
                id: PipelineId(new_id),
                name,
                image_source,
                enabled: true,
                steps: vec![],
                description: None,
                sections: Vec::new(),
                runs_on,
            });
            move_pipeline_to(&mut project.pipelines, PipelineId(new_id), at);
            new_id
        };
        self.pipeline_settings_changed();
        self.sync_pipelines_to_slint();
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(new_id), true);
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<PipelinesPanelState>()
                    .set_active_pipeline_id(new_id as i32);
            }
        })
        .ok();
    }

    pub fn sync_pipelines_to_slint(self: &Arc<Self>) {
        // Also runs when a project is opened or created: the focus banner
        // must follow the (focus-less) new project.
        self.focus_controller.refresh();
        let ui_weak = self.ui.clone();

        let (slint_pipelines, image_open): (Vec<Pipeline>, bool) = {
            let project = self.app_state.get_project();
            let open = project.get_current_rel_image_path_cloned();
            let pipelines = project
                .pipelines
                .iter()
                .zip(runs_on::bands(&project, open.as_deref()))
                .map(|(p, band)| {
                    let total = p.steps.len() as i32;
                    let enabled_steps = p.steps.iter().filter(|s| s.enabled).count() as i32;
                    Pipeline {
                        id: p.id.0 as i32,
                        name: p.name.clone().into(),
                        image_source: match p.image_source {
                            ImageAddress::Scratchpad => "Scratchpad".into(),
                            ImageAddress::Memory(
                                MemoryId::PipelineContext(s) | MemoryId::ProjectCache(s),
                            ) => format!("Shared[{s}]").into(),
                            ImageAddress::Memory(MemoryId::ModuleContext(s)) => {
                                format!("Module[{s}]").into()
                            }
                            ImageAddress::None => "None".into(),
                            ImageAddress::Channel(c) => format!("Channel {c}").into(),
                        },
                        enabled: p.enabled,
                        dirty: false,
                        status: PipelineStatus::Idle,
                        total_step_count: total,
                        enabled_step_count: enabled_steps,
                        source_kind: source_kind(&p.image_source).into(),
                        source_index: source_index(&p.image_source),
                        band: band.title.into(),
                        band_starts: band.starts,
                        band_images: band.images.into(),
                        not_this_image: band.not_this_image,
                        headings: band.headings as i32,
                    }
                })
                .collect();
            (pipelines, open.is_some())
        };

        let enabled_count = slint_pipelines.iter().filter(|p| p.enabled).count() as i32;
        // With pipelines for some images: those that run on the open one.
        let here = match image_open {
            true => slint_pipelines
                .iter()
                .filter(|p| p.enabled && !p.not_this_image)
                .count() as i32,
            false => -1,
        };

        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<PipelinesPanelState>();
                // A shown pipeline that isn't there (another project opened,
                // the first start): none shown - the panel lists them.
                let active = state.get_active_pipeline_id();
                if !slint_pipelines.iter().any(|p| p.id == active) {
                    state.set_active_pipeline_id(-1);
                    state.set_active_pipeline_name("".into());
                    state.set_active_pipeline_image_source("".into());
                    state.set_active_commands(ModelRc::default());
                }
                state.set_pipelines(ModelRc::new(VecModel::from(slint_pipelines)));
                state.set_enabled_pipeline_count(enabled_count);
                state.set_run_here_count(here);
            }
        }) {
            warn!("Failed to sync pipelines to Slint: {}", e);
        }
    }

    /// After modules were removed: the picker's list and detail anew (ids
    /// moved), the project changed.
    fn after_modules_removed(self: &Arc<Self>, ui: &AppWindow) {
        let picker = ui.global::<CommandPickerState>();
        picker.set_has_detail(false);
        picker.set_detail_removable(false);
        picker.set_selected_id(-1);
        let query = picker.get_query().to_string();
        self.apply_picker_filter(ui, &query);
        self.pipeline_settings_changed();
    }

    /// Fills "Create module" for steps `from..=to` of its pipeline: the range,
    /// the classes with their suggested roles, the channels.
    fn refresh_module_plan(self: &Arc<Self>, ui: &AppWindow, from: i32, to: i32) {
        let state = ui.global::<CreateModuleState>();
        state.set_from_step(from);
        state.set_to_step(to);
        state.set_error("".into());
        let pipeline_id = PipelineId(state.get_pipeline_id() as u32);
        let plan = {
            let project = self.app_state.get_project();
            evanalyzer_app::modules::plan_module(
                &project,
                self.shown_list(pipeline_id.0),
                from.max(0) as usize..=to.max(0) as usize,
            )
        };
        match plan {
            Ok(plan) => {
                let rows: Vec<ModuleClassRow> = plan
                    .classes
                    .iter()
                    .map(|c| ModuleClassRow {
                        class_text: c.class.to_text().into(),
                        name: c.name.clone().into(),
                        detail: if c.used_elsewhere {
                            "Also used elsewhere".into()
                        } else {
                            "Only used by these steps".into()
                        },
                        role: match c.suggested {
                            ClassRole::Local => 0,
                            ClassRole::Parameter => 1,
                            ClassRole::Fixed => 2,
                        },
                    })
                    .collect();
                state.set_classes(ModelRc::new(VecModel::from(rows)));
                let channels: Vec<String> = plan.channels.iter().map(|c| c.to_string()).collect();
                let slots: Vec<String> = plan.module_slots.iter().map(|s| s.to_string()).collect();
                let handed: Vec<String> = plan.handed_slots.iter().map(|s| s.to_string()).collect();
                let lines: Vec<String> = [
                    match channels.len() {
                        0 => String::new(),
                        1 => format!("Channel {} becomes a module parameter.", channels[0]),
                        _ => format!("Channels {} become module parameters.", channels.join(", ")),
                    },
                    match slots.len() {
                        0 => String::new(),
                        1 => format!(
                            "Memory slot {} is only used by these steps: it becomes module memory, each use of the module has its own.",
                            slots[0]
                        ),
                        _ => format!(
                            "Memory slots {} are only used by these steps: they become module memory, each use of the module has its own.",
                            slots.join(", ")
                        ),
                    },
                    match handed.len() {
                        0 => String::new(),
                        1 => format!(
                            "Module memory slot {} is also used by other steps: the new module gets it as a parameter.",
                            handed[0]
                        ),
                        _ => format!(
                            "Module memory slots {} are also used by other steps: the new module gets them as parameters.",
                            handed.join(", ")
                        ),
                    },
                ]
                .into_iter()
                .filter(|line| !line.is_empty())
                .collect();
                state.set_channels_text(lines.join("\n").into());
            }
            Err(e) => {
                state.set_classes(ModelRc::default());
                state.set_channels_text("".into());
                state.set_error(e.to_string().into());
            }
        }
    }

    fn apply_picker_filter(self: &Arc<Self>, ui: &AppWindow, query: &str) {
        let q = query.to_ascii_lowercase();
        let metas = all_command_meta();

        let text_matches = |m: &&evanalyzer_cfg::settings::pipeline_command::CommandMeta| {
            q.is_empty()
                || m.name.to_ascii_lowercase().contains(&q)
                || m.summary.to_ascii_lowercase().contains(&q)
        };
        // Per-category chip state (multi-select). When no chip is active the
        // picker shows every category ("All").
        let picker_state = ui.global::<CommandPickerState>();
        let (fc_pre, fc_seg, fc_obj, fc_ext, fc_cls, fc_mea, fc_dat) = (
            picker_state.get_fcat_pre(),
            picker_state.get_fcat_seg(),
            picker_state.get_fcat_obj(),
            picker_state.get_fcat_ext(),
            picker_state.get_fcat_cls(),
            picker_state.get_fcat_mea(),
            picker_state.get_fcat_dat(),
        );
        let any_active = fc_pre || fc_seg || fc_obj || fc_ext || fc_cls || fc_mea || fc_dat;
        let chip_on = move |target: CommandCategory| -> bool {
            match target {
                CommandCategory::Preprocess => fc_pre,
                CommandCategory::Segment => fc_seg,
                CommandCategory::InstanceSegmentation => fc_obj,
                CommandCategory::Extract => fc_ext,
                CommandCategory::Object => fc_cls,
                CommandCategory::Measure => fc_mea,
                CommandCategory::Dataset => fc_dat,
                // No chip: a utility is always listed.
                CommandCategory::Utility => false,
            }
        };
        let [pre, seg, obj, ext, cls, mea, dat, util] =
            picker_sections(metas.iter().filter(text_matches), any_active, chip_on);
        // Modules: all of the project's with the Modules chip, else only when
        // searching (they don't crowd the category lists).
        let filter_modules = picker_state.get_filter_modules();
        // Inside an opened module: not the ones that would contain it.
        let open_key = self.open_module_key(picker_state.get_pipeline_id() as u32);
        let matching_modules: Vec<CommandDef> = {
            let project = self.app_state.get_project();
            project
                .modules
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    open_key.as_ref().is_none_or(|open| {
                        !evanalyzer_app::modules::would_contain_itself(&project, open, &d.key)
                    })
                })
                .filter(|(_, d)| {
                    q.is_empty()
                        || d.meta.name.to_ascii_lowercase().contains(&q)
                        || d.meta.short_description.to_ascii_lowercase().contains(&q)
                        || d.key.to_ascii_lowercase().contains(&q)
                })
                .map(|(idx, d)| module_to_command_def(idx, d, &project))
                .collect()
        };
        let library_modules: Vec<CommandDef> = {
            let project = self.app_state.get_project();
            let library = self.module_library.lock().expect("Poisoned");
            library
                .iter()
                .enumerate()
                .filter(|(_, (path, template))| {
                    evanalyzer_app::modules::project_copy(
                        &project,
                        template,
                        &evanalyzer_app::modules::library_name(path),
                    )
                    .is_none()
                })
                .filter(|(_, (_, t))| {
                    q.is_empty()
                        || t.module.meta.name.to_ascii_lowercase().contains(&q)
                        || t.module
                            .meta
                            .short_description
                            .to_ascii_lowercase()
                            .contains(&q)
                })
                .map(|(idx, (path, template))| library_module_to_command_def(idx, path, template))
                .collect()
        };
        let cg = (matching_modules.len() + library_modules.len()) as i32;
        let (modules, library_modules) = if filter_modules || !q.is_empty() {
            (matching_modules, library_modules)
        } else {
            (Vec::new(), Vec::new())
        };

        let total = if filter_modules {
            cg
        } else {
            (pre.len()
                + seg.len()
                + obj.len()
                + ext.len()
                + cls.len()
                + mea.len()
                + dat.len()
                + util.len()
                + modules.len()
                + library_modules.len()) as i32
        };
        let (cp, cs, co, ce, cc, cm, cd) = (
            pre.len() as i32,
            seg.len() as i32,
            obj.len() as i32,
            ext.len() as i32,
            cls.len() as i32,
            mea.len() as i32,
            dat.len() as i32,
        );
        let picker = ui.global::<CommandPickerState>();
        picker.set_shown_preprocess(ModelRc::new(VecModel::from(pre)));
        picker.set_shown_segment(ModelRc::new(VecModel::from(seg)));
        picker.set_shown_object(ModelRc::new(VecModel::from(obj)));
        picker.set_shown_extract(ModelRc::new(VecModel::from(ext)));
        picker.set_shown_classify(ModelRc::new(VecModel::from(cls)));
        picker.set_shown_measure(ModelRc::new(VecModel::from(mea)));
        picker.set_shown_dataset(ModelRc::new(VecModel::from(dat)));
        picker.set_shown_utility(ModelRc::new(VecModel::from(util)));
        picker.set_shown_modules(ModelRc::new(VecModel::from(modules)));
        picker.set_unused_module_count(
            evanalyzer_app::modules::unused_modules(&self.app_state.get_project()).len() as i32,
        );
        picker.set_shown_library_modules(ModelRc::new(VecModel::from(library_modules)));
        picker.set_cat_count_grp(cg);
        // The Commands tab's count: what the search finds, whatever chips are on.
        picker.set_commands_matching(metas.iter().filter(text_matches).count() as i32);
        picker.set_total_shown(total);
        picker.set_cat_count_pre(cp);
        picker.set_cat_count_seg(cs);
        picker.set_cat_count_obj(co);
        picker.set_cat_count_ext(ce);
        picker.set_cat_count_cls(cc);
        picker.set_cat_count_mea(cm);
        picker.set_cat_count_dat(cd);
    }

    /// The picker's "Add": the command or module at `command_id` after
    /// the picker's insert position - a module `as_steps`: its steps in
    /// its place (expanded right away). The picker stays open for the next
    /// step, which goes in after this one.
    fn picker_confirm(self: &Arc<Self>, command_id: i32, as_steps: bool) {
        let manager = self;

        let Some(ui) = manager.ui.upgrade() else {
            return;
        };
        let picker = ui.global::<CommandPickerState>();
        let pipeline_id = picker.get_pipeline_id() as u32;
        let after_idx = picker.get_insert_after_idx();
        if manager.viewing(pipeline_id) {
            return;
        }
        let Some(placed) = manager.insert_picked(&ui, pipeline_id, after_idx, command_id, as_steps)
        else {
            return;
        };
        if let Some(Inserted {
            at: insert_at,
            count,
            total,
            label: added,
        }) = placed
        {
            let last = insert_at + count - 1;
            picker.set_insert_after_idx(last as i32);
            picker.set_total_steps(total as i32);
            picker.set_last_added(format!("{added} as step {}", last + 1).into());
            // The dialog stays open: what may follow the step
            // just added, as when it opens there.
            let (ctx_cat, suggested) = {
                let project = manager.app_state.get_project();
                manager
                    .shown_steps(&project, pipeline_id)
                    .map(|steps| picker_suggestion(steps, &project.modules, last as i32))
                    .unwrap_or((-1, [false; 7]))
            };
            picker.set_query("".into());
            picker.set_selected_id(-1);
            set_picker_suggestion(&picker, ctx_cat, suggested);
            manager.apply_picker_filter(&ui, "");
            ui.global::<PipelinesPanelState>()
                .set_selected_step_id(last as i32);
            manager.place_cursor(pipeline_id, last as i32);
        }
        manager.pipeline_settings_changed();
        manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// Puts the command or module at picker id `command_id` into pipeline
    /// `pipeline_id`'s shown steps after `after_idx` (-1: first) - a
    /// module `as_steps`: its steps in its place - as an undo step of its
    /// own. None: nothing done (an unknown id; a module into itself, which
    /// a warning says); `Some(None)`: no such steps shown.
    fn insert_picked(
        self: &Arc<Self>,
        ui: &AppWindow,
        pipeline_id: u32,
        after_idx: i32,
        command_id: i32,
        as_steps: bool,
    ) -> Option<Option<Inserted>> {
        let manager = self;
        let new_steps: Vec<PipelineStepSettings> = if command_id >= LIBRARY_MODULE_PICKER_ID_BASE {
            // A library module: copied into the project, then used.
            let idx = (command_id - LIBRARY_MODULE_PICKER_ID_BASE) as usize;
            let Some((path, template)) = manager
                .module_library
                .lock()
                .expect("Poisoned")
                .get(idx)
                .cloned()
            else {
                warn!("picker confirm: unknown library module id {}", command_id);
                return None;
            };
            let inserted = {
                let mut project = manager.app_state.get_project_write();
                evanalyzer_app::modules::insert_module_template(
                    &mut project,
                    &template,
                    &evanalyzer_app::modules::library_name(&path),
                )
            };
            let key = match inserted {
                Ok(key) => key,
                Err(e) => {
                    warn!("Could not insert the library module: {e}");
                    return None;
                }
            };
            vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: StepContent::Module(evanalyzer_cfg::settings::modules::ModuleInstance {
                    key,
                    values: Default::default(),
                }),
                note: String::new(),
            }]
        } else if command_id >= MODULE_PICKER_ID_BASE {
            // A module: one step using it, at its defaults.
            let project = manager.app_state.get_project();
            let idx = (command_id - MODULE_PICKER_ID_BASE) as usize;
            let Some(definition) = project.modules.get(idx) else {
                warn!("picker confirm: unknown module id {}", command_id);
                return None;
            };
            vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: StepContent::Module(evanalyzer_cfg::settings::modules::ModuleInstance {
                    key: definition.key.clone(),
                    values: Default::default(),
                }),
                note: String::new(),
            }]
        } else {
            let Some(cmd) = default_command(command_id) else {
                warn!("picker confirm: unknown command id {}", command_id);
                return None;
            };
            vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(cmd),
                note: String::new(),
            }]
        };

        // A module can't contain itself - also not through the
        // modules it contains (e.g. a library module's).
        if let Some(open_key) = manager.open_module_key(pipeline_id) {
            let project = manager.app_state.get_project();
            let cycle = new_steps.iter().find_map(|s| match &s.content {
                StepContent::Module(instance)
                    if evanalyzer_app::modules::would_contain_itself(
                        &project,
                        &open_key,
                        &instance.key,
                    ) =>
                {
                    Some(step_label(&project, s))
                }
                _ => None,
            });
            drop(project);
            if let Some(name) = cycle {
                let warning = ui.global::<WarningState>();
                warning.set_info(false);
                warning.set_title("Cannot insert the module".into());
                warning.set_message(
                    format!(
                        "\"{name}\" contains the module it would be inserted \
                         into - a module can't contain itself."
                    )
                    .into(),
                );
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
                return None;
            }
        }
        let added = {
            let project = manager.app_state.get_project();
            new_steps
                .first()
                .map(|s| step_label(&project, s))
                .unwrap_or_default()
        };
        let count = new_steps.len();
        // Each insert is an undo step of its own.
        manager.app_state.begin_undo_step();
        let placed = {
            let mut project = manager.app_state.get_project_write();
            let placed = manager
                .shown_steps_mut(&mut project, pipeline_id)
                .map(|steps| {
                    let insert_at = if after_idx < 0 {
                        0
                    } else {
                        ((after_idx as usize) + 1).min(steps.len())
                    };
                    steps.splice(insert_at..insert_at, new_steps);
                    evanalyzer_app::project::utils::assign_step_ids(steps);
                    (insert_at, steps.len())
                });
            if let Some((insert_at, _)) = placed {
                manager.place_new_steps(&mut project, pipeline_id, insert_at, count);
            }
            placed
        };
        // A module added as its steps: expanded in its place, in the
        // same undo step (the picker's "Add its steps").
        let (placed, count) = match placed {
            Some((insert_at, total)) if as_steps && count == 1 => {
                let expanded = {
                    let mut project = manager.app_state.get_project_write();
                    evanalyzer_app::modules::expand_module(
                        &mut project,
                        manager.shown_list(pipeline_id),
                        insert_at,
                    )
                    .map(|_| {
                        manager
                            .shown_steps(&project, pipeline_id)
                            .map_or(total, |steps| steps.len())
                    })
                };
                match expanded {
                    Ok(new_total) => (Some((insert_at, new_total)), 1 + new_total - total),
                    Err(e) => {
                        warn!("Could not add the module's steps: {e}");
                        (Some((insert_at, total)), 1)
                    }
                }
            }
            other => (other, count),
        };
        Some(placed.map(|(at, total)| Inserted {
            at,
            count,
            total,
            label: added,
        }))
    }

    /// The shown steps' cursor (see `insert_cursor`) of pipeline
    /// `pipeline_id`: its own steps, or those of the module opened from it.
    fn cursor_key(&self, pipeline_id: u32) -> insert_cursor::CursorKey {
        (pipeline_id, self.open_module_key(pipeline_id))
    }

    /// After which of pipeline `pipeline_id`'s shown steps new steps go
    /// (-1: before the first).
    fn cursor_after(&self, project: &ProjectSettings, pipeline_id: u32) -> i32 {
        let ids: Vec<StepId> = self
            .shown_steps(project, pipeline_id)
            .map(|steps| steps.iter().map(|s| s.id).collect())
            .unwrap_or_default();
        self.cursors
            .lock()
            .expect("Poisoned")
            .after(&self.cursor_key(pipeline_id), &ids)
    }

    /// Moves pipeline `pipeline_id`'s cursor after its shown step `after`
    /// (-1: before the first), and shows it if those steps are shown. An
    /// open Add step follows: it adds there now.
    fn place_cursor(&self, pipeline_id: u32, after: i32) {
        let ids: Vec<StepId> = {
            let project = self.app_state.get_project();
            self.shown_steps(&project, pipeline_id)
                .map(|steps| steps.iter().map(|s| s.id).collect())
                .unwrap_or_default()
        };
        let key = self.cursor_key(pipeline_id);
        let at = {
            let mut cursors = self.cursors.lock().expect("Poisoned");
            cursors.place(key.clone(), &ids, after);
            cursors.after(&key, &ids)
        };
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let panel = ui.global::<PipelinesPanelState>();
        if panel.get_active_pipeline_id() == pipeline_id as i32 {
            panel.set_insert_after(at);
            follow_cursor(&ui, pipeline_id as i32, at, ids.len() as i32);
        }
    }

    /// Where the AI assistant's "+" puts a command: at the cursor of the
    /// shown steps (-1: before the first), and that in words - "after step 3 · Nuclei", "as the first step of
    /// Nuclei" ("" and -1: no pipeline shown, or one only viewed).
    fn add_place(&self, ui: &AppWindow) -> (i32, String) {
        let panel = ui.global::<PipelinesPanelState>();
        let pipeline_id = panel.get_active_pipeline_id();
        if pipeline_id <= 0 || self.viewing(pipeline_id as u32) {
            return (-1, String::new());
        }
        let project = self.app_state.get_project();
        let Some(steps) = self.shown_steps(&project, pipeline_id as u32) else {
            return (-1, String::new());
        };
        let after = usize::try_from(self.cursor_after(&project, pipeline_id as u32)).ok();
        match after {
            Some(i) => (
                i as i32,
                format!(
                    "after step {} · {}",
                    steps[i].id.0,
                    step_label(&project, &steps[i])
                ),
            ),
            None => (
                -1,
                format!("as the first step of {}", panel.get_active_pipeline_name()),
            ),
        }
    }

    /// The AI assistant's "+": command `command_id` at its defaults where
    /// [`Self::add_place`] says, as one undo step. The new step is
    /// selected (the next "+" goes after it) and ringed for a moment.
    fn add_command(self: &Arc<Self>, command_id: i32) -> AddedStep {
        let nothing = AddedStep {
            step_id: -1,
            pipeline_id: -1,
            place: SharedString::new(),
        };
        let Some(ui) = self.ui.upgrade() else {
            return nothing;
        };
        if default_command(command_id).is_none() && self.library_module(command_id).is_none() {
            return nothing;
        }
        let (after, place) = self.add_place(&ui);
        if place.is_empty() {
            return nothing;
        }
        let panel = ui.global::<PipelinesPanelState>();
        let pipeline_id = panel.get_active_pipeline_id() as u32;
        let Some(Some(inserted)) = self.insert_picked(&ui, pipeline_id, after, command_id, false)
        else {
            return nothing;
        };
        let last = inserted.at + inserted.count - 1;
        let step_id = {
            let project = self.app_state.get_project();
            self.shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.get(last))
                .map_or(-1, |step| step.id.0 as i32)
        };
        panel.set_selected_step_id(last as i32);
        self.place_cursor(pipeline_id, last as i32);
        panel.set_flash_step(last as i32);
        self.pipeline_settings_changed();
        self.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
        AddedStep {
            step_id,
            pipeline_id: pipeline_id as i32,
            place: place.into(),
        }
    }

    /// The AI assistant's Undo: step `step_id` of pipeline `pipeline_id`
    /// (or of its opened module) removed, as an undo step of its own.
    /// False: it is gone already.
    fn remove_added_step(self: &Arc<Self>, pipeline_id: i32, step_id: i32) -> bool {
        let Ok(pipeline_id) = u32::try_from(pipeline_id) else {
            return false;
        };
        if self.viewing(pipeline_id) {
            return false;
        }
        let at = {
            let project = self.app_state.get_project();
            self.shown_steps(&project, pipeline_id)
                .and_then(|steps| steps.iter().position(|s| s.id.0 as i32 == step_id))
        };
        let Some(at) = at else {
            return false;
        };
        self.app_state.begin_undo_step();
        self.remove_step_at(pipeline_id, at as i32);
        true
    }

    /// Removes step `step_idx` of pipeline `pipeline_id`'s shown steps (of
    /// its opened module, if one is).
    fn remove_step_at(self: &Arc<Self>, pipeline_id: u32, step_idx: i32) {
        let manager = self;
        let mut removed_step = None;
        // A cursor after it goes after the step before it.
        if let Ok(idx) = usize::try_from(step_idx) {
            let ids: Vec<StepId> = {
                let project = manager.app_state.get_project();
                manager
                    .shown_steps(&project, pipeline_id)
                    .map(|steps| steps.iter().map(|s| s.id).collect())
                    .unwrap_or_default()
            };
            manager.cursors.lock().expect("Poisoned").removing(
                &manager.cursor_key(pipeline_id),
                &ids,
                idx,
            );
        }

        if let Some(key) = manager.open_module_key(pipeline_id) {
            // A step of the opened module: its bindings go with it.
            let mut project = manager.app_state.get_project_write();
            if let Some(definition) = project.modules.iter_mut().find(|d| d.key == key) {
                evanalyzer_app::modules::remove_module_step(definition, step_idx as usize);
            }
        } else {
            let mut project = manager.app_state.get_project_write();
            if let Some(pipeline) = project.pipelines.iter_mut().find(|p| p.id.0 == pipeline_id) {
                let idx = step_idx as usize;
                if idx < pipeline.steps.len() {
                    let removed = pipeline.steps.remove(idx);
                    // Out of its section (the last step takes the
                    // section along).
                    evanalyzer_app::project::sections::tidy(pipeline);
                    // Its number may be given to the next new step
                    // (the highest + 1) - its breakpoints must not
                    // move there.
                    removed_step = Some(removed.id);
                }
            }
        }
        if let Some(id) = removed_step {
            manager.drop_breakpoints_of(pipeline_id, id);
        }
        manager.pipeline_settings_changed();
        // The other cards keep their state: it's keyed by step id.
        manager.sync_steps_of_selected_pipeline_to_slint(PipelineId(pipeline_id), false);
    }

    /// A command's details as the step picker shows them, with what it
    /// takes in RAM on the shown image and what to cite (None: no such
    /// command).
    fn command_detail(&self, command_id: i32) -> Option<CommandDef> {
        if command_id >= LIBRARY_MODULE_PICKER_ID_BASE {
            return self.library_module(command_id);
        }
        let metas = all_command_meta();
        let m = metas.iter().find(|m| m.id == command_id)?;
        let mut detail = to_command_def(m);
        // Only for the command shown: building it can cost.
        if let Some(command) = default_command(command_id) {
            let image = *self
                .viewport_controller
                .full_image_size
                .lock()
                .expect("Poisoned");
            detail.ram = command_ram_text(&command, image).into();
            detail.citations = ModelRc::new(VecModel::from(
                evanalyzer_app::project::command_citations(&command)
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<Vec<_>>(),
            ));
        }
        Some(detail)
    }

    /// The module library's modules as the picker lists them.
    fn library_modules(&self) -> Vec<CommandDef> {
        let library = self.module_library.lock().expect("Poisoned");
        library
            .iter()
            .enumerate()
            .map(|(idx, (path, template))| library_module_to_command_def(idx, path, template))
            .collect()
    }

    /// Library module `command_id` (a picker id), if the library has it.
    fn library_module(&self, command_id: i32) -> Option<CommandDef> {
        let idx = usize::try_from(command_id.checked_sub(LIBRARY_MODULE_PICKER_ID_BASE)?).ok()?;
        let library = self.module_library.lock().expect("Poisoned");
        let (path, template) = library.get(idx)?;
        Some(library_module_to_command_def(idx, path, template))
    }

    /// Reloads the module library from the user and app templates folders in the
    /// background, then refreshes the command picker if it is still open.
    ///
    /// Scanning the templates folders involves blocking filesystem I/O which can
    /// be slow (e.g. on Windows with antivirus scanning or network drives), so it
    /// must not run on the Slint event-loop thread - doing so would freeze the UI
    /// while the "Add Step" dialog opens. The dialog opens immediately with the
    /// previously cached library and is updated in place once the reload
    /// completes.
    fn reload_module_library_async(self: &Arc<Self>) {
        let manager = self.clone();
        crate::helper::ui_thread::spawn(move || {
            *manager.module_library.lock().expect("Poisoned") =
                load_module_templates(manager.app_state.backend().as_ref());

            let manager = manager.clone();
            if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                if ui.global::<GlobalAppState>().get_active_dialog()
                    != DialogType::CommandSelectionDialog
                {
                    return;
                }
                let picker = ui.global::<CommandPickerState>();
                let query = picker.get_query().to_string();
                manager.apply_picker_filter(&ui, &query);
            }) {
                warn!("Failed to refresh the module library in picker: {}", e);
            }
        });
    }

    fn sync_commands_to_selection_dialog_slint(self: &Arc<Self>) {
        let raw = all_command_meta();

        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let all: Vec<CommandDef> = raw.iter().map(to_command_def).collect();
                // No chip on: every command under its home.
                let [
                    shown_pre,
                    shown_seg,
                    shown_obj,
                    shown_ext,
                    shown_cls,
                    shown_mea,
                    shown_dat,
                    shown_util,
                ] = picker_sections(&raw, false, |_| false);
                let total = all.len() as i32;
                let (cp, cs, co, ce, cc, cm, cd) = (
                    shown_pre.len() as i32,
                    shown_seg.len() as i32,
                    shown_obj.len() as i32,
                    shown_ext.len() as i32,
                    shown_cls.len() as i32,
                    shown_mea.len() as i32,
                    shown_dat.len() as i32,
                );
                let picker = ui.global::<CommandPickerState>();
                picker.set_all_commands(ModelRc::new(VecModel::from(all)));
                picker.set_shown_preprocess(ModelRc::new(VecModel::from(shown_pre)));
                picker.set_shown_segment(ModelRc::new(VecModel::from(shown_seg)));
                picker.set_shown_object(ModelRc::new(VecModel::from(shown_obj)));
                picker.set_shown_extract(ModelRc::new(VecModel::from(shown_ext)));
                picker.set_shown_classify(ModelRc::new(VecModel::from(shown_cls)));
                picker.set_shown_measure(ModelRc::new(VecModel::from(shown_mea)));
                picker.set_shown_dataset(ModelRc::new(VecModel::from(shown_dat)));
                picker.set_shown_utility(ModelRc::new(VecModel::from(shown_util)));
                picker.set_total_shown(total);
                picker.set_cat_count_pre(cp);
                picker.set_cat_count_seg(cs);
                picker.set_cat_count_obj(co);
                picker.set_cat_count_ext(ce);
                picker.set_cat_count_cls(cc);
                picker.set_cat_count_mea(cm);
                picker.set_cat_count_dat(cd);
            }
        }) {
            warn!("Failed to sync commands to picker: {}", e);
        }
    }

    /// Synchronizes the steps of the selected pipeline into the Slint UI.
    ///
    /// Finds the pipeline by `pipeline_id`, maps each `PipelineStepSettings` to a
    /// Slint `PipelineCommand` struct, and pushes the result to `PipelinesPanelState`
    /// via the event loop. Also updates `active_pipeline_name`.
    ///
    /// The project lock is released before `invoke_from_event_loop` is called.
    pub fn sync_steps_of_selected_pipeline_to_slint(
        self: &Arc<Self>,
        pipeline_id: PipelineId,
        reset_expanded: bool,
    ) {
        let ui_weak = self.ui.clone();

        // Collect only Send-safe data before crossing the thread boundary.
        // ModelRc (Rc-backed) must be created inside invoke_from_event_loop.
        struct StepData {
            idx: i32,
            id: evanalyzer_cfg::core_types::StepId,
            name: String,
            summary: String,
            category: StepCategory,
            enabled: bool,
            parameters: Vec<ParameterDef>,
            /// Settings that are parameters of the opened module.
            exposed: Vec<String>,
            /// A module step: the library's newer version, or empty.
            update_version: String,
            /// What the command or module does (the card's "?").
            help: String,
            /// What the checks found about the step.
            problems: Vec<ProblemData>,
            /// Per setting (its name): what it's wired to, what a check found.
            notes: std::collections::HashMap<String, ParamNote>,
            /// An AI segmentation step: what its model file is.
            model_card: Option<model_file::ModelFileNote>,
            /// Why the step is there (the user's note).
            note: String,
        }
        // The opened module's name, or empty. A module that's gone (e.g. undone)
        // is closed - and the ones opened inside it.
        let mut path = self.open_module_path(pipeline_id.0);
        let still_there = {
            let project = self.app_state.get_project();
            path.iter()
                .take_while(|level| project.modules.iter().any(|d| d.key == level.key))
                .count()
        };
        if still_there < path.len() {
            path.truncate(still_there);
            self.set_open_path(pipeline_id.0, path.clone());
        }
        let open_module = path.last().map(|level| level.key.clone());
        // Each problem of the opened module, on a line of its own.
        let open_module_problem: String = open_module
            .as_ref()
            .map(|key| {
                evanalyzer_app::modules::check_module(&self.app_state.get_project(), key)
                    .into_iter()
                    .map(|problem| problem.message)
                    .collect::<Vec<_>>()
                    .join("\n⚠ ")
            })
            .unwrap_or_default();
        // What the checks find in the whole project: the panel's list, and
        // the marks on the cards and settings.
        let problems = evanalyzer_app::modules::check_project(&self.app_state.get_project());
        let debug_mode = self.debug_mode.load(std::sync::atomic::Ordering::Relaxed);
        let problem_data = problem_data(&self.app_state.get_project(), &problems, debug_mode);
        *self.last_problems.lock().expect("Poisoned") = problems.clone();
        // A module only looked at from a pipeline step (and the ones it
        // contains): shown with that step's values, not the defaults.
        let viewed_steps = self.viewed_steps(&self.app_state.get_project(), pipeline_id.0);
        // The pipeline step it's looked at from - whose problems mark its settings.
        let viewed_from = self.viewed_from(pipeline_id);
        let read_only = open_module.is_some() && self.viewing(pipeline_id.0);
        let breakpoint_marks = self.current_breakpoint_marks(pipeline_id.0);
        // Steps the AI assistant's preview changed or added.
        let ai_marks = self.app_state.ai_marks_of(pipeline_id);
        let open_module_values: String = match (&viewed_steps, path.first()) {
            (Some(_), Some(level)) => level
                .viewing_from
                .map(|idx| format!("Shown with the values of step {} in this pipeline", idx + 1))
                .unwrap_or_default(),
            // Edited, used by one step alone: changes reach no other (as
            // after "Edit in place").
            _ => match &open_module {
                Some(key)
                    if !read_only
                        && evanalyzer_app::modules::module_uses(
                            &self.app_state.get_project(),
                            key,
                        ) == 1 =>
                {
                    "Only this step uses this module - changes reach no other step".to_string()
                }
                _ => String::new(),
            },
        };
        // "Outer › Inner" for a module opened inside another (the panel draws
        // the module diamond before it).
        let open_module_name: String = {
            let project = self.app_state.get_project();
            path.iter()
                .map(|level| {
                    project
                        .modules
                        .iter()
                        .find(|d| d.key == level.key)
                        .map_or_else(|| level.key.clone(), |d| d.meta.name.clone())
                })
                .collect::<Vec<_>>()
                .join(" › ")
        };
        // The opened module's own classes - its class settings may take them.
        let module_classes: Vec<evanalyzer_cfg::settings::classification_settings::Class> =
            open_module
                .as_ref()
                .and_then(|key| {
                    self.app_state
                        .get_project()
                        .modules
                        .iter()
                        .find(|d| &d.key == key)
                        .map(|d| d.classes.clone())
                })
                .unwrap_or_default();
        // What a collapsed section's values are called: the images' channel
        // names, the project's and the opened module's class names.
        let value_names = {
            let project = self.app_state.get_project();
            ValueNames {
                channels: evanalyzer_app::modules::image_channels(&project)
                    .map(|c| c.names)
                    .unwrap_or_default(),
                classes: project
                    .classification
                    .classes()
                    .iter()
                    .map(|c| (c.id.to_string(), c.name.clone()))
                    .chain(
                        module_classes
                            .iter()
                            .map(|c| (ObjectClass::Local(c.id).to_text(), c.name.clone())),
                    )
                    .collect(),
            }
        };
        let open_sections = self.open_sections.lock().expect("Poisoned").clone();
        let pins = self.pins();
        let module_class_items = module_classes.clone();
        // A class list's flags: the project's 33 (see `MultiClassDropdown`),
        // then one per class of the opened module.
        let with_module_flags = move |param_type: &CfgParamType,
                                      value: &str,
                                      mut options: Vec<String>|
              -> Vec<String> {
            if *param_type != CfgParamType::MultiObjClass || module_classes.is_empty() {
                return options;
            }
            options.resize(33, "0".into());
            let selected: Vec<&str> = value.split(',').map(str::trim).collect();
            options.extend(module_classes.iter().map(|class| {
                let text = ObjectClass::Local(class.id).to_text();
                if selected.contains(&text.as_str()) {
                    "1"
                } else {
                    "0"
                }
                .to_string()
            }));
            options
        };

        // Where each step is among the pipeline's sections - only the
        // pipeline's own steps have sections (not an opened module's, nor
        // a view from a step inside one).
        let section_rows: Vec<Option<SectionRow>> =
            if open_module.is_none() && viewed_steps.is_none() {
                let project = self.app_state.get_project();
                let folded = self.folded_sections.lock().expect("Poisoned");
                project
                    .pipelines
                    .iter()
                    .find(|p| p.id == pipeline_id)
                    .map(|pipeline| {
                        let places = evanalyzer_app::project::sections::step_sections(pipeline);
                        places
                            .iter()
                            .enumerate()
                            .map(|(i, place)| {
                                let place = (*place)?;
                                let section = &pipeline.sections[place.section];
                                let first_id = *section.steps.first()?;
                                Some(SectionRow {
                                    index: place.section as i32,
                                    first: place.first,
                                    last: places
                                        .get(i + 1)
                                        .copied()
                                        .flatten()
                                        .is_none_or(|next| next.section != place.section),
                                    title: section.title.clone(),
                                    note: section.note.clone(),
                                    count: place.count as i32,
                                    enabled: place.enabled as i32,
                                    folded: folded.contains(&(pipeline_id.0, first_id)),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
        let (
            pipeline_name,
            pipeline_image_source,
            step_data,
            total_steps_count,
            enabled_steps_count,
            total_enabled_across_all,
        ): (String, String, Vec<StepData>, i32, i32, i32) = {
            let project = self.app_state.get_project();
            let measurements = match &open_module {
                Some(key) => evanalyzer_app::modules::module_measurement_choices(&project, key),
                None => evanalyzer_app::modules::measurement_choices(&project),
            };
            let total_enabled_across_all = project
                .pipelines
                .iter()
                .filter(|p| p.enabled)
                .flat_map(|p| p.steps.iter())
                .filter(|s| s.enabled)
                .count() as i32;
            if let Some(pipeline) = project.pipelines.iter().find(|p| p.id == pipeline_id) {
                let name = pipeline.name.clone();
                let image_src = match pipeline.image_source {
                    ImageAddress::Scratchpad => "Scratchpad".to_string(),
                    ImageAddress::Memory(
                        MemoryId::PipelineContext(s) | MemoryId::ProjectCache(s),
                    ) => {
                        format!("Shared[{s}]")
                    }
                    ImageAddress::Memory(MemoryId::ModuleContext(s)) => {
                        format!("Module[{s}]")
                    }
                    ImageAddress::None => "None".to_string(),
                    ImageAddress::Channel(c) => format!("Channel {c}"),
                };
                let open_definition = open_module
                    .as_ref()
                    .and_then(|key| project.modules.iter().find(|d| &d.key == key));
                // An opened module's settings as a use without values of its
                // own runs them: a setting a parameter sets shows the
                // parameter's default.
                let with_defaults = viewed_steps
                    .clone()
                    .or_else(|| open_definition.map(evanalyzer_app::modules::apply_defaults));
                let shown = match &with_defaults {
                    Some(steps) => steps,
                    None => self
                        .shown_steps(&project, pipeline_id.0)
                        .unwrap_or(&pipeline.steps),
                };
                // The role each step runs in: its stripe's colour.
                let roles = step_roles(shown, &project.modules);
                let steps: Vec<StepData> = shown
                    .iter()
                    .enumerate()
                    .map(|(idx, step)| {
                        let (step_problems, notes) = step_marks(
                            &Marks {
                                project: &project,
                                problems: &problems,
                                data: &problem_data,
                                pipeline_id,
                                in_pipeline: open_module.is_none(),
                                open_definition,
                                viewed_from,
                                debug_mode,
                            },
                            step,
                        );
                        match &step.content {
                            StepContent::Command(command) => {
                                let model_card = self.step_model_note(command);
                                StepData {
                                    idx: idx as i32,
                                    id: step.id,
                                    note: step.note.clone(),
                                    name: command.name().to_owned(),
                                    // What a run would refuse (e.g. a module's class
                                    // outside a module), else the settings' summary.
                                    summary: match open_module {
                                        Some(_) => command.to_summary(),
                                        None => {
                                            evanalyzer_app::modules::step_problem(&project, step)
                                                .map(|problem| format!("⚠ {problem}"))
                                                .unwrap_or_else(|| command.to_summary())
                                        }
                                    },
                                    category: step_category(
                                        roles[idx].unwrap_or(*command.category()),
                                    ),
                                    enabled: step.enabled,
                                    parameters: {
                                        let mut parameters =
                                            evanalyzer_app::modules::command_parameters(command);
                                        show_script_classes(command, &mut parameters);
                                        // Measurement settings: the project's
                                        // measurements, by label.
                                        evanalyzer_app::modules::show_measurement_choices(
                                            &mut parameters,
                                            &measurements,
                                        );
                                        // Several categories: the place decides
                                        // what it works on - shown, not set.
                                        if command.categories().len() > 1
                                            && let Some(role) = roles[idx]
                                        {
                                            parameters.push(works_on_parameter(role));
                                        }
                                        parameters
                                    },
                                    exposed: open_definition
                                        .map(|d| {
                                            evanalyzer_app::modules::exposed_settings(d, step.id)
                                        })
                                        .unwrap_or_default(),
                                    update_version: String::new(),
                                    help: command_help(command.name()),
                                    problems: step_problems,
                                    notes,
                                    model_card,
                                }
                            }
                            // The module's name and parameters - each shown with the
                            // control of the inner setting it's bound to.
                            StepContent::Module(module) => {
                                let (summary, parameters) =
                                    match evanalyzer_app::modules::module_parameters(
                                        module,
                                        &project.modules,
                                    ) {
                                        Ok(parameters) => (
                                            evanalyzer_app::modules::step_problem(&project, step)
                                                .map(|problem| format!("⚠ {problem}"))
                                                .unwrap_or_else(|| "Module".to_string()),
                                            parameters,
                                        ),
                                        Err(e) => (format!("⚠ {e}"), Vec::new()),
                                    };
                                StepData {
                                    idx: idx as i32,
                                    id: step.id,
                                    note: step.note.clone(),
                                    name: project
                                        .modules
                                        .iter()
                                        .find(|d| d.key == module.key)
                                        .map_or_else(
                                            || module.key.clone(),
                                            |d| d.meta.name.clone(),
                                        ),
                                    summary,
                                    category: StepCategory::Module,
                                    enabled: step.enabled,
                                    parameters,
                                    // Inside an opened module: its parameters
                                    // that are the opened one's.
                                    exposed: open_definition
                                        .map(|d| {
                                            evanalyzer_app::modules::exposed_settings(d, step.id)
                                        })
                                        .unwrap_or_default(),
                                    update_version: project
                                        .modules
                                        .iter()
                                        .find(|d| d.key == module.key)
                                        .and_then(|d| {
                                            evanalyzer_app::modules::update_available(
                                                d,
                                                &self.module_library.lock().expect("Poisoned"),
                                            )
                                        })
                                        .map(|(_, version)| version.to_string())
                                        .unwrap_or_default(),
                                    help: project
                                        .modules
                                        .iter()
                                        .find(|d| d.key == module.key)
                                        .map(|d| {
                                            join_help(
                                                &d.meta.short_description,
                                                &d.meta.description,
                                            )
                                        })
                                        .unwrap_or_default(),
                                    problems: step_problems,
                                    notes,
                                    model_card: None,
                                }
                            }
                        }
                    })
                    .collect();
                let total = steps.len() as i32;
                let enabled = steps.iter().filter(|s| s.enabled).count() as i32;
                (
                    name,
                    image_src,
                    steps,
                    total,
                    enabled,
                    total_enabled_across_all,
                )
            } else {
                warn!(
                    "sync_steps_of_selected_pipeline_to_slint: pipeline {:?} not found",
                    pipeline_id
                );
                (
                    String::new(),
                    String::new(),
                    vec![],
                    0,
                    0,
                    total_enabled_across_all,
                )
            }
        };
        let pid = pipeline_id.0 as i32;
        // Where new steps go in them.
        let insert_after = {
            let project = self.app_state.get_project();
            self.cursor_after(&project, pipeline_id.0)
        };
        // Model files are read through the backend (the server's, remotely).
        let backend = self.app_state.backend();

        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<PipelinesPanelState>();

                // Keyed by the step's id, not its position: a step inserted
                // or removed above must not move the state to another card.
                let expanded_by_id: std::collections::HashMap<SharedString, bool> =
                    if !reset_expanded {
                        let current = state.get_active_commands();
                        (0..current.row_count())
                            .filter_map(|i| {
                                current.row_data(i).map(|cmd| (cmd.step_id, cmd.expanded))
                            })
                            .collect()
                    } else {
                        std::collections::HashMap::new()
                    };
                // Same for each step's expanded advanced section.
                let show_advanced_by_id: std::collections::HashMap<SharedString, bool> = {
                    let current = state.get_active_commands();
                    (0..current.row_count())
                        .filter_map(|i| {
                            current
                                .row_data(i)
                                .map(|cmd| (cmd.step_id, cmd.show_advanced))
                        })
                        .collect()
                };
                let always_show_advanced = state.get_always_show_advanced();

                let mut tuned: Vec<TunedSetting> = Vec::new();
                let commands: Vec<SlintPipelineCommand> = step_data
                    .into_iter()
                    .map(|d| {
                        let is_pixel_classifier = d.name.as_str() == PIXEL_CLASSIFIER_COMMAND_NAME;
                        let is_ai_object_classifier =
                            d.name.as_str() == AI_OBJECT_CLASSIFIER_COMMAND_NAME;
                        // Model class id -> the model's own display name (in the
                        // model's declared order), for relabeling
                        // `segmentation_mapping`'s `model_class`/`object_class`
                        // leaves below (best-effort: empty if the model hasn't been
                        // set or fails to load - those rows just keep their raw
                        // numeric label in that case). Order matters here: it's what
                        // the relabeled dropdown's full option list is built from
                        // below, and a `HashMap`-only version would shuffle it.
                        let model_class_name_list: Vec<(u32, String)> = if is_pixel_classifier {
                            d.parameters
                                .iter()
                                .find(|p| p.name == "model_path")
                                .and_then(|p| {
                                    load_pixel_classifier_class_labels(
                                        backend.files(),
                                        Path::new(&p.value),
                                    )
                                })
                                .map(|labels| {
                                    labels
                                        .into_iter()
                                        .map(|l| (l.class.as_u32(), l.name))
                                        .collect()
                                })
                                .unwrap_or_default()
                        } else if is_ai_object_classifier {
                            d.parameters
                                .iter()
                                .find(|p| p.name == "model_path")
                                .and_then(|p| {
                                    load_ai_object_classifier_class_labels(
                                        backend.files(),
                                        Path::new(&p.value),
                                    )
                                })
                                .map(|labels| {
                                    labels
                                        .into_iter()
                                        .filter_map(|l| l.class.to_u32().map(|id| (id, l.name)))
                                        .collect()
                                })
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        let model_class_names: std::collections::HashMap<u32, String> =
                            model_class_name_list.iter().cloned().collect();
                        let model_class_name_options: Vec<String> = model_class_name_list
                            .iter()
                            .map(|(_, name)| name.clone())
                            .collect();

                        let step_id = step_id_text(d.id);
                        let step_show_advanced =
                            show_advanced_by_id.get(&step_id).copied().unwrap_or(false);
                        let show_advanced = always_show_advanced || step_show_advanced;
                        let (advanced_count, advanced_changed) = advanced_stats(&d.parameters);
                        let options_in = advanced_options_in(&d.parameters);
                        let exposed = d.exposed.clone();
                        let notes = d.notes.clone();
                        let model_card = d.model_card.clone();
                        // The pinned settings, advanced ones too: for the Tuning panel.
                        let pinned_defs: Vec<ParameterDef> = d
                            .parameters
                            .iter()
                            .filter(|p| {
                                pins.contains(&(pid as u32, step_id.to_string(), p.name.clone()))
                            })
                            .cloned()
                            .collect();
                        // Pinned settings of list entries: "thresholds.0.min".
                        let pinned_leaves: Vec<CommandParameter> = d
                            .parameters
                            .iter()
                            .flat_map(|p| {
                                p.groups.iter().enumerate().flat_map(move |(entry, group)| {
                                    group.iter().map(move |lp| (p, entry, lp))
                                })
                            })
                            .filter(|(p, entry, lp)| {
                                pins.contains(&(
                                    pid as u32,
                                    step_id.to_string(),
                                    format!("{}.{entry}.{}", p.name, lp.name),
                                ))
                            })
                            .map(|(p, entry, lp)| CommandParameter {
                                name: format!("{}.{entry}.{}", p.name, lp.name).into(),
                                display_name: format!(
                                    "{} #{} · {}",
                                    p.display_name,
                                    entry + 1,
                                    lp.display_name
                                )
                                .into(),
                                description: lp.description.clone().into(),
                                value: lp.value.clone().into(),
                                param_type: map_cfg_param_type(lp.param_type.clone()),
                                options: ModelRc::new(VecModel::from(
                                    with_module_flags(
                                        &lp.param_type,
                                        &lp.value,
                                        lp.options.clone(),
                                    )
                                    .into_iter()
                                    .map(SharedString::from)
                                    .collect::<Vec<_>>(),
                                )),
                                min: lp.min,
                                max: lp.max,
                                step: lp.step,
                                pinned: true,
                                ..Default::default()
                            })
                            .collect();
                        let hsv = color_filter_range(&d.name, &d.parameters);
                        let (advanced_defs, basic_defs): (Vec<ParameterDef>, Vec<ParameterDef>) =
                            filter_for_display(d.parameters, show_advanced)
                                .into_iter()
                                // An advanced setting with a problem stays
                                // in view: the problem is shown at it.
                                .partition(|p| {
                                    let inside = format!("{}.", p.name);
                                    p.advanced
                                        && !notes.iter().any(|(name, note)| {
                                            !note.problem.is_empty()
                                                && (*name == p.name || name.starts_with(&inside))
                                        })
                                });

                        let convert = |p: ParameterDef| -> CommandParameter {
                            let p_name = p.name.clone();
                            let group_items: Vec<GroupItem> = p
                                .groups
                                .into_iter()
                                .enumerate()
                                .map(|(entry, group)| GroupItem {
                                    fields: ModelRc::new(VecModel::from(
                                        group
                                            .into_iter()
                                            .map(|lp| {
                                                let leaf_exposed = exposed.contains(&format!(
                                                    "{p_name}.{entry}.{}",
                                                    lp.name
                                                ));
                                                let relabeled = p_name == "segmentation_mapping"
                                                    && ((is_pixel_classifier
                                                        && lp.name == "model_class")
                                                        || (is_ai_object_classifier
                                                            && lp.name == "object_class"));
                                                let model_name = relabeled
                                                    .then(|| lp.value.parse::<u32>().ok())
                                                    .flatten()
                                                    .and_then(|id| model_class_names.get(&id));
                                                // The model's predicted class is fixed by the
                                                // model file (one row per model class, see
                                                // `reconcile_*_mapping`), not something to
                                                // reassign by hand - `ParamType.obj-class` would
                                                // let the user pick, but its widget always
                                                // renders the *project's* class list regardless
                                                // of what label/value we set here.
                                                // `ParamType.dropdown` is the one fully generic
                                                // combo box (its options/value are just plain
                                                // strings we control), so route through that
                                                // instead: show every class the model declares
                                                // (for context - `apply_param_change` only
                                                // accepts a numeric id back, so picking a
                                                // different one is a harmless no-op), with this
                                                // row's own class preselected.
                                                let (param_type, value, options) = match model_name
                                                {
                                                    Some(name) => (
                                                        ParamType::Dropdown,
                                                        name.clone(),
                                                        model_class_name_options.clone(),
                                                    ),
                                                    None => (
                                                        map_cfg_param_type(lp.param_type.clone()),
                                                        lp.value.clone(),
                                                        with_module_flags(
                                                            &lp.param_type,
                                                            &lp.value,
                                                            lp.options.clone(),
                                                        ),
                                                    ),
                                                };
                                                LeafParam {
                                                    pinned: pins.contains(&(
                                                        pid as u32,
                                                        step_id.to_string(),
                                                        format!("{p_name}.{entry}.{}", lp.name),
                                                    )),
                                                    exposed: leaf_exposed,
                                                    name: lp.name.into(),
                                                    display_name: lp.display_name.into(),
                                                    description: lp.description.into(),
                                                    value: value.into(),
                                                    param_type,
                                                    options: ModelRc::new(VecModel::from(
                                                        options
                                                            .into_iter()
                                                            .map(SharedString::from)
                                                            .collect::<Vec<_>>(),
                                                    )),
                                                    min: lp.min,
                                                    max: lp.max,
                                                    step: lp.step,
                                                }
                                            })
                                            .collect::<Vec<_>>(),
                                    )),
                                })
                                .collect();
                            let has_model_info = (is_pixel_classifier || is_ai_object_classifier)
                                && p_name == "model_path"
                                && !p.value.is_empty();
                            let note = notes.get(&p_name).cloned().unwrap_or_default();
                            CommandParameter {
                                wiring: note.wiring.into(),
                                problem: note.problem.into(),
                                problem_error: note.error,
                                name: p.name.into(),
                                display_name: p.display_name.into(),
                                description: p.description.into(),
                                value: p.value.clone().into(),
                                param_type: map_cfg_param_type(p.param_type.clone()),
                                options: ModelRc::new(VecModel::from(
                                    with_module_flags(&p.param_type, &p.value, p.options)
                                        .into_iter()
                                        .map(SharedString::from)
                                        .collect::<Vec<_>>(),
                                )),
                                min: p.min,
                                max: p.max,
                                step: p.step,
                                exposed: exposed.contains(&p_name),
                                group_items: ModelRc::new(VecModel::from(group_items)),
                                has_model_info,
                                model_card: match &model_card {
                                    Some(note) if p_name == "model_path" => model_file_card(note),
                                    _ => ModelFileCard::default(),
                                },
                                section_header: SharedString::new(),
                                section: SharedString::new(),
                                short_description: SharedString::new(),
                                more_help: false,
                                pinned: pins.contains(&(
                                    pid as u32,
                                    step_id.to_string(),
                                    p_name.clone(),
                                )),
                            }
                        };
                        let in_sections = |defs: Vec<ParameterDef>| -> Vec<CommandParameter> {
                            let defs = order_by_section(defs);
                            let sections = section_headers(&defs);
                            defs.into_iter()
                                .zip(sections)
                                .map(|(p, section)| CommandParameter {
                                    section_header: section.into(),
                                    section: p.section.clone().into(),
                                    short_description: short_description(&p.description).into(),
                                    more_help: p
                                        .description
                                        .split("\n\n")
                                        .filter(|paragraph| !paragraph.trim().is_empty())
                                        .count()
                                        > 1,
                                    ..convert(p)
                                })
                                .collect()
                        };
                        let sections: Vec<SharedString> = order_by_section(basic_defs.clone())
                            .iter()
                            .map(|p| SharedString::from(p.section.as_str()))
                            .fold(Vec::new(), |mut sections, section| {
                                if sections.last() != Some(&section) {
                                    sections.push(section);
                                }
                                sections
                            });
                        let params = in_sections(basic_defs);
                        // The Tuning dock's "Find a setting": by the setting's
                        // or the step's name.
                        let query = state.get_tuning_query().to_lowercase();
                        let mut step_pinned = false;
                        for param in pinned_defs.into_iter().map(convert).chain(pinned_leaves) {
                            step_pinned = true;
                            if !query.is_empty()
                                && !param.display_name.to_lowercase().contains(&query)
                                && !d.name.to_lowercase().contains(&query)
                            {
                                continue;
                            }
                            tuned.push(TunedSetting {
                                step: d.idx,
                                step_id: step_id.clone(),
                                step_name: d.name.clone().into(),
                                category: d.category,
                                param,
                            });
                        }
                        let advanced_params = if show_advanced {
                            in_sections(advanced_defs)
                        } else {
                            Vec::new()
                        };
                        let (section_views, card_tables) = {
                            card_layout(
                                &params,
                                |section| {
                                    open_sections.contains(&(
                                        pid as u32,
                                        step_id.to_string(),
                                        section.to_string(),
                                    ))
                                },
                                &value_names,
                            )
                        };
                        SlintPipelineCommand {
                            section_views: ModelRc::new(VecModel::from(section_views)),
                            card_tables: ModelRc::new(VecModel::from(card_tables)),
                            id: d.idx,
                            step_id: step_id.clone(),
                            name: d.name.into(),
                            category: d.category,
                            summary: d.summary.into(),
                            enabled: d.enabled,
                            expanded: expanded_by_id.get(&step_id).copied().unwrap_or(false),
                            parameters: ModelRc::new(VecModel::from(params)),
                            advanced_parameters: ModelRc::new(VecModel::from(advanced_params)),
                            show_advanced: step_show_advanced,
                            advanced_count: advanced_count as i32,
                            advanced_options_in: options_in.into(),
                            advanced_changed: advanced_changed as i32,
                            update_version: d.update_version.into(),
                            help: d.help.into(),
                            sections: ModelRc::new(VecModel::from(sections)),
                            pinned: step_pinned,
                            hsv: ModelRc::new(VecModel::from(hsv)),
                            problem_errors: d.problems.iter().filter(|p| p.error).count() as i32,
                            problems: ModelRc::new(VecModel::from(
                                d.problems.into_iter().map(problem_item).collect::<Vec<_>>(),
                            )),
                            model_problem: model_file_card_problem(model_card.as_ref()),
                            ai_mark: ai_marks.get(&d.id).copied().unwrap_or(0),
                            note_line: note_line(&d.note).into(),
                            note: d.note.into(),
                            ..section_fields(section_rows.get(d.idx as usize).cloned().flatten())
                        }
                    })
                    .collect();
                state.set_active_pipeline_name(pipeline_name.into());
                state.set_open_module_name(open_module_name.into());
                ui.global::<ModuleClassesState>()
                    .set_classes(ModelRc::new(VecModel::from(
                        module_class_items
                            .iter()
                            .map(|class| ClassItemData {
                                id: class.id as i32,
                                name: class.name.clone().into(),
                                color: crate::helper::color_generators::color_from_hex(class.color),
                                visible: true,
                                count: 0,
                                // A module's own classes end with it anyway.
                                intermediate: false,
                            })
                            .collect::<Vec<_>>(),
                    )));
                state.set_open_module_problem(open_module_problem.into());
                state.set_open_module_values(open_module_values.into());
                state.set_project_problem_errors(
                    problem_data.iter().filter(|p| p.error).count() as i32
                );
                state.set_project_problems(ModelRc::new(VecModel::from(
                    problem_data
                        .into_iter()
                        .map(problem_item)
                        .collect::<Vec<_>>(),
                )));
                state.set_open_module_read_only(read_only);
                set_breakpoint_marks(&state, breakpoint_marks);
                state.set_active_pipeline_image_source(pipeline_image_source.into());
                // In place where the steps are the same: a field being
                // edited keeps the focus (see `step_model_patch`).
                state.set_active_commands(crate::editor::step_model_patch::commands(
                    &state.get_active_commands(),
                    commands,
                ));
                state.set_tuned_settings(crate::editor::step_model_patch::tuned(
                    &state.get_tuned_settings(),
                    tuned,
                ));
                state.set_insert_after(insert_after);
                follow_cursor(&ui, pid, insert_after, total_steps_count);

                // Keep the pipeline tab's step counts in sync
                let pipelines = state.get_pipelines();
                for i in 0..pipelines.row_count() {
                    if let Some(mut p) = pipelines.row_data(i)
                        && p.id == pid
                    {
                        p.total_step_count = total_steps_count;
                        p.enabled_step_count = enabled_steps_count;
                        pipelines.set_row_data(i, p);
                        break;
                    }
                }
                state.set_total_enabled_steps(total_enabled_across_all);
            }
        }) {
            warn!("Failed to sync steps to Slint: {}", e);
        }
    }
}

/// What values are called in a collapsed section's summary: the images'
/// channel names (by channel), the classes' names (by `ObjectClass::to_text`).
struct ValueNames {
    channels: Vec<String>,
    classes: std::collections::HashMap<String, String>,
}

/// Setting `p`'s value as a collapsed section's summary shows it: a
/// channel or class by its name, a number as it is.
fn value_summary(p: &CommandParameter, names: &ValueNames) -> String {
    let value = p.value.as_str();
    let class = |v: &str| {
        names
            .classes
            .get(v)
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| match v {
                "-1" => "no class".into(),
                "0" => "background".into(),
                v => format!("class {v}"),
            })
    };
    match p.param_type {
        ParamType::ImageChannel => value
            .parse::<usize>()
            .ok()
            .and_then(|i| names.channels.get(i))
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("channel {value}")),
        ParamType::ObjClass => class(value),
        ParamType::MultiObjClass => value
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(class)
            .collect::<Vec<_>>()
            .join(", "),
        ParamType::SegClass => format!("seg. {value}"),
        ParamType::Toggle => format!(
            "{} {}",
            p.display_name,
            if value == "true" { "on" } else { "off" }
        ),
        ParamType::Group => format!("{} entries", p.group_items.row_count()),
        ParamType::Script | ParamType::Label => String::new(),
        _ => value.to_string(),
    }
}

/// Writes setting `changed`'s value (and options, a class list's flags)
/// into the copies `card`'s sections and tables show (see `card_layout`).
/// The options of `def` to patch into its row when only its value changed:
/// `Some` for settings whose options encode the value itself - an image
/// address's `[kind, number]`, which its picker shows instead of the value.
/// Without them the picker would keep showing the old kind (e.g. "Channel"
/// after picking "Memory") and its number box would write the old kind back.
fn options_following_value(def: &ParameterDef) -> Option<Vec<String>> {
    (def.param_type == CfgParamType::ImageAddress).then(|| def.options.clone())
}

fn string_model(items: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items.iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

fn patch_card_copies(card: &SlintPipelineCommand, changed: &CommandParameter) {
    let patch = |list: ModelRc<CommandParameter>| {
        for k in 0..list.row_count() {
            if let Some(mut copy) = list.row_data(k)
                && copy.name == changed.name
            {
                copy.value = changed.value.clone();
                copy.options = changed.options.clone();
                list.set_row_data(k, copy);
            }
        }
    };
    for view in card.section_views.iter() {
        patch(view.params);
    }
    for table in card.card_tables.iter() {
        for row in table.rows.iter() {
            patch(row.cells);
        }
    }
}

/// The Tuning panel's copy of the setting `name` of the step at `step`
/// takes `value` (a list entry's setting: "thresholds.0.min").
fn patch_tuned_value(state: &PipelinesPanelState<'_>, step: i32, name: &str, value: &str) {
    let tuned = state.get_tuned_settings();
    for k in 0..tuned.row_count() {
        if let Some(mut pin) = tuned.row_data(k)
            && pin.step == step
            && pin.param.name == name
        {
            pin.param.value = value.into();
            tuned.set_row_data(k, pin);
        }
    }
}

/// The Tuning panel's copy of the changed setting of the step at `step`
/// takes the new value too.
fn patch_tuned_copy(state: &PipelinesPanelState<'_>, step: i32, changed: &CommandParameter) {
    let tuned = state.get_tuned_settings();
    for k in 0..tuned.row_count() {
        if let Some(mut pin) = tuned.row_data(k)
            && pin.step == step
            && pin.param.name == changed.name
        {
            pin.param.value = changed.value.clone();
            pin.param.options = changed.options.clone();
            tuned.set_row_data(k, pin);
        }
    }
}

/// What a check found among `list`: 0 nothing, 1 a warning, 2 an error.
fn problem_level<'a>(list: impl IntoIterator<Item = &'a CommandParameter>) -> i32 {
    list.into_iter()
        .map(|p| match (p.problem.is_empty(), p.problem_error) {
            (true, _) => 0,
            (false, false) => 1,
            (false, true) => 2,
        })
        .max()
        .unwrap_or(0)
}

/// Brings the problem marks of `card`'s sections and tables in line with
/// their settings' (after these were patched).
fn refresh_section_problems(card: &SlintPipelineCommand) {
    for i in 0..card.section_views.row_count() {
        if let Some(mut view) = card.section_views.row_data(i) {
            let level = problem_level(&view.params.iter().collect::<Vec<_>>());
            if view.problem != level {
                view.problem = level;
                card.section_views.set_row_data(i, view);
            }
        }
    }
    for t in 0..card.card_tables.row_count() {
        let Some(mut table) = card.card_tables.row_data(t) else {
            continue;
        };
        let mut problems: Vec<SharedString> = Vec::new();
        let mut error = false;
        for r in 0..table.rows.row_count() {
            let Some(mut row) = table.rows.row_data(r) else {
                continue;
            };
            let cells: Vec<CommandParameter> = row.cells.iter().collect();
            for cell in &cells {
                if !cell.problem.is_empty() && !problems.contains(&cell.problem) {
                    problems.push(cell.problem.clone());
                }
                error |= cell.problem_error;
            }
            let level = problem_level(&cells);
            if row.problem != level {
                row.problem = level;
                table.rows.set_row_data(r, row);
            }
        }
        let now: Vec<SharedString> = table.problems.iter().collect();
        if now != problems || table.problem_error != error {
            table.problems = ModelRc::new(VecModel::from(problems));
            table.problem_error = error;
            card.card_tables.set_row_data(t, table);
        }
    }
}

/// How a card shows `params` (in section order): those without a section
/// as rows, always; a section collapses to its values on one line,
/// open (`is_open`) it shows its settings; sections with the same settings
/// (at least two, each up to 4 simple ones) are a table instead: a row per
/// section, a column per setting.
fn card_layout(
    params: &[CommandParameter],
    is_open: impl Fn(&str) -> bool,
    names: &ValueNames,
) -> (Vec<SectionView>, Vec<CardTable>) {
    let mut groups: Vec<(SharedString, Vec<CommandParameter>)> = Vec::new();
    for p in params {
        match groups.last_mut() {
            Some((name, list)) if *name == p.section => list.push(p.clone()),
            _ => groups.push((p.section.clone(), vec![p.clone()])),
        }
    }
    if groups.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let in_a_cell = |p: &CommandParameter| {
        matches!(
            p.param_type,
            ParamType::Number
                | ParamType::Text
                | ParamType::Spinner
                | ParamType::Dropdown
                | ParamType::Toggle
                | ParamType::ObjClass
                | ParamType::SegClass
                | ParamType::ImageChannel
                | ParamType::PixelUnits
                | ParamType::SizeUnits
        )
    };
    // A section's settings, if a table can show them: (label, type) each.
    let signature = |list: &[CommandParameter]| -> Option<Vec<(SharedString, ParamType)>> {
        (list.len() <= 4 && list.iter().all(in_a_cell)).then(|| {
            list.iter()
                .map(|p| (p.display_name.clone(), p.param_type))
                .collect()
        })
    };
    let signatures: Vec<Option<Vec<(SharedString, ParamType)>>> = groups
        .iter()
        .map(|(name, list)| {
            if name.is_empty() {
                None
            } else {
                signature(list)
            }
        })
        .collect();
    let level = |list: &[CommandParameter]| problem_level(list);

    // Which table each section is a row of: (its signature, its sections).
    let mut tables: Vec<(Vec<(SharedString, ParamType)>, Vec<usize>)> = Vec::new();
    let mut table_of: Vec<Option<usize>> = vec![None; groups.len()];
    for (i, signature) in signatures.iter().enumerate() {
        let Some(signature) = signature else {
            continue;
        };
        if signatures
            .iter()
            .filter(|s| s.as_ref() == Some(signature))
            .count()
            < 2
        {
            continue;
        }
        let t = match tables.iter().position(|(s, _)| s == signature) {
            Some(t) => t,
            None => {
                tables.push((signature.clone(), Vec::new()));
                tables.len() - 1
            }
        };
        tables[t].1.push(i);
        table_of[i] = Some(t);
    }

    let views = groups
        .iter()
        .enumerate()
        .map(|(i, (name, list))| SectionView {
            name: name.clone(),
            summary: list
                .iter()
                .map(|p| value_summary(p, names))
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
                .into(),
            open: is_open(name),
            kind: match table_of[i] {
                _ if name.is_empty() => 3,
                Some(t) if tables[t].1[0] == i => 1,
                Some(_) => 2,
                None => 0,
            },
            table: table_of[i].unwrap_or(0) as i32,
            problem: level(list),
            params: ModelRc::new(VecModel::from(list.clone())),
        })
        .collect();
    let tables = tables
        .into_iter()
        .map(|(signature, members)| {
            let cells: Vec<&CommandParameter> =
                members.iter().flat_map(|&i| groups[i].1.iter()).collect();
            let mut problems: Vec<SharedString> = Vec::new();
            for cell in &cells {
                if !cell.problem.is_empty() && !problems.contains(&cell.problem) {
                    problems.push(cell.problem.clone());
                }
            }
            CardTable {
                columns: ModelRc::new(VecModel::from(
                    signature
                        .into_iter()
                        .map(|(label, _)| label)
                        .collect::<Vec<_>>(),
                )),
                rows: ModelRc::new(VecModel::from(
                    members
                        .iter()
                        .map(|&i| CardTableRow {
                            name: groups[i].0.clone(),
                            problem: level(&groups[i].1),
                            cells: ModelRc::new(VecModel::from(groups[i].1.clone())),
                        })
                        .collect::<Vec<_>>(),
                )),
                problem_error: cells.iter().any(|c| c.problem_error),
                problems: ModelRc::new(VecModel::from(problems)),
            }
        })
        .collect();
    (views, tables)
}

/// A problem as the panel shows it - `Send`, so it can cross to the UI thread.
#[derive(Clone, PartialEq)]
struct ProblemData {
    text: String,
    error: bool,
    place: String,
    fix_label: String,
    /// Its number in `PipelinesController::last_problems`.
    index: i32,
}

/// What's shown below a setting: what it's wired to (only in debug mode),
/// and the first problem about it.
#[derive(Clone, Default, PartialEq)]
struct ParamNote {
    wiring: String,
    problem: String,
    error: bool,
}

/// `problems` as the panel shows them.
fn problem_data(
    project: &ProjectSettings,
    problems: &[evanalyzer_app::modules::ModuleProblem],
    debug_mode: bool,
) -> Vec<ProblemData> {
    problems
        .iter()
        .enumerate()
        .filter(|(_, problem)| shown_in_pipelines(problem, debug_mode))
        .map(|(index, problem)| ProblemData {
            text: if debug_mode && !problem.detail.is_empty() {
                format!("{} · in {}", problem.message, problem.detail)
            } else {
                problem.message.clone()
            },
            error: problem.severity == evanalyzer_app::modules::Severity::Error,
            place: problem_place(project, problem),
            fix_label: problem.fix.as_ref().map(|f| f.label()).unwrap_or_default(),
            index: index as i32,
        })
        .collect()
}

/// Whether `problem` shows outside its module - in the panel's list and
/// on the cards: a warning about a module's own definition only in debug
/// mode (who doesn't look into modules can't act on it; a run works).
/// Opened, a module shows all of its own.
fn shown_in_pipelines(problem: &evanalyzer_app::modules::ModuleProblem, debug_mode: bool) -> bool {
    debug_mode
        || problem.step.is_some()
        || problem.severity == evanalyzer_app::modules::Severity::Error
}

/// A model file's card or box, as the file field shows it.
fn model_file_card(note: &model_file::ModelFileNote) -> ModelFileCard {
    match note {
        model_file::ModelFileNote::Fits(card) => ModelFileCard {
            kind: card.kind.into(),
            name: card.name.as_str().into(),
            description: card.description.as_str().into(),
            details: card.details.as_str().into(),
            ..Default::default()
        },
        model_file::ModelFileNote::WrongKind(problem)
        | model_file::ModelFileNote::Unusable(problem) => ModelFileCard {
            problem: model_file_card_problem(Some(note)),
            heading: problem.heading.as_str().into(),
            aside: problem.aside.as_str().into(),
            text: problem.text.as_str().into(),
            ..Default::default()
        },
    }
}

/// 1 a model file of another kind, 2 one that can't be used, else 0.
fn model_file_card_problem(note: Option<&model_file::ModelFileNote>) -> i32 {
    match note {
        Some(model_file::ModelFileNote::WrongKind(_)) => 1,
        Some(model_file::ModelFileNote::Unusable(_)) => 2,
        _ => 0,
    }
}

fn problem_item(p: ProblemData) -> ProblemItem {
    ProblemItem {
        text: p.text.into(),
        error: p.error,
        r#where: p.place.into(),
        fix_label: p.fix_label.into(),
        index: p.index,
    }
}

/// Marks setting `name` with `problem` - the first one about it.
fn mark_note(
    notes: &mut std::collections::HashMap<String, ParamNote>,
    name: &str,
    problem: &evanalyzer_app::modules::ModuleProblem,
) {
    let note = notes.entry(name.to_string()).or_default();
    if note.problem.is_empty() {
        note.problem = problem.message.clone();
        note.error = problem.severity == evanalyzer_app::modules::Severity::Error;
    }
}

/// What [`step_marks`] marks the shown steps from.
struct Marks<'a> {
    project: &'a ProjectSettings,
    problems: &'a [evanalyzer_app::modules::ModuleProblem],
    /// `problems` as the panel shows them.
    data: &'a [ProblemData],
    pipeline_id: PipelineId,
    /// The panel shows the pipeline's steps (no module opened).
    in_pipeline: bool,
    open_definition: Option<&'a ModuleDefinition>,
    /// The pipeline step an opened module is only viewed from.
    viewed_from: Option<(PipelineId, StepId)>,
    /// Show what parameters and settings are wired to.
    debug_mode: bool,
}

/// The problems of shown step `step`, and the notes below its settings:
/// on a module card, the problems about each parameter (at this step,
/// else the module's own) and what it sets; in an opened module,
/// which parameter sets each setting, and the problems about that
/// parameter (a list entry's on its list).
fn step_marks(
    marks: &Marks,
    step: &PipelineStepSettings,
) -> (
    Vec<ProblemData>,
    std::collections::HashMap<String, ParamNote>,
) {
    let at_step = |p: &evanalyzer_app::modules::ModuleProblem| {
        marks.in_pipeline && p.step == Some((marks.pipeline_id, step.id))
    };
    let step_problems: Vec<ProblemData> = marks
        .problems
        .iter()
        .enumerate()
        .filter(|(_, p)| at_step(p))
        .filter_map(|(index, _)| marks.data.iter().find(|d| d.index == index as i32))
        .cloned()
        .collect();
    let mut notes: std::collections::HashMap<String, ParamNote> = std::collections::HashMap::new();
    if let StepContent::Module(instance) = &step.content {
        for problem in marks.problems.iter().filter(|p| {
            at_step(p)
                || (p.step.is_none()
                    && p.module.as_deref() == Some(instance.key.as_str())
                    && (!marks.in_pipeline || shown_in_pipelines(p, marks.debug_mode)))
        }) {
            for key in &problem.parameters {
                mark_note(&mut notes, key.as_str(), problem);
            }
        }
        if marks.debug_mode {
            for (key, text) in
                evanalyzer_app::modules::parameter_wiring(&marks.project.modules, &instance.key)
            {
                if !text.is_empty() {
                    notes.entry(key.0).or_default().wiring = format!("Sets {text}");
                }
            }
        }
    }
    if let Some(definition) = marks.open_definition {
        let about_it: Vec<&evanalyzer_app::modules::ModuleProblem> = marks
            .problems
            .iter()
            .filter(|p| {
                (p.step.is_none() && p.module.as_deref() == Some(definition.key.as_str()))
                    || (marks.viewed_from.is_some() && p.step == marks.viewed_from)
            })
            .collect();
        for (path, _, label) in evanalyzer_app::modules::step_settings(&marks.project.modules, step)
        {
            let top = path.split('.').next().unwrap_or(&path).to_string();
            if marks.debug_mode
                && let Some(wiring) =
                    evanalyzer_app::modules::setting_wiring(definition, step.id, &path)
            {
                let text = if top == path {
                    wiring
                } else {
                    format!("{label}: {wiring}")
                };
                let note = notes.entry(top.clone()).or_default();
                if note.wiring.is_empty() {
                    note.wiring = text;
                } else {
                    note.wiring = format!("{}\n{text}", note.wiring);
                }
            }
            for problem in &about_it {
                let sets_it = definition.parameters.iter().any(|p| {
                    problem.parameters.contains(&p.key)
                        && p.bindings
                            .iter()
                            .any(|b| b.step == step.id && b.param == path)
                });
                if sets_it {
                    mark_note(&mut notes, &top, problem);
                }
            }
        }
    }
    (step_problems, notes)
}

/// Where `problem` is, for the panel's problem list: "Channel1 · #3" (the
/// step's id, as its card shows it), "Channel1" for the pipeline itself,
/// "Module Coloc 3CH" for a module (a word: the diamond glyph isn't in the
/// UI font).
fn problem_place(
    project: &ProjectSettings,
    problem: &evanalyzer_app::modules::ModuleProblem,
) -> String {
    if let Some((pipeline_id, step_id)) = problem.step {
        let name = project
            .pipelines
            .iter()
            .find(|p| p.id == pipeline_id)
            .map_or_else(|| pipeline_id.0.to_string(), |p| p.name.clone());
        return if step_id == StepId::UNASSIGNED {
            format!("{name} · image source")
        } else {
            format!("{name} · #{}", step_id_text(step_id))
        };
    }
    problem
        .module
        .as_ref()
        .map(|key| {
            let name = project
                .modules
                .iter()
                .find(|d| &d.key == key)
                .map_or_else(|| key.clone(), |d| d.meta.name.clone());
            format!("Module {name}")
        })
        .unwrap_or_default()
}

/// The step-card / picker category of a command category.
/// Sets the first of `authors` - adds it if there's none; both texts empty
/// removes it.
fn set_first_author(authors: &mut Vec<AuthorInformation>, name: &str, organization: &str) {
    let (name, organization) = (name.trim(), organization.trim());
    if name.is_empty() && organization.is_empty() {
        if !authors.is_empty() {
            authors.remove(0);
        }
        return;
    }
    let author = AuthorInformation {
        full_name: name.to_string(),
        organization: organization.to_string(),
    };
    match authors.first_mut() {
        Some(first) => *first = author,
        None => authors.push(author),
    }
}

/// A short and a long description as one help text: either alone, or both
/// with a blank line between.
fn join_help(short: &str, long: &str) -> String {
    [short.trim(), long.trim()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The help text of the command named `name` (as `PipelineCommand::name`):
/// its summary and description from the command list.
fn command_help(name: &str) -> String {
    all_command_meta()
        .iter()
        .find(|meta| meta.name == name)
        .map(|meta| join_help(meta.summary, meta.description))
        .unwrap_or_default()
}

fn step_category(category: CommandCategory) -> StepCategory {
    match category {
        CommandCategory::Preprocess => StepCategory::Preprocess,
        CommandCategory::Segment => StepCategory::Segment,
        CommandCategory::InstanceSegmentation => StepCategory::InstanceSegmentation,
        CommandCategory::Extract => StepCategory::Extract,
        CommandCategory::Object => StepCategory::Object,
        CommandCategory::Measure => StepCategory::Measure,
        CommandCategory::Dataset => StepCategory::Dataset,
        CommandCategory::Utility => StepCategory::Utility,
    }
}

/// What a command of several categories (Morphological) works on at its
/// place: a read-only line where its "Use Grayscale" switch was - the role
/// the place gives it decides (see `step_roles`).
fn works_on_parameter(role: CommandCategory) -> ParameterDef {
    let mask = role == CommandCategory::InstanceSegmentation;
    ParameterDef {
        name: "works_on".into(),
        display_name: "Works on".into(),
        description: "Set by the step's place: after a segmentation (e.g. a \
                      Threshold) the segmentation mask, else the image. Move \
                      the step to change it."
            .into(),
        value: if mask { "Segmentation mask" } else { "Image" }.into(),
        param_type: CfgParamType::Label,
        options: Vec::new(),
        min: 0.0,
        max: 0.0,
        step: 1.0,
        groups: Vec::new(),
        default_value: String::new(),
        advanced: false,
        option_advanced: Vec::new(),
        option_keys: &[],
        unit_of: &[],
        section: String::new(),
    }
}

/// The picker section `m` is listed in - `None`: not listed. A utility is
/// always listed, under Utility. With no chip on (`any_active` false) a
/// command is listed under its home; else under its home if that chip is
/// on, or else under the first of its further categories whose chip is on -
/// once, whatever the number of chips on.
fn picker_section(
    m: &CommandMeta,
    any_active: bool,
    chip_on: impl Fn(CommandCategory) -> bool,
) -> Option<CommandCategory> {
    if m.category == CommandCategory::Utility || !any_active || chip_on(m.category) {
        return Some(m.category);
    }
    m.categories.iter().copied().find(|c| chip_on(*c))
}

/// The picker sections (by `display_order`) of the commands of `metas`,
/// see [`picker_section`].
fn picker_sections<'a>(
    metas: impl IntoIterator<Item = &'a CommandMeta>,
    any_active: bool,
    chip_on: impl Fn(CommandCategory) -> bool,
) -> [Vec<CommandDef>; 8] {
    let mut sections: [Vec<CommandDef>; 8] = Default::default();
    for m in metas {
        if let Some(section) = picker_section(m, any_active, &chip_on) {
            sections[section.display_order() as usize].push(to_command_def_in(m, section));
        }
    }
    sections
}

/// The picker entry of `m` listed under `section`: in that section's colour,
/// naming its home when that is another one ("also Preprocess").
fn to_command_def_in(m: &CommandMeta, section: CommandCategory) -> CommandDef {
    let mut def = to_command_def(m);
    if section != m.category {
        def.category = step_category(section);
        def.also = category_name(m.category).into();
    }
    def
}

pub(crate) fn to_command_def(m: &CommandMeta) -> CommandDef {
    let cat = step_category(m.category);

    CommandDef {
        id: m.id,
        name: m.name.into(),
        summary: m.summary.into(),
        description: m.description.into(),
        category: cat,
        keywords: m.name.to_ascii_lowercase().into(),
        source: "built-in".into(),
        favorite: false,
        recent: false,
        default_params: ModelRc::default(),
        is_module: false,
        authors: ModelRc::default(),
        creation_time: "".into(),
        citations: ModelRc::default(),
        ram: "".into(),
        also: "".into(),
    }
}

/// What `command` (its defaults) takes in RAM on the analysis tiles of an
/// image of `image` (width, height; none shown: a whole slide's tiles) -
/// for the step picker. The numbers the analysis plans with
/// (`evanalyzer_app::memory::command_ram`).
fn command_ram_text(command: &PipelineCommand, image: (i64, i64)) -> String {
    use evanalyzer_app::memory::{MAX_TILE_SIZE, command_ram};
    let side = |v: i64| match v {
        v if v > 0 => (v as usize).min(MAX_TILE_SIZE),
        _ => MAX_TILE_SIZE,
    };
    let (width, height) = (side(image.0), side(image.1));
    let Some(ram) = command_ram(command.clone(), width, height) else {
        return String::new();
    };
    let size = |bytes: u64| match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b => format!("{} MB", (b as f64 / (1u64 << 20) as f64).ceil() as u64),
    };
    let tiles = match image.0 > 0 {
        true => format!("On this image's {width} × {height} tiles"),
        false => format!("On {width} × {height} tiles (a whole slide's)"),
    };
    let mut parts = Vec::new();
    if ram.per_thread_bytes >= 1 << 20 {
        parts.push(format!(
            "{} per analysis thread",
            size(ram.per_thread_bytes)
        ));
    }
    if ram.once_bytes >= 1 << 20 {
        parts.push(format!(
            "{} once for the run (the AI network and its weights; one image at a time)",
            size(ram.once_bytes)
        ));
    }
    match (ram.whole_image, parts.is_empty()) {
        (true, _) => "Runs on the whole image, window by window or object by object: its RAM \
                      doesn't grow with the image's size."
            .into(),
        (false, true) => format!("{tiles}: next to none beyond the analysis' own buffers."),
        (false, false) => format!(
            "{tiles}: {}. More threads run at once where the RAM allows.",
            parts.join(", ")
        ),
    }
}

/// A step's name as lists show it: the command's, or the module's.
/// A step as the card shows it: its id (the card's number) and name -
/// "#2 EV Detection". Tells equal steps apart.
fn step_ref(project: &ProjectSettings, step: &PipelineStepSettings) -> String {
    format!("#{} {}", step.id, step_label(project, step))
}

/// What parameter `key` of module `module` sets first - "#2 EV
/// Detection › Output class".
fn parameter_target(
    project: &ProjectSettings,
    module: &str,
    key: &ModuleParamKey,
) -> Option<String> {
    let definition = project.modules.iter().find(|d| d.key == module)?;
    let binding = definition
        .parameters
        .iter()
        .find(|p| &p.key == key)?
        .bindings
        .first()?;
    let step = definition.steps.iter().find(|s| s.id == binding.step)?;
    let (_, label) = evanalyzer_app::modules::step_setting(&project.modules, step, &binding.param)?;
    Some(format!("{} › {label}", step_ref(project, step)))
}

/// Steps put in by [`PipelinesController::insert_picked`].
struct Inserted {
    /// The first one's index in the shown steps.
    at: usize,
    count: usize,
    /// How many steps are shown now.
    total: usize,
    /// The first one's name.
    label: String,
}

fn step_label(project: &ProjectSettings, step: &PipelineStepSettings) -> String {
    match &step.content {
        StepContent::Command(command) => command.name().to_string(),
        StepContent::Module(instance) => project
            .modules
            .iter()
            .find(|d| d.key == instance.key)
            .map_or_else(|| instance.key.clone(), |d| d.meta.name.clone()),
    }
}

/// Picker ids of modules start here - commands have small positive
/// ids.
const MODULE_PICKER_ID_BASE: i32 = 1_000_000;

/// Picker ids of the module library's modules (not yet in the project).
pub(crate) const LIBRARY_MODULE_PICKER_ID_BASE: i32 = 2_000_000;

/// The picker entry of library module number `idx` (file `path`).
fn library_module_to_command_def(idx: usize, path: &Path, template: &ModuleTemplate) -> CommandDef {
    let definition = &template.module;
    let version = definition
        .meta
        .version
        .map(|v| format!(" · v{v}"))
        .unwrap_or_default();
    let defaults: Vec<DefaultParamPreview> = definition
        .parameters
        .iter()
        .map(|p| DefaultParamPreview {
            name: p.label.clone().into(),
            value: param_value_display(&p.default).into(),
        })
        .collect();
    let authors: Vec<CommandAuthor> = definition
        .meta
        .authors
        .iter()
        .map(|a| CommandAuthor {
            full_name: a.full_name.clone().into(),
            organization: a.organization.clone().into(),
        })
        .collect();
    CommandDef {
        citations: ModelRc::default(),
        ram: "".into(),
        also: "".into(),
        id: LIBRARY_MODULE_PICKER_ID_BASE + idx as i32,
        name: definition.meta.name.clone().into(),
        summary: if definition.meta.short_description.is_empty() {
            "Module from the library".into()
        } else {
            definition.meta.short_description.clone().into()
        },
        description: definition.meta.description.clone().into(),
        category: StepCategory::Module,
        keywords: definition.meta.name.to_ascii_lowercase().into(),
        source: format!(
            "library · {}{version}",
            evanalyzer_app::modules::library_name(path)
        )
        .into(),
        favorite: false,
        recent: false,
        default_params: ModelRc::new(VecModel::from(defaults)),
        is_module: true,
        authors: ModelRc::new(VecModel::from(authors)),
        creation_time: definition
            .meta
            .creation_time
            .format("%Y-%m-%d")
            .to_string()
            .into(),
    }
}

/// A module parameter's value as the picker's detail pane shows it.
fn param_value_display(value: &ParamValue) -> String {
    match value {
        ParamValue::Bool(b) => if *b { "on" } else { "off" }.to_string(),
        ParamValue::Int(i) => i.to_string(),
        ParamValue::Float(f) => f.to_string(),
        ParamValue::Text(t) => t.clone(),
        ParamValue::List(items) => items
            .iter()
            .map(param_value_display)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// The picker entry of the project's module number `idx`: shown with the
/// module colour; its source line names where it lives and the categories of
/// its first and last command (e.g. "this project · Segment → Object").
fn module_to_command_def(
    idx: usize,
    definition: &ModuleDefinition,
    project: &ProjectSettings,
) -> CommandDef {
    let commands: Vec<&PipelineCommand> = definition
        .steps
        .iter()
        .filter_map(|s| s.command())
        .collect();
    let category_name = |c: &&PipelineCommand| category_name(*c.category());
    let flow = match (commands.first(), commands.last()) {
        (Some(first), Some(last)) if commands.len() > 1 => {
            format!(" · {} → {}", category_name(first), category_name(last))
        }
        (Some(only), _) => format!(" · {}", category_name(only)),
        _ => String::new(),
    };
    let uses = evanalyzer_app::modules::module_uses(project, &definition.key);
    let summary = if definition.meta.short_description.is_empty() {
        format!("Module · used {uses}×")
    } else {
        format!("{} · used {uses}×", definition.meta.short_description)
    };
    let defaults: Vec<DefaultParamPreview> = definition
        .parameters
        .iter()
        .map(|p| DefaultParamPreview {
            name: p.label.clone().into(),
            value: param_value_display(&p.default).into(),
        })
        .collect();
    CommandDef {
        citations: ModelRc::default(),
        ram: "".into(),
        also: "".into(),
        id: MODULE_PICKER_ID_BASE + idx as i32,
        name: definition.meta.name.clone().into(),
        summary: summary.into(),
        description: definition.meta.description.clone().into(),
        category: StepCategory::Module,
        keywords: format!(
            "{} {}",
            definition.meta.name.to_ascii_lowercase(),
            definition.key.to_ascii_lowercase()
        )
        .into(),
        source: format!(
            "this project{}{flow}",
            definition
                .meta
                .version
                .map(|v| format!(" · v{v}"))
                .unwrap_or_default()
        )
        .into(),
        favorite: false,
        recent: false,
        default_params: ModelRc::new(VecModel::from(defaults)),
        is_module: true,
        authors: ModelRc::new(VecModel::from(
            definition
                .meta
                .authors
                .iter()
                .map(|a| CommandAuthor {
                    full_name: a.full_name.clone().into(),
                    organization: a.organization.clone().into(),
                })
                .collect::<Vec<_>>(),
        )),
        creation_time: definition
            .meta
            .creation_time
            .format("%Y-%m-%d")
            .to_string()
            .into(),
    }
}

/// A command category's name, as the picker's chips show it.
fn category_name(category: CommandCategory) -> &'static str {
    match category {
        CommandCategory::Preprocess => "Preprocess",
        CommandCategory::Segment => "Segment",
        CommandCategory::InstanceSegmentation => "Instance Seg.",
        CommandCategory::Extract => "Extract",
        CommandCategory::Object => "Object",
        CommandCategory::Measure => "Measure",
        CommandCategory::Dataset => "Dataset",
        CommandCategory::Utility => "Utility",
    }
}

fn map_cfg_param_type(t: CfgParamType) -> ParamType {
    match t {
        CfgParamType::Number => ParamType::Number,
        CfgParamType::Text => ParamType::Text,
        CfgParamType::Dropdown => ParamType::Dropdown,
        CfgParamType::Toggle => ParamType::Toggle,
        CfgParamType::Slider => ParamType::Slider,
        CfgParamType::Spinner => ParamType::Spinner,
        CfgParamType::Group => ParamType::Group,
        CfgParamType::ObjClass => ParamType::ObjClass,
        CfgParamType::SegClass => ParamType::SegClass,
        CfgParamType::MultiObjClass => ParamType::MultiObjClass,
        CfgParamType::MultiSegClass => ParamType::MultiSegClass,
        CfgParamType::PixelUnits => ParamType::PixelUnits,
        CfgParamType::SizeUnits => ParamType::SizeUnits,
        CfgParamType::Label => ParamType::Label,
        CfgParamType::FilePath => ParamType::FilePath,
        CfgParamType::ImageAddress => ParamType::ImageAddress,
        CfgParamType::ImageChannel => ParamType::ImageChannel,
        CfgParamType::Script => ParamType::Script,
        // Shown as a dropdown of the project's measurements (see
        // `show_measurement_choices`) - reached only unconverted.
        CfgParamType::Measurement => ParamType::Dropdown,
    }
}

/// The classes a Script step uses, as texts ("3", "L1"); none for another
/// command.
fn script_classes(command: &PipelineCommand) -> Vec<String> {
    if !matches!(command, PipelineCommand::Script(_)) {
        return Vec::new();
    }
    evanalyzer_app::modules::command_classes(command)
        .into_iter()
        .chain(evanalyzer_app::modules::command_local_classes(command))
        .map(|class| class.to_text())
        .collect()
}

/// Gives a Script step's `source` its classes as options, for its card
/// (`ScriptCard`).
fn show_script_classes(command: &PipelineCommand, parameters: &mut [ParameterDef]) {
    for p in parameters {
        if p.param_type == CfgParamType::Script {
            p.options = script_classes(command);
        }
    }
}

/// Display name `PixelClassifier` commands report via `CommandsMeta`'s
/// `display_name` - used to special-case the `model_path` field's info
/// button and the `segmentation_mapping` row labels, since neither fits the
/// otherwise fully generic, codegen-driven parameter rendering.
const PIXEL_CLASSIFIER_COMMAND_NAME: &str = "AI Pixel Classifier";
const COLOR_FILTER_COMMAND_NAME: &str = "Color Filter";
/// A Color Filter step's settings, in the colour range editor's order.
const COLOR_FILTER_RANGE: [&str; 6] = [
    "range.min_h",
    "range.max_h",
    "range.min_s",
    "range.max_s",
    "range.min_v",
    "range.max_v",
];

/// A Color Filter step's colour range (`COLOR_FILTER_RANGE`'s values) for
/// its editor - empty for any other step.
fn color_filter_range(step_name: &str, parameters: &[ParameterDef]) -> Vec<f32> {
    if step_name != COLOR_FILTER_COMMAND_NAME {
        return Vec::new();
    }
    COLOR_FILTER_RANGE
        .iter()
        .map(|name| {
            parameters
                .iter()
                .find(|p| p.name == *name)
                .and_then(|p| p.value.parse::<f32>().ok())
        })
        .collect::<Option<Vec<f32>>>()
        .unwrap_or_default()
}

/// Display name `AiObjectClassifier` commands report via `CommandsMeta`'s
/// `display_name` - the `AiObjectClassifier` analog of `PIXEL_CLASSIFIER_COMMAND_NAME`.
const AI_OBJECT_CLASSIFIER_COMMAND_NAME: &str = "AI Object Classifier";

/// Loads `model_path` and returns the classes it declares, or `None` if the
/// path is empty, unreadable, or not a pixel classifier model. Swallowing
/// the error here is deliberate: callers use this for best-effort UI
/// affordances (row labels, info button availability), not validation - the
/// pipeline step's own `execute()` is what surfaces a real error.
fn load_pixel_classifier_class_labels(
    files: &dyn FileSystem,
    model_path: &Path,
) -> Option<Vec<PixelClassLabel>> {
    if model_path.as_os_str().is_empty() {
        return None;
    }
    let settings = load_classifier_settings(files, model_path).ok()?;
    let AiLearningClassifierSettings::Pixel { class_labels, .. } = settings.classifier else {
        return None;
    };
    Some(class_labels)
}

/// After `model_path` changes on a `PixelClassifier` step, resizes
/// `segmentation_mapping` to exactly one entry per class the newly loaded
/// model declares - the model's classes are a closed set fixed by the file,
/// not something to freely add/remove rows for by hand. Existing
/// `segmentation_class` choices are preserved wherever the same model class is
/// still present; new entries (or a load failure, which clears the list -
/// there's nothing to map without a readable model) default to
/// `SegmentationClass::BACKGROUND`.
fn reconcile_pixel_classifier_mapping(
    files: &dyn FileSystem,
    settings: &mut PixelClassifierSettings,
) {
    let Some(class_labels) = load_pixel_classifier_class_labels(files, &settings.model_path) else {
        settings.segmentation_mapping.clear();
        return;
    };
    let old = std::mem::take(&mut settings.segmentation_mapping);
    settings.segmentation_mapping = class_labels
        .iter()
        .map(|label| {
            let segmentation_class = old
                .iter()
                .find(|m| m.model_class == label.class)
                .map(|m| m.segmentation_class)
                .unwrap_or(SegmentationClass::BACKGROUND);
            SegmentationMappingSettings {
                model_class: label.class,
                segmentation_class,
            }
        })
        .collect();
}

/// Loads `model_path` and returns the classes it declares, or `None` if the
/// path is empty, unreadable, or not an object classifier model - the
/// `AiObjectClassifier` analog of `load_pixel_classifier_class_labels`.
fn load_ai_object_classifier_class_labels(
    files: &dyn FileSystem,
    model_path: &Path,
) -> Option<Vec<ObjectClassLabel>> {
    if model_path.as_os_str().is_empty() {
        return None;
    }
    let settings = load_classifier_settings(files, model_path).ok()?;
    let AiLearningClassifierSettings::Object { class_labels, .. } = settings.classifier else {
        return None;
    };
    Some(class_labels)
}

/// After `model_path` changes on an `AiObjectClassifier` step, resizes
/// `segmentation_mapping` to exactly one entry per class the newly loaded
/// model declares - the `AiObjectClassifier` analog of
/// `reconcile_pixel_classifier_mapping`. Existing `output_class` choices are
/// preserved wherever the same model class is still present; new entries (or
/// a load failure) default to `ObjectClass::Unset` - unlike the pixel
/// classifier's `SegmentationClass::BACKGROUND` default, `Unset` here is a
/// deliberate "not mapped yet" that `AiObjectClassifier::execute` treats the
/// same as no entry at all, rather than a value that gets written out.
fn reconcile_ai_object_classifier_mapping(
    files: &dyn FileSystem,
    settings: &mut AiObjectClassifierSettings,
) {
    let Some(class_labels) = load_ai_object_classifier_class_labels(files, &settings.model_path)
    else {
        settings.segmentation_mapping.clear();
        return;
    };
    let old = std::mem::take(&mut settings.segmentation_mapping);
    settings.segmentation_mapping = class_labels
        .iter()
        .map(|label| {
            let output_class = old
                .iter()
                .find(|m| m.object_class == label.class)
                .map(|m| m.output_class)
                .unwrap_or(ObjectClass::Unset);
            ClassificationMappingSettings {
                object_class: label.class,
                output_class,
            }
        })
        .collect();
}

/// Formats a saved model's metadata + declared classes for the
/// PixelClassifier/AiObjectClassifier step's info dialog.
fn format_classifier_model_info(settings: &AiLearningSettings) -> String {
    let meta = &settings.meta;
    let mut out = format!("{}\n", meta.name);
    if !meta.short_description.is_empty() {
        out.push_str(&format!("{}\n", meta.short_description));
    }
    if !meta.description.is_empty() {
        out.push_str(&format!("\n{}\n", meta.description));
    }
    if !meta.authors.is_empty() {
        out.push_str(&format!(
            "\nAuthor: {}\n",
            meta.authors
                .clone()
                .into_iter()
                .map(|x| x.full_name)
                .collect::<Vec<String>>()
                .join(", ")
        ));
    }
    match &settings.classifier {
        AiLearningClassifierSettings::Pixel {
            input_color,
            class_labels,
            ..
        } => {
            let trained_on = match input_color {
                PixelInputColor::Gray => "greyscale images",
                PixelInputColor::Rgb => "colour images (RGB)",
            };
            out.push_str(&format!("\nTrained on: {trained_on}\n"));
            out.push_str("\nClasses:\n");
            for label in class_labels {
                out.push_str(&format!(
                    "  - {} (id {})\n",
                    label.name,
                    label.class.as_u32()
                ));
            }
        }
        AiLearningClassifierSettings::Object { class_labels, .. } => {
            out.push_str("\nClasses:\n");
            for label in class_labels {
                let id = label
                    .class
                    .to_u32()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unset".to_string());
                out.push_str(&format!("  - {} (id {id})\n", label.name));
            }
        }
    }
    out
}

/// What a step's "Advanced settings" row stands for: how many advanced items
/// there are - advanced settings (also inside list entries) and advanced
/// dropdown options, so the row appears even when a step's only advanced item
/// is an option - and how many advanced settings differ from their default.
/// (A selected advanced option isn't "changed": it stays visible anyway.)
/// The names of the basic settings whose dropdowns have advanced options,
/// e.g. "Partners" - where the advanced section's extra choices appear.
fn advanced_options_in(params: &[ParameterDef]) -> String {
    params
        .iter()
        .filter(|p| !p.advanced && p.option_advanced.iter().any(|&advanced| advanced))
        .map(|p| p.display_name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn advanced_stats(params: &[ParameterDef]) -> (usize, usize) {
    let mut count = 0;
    let mut changed = 0;
    for p in params {
        count += p
            .option_advanced
            .iter()
            .filter(|&&advanced| advanced)
            .count();
        if p.advanced {
            count += 1;
            if !p.default_value.is_empty() && p.value != p.default_value {
                changed += 1;
            }
        }
        for item in &p.groups {
            let (c, ch) = advanced_stats(item);
            count += c;
            changed += ch;
        }
    }
    (count, changed)
}

/// Prepares a step's settings for display. While its advanced section is
/// collapsed, advanced fields inside list entries are left out, and so are
/// advanced dropdown options - except the selected one, so a field never
/// shows a value missing from its list. (Top-level advanced settings are
/// split off by the caller.)
/// A step's settings ordered by section: the ones without a section first,
/// then each section in the order it first appears. Within a section the
/// settings keep their order.
fn order_by_section(mut params: Vec<ParameterDef>) -> Vec<ParameterDef> {
    let mut sections_seen: Vec<String> = vec![String::new()];
    for p in &params {
        if !sections_seen.contains(&p.section) {
            sections_seen.push(p.section.clone());
        }
    }
    params.sort_by_key(|p| sections_seen.iter().position(|c| *c == p.section));
    params
}

/// The first paragraph of a setting's help text, on one line - what the
/// settings dialog shows under its name ("?" shows all of it).
fn short_description(description: &str) -> String {
    description
        .split("\n\n")
        .find(|paragraph| !paragraph.trim().is_empty())
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Per setting of `params` (ordered by [`order_by_section`]): the section
/// header shown above it - its section where one starts, else empty.
fn section_headers(params: &[ParameterDef]) -> Vec<String> {
    let mut previous = "";
    params
        .iter()
        .map(|p| {
            let starts = p.section != previous;
            previous = &p.section;
            if starts {
                p.section.clone()
            } else {
                String::new()
            }
        })
        .collect()
}

/// A step id as Slint carries it.
fn step_id_text(id: evanalyzer_cfg::core_types::StepId) -> SharedString {
    id.0.to_string().into()
}

fn filter_for_display(params: Vec<ParameterDef>, show_advanced: bool) -> Vec<ParameterDef> {
    params
        .into_iter()
        .map(|mut p| {
            if !show_advanced && p.option_advanced.len() == p.options.len() {
                let (options, flags): (Vec<String>, Vec<bool>) = p
                    .options
                    .into_iter()
                    .zip(p.option_advanced)
                    .filter(|(option, advanced)| !advanced || *option == p.value)
                    .unzip();
                p.options = options;
                p.option_advanced = flags;
            }
            p.groups = p
                .groups
                .into_iter()
                .map(|item| {
                    filter_for_display(item, show_advanced)
                        .into_iter()
                        .filter(|leaf| show_advanced || !leaf.advanced)
                        .collect()
                })
                .collect();
            p
        })
        .collect()
}

/// Moves the step at `idx` by `delta` (-1 up, +1 down); its id stays, so
/// what refers to it by id still does. Whether it moved.
fn move_step<T>(steps: &mut [T], idx: i32, delta: i32) -> bool {
    let to = idx + delta;
    if idx < 0 || to < 0 || idx as usize >= steps.len() || to as usize >= steps.len() || delta == 0
    {
        return false;
    }
    steps.swap(idx as usize, to as usize);
    true
}

/// The step picker's suggestion for a step inserted after step
/// `after_idx` of `steps` (-1: at the start; past the end: the last one):
/// the role of that step (`display_order`, -1 none or a module) and the
/// categories that may follow the commands run up to it - the chips
/// pre-selected. They follow the roles (`step_roles`): after a
/// Morphological on the mask what may follow a mask step, after a utility
/// step what may follow the step before it; a disabled step doesn't count.
/// Only suggestions: any chip can be toggled, none shows all.
fn picker_suggestion(
    steps: &[PipelineStepSettings],
    modules: &[ModuleDefinition],
    after_idx: i32,
) -> (i32, [bool; 7]) {
    let Some(last) = usize::try_from(after_idx)
        .ok()
        .filter(|_| !steps.is_empty())
        .map(|idx| idx.min(steps.len() - 1))
    else {
        return (-1, [false; 7]);
    };
    let mut flags = [false; 7];
    for c in tracker_after(steps, modules, last + 1)
        .suggested_next()
        .unwrap_or_default()
    {
        if let Some(flag) = flags.get_mut(c.display_order() as usize) {
            *flag = true;
        }
    }
    let role = step_roles(&steps[..=last], modules)[last];
    (role.map_or(-1, |r| r.display_order() as i32), flags)
}

/// Shows a suggestion (see [`picker_suggestion`]) in the step picker.
/// An open Add step adds where the cursor of the shown steps is
/// (`after`, of `total` steps of pipeline `pipeline_id`) - also after a
/// click in the Pipeline sidebar or the "goes to" chip while it's open.
fn follow_cursor(ui: &AppWindow, pipeline_id: i32, after: i32, total: i32) {
    if ui.global::<GlobalAppState>().get_active_dialog() != DialogType::CommandSelectionDialog {
        return;
    }
    let picker = ui.global::<CommandPickerState>();
    picker.set_pipeline_id(pipeline_id);
    picker.set_insert_after_idx(after);
    picker.set_total_steps(total);
    picker.set_target_pipeline(
        ui.global::<PipelinesPanelState>()
            .get_active_pipeline_name(),
    );
}

fn set_picker_suggestion(picker: &CommandPickerState<'_>, context_cat: i32, flags: [bool; 7]) {
    picker.set_context_category(context_cat);
    picker.set_fcat_pre(flags[0]);
    picker.set_fcat_seg(flags[1]);
    picker.set_fcat_obj(flags[2]);
    picker.set_fcat_ext(flags[3]);
    picker.set_fcat_cls(flags[4]);
    picker.set_fcat_mea(flags[5]);
    picker.set_fcat_dat(flags[6]);
}

/// "Edit in place" couldn't be done: why, in a warning.
fn show_in_place_failure(ui: &AppWindow, error: &evanalyzer_cfg::core_types::InternalErrors) {
    let warning = ui.global::<WarningState>();
    warning.set_info(false);
    warning.set_title("Cannot edit the module in place".into());
    warning.set_message(error.to_string().into());
    ui.global::<GlobalAppState>()
        .set_active_dialog(DialogType::Warning);
}

/// A pipeline's image source kind for its label in the pipelines list.
/// Where a shown step is among the pipeline's sections.
#[derive(Debug, Clone, PartialEq)]
struct SectionRow {
    index: i32,
    /// The section's first step: its header goes above it.
    first: bool,
    last: bool,
    title: String,
    note: String,
    count: i32,
    enabled: i32,
    folded: bool,
}

/// The section fields of a shown step (`section` -1 for none); the others
/// at their defaults.
/// A note on the step's row: its lines joined into one.
fn note_line(note: &str) -> String {
    note.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn section_fields(row: Option<SectionRow>) -> SlintPipelineCommand {
    match row {
        Some(row) => SlintPipelineCommand {
            section: row.index,
            section_first: row.first,
            section_last: row.last,
            section_title: row.title.into(),
            section_note: row.note.into(),
            section_count: row.count,
            section_enabled: row.enabled,
            section_folded: row.folded,
            ..Default::default()
        },
        None => SlintPipelineCommand {
            section: -1,
            ..Default::default()
        },
    }
}

fn source_kind(source: &ImageAddress) -> &'static str {
    match source {
        ImageAddress::Channel(_) => "channel",
        ImageAddress::Memory(MemoryId::PipelineContext(_)) => "memory",
        ImageAddress::Memory(MemoryId::ProjectCache(_)) => "shared",
        ImageAddress::Memory(MemoryId::ModuleContext(_)) => "module",
        ImageAddress::Scratchpad => "scratchpad",
        ImageAddress::None => "none",
    }
}

/// The channel or slot number of a pipeline's image source (0 for
/// Scratchpad / None).
fn source_index(source: &ImageAddress) -> i32 {
    match source {
        ImageAddress::Channel(c) => *c,
        ImageAddress::Memory(
            MemoryId::PipelineContext(s) | MemoryId::ProjectCache(s) | MemoryId::ModuleContext(s),
        ) => *s as i32,
        ImageAddress::Scratchpad | ImageAddress::None => 0,
    }
}

/// Moves pipeline `id` to `index` in the order (past the end: last).
/// False if it isn't there or is there already.
fn move_pipeline_to(pipelines: &mut Vec<PipelineSettings>, id: PipelineId, index: usize) -> bool {
    let Some(from) = pipelines.iter().position(|p| p.id == id) else {
        return false;
    };
    let to = index.min(pipelines.len() - 1);
    if from == to {
        return false;
    }
    let pipeline = pipelines.remove(from);
    pipelines.insert(to, pipeline);
    true
}

/// The pipeline `delta` places from `active` in `ids` (no wrap-around);
/// `None` at the ends or when `active` isn't there.
fn neighbour_pipeline(ids: &[i32], active: i32, delta: i32) -> Option<i32> {
    let at = ids.iter().position(|&id| id == active)? as i64;
    let next = at + delta as i64;
    if next < 0 || next >= ids.len() as i64 {
        return None;
    }
    Some(ids[next as usize])
}

#[cfg(test)]
mod pipeline_list_tests {
    use super::*;

    fn settings(id: u32) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(id),
            name: format!("P{id}"),
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![],
            description: None,
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    fn order(pipelines: &[PipelineSettings]) -> Vec<u32> {
        pipelines.iter().map(|p| p.id.0).collect()
    }

    #[test]
    fn a_pipeline_moves_to_the_top_the_bottom_and_past_the_end() {
        let mut p: Vec<_> = (1..=4).map(settings).collect();
        assert!(move_pipeline_to(&mut p, PipelineId(3), 0));
        assert_eq!(order(&p), [3, 1, 2, 4]);
        assert!(move_pipeline_to(&mut p, PipelineId(3), 99));
        assert_eq!(order(&p), [1, 2, 4, 3]);
        assert!(move_pipeline_to(&mut p, PipelineId(1), 2));
        assert_eq!(order(&p), [2, 4, 1, 3]);
        assert!(!move_pipeline_to(&mut p, PipelineId(1), 2));
        assert!(!move_pipeline_to(&mut p, PipelineId(9), 0));
    }

    #[test]
    fn the_neighbour_pipeline_stops_at_the_ends() {
        let ids = [4, 7, 2];
        assert_eq!(neighbour_pipeline(&ids, 7, 1), Some(2));
        assert_eq!(neighbour_pipeline(&ids, 7, -1), Some(4));
        assert_eq!(neighbour_pipeline(&ids, 2, 1), None);
        assert_eq!(neighbour_pipeline(&ids, 4, -1), None);
        assert_eq!(neighbour_pipeline(&ids, 9, 1), None);
    }

    #[test]
    fn each_image_source_has_its_label_kind_and_number() {
        assert_eq!(source_kind(&ImageAddress::Channel(2)), "channel");
        assert_eq!(source_index(&ImageAddress::Channel(2)), 2);
        let memory = ImageAddress::Memory(MemoryId::PipelineContext(1));
        assert_eq!((source_kind(&memory), source_index(&memory)), ("memory", 1));
        let shared = ImageAddress::Memory(MemoryId::ProjectCache(3));
        assert_eq!((source_kind(&shared), source_index(&shared)), ("shared", 3));
        assert_eq!(source_kind(&ImageAddress::Scratchpad), "scratchpad");
        assert_eq!(source_kind(&ImageAddress::None), "none");
    }
}

#[cfg(test)]
pub(crate) mod tests {

    #[test]
    fn a_step_moves_one_place_and_not_past_the_ends() {
        let mut steps = vec!["a", "b", "c"];
        assert!(super::move_step(&mut steps, 1, -1));
        assert_eq!(steps, ["b", "a", "c"]);
        assert!(super::move_step(&mut steps, 1, 1));
        assert_eq!(steps, ["b", "c", "a"]);
        assert!(!super::move_step(&mut steps, 0, -1));
        assert!(!super::move_step(&mut steps, 2, 1));
        assert_eq!(steps, ["b", "c", "a"]);
    }
    use super::*;
    use crate::editor::object_list_controller::ObjectListController;
    use evanalyzer_app::files::LocalFileSystem;
    use evanalyzer_cfg::settings::images_settings::SeriesSettings;
    use evanalyzer_cfg::settings::meta_data::MetaData;
    use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
    use std::collections::BTreeMap;

    fn image_entry_with_objects(rel_path: &str, object_count: usize) -> ImageEntry {
        ImageEntry {
            review: Default::default(),
            rel_path: PathBuf::from(rel_path),
            file_size: 42,
            selected_series: 0,
            series: BTreeMap::from([(
                0,
                SeriesSettings {
                    objects: (0..object_count)
                        .map(|_| ObjectMetricSettings::default())
                        .collect(),
                    ..Default::default()
                },
            )]),
        }
    }

    fn project_with_images(entries: &[(&str, usize)]) -> ProjectSettings {
        let mut list = indexmap::IndexMap::new();
        for (rel_path, object_count) in entries {
            list.insert(
                PathBuf::from(rel_path),
                image_entry_with_objects(rel_path, *object_count),
            );
        }
        ProjectSettings {
            meta: MetaData {
                name: "test-project".into(),
                ..Default::default()
            },
            images: ImageSettings {
                root: Some(PathBuf::from("/root")),
                list: evanalyzer_cfg::settings::images_settings::ImageList::from_entries(list),
                settings: Default::default(),
                skipped_folders: Default::default(),
                collapsed_folders: Default::default(),
                skipped_formats: None,
            },
            ..Default::default()
        }
    }

    #[test]
    fn build_preview_project_settings_keeps_only_the_selected_image() {
        let project = project_with_images(&[("a.tif", 5), ("b.tif", 3), ("c.tif", 7)]);
        let selected = project
            .images
            .list
            .get(&PathBuf::from("b.tif"))
            .unwrap()
            .clone();

        let preview = PipelinesController::build_preview_project_settings(
            &project,
            PathBuf::from("b.tif"),
            selected,
        );

        assert_eq!(preview.images.list.len(), 1);
        let (path, entry) = preview.images.list.iter().next().unwrap();
        assert_eq!(path, &PathBuf::from("b.tif"));
        assert_eq!(
            entry.series[&0].objects.len(),
            3,
            "preview must keep the selected image's own ROIs"
        );
    }

    /// Regression test: the viewer writes `TStackHandling::AllStacks` into
    /// the project's global settings on every channel/z/t interaction (see
    /// `update_channel_options_in_project` in viewport_image_controller.rs),
    /// so without this forcing, Preview would silently process every t-stack
    /// of the selected image instead of just the one shown - see the
    /// `force_all_t_stacks` tests below for the real run's opposite
    /// requirement (always every frame).
    #[test]
    fn build_preview_project_settings_forces_a_single_t_stack_from_the_global_setting() {
        let mut project = project_with_images(&[("a.tif", 1)]);
        project.images.settings.t_stack = Some(TStackSettings {
            stack_handling: TStackHandling::AllStacks,
            playback_speed: 2.0,
            t_stack: 4,
            frame_interval: None,
        });
        let selected = project
            .images
            .list
            .get(&PathBuf::from("a.tif"))
            .unwrap()
            .clone();
        assert!(
            selected.series[&0].t_stack.is_none(),
            "no per-image override seeded - the global setting above is what's in play"
        );

        let preview = PipelinesController::build_preview_project_settings(
            &project,
            PathBuf::from("a.tif"),
            selected,
        );

        let global = preview.images.settings.t_stack.as_ref().unwrap();
        assert_eq!(global.stack_handling, TStackHandling::SingleStack);
        assert_eq!(global.t_stack, 4, "must keep the frame that was active");

        let (_, entry) = preview.images.list.iter().next().unwrap();
        let local = entry.series[&0].t_stack.as_ref().unwrap();
        assert_eq!(
            local.stack_handling,
            TStackHandling::SingleStack,
            "the per-image override job_executor checks first must also be forced, \
             not just the global fallback"
        );
        assert_eq!(local.t_stack, 4);
    }

    /// A per-image series override (job_executor checks this before the
    /// global setting) must win over the global setting when picking which
    /// frame to keep, same precedence `prepare_t_stack_iterator` uses.
    #[test]
    fn build_preview_project_settings_prefers_the_images_own_t_stack_override() {
        let mut project = project_with_images(&[("a.tif", 1)]);
        project.images.settings.t_stack = Some(TStackSettings {
            stack_handling: TStackHandling::AllStacks,
            playback_speed: 1.0,
            t_stack: 2,
            frame_interval: None,
        });
        let mut selected = project
            .images
            .list
            .get(&PathBuf::from("a.tif"))
            .unwrap()
            .clone();
        selected.series.get_mut(&0).unwrap().t_stack = Some(TStackSettings {
            stack_handling: TStackHandling::AllStacks,
            playback_speed: 1.0,
            t_stack: 7,
            frame_interval: None,
        });

        let preview = PipelinesController::build_preview_project_settings(
            &project,
            PathBuf::from("a.tif"),
            selected,
        );

        let (_, entry) = preview.images.list.iter().next().unwrap();
        let local = entry.series[&0].t_stack.as_ref().unwrap();
        assert_eq!(local.stack_handling, TStackHandling::SingleStack);
        assert_eq!(
            local.t_stack, 7,
            "the image's own override (7) must win over the global setting (2)"
        );
    }

    /// Regression test for the flip side of the same bug: a real run must
    /// always process every t-stack, regardless of whatever the viewer last
    /// left in the project's settings - previously this only happened
    /// because the viewer's `AllStacks` write was never undone, an
    /// accidental side effect rather than something the real run actually
    /// asked for.
    #[test]
    fn force_all_t_stacks_overrides_a_single_stack_global_setting() {
        let mut project = project_with_images(&[("a.tif", 1)]);
        project.images.settings.t_stack = Some(TStackSettings {
            stack_handling: TStackHandling::SingleStack,
            playback_speed: 1.5,
            t_stack: 3,
            frame_interval: Some(30.0),
        });

        PipelinesController::force_all_t_stacks(&mut project);

        let global = project.images.settings.t_stack.as_ref().unwrap();
        assert_eq!(global.stack_handling, TStackHandling::AllStacks);
        assert_eq!(
            global.playback_speed, 1.5,
            "unrelated fields like playback speed must survive the force"
        );
        assert_eq!(global.frame_interval, Some(30.0), "the analysis gets it");
    }

    #[test]
    fn force_all_t_stacks_overrides_every_images_own_series_override_too() {
        let mut project = project_with_images(&[("a.tif", 1), ("b.tif", 1)]);
        for image in project.images.list.values_mut() {
            image.series.get_mut(&0).unwrap().t_stack = Some(TStackSettings {
                stack_handling: TStackHandling::SingleStack,
                playback_speed: 1.0,
                t_stack: 5,
                frame_interval: None,
            });
        }

        PipelinesController::force_all_t_stacks(&mut project);

        for image in project.images.list.values() {
            let local = image.series[&0].t_stack.as_ref().unwrap();
            assert_eq!(
                local.stack_handling,
                TStackHandling::AllStacks,
                "job_executor checks the per-image override first, so it must be forced too, \
                 not just the global setting"
            );
        }
    }

    #[test]
    fn build_preview_project_settings_preserves_every_other_project_field() {
        let mut project = project_with_images(&[("a.tif", 1)]);
        project
            .modules
            .push(evanalyzer_cfg::settings::modules::ModuleDefinition {
                key: "CELL_RECONSTRUCTION".into(),
                meta: Default::default(),
                classes: vec![],
                steps: Vec::new(),
                parameters: Vec::new(),
                origin: None,
            });
        let selected = project
            .images
            .list
            .get(&PathBuf::from("a.tif"))
            .unwrap()
            .clone();

        let preview = PipelinesController::build_preview_project_settings(
            &project,
            PathBuf::from("a.tif"),
            selected,
        );

        assert_eq!(preview.meta.name, "test-project");
        assert_eq!(preview.images.root, project.images.root);
        assert_eq!(
            preview.modules.len(),
            1,
            "the preview runs module instances too"
        );
    }

    #[test]
    fn build_preview_project_settings_does_not_mutate_the_source_project() {
        let project = project_with_images(&[("a.tif", 1), ("b.tif", 2)]);
        let selected = project
            .images
            .list
            .get(&PathBuf::from("a.tif"))
            .unwrap()
            .clone();

        let _preview = PipelinesController::build_preview_project_settings(
            &project,
            PathBuf::from("a.tif"),
            selected,
        );

        assert_eq!(
            project.images.list.len(),
            2,
            "the source project's image list must be untouched"
        );
    }

    #[test]
    fn map_cfg_param_type_maps_every_variant_to_its_slint_counterpart() {
        let cases = [
            (CfgParamType::Number, ParamType::Number),
            (CfgParamType::Text, ParamType::Text),
            (CfgParamType::Dropdown, ParamType::Dropdown),
            (CfgParamType::Toggle, ParamType::Toggle),
            (CfgParamType::Slider, ParamType::Slider),
            (CfgParamType::Spinner, ParamType::Spinner),
            (CfgParamType::Group, ParamType::Group),
            (CfgParamType::ObjClass, ParamType::ObjClass),
            (CfgParamType::SegClass, ParamType::SegClass),
            (CfgParamType::MultiObjClass, ParamType::MultiObjClass),
            (CfgParamType::MultiSegClass, ParamType::MultiSegClass),
            (CfgParamType::PixelUnits, ParamType::PixelUnits),
            (CfgParamType::SizeUnits, ParamType::SizeUnits),
            (CfgParamType::Label, ParamType::Label),
            (CfgParamType::FilePath, ParamType::FilePath),
            (CfgParamType::ImageAddress, ParamType::ImageAddress),
            (CfgParamType::ImageChannel, ParamType::ImageChannel),
            (CfgParamType::Script, ParamType::Script),
        ];
        for (input, expected) in cases {
            let label = format!("{input:?}");
            assert_eq!(map_cfg_param_type(input), expected, "{label}");
        }
    }

    #[test]
    fn to_command_def_maps_every_built_in_category() {
        for meta in all_command_meta() {
            let def = to_command_def(&meta);
            assert_eq!(def.id, meta.id);
            assert_eq!(def.name, SharedString::from(meta.name));
            assert_eq!(def.source, SharedString::from("built-in"));
            let expected_category = match meta.category {
                CommandCategory::Preprocess => StepCategory::Preprocess,
                CommandCategory::Segment => StepCategory::Segment,
                CommandCategory::InstanceSegmentation => StepCategory::InstanceSegmentation,
                CommandCategory::Extract => StepCategory::Extract,
                CommandCategory::Object => StepCategory::Object,
                CommandCategory::Measure => StepCategory::Measure,
                CommandCategory::Dataset => StepCategory::Dataset,
                CommandCategory::Utility => StepCategory::Utility,
            };
            assert_eq!(
                def.category, expected_category,
                "id {}: {}",
                meta.id, meta.name
            );
        }
    }

    // -- reconcile_*_classifier_mapping ----------------------------------------------

    #[test]
    fn reconcile_pixel_classifier_mapping_clears_the_mapping_when_model_path_is_empty() {
        let mut settings = PixelClassifierSettings {
            model_path: PathBuf::new(),
            segmentation_mapping: vec![SegmentationMappingSettings {
                model_class: SegmentationClass(1),
                segmentation_class: SegmentationClass(2),
            }],
            min_certainty: 0.0,
        };

        reconcile_pixel_classifier_mapping(&LocalFileSystem::default(), &mut settings);

        assert!(
            settings.segmentation_mapping.is_empty(),
            "an empty model path has no classes to map to"
        );
    }

    #[test]
    fn reconcile_pixel_classifier_mapping_clears_the_mapping_when_the_model_file_does_not_exist() {
        let mut settings = PixelClassifierSettings {
            model_path: PathBuf::from("/nonexistent/model.evamodel"),
            segmentation_mapping: vec![SegmentationMappingSettings {
                model_class: SegmentationClass(1),
                segmentation_class: SegmentationClass(2),
            }],
            min_certainty: 0.0,
        };

        reconcile_pixel_classifier_mapping(&LocalFileSystem::default(), &mut settings);

        assert!(settings.segmentation_mapping.is_empty());
    }

    #[test]
    fn reconcile_ai_object_classifier_mapping_clears_the_mapping_when_model_path_is_empty() {
        let mut settings = AiObjectClassifierSettings {
            segmentation_mapping: vec![ClassificationMappingSettings {
                object_class: ObjectClass::Global(1),
                output_class: ObjectClass::Global(2),
            }],
            ..Default::default()
        };

        reconcile_ai_object_classifier_mapping(&LocalFileSystem::default(), &mut settings);

        assert!(settings.segmentation_mapping.is_empty());
    }

    // -- format_classifier_model_info --------------------------------------------

    fn saved_classifier_with(
        classifier: AiLearningClassifierSettings,
        meta: evanalyzer_cfg::settings::meta_data::MetaData,
    ) -> AiLearningSettings {
        use evanalyzer_cfg::settings::ai_learning_settings::{
            AiLearningBackendSettings, RandomForestSettings,
        };
        AiLearningSettings {
            schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
            meta,
            backend: AiLearningBackendSettings::RandomForest(RandomForestSettings::default()),
            classifier,
        }
    }

    #[test]
    fn format_classifier_model_info_lists_pixel_classes_with_their_ids() {
        use evanalyzer_cfg::core_types::SegmentationClass;
        let saved = saved_classifier_with(
            AiLearningClassifierSettings::Pixel {
                feature_spec: evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings {
                    channels: vec![],
 image_channels: Vec::new(),
 image_channel_names: Vec::new(),
 },
                input_color: Default::default(),
                class_labels: vec![
                    PixelClassLabel {
                        class: SegmentationClass(1),
                        name: "Nucleus".into(),
                    },
                    PixelClassLabel {
                        class: SegmentationClass(2),
                        name: "Background".into(),
                    },
                ],
            },
            evanalyzer_cfg::settings::meta_data::MetaData {
                name: "My Pixel Model".into(),
                ..Default::default()
            },
        );

        let info = format_classifier_model_info(&saved);

        assert!(info.starts_with("My Pixel Model\n"));
        assert!(info.contains("Trained on: greyscale images"));
        assert!(info.contains("Classes:"));
        assert!(info.contains(&format!("- Nucleus (id {})", SegmentationClass(1).as_u32())));
        assert!(info.contains(&format!(
            "- Background (id {})",
            SegmentationClass(2).as_u32()
        )));
    }

    #[test]
    fn format_classifier_model_info_says_when_a_pixel_model_was_trained_on_colour_images() {
        let saved = saved_classifier_with(
            AiLearningClassifierSettings::Pixel {
                feature_spec: evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings {
                    channels: vec![],
 image_channels: Vec::new(),
 image_channel_names: Vec::new(),
 },
                input_color: PixelInputColor::Rgb,
                class_labels: vec![],
            },
            evanalyzer_cfg::settings::meta_data::MetaData::default(),
        );

        let info = format_classifier_model_info(&saved);

        assert!(info.contains("Trained on: colour images (RGB)"), "{info}");
    }

    #[test]
    fn format_classifier_model_info_lists_object_classes_and_falls_back_to_unset() {
        let saved = saved_classifier_with(
            AiLearningClassifierSettings::Object {
                feature_spec: evanalyzer_cfg::settings::ai_learning_object_settings::AiLearningObjectFeatureSettings {
                    metrics: vec![],
                    ..Default::default()
                },
                class_labels: vec![ObjectClassLabel {
                    class: ObjectClass::Unset,
                    name: "Unassigned".into(),
                }],
            },
            evanalyzer_cfg::settings::meta_data::MetaData {
                name: "My Object Model".into(),
                ..Default::default()
            },
        );

        let info = format_classifier_model_info(&saved);

        assert!(info.contains("- Unassigned (id unset)"));
    }

    #[test]
    fn format_classifier_model_info_includes_description_and_author_when_present() {
        let saved = saved_classifier_with(
            AiLearningClassifierSettings::Pixel {
                feature_spec: evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings {
                    channels: vec![],
 image_channels: Vec::new(),
 image_channel_names: Vec::new(),
 },
                input_color: Default::default(),
                class_labels: vec![],
            },
            evanalyzer_cfg::settings::meta_data::MetaData {
                name: "Model".into(),
                short_description: "A short summary".into(),
                description: "A longer description.".into(),
                authors: vec![AuthorInformation{full_name: "Ada Lovelace".into(), organization: "University".into()}],
                ..Default::default()
            },
        );

        let info = format_classifier_model_info(&saved);

        assert!(info.contains("A short summary"));
        assert!(info.contains("A longer description."));
        assert!(info.contains("Author: Ada Lovelace"));
    }

    #[test]
    fn format_classifier_model_info_omits_the_author_line_when_both_names_are_empty() {
        let saved = saved_classifier_with(
            AiLearningClassifierSettings::Pixel {
                feature_spec: evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings {
                    channels: vec![],
 image_channels: Vec::new(),
 image_channel_names: Vec::new(),
 },
                input_color: Default::default(),
                class_labels: vec![],
            },
            evanalyzer_cfg::settings::meta_data::MetaData {
                name: "Model".into(),
                ..Default::default()
            },
        );

        let info = format_classifier_model_info(&saved);

        assert!(!info.contains("Author:"));
    }

    // -- modify_group_item --------------------------------------------------------

    #[test]
    fn modify_group_item_add_appends_a_clone_of_the_last_entry() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ThresholdEntrySettings, ThresholdSettings,
        };
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        {
            let mut project = ui_state.get_project_write();
            project.add_pipeline(PipelineSettings {
                id: PipelineId(1),
                name: "Pipeline 1".into(),
                description: None,
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: vec![PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                    enabled: true,
                    content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                        PipelineCommand::Threshold(ThresholdSettings {
                            thresholds: vec![ThresholdEntrySettings {
                                min_threshold: 0.5,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                    ),
                    note: String::new(),
                }],
                sections: Vec::new(),
                runs_on: Default::default(),
            });
        }

        controller.modify_group_item(1, 0, "thresholds", true, None);

        let project = ui_state.get_project();
        let PipelineCommand::Threshold(settings) = project.pipelines[0].steps[0].command().unwrap()
        else {
            panic!("expected a Threshold command");
        };
        assert_eq!(settings.thresholds.len(), 2);
        assert_eq!(
            settings.thresholds[1].min_threshold, 0.5,
            "the new entry must clone the last existing one, not reset to default"
        );
    }

    #[test]
    fn modify_group_item_remove_drops_the_entry_at_the_given_index() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ThresholdEntrySettings, ThresholdSettings,
        };
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        {
            let mut project = ui_state.get_project_write();
            project.add_pipeline(PipelineSettings {
                id: PipelineId(1),
                name: "Pipeline 1".into(),
                description: None,
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: vec![PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                    enabled: true,
                    content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                        PipelineCommand::Threshold(ThresholdSettings {
                            thresholds: vec![
                                ThresholdEntrySettings {
                                    min_threshold: 0.1,
                                    ..Default::default()
                                },
                                ThresholdEntrySettings {
                                    min_threshold: 0.9,
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }),
                    ),
                    note: String::new(),
                }],
                sections: Vec::new(),
                runs_on: Default::default(),
            });
        }

        controller.modify_group_item(1, 0, "thresholds", false, Some(0));

        let project = ui_state.get_project();
        let PipelineCommand::Threshold(settings) = project.pipelines[0].steps[0].command().unwrap()
        else {
            panic!("expected a Threshold command");
        };
        assert_eq!(settings.thresholds.len(), 1);
        assert_eq!(settings.thresholds[0].min_threshold, 0.9);
    }

    // -- apply_picker_filter --------------------------------------------------------

    #[test]
    fn apply_picker_filter_with_an_empty_query_shows_every_built_in_command_by_category() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());

        controller.apply_picker_filter(&ui, "");

        let picker = ui.global::<CommandPickerState>();
        let expected_pre = all_command_meta()
            .iter()
            .filter(|m| matches!(m.category, CommandCategory::Preprocess))
            .count() as i32;
        assert_eq!(picker.get_cat_count_pre(), expected_pre);
        assert_eq!(
            picker.get_total_shown(),
            picker.get_cat_count_pre()
                + picker.get_cat_count_seg()
                + picker.get_cat_count_obj()
                + picker.get_cat_count_ext()
                + picker.get_cat_count_cls()
                + picker.get_cat_count_mea()
                + picker.get_cat_count_dat()
                + picker.get_shown_utility().row_count() as i32,
        );
    }

    #[test]
    fn apply_picker_filter_by_text_query_matches_name_or_summary_case_insensitively() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        let meta = all_command_meta()
            .into_iter()
            .find(|m| matches!(m.category, CommandCategory::Segment))
            .expect("at least one built-in Segment command exists");

        controller.apply_picker_filter(&ui, &meta.name.to_uppercase());

        let picker = ui.global::<CommandPickerState>();
        assert!(
            picker
                .get_shown_segment()
                .iter()
                .any(|c| c.name.as_str() == meta.name),
            "an upper-cased query must still match the command's (lower-cased) name"
        );
    }

    #[test]
    fn apply_picker_filter_with_no_query_match_shows_nothing() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());

        controller.apply_picker_filter(&ui, "no-such-command-exists-xyz");

        let picker = ui.global::<CommandPickerState>();
        assert_eq!(picker.get_total_shown(), 0);
        assert_eq!(picker.get_cat_count_pre(), 0);
    }

    #[test]
    fn apply_picker_filter_restricts_to_the_active_category_chips() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        ui.global::<CommandPickerState>().set_fcat_seg(true);

        controller.apply_picker_filter(&ui, "");

        let picker = ui.global::<CommandPickerState>();
        assert_eq!(picker.get_cat_count_pre(), 0, "Preprocess chip is inactive");
        assert!(
            picker.get_cat_count_seg() > 0,
            "Segment chip is active and there are built-in Segment commands"
        );
        assert_eq!(
            picker.get_total_shown(),
            picker.get_cat_count_seg() + picker.get_shown_utility().row_count() as i32,
            "only the active category (and the utilities, always listed) contributes \
             to the total while a chip is set"
        );
    }

    /// The names listed in `section`.
    fn names(section: ModelRc<CommandDef>) -> Vec<String> {
        section.iter().map(|c| c.name.to_string()).collect()
    }

    const MORPH: &str = "MorphologicalCommand";

    #[test]
    fn morphological_is_listed_under_instance_segmentation_when_only_that_chip_is_on() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        let picker = ui.global::<CommandPickerState>();
        picker.set_fcat_obj(true);
        controller.apply_picker_filter(&ui, "");
        let morph = picker
            .get_shown_object()
            .iter()
            .find(|c| c.name == MORPH)
            .expect("listed under Instance Seg.");
        assert_eq!(morph.category, StepCategory::InstanceSegmentation);
        assert_eq!(morph.also, "Preprocess");
        assert!(!names(picker.get_shown_preprocess()).contains(&MORPH.to_string()));
    }

    #[test]
    fn morphological_is_listed_once_under_its_home_otherwise() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        let picker = ui.global::<CommandPickerState>();
        // No chip ("All"), then both of its chips.
        for both in [false, true] {
            picker.set_fcat_pre(both);
            picker.set_fcat_obj(both);
            controller.apply_picker_filter(&ui, "");
            let morph = picker
                .get_shown_preprocess()
                .iter()
                .find(|c| c.name == MORPH)
                .expect("listed under Preprocess");
            assert_eq!(morph.category, StepCategory::Preprocess);
            assert_eq!(morph.also, "");
            assert!(!names(picker.get_shown_object()).contains(&MORPH.to_string()));
        }
    }

    #[test]
    fn utilities_are_listed_whatever_chips_are_on() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        let picker = ui.global::<CommandPickerState>();
        picker.set_fcat_mea(true);
        controller.apply_picker_filter(&ui, "");
        let mut utilities = names(picker.get_shown_utility());
        utilities.sort();
        assert_eq!(utilities, ["ImageCache", "SaveImage", "Script"]);
        assert!(
            picker
                .get_shown_utility()
                .iter()
                .all(|c| c.category == StepCategory::Utility)
        );
        // A search still narrows them.
        controller.apply_picker_filter(&ui, "save");
        assert_eq!(names(picker.get_shown_utility()), ["SaveImage"]);
    }

    fn module_definition(key: &str, name: &str) -> ModuleDefinition {
        ModuleDefinition {
            key: key.into(),
            meta: evanalyzer_cfg::settings::meta_data::MetaData {
                name: name.into(),
                ..Default::default()
            },
            classes: vec![],
            steps: vec![],
            parameters: vec![],
            origin: None,
        }
    }

    #[test]
    fn the_projects_modules_show_with_their_chip_or_when_searching() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        ui_state.get_project_write().modules = vec![
            module_definition("CELLS", "Cell reconstruction"),
            module_definition("SMOOTH", "Smoothing"),
        ];
        let picker = ui.global::<CommandPickerState>();

        controller.apply_picker_filter(&ui, "");
        assert_eq!(
            picker.get_shown_modules().row_count(),
            0,
            "not among the categories"
        );
        assert_eq!(picker.get_cat_count_grp(), 2, "but counted on the chip");

        picker.set_filter_modules(true);
        controller.apply_picker_filter(&ui, "");
        assert_eq!(picker.get_shown_modules().row_count(), 2);
        assert_eq!(
            picker.get_total_shown(),
            2,
            "only the modules while the chip is on"
        );
        let first = picker.get_shown_modules().row_data(0).unwrap();
        assert!(first.is_module && first.category == StepCategory::Module);
        assert_eq!(first.summary, "Module · used 0×");

        picker.set_filter_modules(false);
        controller.apply_picker_filter(&ui, "cell");
        let found = picker.get_shown_modules();
        assert_eq!(found.row_count(), 1, "a search finds modules too");
        assert_eq!(found.row_data(0).unwrap().name, "Cell reconstruction");
    }

    #[test]
    fn a_project_modules_picker_entry_has_its_authors_and_creation_date() {
        let mut definition = module_definition("CELLS", "Cell reconstruction");
        definition.meta.authors = vec![AuthorInformation {
            full_name: "Ada".into(),
            organization: "Lab".into(),
        }];
        definition.meta.version = Some(2);
        let project = ProjectSettings::default();
        let def = module_to_command_def(0, &definition, &project);
        let authors: Vec<_> = def.authors.iter().collect();
        assert_eq!(authors.len(), 1);
        assert_eq!(
            (
                authors[0].full_name.as_str(),
                authors[0].organization.as_str()
            ),
            ("Ada", "Lab")
        );
        assert_eq!(
            def.creation_time,
            definition.meta.creation_time.format("%Y-%m-%d").to_string()
        );
        assert!(def.source.contains("v2"), "{}", def.source);
    }

    #[test]
    fn set_first_author_replaces_adds_and_removes_only_the_first() {
        let author = |n: &str| AuthorInformation {
            full_name: n.into(),
            organization: String::new(),
        };
        let mut authors = Vec::new();
        set_first_author(&mut authors, " Ada ", "");
        assert_eq!(authors.len(), 1);
        assert_eq!(authors[0].full_name, "Ada");
        authors.push(author("Bob"));
        set_first_author(&mut authors, "Ada", "Lab");
        assert_eq!(
            (authors.len(), authors[0].organization.as_str()),
            (2, "Lab")
        );
        set_first_author(&mut authors, "", " ");
        assert_eq!(authors.len(), 1);
        assert_eq!(authors[0].full_name, "Bob", "the co-author stays");
    }

    /// The detail pane shows a module's author and creation date, the rows
    /// together.
    #[test]
    fn the_picker_details_author_and_creation_date_stay_together() {
        use i_slint_backend_testing::ElementHandle;
        let ui = test_ui_window();
        let (ui_state, _controller) = make_controller(ui.as_weak());
        ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
        let mut definition = module_definition("CELLS", "Cell reconstruction");
        definition.meta.authors = vec![AuthorInformation {
            full_name: "Ada".into(),
            organization: "Lab".into(),
        }];
        let module = module_to_command_def(0, &definition, &ui_state.get_project());
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::CommandSelectionDialog);

        {
            let (detail, author_text) = (module, "Ada · Lab");
            let created_text = format!("Created {}", detail.creation_time);
            let picker = ui.global::<CommandPickerState>();
            picker.set_detail(detail);
            picker.set_has_detail(true);
            let y = |label: &str| {
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .unwrap_or_else(|| panic!("{label:?} not found"))
                    .absolute_position()
                    .y
            };
            let (author, created) = (y(author_text), y(&created_text));
            assert!(
                created > author && created - author < 60.0,
                "{author_text}: Author at {author}, Created at {created}"
            );
            y("AUTHORS");
        }
    }

    // -- attach_callbacks (live AppWindow) -----------------------------------------

    use crate::editor::test_support::{test_ui_state, test_ui_window};

    pub(crate) fn make_controller(
        ui: slint::Weak<AppWindow>,
    ) -> (Arc<UiState>, Arc<PipelinesController>) {
        let ui_state = test_ui_state();
        let viewport_controller = Arc::new(ViewportController::new(
            ui.clone(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let object_list_controller = Arc::new(ObjectListController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
        ));
        let template_controller = Arc::new(TemplateController::new(ui.clone(), ui_state.clone()));
        let controller = Arc::new(PipelinesController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
            template_controller,
            crate::editor::test_support::test_focus_controller(
                ui.clone(),
                &ui_state,
                &object_list_controller,
                &viewport_controller,
            ),
        ));
        (ui_state, controller)
    }

    fn add_pipeline(ui_state: &UiState, id: u32) {
        let mut project = ui_state.get_project_write();
        project.add_pipeline(PipelineSettings {
            id: PipelineId(id),
            name: format!("Pipeline {id}"),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
    }

    #[test]
    fn attach_callbacks_auto_preview_toggle_stores_the_flag() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        controller.attach_callbacks();

        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        assert!(*controller.auto_preview_enabled.lock().unwrap());

        ui.global::<PipelinesPanelState>()
            .invoke_auto_preview(false);
        assert!(!*controller.auto_preview_enabled.lock().unwrap());
    }

    #[test]
    fn a_step_number_sets_a_stop_or_a_show_and_again_removes_it() {
        use evanalyzer_cfg::core_types::{BreakKind, BreakPlace, Breakpoint};
        let (ui, ui_state, controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        let [first, last] = [0, 1].map(|i| ui_state.get_project().pipelines[0].steps[i].id);
        panel.invoke_set_step_break(step_id_text(first), 1);
        panel.invoke_set_step_break(step_id_text(last), 2);
        let at = |id, kind| Breakpoint {
            place: BreakPlace::step(PipelineId(1), vec![id]),
            kind,
        };
        assert_eq!(
            controller.breakpoints(),
            [at(first, BreakKind::Stop), at(last, BreakKind::Show)]
        );
        let marks: Vec<i32> = panel.get_step_marks().iter().collect();
        assert_eq!(marks, [1, 2]);
        assert_eq!(panel.get_show_from(), format!("step {last}"));
        let debug = ui.global::<crate::DebugState>();
        assert_eq!((debug.get_stops(), debug.get_shows()), (1, 1));
        assert_eq!(debug.get_marks().row_count(), 2);

        // A Show elsewhere moves it; Stop and Show on one step: the last.
        panel.invoke_set_step_break(step_id_text(first), 2);
        assert_eq!(controller.breakpoints(), [at(first, BreakKind::Show)]);
        // 0 removes it.
        panel.invoke_set_step_break(step_id_text(first), 0);
        assert!(controller.breakpoints().is_empty());
        assert_eq!(panel.get_step_marks().iter().collect::<Vec<i32>>(), [0, 0]);
    }

    #[test]
    fn attach_callbacks_breakpoint_view_mode_forwards_to_the_viewport_controller() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller(ui.as_weak());
        controller.attach_callbacks();

        ui.global::<PipelinesPanelState>()
            .invoke_breakpoint_view_mode_changed(1);
        assert_eq!(
            controller.viewport_controller.breakpoint_view_mode(),
            crate::editor::viewport_controller::BreakpointViewMode::Segmentation
        );
    }

    #[test]
    fn attach_callbacks_toggle_pipeline_flips_enabled_and_resyncs() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline(&ui_state, 1);
        controller.attach_callbacks();

        ui.global::<PipelinesPanelState>().invoke_toggle_pipeline(1);

        let project = ui_state.get_project();
        assert!(
            !project
                .pipelines
                .iter()
                .find(|p| p.id.0 == 1)
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn attach_callbacks_move_pipeline_up_and_down_reorder_the_list() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline(&ui_state, 1);
        add_pipeline(&ui_state, 2);
        controller.attach_callbacks();

        ui.global::<PipelinesPanelState>()
            .invoke_move_pipeline_up(2);
        {
            let project = ui_state.get_project();
            assert_eq!(project.pipelines[0].id, PipelineId(2));
        }

        ui.global::<PipelinesPanelState>()
            .invoke_move_pipeline_down(2);
        let project = ui_state.get_project();
        assert_eq!(project.pipelines[1].id, PipelineId(2));
    }

    #[test]
    fn attach_callbacks_new_pipeline_adds_a_pipeline_with_the_next_free_id() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline(&ui_state, 5);
        controller.attach_callbacks();

        ui.global::<PipelinesPanelState>().invoke_new_pipeline();
        crate::helper::ui_thread::drain_ui_queue();
        ui.global::<PipelineEditState>().invoke_confirm();

        let project = ui_state.get_project();
        assert_eq!(project.pipelines.len(), 2);
        assert!(project.pipelines.iter().any(|p| p.id == PipelineId(6)));
    }

    // -- callbacks + UI sync (via the test UI queue) ---------------------------

    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_cfg::settings::pipeline_command::{all_command_meta, default_command};

    fn step(command_name: &str) -> PipelineStepSettings {
        let meta = all_command_meta()
            .into_iter()
            .find(|m| m.name == command_name)
            .unwrap_or_else(|| panic!("no command {command_name}"));
        PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                default_command(meta.id).unwrap(),
            ),
            note: String::new(),
        }
    }

    fn add_pipeline_with(
        ui_state: &UiState,
        id: u32,
        source: ImageAddress,
        steps: Vec<PipelineStepSettings>,
    ) {
        ui_state.get_project_write().add_pipeline(PipelineSettings {
            id: PipelineId(id),
            name: format!("Pipeline {id}"),
            description: None,
            image_source: source,
            enabled: true,
            steps,
            sections: Vec::new(),
            runs_on: Default::default(),
        });
    }

    /// A window with the controller attached and pipeline `id` selected
    /// (steps synced into `active_commands`), the queue drained.
    fn selected(
        steps: Vec<PipelineStepSettings>,
    ) -> (AppWindow, Arc<UiState>, Arc<PipelinesController>) {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline_with(&ui_state, 1, ImageAddress::Channel(0), steps);
        controller.attach_callbacks();
        controller.sync_pipelines_to_slint();
        let panel = ui.global::<PipelinesPanelState>();
        panel.set_active_pipeline_id(1);
        panel.invoke_select_pipeline(1);
        drain_ui_queue();
        (ui, ui_state, controller)
    }

    fn step_names(ui_state: &UiState, id: u32) -> Vec<String> {
        let project = ui_state.get_project();
        project
            .pipelines
            .iter()
            .find(|p| p.id.0 == id)
            .unwrap()
            .steps
            .iter()
            .map(|s| s.command().unwrap().name().to_string())
            .collect()
    }

    fn active_dialog(ui: &AppWindow) -> DialogType {
        ui.global::<GlobalAppState>().get_active_dialog()
    }

    // ---- advanced settings ----

    fn def(name: &str, value: &str, default: &str, advanced: bool) -> ParameterDef {
        ParameterDef {
            name: name.into(),
            display_name: name.into(),
            description: String::new(),
            value: value.into(),
            param_type: CfgParamType::Number,
            options: vec![],
            min: 0.0,
            max: 0.0,
            step: 1.0,
            groups: vec![],
            default_value: default.into(),
            advanced,
            option_advanced: vec![],
            option_keys: &[],
            unit_of: &[],
            section: String::new(),
        }
    }

    #[test]
    fn the_settings_with_advanced_options_are_named_for_the_open_section() {
        let mut partners = def("multiplicity", "All", "All", false);
        partners.display_name = "Partners".into();
        partners.options = vec!["All".into(), "Best".into(), "Selected".into()];
        partners.option_advanced = vec![false, false, true];
        let mut plain = def("rule", "a", "a", false);
        plain.option_advanced = vec![false, false];
        let advanced_itself = {
            let mut p = def("mode", "x", "x", true);
            p.option_advanced = vec![false, true];
            p
        };
        assert_eq!(
            advanced_options_in(&[partners, plain, advanced_itself]),
            "Partners",
            "a setting that is advanced itself shows in the section anyway"
        );
    }

    #[test]
    fn advanced_stats_count_advanced_settings_and_changed_ones_also_in_list_entries() {
        let mut group = def("thresholds", "", "", false);
        group.groups = vec![vec![
            def("unit", "%", "bit", true),
            def("method", "Li", "Manual", false),
        ]];
        let params = vec![
            def("min_size", "5", "0", false), // basic: not counted
            def("max_feret", "9", "9", true), // advanced, at default
            def("min_feret", "3", "0", true), // advanced, changed
            def("unknown", "3", "", true),    // no default known: not "changed"
            group,
        ];
        assert_eq!(advanced_stats(&params), (4, 2));
    }

    #[test]
    fn the_short_description_is_the_first_paragraph_on_one_line() {
        assert_eq!(
            short_description("The radius\nin pixels.\n\nLarger values are slower."),
            "The radius in pixels."
        );
        assert_eq!(short_description("\n\nOnly this."), "Only this.");
        assert_eq!(short_description(""), "");
    }

    #[test]
    fn settings_are_ordered_by_section_with_a_header_where_each_starts() {
        let in_section = |name: &str, section: &str| ParameterDef {
            section: section.into(),
            ..def(name, "", "", false)
        };
        let ordered = order_by_section(vec![
            in_section("radius", "Detection"),
            in_section("channel", ""),
            in_section("min_size", "Filtering"),
            in_section("sigma", "Detection"),
            in_section("output", ""),
        ]);
        let names: Vec<&str> = ordered.iter().map(|p| p.name.as_str()).collect();
        // No section first, then each in the order it first appears; the
        // settings of a section keep their order.
        assert_eq!(names, ["channel", "output", "radius", "sigma", "min_size"]);
        assert_eq!(
            section_headers(&ordered),
            ["", "", "Detection", "", "Filtering"]
        );
        // Without sections: no headers, order unchanged.
        let plain = order_by_section(vec![def("a", "", "", false), def("b", "", "", false)]);
        assert_eq!(section_headers(&plain), ["", ""]);
        assert_eq!(plain[0].name, "a");
    }

    #[test]
    fn advanced_dropdown_options_count_toward_the_advanced_row() {
        // A step whose only advanced items are two dropdown options still
        // gets the row - otherwise those options could never be shown.
        let mut dropdown = def("method", "Common", "Common", false);
        dropdown.options = vec!["Common".into(), "Rare".into(), "Exotic".into()];
        dropdown.option_advanced = vec![false, true, true];
        assert_eq!(advanced_stats(&[dropdown.clone()]), (2, 0));

        // Selecting one doesn't make it "changed": it stays visible.
        dropdown.value = "Rare".into();
        assert_eq!(advanced_stats(&[dropdown]), (2, 0));
    }

    #[test]
    fn collapsed_display_drops_advanced_entry_fields_and_options_but_keeps_the_selected_one() {
        let mut dropdown = def("method", "Rare", "Common", false);
        dropdown.options = vec!["Common".into(), "Rare".into(), "Exotic".into()];
        dropdown.option_advanced = vec![false, true, true];
        let mut group = def("thresholds", "", "", false);
        group.groups = vec![vec![
            def("unit", "bit", "bit", true),
            def("min", "0", "0", false),
        ]];

        let collapsed = filter_for_display(vec![dropdown.clone(), group.clone()], false);
        assert_eq!(
            collapsed[0].options,
            ["Common", "Rare"],
            "selected advanced option stays"
        );
        let fields: Vec<&str> = collapsed[1].groups[0]
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(fields, ["min"]);

        let expanded = filter_for_display(vec![dropdown, group], true);
        assert_eq!(expanded[0].options.len(), 3);
        assert_eq!(expanded[1].groups[0].len(), 2);
    }

    fn ui_names(list: &ModelRc<CommandParameter>) -> Vec<String> {
        (0..list.row_count())
            .filter_map(|i| list.row_data(i))
            .map(|p| p.name.to_string())
            .collect()
    }

    /// The (basic, advanced) top-level setting names a command declares - so
    /// these tests follow whatever split the command currently uses.
    fn declared_split(command_name: &str) -> (Vec<String>, Vec<String>) {
        let params = step(command_name).command().unwrap().to_parameters();
        let names = |advanced: bool| {
            params
                .iter()
                .filter(|p| p.advanced == advanced)
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        (names(false), names(true))
    }

    #[test]
    fn a_step_shows_its_basic_settings_and_counts_the_advanced_ones() {
        let (ui, _ui_state, _controller) = selected(vec![step("ClassifyObjects")]);
        let cmd = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap();
        let (basic, advanced) = declared_split("ClassifyObjects");
        assert!(!advanced.is_empty());
        assert_eq!(ui_names(&cmd.parameters), basic);
        assert_eq!(cmd.advanced_parameters.row_count(), 0, "collapsed");
        let expected = advanced_stats(&step("ClassifyObjects").command().unwrap().to_parameters());
        assert_eq!(
            (cmd.advanced_count as usize, cmd.advanced_changed as usize),
            expected
        );
        assert_eq!(expected.1, 0, "a fresh step has nothing changed");
    }

    #[test]
    fn changing_a_hidden_advanced_setting_shows_up_as_changed() {
        let (ui, _ui_state, _controller) = selected(vec![step("ClassifyObjects")]);
        let panel = ui.global::<PipelinesPanelState>();
        // An advanced setting (solidity, kept advanced) set off its default.
        let (_, advanced) = declared_split("ClassifyObjects");
        assert!(advanced.contains(&"min_solidity".to_string()));
        panel.invoke_param_changed(0, "min_solidity".into(), "0.5".into());
        assert_eq!(
            panel
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .advanced_changed,
            1
        );
    }

    #[test]
    fn expanding_shows_the_advanced_settings_below_and_always_show_applies_to_every_step() {
        let (ui, _ui_state, _controller) = selected(vec![step("ClassifyObjects"), step("Voronoi")]);
        let panel = ui.global::<PipelinesPanelState>();
        let commands = || panel.get_active_commands();

        panel.invoke_toggle_advanced(commands().row_data(0).unwrap().id);
        drain_ui_queue();
        let classify = commands().row_data(0).unwrap();
        assert!(classify.show_advanced);
        let (basic, advanced) = declared_split("ClassifyObjects");
        assert_eq!(ui_names(&classify.advanced_parameters), advanced);
        assert_eq!(
            ui_names(&classify.parameters),
            basic,
            "basic settings stay on top"
        );
        assert_eq!(
            commands()
                .row_data(1)
                .unwrap()
                .advanced_parameters
                .row_count(),
            0
        );

        panel.invoke_always_show_advanced_toggled(true);
        drain_ui_queue();
        assert!(panel.get_always_show_advanced());
        assert!(
            _ui_state.load_app_settings().always_show_advanced_settings,
            "remembered in the user settings"
        );
        let voronoi = commands().row_data(1).unwrap();
        let (_, advanced) = declared_split("Voronoi");
        assert!(!advanced.is_empty());
        assert_eq!(ui_names(&voronoi.advanced_parameters), advanced);
    }

    #[test]
    fn advanced_fields_inside_threshold_entries_follow_the_section() {
        let mut threshold = step("Threshold");
        if let PipelineCommand::Threshold(s) = threshold.command_mut().unwrap() {
            s.thresholds.push(Default::default());
        }
        let (ui, _ui_state, _controller) = selected(vec![threshold]);
        let panel = ui.global::<PipelinesPanelState>();
        let entry_fields = || {
            let p = ui_param(&ui, 0, "thresholds");
            let fields = p.group_items.row_data(0).unwrap().fields;
            (0..fields.row_count())
                .filter_map(|i| fields.row_data(i))
                .map(|f| f.name.to_string())
                .collect::<Vec<_>>()
        };
        assert!(!entry_fields().contains(&"unit".to_string()));
        assert!(!entry_fields().contains(&"value_source".to_string()));
        assert_eq!(
            panel
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .advanced_count,
            3,
            "unit, value source and the measurement's ID"
        );

        panel.invoke_toggle_advanced(panel.get_active_commands().row_data(0).unwrap().id);
        drain_ui_queue();
        assert!(entry_fields().contains(&"unit".to_string()));
        assert!(entry_fields().contains(&"value_source".to_string()));
    }

    fn ui_param(ui: &AppWindow, step_idx: usize, name: &str) -> CommandParameter {
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let cmd = commands.row_data(step_idx).expect("step in UI model");
        let params = cmd.parameters.clone();
        (0..params.row_count())
            .filter_map(|i| params.row_data(i))
            .find(|p| p.name.as_str() == name)
            .unwrap_or_else(|| panic!("no UI parameter {name}"))
    }

    /// A model file: a safetensors header only (no tensors), with
    /// EVAnalyzer's metadata - what the card reads.
    fn model_file(dir: &Path, arch: &str, name: &str) -> PathBuf {
        let header = serde_json::json!({ "__metadata__": {
            "evanalyzer_arch": arch,
            "arch_version": "1",
            "config": "{}",
            "name": name,
            "description": "Nuclei in fluorescence",
            "license": "CC-BY-4.0",
        }})
        .to_string();
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend(header.as_bytes());
        let path = dir.join(format!("{name}.safetensors"));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// A U-Net step with a U-Net model: its card below the file field. A
    /// StarDist step with the same file: an amber box naming the step that
    /// runs it, and a warning in the step's badge. A file that's no model:
    /// a red box and an error.
    #[test]
    fn an_ai_steps_model_file_gets_a_card_or_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let shark = model_file(dir.path(), "unet2d", "shark");
        let junk = dir.path().join("cpsam.pt");
        std::fs::write(&junk, b"PK\x03\x04 not a model").unwrap();
        let with_model = |name: &str, path: &Path| {
            let mut s = step(name);
            match s.command_mut().unwrap() {
                PipelineCommand::UNet(c) => c.model_path = path.to_path_buf(),
                PipelineCommand::Stardist(c) => c.model_path = path.to_path_buf(),
                _ => unreachable!(),
            }
            s
        };
        let (ui, _ui_state, _controller) = selected(vec![
            with_model("AI UNet Segmentation", &shark),
            with_model("AI Stardist Segmentation", &shark),
            with_model("AI Stardist Segmentation", &junk),
        ]);

        let card = ui_param(&ui, 0, "model_path");
        assert_eq!(card.model_card.kind, "U-Net");
        assert_eq!(card.model_card.name, "shark");
        assert_eq!(card.model_card.description, "Nuclei in fluorescence");
        assert_eq!(card.model_card.details, "CC-BY-4.0");
        assert_eq!(card.problem, "");

        let wrong = ui_param(&ui, 1, "model_path");
        assert_eq!(wrong.model_card.kind, "");
        assert_eq!(wrong.model_card.problem, 1, "a warning");
        assert_eq!(wrong.model_card.heading, "U-Net");
        assert_eq!(wrong.model_card.aside, "· not for this step");
        assert_eq!(
            wrong.model_card.text,
            "This step runs StarDist 2D models. shark is a U-Net - it runs in AI UNet Segmentation."
        );
        // The box says it - not a line below the field as well.
        assert_eq!(wrong.problem, "");

        let not_a_model = ui_param(&ui, 2, "model_path");
        assert_eq!(not_a_model.model_card.problem, 2, "an error");
        assert_eq!(not_a_model.model_card.heading, "Not an EVAnalyzer model");

        // The step's badge counts it: none, a warning, an error.
        let steps = ui.global::<PipelinesPanelState>().get_active_commands();
        let badge = |i: usize| steps.row_data(i).unwrap().model_problem;
        assert_eq!((badge(0), badge(1), badge(2)), (0, 1, 2));
    }

    /// Choosing another file for the step: the card and the warning follow
    /// it at once - a U-Net file in the StarDist step warns, its own file
    /// gets the card back.
    #[test]
    fn a_new_model_file_gets_its_card_or_warning_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let stardist = model_file(dir.path(), "stardist2d", "versatile");
        let shark = model_file(dir.path(), "unet2d", "shark");
        let mut s = step("AI Stardist Segmentation");
        let PipelineCommand::Stardist(c) = s.command_mut().unwrap() else {
            unreachable!()
        };
        c.model_path = stardist.clone();
        let (ui, _ui_state, _controller) = selected(vec![s]);
        assert_eq!(
            ui_param(&ui, 0, "model_path").model_card.kind,
            "StarDist 2D"
        );

        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_param_changed(
            0,
            "model_path".into(),
            shark.to_string_lossy().as_ref().into(),
        );
        drain_ui_queue();
        let wrong = ui_param(&ui, 0, "model_path");
        assert_eq!(wrong.model_card.kind, "");
        assert_eq!(wrong.model_card.problem, 1);
        assert_eq!(wrong.model_card.heading, "U-Net");
        let step = panel.get_active_commands().row_data(0).unwrap();
        assert_eq!(step.model_problem, 1);

        panel.invoke_param_changed(
            0,
            "model_path".into(),
            stardist.to_string_lossy().as_ref().into(),
        );
        drain_ui_queue();
        let fits = ui_param(&ui, 0, "model_path");
        assert_eq!(fits.model_card.kind, "StarDist 2D");
        assert_eq!(fits.model_card.problem, 0);
        assert_eq!(
            panel
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .model_problem,
            0
        );
    }

    /// Switching the unit keeps the number; the range the field takes is the
    /// unit's (0.3 µm is below the smallest width in pixels).
    #[test]
    fn switching_the_unit_keeps_the_number_and_takes_the_units_range() {
        let (ui, _ui_state, _controller) = selected(vec![step("Vesselness")]);
        let panel = ui.global::<PipelinesPanelState>();
        let change = |name: &str, value: &str| {
            panel.invoke_param_changed(0, name.into(), value.into());
            drain_ui_queue();
            ui_param(&ui, 0, "min_width")
        };
        change("max_width", "5");
        let px = change("min_width", "3");
        assert_eq!((px.value.as_str(), px.min, px.max), ("3", 0.5, 1000.0));
        let um = change("width_unit", "µm");
        assert_eq!((um.value.as_str(), um.min, um.max), ("3", 0.001, 1000.0));
        let nm = change("width_unit", "nm");
        assert_eq!((nm.value.as_str(), nm.min, nm.max), ("3", 0.5, 1_000_000.0));
        assert_eq!(ui_param(&ui, 0, "width_unit").value, "nm");
    }

    #[test]
    fn selecting_a_pipeline_pushes_its_steps_name_and_counts_to_the_ui() {
        let (ui, _ui_state, _controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(panel.get_active_pipeline_name(), "Pipeline 1");
        assert_eq!(panel.get_active_pipeline_image_source(), "Channel 0");
        let commands = panel.get_active_commands();
        assert_eq!(commands.row_count(), 2);
        assert_eq!(commands.row_data(1).unwrap().name, "Colocalize Objects");
        assert_eq!(panel.get_total_enabled_steps(), 2);
        let pipelines = panel.get_pipelines();
        assert_eq!(pipelines.row_count(), 1);
        assert_eq!(pipelines.row_data(0).unwrap().total_step_count, 2);
        assert_eq!(panel.get_enabled_pipeline_count(), 1);
    }

    #[test]
    fn selecting_an_unknown_pipeline_shows_an_empty_step_list() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>()
            .invoke_select_pipeline(99);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(panel.get_active_commands().row_count(), 0);
        assert_eq!(panel.get_active_pipeline_name(), "");
    }

    #[test]
    fn pipeline_list_shows_each_image_source_kind() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline_with(&ui_state, 1, ImageAddress::Scratchpad, vec![]);
        add_pipeline_with(
            &ui_state,
            2,
            ImageAddress::Memory(MemoryId::PipelineContext(3)),
            vec![],
        );
        add_pipeline_with(
            &ui_state,
            3,
            ImageAddress::Memory(MemoryId::ProjectCache(4)),
            vec![],
        );
        add_pipeline_with(&ui_state, 4, ImageAddress::Channel(2), vec![]);
        controller.sync_pipelines_to_slint();
        drain_ui_queue();
        let pipelines = ui.global::<PipelinesPanelState>().get_pipelines();
        let sources: Vec<String> = (0..pipelines.row_count())
            .map(|i| pipelines.row_data(i).unwrap().image_source.to_string())
            .collect();
        assert_eq!(
            sources,
            // A start from a memory slot reads the shared one, either kind.
            ["Scratchpad", "Shared[3]", "Shared[4]", "Channel 2"]
        );
    }

    #[test]
    fn new_pipeline_opens_the_edit_dialog_prefilled_for_it() {
        let (ui, ui_state, _controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_new_pipeline();
        drain_ui_queue();
        let edit = ui.global::<PipelineEditState>();
        assert_eq!(edit.get_pipeline_id(), 2);
        assert_eq!(edit.get_new_at(), 1, "a new one, at the end");
        assert_eq!(edit.get_pipeline_name(), "Pipeline 2");
        assert_eq!(edit.get_source_type(), 2, "channel source");
        assert_eq!(active_dialog(&ui), DialogType::PipelineEdit);
        assert_eq!(
            ui_state.get_project().pipelines.len(),
            1,
            "not made before Add"
        );

        edit.invoke_confirm();
        drain_ui_queue();
        assert_eq!(ui_state.get_project().pipelines.len(), 2);
        assert_eq!(edit.get_new_at(), -1);
        assert_eq!(
            ui.global::<PipelinesPanelState>().get_active_pipeline_id(),
            2
        );
    }

    #[test]
    fn a_new_pipeline_cancelled_is_not_made() {
        let (ui, ui_state, _controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_insert_pipeline(0);
        drain_ui_queue();
        let edit = ui.global::<PipelineEditState>();
        assert_eq!(edit.get_new_at(), 0);
        edit.invoke_cancel();
        drain_ui_queue();
        assert_eq!(ui_state.get_project().pipelines.len(), 1);
        assert_eq!(edit.get_new_at(), -1);
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn a_new_pipeline_is_made_where_it_was_inserted_with_its_name_and_source() {
        let (ui, ui_state, _controller) = selected(vec![]);
        let panel = ui.global::<PipelinesPanelState>();
        let edit = ui.global::<PipelineEditState>();
        panel.invoke_insert_pipeline(0);
        drain_ui_queue();
        edit.set_pipeline_name("Nuclei".into());
        edit.set_source_type(3);
        edit.invoke_confirm();
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(project.pipelines.len(), 2);
        assert_eq!(project.pipelines[0].name, "Nuclei");
        assert_eq!(project.pipelines[0].image_source, ImageAddress::None);
    }

    fn add_images(ui_state: &UiState, names: &[&str]) {
        let mut project = ui_state.get_project_write();
        for name in names {
            let entry = ImageEntry {
                rel_path: PathBuf::from(name),
                ..Default::default()
            };
            Arc::make_mut(&mut project.images.list.0).insert(name.into(), Arc::new(entry));
        }
    }

    /// The edit dialog's "Runs on": the groups of the images list to tick,
    /// kept with Save, then a heading over the pipeline.
    #[test]
    fn a_pipeline_is_set_to_run_on_some_groups_in_the_edit_dialog() {
        use evanalyzer_cfg::settings::pipeline_settings::RunsOn;
        let (ui, ui_state, _controller) = selected(vec![]);
        add_images(
            &ui_state,
            &["control_01.tif", "control_02.tif", "sample_01.tif"],
        );
        let panel = ui.global::<PipelinesPanelState>();
        let edit = ui.global::<PipelineEditState>();
        panel.invoke_pipeline_more(1);
        assert_eq!(edit.get_runs_on(), 0);
        assert!(edit.get_runs_on_valid());

        edit.invoke_runs_on_picked(2);
        assert!(!edit.get_runs_on_valid(), "none ticked yet");
        let labels: Vec<_> = edit.get_runs_on_rows().iter().map(|r| r.label).collect();
        assert_eq!(labels, ["control", "sample"]);
        edit.invoke_runs_on_searched("SAM".into());
        assert_eq!(edit.get_runs_on_rows().row_count(), 1);
        edit.invoke_runs_on_picked(2);
        assert_eq!(edit.get_runs_on_query(), "");
        edit.invoke_runs_on_ticked("control".into(), true);
        assert_eq!(edit.get_runs_on_summary(), "Runs on 2 of 3 images");
        edit.invoke_confirm();
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().pipelines[0].runs_on,
            RunsOn::Groups(["control".to_string()].into())
        );
        let row = panel.get_pipelines().row_data(0).unwrap();
        assert_eq!((row.band.as_str(), row.band_starts), ("Only control", true));

        // The images lost the group: a problem, found without an edit.
        ui_state.get_project_write().images.list = Default::default();
        add_images(&ui_state, &["sample_01.tif"]);
        panel.invoke_images_regrouped(false);
        drain_ui_queue();
        assert_eq!(panel.get_project_problem_errors(), 1);

        panel.invoke_pipeline_more(1);
        edit.invoke_runs_on_picked(0);
        edit.invoke_confirm();
        drain_ui_queue();
        assert!(ui_state.get_project().pipelines[0].runs_on.is_every_image());
        assert_eq!(panel.get_pipelines().row_data(0).unwrap().band, "");
    }

    #[test]
    fn pipeline_more_fills_the_edit_dialog_for_every_source_kind() {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline_with(&ui_state, 1, ImageAddress::Scratchpad, vec![]);
        add_pipeline_with(
            &ui_state,
            2,
            ImageAddress::Memory(MemoryId::PipelineContext(3)),
            vec![],
        );
        add_pipeline_with(
            &ui_state,
            3,
            ImageAddress::Memory(MemoryId::ProjectCache(4)),
            vec![],
        );
        add_pipeline_with(&ui_state, 4, ImageAddress::Channel(2), vec![]);
        controller.attach_callbacks();
        let edit = ui.global::<PipelineEditState>();
        let panel = ui.global::<PipelinesPanelState>();
        for (id, expected) in [
            (1, (0, 1, 0)),
            (2, (1, 3, 0)),
            (3, (1, 4, 0)),
            (4, (2, 1, 2)),
        ] {
            panel.invoke_pipeline_more(id);
            assert_eq!(
                (
                    edit.get_source_type(),
                    edit.get_source_slot(),
                    edit.get_source_channel()
                ),
                expected,
                "pipeline {id}"
            );
            assert_eq!(edit.get_pipeline_name(), format!("Pipeline {id}").as_str());
        }
        assert_eq!(active_dialog(&ui), DialogType::PipelineEdit);

        // Unknown pipeline: dialog state untouched.
        edit.set_pipeline_id(-5);
        panel.invoke_pipeline_more(42);
        assert_eq!(edit.get_pipeline_id(), -5);
    }

    #[test]
    fn edit_dialog_confirm_renames_and_changes_the_source() {
        let (ui, ui_state, _controller) = selected(vec![]);
        let edit = ui.global::<PipelineEditState>();
        for (stype, slot, channel, expected, shown) in [
            (0, 1, 0, ImageAddress::Scratchpad, "Scratchpad"),
            (
                1,
                0,
                0,
                ImageAddress::Memory(MemoryId::ProjectCache(1)),
                "Shared[1]",
            ),
            (2, 1, 3, ImageAddress::Channel(3), "Channel 3"),
            (3, 1, 0, ImageAddress::None, "None"),
        ] {
            ui.global::<GlobalAppState>()
                .set_active_dialog(DialogType::PipelineEdit);
            edit.set_pipeline_id(1);
            edit.set_pipeline_name("Nuclei".into());
            edit.set_source_type(stype);
            edit.set_source_slot(slot);
            edit.set_source_channel(channel);
            edit.invoke_confirm();
            let project = ui_state.get_project();
            assert_eq!(project.pipelines[0].name, "Nuclei");
            assert_eq!(project.pipelines[0].image_source, expected);
            drop(project);
            // It's the active pipeline: the "EDITING" bar follows at once.
            let panel = ui.global::<PipelinesPanelState>();
            assert_eq!(panel.get_active_pipeline_name(), "Nuclei");
            assert_eq!(panel.get_active_pipeline_image_source(), shown);
            assert_eq!(active_dialog(&ui), DialogType::None);
        }
        assert!(ui_state.is_dirty());
    }

    #[test]
    fn edit_dialog_confirm_of_another_pipeline_leaves_the_editing_bar_alone() {
        let (ui, ui_state, _controller) = selected(vec![]);
        add_pipeline_with(&ui_state, 2, ImageAddress::Channel(0), vec![]);
        let edit = ui.global::<PipelineEditState>();
        edit.set_pipeline_id(2);
        edit.set_pipeline_name("".into());
        edit.set_source_type(7); // unknown kind: default source
        edit.invoke_confirm();
        assert_eq!(
            ui_state.get_project().pipelines[1].image_source,
            ImageAddress::default()
        );
        assert_eq!(
            ui.global::<PipelinesPanelState>()
                .get_active_pipeline_name(),
            "Pipeline 1"
        );
    }

    #[test]
    fn dialog_cancel_buttons_just_close_their_dialog() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        let close = |open: DialogType, cancel: &dyn Fn()| {
            ui.global::<GlobalAppState>().set_active_dialog(open);
            cancel();
            assert_eq!(active_dialog(&ui), DialogType::None, "{open:?}");
        };
        close(DialogType::PipelineEdit, &|| {
            ui.global::<PipelineEditState>().invoke_cancel()
        });
        close(DialogType::PipelineDeleteConfirm, &|| {
            ui.global::<PipelineDeleteConfirmState>().invoke_cancel()
        });
        close(DialogType::CommandSelectionDialog, &|| {
            ui.global::<CommandPickerState>().invoke_cancel()
        });
        close(DialogType::RunAnalysisConfirm, &|| {
            ui.global::<RunAnalysisState>().invoke_cancel()
        });
        assert_eq!(step_names(&ui_state, 1), ["Threshold"], "nothing changed");
    }

    #[test]
    fn a_steps_card_state_and_breakpoint_stay_with_it_when_a_step_above_is_removed() {
        let (ui, ui_state, _controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        let second = ui_state.get_project().pipelines[0].steps[1].id;
        // Expand the second step and put the breakpoint on it.
        let commands = panel.get_active_commands();
        let mut cmd = commands.row_data(1).unwrap();
        assert_eq!(cmd.step_id, step_id_text(second));
        cmd.expanded = true;
        commands.set_row_data(1, cmd);
        panel.invoke_set_step_break(step_id_text(second), 1);

        panel.invoke_remove_step(0);
        drain_ui_queue();

        let first = panel.get_active_commands().row_data(0).unwrap();
        assert_eq!(first.step_id, step_id_text(second), "it moved up");
        assert!(first.expanded, "and is still expanded");
        assert_eq!(panel.get_step_marks().iter().collect::<Vec<i32>>(), [1]);
    }

    /// "Group into section" makes a section over the chosen steps: its
    /// first step carries the header, folded only the header shows; the
    /// eye switches its steps, Alt ↓ at its edge takes a step out, and
    /// ungrouped the steps stay.
    #[test]
    fn a_section_is_grouped_folded_switched_and_ungrouped_from_the_panel() {
        let (ui, ui_state, _controller) = selected(vec![
            step("Threshold"),
            step("Colocalize Objects"),
            step("Threshold"),
            step("Colocalize Objects"),
        ]);
        let panel = ui.global::<PipelinesPanelState>();
        let dialog = ui.global::<SectionEditState>();
        let rows = || -> Vec<(i32, bool, bool)> {
            drain_ui_queue();
            panel
                .get_active_commands()
                .iter()
                .map(|c| (c.section, c.section_first, c.section_folded))
                .collect()
        };

        panel.invoke_group_into_section(1);
        assert_eq!(active_dialog(&ui), DialogType::SectionEdit);
        assert_eq!((dialog.get_from_step(), dialog.get_to_step()), (1, 1));
        // A title is needed.
        dialog.set_to_step(2);
        dialog.invoke_confirm();
        assert_ne!(dialog.get_error(), "");
        dialog.set_title("Objects".into());
        dialog.set_note("the blobs".into());
        dialog.invoke_confirm();
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(
            rows(),
            [
                (-1, false, false),
                (0, true, false),
                (0, false, false),
                (-1, false, false)
            ]
        );
        let header = panel.get_active_commands().row_data(1).unwrap();
        assert_eq!(
            (header.section_title.as_str(), header.section_note.as_str()),
            ("Objects", "the blobs")
        );
        assert_eq!((header.section_count, header.section_enabled), (2, 2));

        panel.invoke_toggle_section_fold(0);
        assert!(rows()[1].2 && rows()[2].2, "folded");
        panel.invoke_toggle_section_fold(0);
        assert!(!rows()[1].2);

        // The eye: all off, then all on again.
        panel.invoke_toggle_section_enabled(0);
        drain_ui_queue();
        let enabled = |ui_state: &Arc<UiState>| -> Vec<bool> {
            ui_state.get_project().pipelines[0]
                .steps
                .iter()
                .map(|s| s.enabled)
                .collect()
        };
        assert_eq!(enabled(&ui_state), [true, false, false, true]);
        panel.invoke_toggle_section_enabled(0);
        drain_ui_queue();
        assert_eq!(enabled(&ui_state), [true; 4]);

        // Its last step down: out of the section, in place.
        assert_eq!(panel.invoke_move_step(2, 1), 2);
        assert_eq!(rows()[2].0, -1);

        // Edit: the title and the steps.
        panel.invoke_edit_section(0);
        assert_eq!(dialog.get_title(), "Objects");
        dialog.set_title("All".into());
        dialog.set_from_step(0);
        dialog.set_to_step(3);
        dialog.invoke_confirm();
        assert_eq!(rows().iter().filter(|r| r.0 == 0).count(), 4);

        panel.invoke_ungroup_section(0);
        assert!(rows().iter().all(|r| r.0 == -1));
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 4);
    }

    #[test]
    fn a_step_note_is_kept_trimmed_and_shown_on_one_line() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold"), step("Watershed")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_set_step_note(1, "  Splits touching nuclei\nTuned on image 2 \n".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(
            project.pipelines[0].steps[1].note,
            "Splits touching nuclei\nTuned on image 2"
        );
        assert_eq!(project.pipelines[0].steps[0].note, "");
        drop(project);
        let row = panel.get_active_commands().row_data(1).unwrap();
        assert_eq!(row.note, "Splits touching nuclei\nTuned on image 2");
        assert_eq!(row.note_line, "Splits touching nuclei Tuned on image 2");

        // Empty removes it.
        panel.invoke_set_step_note(1, "   ".into());
        drain_ui_queue();
        assert_eq!(ui_state.get_project().pipelines[0].steps[1].note, "");
        assert_eq!(
            panel.get_active_commands().row_data(1).unwrap().note_line,
            ""
        );
    }

    #[test]
    fn removing_a_step_drops_its_breakpoints() {
        let (ui, ui_state, controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        let last = ui_state.get_project().pipelines[0].steps[1].id;
        panel.invoke_set_step_break(step_id_text(last), 1);
        assert_eq!(controller.breakpoints().len(), 1);

        // The highest number is free again - a new step may get it.
        panel.invoke_remove_step(1);
        drain_ui_queue();

        assert!(controller.breakpoints().is_empty());
        assert_eq!(panel.get_step_marks().iter().collect::<Vec<i32>>(), [0]);
    }

    #[test]
    fn a_module_step_shows_as_a_card_with_the_modules_name() {
        let module = PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
            enabled: true,
            content: StepContent::Module(evanalyzer_cfg::settings::modules::ModuleInstance {
                key: "CELL_RECONSTRUCTION".into(),
                values: Default::default(),
            }),
            note: String::new(),
        };
        let (ui, ui_state, controller) = selected(vec![step("Threshold"), module]);
        ui_state.get_project_write().modules.push(
            evanalyzer_cfg::settings::modules::ModuleDefinition {
                key: "CELL_RECONSTRUCTION".into(),
                meta: evanalyzer_cfg::settings::meta_data::MetaData {
                    name: "Cell reconstruction".into(),
                    ..Default::default()
                },
                classes: vec![],
                steps: Vec::new(),
                parameters: Vec::new(),
                origin: None,
            },
        );
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();

        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(1)
            .unwrap();
        assert_eq!(card.name, "Cell reconstruction");
        assert_eq!(card.summary, "Module");
        assert_eq!(card.parameters.row_count(), 0);
    }

    #[test]
    fn a_module_card_shows_the_modules_parameters_and_edits_the_instance() {
        use evanalyzer_cfg::settings::modules::{
            ModuleDefinition, ModuleInstance, ModuleParameterDef, ParamBinding, ParamValue,
        };
        use evanalyzer_cfg::settings::pipeline_command_settings::BlurSettings;
        let module = PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(2),
            enabled: true,
            content: StepContent::Module(ModuleInstance {
                key: "SMOOTH".into(),
                values: Default::default(),
            }),
            note: String::new(),
        };
        let (ui, ui_state, controller) = selected(vec![module]);
        ui_state.get_project_write().modules.push(ModuleDefinition {
            key: "SMOOTH".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId(1),
                enabled: true,
                content: StepContent::Command(PipelineCommand::Blur(BlurSettings::default())),
                note: String::new(),
            }],
            parameters: vec![ModuleParameterDef {
                key: ModuleParamKey::from("1"),
                label: "Smoothing".into(),
                description: String::new(),
                section: String::new(),
                default: ParamValue::Int(3),
                bindings: vec![ParamBinding {
                    step: evanalyzer_cfg::core_types::StepId(1),
                    param: "kernel_size".into(),
                }],
            }],
            origin: None,
        });
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();

        let card = |ui: &AppWindow| {
            ui.global::<PipelinesPanelState>()
                .get_active_commands()
                .row_data(0)
                .unwrap()
        };
        let parameter = card(&ui).parameters.row_data(0).unwrap();
        assert_eq!(parameter.display_name, "Smoothing");
        assert_eq!(parameter.value, "3");

        ui.global::<PipelinesPanelState>()
            .invoke_param_changed(0, "1".into(), "5".into());
        drain_ui_queue();
        let StepContent::Module(instance) = &ui_state.get_project().pipelines[0].steps[0].content
        else {
            panic!("still a module");
        };
        assert_eq!(
            instance.values[&ModuleParamKey::from("1")],
            ParamValue::Int(5)
        );
        assert_eq!(card(&ui).parameters.row_data(0).unwrap().value, "5");
    }

    #[test]
    fn a_module_parameter_in_a_section_shows_its_header_on_the_card() {
        use evanalyzer_cfg::settings::modules::{
            ModuleDefinition, ModuleInstance, ModuleParameterDef, ParamBinding, ParamValue,
        };
        use evanalyzer_cfg::settings::pipeline_command_settings::BlurSettings;
        let module = PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(2),
            enabled: true,
            content: StepContent::Module(ModuleInstance {
                key: "SMOOTH".into(),
                values: Default::default(),
            }),
            note: String::new(),
        };
        let (ui, ui_state, controller) = selected(vec![module]);
        let parameter = |key: &str, label: &str, section: &str| ModuleParameterDef {
            key: ModuleParamKey::from(key),
            label: label.into(),
            description: String::new(),
            section: section.into(),
            default: ParamValue::Int(3),
            bindings: vec![ParamBinding {
                step: evanalyzer_cfg::core_types::StepId(1),
                param: "kernel_size".into(),
            }],
        };
        ui_state.get_project_write().modules.push(ModuleDefinition {
            key: "SMOOTH".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId(1),
                enabled: true,
                content: StepContent::Command(PipelineCommand::Blur(BlurSettings::default())),
                note: String::new(),
            }],
            parameters: vec![
                parameter("1", "Smoothing", "Filtering"),
                parameter("2", "Size", ""),
            ],
            origin: None,
        });
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();

        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap();
        let shown: Vec<(String, String, String)> = card
            .parameters
            .iter()
            .map(|p| {
                (
                    p.display_name.to_string(),
                    p.section_header.to_string(),
                    p.section.to_string(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("Size".into(), "".into(), "".into()),
                ("Smoothing".into(), "Filtering".into(), "Filtering".into()),
            ]
        );
        let sections: Vec<String> = card.sections.iter().map(|s| s.to_string()).collect();
        assert_eq!(sections, ["", "Filtering"]);
    }

    #[test]
    fn the_expand_button_opens_the_steps_settings_dialog() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        let step_id = panel.get_active_commands().row_data(0).unwrap().step_id;
        panel.invoke_open_step_settings(step_id.clone());
        assert_eq!(panel.get_settings_step_id(), step_id);
        assert_eq!(
            ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::StepSettings
        );
        assert!(
            panel
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .show_advanced,
            "its advanced settings are there to pick and search"
        );
    }

    fn command_id(name: &str) -> i32 {
        all_command_meta()
            .into_iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no command {name}"))
            .id
    }

    /// The AI assistant's "+": after the selected step, which the new one
    /// becomes (the next goes after it), ringed; its Undo takes it out as
    /// an undo step of its own.
    #[test]
    fn the_assistant_s_plus_adds_after_the_selected_step_and_undo_takes_it_out() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold"), step("Watershed")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_select_step(0);
        assert_eq!(
            panel.get_insert_after(),
            0,
            "the cursor follows the selection"
        );
        let place = controller.add_place(&ui).1;
        assert!(
            place.starts_with("after step ") && place.ends_with(" · Threshold"),
            "{place}"
        );

        let first = panel.invoke_add_command(command_id("Bandpass"));
        drain_ui_queue();
        assert_eq!(first.pipeline_id, 1);
        assert_eq!(first.place, place);
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Bandpass", "Watershed"]
        );
        assert_eq!(panel.get_selected_step_id(), 1);
        assert_eq!(panel.get_insert_after(), 1, "the next goes after it");
        assert_eq!(panel.get_flash_step(), 1, "ringed");

        let second = panel.invoke_add_command(command_id("Threshold"));
        drain_ui_queue();
        assert!(second.place.ends_with(" · Bandpass"), "{}", second.place);
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Bandpass", "Threshold", "Watershed"]
        );

        assert!(panel.invoke_remove_added_step(1, second.step_id));
        drain_ui_queue();
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Bandpass", "Watershed"]
        );
        assert!(
            !panel.invoke_remove_added_step(1, second.step_id),
            "gone already"
        );
        // Each add and the removal are undo steps of their own.
        assert!(ui_state.undo());
        assert_eq!(step_names(&ui_state, 1).len(), 4, "the removal undone");
        assert!(ui_state.undo());
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Bandpass", "Watershed"]
        );
    }

    #[test]
    fn the_assistant_s_plus_starts_an_empty_pipeline_and_needs_one_shown() {
        let (ui, ui_state, controller) = selected(Vec::new());
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(
            controller.add_place(&ui).1,
            "as the first step of Pipeline 1"
        );
        let added = panel.invoke_add_command(command_id("Bandpass"));
        drain_ui_queue();
        assert!(added.step_id >= 0);
        assert_eq!(step_names(&ui_state, 1), ["Bandpass"]);

        panel.set_active_pipeline_id(-1);
        assert_eq!(controller.add_place(&ui).1, "");
        assert_eq!(panel.invoke_add_command(command_id("Bandpass")).step_id, -1);
        assert_eq!(step_names(&ui_state, 1), ["Bandpass"]);
    }

    /// The cursor (canvas H5): a click between steps only places it; the
    /// assistant's "+" and Add step insert there and move it on; Add step
    /// opened at a gap takes it along; removing the step it follows moves
    /// it up one.
    #[test]
    fn a_click_between_steps_places_the_cursor_and_every_add_goes_there() {
        let (ui, ui_state, _controller) =
            selected(vec![step("Threshold"), step("Watershed"), step("Bandpass")]);
        let panel = ui.global::<PipelinesPanelState>();
        let picker = ui.global::<CommandPickerState>();
        assert_eq!(panel.get_insert_after(), 2, "a pipeline starts at its end");

        panel.invoke_place_cursor(0);
        assert_eq!(panel.get_insert_after(), 0);
        assert_eq!(
            ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::None,
            "placing opens nothing"
        );
        panel.invoke_add_command(command_id("Bandpass"));
        drain_ui_queue();
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Bandpass", "Watershed", "Bandpass"]
        );
        assert_eq!(panel.get_insert_after(), 1);

        // "+ Add step here" before the first: Add step opens there, the
        // cursor goes along, and each add in it moves it on.
        panel.invoke_insert_step(1, -1);
        assert_eq!(
            ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::CommandSelectionDialog
        );
        assert_eq!(panel.get_insert_after(), -1);
        assert_eq!(picker.get_insert_after_idx(), -1);
        picker.invoke_confirm(command_id("Threshold"));
        drain_ui_queue();
        assert_eq!(step_names(&ui_state, 1)[0], "Threshold");
        assert_eq!(panel.get_insert_after(), 0);

        // Moved in the sidebar while Add step is open: it adds there now.
        panel.invoke_place_cursor(3);
        assert_eq!(picker.get_insert_after_idx(), 3);

        // The step it follows removed: it goes after the one before.
        panel.invoke_remove_step(3);
        drain_ui_queue();
        assert_eq!(panel.get_insert_after(), 2);
    }

    /// The AI assistant shows a command's details as the picker does.
    #[test]
    fn a_command_is_described_as_in_the_picker() {
        let (ui, _ui_state, _controller) = selected(Vec::new());
        let picker = ui.global::<CommandPickerState>();
        let id = command_id("AI Cellpose Segmentation");
        let described = picker.invoke_describe(id);
        picker.invoke_select(id);
        let shown = picker.get_detail();
        assert_eq!(described.name, shown.name);
        assert_eq!(described.ram, shown.ram);
        let cited: Vec<SharedString> = described.citations.iter().collect();
        assert!(!cited.is_empty());
        assert_eq!(cited, shown.citations.iter().collect::<Vec<_>>());
        assert_eq!(picker.invoke_describe(-5).name, "");
    }

    #[test]
    fn picking_a_module_inserts_a_step_using_it() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        ui_state.get_project_write().modules =
            vec![module_definition("CELLS", "Cell reconstruction")];
        let picker = ui.global::<CommandPickerState>();
        picker.set_pipeline_id(1);
        picker.set_insert_after_idx(0);

        picker.invoke_select(MODULE_PICKER_ID_BASE);
        assert_eq!(picker.get_detail().name, "Cell reconstruction");
        picker.invoke_confirm(MODULE_PICKER_ID_BASE);
        drain_ui_queue();

        let project = ui_state.get_project();
        let StepContent::Module(instance) = &project.pipelines[0].steps[1].content else {
            panic!("a module step");
        };
        assert_eq!(instance.key, "CELLS");
        assert!(instance.values.is_empty(), "at the module's defaults");
        drop(project);
        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(1)
            .unwrap();
        assert_eq!(card.category, StepCategory::Module, "the module colour");
    }

    /// "Edit in place" from a module card: the step gets a module of
    /// its own (used twice: a copy) and it opens, to edit.
    #[test]
    fn edit_in_place_opens_the_steps_own_module() {
        let (ui, ui_state, _controller) = with_a_module();
        // Threshold, ◆ Smooth: used once - no copy, it opens to edit.
        let before = ui_state.get_project().modules.len();
        ui.global::<PipelinesPanelState>()
            .invoke_edit_module_in_place(1);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(
            ui_state.get_project().modules.len(),
            before,
            "used once: no copy"
        );
        assert_eq!(
            active_dialog(&ui),
            DialogType::None,
            "nothing to name - not asked"
        );
        assert!(panel.get_open_module_name().contains("Smooth"));
        assert!(!panel.get_open_module_read_only(), "to edit");
        assert_eq!(
            panel.get_open_module_values(),
            "Only this step uses this module - changes reach no other step"
        );
    }

    /// "Edit in place" on a module another step uses too asks for the
    /// copy's name first ("Name (2)" suggested): a taken or empty name can't
    /// be confirmed, Cancel makes nothing, the chosen name is the copy's.
    #[test]
    fn edit_in_place_on_a_shared_module_asks_for_the_copys_name() {
        let (ui, ui_state, controller) = with_a_module();
        {
            let mut project = ui_state.get_project_write();
            let mut second = project.pipelines[0].steps[1].clone();
            second.id = evanalyzer_cfg::core_types::StepId(99);
            project.pipelines[0].steps.push(second);
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        let dialog = ui.global::<InPlaceCopyState>();
        let snapshot = || {
            let p = ui_state.get_project();
            serde_json::to_value((&p.pipelines, &p.modules)).unwrap()
        };
        let before = snapshot();

        panel.invoke_edit_module_in_place(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::InPlaceCopy);
        assert_eq!(dialog.get_module_name(), "Smooth");
        assert_eq!(dialog.get_other_uses(), 1);
        assert_eq!(dialog.get_name(), "Smooth (2)");
        assert_eq!(dialog.get_error(), "");
        assert_eq!(snapshot(), before, "nothing made while asking");

        dialog.invoke_cancel();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(snapshot(), before, "cancelled: nothing made");
        assert_eq!(panel.get_open_module_name(), "");

        panel.invoke_edit_module_in_place(1);
        drain_ui_queue();
        for taken in ["Smooth", " smooth ", ""] {
            dialog.set_name(taken.into());
            dialog.invoke_name_edited(taken.into());
            assert_ne!(dialog.get_error(), "", "{taken:?}");
            dialog.invoke_confirm();
            drain_ui_queue();
            assert_eq!(
                active_dialog(&ui),
                DialogType::InPlaceCopy,
                "{taken:?} refused"
            );
        }
        assert_eq!(snapshot(), before);

        dialog.set_name("Strict smooth".into());
        dialog.invoke_name_edited("Strict smooth".into());
        assert_eq!(dialog.get_error(), "");
        dialog.invoke_confirm();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(panel.get_open_module_name(), "Strict smooth");
        assert!(!panel.get_open_module_read_only());
        let project = ui_state.get_project();
        assert_eq!(project.modules.len(), 2);
        let keys: Vec<String> = project.pipelines[0]
            .steps
            .iter()
            .filter_map(|s| match &s.content {
                StepContent::Module(g) => Some(g.key.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(keys[0], project.modules[1].key, "this step uses the copy");
        assert_eq!(keys[1], "SMOOTH", "the other keeps the original");
    }

    /// The picker's "Add its steps": the module's steps in its place -
    /// plain steps, one undo step; the picker goes on after the last.
    #[test]
    fn a_module_added_as_its_steps_lands_as_plain_steps() {
        let (ui, ui_state, _controller) = with_a_module();
        // Threshold, ◆ Smooth (Blur, Blur): add Smooth again, as its steps.
        let picker = ui.global::<CommandPickerState>();
        picker.set_pipeline_id(1);
        picker.set_insert_after_idx(0);
        picker.invoke_confirm_steps(MODULE_PICKER_ID_BASE);
        drain_ui_queue();

        let project = ui_state.get_project();
        let steps = &project.pipelines[0].steps;
        assert_eq!(steps.len(), 4, "Threshold, Blur, Blur, ◆ Smooth");
        assert!(matches!(steps[1].content, StepContent::Command(_)));
        assert!(matches!(steps[2].content, StepContent::Command(_)));
        assert!(
            matches!(steps[3].content, StepContent::Module(_)),
            "the one there before"
        );
        drop(project);
        assert_eq!(
            picker.get_insert_after_idx(),
            2,
            "after the last added step"
        );
        assert_eq!(card_names(&ui)[1], card_names(&ui)[2], "the two Blur steps");

        // One undo takes both away.
        ui_state.undo();
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 2);
    }

    #[test]
    fn create_module_turns_the_chosen_steps_into_a_module() {
        let (ui, ui_state, _controller) = selected(vec![
            step("Threshold"),
            step("Blur"),
            step("Blur"),
            step("Threshold"),
        ]);
        ui.global::<PipelinesPanelState>().invoke_create_module(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::CreateModule);
        let state = ui.global::<CreateModuleState>();
        assert_eq!((state.get_from_step(), state.get_to_step()), (1, 1));
        assert_eq!(state.get_step_names().row_count(), 4);
        assert_eq!(state.get_step_names().row_data(1).unwrap(), "#2 Blur");

        state.invoke_range_changed(2, 1); // either order
        assert_eq!((state.get_from_step(), state.get_to_step()), (1, 2));

        // A name is needed - the dialog stays open and says so.
        state.invoke_confirm();
        assert!(
            state.get_error().contains("needs a name"),
            "{}",
            state.get_error()
        );
        assert_eq!(active_dialog(&ui), DialogType::CreateModule);

        state.set_name("Smooth twice".into());
        state.invoke_confirm();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        let project = ui_state.get_project();
        let steps = &project.pipelines[0].steps;
        assert_eq!(steps.len(), 3);
        assert!(matches!(&steps[1].content, StepContent::Module(g) if g.key == "SMOOTH_TWICE"));
        assert_eq!(project.modules[0].steps.len(), 2);
        drop(project);
        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(1)
            .unwrap();
        assert_eq!(card.name, "Smooth twice");
    }

    /// Steps ↔ script: a pipeline as one Script step and back, each
    /// one undo step; "Copy as Python" with
    /// its note; a Script step with logic says why it can't.
    #[test]
    fn steps_become_a_script_step_and_back() {
        let (ui, ui_state, _controller) =
            selected(vec![step("Threshold"), step("Blur"), step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        let commands_before: Vec<serde_json::Value> = ui_state.get_project().pipelines[0]
            .steps
            .iter()
            .map(|s| serde_json::to_value(s.command().unwrap()).unwrap())
            .collect();
        assert!(!panel.invoke_is_script_step(1));

        assert!(panel.invoke_can_convert_pipeline(1));
        panel.invoke_convert_pipeline_to_script(1);
        drain_ui_queue();
        assert!(!panel.invoke_can_convert_pipeline(1));
        assert_eq!(active_dialog(&ui), DialogType::None);
        {
            let project = ui_state.get_project();
            let steps = &project.pipelines[0].steps;
            assert_eq!(steps.len(), 1);
            let Some(PipelineCommand::Script(s)) = steps[0].command() else {
                panic!("{:?}", steps[0]);
            };
            assert_eq!(s.source.matches("eva.blur(").count(), 2, "{}", s.source);
        }
        assert!(panel.invoke_is_script_step(0));
        let how = panel.invoke_script_to_steps(0);
        assert_eq!((how.problem.as_str(), how.recorded), ("", false));
        assert_eq!(panel.get_selected_step_id(), 0);

        panel.invoke_convert_script_to_steps(0);
        drain_ui_queue();
        let commands_after: Vec<serde_json::Value> = ui_state.get_project().pipelines[0]
            .steps
            .iter()
            .map(|s| serde_json::to_value(s.command().unwrap()).unwrap())
            .collect();
        assert_eq!(commands_after, commands_before);

        // One undo each.
        ui_state.undo();
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 1);
        ui_state.undo();
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 3);

        // Copied: the code, and the note.
        let code = panel.invoke_pipeline_python(1);
        assert!(code.starts_with("import evanalyzer as eva\n"), "{code}");
        assert!(code.contains("eva.threshold("), "{code}");
        panel.invoke_python_copied(1);
        assert!(panel.get_python_toast().contains("copied as Python"));
        assert!(!panel.get_python_toast_warn());

        // Logic: the steps it runs. A problem: greyed with the reason;
        // converting anyway is refused.
        let set_source = |source: &str| {
            ui_state.get_project_write().pipelines[0].steps[0].content =
                StepContent::Command(PipelineCommand::Script(
                    evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings {
                        source: format!("import evanalyzer as eva\n{source}"),
                        values: Default::default(),
                    },
                ));
        };
        set_source("for _ in range(2):\n    eva.fill_holes()\n");
        let how = panel.invoke_script_to_steps(0);
        assert_eq!((how.problem.as_str(), how.recorded), ("", true));
        set_source("eva.image().mean()\n");
        let how = panel.invoke_script_to_steps(0);
        assert!(how.problem.starts_with("line 2: "), "{}", how.problem);
        panel.invoke_convert_script_to_steps(0);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::Warning);
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 3);
    }

    /// A Script step's card names the classes its script uses - a class param
    /// with its value in the step, also after it changed.
    #[test]
    fn a_script_steps_card_has_the_classes_of_its_script() {
        let source = "import evanalyzer as eva\ncells = eva.param_class(3)\neva.extract_objects(class_mapping=[{\"segmentation_class\": 0, \"object_class\": cells}, {\"segmentation_class\": 0, \"object_class\": 5}])\n";
        let (ui, _ui_state, _controller) = selected(vec![PipelineStepSettings {
            id: StepId(1),
            enabled: true,
            content: StepContent::Command(PipelineCommand::Script(
                evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings {
                    source: source.into(),
                    values: Default::default(),
                },
            )),
            note: String::new(),
        }]);
        let classes = || -> Vec<String> {
            ui_param(&ui, 0, "source")
                .options
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        // In the order the script records them.
        assert_eq!(classes(), ["3", "5"]);
        ui.global::<PipelinesPanelState>().invoke_param_changed(
            0,
            "values.cells".into(),
            "2".into(),
        );
        drain_ui_queue();
        assert_eq!(classes(), ["2", "5"]);
    }

    /// A pipeline whose steps 2-3 (two blurs) are made the module "Smooth".
    fn with_a_module() -> (AppWindow, Arc<UiState>, Arc<PipelinesController>) {
        let (ui, ui_state, controller) =
            selected(vec![step("Threshold"), step("Blur"), step("Blur")]);
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(
                &mut project,
                PipelineId(1),
                1..=2,
                "Smooth",
                &[],
            )
            .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        (ui, ui_state, controller)
    }

    fn card_names(ui: &AppWindow) -> Vec<String> {
        let model = ui.global::<PipelinesPanelState>().get_active_commands();
        (0..model.row_count())
            .map(|i| model.row_data(i).unwrap().name.to_string())
            .collect()
    }

    /// Ctrl+G opens "Group into section", Ctrl+Shift+G "Create module" -
    /// both starting at the selected step.
    #[test]
    fn ctrl_g_groups_into_a_section_and_ctrl_shift_g_creates_a_module() {
        use slint::platform::{Key, WindowEvent};
        let (ui, _ui_state, _controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        ui.global::<PipelinesPanelState>().set_selected_step_id(1);
        let press = |keys: &[slint::SharedString]| {
            for key in keys {
                ui.window()
                    .dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
            }
            for key in keys.iter().rev() {
                ui.window()
                    .dispatch_event(WindowEvent::KeyReleased { text: key.clone() });
            }
            drain_ui_queue();
        };
        let control: slint::SharedString = Key::Control.into();
        let shift: slint::SharedString = Key::Shift.into();

        press(&[control.clone(), shift, "G".into()]);
        assert_eq!(active_dialog(&ui), DialogType::CreateModule);
        let dialog = ui.global::<CreateModuleState>();
        assert_eq!((dialog.get_from_step(), dialog.get_to_step()), (1, 1));
        dialog.invoke_cancel();

        press(&[control, "g".into()]);
        assert_eq!(active_dialog(&ui), DialogType::SectionEdit);
        let dialog = ui.global::<SectionEditState>();
        assert_eq!((dialog.get_from_step(), dialog.get_to_step()), (1, 1));
    }

    /// A number with − / + (a spinner setting): + steps it up by its step,
    /// − back down, and the step's setting takes the value.
    #[test]
    fn a_spinners_buttons_step_the_setting() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, _controller) = selected(vec![step("Blur")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let size = || match ui_state.get_project().pipelines[0].steps[0].command() {
            Some(PipelineCommand::Blur(blur)) => blur.kernel_size,
            other => panic!("{other:?}"),
        };
        let before = size();
        let button = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label}"))
        };
        button("Increase").invoke_accessible_default_action();
        drain_ui_queue();
        assert!(size() > before, "{} > {before}", size());
        button("Decrease").invoke_accessible_default_action();
        drain_ui_queue();
        assert_eq!(size(), before);
    }

    /// A setting's pin sits in the card's margin, left of its name, and a
    /// click there (outside the row itself) pins it.
    #[test]
    fn a_settings_pin_in_the_cards_margin_takes_a_click() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::{PointerEventButton, WindowEvent};
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);

        let name = ui_param(&ui, 0, "kernel_size").display_name.to_string();
        let pin = ElementHandle::find_by_accessible_label(
            &ui,
            &format!("Pin {name} to the Tuning panel"),
        )
        .next()
        .expect("the pin");
        let label = ElementHandle::find_by_element_type_name(&ui, "Text")
            .find(|t| t.accessible_label().is_some_and(|l| l == name.as_str()))
            .expect("the name");
        let (at, size) = (pin.absolute_position(), pin.size());
        assert!(
            at.x + size.width <= label.absolute_position().x,
            "the pin ({}) is left of the name ({})",
            at.x,
            label.absolute_position().x
        );

        let center = slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        let window = ui.window();
        window.dispatch_event(WindowEvent::PointerMoved { position: center });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: center,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: center,
            button: PointerEventButton::Left,
        });
        drain_ui_queue();
        assert!(ui_param(&ui, 0, "kernel_size").pinned);
    }

    /// Between pipelines the gap looks the same but has no cursor: a click
    /// on its line does nothing (a slip at a row's border opens no
    /// dialog); its pill "+ New pipeline here" adds one there (its name
    /// dialog opens).
    #[test]
    fn only_the_pill_between_pipelines_adds_one_there() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::{PointerEventButton, WindowEvent};
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        drain_ui_queue();
        let window = ui.window();
        let click = |x: f32, y: f32| {
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
            drain_ui_queue();
        };
        // The line has no height (it sits on the rows' border); its pill has.
        let line = ElementHandle::find_by_accessible_label(&ui, "New pipeline at the end")
            .find(|e| e.size().width > 0.0 && e.size().height == 0.0)
            .expect("the line below the last pipeline");
        let (at, size) = (line.absolute_position(), line.size());

        click(at.x + size.width / 3.0, at.y);
        assert_ne!(
            active_dialog(&ui),
            DialogType::PipelineEdit,
            "the line alone"
        );

        let pill = ElementHandle::find_by_accessible_label(&ui, "New pipeline at the end")
            .filter(|e| e.size().width > 0.0)
            .find(|e| e.size().height > 0.0)
            .expect("the line's pill");
        let (p, ps) = (pill.absolute_position(), pill.size());
        click(at.x + size.width / 3.0, at.y);
        click(p.x + ps.width / 2.0, p.y + ps.height / 2.0);
        assert_eq!(active_dialog(&ui), DialogType::PipelineEdit);
        assert_eq!(ui.global::<PipelineEditState>().get_new_at(), 1);
    }

    /// The gap between two steps (canvas H5): a click just inside a step
    /// selects it (the cursor goes below it); a click on the gap only
    /// places the cursor - nothing opens; "+ Add step here", shown while
    /// it's hovered, places it and opens Add step there.
    #[test]
    fn a_click_on_the_gap_places_the_cursor_and_its_pill_opens_add_step() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::{PointerEventButton, WindowEvent};
        let (ui, _ui_state, _controller) = selected(vec![step("Blur"), step("Threshold")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let panel = ui.global::<PipelinesPanelState>();
        drain_ui_queue();
        let first = panel.get_active_commands().row_data(0).unwrap().name;
        let gap_label = format!("New steps go after step 1 · {first}: place the cursor");
        let gap = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .find(|e| e.size().width > 0.0)
                .expect("the gap between the two steps")
        };
        let window = ui.window();
        let click = |x: f32, y: f32| {
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
            drain_ui_queue();
        };
        assert_eq!(panel.get_insert_after(), 1, "at the end");

        // 3 px into the first step, mid-width: the step, and the cursor
        // goes below it.
        let bar = gap(&gap_label);
        let (at, size) = (bar.absolute_position(), bar.size());
        click(at.x + size.width / 2.0, at.y - 3.0);
        assert_ne!(active_dialog(&ui), DialogType::CommandSelectionDialog);
        assert_eq!(panel.get_selected_step_id(), 0);
        assert_eq!(panel.get_insert_after(), 0);

        // Back to the end; a click on the gap (the step opened: it moved
        // down) only places the cursor.
        panel.invoke_place_cursor(1);
        let bar = gap(&gap_label);
        let (at, size) = (bar.absolute_position(), bar.size());
        click(at.x + size.width / 3.0, at.y + size.height / 2.0);
        assert_eq!(panel.get_insert_after(), 0);
        assert_ne!(active_dialog(&ui), DialogType::CommandSelectionDialog);

        // Its pill, at the right end: Add step after the first.
        panel.invoke_place_cursor(1);
        let bar = gap(&gap_label);
        let at = bar.absolute_position();
        let pill = ElementHandle::find_by_accessible_label(
            &ui,
            &format!("Add step after step 1 · {first}"),
        )
        .find(|e| e.size().width > 0.0)
        .expect("the gap's pill");
        let (p, ps) = (pill.absolute_position(), pill.size());
        assert!(
            p.y < at.y + 8.0 && p.y + ps.height > at.y,
            "on the gap's line"
        );
        click(p.x + ps.width / 2.0, p.y + ps.height / 2.0);
        assert_eq!(active_dialog(&ui), DialogType::CommandSelectionDialog);
        assert_eq!(ui.global::<CommandPickerState>().get_insert_after_idx(), 0);
        assert_eq!(panel.get_insert_after(), 0);
    }

    /// A setting's ⓘ shows while its row is hovered; its card, once
    /// open, stays open when the mouse leaves the row (the ⓘ hides).
    #[test]
    fn a_settings_help_card_stays_open_when_the_row_is_left() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::{PointerEventButton, WindowEvent};
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let param = ui_param(&ui, 0, "kernel_size");
        assert!(!param.description.is_empty());
        let name = param.display_name.to_string();
        let window = ui.window();
        let move_to = |position: slint::LogicalPosition| {
            window.dispatch_event(WindowEvent::PointerMoved { position });
        };
        let center = |e: &ElementHandle| {
            let (at, size) = (e.absolute_position(), e.size());
            slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0)
        };
        let help = crate::helper::markdown::plain(&param.description);
        let card_open = || {
            ElementHandle::find_by_accessible_label(&ui, &help)
                .next()
                .is_some()
        };

        // Over the row's name: the ⓘ shows; a click opens the card.
        let label = ElementHandle::find_by_element_type_name(&ui, "Text")
            .find(|t| t.accessible_label().is_some_and(|l| l == name.as_str()))
            .expect("the name");
        move_to(center(&label));
        let info = ElementHandle::find_by_accessible_label(&ui, &format!("About {name}"))
            .find(|e| e.size().width > 0.0)
            .expect("the ⓘ while hovered");
        let at = center(&info);
        move_to(at);
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: PointerEventButton::Left,
        });
        drain_ui_queue();
        assert!(card_open(), "the card opens");

        // The mouse leaves the row (into the card): the card stays.
        move_to(slint::LogicalPosition::new(at.x, at.y + 60.0));
        drain_ui_queue();
        assert!(card_open(), "the card stays open");
    }

    /// A setting with only a lower bound (Min Size >= 1, no max): + still
    /// steps it up, − not below the bound.
    #[test]
    fn a_setting_with_only_a_lower_bound_still_steps() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, _controller) = selected(vec![step("ConnectedComponents")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let size = || match ui_state.get_project().pipelines[0].steps[0].command() {
            Some(PipelineCommand::ConnectedComponents(c)) => c.min_size,
            other => panic!("{other:?}"),
        };
        let before = size();
        let button = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label}"))
        };
        button("Increase").invoke_accessible_default_action();
        drain_ui_queue();
        assert_eq!(size(), (before + 1).max(1), "from {before}");
        button("Increase").invoke_accessible_default_action();
        drain_ui_queue();
        assert_eq!(size(), (before + 1).max(1) + 1);
        for _ in 0..5 {
            button("Decrease").invoke_accessible_default_action();
        }
        drain_ui_queue();
        assert_eq!(size(), 1, "not below its min");
    }

    /// A channel and a single class are picked with the same field (label, swatch
    /// and name, a caret) - only a class list has its own (chips).
    #[test]
    fn channel_and_class_pickers_share_one_design() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) =
            selected(vec![step("LoadChannel"), step("ClassifyObjects")]);
        ui.window()
            .set_size(slint::LogicalSize::new(1280.0, 1400.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        for index in 0..2 {
            let mut card = commands.row_data(index).unwrap();
            card.expanded = true;
            commands.set_row_data(index, card);
        }
        assert_eq!(
            ElementHandle::find_by_element_type_name(&ui, "InkPickerField").count(),
            2,
            "the channel and the output class field"
        );
        assert_eq!(
            ElementHandle::find_by_element_type_name(&ui, "MultiClassDropdown").count(),
            1,
            "only the input class list"
        );
    }

    /// A class list shows its selected classes as chips while they fit - not
    /// only a "+N" badge.
    #[test]
    fn a_class_lists_selected_classes_show_as_chips() {
        use i_slint_backend_testing::ElementHandle;
        let mut classify = step("ClassifyObjects");
        if let StepContent::Command(PipelineCommand::ClassifyObjects(settings)) =
            &mut classify.content
        {
            settings.input_classes = vec![
                ObjectClass::Global(1),
                ObjectClass::Global(2),
                ObjectClass::Global(3),
            ];
        }
        let (ui, _ui_state, _controller) = selected(vec![classify]);
        ui.window()
            .set_size(slint::LogicalSize::new(1280.0, 1400.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);

        // The badge only exists while chips are left out.
        let badge = ElementHandle::find_by_accessible_label(&ui, "+3").count();
        assert_eq!(badge, 0, "the three chips fit - no \"+3\" instead");
    }

    /// A short pipeline doesn't stretch an expanded card to fill the panel -
    /// that used to put a big gap under a section header and at the card's
    /// bottom.
    #[test]
    fn an_expanded_card_in_a_short_pipeline_keeps_its_own_height() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, controller) = with_a_module();
        ui.window()
            .set_size(slint::LogicalSize::new(1280.0, 1400.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        {
            let mut project = ui_state.get_project_write();
            let definition = &mut project.modules[0];
            let step = definition.steps[0].id;
            evanalyzer_app::modules::toggle_exposed(definition, step, "kernel_size", "Kernel", "3");
            let key = definition.parameters[0].key.clone();
            evanalyzer_app::modules::set_parameter_section(definition, &key, "Staining 1");
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(1).unwrap();
        card.expanded = true;
        commands.set_row_data(1, card);
        ui.global::<PipelinesPanelState>()
            .invoke_toggle_section(1, "Staining 1".into());

        let text = |label: &str| {
            let e = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label:?} not found"));
            (e.absolute_position().y, e.size().height)
        };
        let (header_y, header_height) = text("Staining 1");
        let (setting_y, _) = text("Kernel");
        assert!(header_height <= 30.0, "header {header_height}px high");
        assert!(
            setting_y - header_y < 40.0,
            "the setting is {}px below its section header",
            setting_y - header_y
        );
    }

    /// "Outer" (a threshold and "Smooth", two blurs) as the pipeline's only
    /// step - "Smooth" nested in "Outer".
    fn with_a_nested_module() -> (AppWindow, Arc<UiState>, Arc<PipelinesController>) {
        let (ui, ui_state, controller) = with_a_module();
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(
                &mut project,
                PipelineId(1),
                0..=1,
                "Outer",
                &[],
            )
            .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        (ui, ui_state, controller)
    }

    fn smooth_kernel_size(ui_state: &UiState, key: &str) -> i32 {
        let project = ui_state.get_project();
        let definition = project.modules.iter().find(|d| d.key == key).unwrap();
        let PipelineCommand::Blur(blur) = definition.steps[0].command().unwrap() else {
            panic!("blur")
        };
        blur.kernel_size as i32
    }

    #[test]
    fn a_module_opens_inside_an_opened_module_and_back_goes_one_level_up() {
        let (ui, ui_state, _controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(card_names(&ui), ["Outer"]);

        panel.invoke_open_module(0);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer");
        assert_eq!(card_names(&ui), ["Threshold", "Smooth"]);

        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer › Smooth");
        assert_eq!(card_names(&ui), ["Blur", "Blur"]);

        // Edits go to the nested module's definition.
        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        drain_ui_queue();
        assert_eq!(smooth_kernel_size(&ui_state, "SMOOTH"), 7);

        panel.invoke_close_module();
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer");
        assert_eq!(card_names(&ui), ["Threshold", "Smooth"]);

        panel.invoke_close_module();
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "");
        assert_eq!(card_names(&ui), ["Outer"]);
    }

    #[test]
    fn inside_a_viewed_module_a_nested_one_is_only_viewed() {
        let (ui, _ui_state, _controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_view_module(0);
        drain_ui_queue();
        assert!(panel.get_open_module_read_only());

        // "Edit module" on a card isn't offered while viewing - and does nothing.
        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer");

        panel.invoke_view_module(1);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer › Smooth");
        assert!(panel.get_open_module_read_only());
    }

    /// Inside an opened module, "Edit in place" on a nested module
    /// used elsewhere too gives that step a copy - the other use keeps the
    /// original; "Edit module" opens the nested one itself, unasked.
    #[test]
    fn inside_an_opened_module_edit_in_place_gives_its_step_a_copy() {
        let (ui, ui_state, controller) = with_a_nested_module();
        // "Smooth" is used in the pipeline too.
        {
            let mut project = ui_state.get_project_write();
            let mut smooth = project
                .modules
                .iter()
                .find(|d| d.key == "OUTER")
                .unwrap()
                .steps[1]
                .clone();
            smooth.id = evanalyzer_cfg::core_types::StepId::UNASSIGNED;
            project.pipelines[0].steps.push(smooth);
            evanalyzer_app::project::utils::assign_step_ids(&mut project.pipelines[0].steps);
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();

        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None, "nothing asked");
        assert_eq!(panel.get_open_module_name(), "Outer › Smooth");
        panel.invoke_close_module();
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer");

        panel.invoke_edit_module_in_place(1);
        drain_ui_queue();
        // Used elsewhere too: the copy is named first.
        assert_eq!(active_dialog(&ui), DialogType::InPlaceCopy);
        ui.global::<InPlaceCopyState>().invoke_confirm();
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer › Smooth (2)");
        panel.invoke_param_changed(0, "kernel_size".into(), "9".into());
        drain_ui_queue();
        assert_eq!(smooth_kernel_size(&ui_state, "SMOOTH_2"), 9);
        assert_ne!(
            smooth_kernel_size(&ui_state, "SMOOTH"),
            9,
            "the pipeline's use keeps the original"
        );
        let project = ui_state.get_project();
        let outer = project.modules.iter().find(|d| d.key == "OUTER").unwrap();
        assert!(matches!(&outer.steps[1].content, StepContent::Module(i) if i.key == "SMOOTH_2"));
    }

    #[test]
    fn inside_an_opened_module_the_picker_leaves_out_the_modules_containing_it() {
        let (ui, ui_state, controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        let picker = ui.global::<CommandPickerState>();
        let shown = |controller: &Arc<PipelinesController>| {
            picker.set_pipeline_id(1);
            picker.set_filter_modules(true);
            controller.apply_picker_filter(&ui, "");
            let model = picker.get_shown_modules();
            (0..model.row_count())
                .map(|i| model.row_data(i).unwrap().name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&controller), ["Smooth", "Outer"]);

        panel.invoke_open_module(0);
        drain_ui_queue();
        assert_eq!(shown(&controller), ["Smooth"], "Outer would contain itself");

        panel.invoke_open_module(1);
        drain_ui_queue();
        assert!(
            shown(&controller).is_empty(),
            "Outer contains Smooth through itself"
        );

        // Picked anyway (e.g. a stale list): refused, with a message.
        let outer = ui_state
            .get_project()
            .modules
            .iter()
            .position(|d| d.key == "OUTER")
            .unwrap() as i32;
        picker.set_insert_after_idx(0);
        picker.invoke_confirm(MODULE_PICKER_ID_BASE + outer);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::Warning);
        assert!(
            ui.global::<WarningState>()
                .get_message()
                .contains("can't contain itself")
        );
        let project = ui_state.get_project();
        let smooth = project.modules.iter().find(|d| d.key == "SMOOTH").unwrap();
        assert_eq!(smooth.steps.len(), 2, "nothing inserted");
    }

    #[test]
    fn create_module_inside_an_opened_module_nests_the_new_one() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        // The first blur's kernel size is a parameter of "Smooth".
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();

        panel.invoke_create_module(0);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::CreateModule);
        let state = ui.global::<CreateModuleState>();
        assert_eq!(state.get_step_names().row_count(), 2, "the module's steps");
        assert_eq!(
            state.get_step_names().row_data(0).unwrap(),
            "#2 Blur",
            "by its id, as its card shows it"
        );
        state.set_name("Soften".into());
        state.invoke_confirm();
        drain_ui_queue();
        assert_eq!(
            active_dialog(&ui),
            DialogType::None,
            "{}",
            state.get_error()
        );

        assert_eq!(panel.get_open_module_name(), "Smooth");
        assert_eq!(card_names(&ui), ["Soften", "Blur"]);
        {
            let project = ui_state.get_project();
            let soften = project.modules.iter().find(|d| d.key == "SOFTEN").unwrap();
            assert_eq!(soften.steps.len(), 1);
            assert_eq!(soften.parameters.len(), 1, "the exposed setting");
        }

        // The pipeline's card still shows - and sets - the kernel size.
        panel.invoke_close_module();
        drain_ui_queue();
        let card = panel.get_active_commands().row_data(1).unwrap();
        assert_eq!(card.parameters.row_count(), 1);
        let name = card.parameters.row_data(0).unwrap().name.to_string();
        panel.invoke_param_changed(1, name.into(), "9".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        let with_values = |step: &PipelineStepSettings| {
            let StepContent::Module(instance) = &step.content else {
                panic!("a module step")
            };
            evanalyzer_app::modules::module_steps_with_values(instance, &project.modules).unwrap()
        };
        let smooth = with_values(&project.pipelines[0].steps[1]);
        let soften = with_values(&smooth[0]);
        let Some(PipelineCommand::Blur(blur)) = soften[0].command() else {
            panic!("blur")
        };
        assert_eq!(blur.kernel_size, 9);
    }

    #[test]
    fn inside_an_opened_module_class_settings_offer_its_own_classes() {
        let (ui, ui_state, controller) = with_a_nested_module();
        {
            let mut project = ui_state.get_project_write();
            let outer = project
                .modules
                .iter_mut()
                .find(|d| d.key == "OUTER")
                .unwrap();
            outer
                .classes
                .push(evanalyzer_cfg::settings::classification_settings::Class {
                    id: 1,
                    name: "Vesicles".into(),
                    color: 0x00FF00,
                    notes: String::new(),
                    results: Default::default(),
                });
            let mut classify = step("ClassifyObjects");
            classify.id = evanalyzer_cfg::core_types::StepId(9);
            outer.steps.push(classify);
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        let offered = || ui.global::<ModuleClassesState>().get_classes();
        assert_eq!(offered().row_count(), 0, "in the pipeline: none");

        panel.invoke_open_module(0);
        drain_ui_queue();
        assert_eq!(offered().row_count(), 1);
        assert_eq!(offered().row_data(0).unwrap().name, "Vesicles");

        panel.invoke_param_changed(2, "input_classes".into(), "toggle:L1".into());
        drain_ui_queue();
        {
            let project = ui_state.get_project();
            let outer = project.modules.iter().find(|d| d.key == "OUTER").unwrap();
            let Some(PipelineCommand::ClassifyObjects(classify)) = outer.steps[2].command() else {
                panic!("classify")
            };
            assert_eq!(classify.input_classes, [ObjectClass::Local(1)]);
        }
        let flags = ui_param(&ui, 2, "input_classes").options;
        assert_eq!(flags.row_count(), 34, "the project's 33, then Vesicles");
        assert_eq!(flags.row_data(33).unwrap(), "1", "Vesicles is selected");

        // Back in the pipeline: none offered again.
        panel.invoke_close_module();
        drain_ui_queue();
        assert_eq!(offered().row_count(), 0);
    }

    #[test]
    fn expand_inside_an_opened_module_puts_the_nested_steps_there() {
        let (ui, ui_state, _controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();
        assert_eq!(card_names(&ui), ["Threshold", "Smooth"]);

        panel.invoke_expand_module(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(panel.get_open_module_name(), "Outer");
        assert_eq!(card_names(&ui), ["Threshold", "Blur", "Blur"]);
        let project = ui_state.get_project();
        let outer = project.modules.iter().find(|d| d.key == "OUTER").unwrap();
        assert_eq!(outer.steps.len(), 3);
        assert_eq!(card_names(&ui).len(), 3);
        assert_eq!(
            project.pipelines[0].steps.len(),
            1,
            "the pipeline unchanged"
        );
    }

    #[test]
    fn a_nested_modules_parameter_is_exposed_on_the_module_around_it() {
        let (ui, ui_state, controller) = with_a_nested_module();
        // "Smooth" shows its first blur's kernel size as "Kernel".
        {
            let mut project = ui_state.get_project_write();
            let smooth = project
                .modules
                .iter_mut()
                .find(|d| d.key == "SMOOTH")
                .unwrap();
            let blur = smooth.steps[0].id;
            evanalyzer_app::modules::toggle_exposed(smooth, blur, "kernel_size", "Kernel", "3");
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();
        let kernel = || ui_param(&ui, 1, "kernel");
        assert!(!kernel().exposed);

        panel.invoke_toggle_exposed(1, "kernel".into());
        drain_ui_queue();
        assert!(kernel().exposed, "the card marks it");
        {
            let project = ui_state.get_project();
            let outer = project.modules.iter().find(|d| d.key == "OUTER").unwrap();
            assert_eq!(outer.parameters.len(), 1);
            assert_eq!(outer.parameters[0].label, "Kernel");
            assert_eq!(outer.parameters[0].bindings[0].param, "kernel");
        }

        // A new value on the card becomes the parameter's default - and runs.
        panel.invoke_param_changed(1, "kernel".into(), "9".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        let outer = project.modules.iter().find(|d| d.key == "OUTER").unwrap();
        assert_eq!(outer.parameters[0].default, ParamValue::Int(9));
        let with_values = |step: &PipelineStepSettings| {
            let StepContent::Module(instance) = &step.content else {
                panic!("a module step")
            };
            evanalyzer_app::modules::module_steps_with_values(instance, &project.modules).unwrap()
        };
        let outer_steps = with_values(&project.pipelines[0].steps[0]);
        let smooth = with_values(&outer_steps[1]);
        let Some(PipelineCommand::Blur(blur)) = smooth[0].command() else {
            panic!("blur")
        };
        assert_eq!(blur.kernel_size, 9);
    }

    /// Equal steps are told apart by their id - the number on their card - where
    /// a parameter names what it sets.
    #[test]
    fn what_a_parameter_sets_names_the_step_by_its_id() {
        let (ui, _ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        let ids: Vec<String> = (0..2)
            .map(|i| {
                panel
                    .get_active_commands()
                    .row_data(i)
                    .unwrap()
                    .step_id
                    .to_string()
            })
            .collect();
        // The first blur's kernel size is a parameter.
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();

        // The second blur's: "add to" says which blur the parameter sets.
        panel.invoke_toggle_exposed(1, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::ExposeChoice);
        let detail = ui
            .global::<ExposeChoiceState>()
            .get_details()
            .row_data(1)
            .unwrap();
        assert!(
            detail.starts_with(&format!("sets #{} Blur ›", ids[0])),
            "{detail}"
        );
        ui.global::<ExposeChoiceState>().invoke_chosen(1);
        drain_ui_queue();

        // The settings dialog lists both blurs, apart.
        panel.invoke_open_module_settings();
        drain_ui_queue();
        let sets = ui
            .global::<ModuleSettingsState>()
            .get_parameters()
            .row_data(0)
            .unwrap()
            .sets
            .to_string();
        assert!(
            sets.contains(&format!("#{} Blur", ids[0]))
                && sets.contains(&format!("#{} Blur", ids[1])),
            "{sets}"
        );
    }

    #[test]
    fn the_module_dialogs_cancel_buttons_just_close_their_dialog() {
        let (ui, ui_state, _controller) = with_a_module();
        let before = serde_json::to_value(&ui_state.get_project().modules).unwrap();
        let cancels: [(DialogType, &dyn Fn(&AppWindow)); 3] = [
            (DialogType::ExposeChoice, &|ui| {
                ui.global::<ExposeChoiceState>().invoke_cancel()
            }),
            (DialogType::ModuleUpdate, &|ui| {
                ui.global::<ModuleUpdateState>().invoke_cancel()
            }),
            (DialogType::CreateModule, &|ui| {
                ui.global::<CreateModuleState>().invoke_cancel()
            }),
        ];
        for (open, cancel) in cancels {
            ui.global::<GlobalAppState>().set_active_dialog(open);
            cancel(&ui);
            drain_ui_queue();
            assert_eq!(active_dialog(&ui), DialogType::None, "{open:?}");
        }
        assert_eq!(
            serde_json::to_value(&ui_state.get_project().modules).unwrap(),
            before,
            "nothing changed"
        );
    }

    /// A module opened only to look at can't be changed - whatever is
    /// clicked on its cards.
    #[test]
    fn a_module_opened_to_view_refuses_every_change() {
        let (ui, ui_state, _controller) = with_a_nested_module();
        let snapshot = || {
            let project = ui_state.get_project();
            serde_json::to_value((&project.modules, &project.pipelines)).unwrap()
        };
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_view_module(0);
        drain_ui_queue();
        assert!(panel.get_open_module_read_only());
        let before = snapshot();

        panel.invoke_expand_module(1);
        panel.invoke_toggle_exposed(0, "segmentation_class".into());
        panel.invoke_save_module_to_library(1);
        panel.invoke_update_module(1);
        panel.invoke_create_module(0);
        panel.invoke_open_module_settings();
        panel.invoke_param_changed(0, "segmentation_class".into(), "3".into());
        drain_ui_queue();

        assert_eq!(snapshot(), before);
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert!(panel.get_open_module_read_only(), "still only viewed");
    }

    #[test]
    fn save_to_library_on_a_module_card_asks_for_its_metadata() {
        let (ui, _ui_state, _controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        let meta = || ui.global::<crate::TemplateMetaState>();

        panel.invoke_save_module_to_library(0);
        drain_ui_queue();
        assert_eq!(meta().get_dialog_title(), "Save Module to Library");
        assert_eq!(meta().get_meta().name, "Outer");

        // A module nested in the opened one: its own name.
        panel.invoke_open_module(0);
        drain_ui_queue();
        panel.invoke_save_module_to_library(1);
        drain_ui_queue();
        assert_eq!(meta().get_meta().name, "Smooth");
    }

    #[test]
    fn a_created_module_is_authored_by_the_user() {
        let (ui, ui_state, _controller) =
            selected(vec![step("Threshold"), step("Blur"), step("Blur")]);
        ui_state.update_app_settings(|settings| {
            settings.author = Some(evanalyzer_app::user::UserInformation {
                full_name: "Ada Lovelace".into(),
                organization: "Analytical Engines".into(),
            });
        });
        ui.global::<PipelinesPanelState>().invoke_create_module(1);
        drain_ui_queue();
        let state = ui.global::<CreateModuleState>();
        state.set_name("Smooth".into());
        state.invoke_confirm();
        drain_ui_queue();

        let project = ui_state.get_project();
        let author = &project.modules[0].meta.authors[0];
        assert_eq!(
            (author.full_name.as_str(), author.organization.as_str()),
            ("Ada Lovelace", "Analytical Engines")
        );
    }

    /// The opened module's bar stays on top - it isn't part of the
    /// scrolling step list.
    #[test]
    fn the_opened_modules_bar_stays_above_the_scrolling_steps() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_a_module();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        ui.global::<PipelinesPanelState>().invoke_open_module(1);
        drain_ui_queue();
        let back = ElementHandle::find_by_accessible_label(&ui, "‹ Back")
            .next()
            .expect("the bar's Back");
        let y = back.absolute_position().y;
        let inside_a_scroll_area = ElementHandle::find_by_element_type_name(&ui, "ScrollView")
            .filter(|e| e.absolute_position().x < 400.0)
            .any(|e| {
                let top = e.absolute_position().y;
                top <= y && y < top + e.size().height
            });
        assert!(
            !inside_a_scroll_area,
            "the bar doesn't scroll with the steps"
        );
    }

    #[test]
    fn edit_or_view_on_a_command_card_opens_nothing() {
        let (ui, _ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        panel.invoke_view_module(0);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "", "step 1 is a threshold");
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn removing_a_module_by_an_id_the_picker_doesnt_have_does_nothing() {
        let (ui, ui_state, _controller) = with_a_module();
        let picker = ui.global::<CommandPickerState>();
        // A command's id, a library module's, a module that isn't there.
        for id in [3, LIBRARY_MODULE_PICKER_ID_BASE, MODULE_PICKER_ID_BASE + 9] {
            picker.invoke_remove_module(id);
        }
        // The one there is used - it stays.
        picker.invoke_remove_module(MODULE_PICKER_ID_BASE);
        drain_ui_queue();
        assert_eq!(ui_state.get_project().modules.len(), 1);
    }

    #[test]
    fn a_nested_module_that_is_gone_is_closed_and_its_outer_one_shown() {
        let (ui, ui_state, controller) = with_a_nested_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        panel.invoke_open_module(1);
        drain_ui_queue();
        // E.g. undone.
        ui_state
            .get_project_write()
            .modules
            .retain(|d| d.key != "SMOOTH");
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), false);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Outer");
    }

    #[test]
    fn an_opened_module_shows_its_steps_and_edits_its_definition() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(card_names(&ui), ["Threshold", "Smooth"]);

        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Smooth");
        assert_eq!(card_names(&ui), ["Blur", "Blur"]);

        // A change edits the definition.
        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        drain_ui_queue();
        {
            let project = ui_state.get_project();
            let PipelineCommand::Blur(blur) = project.modules[0].steps[0].command().unwrap() else {
                panic!("blur")
            };
            assert_eq!(blur.kernel_size, 7);
        }

        // ◇ exposes the setting: a module parameter, shown filled.
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(ui_state.get_project().modules[0].parameters.len(), 1);
        assert!(ui_param(&ui, 0, "kernel_size").exposed);

        panel.invoke_close_module();
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "");
        assert_eq!(card_names(&ui), ["Threshold", "Smooth"]);
        let card = panel.get_active_commands().row_data(1).unwrap();
        assert_eq!(
            card.parameters.row_count(),
            1,
            "the exposed setting on the card"
        );
    }

    /// A ◆ setting's own value never runs - the parameter's replaces it - so
    /// editing it in the opened module sets the parameter's default, and the
    /// setting always shows that default.
    #[test]
    fn editing_an_exposed_setting_sets_the_parameters_default() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();

        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0].default,
            ParamValue::Int(7)
        );
        assert_eq!(ui_param(&ui, 0, "kernel_size").value, "7");

        // A module whose step still holds an old value shows the default.
        {
            let mut project = ui_state.get_project_write();
            let blur = project.modules[0].steps[0].command_mut().unwrap();
            blur.apply_param_change("kernel_size", "9");
        }
        panel.invoke_close_module();
        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(ui_param(&ui, 0, "kernel_size").value, "7");

        // The card shows it as the default too.
        panel.invoke_close_module();
        drain_ui_queue();
        let card = panel.get_active_commands().row_data(1).unwrap();
        assert_eq!(card.parameters.row_data(0).unwrap().value, "7");
    }

    #[test]
    fn a_step_in_an_opened_module_can_use_module_memory() {
        use evanalyzer_cfg::core_types::{ImageAddress, MemoryId};
        let (ui, ui_state, controller) = selected(vec![step("ImageCache"), step("Blur")]);
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(&mut project, PipelineId(1), 0..=0, "Keep", &[])
                .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();

        // "Module memory", slot 2 - as the picker reports it.
        panel.invoke_param_changed(0, "address".into(), "module:2".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        let Some(PipelineCommand::ImageCache(cache)) = project.modules[0].steps[0].command() else {
            panic!("image cache")
        };
        assert_eq!(
            cache.address,
            ImageAddress::Memory(MemoryId::ModuleContext(2))
        );
        drop(project);
        let shown = ui_param(&ui, 0, "address");
        assert_eq!(shown.options.row_data(0).unwrap(), "module");
    }

    /// A Script step in a module: its script's `param`s are its settings;
    /// one exposed on the module card runs with the card's value - and stays
    /// bound when `param` lines move, since bindings use the name.
    #[test]
    fn a_scripts_param_is_a_setting_and_can_go_on_the_module_card() {
        let (ui, ui_state, controller) = selected(vec![step("Script")]);
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(&mut project, PipelineId(1), 0..=0, "Run", &[])
                .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();

        panel.invoke_param_changed(
            0,
            "source".into(),
            "import evanalyzer as eva\nrounds = eva.param(10)\nstart = eva.param(800.0)".into(),
        );
        drain_ui_queue();
        assert_eq!(ui_param(&ui, 0, "values.rounds").value, "10");

        panel.invoke_toggle_exposed(0, "values.rounds".into());
        drain_ui_queue();
        // A new param in front: nothing to move, the binding is by name.
        panel.invoke_param_changed(
            0,
            "source".into(),
            "import evanalyzer as eva\nverbose = eva.param(True)\nrounds = eva.param(10)\nstart = eva.param(800.0)".into(),
        );
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0].bindings[0].param,
            "values.rounds"
        );

        // On the card: 42 - what the script gets.
        panel.invoke_close_module();
        drain_ui_queue();
        let key = ui_state.get_project().modules[0].parameters[0].key.clone();
        panel.invoke_param_changed(0, key.to_string().into(), "42".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        let StepContent::Module(instance) = &project.pipelines[0].steps[0].content else {
            panic!("module step")
        };
        let steps =
            evanalyzer_app::modules::module_steps_with_values(instance, &project.modules).unwrap();
        let Some(PipelineCommand::Script(script)) = steps[0].command() else {
            panic!("script")
        };
        assert_eq!(script.values["rounds"], ParamValue::Int(42));
    }

    #[test]
    fn a_script_with_a_wrong_param_says_so() {
        let (ui, _ui_state, _controller) = selected(vec![step("Script")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_param_changed(
            0,
            "source".into(),
            "import evanalyzer as eva\nn = eva.param(1 + 1)".into(),
        );
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::Warning);
    }

    #[test]
    fn a_second_blur_can_join_the_first_ones_parameter() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();

        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None, "nothing to join yet");

        panel.invoke_toggle_exposed(1, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::ExposeChoice);
        let choice = ui.global::<ExposeChoiceState>();
        let choices: Vec<String> = choice.get_choices().iter().map(|c| c.to_string()).collect();
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0], "New parameter");
        assert!(choices[1].starts_with("Add to “"), "{}", choices[1]);

        choice.invoke_chosen(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        let project = ui_state.get_project();
        let parameters = &project.modules[0].parameters;
        assert_eq!(parameters.len(), 1, "one parameter ...");
        assert_eq!(parameters[0].bindings.len(), 2, "... setting both blurs");
        drop(project);
        assert!(ui_param(&ui, 1, "kernel_size").exposed);
    }

    #[test]
    fn a_setting_of_a_list_entry_is_exposed_from_the_card() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(
                &mut project,
                PipelineId(1),
                0..=0,
                "Detect",
                &[],
            )
            .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();
        // A threshold entry, added inside the opened module.
        panel.invoke_add_group_item(0, "thresholds".into());
        drain_ui_queue();

        panel.invoke_toggle_exposed(0, "thresholds.0.min_threshold".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        let parameter = &project.modules[0].parameters[0];
        assert_eq!(parameter.bindings[0].param, "thresholds.0.min_threshold");
        assert!(
            parameter.label.starts_with("Thresholds 1 · "),
            "{}",
            parameter.label
        );
        drop(project);
        let list = ui_param(&ui, 0, "thresholds");
        let entry = list.group_items.row_data(0).unwrap();
        let min = entry
            .fields
            .iter()
            .find(|f| f.name == "min_threshold")
            .unwrap();
        assert!(min.exposed, "shown filled");
    }

    #[test]
    fn removing_a_list_entry_in_a_module_moves_the_bindings_along() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        {
            let mut project = ui_state.get_project_write();
            evanalyzer_app::modules::create_module(
                &mut project,
                PipelineId(1),
                0..=0,
                "Detect",
                &[],
            )
            .unwrap();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();
        for _ in 0..3 {
            panel.invoke_add_group_item(0, "thresholds".into());
        }
        drain_ui_queue();
        panel.invoke_toggle_exposed(0, "thresholds.2.min_threshold".into());
        drain_ui_queue();

        panel.invoke_remove_group_item(0, "thresholds".into(), 0);
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(
            project.modules[0].parameters[0].bindings[0].param, "thresholds.1.min_threshold",
            "still the same entry, now the second"
        );
    }

    /// A library file with module SMOOTH (one blur), version `version`.
    fn library_file(version: u32) -> (PathBuf, ModuleTemplate) {
        let mut definition = module_definition("SMOOTH", "Smooth");
        definition.meta.version = Some(version);
        definition.steps = vec![step("Blur")];
        definition.steps[0].id = evanalyzer_cfg::core_types::StepId(1);
        (
            PathBuf::from("/templates/smooth.evamodule"),
            ModuleTemplate {
                schema_version: 1,
                module: definition,
                uses: vec![],
            },
        )
    }

    #[test]
    fn a_library_module_is_listed_until_the_project_has_its_copy() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        *controller.module_library.lock().unwrap() = vec![library_file(1)];
        let picker = ui.global::<CommandPickerState>();
        picker.set_filter_modules(true);
        controller.apply_picker_filter(&ui, "");
        assert_eq!(picker.get_shown_library_modules().row_count(), 1);
        assert!(
            picker
                .get_shown_library_modules()
                .row_data(0)
                .unwrap()
                .source
                .contains("smooth.evamodule")
        );

        picker.set_pipeline_id(1);
        picker.set_insert_after_idx(0);
        picker.invoke_confirm(LIBRARY_MODULE_PICKER_ID_BASE);
        drain_ui_queue();
        {
            let project = ui_state.get_project();
            assert_eq!(project.modules.len(), 1, "a copy in the project");
            assert!(matches!(
                &project.pipelines[0].steps[1].content,
                StepContent::Module(g) if g.key == "SMOOTH"
            ));
        }
        controller.apply_picker_filter(&ui, "");
        assert_eq!(
            picker.get_shown_library_modules().row_count(),
            0,
            "now it's the project's"
        );
        assert_eq!(picker.get_shown_modules().row_count(), 1);
    }

    /// The assistant's "+" also takes a library module: copied into the
    /// project and used as one step; described as the picker lists it.
    #[test]
    fn the_assistant_s_plus_adds_a_library_module() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        *controller.module_library.lock().unwrap() = vec![library_file(1)];
        let picker = ui.global::<CommandPickerState>();
        let listed = picker.invoke_library_modules();
        assert_eq!(listed.row_count(), 1);
        let id = listed.row_data(0).unwrap().id;
        assert_eq!(id, LIBRARY_MODULE_PICKER_ID_BASE);
        assert_eq!(picker.invoke_describe(id).name, "Smooth");
        assert!(
            picker.invoke_describe(id + 1).name.is_empty(),
            "no such module"
        );

        let panel = ui.global::<PipelinesPanelState>();
        panel.set_selected_step_id(0);
        let added = panel.invoke_add_command(id);
        drain_ui_queue();
        assert!(added.step_id >= 0);
        let project = ui_state.get_project();
        assert_eq!(project.modules.len(), 1, "a copy in the project");
        assert!(matches!(
            &project.pipelines[0].steps[1].content,
            StepContent::Module(g) if g.key == "SMOOTH"
        ));
        drop(project);
        assert_eq!(panel.invoke_add_command(id + 1).step_id, -1);
    }

    #[test]
    fn a_newer_library_version_is_offered_on_the_module_card() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        let (path, v1) = library_file(1);
        {
            let mut project = ui_state.get_project_write();
            let key = evanalyzer_app::modules::insert_module_template(
                &mut project,
                &v1,
                "smooth.evamodule",
            )
            .unwrap();
            project.pipelines[0].steps.push(PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId(9),
                enabled: true,
                content: StepContent::Module(evanalyzer_cfg::settings::modules::ModuleInstance {
                    key,
                    values: Default::default(),
                }),
                note: String::new(),
            });
        }
        let (_, mut v2) = library_file(2);
        v2.module.steps.push(step("Blur"));
        v2.module.steps[1].id = evanalyzer_cfg::core_types::StepId(2);
        *controller.module_library.lock().unwrap() = vec![(path, v2)];
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let card = |ui: &AppWindow| {
            ui.global::<PipelinesPanelState>()
                .get_active_commands()
                .row_data(1)
                .unwrap()
        };
        assert_eq!(card(&ui).update_version, "2");

        ui.global::<PipelinesPanelState>().invoke_update_module(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::ModuleUpdate);
        let state = ui.global::<ModuleUpdateState>();
        assert_eq!(state.get_versions(), "v1 → v2");
        assert!(!state.get_changed_here());

        state.invoke_confirm();
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(project.modules[0].steps.len(), 2, "the new version");
        assert_eq!(project.modules[0].origin.as_ref().unwrap().version, 2);
        drop(project);
        assert_eq!(card(&ui).update_version, "", "up to date");
    }

    #[test]
    fn unused_modules_can_be_removed_in_the_picker() {
        let (ui, ui_state, controller) = with_a_module(); // SMOOTH, used
        ui_state.get_project_write().modules.extend([
            module_definition("OLD", "Old"),
            module_definition("OLDER", "Older"),
        ]);
        let picker = ui.global::<CommandPickerState>();
        picker.set_filter_modules(true);
        controller.apply_picker_filter(&ui, "");
        assert_eq!(picker.get_unused_module_count(), 2);

        picker.invoke_select(MODULE_PICKER_ID_BASE);
        assert!(!picker.get_detail_removable(), "SMOOTH is used");
        picker.invoke_select(MODULE_PICKER_ID_BASE + 1);
        assert!(picker.get_detail_removable());
        picker.invoke_remove_module(MODULE_PICKER_ID_BASE + 1);
        assert_eq!(picker.get_unused_module_count(), 1);
        assert!(!picker.get_has_detail());

        picker.invoke_remove_unused_modules();
        assert_eq!(picker.get_unused_module_count(), 0);
        let keys: Vec<String> = ui_state
            .get_project()
            .modules
            .iter()
            .map(|d| d.key.clone())
            .collect();
        assert_eq!(keys, ["SMOOTH"]);
    }

    #[test]
    fn a_module_step_whose_values_dont_work_says_so_on_its_card() {
        let (ui, ui_state, controller) = with_a_module();
        {
            let mut project = ui_state.get_project_write();
            let definition = &mut project.modules[0];
            evanalyzer_app::modules::toggle_exposed(
                definition,
                definition.steps[0].id,
                "kernel_size",
                "Size",
                "3",
            );
            let id = definition.parameters[0].key.clone();
            let StepContent::Module(instance) = &mut project.pipelines[0].steps[1].content else {
                panic!("module step")
            };
            instance.values.insert(
                id,
                evanalyzer_cfg::settings::modules::ParamValue::Text("big".into()),
            );
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(1)
            .unwrap();
        assert!(card.summary.starts_with("⚠ "), "{}", card.summary);
        assert!(card.summary.contains("big"), "{}", card.summary);
    }

    /// The module card's buttons and the opened module's bar fit the panel -
    /// they used to run past its right edge and get cut off.
    #[test]
    fn module_buttons_and_the_opened_modules_bar_fit_the_panel() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_a_module();
        // Tall enough for the whole card - only the width matters here.
        ui.window()
            .set_size(slint::LogicalSize::new(1280.0, 1400.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let model = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = model.row_data(1).unwrap();
        card.expanded = true;
        model.set_row_data(1, card);

        let right_edge_of_steps = || {
            ElementHandle::find_by_element_type_name(&ui, "ScrollView")
                .filter(|e| e.absolute_position().x < 400.0)
                .map(|e| e.absolute_position().x + e.size().width)
                .fold(f32::MAX, f32::min)
        };
        let fits = |label: &str| {
            let element = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label:?} not found"));
            let right = element.absolute_position().x + element.size().width;
            let edge = right_edge_of_steps();
            assert!(
                right <= edge,
                "{label:?} ends at {right}, the step list at {edge}"
            );
        };
        // All of a module's actions (its values, view, edit in place or
        // for all uses) are in the card's ⋯ menu ("Step actions"), none on
        // the card itself.
        {
            let label = "Step actions";
            fits(label);
        }
        // What a step does is in ⋯ › About, not an ⓘ on every row.
        for label in [
            "About Threshold",
            "This step's values…",
            "View steps",
            "Edit in place…",
            "Edit module (all uses)…",
        ] {
            assert!(
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .is_none(),
                "{label:?} is on the card - it belongs in ⋯"
            );
        }

        ui.global::<PipelinesPanelState>().invoke_open_module(1);
        drain_ui_queue();
        fits(
            "Editing the module: its steps and the defaults of every step that uses it - their own values are kept · the hollow diamond by a setting exposes it",
        );
        fits("Settings");

        ui.global::<PipelinesPanelState>().invoke_close_module();
        ui.global::<PipelinesPanelState>().invoke_view_module(1);
        drain_ui_queue();
        fits("Viewing · read only");
        // Only viewing: no way to edit from the bar - editing is the card's
        // ⋯ (Edit module / Edit in place).
        for label in ["Settings", "Edit"] {
            assert!(
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .is_none(),
                "{label:?} while only viewing"
            );
        }
    }

    #[test]
    fn a_viewed_module_shows_its_steps_but_changes_nothing() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        let before = {
            let p = ui_state.get_project();
            serde_json::to_value((&p.pipelines, &p.modules)).unwrap()
        };

        panel.invoke_view_module(1);
        drain_ui_queue();
        assert_eq!(panel.get_open_module_name(), "Smooth");
        assert!(panel.get_open_module_read_only());
        assert_eq!(card_names(&ui), ["Blur", "Blur"]);

        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        panel.invoke_toggle_step(0);
        panel.invoke_duplicate_step(0);
        panel.invoke_remove_step(1);
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        panel.invoke_add_group_item(0, "thresholds".into());
        drain_ui_queue();
        assert_eq!(
            {
                let p = ui_state.get_project();
                serde_json::to_value((&p.pipelines, &p.modules)).unwrap()
            },
            before,
            "nothing changed"
        );
        assert_eq!(card_names(&ui), ["Blur", "Blur"]);
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn closing_a_viewed_module_and_opening_it_again_makes_it_editable() {
        let (ui, _ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_view_module(1);
        drain_ui_queue();
        panel.invoke_close_module();
        drain_ui_queue();
        assert!(!panel.get_open_module_read_only());
        panel.invoke_open_module(1);
        drain_ui_queue();
        assert!(!panel.get_open_module_read_only());
    }

    /// The opened module with both blurs' kernel sizes exposed as two
    /// parameters.
    fn with_two_parameters() -> (AppWindow, Arc<UiState>, Arc<PipelinesController>) {
        let (ui, ui_state, controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();
        panel.invoke_toggle_exposed(1, "kernel_size".into());
        drain_ui_queue();
        // A second, own parameter.
        ui.global::<ExposeChoiceState>().invoke_chosen(0);
        drain_ui_queue();
        (ui, ui_state, controller)
    }

    fn settings_rows(ui: &AppWindow) -> Vec<ModuleParamRow> {
        ui.global::<ModuleSettingsState>()
            .get_parameters()
            .iter()
            .collect()
    }

    #[test]
    fn the_module_settings_dialog_renames_describes_and_reorders() {
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.global::<PipelinesPanelState>()
            .invoke_open_module_settings();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::ModuleSettings);
        let dialog = ui.global::<ModuleSettingsState>();
        assert_eq!(dialog.get_name(), "Smooth");
        assert_eq!(dialog.get_focus_index(), -1);
        assert_eq!(settings_rows(&ui).len(), 2);
        assert!(
            settings_rows(&ui)[0].sets.contains("Blur"),
            "names what it sets: {}",
            settings_rows(&ui)[0].sets
        );
        let (first, second) = (
            settings_rows(&ui)[0].key.clone(),
            settings_rows(&ui)[1].key.clone(),
        );

        dialog.invoke_name_edited("Smoothing".into());
        dialog.invoke_name_edited("  ".into());
        dialog.invoke_description_edited("Blurs twice".into());
        dialog.invoke_parameter_name_edited(first.clone(), "Radius".into());
        dialog.invoke_parameter_help_edited(first.clone(), "How strong".into());
        drain_ui_queue();
        {
            let project = ui_state.get_project();
            let definition = &project.modules[0];
            assert_eq!(
                definition.meta.name, "Smoothing",
                "an empty name is ignored"
            );
            assert_eq!(definition.meta.short_description, "Blurs twice");
            let parameter = &definition.parameters[0];
            assert_eq!(
                (parameter.label.as_str(), parameter.description.as_str()),
                ("Radius", "How strong")
            );
        }

        dialog.invoke_parameter_moved(second.clone(), -1);
        drain_ui_queue();
        let ids: Vec<SharedString> = settings_rows(&ui).iter().map(|r| r.key.clone()).collect();
        assert_eq!(ids, [second, first]);
        assert_eq!(settings_rows(&ui)[1].label, "Radius");

        dialog.invoke_close();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(
            ui.global::<PipelinesPanelState>().get_open_module_name(),
            "Smoothing"
        );
    }

    /// Typing into a field ends its binding: choosing another parameter
    /// must show that one's values, and the typed text must come back with
    /// its own parameter.
    #[test]
    fn the_parameter_form_follows_the_chosen_parameter_after_typing() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.global::<PipelinesPanelState>()
            .invoke_open_module_settings();
        drain_ui_queue();
        let one = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("no {label}"))
        };
        one("Parameters").invoke_accessible_default_action();
        drain_ui_queue();
        let rows = settings_rows(&ui);
        let second_label = rows[1].label.to_string();
        let field = |label: &str| one(label).accessible_value().unwrap_or_default();

        one("Parameter name").set_accessible_value("Radius");
        one("Parameter section").set_accessible_value("Detection");
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0].label,
            "Radius"
        );
        assert_eq!(settings_rows(&ui)[0].label, "Radius", "the list follows");

        // `changed` handlers run with the event loop.
        let choose = |label: &str| {
            one(label).invoke_accessible_default_action();
            drain_ui_queue();
            slint::platform::update_timers_and_animations();
        };
        choose(&second_label);
        assert_eq!(field("Parameter name"), second_label);
        assert_eq!(field("Parameter section"), "");

        choose("Radius");
        assert_eq!(field("Parameter name"), "Radius");
        assert_eq!(field("Parameter section"), "Detection");
    }

    /// What a parameter sets is edited in the settings dialog: "Also set…"
    /// offers the settings with its control, ✕ takes one away again.
    #[test]
    fn the_settings_dialog_edits_what_a_parameter_sets() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();
        let second_blur = panel
            .get_active_commands()
            .row_data(1)
            .unwrap()
            .step_id
            .to_string();
        panel.invoke_open_module_settings();
        drain_ui_queue();
        let dialog = ui.global::<ModuleSettingsState>();
        let row = |ui: &AppWindow| {
            ui.global::<ModuleSettingsState>()
                .get_parameters()
                .row_data(0)
                .unwrap()
        };
        assert_eq!(row(&ui).bindings.row_count(), 1);
        let addable: Vec<String> = (0..row(&ui).addable.row_count())
            .map(|i| row(&ui).addable.row_data(i).unwrap().to_string())
            .collect();
        assert_eq!(addable[0], "Also set…");
        let index = addable
            .iter()
            .position(|a| a.starts_with(&format!("#{second_blur} Blur › Kernel")))
            .unwrap_or_else(|| panic!("the other blur's kernel size: {addable:?}"));

        dialog.invoke_binding_added(row(&ui).key, index as i32 - 1);
        drain_ui_queue();
        assert_eq!(row(&ui).bindings.row_count(), 2);
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0]
                .bindings
                .len(),
            2
        );

        let added = row(&ui).bindings.row_data(1).unwrap();
        assert!(
            added.text.starts_with(&format!("#{second_blur} Blur")),
            "{}",
            added.text
        );
        dialog.invoke_binding_removed(row(&ui).key, added.step_id, added.path);
        drain_ui_queue();
        assert_eq!(row(&ui).bindings.row_count(), 1);
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0]
                .bindings
                .len(),
            1
        );
    }

    /// A parameter opened with ✎ is edited until Apply or Cancel: Cancel
    /// undoes everything since ✎ - its name and what it sets too.
    #[test]
    fn cancel_undoes_a_parameters_edit_and_apply_keeps_it() {
        let (ui, ui_state, _controller) = with_a_module();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        panel.invoke_toggle_exposed(0, "kernel_size".into());
        drain_ui_queue();
        panel.invoke_open_module_settings();
        drain_ui_queue();
        let dialog = ui.global::<ModuleSettingsState>();
        let key = dialog.get_parameters().row_data(0).unwrap().key;
        let parameter =
            |ui_state: &UiState| ui_state.get_project().modules[0].parameters[0].clone();
        let before = parameter(&ui_state);

        let edit = |dialog: &ModuleSettingsState| {
            dialog.invoke_parameter_edit_started(key.clone());
            dialog.invoke_parameter_name_edited(key.clone(), "Radius".into());
            let row = dialog.get_parameters().row_data(0).unwrap();
            let other_blur = (1..row.addable.row_count())
                .position(|i| row.addable.row_data(i).unwrap().contains("Blur"))
                .expect("the other blur's kernel size");
            dialog.invoke_binding_added(key.clone(), other_blur as i32);
            drain_ui_queue();
        };

        edit(&dialog);
        assert_eq!(parameter(&ui_state).label, "Radius");
        assert_eq!(parameter(&ui_state).bindings.len(), 2);
        dialog.invoke_parameter_edit_cancelled();
        drain_ui_queue();
        let cancelled = parameter(&ui_state);
        assert_eq!(
            (cancelled.label, cancelled.bindings),
            (before.label.clone(), before.bindings.clone()),
            "as it was at ✎"
        );
        assert_eq!(
            dialog.get_parameters().row_data(0).unwrap().label,
            before.label,
            "the row shows it too"
        );

        edit(&dialog);
        dialog.invoke_parameter_edit_applied();
        drain_ui_queue();
        assert_eq!(parameter(&ui_state).label, "Radius");
        assert_eq!(parameter(&ui_state).bindings.len(), 2);
        // Nothing left to cancel.
        dialog.invoke_parameter_edit_cancelled();
        drain_ui_queue();
        assert_eq!(parameter(&ui_state).label, "Radius");
    }

    /// Opened from ✎ next to an exposed setting, the parameter is edited from
    /// the start - Cancel works without pressing ✎ first.
    #[test]
    fn a_parameter_opened_from_its_setting_can_be_cancelled_right_away() {
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.global::<PipelinesPanelState>()
            .invoke_edit_exposed(0, "kernel_size".into());
        drain_ui_queue();
        let dialog = ui.global::<ModuleSettingsState>();
        let key = dialog.get_parameters().row_data(0).unwrap().key;
        let label = ui_state.get_project().modules[0].parameters[0]
            .label
            .clone();
        dialog.invoke_parameter_name_edited(key, "Something else".into());
        dialog.invoke_parameter_edit_cancelled();
        drain_ui_queue();
        assert_eq!(ui_state.get_project().modules[0].parameters[0].label, label);
    }

    /// Typing a name and then a help text keeps both - the help text's
    /// field used to send the name as the dialog opened, undoing the edit.
    #[test]
    fn a_name_and_a_help_text_typed_one_after_the_other_both_stay() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
        // ✎ next to the first exposed setting: the dialog with its parameter
        // opened to edit.
        ui.global::<PipelinesPanelState>()
            .invoke_edit_exposed(0, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(ui.global::<ModuleSettingsState>().get_focus_index(), 0);
        let field = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label:?} not found"))
        };

        field("Parameter name").set_accessible_value("Radius");
        drain_ui_queue();
        field("Parameter help text").set_accessible_value("How strong");
        drain_ui_queue();
        field("Parameter name").set_accessible_value("Blur radius");
        drain_ui_queue();

        let project = ui_state.get_project();
        let parameter = &project.modules[0].parameters[0];
        assert_eq!(
            (parameter.label.as_str(), parameter.description.as_str()),
            ("Blur radius", "How strong")
        );
    }

    #[test]
    fn the_pen_next_to_an_exposed_setting_opens_the_dialog_at_its_parameter() {
        let (ui, ui_state, _controller) = with_two_parameters();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_edit_exposed(1, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::ModuleSettings);
        assert_eq!(ui.global::<ModuleSettingsState>().get_focus_index(), 1);

        // ✕ stops exposing it: the setting shows ◇ again.
        let second = settings_rows(&ui)[1].key.clone();
        ui.global::<ModuleSettingsState>()
            .invoke_parameter_removed(second);
        drain_ui_queue();
        assert_eq!(settings_rows(&ui).len(), 1);
        assert_eq!(ui_state.get_project().modules[0].parameters.len(), 1);
        ui.global::<ModuleSettingsState>().invoke_close();
        drain_ui_queue();
        assert!(!ui_param(&ui, 1, "kernel_size").exposed);
        assert!(ui_param(&ui, 0, "kernel_size").exposed);

        // A setting that isn't exposed has no parameter to show.
        panel.invoke_edit_exposed(1, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    /// ✎ on a parameter far down the list scrolls the dialog to it, and
    /// the dialog fits the window however many parameters there are.
    #[test]
    fn the_dialog_scrolls_to_the_pens_parameter_and_fits_the_window() {
        use evanalyzer_cfg::settings::modules::{ModuleParameterDef, ParamBinding};
        use i_slint_backend_testing::ElementHandle;
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
        {
            let mut project = ui_state.get_project_write();
            let definition = &mut project.modules[0];
            let fillers = (0..10).map(|i| ModuleParameterDef {
                key: ModuleParamKey(format!("filler_{i}")),
                label: format!("Filler {i}"),
                description: String::new(),
                section: String::new(),
                default: ParamValue::Int(0),
                bindings: vec![ParamBinding {
                    step: evanalyzer_cfg::core_types::StepId(999),
                    param: "kernel_size".into(),
                }],
            });
            definition.parameters.splice(0..0, fillers);
        }
        let last = ui_state.get_project().modules[0].parameters.len() - 1;
        ui.global::<PipelinesPanelState>()
            .invoke_edit_exposed(1, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(
            ui.global::<ModuleSettingsState>().get_focus_index(),
            last as i32
        );

        let label = settings_rows(&ui)[last].label.to_string();
        let edits: Vec<_> = ElementHandle::find_by_accessible_label(&ui, "Parameter name")
            .filter(|e| e.accessible_value().is_some_and(|v| v == label))
            .collect();
        let row = edits.last().expect("the parameter's name field");
        let y = row.absolute_position().y;
        assert!(
            (0.0..800.0 - row.size().height).contains(&y),
            "the focused parameter is scrolled into view: y = {y}"
        );
        let close = ElementHandle::find_by_accessible_label(&ui, "Close")
            .last()
            .expect("Close");
        assert!(
            close.absolute_position().y + close.size().height <= 800.0,
            "the dialog fits the window"
        );
    }

    #[test]
    fn a_viewed_modules_settings_do_not_open() {
        let (ui, _ui_state, _controller) = with_two_parameters();
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_close_module();
        panel.invoke_view_module(1);
        drain_ui_queue();

        panel.invoke_open_module_settings();
        panel.invoke_edit_exposed(0, "kernel_size".into());
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn the_long_description_is_edited_and_a_help_text_reset_to_the_settings_own() {
        let (ui, ui_state, _controller) = with_two_parameters();
        ui.global::<PipelinesPanelState>()
            .invoke_open_module_settings();
        drain_ui_queue();
        let dialog = ui.global::<ModuleSettingsState>();
        let row = settings_rows(&ui)[0].clone();
        assert!(
            !row.default_description.is_empty(),
            "the blur's own help text shows while there's none"
        );

        dialog.invoke_long_description_edited("Two blurs.\nUse for noisy images.".into());
        dialog.invoke_parameter_help_edited(row.key.clone(), "Own help".into());
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().modules[0].meta.description,
            "Two blurs.\nUse for noisy images."
        );
        assert_eq!(
            ui_state.get_project().modules[0].parameters[0].description,
            "Own help"
        );

        dialog.invoke_parameter_help_reset(row.key.clone());
        drain_ui_queue();
        let project = ui_state.get_project();
        let parameter = &project.modules[0].parameters[0];
        assert_eq!(parameter.description, "");
        assert_eq!(parameter.label, row.label.as_str(), "the name stays");
        drop(project);
        assert_eq!(settings_rows(&ui)[0].description, "");
    }

    #[test]
    fn step_cards_carry_the_commands_and_the_modules_descriptions() {
        let (ui, ui_state, controller) = with_a_module();
        let card = |i: usize| {
            ui.global::<PipelinesPanelState>()
                .get_active_commands()
                .row_data(i)
                .unwrap()
        };
        let threshold = all_command_meta()
            .into_iter()
            .find(|m| m.name == "Threshold")
            .unwrap();
        assert!(card(0).help.starts_with(threshold.summary));
        assert_eq!(card(1).help, "", "a module without descriptions has no ?");

        {
            let mut project = ui_state.get_project_write();
            project.modules[0].meta.short_description = "Smooths.".into();
            project.modules[0].meta.description = "Twice, with blurs.".into();
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), false);
        drain_ui_queue();
        assert_eq!(card(1).help, "Smooths.\n\nTwice, with blurs.");
    }

    #[test]
    fn every_command_has_a_help_text_for_its_card() {
        for meta in all_command_meta() {
            let command = evanalyzer_cfg::settings::pipeline_command::default_command(meta.id)
                .unwrap_or_else(|| panic!("{} has no default", meta.name));
            assert!(
                !command_help(command.name()).is_empty(),
                "{} has no help text",
                command.name()
            );
        }
    }

    /// "Edit module" on a module two steps use opens the module
    /// itself, unasked: a change reaches both uses.
    #[test]
    fn edit_module_used_twice_edits_it_for_both_uses() {
        let (ui, ui_state, controller) = with_a_module();
        {
            let mut project = ui_state.get_project_write();
            let mut second = project.pipelines[0].steps[1].clone();
            second.id = evanalyzer_cfg::core_types::StepId(99);
            project.pipelines[0].steps.push(second);
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();

        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(1);
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::None, "nothing asked");
        assert_eq!(panel.get_open_module_name(), "Smooth");
        assert!(!panel.get_open_module_read_only());

        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(project.modules.len(), 1, "no copy");
        let PipelineCommand::Blur(blur) = project.modules[0].steps[0].command().unwrap() else {
            panic!("blur")
        };
        assert_eq!(blur.kernel_size, 7);
        let keys: Vec<String> = project.pipelines[0]
            .steps
            .iter()
            .filter_map(|s| match &s.content {
                StepContent::Module(g) => Some(g.key.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(keys, ["SMOOTH", "SMOOTH"], "both use the module");
    }

    #[test]
    fn expanding_a_module_card_puts_the_steps_back() {
        let (ui, ui_state, _controller) = with_a_module();
        ui.global::<PipelinesPanelState>().invoke_expand_module(1);
        drain_ui_queue();
        assert_eq!(card_names(&ui), ["Threshold", "Blur", "Blur"]);
        assert_eq!(ui_state.get_project().pipelines[0].steps.len(), 3);
    }

    #[test]
    fn a_duplicated_step_gets_an_id_of_its_own() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>().invoke_duplicate_step(0);
        drain_ui_queue();
        let project = ui_state.get_project();
        let steps = &project.pipelines[0].steps;
        assert_eq!(steps.len(), 2);
        assert_ne!(steps[0].id, steps[1].id);
    }

    #[test]
    fn duplicate_pipeline_appends_a_copy_and_selects_it() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_duplicate_pipeline(1);
        drain_ui_queue();
        {
            let project = ui_state.get_project();
            assert_eq!(project.pipelines.len(), 2);
            assert_eq!(project.pipelines[1].id, PipelineId(2));
            assert_eq!(project.pipelines[1].name, "Pipeline 1 (Copy)");
            assert_eq!(project.pipelines[1].steps.len(), 1);
            assert_eq!(
                project.pipelines[1].steps[0].id, project.pipelines[0].steps[0].id,
                "step ids are unique per pipeline - the copy keeps them"
            );
        }
        assert_eq!(panel.get_active_pipeline_id(), 2);
        assert_eq!(panel.get_pipelines().row_count(), 2);

        panel.invoke_duplicate_pipeline(99);
        assert_eq!(
            ui_state.get_project().pipelines.len(),
            2,
            "unknown id: no-op"
        );
    }

    #[test]
    fn deleting_a_pipeline_asks_first_then_selects_the_next_one() {
        let (ui, ui_state, _controller) = selected(vec![]);
        add_pipeline_with(
            &ui_state,
            2,
            ImageAddress::Channel(0),
            vec![step("Threshold")],
        );
        let panel = ui.global::<PipelinesPanelState>();

        panel.invoke_delete_pipeline(1);
        let confirm = ui.global::<PipelineDeleteConfirmState>();
        assert_eq!(confirm.get_pipeline_name(), "Pipeline 1");
        assert_eq!(active_dialog(&ui), DialogType::PipelineDeleteConfirm);
        assert_eq!(ui_state.get_project().pipelines.len(), 2, "not deleted yet");

        confirm.invoke_confirm();
        drain_ui_queue();
        assert_eq!(ui_state.get_project().pipelines.len(), 1);
        assert_eq!(active_dialog(&ui), DialogType::None);
        assert_eq!(panel.get_active_pipeline_id(), 2);
        assert_eq!(panel.get_active_commands().row_count(), 1);

        // Deleting the last one clears the editor.
        panel.invoke_delete_pipeline(2);
        confirm.invoke_confirm();
        drain_ui_queue();
        assert!(ui_state.get_project().pipelines.is_empty());
        assert_eq!(panel.get_active_pipeline_id(), -1);
        assert_eq!(panel.get_active_pipeline_name(), "");
        assert_eq!(panel.get_active_commands().row_count(), 0);
    }

    #[test]
    fn deleting_an_unknown_pipeline_names_it_by_id() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_delete_pipeline(7);
        assert_eq!(
            ui.global::<PipelineDeleteConfirmState>()
                .get_pipeline_name(),
            "Pipeline 7"
        );
    }

    /// A measurement step added gets a name; its copy one of its own.
    #[test]
    fn a_measurement_step_and_its_copy_get_names_of_their_own() {
        let pearson = PipelineCommand::default_for_key("measure_image_colocalization").unwrap();
        let (ui, ui_state, _controller) = selected(vec![PipelineStepSettings {
            id: StepId::UNASSIGNED,
            enabled: true,
            content: StepContent::Command(pearson),
            note: String::new(),
        }]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_toggle_step(0);
        drain_ui_queue();
        panel.invoke_duplicate_step(0);
        drain_ui_queue();
        let names: Vec<String> = ui_state.get_project().pipelines[0]
            .steps
            .iter()
            .map(|s| {
                s.command()
                    .and_then(|c| c.measurement_id())
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(names, ["coloc_01", "coloc_02"]);
    }

    #[test]
    fn toggle_remove_and_duplicate_step_change_the_active_pipeline() {
        let (ui, ui_state, _controller) =
            selected(vec![step("Threshold"), step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();

        panel.invoke_toggle_step(0);
        drain_ui_queue();
        assert!(!ui_state.get_project().pipelines[0].steps[0].enabled);
        assert!(!panel.get_active_commands().row_data(0).unwrap().enabled);
        assert_eq!(panel.get_total_enabled_steps(), 1);

        panel.invoke_duplicate_step(1);
        drain_ui_queue();
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Colocalize Objects", "Colocalize Objects"]
        );

        panel.invoke_remove_step(0);
        drain_ui_queue();
        assert_eq!(
            step_names(&ui_state, 1),
            ["Colocalize Objects", "Colocalize Objects"]
        );
        assert_eq!(panel.get_active_commands().row_count(), 2);

        // Out of range: ignored.
        panel.invoke_remove_step(9);
        panel.invoke_duplicate_step(9);
        panel.invoke_expand_step(0);
        assert_eq!(step_names(&ui_state, 1).len(), 2);
    }

    #[test]
    fn after_an_object_step_the_picker_also_suggests_dataset_steps() {
        // ColocalizeObjects allows Object and Dataset steps after it - the
        // last chip, which a too-short suggestion list would overrun.
        let (ui, _ui_state, _controller) = selected(vec![step("Colocalize Objects")]);
        ui.global::<PipelinesPanelState>().invoke_insert_step(1, 0);
        let picker = ui.global::<CommandPickerState>();
        assert_eq!(active_dialog(&ui), DialogType::CommandSelectionDialog);
        assert!(picker.get_fcat_cls());
        assert!(picker.get_fcat_dat());
        assert!(!picker.get_fcat_pre());
    }

    #[test]
    fn insert_step_opens_the_picker_with_the_next_categories_suggested() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>().invoke_insert_step(1, 0);
        let picker = ui.global::<CommandPickerState>();
        assert_eq!(active_dialog(&ui), DialogType::CommandSelectionDialog);
        assert_eq!(picker.get_target_pipeline(), "Pipeline 1");
        assert_eq!(picker.get_total_steps(), 1);
        assert_eq!(picker.get_insert_after_idx(), 0);
        // Threshold is a segmentation step: something follows it.
        assert!(picker.get_context_category() >= 0);
        let any_chip = picker.get_fcat_pre()
            || picker.get_fcat_seg()
            || picker.get_fcat_obj()
            || picker.get_fcat_ext()
            || picker.get_fcat_cls();
        assert!(any_chip, "suggested follow-up categories are pre-selected");
        assert!(picker.get_total_shown() > 0);
    }

    #[test]
    fn insert_step_into_an_empty_or_unknown_pipeline_shows_all_categories() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        let picker = ui.global::<CommandPickerState>();
        for pipeline_id in [1, 42] {
            ui.global::<PipelinesPanelState>()
                .invoke_insert_step(pipeline_id, -1);
            assert_eq!(picker.get_context_category(), -1);
            assert!(!picker.get_fcat_seg() && !picker.get_fcat_pre());
        }
        assert_eq!(picker.get_target_pipeline(), "");
    }

    #[test]
    fn the_open_picker_suggests_what_may_follow_the_step_just_added() {
        let (ui, ui_state, _controller) = selected(vec![step("GaussianBlur")]);
        let picker = ui.global::<CommandPickerState>();
        ui.global::<PipelinesPanelState>().invoke_insert_step(1, 0);
        drain_ui_queue();
        // After a blur: more image processing, or segmenting.
        assert!(picker.get_fcat_pre() && picker.get_fcat_seg());

        let threshold = all_command_meta()
            .into_iter()
            .find(|m| m.name == "Threshold")
            .unwrap()
            .id;
        picker.invoke_confirm(threshold);
        drain_ui_queue();
        assert_eq!(step_names(&ui_state, 1), ["GaussianBlur", "Threshold"]);
        assert_eq!(
            active_dialog(&ui),
            DialogType::CommandSelectionDialog,
            "still open"
        );
        // After the threshold: no image processing - instance segmentation.
        assert!(!picker.get_fcat_pre() && !picker.get_fcat_seg());
        assert!(picker.get_fcat_obj());
        assert_eq!(
            picker.get_context_category(),
            CommandCategory::Segment.display_order() as i32,
            "the threshold's category"
        );
    }

    /// A step's stripe shows its role: Morphological before a threshold as
    /// preprocessing, after it on the mask; a utility in its own colour.
    #[test]
    fn a_steps_colour_follows_its_role() {
        let (ui, _ui_state, _controller) = selected(vec![
            step("MorphologicalCommand"),
            step("Threshold"),
            step("SaveImage"),
            step("MorphologicalCommand"),
        ]);
        let categories: Vec<StepCategory> = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .iter()
            .map(|c| c.category)
            .collect();
        assert_eq!(
            categories,
            [
                StepCategory::Preprocess,
                StepCategory::Segment,
                StepCategory::Utility,
                StepCategory::InstanceSegmentation,
            ]
        );
        // Morphological says what it works on there.
        let works_on = |idx: usize| {
            ui.global::<PipelinesPanelState>()
                .get_active_commands()
                .row_data(idx)
                .unwrap()
                .parameters
                .iter()
                .find(|p| p.name == "works_on")
                .map(|p| (p.value.to_string(), p.param_type))
        };
        assert_eq!(works_on(0), Some(("Image".into(), ParamType::Label)));
        assert_eq!(
            works_on(3),
            Some(("Segmentation mask".into(), ParamType::Label))
        );
        assert_eq!(works_on(1), None, "Threshold has one category");
    }

    /// After a Morphological on the mask the picker suggests what follows a
    /// mask step, after one on the image what follows preprocessing.
    #[test]
    fn the_suggestion_after_morphological_follows_its_role() {
        for (first, mask) in [("Threshold", true), ("GaussianBlur", false)] {
            let (ui, _ui_state, _controller) =
                selected(vec![step(first), step("MorphologicalCommand")]);
            ui.global::<PipelinesPanelState>().invoke_insert_step(1, 1);
            drain_ui_queue();
            let picker = ui.global::<CommandPickerState>();
            assert_eq!(picker.get_fcat_obj(), mask, "after {first}");
            assert_eq!(picker.get_fcat_ext(), mask, "after {first}");
            assert_eq!(picker.get_fcat_pre(), !mask, "after {first}");
            assert_eq!(picker.get_fcat_seg(), !mask, "after {first}");
        }
    }

    #[test]
    fn picker_select_shows_a_command_and_confirm_inserts_it_after_the_given_step() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold"), step("Threshold")]);
        let coloc_id = all_command_meta()
            .into_iter()
            .find(|m| m.name == "Colocalize Objects")
            .unwrap()
            .id;
        let picker = ui.global::<CommandPickerState>();

        picker.invoke_select(coloc_id);
        assert!(picker.get_has_detail());
        assert_eq!(picker.get_detail().name, "Colocalize Objects");

        // After step 0.
        picker.set_pipeline_id(1);
        picker.set_insert_after_idx(0);
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::CommandSelectionDialog);
        picker.invoke_confirm(coloc_id);
        drain_ui_queue();
        assert_eq!(
            step_names(&ui_state, 1),
            ["Threshold", "Colocalize Objects", "Threshold"]
        );
        // Open for the next one, which goes in after it.
        assert_eq!(active_dialog(&ui), DialogType::CommandSelectionDialog);
        assert_eq!(picker.get_insert_after_idx(), 1);
        assert_eq!(picker.get_last_added(), "Colocalize Objects as step 2");

        // Before everything, and past the end.
        picker.set_insert_after_idx(-1);
        picker.invoke_confirm(coloc_id);
        picker.set_insert_after_idx(99);
        picker.invoke_confirm(coloc_id);
        let names = step_names(&ui_state, 1);
        assert_eq!(names.first().unwrap(), "Colocalize Objects");
        assert_eq!(names.last().unwrap(), "Colocalize Objects");
        assert_eq!(names.len(), 5);

        // Unknown and negative ids are ignored.
        picker.invoke_confirm(99_999);
        picker.invoke_confirm(-7);
        picker.invoke_select(99_999);
        picker.invoke_select(-7);
        assert_eq!(step_names(&ui_state, 1).len(), 5);
    }

    /// The picker names what a command takes in RAM: a filter per analysis
    /// thread (Hessian: 16 bytes per pixel - 256 MB on a slide's 4096²
    /// tiles, no image shown), a command working in the analysis' own
    /// buffers next to none, a whole-image command that it doesn't grow
    /// with the image.
    #[test]
    fn picker_detail_names_the_ram_a_command_takes() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        let id = |name: &str| {
            all_command_meta()
                .into_iter()
                .find(|m| m.name == name)
                .unwrap_or_else(|| panic!("{name}"))
                .id
        };
        let picker = ui.global::<CommandPickerState>();
        picker.invoke_select(id("Hessian"));
        let ram = picker.get_detail().ram.to_string();
        assert!(ram.contains("256 MB per analysis thread"), "{ram}");
        assert!(ram.contains("4096 × 4096"), "{ram}");
        picker.invoke_select(id("Threshold"));
        let ram = picker.get_detail().ram.to_string();
        assert!(ram.contains("next to none"), "{ram}");
        picker.invoke_select(id("Propagation"));
        let ram = picker.get_detail().ram.to_string();
        assert!(ram.contains("whole image"), "{ram}");
    }

    #[test]
    fn saving_an_empty_pipeline_as_module_says_there_is_nothing_to_save() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_save_as_module(1);
        assert_eq!(
            ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::Warning
        );
        assert_eq!(ui.global::<WarningState>().get_title(), "Nothing to save");
    }

    #[test]
    fn saving_a_pipeline_as_module_opens_the_metadata_dialog() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>().invoke_save_as_module(1);
        assert_eq!(
            ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::TemplateMeta
        );
        assert_eq!(
            ui.global::<crate::TemplateMetaState>().get_dialog_title(),
            "Save pipeline as module"
        );
    }

    #[test]
    fn picker_query_filters_the_list() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        let picker = ui.global::<CommandPickerState>();
        picker.invoke_query_changed("".into());
        let all = picker.get_total_shown();
        picker.invoke_query_changed("coloc".into());
        let filtered = picker.get_total_shown();
        assert!(filtered >= 1 && filtered < all, "{filtered} of {all}");
    }

    #[test]
    fn attach_fills_the_picker_with_every_command_once() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        let picker = ui.global::<CommandPickerState>();
        let all = picker.get_all_commands().row_count();
        assert_eq!(all, all_command_meta().len());
        let per_category = picker.get_cat_count_pre()
            + picker.get_cat_count_seg()
            + picker.get_cat_count_obj()
            + picker.get_cat_count_ext()
            + picker.get_cat_count_cls()
            + picker.get_cat_count_mea()
            + picker.get_cat_count_dat()
            + picker.get_shown_utility().row_count() as i32;
        assert_eq!(per_category as usize, all);
    }

    #[test]
    fn changing_a_flat_parameter_updates_the_project_and_the_shown_value() {
        let (ui, ui_state, _controller) = selected(vec![step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        let summary_before = panel.get_active_commands().row_data(0).unwrap().summary;

        panel.invoke_param_changed(0, "min_coloc_size".into(), "5".into());
        assert_eq!(ui_param(&ui, 0, "min_coloc_size").value, "5");
        let project = ui_state.get_project();
        let PipelineCommand::ColocalizeObjects(settings) =
            project.pipelines[0].steps[0].command().unwrap()
        else {
            panic!("expected coloc");
        };
        assert_eq!(settings.min_coloc_size, 5.0);
        drop(project);
        assert!(ui_state.is_dirty());
        let _ = summary_before;
    }

    #[test]
    fn toggling_a_multi_select_parameter_updates_its_flags() {
        let (ui, _ui_state, _controller) = selected(vec![step("Colocalize Objects")]);
        ui.global::<PipelinesPanelState>().invoke_param_changed(
            0,
            "classes_to_coloc".into(),
            "toggle:3".into(),
        );
        let param = ui_param(&ui, 0, "classes_to_coloc");
        assert_eq!(param.value, "3");
        let flags: Vec<String> = (0..param.options.row_count())
            .map(|i| param.options.row_data(i).unwrap().to_string())
            .collect();
        assert_eq!(flags[3], "1");
        assert_eq!(flags.iter().filter(|f| *f == "1").count(), 1);
    }

    #[test]
    fn switching_a_variant_that_changes_the_fields_resyncs_the_step() {
        let (ui, _ui_state, _controller) = selected(vec![step("TransformObjects")]);
        let names = |ui: &AppWindow| -> Vec<String> {
            let params = ui
                .global::<PipelinesPanelState>()
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .parameters;
            (0..params.row_count())
                .map(|i| params.row_data(i).unwrap().name.to_string())
                .collect()
        };
        let before = names(&ui);
        assert!(before.contains(&"function.factor".to_string()));
        ui.global::<PipelinesPanelState>().invoke_param_changed(
            0,
            "function".into(),
            "Expand".into(),
        );
        drain_ui_queue();
        let after = names(&ui);
        assert_ne!(before, after, "the Expand variant has other fields");
        assert_eq!(ui_param(&ui, 0, "function").value, "Expand");
    }

    #[test]
    fn group_items_can_be_added_changed_and_removed() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_add_group_item(0, "thresholds".into());
        panel.invoke_add_group_item(0, "thresholds".into());
        drain_ui_queue();
        let thresholds = ui_param(&ui, 0, "thresholds");
        assert_eq!(thresholds.group_items.row_count(), 2);

        // Change a nested field that keeps the field set: patched in place.
        let fields = thresholds.group_items.row_data(0).unwrap().fields;
        let (name, numeric) = (0..fields.row_count())
            .filter_map(|k| fields.row_data(k))
            .find(|f| f.value.parse::<f64>().is_ok())
            .map(|f| (f.name.to_string(), f.value.to_string()))
            .expect("a numeric field");
        let new_value = if numeric == "7" { "8" } else { "7" };
        panel.invoke_param_changed(0, format!("thresholds.0.{name}").into(), new_value.into());
        drain_ui_queue();
        let fields = ui_param(&ui, 0, "thresholds")
            .group_items
            .row_data(0)
            .unwrap()
            .fields;
        let shown = (0..fields.row_count())
            .filter_map(|k| fields.row_data(k))
            .find(|f| f.name.as_str() == name)
            .unwrap()
            .value;
        assert_eq!(
            shown.parse::<f64>().unwrap(),
            new_value.parse::<f64>().unwrap()
        );

        panel.invoke_remove_group_item(0, "thresholds".into(), 0);
        drain_ui_queue();
        assert_eq!(ui_param(&ui, 0, "thresholds").group_items.row_count(), 1);
        let project = ui_state.get_project();
        let params = project.pipelines[0].steps[0]
            .command()
            .unwrap()
            .to_parameters();
        assert_eq!(
            params
                .iter()
                .find(|p| p.name == "thresholds")
                .unwrap()
                .groups
                .len(),
            1
        );
    }

    /// The image-address picker shows `options` (`[kind, number]`), not the
    /// value: a changed address must patch them too, else the dropdown stays
    /// on "Channel" after picking "Memory" and the number box then writes a
    /// channel back over the stored memory slot.
    #[test]
    fn changing_an_image_address_updates_the_pickers_kind_and_number() {
        fn shown(ui: &AppWindow, name: &str) -> (String, Vec<String>) {
            let p = ui_param(ui, 0, name);
            let options = p.options.iter().map(|o| o.to_string()).collect();
            (p.value.to_string(), options)
        }
        for (command, name) in [
            ("ImageMath", "second_image_address"),
            ("ImageCache", "address"),
        ] {
            let (ui, ui_state, _controller) = selected(vec![step(command)]);
            let panel = ui.global::<PipelinesPanelState>();
            let stored = || {
                let project = ui_state.get_project();
                match project.pipelines[0].steps[0].command().unwrap() {
                    PipelineCommand::ImageMath(s) => s.second_image_address,
                    PipelineCommand::ImageCache(s) => s.address,
                    other => panic!("unexpected {other:?}"),
                }
            };

            panel.invoke_param_changed(0, name.into(), "channel:2".into());
            drain_ui_queue();
            assert_eq!(stored(), ImageAddress::Channel(2), "{command}");
            assert_eq!(
                shown(&ui, name),
                ("channel:2".into(), vec!["channel".into(), "2".into()]),
                "{command}"
            );

            // Kind dropdown: Channel -> Memory.
            panel.invoke_param_changed(0, name.into(), "memory:1".into());
            drain_ui_queue();
            let memory = |slot| ImageAddress::Memory(MemoryId::PipelineContext(slot));
            assert_eq!(stored(), memory(1), "{command}");
            assert_eq!(
                shown(&ui, name),
                ("memory:1".into(), vec!["memory".into(), "1".into()]),
                "{command}"
            );

            // Slot number box: stays a memory slot.
            panel.invoke_param_changed(0, name.into(), "memory:3".into());
            drain_ui_queue();
            assert_eq!(stored(), memory(3), "{command}");
            assert_eq!(shown(&ui, name).1, vec!["memory", "3"], "{command}");

            // Shared and scratchpad too.
            panel.invoke_param_changed(0, name.into(), "cache:2".into());
            drain_ui_queue();
            assert_eq!(
                stored(),
                ImageAddress::Memory(MemoryId::ProjectCache(2)),
                "{command}"
            );
            assert_eq!(shown(&ui, name).1, vec!["cache", "2"], "{command}");
            panel.invoke_param_changed(0, name.into(), "scratchpad".into());
            drain_ui_queue();
            assert_eq!(stored(), ImageAddress::Scratchpad, "{command}");
            assert_eq!(shown(&ui, name).1, vec!["scratchpad", "0"], "{command}");
        }
    }

    #[test]
    fn only_image_addresses_patch_their_options_with_the_value() {
        let def = |param_type| ParameterDef {
            name: "x".into(),
            display_name: "x".into(),
            description: String::new(),
            value: "memory:1".into(),
            param_type,
            options: vec!["memory".into(), "1".into()],
            min: 0.0,
            max: 0.0,
            step: 1.0,
            groups: vec![],
            default_value: String::new(),
            advanced: false,
            option_advanced: vec![],
            option_keys: &[],
            unit_of: &[],
            section: String::new(),
        };
        assert_eq!(
            options_following_value(&def(CfgParamType::ImageAddress)),
            Some(vec!["memory".to_string(), "1".to_string()])
        );
        // A dropdown's options are its choices; the value doesn't change them.
        assert_eq!(options_following_value(&def(CfgParamType::Dropdown)), None);
        assert_eq!(options_following_value(&def(CfgParamType::Text)), None);
    }

    #[test]
    fn param_change_for_an_unknown_step_or_pipeline_is_ignored() {
        let (ui, ui_state, _controller) = selected(vec![step("Colocalize Objects")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_param_changed(5, "min_coloc_size".into(), "9".into());
        panel.set_active_pipeline_id(42);
        panel.invoke_param_changed(0, "min_coloc_size".into(), "9".into());
        let project = ui_state.get_project();
        let PipelineCommand::ColocalizeObjects(settings) =
            project.pipelines[0].steps[0].command().unwrap()
        else {
            panic!("expected coloc");
        };
        assert_eq!(settings.min_coloc_size, 0.0);
    }

    #[test]
    fn show_model_info_reports_a_model_that_cannot_be_loaded() {
        let mut classifier = step(PIXEL_CLASSIFIER_COMMAND_NAME);
        if let PipelineCommand::PixelClassifier(settings) = classifier.command_mut().unwrap() {
            settings.model_path = PathBuf::from("/nonexistent/model.evamodel");
        }
        let (ui, _ui_state, _controller) = selected(vec![classifier, step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_show_model_info(0);
        let warning = ui.global::<WarningState>();
        assert_eq!(warning.get_title(), "Could not load model");
        assert!(warning.get_message().contains("model.evamodel"));
        assert_eq!(active_dialog(&ui), DialogType::Warning);

        // Not a classifier step / unknown step: nothing happens.
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);
        panel.invoke_show_model_info(1);
        panel.invoke_show_model_info(9);
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn run_all_without_a_saved_project_warns_instead_of_asking_for_a_job_name() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_run_all();
        drain_ui_queue();
        assert_eq!(active_dialog(&ui), DialogType::Warning);
        assert!(
            ui.global::<WarningState>()
                .get_message()
                .contains("save the project")
        );
    }

    /// Afterwards: the exports set to run after analysis, all on; one
    /// switched off stays off for this run only - what is left on goes
    /// with the run.
    #[test]
    fn the_run_dialog_lists_the_exports_to_run_afterwards() {
        let (ui, ui_state, _controller) = selected(vec![]);
        {
            let mut project = ui_state.get_project_write();
            project.tmp_settings.current_project = Some(PathBuf::from("/data/exp/project.evaproj"));
            project.settings.exports = serde_json::from_value(serde_json::json!([
                { "id": 1, "name": "Per image", "runAfterAnalysis": true,
                  "entries": [{ "kind": "DATA", "outputs": ["IMAGES"] }] },
                { "id": 2, "name": "By hand only" },
                { "id": 3, "name": "Tracks", "runAfterAnalysis": true }
            ]))
            .unwrap();
        }
        ui.global::<PipelinesPanelState>().invoke_run_all();
        let state = ui.global::<RunAnalysisState>();
        let rows: Vec<crate::RunExportRow> = state.get_exports().iter().collect();
        let names: Vec<String> = rows.iter().map(|r| r.name.to_string()).collect();
        assert_eq!(names, ["Per image", "Tracks"]);
        assert!(rows.iter().all(|r| r.on));
        assert_eq!(rows[0].summary, "a data export");

        state.invoke_export_toggled(1, false);
        assert!(!state.get_exports().row_data(1).unwrap().on);
        state.invoke_confirm();
        assert_eq!(ui_state.take_exports_for_run(), Some(vec![1]));
        // Asked once.
        assert_eq!(ui_state.take_exports_for_run(), None);
        // The project's setting is untouched.
        assert!(ui_state.get_project().settings.exports[2].run_after_analysis);
    }

    #[test]
    fn run_all_asks_for_a_job_name_and_dispatches_a_full_run() {
        let (ui, ui_state, controller) = selected(vec![]);
        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/exp/project.evaproj"));
        ui.global::<PipelinesPanelState>().invoke_run_all();
        assert_eq!(active_dialog(&ui), DialogType::RunAnalysisConfirm);

        ui.global::<RunAnalysisState>()
            .set_job_name("  run 1  ".into());
        ui.global::<RunAnalysisState>().invoke_confirm();
        let task = controller
            .task_request
            .0
            .lock()
            .unwrap()
            .take()
            .expect("dispatched");
        assert!(!task.preview);
        assert_eq!(task.job_name.as_deref(), Some("  run 1  "));
        assert_eq!(task.project_path, PathBuf::from("/data/exp"));

        // A blank job name: the random one the dialog showed.
        let shown = ui
            .global::<RunAnalysisState>()
            .get_job_name_placeholder()
            .to_string();
        assert!(!shown.is_empty(), "a name is drawn when the dialog opens");
        ui.global::<RunAnalysisState>().set_job_name("   ".into());
        ui.global::<RunAnalysisState>().invoke_confirm();
        let task = controller.task_request.0.lock().unwrap().take().unwrap();
        assert_eq!(task.job_name.as_deref(), Some(shown.as_str()));
    }

    /// One at a time: while an export runs, no analysis starts.
    #[test]
    fn no_analysis_starts_while_an_export_runs() {
        let (ui, ui_state, controller) = selected(vec![]);
        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/exp/project.evaproj"));
        ui.global::<crate::ExportsState>().set_running(true);
        ui.global::<PipelinesPanelState>().invoke_run_all();
        ui.global::<RunAnalysisState>().invoke_confirm();
        assert!(controller.task_request.0.lock().unwrap().is_none());
        assert!(!ui.global::<PipelineRunningState>().get_active());

        ui.global::<crate::ExportsState>().set_running(false);
        ui.global::<PipelinesPanelState>().invoke_run_all();
        ui.global::<RunAnalysisState>().invoke_confirm();
        assert!(controller.task_request.0.lock().unwrap().is_some());
    }

    #[test]
    fn run_all_can_run_only_the_dataset_steps_on_earlier_results() {
        let (ui, ui_state, controller) = selected(vec![step("TrackNearestNeighbor")]);
        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/exp/project.evaproj"));
        let result = |name: &str| ResultItemData {
            name: name.into(),
            path: format!("/data/exp/results/x__{name}/{name}.evadb").into(),
            file_size: "1 MB".into(),
            modified: "today".into(),
        };
        let results = ui.global::<ResultsListState>();
        results.set_results_list(ModelRc::new(VecModel::from(vec![
            result("newest"),
            result("older"),
        ])));
        results.set_selected_result_index(1);

        ui.global::<PipelinesPanelState>().invoke_run_all();
        let state = ui.global::<RunAnalysisState>();
        assert!(state.get_has_dataset_steps());
        assert!(!state.get_dataset_only(), "a full analysis by default");
        assert_eq!(state.get_base_names().row_count(), 2);
        assert_eq!(state.get_base_index(), 1, "the results open in the list");

        state.set_dataset_only(true);
        state.invoke_confirm();
        let task = controller.task_request.0.lock().unwrap().take().unwrap();
        assert_eq!(
            task.base_results,
            Some(PathBuf::from("/data/exp/results/x__older/older.evadb"))
        );

        // Reopened: a full analysis again; without dataset steps, no choice.
        ui_state.get_project_write().pipelines[0].steps[0].enabled = false;
        ui.global::<PipelinesPanelState>().invoke_run_all();
        assert!(!state.get_dataset_only());
        assert!(!state.get_has_dataset_steps());
        state.invoke_confirm();
        let task = controller.task_request.0.lock().unwrap().take().unwrap();
        assert_eq!(task.base_results, None);
    }

    #[test]
    fn dry_run_needs_a_saved_project_and_a_selected_image() {
        let (ui, ui_state, controller) = selected(vec![]);
        let dry_run = || {
            ui.global::<GlobalAppState>()
                .set_active_dialog(DialogType::None);
            ui.global::<PipelinesPanelState>().invoke_dry_run();
            drain_ui_queue();
        };
        dry_run();
        assert!(
            ui.global::<WarningState>()
                .get_message()
                .contains("No project is open")
        );

        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/project.evaproj"));
        dry_run();
        assert!(
            ui.global::<WarningState>()
                .get_message()
                .contains("No image is selected")
        );
        assert!(controller.task_request.0.lock().unwrap().is_none());

        // With an image selected a preview task is dispatched.
        {
            let mut project = ui_state.get_project_write();
            let mut with_image = crate::editor::test_support::project_with_one_image();
            with_image.tmp_settings.current_project = project.tmp_settings.current_project.clone();
            with_image.settings.pipelines = project.settings.pipelines.clone();
            *project = with_image;
        }
        controller.set_break(
            evanalyzer_cfg::core_types::BreakPlace::step(
                PipelineId(1),
                vec![evanalyzer_cfg::core_types::StepId(0)],
            ),
            Some(evanalyzer_cfg::core_types::BreakKind::Stop),
        );
        dry_run();
        let task = controller
            .task_request
            .0
            .lock()
            .unwrap()
            .take()
            .expect("preview dispatched");
        assert!(task.preview);
        assert_eq!(task.project_settings.images.list.len(), 1);
        assert_eq!(task.breakpoints.len(), 1);
        assert!(task.script_debugger.is_some(), "a Stop: a debugger");
    }

    /// Stop cancels the run; closing the finished run's note lets go of
    /// the lock.
    #[test]
    fn stop_cancels_and_closing_the_finished_run_lets_go_of_the_lock() {
        let (ui, _ui_state, controller) = selected(vec![]);
        let cancel = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        *controller.pipeline_cancel_flag.lock().unwrap() = Some(cancel.clone());
        let running = ui.global::<PipelineRunningState>();
        running.invoke_cancel();
        assert!(cancel.is_cancelled());

        running.set_active(true);
        running.set_done(true);
        running.set_status_message("done".into());
        ui.global::<PipelinesPanelState>().set_run_locked(true);
        running.invoke_close();
        assert!(!running.get_active());
        assert!(!running.get_done());
        assert_eq!(running.get_status_message(), "");
        assert!(!ui.global::<PipelinesPanelState>().get_run_locked());
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    /// No dialog blocks the window during an analysis, and every run starts
    /// with the steps locked (read-only, no previews); they unlock when it
    /// ends.
    #[test]
    fn a_started_analysis_locks_the_steps_until_it_ends() {
        let (ui, ui_state, controller) = selected(vec![]);
        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/exp/project.evaproj"));
        let panel = ui.global::<PipelinesPanelState>();

        panel.invoke_run_all();
        ui.global::<RunAnalysisState>().invoke_confirm();
        let running = ui.global::<PipelineRunningState>();
        assert!(running.get_active());
        assert!(panel.get_run_locked());
        assert!(panel.get_steps_read_only());
        assert_eq!(active_dialog(&ui), DialogType::None);

        controller.analysis_ended(&ui);
        assert!(
            !panel.get_run_locked(),
            "unlocked at the end, not when the note closes"
        );
    }

    /// No preview ran during the locked run: at its end the shown image is
    /// previewed again - only with auto preview on.
    #[test]
    fn the_end_of_a_run_previews_the_shown_image_with_auto_preview_on() {
        let (ui, ui_state, controller) = selected(vec![]);
        {
            let mut project = ui_state.get_project_write();
            let mut with_image = crate::editor::test_support::project_with_one_image();
            with_image.tmp_settings.current_project = Some(PathBuf::from("/data/project.evaproj"));
            with_image.settings.pipelines = project.settings.pipelines.clone();
            *project = with_image;
        }
        let dispatched = || controller.task_request.0.lock().unwrap().take();

        *controller.auto_preview_enabled.lock().unwrap() = false;
        controller.analysis_ended(&ui);
        assert!(dispatched().is_none(), "auto preview off: none");

        *controller.auto_preview_enabled.lock().unwrap() = true;
        controller.analysis_ended(&ui);
        assert!(dispatched().expect("previewed").preview);
    }

    /// A pipeline added elsewhere (the AI training panel) is listed and
    /// selected.
    #[test]
    fn a_pipeline_added_elsewhere_is_shown_and_selected() {
        let (ui, ui_state, _controller) = selected(vec![]);
        let id = {
            let mut project = ui_state.get_project_write();
            let id = project
                .settings
                .pipelines
                .iter()
                .map(|p| p.id.0)
                .max()
                .unwrap_or(0)
                + 1;
            project.add_pipeline(PipelineSettings {
                id: PipelineId(id),
                name: "AI · nuclei".into(),
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: vec![],
                description: None,
                sections: Vec::new(),
                runs_on: Default::default(),
            });
            id
        };
        ui_state.pipeline_added(id);
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(panel.get_active_pipeline_id(), id as i32);
    }

    /// A model trained and saved (a retrained one: the same file): with
    /// auto preview on, the preview runs again - after the debounce.
    #[test]
    fn a_saved_model_previews_again_with_auto_preview_on() {
        let (_ui, ui_state, controller) = selected(vec![]);
        {
            let mut project = ui_state.get_project_write();
            let mut with_image = crate::editor::test_support::project_with_one_image();
            with_image.tmp_settings.current_project = Some(PathBuf::from("/data/project.evaproj"));
            with_image.settings.pipelines = project.settings.pipelines.clone();
            *project = with_image;
        }
        let dispatched = || controller.task_request.0.lock().unwrap().take();
        let wait = || {
            drain_ui_queue();
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(
                PREVIEW_DEBOUNCE_MS + 50,
            ));
        };

        *controller.auto_preview_enabled.lock().unwrap() = false;
        ui_state.model_saved();
        wait();
        assert!(dispatched().is_none(), "auto preview off: none");

        *controller.auto_preview_enabled.lock().unwrap() = true;
        ui_state.model_saved();
        wait();
        assert!(dispatched().expect("previewed").preview);
    }

    /// The shown image of a saved project, with the selected pipeline.
    fn with_shown_image(ui_state: &UiState) {
        let mut project = ui_state.get_project_write();
        let mut with_image = crate::editor::test_support::project_with_one_image();
        with_image.tmp_settings.current_project = Some(PathBuf::from("/data/project.evaproj"));
        with_image.settings.pipelines = project.settings.pipelines.clone();
        *project = with_image;
    }

    fn wait_for_debounce() {
        drain_ui_queue();
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(
            PREVIEW_DEBOUNCE_MS + 50,
        ));
    }

    /// Auto preview turned on brings the preview up to date at once (after
    /// the debounce); turned off, nothing runs.
    #[test]
    fn turning_auto_preview_on_previews_the_shown_image() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        with_shown_image(&ui_state);
        let dispatched = || controller.task_request.0.lock().unwrap().take();
        let panel = ui.global::<PipelinesPanelState>();

        panel.invoke_auto_preview(true);
        wait_for_debounce();
        assert!(dispatched().expect("previewed").preview);

        panel.invoke_auto_preview(false);
        wait_for_debounce();
        assert!(dispatched().is_none(), "turned off: none");
    }

    /// Auto preview turned on without an image (or a saved project): no
    /// preview, and none of its warnings.
    #[test]
    fn turning_auto_preview_on_without_an_image_runs_nothing() {
        let (ui, _ui_state, controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        assert!(!PREVIEW_DEBOUNCE.with(|timer| timer.running()), "not armed");
        wait_for_debounce();
        assert!(controller.task_request.0.lock().unwrap().is_none());
        drain_ui_queue();
        assert_ne!(active_dialog(&ui), DialogType::Warning, "no warning");
    }

    /// A breakpoint set or moved with auto preview off: nothing runs until
    /// the toolbar's ▶ (F5) starts the preview - with the breakpoints.
    #[test]
    fn with_auto_preview_off_start_runs_the_preview_with_the_breakpoints() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold"), step("Blur")]);
        with_shown_image(&ui_state);
        let dispatched = || controller.task_request.0.lock().unwrap().take();
        let panel = ui.global::<PipelinesPanelState>();
        let debug = ui.global::<crate::DebugState>();
        let step_id = |i: usize| panel.get_active_commands().row_data(i).unwrap().step_id;

        panel.invoke_set_step_break(step_id(0), 2);
        wait_for_debounce();
        assert!(dispatched().is_none(), "waits for Start");
        debug.invoke_debug(0);
        wait_for_debounce();
        let task = dispatched().expect("Start previews");
        assert_eq!(task.breakpoints.len(), 1);
        assert!(task.script_debugger.is_none(), "a Show: no debugger");

        panel.invoke_set_step_break(step_id(1), 2);
        debug.invoke_debug(0);
        wait_for_debounce();
        let task = dispatched().expect("previewed");
        assert!(task.preview);
        assert_eq!(task.breakpoints[0].place.path.len(), 1, "the moved Show");
    }

    /// The floating bar's overview: every breakpoint in run order; a click
    /// selects its step; all Stops and the Show go separately.
    #[test]
    fn the_overview_lists_goes_to_and_removes_the_breakpoints() {
        use evanalyzer_cfg::core_types::BreakKind;
        let (ui, _ui_state, controller) =
            selected(vec![step("Threshold"), step("Blur"), step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        let debug = ui.global::<crate::DebugState>();
        let step_id = |i: usize| panel.get_active_commands().row_data(i).unwrap().step_id;
        panel.invoke_set_step_break(step_id(2), 1);
        panel.invoke_set_step_break(step_id(0), 1);
        panel.invoke_set_step_break(step_id(1), 2);
        drain_ui_queue();
        let marks: Vec<crate::DebugMark> = debug.get_marks().iter().collect();
        assert_eq!(
            marks.iter().map(|m| m.stop).collect::<Vec<_>>(),
            [true, false, true],
            "in run order"
        );
        assert_eq!((debug.get_stops(), debug.get_shows()), (2, 1));
        assert!(marks[1].text.contains("Blur"), "{}", marks[1].text);

        panel.set_selected_step_id(0);
        debug.invoke_go_to_mark(marks[2].key.clone());
        assert_eq!(panel.get_selected_step_id(), 2);
        debug.invoke_go_to_mark("9:9:0".into());
        assert_eq!(panel.get_selected_step_id(), 2, "no such breakpoint");

        debug.invoke_remove_all_stops();
        let left = controller.breakpoints();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, BreakKind::Show);
        assert_eq!(
            panel.get_step_marks().iter().collect::<Vec<i32>>(),
            [0, 2, 0]
        );
        debug.invoke_remove_show();
        assert!(controller.breakpoints().is_empty());
        assert_eq!(debug.get_marks().row_count(), 0);
    }

    /// The run waits at a Stop after a step: the bar says so, its row is
    /// marked, its image is the one compared. At a script's line with the
    /// editor closed, the Script step's card opens and asks for it, and the
    /// line's variables are there.
    #[test]
    fn a_pause_shows_its_place_its_image_and_its_variables() {
        use evanalyzer_app::images::{Image, ImageContainer, ImageSize, ManagedImage, Point2d};
        use evanalyzer_app::jobs::{Paused, PausedVariable};
        use evanalyzer_cfg::core_types::BreakPlace;
        use evanalyzer_cfg::core_types::ImageDimensionality;
        let (ui, _ui_state, controller) = selected(vec![step("Blur"), step("Script")]);
        let panel = ui.global::<PipelinesPanelState>();
        let debug = ui.global::<crate::DebugState>();
        let editor = ui.global::<crate::CodeEditorState>();
        let path = |i: usize| {
            let id = panel.get_active_commands().row_data(i).unwrap().step_id;
            vec![id.parse::<u32>().map(StepId).unwrap()]
        };
        let after_blur = BreakPlace::step(PipelineId(1), path(0));
        let in_script = BreakPlace::line(PipelineId(1), path(1), 3);
        let paused = |place: &BreakPlace| Paused {
            place: place.clone(),
            function: String::new(),
            at_breakpoint: true,
            variables: vec![PausedVariable {
                name: "sigma".into(),
                type_name: "float".into(),
                value: "1.5".into(),
            }],
            images: Vec::new(),
            image: Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::new(
                    ImageSize {
                        width: 2,
                        height: 2,
                    },
                    vec![0.25; 4],
                )
                .unwrap(),
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            segmentation: None,
            instances: None,
            objects: None,
            channel_idx: Some(0),
            tile_offset_x: 0,
            tile_offset_y: 0,
            tile_width: 2,
            tile_height: 2,
            nr_bits: 8,
        };
        let pause = |place: &BreakPlace| {
            breakpoints::show_pause(
                &ui.as_weak(),
                &controller.viewport_controller,
                &Arc::downgrade(&controller),
                paused(place),
            );
            drain_ui_queue();
        };

        pause(&after_blur);
        assert!(debug.get_paused() && !debug.get_paused_at_line());
        assert_eq!(panel.get_paused_row(), 0);
        assert!(!editor.get_paused(), "no line");
        assert!(
            controller
                .viewport_controller
                .breakpoint_value_at(0.5, 0.5)
                .is_some(),
            "its image"
        );
        debug.invoke_debug(0);
        assert!(!debug.get_paused(), "Continue");
        assert_eq!(panel.get_paused_row(), -1);

        pause(&in_script);
        assert!(debug.get_paused_at_line(), "the editor is closed");
        assert_eq!(panel.get_paused_row(), 1);
        assert_eq!(editor.get_paused_line(), 3);
        let variable = editor.get_variables().row_data(0).expect("sigma");
        assert_eq!(
            (
                variable.name.as_str(),
                variable.value.as_str(),
                variable.image
            ),
            ("sigma", "1.5", -1)
        );
        let asked = debug.get_open_script_count();
        assert_eq!(
            debug.get_open_script_step(),
            step_id_text(in_script.path[0])
        );
        assert_eq!(panel.get_selected_step_id(), 1);
        assert!(panel.get_active_commands().row_data(1).unwrap().expanded);
        debug.invoke_open_in_editor();
        assert_eq!(debug.get_open_script_count(), asked + 1, "asked again");
        debug.invoke_debug(3);
        assert!(!debug.get_paused() && !editor.get_paused(), "Stop");
    }

    /// A Stop set while the run waits joins the running session: no new
    /// run (the user keeps their place); Continue then pauses there.
    #[test]
    fn a_stop_set_while_paused_keeps_the_run() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold"), step("Blur")]);
        with_shown_image(&ui_state);
        let dispatched = || controller.task_request.0.lock().unwrap().take();
        let panel = ui.global::<PipelinesPanelState>();
        let step_id = |i: usize| panel.get_active_commands().row_data(i).unwrap().step_id;

        panel.invoke_set_step_break(step_id(0), 1);
        ui.global::<crate::DebugState>().invoke_debug(0);
        wait_for_debounce();
        let task = dispatched().expect("previewed");
        assert!(task.script_debugger.is_some(), "a Stop: a debugger");
        let session = controller.debug_session.lock().unwrap().clone().unwrap();
        let first = task.breakpoints[0].place.clone();
        *controller.paused_place.lock().unwrap() = Some(first.clone());

        panel.invoke_set_step_break(step_id(1), 1);
        wait_for_debounce();
        assert!(dispatched().is_none(), "no new run");
        let mut second = first.clone();
        *second.path.last_mut().unwrap() = step_id(1).parse::<u32>().map(StepId).unwrap();
        assert!(session.stops().contains(&second));
        assert!(session.stops().contains(&first));
    }

    /// Another image (or frame, z-slice) shown: the last one's breakpoint
    /// image goes (it would be compared with this one), the compare stays on.
    #[test]
    fn another_image_or_plane_drops_the_breakpoint_image_but_keeps_the_compare() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        controller.viewport_controller.set_breakpoint_channel(
            crate::editor::test_support::gray_container(vec![0.5; 16], 4, 4),
            None,
            None,
            0,
            0,
            4,
            4,
            8,
            Some(0),
        );
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        assert!(panel.get_has_breakpoint_image());
        ui.global::<crate::ViewportObjectState>().set_compare(true);

        ui_state.image_opened();
        drain_ui_queue();
        assert!(
            !panel.get_has_breakpoint_image(),
            "the last image's is gone"
        );
        assert!(
            controller
                .viewport_controller
                .breakpoint_tiles
                .read()
                .unwrap()
                .is_empty(),
            "and its RAM"
        );
        assert!(
            ui.global::<crate::ViewportObjectState>().get_compare(),
            "compare stays on"
        );

        // Another frame or z-slice: the same.
        controller.viewport_controller.set_breakpoint_channel(
            crate::editor::test_support::gray_container(vec![0.5; 16], 4, 4),
            None,
            None,
            0,
            0,
            4,
            4,
            8,
            Some(0),
        );
        drain_ui_queue();
        assert!(panel.get_has_breakpoint_image());
        ui_state.analyzed_plane_changed();
        drain_ui_queue();
        assert!(
            !panel.get_has_breakpoint_image(),
            "the last plane's is gone"
        );
        assert!(
            ui.global::<crate::ViewportObjectState>().get_compare(),
            "compare stays on"
        );
    }

    /// A pinned setting is marked on its card and listed in the Tuning
    /// panel with its step; pinning it again unpins it.
    #[test]
    fn a_pinned_setting_shows_in_the_tuning_panel_with_its_step() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold"), step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(panel.get_tuned_settings().row_count(), 0);

        panel.invoke_toggle_pin(1, "kernel_size".into());
        drain_ui_queue();
        assert!(ui_param(&ui, 1, "kernel_size").pinned);
        let tuned = panel.get_tuned_settings();
        assert_eq!(tuned.row_count(), 1);
        let pin = tuned.row_data(0).unwrap();
        assert_eq!(pin.step, 1);
        assert_eq!(pin.step_name, "Blur");
        assert_eq!(pin.param.name, "kernel_size");
        assert!(pin.param.pinned);

        panel.invoke_toggle_pin(1, "kernel_size".into());
        drain_ui_queue();
        assert!(!ui_param(&ui, 1, "kernel_size").pinned);
        assert_eq!(panel.get_tuned_settings().row_count(), 0);
    }

    /// A change in the Tuning panel is the step's setting change: the
    /// card and the panel show the new value.
    #[test]
    fn a_change_in_the_tuning_panel_changes_the_steps_setting() {
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_toggle_pin(0, "kernel_size".into());
        drain_ui_queue();
        let pin = panel.get_tuned_settings().row_data(0).unwrap();

        panel.invoke_param_changed(pin.step, pin.param.name.clone(), "7".into());
        drain_ui_queue();

        assert_eq!(ui_param(&ui, 0, "kernel_size").value, "7");
        assert_eq!(
            panel.get_tuned_settings().row_data(0).unwrap().param.value,
            "7"
        );
    }

    /// Pins belong to their step: one inserted above doesn't move them.
    #[test]
    fn a_pin_stays_with_its_step_when_a_step_is_inserted_above() {
        let (ui, ui_state, controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_toggle_pin(0, "kernel_size".into());
        drain_ui_queue();

        {
            let mut project = ui_state.get_project_write();
            let pipeline = project.settings.pipelines.first_mut().unwrap();
            let blur = pipeline.steps[0].clone();
            let mut other = blur.clone();
            other.id = evanalyzer_cfg::core_types::StepId(99);
            pipeline.steps.insert(0, other);
        }
        let pid = PipelineId(panel.get_active_pipeline_id() as u32);
        controller.sync_steps_of_selected_pipeline_to_slint(pid, false);
        drain_ui_queue();

        assert!(!ui_param(&ui, 0, "kernel_size").pinned);
        assert!(ui_param(&ui, 1, "kernel_size").pinned);
        assert_eq!(panel.get_tuned_settings().row_data(0).unwrap().step, 1);
    }

    /// "Add “Blur”" in the command palette appends the command to the shown
    /// pipeline, the same as through "Add step".
    #[test]
    fn a_command_added_from_the_palette_is_appended_as_a_step() {
        let (ui, ui_state, _controller) = selected(vec![step("Threshold")]);
        let palette =
            crate::editor::command_palette_controller::CommandPaletteController::new(ui.as_weak());
        palette.attach_callbacks();
        drain_ui_queue();
        let blur = ui
            .global::<CommandPickerState>()
            .get_all_commands()
            .iter()
            .find(|command| command.name == "Blur")
            .expect("Blur is a command")
            .id;

        ui.global::<crate::CommandPaletteState>()
            .invoke_run(format!("command:{blur}").into());
        drain_ui_queue();

        let project = ui_state.get_project();
        let steps = &project.settings.pipelines[0].steps;
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].command().map(|c| c.name()), Some("Blur"));
        assert_eq!(active_dialog(&ui), DialogType::None);
    }

    #[test]
    fn a_second_analysis_is_refused_while_one_runs() {
        let (ui, ui_state, controller) = selected(vec![]);
        ui_state.get_project_write().tmp_settings.current_project =
            Some(PathBuf::from("/data/exp/project.evaproj"));
        controller
            .analysis_running
            .store(true, std::sync::atomic::Ordering::SeqCst);

        ui.global::<PipelinesPanelState>().invoke_run_all();
        crate::helper::ui_thread::drain_ui_queue();

        assert_eq!(active_dialog(&ui), DialogType::Warning);
        assert!(
            ui.global::<WarningState>()
                .get_message()
                .contains("already running")
        );
    }

    /// Closing the analysis' card leaves a dialog the user opened alone.
    #[test]
    fn closing_the_analysis_card_leaves_another_dialog_open() {
        let (ui, _ui_state, _controller) = selected(vec![]);
        let running = ui.global::<PipelineRunningState>();
        running.set_active(true);
        running.set_done(true);
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::ProjectSettings);

        running.invoke_close();

        assert!(!running.get_active());
        assert_eq!(active_dialog(&ui), DialogType::ProjectSettings);
    }

    /// The preview's Cancel stops the preview - not the analysis.
    #[test]
    fn the_preview_has_its_own_cancel() {
        let (ui, _ui_state, controller) = selected(vec![]);
        let analysis = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        let preview = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        *controller.pipeline_cancel_flag.lock().unwrap() = Some(analysis.clone());
        *controller.preview_cancel_flag.lock().unwrap() = Some(preview.clone());

        ui.global::<PreviewRunState>().invoke_cancel();

        assert!(preview.is_cancelled());
        assert!(!analysis.is_cancelled());
    }

    /// A change while the whole image is previewed cancels it; once done,
    /// it is marked outdated - another image closes its note. A preview of
    /// the view is left alone.
    #[test]
    fn a_change_cancels_or_outdates_the_whole_image_preview() {
        let (ui, _ui_state, controller) = selected(vec![]);
        let state = ui.global::<PreviewRunState>();
        let preview = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        *controller.preview_cancel_flag.lock().unwrap() = Some(preview.clone());
        state.set_shown(true);

        // Of the view: nothing happens.
        controller.whole_image_preview_outdated(false);
        assert!(!preview.is_cancelled());

        state.set_whole_image(true);
        controller.whole_image_preview_outdated(false);
        assert!(preview.is_cancelled(), "running: cancelled");

        state.set_done(true);
        controller.whole_image_preview_outdated(false);
        assert!(state.get_outdated() && state.get_shown(), "done: outdated");

        controller.whole_image_preview_outdated(true);
        assert!(!state.get_shown(), "another image: closed");
    }

    #[test]
    fn disable_auto_preview_turns_the_toggle_off_in_the_ui() {
        let (ui, _ui_state, controller) = selected(vec![]);
        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        ui.global::<PipelinesPanelState>()
            .set_auto_preview_enabled(true);
        controller.disable_auto_preview();
        drain_ui_queue();
        assert!(!*controller.auto_preview_enabled.lock().unwrap());
        assert!(
            !ui.global::<PipelinesPanelState>()
                .get_auto_preview_enabled()
        );
    }

    #[test]
    fn settings_changes_with_auto_preview_arm_the_debounce_instead_of_running_at_once() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        ui.global::<PipelinesPanelState>().invoke_toggle_step(0);
        assert!(ui_state.is_dirty());
        assert!(
            controller.task_request.0.lock().unwrap().is_none(),
            "preview waits for the debounce timer"
        );
    }

    /// Pipelines synced while the shown one isn't among them (the first
    /// start, another project opened): none shown - the panel lists them.
    #[test]
    fn a_shown_pipeline_that_isnt_there_falls_back_to_none() {
        let (ui, _ui_state, controller) = selected(vec![step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.set_active_pipeline_id(42);
        controller.sync_pipelines_to_slint();
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), -1);
        assert_eq!(panel.get_active_commands().row_count(), 0);

        // One that is there stays.
        let id = panel.get_pipelines().row_data(0).unwrap().id;
        panel.set_active_pipeline_id(id);
        controller.sync_pipelines_to_slint();
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), id);
    }

    /// Another image (or series) shown with auto preview on: its preview
    /// is armed like after a change - and not without auto preview.
    #[test]
    fn opening_another_image_arms_the_auto_preview() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        let armed = || PREVIEW_DEBOUNCE.with(|timer| timer.running());

        ui_state.image_opened();
        drain_ui_queue();
        assert!(!armed(), "auto preview is off");

        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        ui_state.image_opened();
        drain_ui_queue();
        assert!(armed());
        assert!(
            controller.task_request.0.lock().unwrap().is_none(),
            "waits for the debounce timer"
        );
        PREVIEW_DEBOUNCE.with(|timer| timer.stop());
    }

    /// Another frame, z-slice or z-projection shown with auto preview on:
    /// its preview is armed like after a change - and not without auto
    /// preview.
    #[test]
    fn another_analyzed_plane_arms_the_auto_preview() {
        let (ui, ui_state, controller) = selected(vec![step("Threshold")]);
        let armed = || PREVIEW_DEBOUNCE.with(|timer| timer.running());

        ui_state.analyzed_plane_changed();
        drain_ui_queue();
        assert!(!armed(), "auto preview is off");

        ui.global::<PipelinesPanelState>().invoke_auto_preview(true);
        ui_state.analyzed_plane_changed();
        drain_ui_queue();
        assert!(armed());
        assert!(
            controller.task_request.0.lock().unwrap().is_none(),
            "waits for the debounce timer"
        );
        PREVIEW_DEBOUNCE.with(|timer| timer.stop());
    }

    #[test]
    fn browse_file_does_nothing_when_cancelled() {
        // The test UiState's file browser has no window: it reports
        // "cancelled" right away.
        let (ui, ui_state, _controller) = selected(vec![]);
        let token_before = ui.global::<PipelinesPanelState>().get_browse_result_token();
        ui.global::<PipelinesPanelState>().invoke_browse_file(
            "safetensors".into(),
            "/tmp".into(),
            3,
        );
        assert_eq!(
            ui.global::<PipelinesPanelState>().get_browse_result_token(),
            token_before
        );
        drain_ui_queue();
        assert!(step_names(&ui_state, 1).is_empty());
    }

    // ---- problems, wiring, viewing with values, keys ----

    /// Pipeline 1 uses SPOTS once: it extracts spots (its "Spot › Output
    /// class") and beads ("Bead › Output class"); the step gives the beads
    /// `bead_class`. The project has class 1 "Spot" and 2 "Bead".
    fn with_spots(bead_class: i64) -> (AppWindow, Arc<UiState>, Arc<PipelinesController>) {
        use evanalyzer_cfg::settings::classification_settings::Class;
        use evanalyzer_cfg::settings::modules::{ModuleInstance, ModuleParameterDef, ParamBinding};
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ExtractClassMappingSettings, ExtractObjectsSettings,
        };
        let (ui, ui_state, controller) = selected(vec![]);
        {
            let mut project = ui_state.get_project_write();
            for (id, name) in [(1, "Spot"), (2, "Bead")] {
                project.classification.classes_mut().push(Class {
                    id,
                    name: name.into(),
                    ..Default::default()
                });
            }
            let extract = |id: u32, class: u32| PipelineStepSettings {
                id: StepId(id),
                enabled: true,
                content: StepContent::Command(PipelineCommand::ExtractObjects(
                    ExtractObjectsSettings {
                        class_mapping: vec![ExtractClassMappingSettings {
                            segmentation_class: SegmentationClass(1),
                            object_class: ObjectClass::Global(class),
                        }],
                        ..Default::default()
                    },
                )),
                note: String::new(),
            };
            let parameter =
                |key: &str, section: &str, default: i64, step: u32| ModuleParameterDef {
                    key: ModuleParamKey::from(key),
                    label: "Output class".into(),
                    description: String::new(),
                    section: section.into(),
                    default: ParamValue::Int(default),
                    bindings: vec![ParamBinding {
                        step: StepId(step),
                        param: "class_mapping.0.object_class".into(),
                    }],
                };
            project.modules.push(ModuleDefinition {
                key: "SPOTS".into(),
                meta: MetaData {
                    name: "Spots".into(),
                    ..Default::default()
                },
                classes: vec![],
                steps: vec![extract(1, 1), extract(2, 2)],
                parameters: vec![
                    parameter("spot_output_class", "Spot", 1, 1),
                    parameter("bead_output_class", "Bead", 2, 2),
                ],
                origin: None,
            });
            project.pipelines[0].steps = vec![PipelineStepSettings {
                id: StepId(1),
                enabled: true,
                content: StepContent::Module(ModuleInstance {
                    key: "SPOTS".into(),
                    values: [(
                        ModuleParamKey::from("bead_output_class"),
                        ParamValue::Int(bead_class),
                    )]
                    .into(),
                }),
                note: String::new(),
            }];
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        (ui, ui_state, controller)
    }

    fn panel_problems(ui: &AppWindow) -> Vec<ProblemItem> {
        ui.global::<PipelinesPanelState>()
            .get_project_problems()
            .iter()
            .collect()
    }

    /// Beads given the spots' class: the card says so, at both parameters,
    /// and the panel lists it with where it is.
    #[test]
    fn a_problem_shows_on_the_card_at_its_parameters_and_in_the_panels_list() {
        let (ui, _ui_state, _controller) = with_spots(1);
        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap();
        let texts: Vec<String> = card.problems.iter().map(|p| p.text.to_string()).collect();
        assert_eq!(texts.len(), 1, "{texts:?}");
        assert!(
            texts[0].contains("both create objects of class 1 “Spot”"),
            "{}",
            texts[0]
        );
        assert_eq!(card.problem_errors, 0);
        for key in ["spot_output_class", "bead_output_class"] {
            let parameter = ui_param(&ui, 0, key);
            assert!(
                parameter.problem.contains("both create"),
                "{key}: {}",
                parameter.problem
            );
            assert!(!parameter.problem_error);
        }
        assert_eq!(
            ui_param(&ui, 0, "spot_output_class").wiring,
            "",
            "the wiring only in debug mode"
        );
        ui.global::<PipelinesPanelState>()
            .invoke_debug_mode_toggled(true);
        drain_ui_queue();
        assert_eq!(
            ui_param(&ui, 0, "spot_output_class").wiring,
            "Sets ExtractObjects › Class Mapping 1 · Object Class (step 1)"
        );
        let listed = panel_problems(&ui);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].r#where, "Pipeline 1 · #1");
        assert_eq!(listed[0].text, card.problems.row_data(0).unwrap().text);

        // Each its own class: nothing to show.
        let (ui, _ui_state, _controller) = with_spots(2);
        assert!(panel_problems(&ui).is_empty());
        assert_eq!(ui_param(&ui, 0, "bead_output_class").problem, "");
    }

    #[test]
    fn a_problems_fix_is_made_from_the_panel() {
        let (ui, ui_state, _controller) = with_spots(7);
        let listed = panel_problems(&ui);
        let missing = listed
            .iter()
            .find(|p| p.fix_label == "Add class 7")
            .unwrap_or_else(|| panic!("{listed:?}"));
        ui.global::<PipelinesPanelState>()
            .invoke_fix_problem(missing.index);
        drain_ui_queue();
        assert!(
            ui_state
                .get_project()
                .classification
                .classes()
                .iter()
                .any(|c| c.id == 7)
        );
        assert!(
            panel_problems(&ui)
                .iter()
                .all(|p| p.fix_label != "Add class 7"),
            "gone once fixed"
        );
    }

    #[test]
    fn showing_a_problem_expands_the_card_of_its_step() {
        let (ui, _ui_state, _controller) = with_spots(1);
        let panel = ui.global::<PipelinesPanelState>();
        assert!(!panel.get_active_commands().row_data(0).unwrap().expanded);
        panel.invoke_show_problem(panel_problems(&ui)[0].index);
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), 1);
        assert!(panel.get_active_commands().row_data(0).unwrap().expanded);
    }

    /// "Show step" on a failed preview: the pipeline it failed in, the card
    /// of its step expanded - nothing without a step.
    #[test]
    fn show_step_of_a_failed_preview_expands_the_card_of_its_step() {
        let (ui, ui_state, _controller) = with_spots(1);
        let (pipeline, step) = {
            let project = ui_state.get_project();
            (project.pipelines[0].id, project.pipelines[0].steps[0].id)
        };
        let panel = ui.global::<PipelinesPanelState>();
        let preview = ui.global::<PreviewRunState>();

        preview.invoke_show_step();
        drain_ui_queue();
        assert!(!panel.get_active_commands().row_data(0).unwrap().expanded);

        preview.set_failed_pipeline(pipeline.0 as i32);
        preview.set_failed_step(step.0 as i32);
        preview.invoke_show_step();
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), pipeline.0 as i32);
        assert!(panel.get_active_commands().row_data(0).unwrap().expanded);
    }

    /// "View" on a card shows the module with that step's values - and
    /// the step's problems at the settings they're about.
    #[test]
    fn viewing_a_module_shows_the_values_of_the_step_its_viewed_from() {
        let (ui, _ui_state, _controller) = with_spots(1);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_view_module(0);
        drain_ui_queue();
        assert!(panel.get_open_module_read_only());
        assert_eq!(
            panel.get_open_module_values(),
            "Shown with the values of step 1 in this pipeline"
        );
        let class_of = |step: usize| -> String {
            let mapping = ui_param(&ui, step, "class_mapping");
            mapping
                .group_items
                .row_data(0)
                .unwrap()
                .fields
                .iter()
                .find(|f| f.name == "object_class")
                .map(|f| f.value.to_string())
                .unwrap()
        };
        assert_eq!(class_of(1), "1", "the step's value, not the default 2");
        let mapping = ui_param(&ui, 1, "class_mapping");
        assert!(
            mapping.problem.contains("both create"),
            "{}",
            mapping.problem
        );
        assert_eq!(mapping.wiring, "", "only in debug mode");
        panel.invoke_debug_mode_toggled(true);
        drain_ui_queue();
        let mapping = ui_param(&ui, 1, "class_mapping");
        assert!(
            mapping.wiring.contains("Set by “Output class” (Bead)"),
            "{}",
            mapping.wiring
        );

        // Opened to edit: the defaults - not a step's values; this step is
        // the only use.
        panel.invoke_close_module();
        drain_ui_queue();
        panel.invoke_open_module(0);
        drain_ui_queue();
        assert_eq!(
            panel.get_open_module_values(),
            "Only this step uses this module - changes reach no other step"
        );
        // Without a problem the class mapping is an advanced setting.
        assert!(
            !ui_names(&panel.get_active_commands().row_data(1).unwrap().parameters)
                .contains(&"class_mapping".to_string())
        );
        panel.invoke_toggle_advanced(panel.get_active_commands().row_data(1).unwrap().id);
        drain_ui_queue();
        let advanced = panel
            .get_active_commands()
            .row_data(1)
            .unwrap()
            .advanced_parameters;
        let mapping = advanced
            .iter()
            .find(|p| p.name == "class_mapping")
            .expect("the class mapping among the advanced settings");
        let class = mapping
            .group_items
            .row_data(0)
            .unwrap()
            .fields
            .iter()
            .find(|f| f.name == "object_class")
            .map(|f| f.value.to_string());
        assert_eq!(class.as_deref(), Some("2"), "the module's default");
    }

    fn section_views(ui: &AppWindow, step: usize) -> Vec<SectionView> {
        ui.global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(step)
            .unwrap()
            .section_views
            .iter()
            .collect()
    }

    /// A module card's section shows its values on one line until it's
    /// opened - and stays open when the card is filled again.
    #[test]
    fn a_section_shows_its_values_until_its_opened() {
        let (ui, ui_state, controller) = with_a_module();
        {
            let mut project = ui_state.get_project_write();
            let definition = &mut project.modules[0];
            let step = definition.steps[0].id;
            evanalyzer_app::modules::toggle_exposed(definition, step, "kernel_size", "Kernel", "3");
            let key = definition.parameters[0].key.clone();
            evanalyzer_app::modules::set_parameter_section(definition, &key, "Staining 1");
        }
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), true);
        drain_ui_queue();
        let views = section_views(&ui, 1);
        assert_eq!(views.len(), 1);
        assert_eq!(
            (views[0].name.as_str(), views[0].kind, views[0].open),
            ("Staining 1", 0, false)
        );
        assert_eq!(views[0].summary, "3");
        let command = section_views(&ui, 0);
        assert_eq!(
            command
                .iter()
                .map(|v| (v.name.as_str(), v.kind))
                .collect::<Vec<_>>(),
            [("", 3)],
            "a command card: its settings as rows, always shown"
        );

        ui.global::<PipelinesPanelState>()
            .invoke_toggle_section(1, "Staining 1".into());
        assert!(section_views(&ui, 1)[0].open);
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), false);
        drain_ui_queue();
        assert!(section_views(&ui, 1)[0].open, "still open");
        ui.global::<PipelinesPanelState>()
            .invoke_toggle_section(1, "Staining 1".into());
        assert!(!section_views(&ui, 1)[0].open);
    }

    /// Sections with the same settings are one table - a row per section,
    /// its problems at the row and below the table.
    #[test]
    fn sections_with_the_same_settings_are_a_table() {
        let (ui, _ui_state, _controller) = with_spots(1);
        let views = section_views(&ui, 0);
        let kinds: Vec<(String, i32)> =
            views.iter().map(|v| (v.name.to_string(), v.kind)).collect();
        assert_eq!(kinds, [("Spot".to_string(), 1), ("Bead".to_string(), 2)]);
        let table = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap()
            .card_tables
            .row_data(0)
            .unwrap();
        assert_eq!(
            table.columns.iter().collect::<Vec<_>>(),
            [SharedString::from("Output class")]
        );
        let rows: Vec<CardTableRow> = table.rows.iter().collect();
        assert_eq!(
            rows.iter().map(|r| r.name.to_string()).collect::<Vec<_>>(),
            ["Spot", "Bead"]
        );
        assert_eq!(rows[1].cells.row_data(0).unwrap().value, "1");
        assert!(rows.iter().all(|r| r.problem == 1), "both rows collide");
        assert_eq!(table.problems.row_count(), 1);
        assert!(table.problems.row_data(0).unwrap().contains("both create"));

        // Each its own class: no marks.
        let (ui, _ui_state, _controller) = with_spots(2);
        let table = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap()
            .card_tables
            .row_data(0)
            .unwrap();
        assert_eq!(table.problems.row_count(), 0);
        assert!(table.rows.iter().all(|r| r.problem == 0));
    }

    /// A table row's pin pins its section's settings into the Tuning panel;
    /// again unpins them.
    #[test]
    fn a_table_rows_pin_pins_its_sections_settings() {
        let (ui, _ui_state, _controller) = with_spots(2);
        let panel = ui.global::<PipelinesPanelState>();
        let row = |i: usize| {
            panel
                .get_active_commands()
                .row_data(0)
                .unwrap()
                .card_tables
                .row_data(0)
                .unwrap()
                .rows
                .row_data(i)
                .unwrap()
        };

        panel.invoke_toggle_pin_section(0, "Bead".into());
        drain_ui_queue();
        assert!(row(1).cells.iter().all(|cell| cell.pinned));
        assert!(row(0).cells.iter().all(|cell| !cell.pinned));
        let tuned = panel.get_tuned_settings();
        assert_eq!(tuned.row_count(), row(1).cells.row_count());

        panel.invoke_toggle_pin_section(0, "Bead".into());
        drain_ui_queue();
        assert!(row(1).cells.iter().all(|cell| !cell.pinned));
        assert_eq!(panel.get_tuned_settings().row_count(), 0);
    }

    /// Real mouse events: a press and release at `at`.
    fn click_at(ui: &AppWindow, at: slint::LogicalPosition) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let window = ui.window();
        window.dispatch_event(WindowEvent::PointerMoved { position: at });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: PointerEventButton::Left,
        });
        drain_ui_queue();
    }

    fn center_of(e: &i_slint_backend_testing::ElementHandle) -> slint::LogicalPosition {
        let (at, size) = (e.absolute_position(), e.size());
        slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0)
    }

    /// The texts showing `text`, top to bottom.
    fn texts(ui: &AppWindow, text: &str) -> Vec<i_slint_backend_testing::ElementHandle> {
        let mut found: Vec<_> =
            i_slint_backend_testing::ElementHandle::find_by_element_type_name(ui, "Text")
                .filter(|t| t.accessible_label().is_some_and(|l| l == text) && t.size().width > 0.0)
                .collect();
        found.sort_by(|a, b| a.absolute_position().y.total_cmp(&b.absolute_position().y));
        found
    }

    /// A table row's pin sits in the card's margin, left of the row's
    /// name - no pin column on the right - and a click there pins the row.
    #[test]
    fn a_table_rows_pin_in_the_cards_margin_takes_a_click() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_spots(2);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let panel = ui.global::<PipelinesPanelState>();
        let commands = panel.get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);

        let pin = ElementHandle::find_by_accessible_label(&ui, "Pin Bead to the Tuning panel")
            .next()
            .expect("the row's pin");
        let name = texts(&ui, "Bead").pop().expect("the row's name");
        assert!(
            pin.absolute_position().x + pin.size().width <= name.absolute_position().x,
            "the pin ({}) is left of the name ({})",
            pin.absolute_position().x,
            name.absolute_position().x
        );

        click_at(&ui, center_of(&pin));
        let bead = panel
            .get_active_commands()
            .row_data(0)
            .unwrap()
            .card_tables
            .row_data(0)
            .unwrap()
            .rows
            .row_data(1)
            .unwrap();
        assert_eq!(bead.name, "Bead");
        assert!(bead.cells.iter().all(|cell| cell.pinned));
    }

    /// The settings dialog shows the step's sections as collapsible
    /// sections, "Advanced" the last: a click on its head opens it, a
    /// second closes it - the dialog's own state, not the card's.
    #[test]
    fn a_settings_dialog_section_opens_and_closes_on_its_head() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let panel = ui.global::<PipelinesPanelState>();
        let step_id = panel.get_active_commands().row_data(0).unwrap().step_id;
        panel.invoke_open_step_settings(step_id);
        drain_ui_queue();
        let card = panel.get_active_commands().row_data(0).unwrap();
        let advanced = card
            .advanced_parameters
            .row_data(0)
            .expect("Threshold has advanced settings")
            .display_name;
        let shown = || texts(&ui, advanced.as_str()).len();
        let closed = shown();

        let head = texts(&ui, "Advanced").pop().expect("the Advanced section");
        click_at(&ui, center_of(&head));
        assert_eq!(shown(), closed + 1, "open: its settings are shown");

        let head = texts(&ui, "Advanced").pop().expect("the Advanced section");
        click_at(&ui, center_of(&head));
        assert_eq!(shown(), closed, "closed again");
        assert!(
            !panel.get_active_commands().row_data(0).unwrap().expanded,
            "the card stays as it was"
        );
    }

    #[test]
    fn pins_are_kept_with_the_project() {
        let (ui, ui_state, _controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        let name = panel
            .get_active_commands()
            .row_data(0)
            .unwrap()
            .parameters
            .row_data(0)
            .unwrap()
            .name;

        panel.invoke_toggle_pin(0, name.clone());
        drain_ui_queue();
        let pins = ui_state.get_project().editor.pins.clone();
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].setting, name.as_str());
        assert!(ui_state.is_dirty());

        // Undo takes the pin back.
        assert!(ui_state.undo());
        assert!(ui_state.get_project().editor.pins.is_empty());
    }

    #[test]
    fn a_dragged_pipeline_moves_by_the_rows_and_stops_at_the_ends() {
        let (ui, ui_state, _controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        for _ in 0..2 {
            panel.invoke_new_pipeline();
            drain_ui_queue();
            ui.global::<PipelineEditState>().invoke_confirm();
            drain_ui_queue();
        }
        let order = || {
            ui_state
                .get_project()
                .pipelines
                .iter()
                .map(|p| p.id.0)
                .collect::<Vec<_>>()
        };
        let before = order();
        assert_eq!(before.len(), 3);

        panel.invoke_move_pipeline_by(before[0] as i32, 2);
        assert_eq!(order(), [before[1], before[2], before[0]]);
        panel.invoke_move_pipeline_by(before[0] as i32, -5);
        assert_eq!(order(), before, "back to the top, not beyond");
    }

    #[test]
    fn a_deselected_pipeline_shows_no_steps_and_survives_a_refresh() {
        let (ui, _ui_state, controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        assert!(panel.get_active_commands().row_count() > 0);

        panel.invoke_deselect_pipeline();
        assert_eq!(panel.get_active_pipeline_id(), -1);
        assert_eq!(panel.get_active_commands().row_count(), 0);

        // A refresh of the shown steps (e.g. after an undo) keeps showing none.
        controller.sync_steps_of_selected_pipeline_to_slint(
            PipelineId(panel.get_active_pipeline_id() as u32),
            false,
        );
        drain_ui_queue();
        assert_eq!(panel.get_active_commands().row_count(), 0);
        assert_eq!(panel.get_active_pipeline_id(), -1);
    }

    #[test]
    fn a_steps_pin_pins_all_its_settings_and_again_unpins_them() {
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        let card = panel.get_active_commands().row_data(0).unwrap();
        let pinnable = card
            .parameters
            .iter()
            .chain(card.advanced_parameters.iter())
            .filter(|p| !matches!(p.param_type, ParamType::Group | ParamType::Script))
            .count();
        assert!(pinnable > 0);

        panel.invoke_toggle_pin_step(0);
        drain_ui_queue();
        assert_eq!(panel.get_tuned_settings().row_count(), pinnable);

        panel.invoke_toggle_pin_step(0);
        drain_ui_queue();
        assert_eq!(panel.get_tuned_settings().row_count(), 0);
    }

    /// A setting of a list entry can be pinned: marked in the entry, in the
    /// Tuning panel as "List #1 · Setting", and changed there.
    #[test]
    fn a_list_entrys_setting_can_be_pinned_and_changed_in_the_tuning_panel() {
        let (ui, _ui_state, _controller) = selected(vec![step("Threshold")]);
        let panel = ui.global::<PipelinesPanelState>();
        if ui_param(&ui, 0, "thresholds").group_items.row_count() == 0 {
            panel.invoke_add_group_item(0, "thresholds".into());
            drain_ui_queue();
        }
        let leaves = || {
            ui_param(&ui, 0, "thresholds")
                .group_items
                .row_data(0)
                .unwrap()
                .fields
                .iter()
                .collect::<Vec<_>>()
        };
        let leaf = leaves()
            .into_iter()
            .find(|l| l.param_type == ParamType::Spinner || l.param_type == ParamType::Number)
            .expect("a number in the entry");
        let name = format!("thresholds.0.{}", leaf.name);

        panel.invoke_toggle_pin(0, name.clone().into());
        drain_ui_queue();
        assert!(
            leaves()
                .iter()
                .find(|l| l.name == leaf.name)
                .unwrap()
                .pinned
        );
        let pin = panel
            .get_tuned_settings()
            .row_data(0)
            .expect("in the Tuning panel");
        assert_eq!(pin.param.name, name);
        assert!(
            pin.param.display_name.contains("#1"),
            "{}",
            pin.param.display_name
        );

        panel.invoke_param_changed(pin.step, pin.param.name.clone(), "42".into());
        drain_ui_queue();

        assert_eq!(
            leaves().iter().find(|l| l.name == leaf.name).unwrap().value,
            "42"
        );
        assert_eq!(
            panel.get_tuned_settings().row_data(0).unwrap().param.value,
            "42"
        );
    }

    /// An expanded card draws its table: a row per section, side by side
    /// below the column's name.
    #[test]
    fn an_expanded_card_draws_its_table() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_spots(2);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let at = |label: &str| {
            let e = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label:?} not found"));
            e.absolute_position()
        };
        let (column, spot, bead) = (at("Output class"), at("Spot"), at("Bead"));
        assert!(
            column.y < spot.y && spot.y < bead.y,
            "{column:?} {spot:?} {bead:?}"
        );
        assert_eq!(spot.x, bead.x, "rows one below the other");
    }

    /// The table's cells share its width - each wide enough to use (a cell
    /// used to be 1px wide, its column's name elided to nothing).
    #[test]
    fn a_tables_cells_share_its_width() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_spots(2);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let column = ElementHandle::find_by_accessible_label(&ui, "Output class")
            .next()
            .expect("the column's name");
        assert!(
            column.size().width > 60.0,
            "column {}px",
            column.size().width
        );
        let fields: Vec<f32> = ElementHandle::find_by_accessible_label(&ui, "Spot")
            .chain(ElementHandle::find_by_accessible_label(&ui, "Bead"))
            .map(|e| e.size().width)
            .collect();
        assert!(!fields.is_empty());
    }

    /// A command card shows its settings as rows: the name left, the
    /// control right, on one line.
    #[test]
    fn a_command_cards_settings_are_rows() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let name = ui_param(&ui, 0, "kernel_size").display_name.to_string();
        let label = ElementHandle::find_by_accessible_label(&ui, &name)
            .next()
            .unwrap_or_else(|| panic!("{name}"));
        let field = ElementHandle::find_by_accessible_label(&ui, "Increase")
            .next()
            .expect("the spinner's +");
        let middle = |e: &ElementHandle| e.absolute_position().y + e.size().height / 2.0;
        assert!(
            (middle(&label) - middle(&field)).abs() < 8.0,
            "label at {}, field at {}",
            middle(&label),
            middle(&field)
        );
        assert!(label.absolute_position().x < field.absolute_position().x);
    }

    /// A changed setting is patched into its card in place - the rows show
    /// copies of the settings, and they take the new value too.
    #[test]
    fn a_changed_setting_reaches_the_row_showing_it() {
        let (ui, _ui_state, _controller) = selected(vec![step("Blur")]);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_param_changed(0, "kernel_size".into(), "7".into());
        drain_ui_queue();
        let card = panel.get_active_commands().row_data(0).unwrap();
        let shown = card
            .section_views
            .row_data(0)
            .unwrap()
            .params
            .iter()
            .find(|p| p.name == "kernel_size")
            .expect("in the row group");
        assert_eq!(shown.value, ui_param(&ui, 0, "kernel_size").value);
    }

    /// A changed setting only patches its card - the problems are checked
    /// again all the same: fixed, they're gone from the card, its settings
    /// and the panel's list.
    #[test]
    fn changing_a_setting_checks_the_problems_again() {
        let (ui, _ui_state, _controller) = with_spots(1);
        assert_eq!(panel_problems(&ui).len(), 1);
        ui.global::<PipelinesPanelState>().invoke_param_changed(
            0,
            "bead_output_class".into(),
            "2".into(),
        );
        drain_ui_queue();
        assert!(panel_problems(&ui).is_empty(), "{:?}", panel_problems(&ui));
        let card = ui
            .global::<PipelinesPanelState>()
            .get_active_commands()
            .row_data(0)
            .unwrap();
        assert_eq!(card.problems.row_count(), 0);
        assert_eq!(ui_param(&ui, 0, "spot_output_class").problem, "");
        assert_eq!(ui_param(&ui, 0, "bead_output_class").value, "2");

        // And back.
        ui.global::<PipelinesPanelState>().invoke_param_changed(
            0,
            "bead_output_class".into(),
            "1".into(),
        );
        drain_ui_queue();
        assert_eq!(panel_problems(&ui).len(), 1);
        assert!(
            ui_param(&ui, 0, "bead_output_class")
                .problem
                .contains("both create")
        );
    }

    /// Debug mode shows what only who looks into modules can act on: a
    /// module's own warnings, and where inside it a problem is.
    #[test]
    fn debug_mode_shows_a_modules_own_warnings_and_where_inside_problems_are() {
        let (ui, ui_state, controller) = with_spots(7);
        ui_state.get_project_write().modules[0].parameters.push(
            evanalyzer_cfg::settings::modules::ModuleParameterDef {
                key: ModuleParamKey::from("unused"),
                label: "Unused".into(),
                description: String::new(),
                section: String::new(),
                default: ParamValue::Int(0),
                bindings: vec![],
            },
        );
        controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(1), false);
        drain_ui_queue();
        let texts = |ui: &AppWindow| -> Vec<String> {
            panel_problems(ui)
                .iter()
                .map(|p| p.text.to_string())
                .collect()
        };
        assert_eq!(
            texts(&ui),
            ["“Output class” (Bead) is class 7, which the project doesn't have"]
        );
        ui.global::<PipelinesPanelState>()
            .invoke_debug_mode_toggled(true);
        drain_ui_queue();
        let all = texts(&ui);
        assert!(
            all.contains(
                &"“Output class” (Bead) is class 7, which the project doesn't have · in \
                  ExtractObjects (its step 2)"
                    .to_string()
            ),
            "{all:?}"
        );
        assert!(
            all.iter().any(|t| t.contains("\"Unused\" sets nothing")),
            "{all:?}"
        );
    }

    #[test]
    fn debug_mode_is_remembered() {
        let (ui, ui_state, _controller) = with_spots(1);
        let panel = ui.global::<PipelinesPanelState>();
        assert!(!panel.get_debug_mode());
        panel.invoke_debug_mode_toggled(true);
        drain_ui_queue();
        assert!(panel.get_debug_mode());
        assert!(ui_state.load_app_settings().debug_mode);
        panel.invoke_debug_mode_toggled(false);
        drain_ui_queue();
        assert!(!ui_state.load_app_settings().debug_mode);
        assert_eq!(ui_param(&ui, 0, "spot_output_class").wiring, "");
    }

    /// The problem strip is as high as its content: it doesn't stretch and
    /// take height from the step list - an open list used to push the
    /// cards down with a gap, more the taller the window.
    #[test]
    fn the_problem_strip_doesnt_stretch() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_spots(7);
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let commands = ui.global::<PipelinesPanelState>().get_active_commands();
        let mut card = commands.row_data(0).unwrap();
        card.expanded = true;
        commands.set_row_data(0, card);
        let y_of = |label: &str| {
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label}"))
                .absolute_position()
                .y
        };
        ui.global::<PipelinesPanelState>()
            .set_problems_expanded(true);
        let at = |height: f32| {
            ui.window()
                .set_size(slint::LogicalSize::new(1280.0, height));
            (y_of("Problems"), y_of("1 problems"))
        };
        let short = at(500.0);
        assert_eq!(at(700.0), short, "the strip's head and the card below it");
        assert_eq!(at(900.0), short);
    }

    /// The panel shows the problems: a strip with their count (its list
    /// opens on a click, a fix as a button), a badge on the card.
    #[test]
    fn the_panel_shows_a_problem_strip_and_a_badge_on_the_card() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_spots(7);
        ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Pipelines);
        let count = |label: &str| ElementHandle::find_by_accessible_label(&ui, label).count();
        assert_eq!(count("Problems"), 1, "the strip");
        assert_eq!(count("1 problems"), 1, "the card's badge");
        assert_eq!(count("Add class 7"), 0, "the list is closed");
        ui.global::<PipelinesPanelState>()
            .set_problems_expanded(true);
        // The button, and its text.
        assert!(count("Add class 7") > 0, "the fix in the open list");
    }

    /// A parameter's key follows its section and label once the settings
    /// dialog is closed - and the pipeline's values follow it.
    #[test]
    fn closing_the_settings_dialog_gives_parameters_keys_from_section_and_label() {
        let (ui, ui_state, _controller) = with_spots(5);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_open_module(0);
        drain_ui_queue();
        panel.invoke_open_module_settings();
        drain_ui_queue();
        let dialog = ui.global::<ModuleSettingsState>();
        dialog.invoke_parameter_name_edited("bead_output_class".into(), "Class".into());
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().modules[0].parameters[1].key.as_str(),
            "bead_output_class",
            "not while the dialog is open"
        );
        dialog.invoke_close();
        drain_ui_queue();
        let project = ui_state.get_project();
        assert_eq!(project.modules[0].parameters[1].key.as_str(), "bead_class");
        let StepContent::Module(instance) = &project.pipelines[0].steps[0].content else {
            panic!("a module step");
        };
        assert_eq!(
            instance.values.get(&ModuleParamKey::from("bead_class")),
            Some(&ParamValue::Int(5))
        );
    }

    // -- More of attach_callbacks -------------------------------------------

    fn pipeline_ids(ui: &AppWindow) -> Vec<i32> {
        ui.global::<PipelinesPanelState>()
            .get_pipelines()
            .iter()
            .map(|p| p.id)
            .collect()
    }

    #[test]
    fn a_pipeline_moves_to_a_place_in_the_order() {
        let (ui, ui_state, _controller) = selected(vec![]);
        add_pipeline(&ui_state, 2);
        add_pipeline(&ui_state, 3);
        let panel = ui.global::<PipelinesPanelState>();
        panel.invoke_move_pipeline_to(3, 0);
        drain_ui_queue();
        let order: Vec<u32> = ui_state
            .get_project()
            .pipelines
            .iter()
            .map(|p| p.id.0)
            .collect();
        assert_eq!(order, [3, 1, 2]);
        assert_eq!(pipeline_ids(&ui), [3, 1, 2]);
        assert!(ui_state.is_dirty());
        // To the bottom (past the end: the last place).
        panel.invoke_move_pipeline_to(3, 99);
        drain_ui_queue();
        assert_eq!(pipeline_ids(&ui), [1, 2, 3]);
        // A pipeline that isn't there: nothing.
        panel.invoke_move_pipeline_to(42, 0);
        drain_ui_queue();
        assert_eq!(pipeline_ids(&ui), [1, 2, 3]);
    }

    #[test]
    fn the_previous_and_next_pipeline_are_selected_and_stop_at_the_ends() {
        let (ui, ui_state, controller) = selected(vec![]);
        add_pipeline(&ui_state, 2);
        controller.sync_pipelines_to_slint();
        drain_ui_queue();
        let panel = ui.global::<PipelinesPanelState>();
        assert_eq!(panel.get_active_pipeline_id(), 1);
        panel.invoke_switch_pipeline(1);
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), 2);
        assert_eq!(panel.get_active_pipeline_name(), "Pipeline 2");
        // Past the last one: stays.
        panel.invoke_switch_pipeline(1);
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), 2);
        panel.invoke_switch_pipeline(-1);
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), 1);
        panel.invoke_switch_pipeline(-1);
        drain_ui_queue();
        assert_eq!(panel.get_active_pipeline_id(), 1);
    }

    #[test]
    fn the_editing_bar_names_a_pipelines_memory_and_scratchpad_source() {
        use evanalyzer_cfg::core_types::MemoryId;
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller(ui.as_weak());
        add_pipeline_with(&ui_state, 1, ImageAddress::Scratchpad, vec![]);
        add_pipeline_with(
            &ui_state,
            2,
            ImageAddress::Memory(MemoryId::PipelineContext(4)),
            vec![],
        );
        add_pipeline_with(
            &ui_state,
            3,
            ImageAddress::Memory(MemoryId::ModuleContext(2)),
            vec![],
        );
        controller.attach_callbacks();
        controller.sync_pipelines_to_slint();
        let panel = ui.global::<PipelinesPanelState>();
        for (id, shown) in [(1, "Scratchpad"), (2, "Shared[4]"), (3, "Module[2]")] {
            controller.sync_steps_of_selected_pipeline_to_slint(PipelineId(id), false);
            drain_ui_queue();
            assert_eq!(panel.get_active_pipeline_image_source(), shown, "{id}");
        }
    }

    #[test]
    fn a_modules_parameter_values_read_as_text() {
        assert_eq!(param_value_display(&ParamValue::Bool(true)), "on");
        assert_eq!(param_value_display(&ParamValue::Bool(false)), "off");
        assert_eq!(param_value_display(&ParamValue::Int(-3)), "-3");
        assert_eq!(param_value_display(&ParamValue::Float(0.5)), "0.5");
        assert_eq!(param_value_display(&ParamValue::Text("abc".into())), "abc");
        assert_eq!(
            param_value_display(&ParamValue::List(vec![
                ParamValue::Int(1),
                ParamValue::Text("x".into()),
                ParamValue::Bool(true),
            ])),
            "1, x, on"
        );
        assert_eq!(param_value_display(&ParamValue::List(vec![])), "");
    }

    #[test]
    fn every_command_category_has_a_short_name() {
        let all = [
            (CommandCategory::Preprocess, "Preprocess"),
            (CommandCategory::Segment, "Segment"),
            (CommandCategory::InstanceSegmentation, "Instance Seg."),
            (CommandCategory::Extract, "Extract"),
            (CommandCategory::Object, "Object"),
            (CommandCategory::Measure, "Measure"),
            (CommandCategory::Dataset, "Dataset"),
            (CommandCategory::Utility, "Utility"),
        ];
        for (category, name) in all {
            assert_eq!(category_name(category), name);
        }
    }
}

/// How an analysis ended, for the "ended while away" notice.
fn describe_end(state: &evanalyzer_app::jobs::JobState) -> String {
    use evanalyzer_app::jobs::JobState;
    match state {
        JobState::Succeeded => "finished".into(),
        JobState::Cancelled => "cancelled".into(),
        JobState::Failed(message) => format!("failed ({message})"),
        JobState::Running { .. } => "running".into(),
    }
}

#[cfg(test)]
mod color_filter_range_tests {
    use super::*;

    fn def(name: &str, value: &str) -> ParameterDef {
        ParameterDef {
            name: name.into(),
            display_name: name.into(),
            description: String::new(),
            value: value.into(),
            param_type: evanalyzer_cfg::settings::parameter_def::ParamType::Spinner,
            options: Vec::new(),
            min: 0.0,
            max: 360.0,
            step: 1.0,
            groups: Vec::new(),
            default_value: String::new(),
            advanced: false,
            option_advanced: Vec::new(),
            option_keys: &[],
            unit_of: &[],
            section: String::new(),
        }
    }

    /// A Color Filter card gets its six values for the range editor, any
    /// other step none.
    #[test]
    fn a_color_filter_card_gets_its_range() {
        let defs: Vec<ParameterDef> = COLOR_FILTER_RANGE
            .iter()
            .zip(["340", "20", "0.2", "1", "0.1", "0.9"])
            .map(|(n, v)| def(n, v))
            .collect();
        assert_eq!(
            color_filter_range(COLOR_FILTER_COMMAND_NAME, &defs),
            [340.0, 20.0, 0.2, 1.0, 0.1, 0.9]
        );
        assert!(color_filter_range("Threshold", &defs).is_empty());
        assert!(color_filter_range(COLOR_FILTER_COMMAND_NAME, &defs[..5]).is_empty());
    }
}

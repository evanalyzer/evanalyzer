//! # project_controller
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::AnalysisRunningCloseState;
use crate::AppWindow;
use crate::DialogType;
use crate::FileRequest;
use crate::GlobalAppState;
use crate::ImagesListState;
use crate::PipelinesPanelState;
use crate::ProjectTemplateDef;
use crate::ProjectTemplateState;
use crate::TagFilterChip;
use crate::ToolbarState;
use crate::UiState;
use crate::UnsavedChangesState;
use crate::WarningState;
use crate::editor::classification_controller::ClassificationController;
use crate::editor::images_list_controller::ImagesListController;
use crate::editor::pipelines_controller::PipelinesController;
use crate::editor::project_settings_controller::ProjectSettingsController;
use crate::editor::results_list_controller::ResultsListController;
use crate::editor::start_page_controller as start_page;
use crate::editor::template_controller::TemplateController;
use evanalyzer_app::backend::Backend;
use evanalyzer_app::project::SaveProjectActions;
use evanalyzer_app::project::{cite_project, export_project_script};
use evanalyzer_app::templates::load_project_template_from_file;
use evanalyzer_app::templates::load_project_templates;
use evanalyzer_cfg::MODULE_TEMPLATE_EXTENSION;
use evanalyzer_cfg::PROJECT_FILE_EXTENSIONS;
use evanalyzer_cfg::PROJECT_FILE_TEMPLATE_EXTENSIONS;
use evanalyzer_cfg::settings::templates::ProjectTemplate;
use evanalyzer_gui_slint::ProjectAuthor;
use log::{info, warn};
use slint::ComponentHandle;
use slint::{ModelRc, SharedString, VecModel};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Sentinel shown as the first entry of the category `ComboBox`; selecting it
/// clears the category filter rather than matching a real category name.
const ALL_CATEGORIES: &str = "All categories";

/// Current state of the "New from Project Template" picker's category/tag
/// filters. Empty `category` and `tags` mean "no filter" (show everything).
#[derive(Default, Clone)]
struct TemplateFilter {
    category: String,
    tags: BTreeSet<String>,
}

/// An action that would discard the current project's unsaved changes if run
/// immediately - gated behind [`ProjectController::guard_discard`], which
/// runs it right away if the project is clean, or stashes it and prompts the
/// user (Save / Discard / Cancel) if it isn't.
enum PendingAction {
    New,
    OpenProject(PathBuf),
    OpenProjectTemplate(PathBuf),
    Quit,
    /// Show the "Connect to server" dialog (connecting closes the project).
    OpenConnectDialog,
    /// Back to this computer (closes the project).
    Disconnect,
}

/// What the "Analysis running" dialog was asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AfterAnalysisQuestion {
    Quit,
    Disconnect,
    /// Another project: the action is in `ProjectController::switch_after_analysis`.
    SwitchProject,
}

pub struct ProjectController {
    pub(crate) ui: slint::Weak<AppWindow>,
    pub(crate) app_state: Arc<UiState>,
    pub(crate) image_list_controller: Arc<ImagesListController>,
    pub(crate) project_settings_controller: Arc<ProjectSettingsController>,
    pub(crate) classification_controller: Arc<ClassificationController>,
    pub(crate) pipelines_controller: Arc<PipelinesController>,
    pub(crate) results_list_controller: Arc<ResultsListController>,
    pub(crate) template_controller: Arc<TemplateController>,
    /// Project templates currently shown in the "New from Project Template"
    /// dialog. Reloaded from disk whenever the dialog is opened.
    project_templates: Mutex<Vec<ProjectTemplate>>,
    /// Category/tag filter currently applied to `project_templates` in the
    /// picker. Reset whenever the dialog is (re)opened.
    template_filter: Mutex<TemplateFilter>,
    /// The open/import/quit action waiting on the unsaved-changes dialog's
    /// answer, if any (see [`PendingAction`]).
    pending_action: Mutex<Option<PendingAction>>,
    /// What the "Analysis running" dialog's answer leads to.
    after_analysis_question: Mutex<AfterAnalysisQuestion>,
    /// What opens another project once the running analysis was asked about.
    switch_after_analysis: Mutex<Option<PendingAction>>,
}

impl ProjectController {
    pub fn new(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        image_list_controller: Arc<ImagesListController>,
        project_settings_controller: Arc<ProjectSettingsController>,
        classification_controller: Arc<ClassificationController>,
        pipelines_controller: Arc<PipelinesController>,
        results_list_controller: Arc<ResultsListController>,
        template_controller: Arc<TemplateController>,
    ) -> Self {
        Self {
            ui,
            app_state,
            image_list_controller,
            project_settings_controller,
            classification_controller,
            pipelines_controller,
            results_list_controller,
            template_controller,
            project_templates: Mutex::new(Vec::new()),
            template_filter: Mutex::new(TemplateFilter::default()),
            pending_action: Mutex::new(None),
            after_analysis_question: Mutex::new(AfterAnalysisQuestion::Quit),
            switch_after_analysis: Mutex::new(None),
        }
    }

    /// "File > New": replaces the current project with a fresh, blank,
    /// unsaved one and resets every panel to match - same full reset as
    /// [`Self::open_new_project`] (image list, settings, classification,
    /// pipelines, results files), just starting from
    /// `ProjectWithRuntime::default()` instead of reading a file. Left
    /// clean (`clear_dirty`) rather than dirty: an untouched blank project
    /// has nothing to lose by closing without saving, same as a fresh
    /// document in most editors reads as unmodified until you actually type
    /// something into it.
    ///
    /// Unlike `open_new_project`, this never calls
    /// `image_list_controller.set_new_image_root` - a blank project's image
    /// root is empty, and running that path's "does this root still exist"
    /// check against an empty path would pop the Missing Images dialog for
    /// no reason.
    pub fn create_new_project(self: Arc<Self>) {
        self.app_state.new_project();
        self.image_list_controller.sync_image_list_to_slint();
        self.project_settings_controller
            .sync_project_settings_to_slint();
        self.classification_controller
            .sync_classification_to_slint();
        // Another project: nothing of the last one shown.
        self.pipelines_controller.project_switched();
        self.image_list_controller.clear_shown_image();
        self.results_list_controller.project_switched();
        // A brand-new project has no unsaved changes yet - also updates the
        // window title to the "untitled" state (see `clear_dirty`).
        self.app_state.clear_dirty();

        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui_ready) = ui_weak.upgrade() {
                ui_ready
                    .global::<ImagesListState>()
                    .set_act_image_root_dir("".into());
            }
        })
        .ok();
        // Nothing open: the start page.
        start_page::set_active(&self.ui, true, None);
        start_page::push_recent(&self.ui, &self.app_state);
        info!("New project created!")
    }

    /// Initializes and opens a new project based on the provided image path.
    ///
    /// This is a top-level coordination method that:
    /// 1. Tears down the current project session and clears existing metadata.
    /// 2. Resolves the directory structure for the new project location.
    /// 3. Resets the Slint UI state (lists, histograms, and viewports) to reflect
    ///    the new project's context.
    ///
    /// # Arguments
    /// * `project_path` - A string slice representing the path to the project file
    ///
    /// # Threading
    /// This method typically triggers a chain of synchronous state resets followed
    /// by an asynchronous filesystem scan to populate the new image list.
    pub fn open_new_project(self: Arc<Self>, project_path: &PathBuf) {
        if let Err(e) = self.app_state.load_project(project_path) {
            warn!("Could not open project {:?}: {}", project_path, e);
            self.show_warning(
                "Cannot open project",
                &format!("Failed to open '{}': {e}", project_path.display()),
            );
            return;
        }

        let image_root_dir = {
            let mut project = self.app_state.get_project_write();
            project.rest_current_image_path();
            project.images.root.clone().unwrap_or_default()
        };

        // Do all the project load tasks here
        self.image_list_controller.sync_image_list_to_slint();
        self.project_settings_controller
            .sync_project_settings_to_slint();
        self.classification_controller
            .sync_classification_to_slint();
        // Another project: nothing of the last one shown.
        self.pipelines_controller.project_switched();
        self.image_list_controller.clear_shown_image();
        self.results_list_controller.project_switched();
        // A freshly opened project has no unsaved changes yet - also updates
        // the window title to the newly opened file (see `clear_dirty`).
        self.app_state.clear_dirty();

        let ui_weak = self.ui.clone();
        let image_root_dir_str = image_root_dir.to_string_lossy().into_owned();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui_ready) = ui_weak.upgrade() {
                ui_ready
                    .global::<ImagesListState>()
                    .set_act_image_root_dir(image_root_dir_str.into());
            }
        })
        .ok();
        // Special handling. We set the image root dir to check if the images exist, else a root dir selection dialof will be opened
        self.image_list_controller
            .set_new_image_root(&image_root_dir);
        // Opening wrote to the project above - nothing of that to undo.
        self.app_state.clear_undo_history();
        // Next: picking an image.
        start_page::remember_current_project(&self.app_state);
        start_page::set_active(&self.ui, false, Some(crate::WorkspaceMode::Images));
        info!("Project opened!")
    }

    /// Loads a `ProjectTemplate` from an arbitrary path (picked via the
    /// generic "Open" dialog, unlike [`Self::apply_project_template`] which
    /// picks from the bundled/user templates folders) and applies it to the
    /// current project, same as confirming it in the "New from Project
    /// Template" picker would.
    pub fn open_project_template_file(self: Arc<Self>, path: &PathBuf) {
        let template = match load_project_template_from_file(self.app_state.backend().files(), path)
        {
            Ok(template) => template,
            Err(e) => {
                warn!("Could not load project template {:?}: {}", path, e);
                self.show_warning(
                    "Cannot open project template",
                    &format!("Failed to load '{}': {e}", path.display()),
                );
                return;
            }
        };

        let manager = self.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            manager.apply_project_template_value(&template);
        })
        .ok();
    }

    /// Shows the generic warning dialog (error style) with `title`/`message`.
    fn show_warning(&self, title: &str, message: &str) {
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

    /// Attach UI callbacks related to image operations.
    ///
    /// This method registers handlers on the global ImagesListState (currently the
    /// `on_image_filter_text_changed` callback) so that UI-driven image filter actions
    /// are propagated to the background manager and the UI is refreshed on the
    /// Slint event loop.
    ///
    /// Behavior:
    /// - Clones required handles (UI and application state) so the closures can be
    ///   stored and invoked later.
    /// - The registered callback captures a worker/project manager and a weak UI
    ///   handle. It schedules work on the Slint event loop using
    ///   `slint::invoke_from_event_loop`.
    /// - Inside the event loop it attempts to upgrade the weak UI handle; if the
    ///   UI still exists it calls `update_image_list_in_sync` on the manager to
    ///   update the image list to reflect the applied filter.
    ///
    /// Notes:
    /// - The function is non-blocking from the caller's perspective; updates are
    ///   dispatched to the event loop.
    /// - If the UI has been dropped the callback is a no-op (the weak upgrade
    ///   fails). Any errors from scheduling are ignored via `.ok()`.
    pub fn attach_callbacks(self: &Arc<Self>) {
        let ui_handle = self.ui.clone();
        if let Some(ui) = ui_handle.upgrade() {
            // New file - guarded the same as Open/Import/Quit, since it
            // discards the current project's unsaved changes too.
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>().on_new_file_clicked(move || {
                manager.guard_discard(PendingAction::New);
            });

            // Open file
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>().on_open_file_clicked(move || {
                manager.open_file_handler();
            });

            // Open image (one file)
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>().on_open_image_clicked(move || {
                manager.open_image_handler();
            });

            // Save (saves to existing path, prompts if none)
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>().on_save_file_clicked(move || {
                manager.save_project();
            });

            // Save As (always prompts for a new path)
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_save_as_file_clicked(move || {
                    manager.save_project_as_handler();
                });

            // Save project as template
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_save_project_as_template_clicked(move || {
                    let name = manager.app_state.get_project().meta.name.clone();
                    manager
                        .template_controller
                        .start_project_template_save(name);
                });

            // New from project template - open the picker dialog
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_new_from_project_template_clicked(move || {
                    manager.open_project_template_dialog();
                });

            // Project template picker: select - update detail pane
            let manager = Arc::clone(self);
            ui.global::<ProjectTemplateState>().on_select(move |id| {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                let templates = manager.project_templates.lock().expect("Poisoned");
                if let Some(template) = templates.get(id as usize) {
                    let detail = project_template_to_def(id, template);
                    let picker = ui.global::<ProjectTemplateState>();
                    picker.set_detail(detail);
                    picker.set_has_detail(true);
                }
            });

            // Project template picker: confirm - apply template to the project
            let manager = Arc::clone(self);
            ui.global::<ProjectTemplateState>().on_confirm(move |id| {
                manager.apply_project_template(id);
            });

            // Project template picker: cancel - close dialog
            let manager = Arc::clone(self);
            ui.global::<ProjectTemplateState>().on_cancel(move || {
                if let Some(ui) = manager.ui.upgrade() {
                    ui.global::<GlobalAppState>()
                        .set_active_dialog(DialogType::None);
                }
            });

            // Project template picker: category filter changed
            let manager = Arc::clone(self);
            ui.global::<ProjectTemplateState>()
                .on_select_category(move |category| {
                    let mut filter = manager.template_filter.lock().expect("Poisoned");
                    filter.category = if category.as_str() == ALL_CATEGORIES {
                        String::new()
                    } else {
                        category.to_string()
                    };
                    drop(filter);
                    manager.refresh_filtered_templates();
                });

            // Project template picker: tag chip toggled
            let manager = Arc::clone(self);
            ui.global::<ProjectTemplateState>()
                .on_toggle_tag(move |tag| {
                    let tag = tag.to_string();
                    let mut filter = manager.template_filter.lock().expect("Poisoned");
                    if !filter.tags.remove(&tag) {
                        filter.tags.insert(tag);
                    }
                    drop(filter);
                    manager.refresh_filtered_templates();
                });

            // Open website in the system browser
            ui.global::<ToolbarState>().on_open_website(|| {
                crate::helper::ui_thread::spawn(|| {
                    #[cfg(target_os = "linux")]
                    let _ = std::process::Command::new("xdg-open")
                        .arg("https://evanalyzer.org")
                        .spawn();
                    #[cfg(target_os = "macos")]
                    let _ = std::process::Command::new("open")
                        .arg("https://evanalyzer.org")
                        .spawn();
                    #[cfg(target_os = "windows")]
                    let _ = std::process::Command::new("cmd")
                        .args(["/c", "start", "", "https://evanalyzer.org"])
                        .spawn();
                });
            });

            // Export project template for cite
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_cite_project_clicked(move || {
                    manager.export_project_cite();
                });

            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_export_script_clicked(move || {
                    manager.export_project_script();
                });

            // Unsaved-changes dialog: "Save" - save first, then only run the
            // pending action (if any) once the save actually succeeded. If
            // the user cancels the save-as file picker, or the save fails,
            // the pending action is left in place and nothing is discarded.
            let manager = Arc::clone(self);
            ui.global::<UnsavedChangesState>().on_save(move || {
                let manager = Arc::clone(&manager);
                manager.clone().save_project_then(move |saved| {
                    if saved
                        && let Some(action) =
                            manager.pending_action.lock().expect("Poisoned").take()
                    {
                        manager.run_pending_action(action);
                    }
                });
            });

            // Unsaved-changes dialog: "Discard changes" - drop the pending
            // action's guard and run it, losing the unsaved edits.
            let manager = Arc::clone(self);
            ui.global::<UnsavedChangesState>().on_discard(move || {
                if let Some(action) = manager.pending_action.lock().expect("Poisoned").take() {
                    manager.run_pending_action(action);
                }
            });

            // Unsaved-changes dialog: "Cancel" - drop the pending action,
            // leave the current project open untouched.
            let manager = Arc::clone(self);
            ui.global::<UnsavedChangesState>().on_cancel(move || {
                *manager.pending_action.lock().expect("Poisoned") = None;
            });

            // Closing the window: if there are unsaved changes, keep the
            // window open and route the close through the same
            // Save/Discard/Cancel guard as opening another project - the
            // default behaviour (silently hide the window) would otherwise
            // discard unsaved work with no confirmation.
            // A running analysis is asked about first (keep it running on
            // the server, or cancel it), then unsaved changes.
            let manager = Arc::clone(self);
            ui.window().on_close_requested(move || {
                if manager.script_editor_holds() {
                    slint::CloseRequestResponse::KeepWindowShown
                } else if manager
                    .pipelines_controller
                    .analysis_running
                    .load(Ordering::SeqCst)
                {
                    manager.ask_about_running_analysis(AfterAnalysisQuestion::Quit);
                    slint::CloseRequestResponse::KeepWindowShown
                } else if manager.app_state.is_dirty() {
                    manager.guard_discard(PendingAction::Quit);
                    slint::CloseRequestResponse::KeepWindowShown
                } else {
                    slint::CloseRequestResponse::HideWindow
                }
            });

            let manager = Arc::clone(self);
            ui.global::<AnalysisRunningCloseState>()
                .on_keep_running(move || manager.after_analysis_question());
            let manager = Arc::clone(self);
            ui.global::<AnalysisRunningCloseState>()
                .on_cancel_analysis(move || {
                    if let Some(cancel) = manager
                        .pipelines_controller
                        .pipeline_cancel_flag
                        .lock()
                        .unwrap()
                        .as_ref()
                    {
                        cancel.cancel();
                    }
                    manager.after_analysis_question();
                });
            let manager = Arc::clone(self);
            ui.global::<AnalysisRunningCloseState>().on_back(move || {
                manager.switch_after_analysis.lock().unwrap().take();
            });

            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_connect_clicked(move || manager.request_connect());
            let manager = Arc::clone(self);
            ui.global::<ToolbarState>()
                .on_disconnect_clicked(move || manager.request_disconnect());
        }
    }

    /// Evaluates the file type of a given path and dispatches the appropriate loading sequence.
    ///
    /// This is the primary entry point for file interactions. It performs a
    /// preliminary check on the file extension or header to determine if the
    /// target is:
    /// 1. **An Image**: Triggers the standard image viewing/processing pipeline.
    /// 2. **A Result**: Loads previously saved analysis or output data.
    /// 3. **A Project**: Restores a full workspace session, including root paths and state.
    /// 4. **A Template**: Applies predefined configurations or filter stacks to the current view.
    ///
    /// # Threading
    /// Initial file-type identification is synchronous. Depending on the identified
    /// type, it may spawn background threads for heavy I/O (e.g., loading large
    /// project manifests or decoding high-resolution images).
    fn open_file_handler(self: &Arc<Self>) {
        // The backend's formats - in remote mode the worker's.
        let image_formats = self.app_state.backend().image_formats();
        let image_formats: Vec<&str> = image_formats.iter().map(String::as_str).collect();
        let mut allowed_files = image_formats.clone();
        allowed_files.push(PROJECT_FILE_EXTENSIONS);
        allowed_files.push(PROJECT_FILE_TEMPLATE_EXTENSIONS);
        allowed_files.push(MODULE_TEMPLATE_EXTENSION);

        let request = FileRequest::open_file("Open")
            .filter("Supported files", &allowed_files)
            .filter("Image files", &image_formats)
            .filter("Project files", &[PROJECT_FILE_EXTENSIONS])
            .filter(
                "Project template files",
                &[PROJECT_FILE_TEMPLATE_EXTENSIONS],
            )
            .filter("Module files", &[MODULE_TEMPLATE_EXTENSION]);
        let manager = Arc::clone(self);
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            crate::helper::ui_thread::spawn(move || {
                let ext = path.extension().and_then(|ext| ext.to_str());

                if ext == Some(PROJECT_FILE_EXTENSIONS) {
                    manager.guard_discard(PendingAction::OpenProject(path));
                } else if ext == Some(PROJECT_FILE_TEMPLATE_EXTENSIONS) {
                    manager.guard_discard(PendingAction::OpenProjectTemplate(path));
                } else if ext == Some(MODULE_TEMPLATE_EXTENSION) {
                    manager.add_module_file(&path);
                } else {
                    manager.image_list_controller.open_new_image(&path);
                }
            });
        });
    }

    /// Adds module file `path` (`.evamodule`) to the project's modules - a
    /// copy, as from the module library - and says how to use it.
    fn add_module_file(self: &Arc<Self>, path: &std::path::Path) {
        let backend = self.app_state.backend();
        let template = match evanalyzer_app::templates::load_module_template_from_file(
            backend.files(),
            path,
        ) {
            Ok(template) => template,
            Err(e) => {
                self.show_warning("Cannot open the module", &e.to_string());
                return;
            }
        };
        let name = template.module.meta.name.clone();
        let inserted = {
            let mut project = self.app_state.get_project_write();
            evanalyzer_app::modules::insert_module_template(
                &mut project,
                &template,
                &evanalyzer_app::modules::library_name(path),
            )
        };
        match inserted {
            Ok(_) => {
                self.app_state.mark_dirty();
                self.pipelines_controller.modules_changed();
                self.show_info(
                    "Module added",
                    &format!(
                        "“{name}” is in the project now - use it in a pipeline with \
                         Add step › Modules."
                    ),
                );
            }
            Err(e) => self.show_warning("Cannot add the module", &e.to_string()),
        }
    }

    /// The info dialog with `message` (an info icon, not the warning sign).
    fn show_info(&self, title: &str, message: &str) {
        let title = title.to_owned();
        let message = message.to_owned();
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let warning = ui.global::<WarningState>();
                warning.set_info(true);
                warning.set_title(title.into());
                warning.set_message(message.into());
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
            }
        }) {
            warn!("Failed to show info dialog: {e}");
        }
    }

    /// Opens one image file: shown right away, its folder the project's
    /// images (as when it is opened with "Open…").
    fn open_image_handler(self: &Arc<Self>) {
        // The backend's formats - in remote mode the worker's.
        let image_formats = self.app_state.backend().image_formats();
        let image_formats: Vec<&str> = image_formats.iter().map(String::as_str).collect();
        let request = FileRequest::open_file("Open image")
            .filter("Image files", &image_formats)
            .start_in(
                self.app_state
                    .get_project()
                    .images
                    .root
                    .clone()
                    .unwrap_or_default(),
            );
        let manager = Arc::clone(self);
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            crate::helper::ui_thread::spawn(move || {
                manager.image_list_controller.open_new_image(&path);
            });
        });
    }

    /// Serializes the current project state and persists it to the filesystem.
    ///
    /// This method captures the "Source of Truth" from the application state,
    /// including image lists, metadata, and user-defined settings, and writes
    /// it to the project's configuration file.
    ///
    /// # Threading
    /// To prevent UI "stutter" during disk I/O, the serialization and file-writing
    /// process is typically executed on a background thread. The UI is notified
    /// once the save operation is successfully committed.
    ///
    /// # Reliability
    /// In a production environment, this should ideally implement an "atomic save"
    /// pattern (writing to a temporary file first) to prevent data corruption
    /// in the event of a power failure or crash during the write process.
    /// Always shows a Save As dialog, regardless of whether a project path exists.
    fn save_project_as_handler(self: &Arc<Self>) {
        let in_thread = self.clone();
        self.app_state
            .file_browser
            .open(self.save_project_request(), move |path| {
                let Some(path) = path else {
                    return;
                };
                crate::helper::ui_thread::spawn(move || {
                    // Bind to an owned `Result` first so the write guard from
                    // `get_project_write()` is dropped at this `let` (not kept
                    // alive across the match arms below, which - as a `match`
                    // scrutinee temporary - it otherwise would be). `clear_dirty()`
                    // calls `set_window_title()`, which takes a *read* lock on the
                    // same project `RwLock`; still holding the write guard there
                    // deadlocks the thread against itself.
                    let result = in_thread
                        .app_state
                        .get_project_write()
                        .save_project_as(in_thread.app_state.backend().files(), &path);
                    match result {
                        Ok(_) => {
                            info!("Project saved as: {}", path.display());
                            in_thread.app_state.clear_dirty();
                            start_page::remember_current_project(&in_thread.app_state);
                        }
                        Err(msg) => {
                            warn!("Project not saved: {}", msg);
                        }
                    }
                });
            });
    }

    /// "Save project" dialog, starting next to the current project file.
    fn save_project_request(&self) -> FileRequest {
        let current = self
            .app_state
            .get_project()
            .tmp_settings
            .current_project
            .clone();
        let mut request = FileRequest::save_file("Save project")
            .filter("Project files", &[PROJECT_FILE_EXTENSIONS]);
        if let Some(current) = current {
            if let Some(name) = current.file_name() {
                request = request.file_name(&name.to_string_lossy());
            }
            request = request.start_in(current);
        }
        request
    }

    fn save_project(self: &Arc<Self>) {
        self.save_project_then(|_saved| {});
    }

    fn export_project_cite(self: &Arc<Self>) {
        let request = FileRequest::save_file("Export citation")
            .filter("Markdown files", &["md"])
            .file_name("citation.md");
        let in_thread = self.clone();
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            crate::helper::ui_thread::spawn(move || {
                let project_settings = &in_thread.app_state.get_project().settings;
                let result = cite_project(
                    in_thread.app_state.backend().files(),
                    project_settings,
                    &path,
                );
                match result {
                    Ok(_) => {
                        info!("Project cite saved as: {}", path.display());
                    }
                    Err(msg) => {
                        warn!("Project cite not saved: {}", msg);
                    }
                }
            });
        });
    }

    /// Writes all pipelines as one Python file; says so when something in
    /// it is incomplete or it couldn't be written.
    fn export_project_script(self: &Arc<Self>) {
        let request = FileRequest::save_file("Export as Python script")
            .filter("Python files", &["py"])
            .file_name("pipelines.py");
        let in_thread = self.clone();
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            crate::helper::ui_thread::spawn(move || {
                let result = export_project_script(
                    in_thread.app_state.backend().files(),
                    &in_thread.app_state.get_project().settings,
                    &path,
                );
                match result {
                    Ok(warnings) => {
                        info!("Pipelines saved as: {}", path.display());
                        if !warnings.is_empty() {
                            in_thread
                                .show_warning("The script is incomplete", &warnings.join("\n"));
                        }
                    }
                    Err(e) => {
                        in_thread.show_warning("Cannot write the script", &e.to_string());
                    }
                }
            });
        });
    }

    /// Saves the project (prompting for a path first if none is set yet,
    /// same as [`Self::save_project_as_handler`]) and calls `on_done(true)`
    /// once the save actually succeeded, or `on_done(false)` if it failed or
    /// the user cancelled the file picker. Used both for the plain "Save"
    /// button and to resume a guarded action after the user picks "Save" on
    /// the unsaved-changes dialog.
    ///
    /// # Threading
    /// The path check below is a cheap in-memory read; everything that
    /// touches disk (serialization, the write, and - if needed - the file
    /// picker's blocking dialog) runs on a background thread so the UI
    /// thread never blocks on save I/O, mirroring `save_project_as_handler`.
    fn save_project_then(self: &Arc<Self>, on_done: impl FnOnce(bool) + Send + 'static) {
        let has_path = self
            .app_state
            .get_project()
            .tmp_settings
            .current_project
            .is_some();

        if !has_path {
            let in_thread = self.clone();
            self.app_state
                .file_browser
                .open(self.save_project_request(), move |path| {
                    let Some(path) = path else {
                        on_done(false);
                        return;
                    };
                    crate::helper::ui_thread::spawn(move || {
                        // See the comment in `save_project_as_handler` above -
                        // same fix: drop the write guard at this `let` instead of
                        // holding it across the match arms, where `clear_dirty()`
                        // would deadlock trying to re-acquire it for reading.
                        let result = in_thread
                            .app_state
                            .get_project_write()
                            .save_project_as(in_thread.app_state.backend().files(), &path);
                        let ok = result.is_ok();
                        match result {
                            Ok(_) => {
                                info!("Project saved: {}", path.display());
                                in_thread.app_state.clear_dirty();
                                start_page::remember_current_project(&in_thread.app_state);
                            }
                            Err(msg) => {
                                warn!("Project not saved: {}", msg);
                            }
                        }
                        on_done(ok);
                    });
                });
            return;
        }

        let in_thread = self.clone();
        crate::helper::ui_thread::spawn(move || {
            // Same deadlock-avoidance shape as above: `result` is an owned
            // value, so the write guard from `get_project_write()` is
            // dropped at this `let`, before `clear_dirty()` (which takes a
            // read lock) runs in the match arm below.
            let result = in_thread
                .app_state
                .get_project_write()
                .save_project(in_thread.app_state.backend().files());
            let ok = result == SaveProjectActions::Success;
            match result {
                SaveProjectActions::Success => {
                    info!("Project saved");
                    in_thread.app_state.clear_dirty();
                    start_page::remember_current_project(&in_thread.app_state);
                }
                SaveProjectActions::PleaseSelectFile => {
                    warn!("Project has no path to save to");
                }
                SaveProjectActions::Error => {
                    warn!("Could not save project");
                }
            }
            on_done(ok);
        });
    }

    /// Runs `action` immediately if the project has no unsaved changes;
    /// otherwise stashes it and shows the unsaved-changes confirmation
    /// dialog, whose Save/Discard/Cancel buttons resolve it (wired in
    /// [`Self::attach_callbacks`]).
    /// An open script editor (canvas F): with changes not applied it is
    /// shown with a notice and `true` (the caller does nothing - its draft
    /// isn't lost); without, it closes. Off the UI thread: `false`.
    fn script_editor_holds(&self) -> bool {
        let Some(ui) = self.ui.upgrade() else {
            return false;
        };
        let editor = ui.global::<crate::CodeEditorState>();
        if !editor.get_is_open() {
            return false;
        }
        if editor.get_dirty() {
            ui.global::<crate::LayoutState>().set_mode(editor.get_tab());
            editor.set_notice("Apply or cancel the script first".into());
            return true;
        }
        editor.invoke_cancel();
        false
    }

    fn guard_discard(self: &Arc<Self>, action: PendingAction) {
        if self.script_editor_holds() {
            return;
        }
        // Another project while an analysis runs: asked about it first.
        let switches_project = matches!(
            action,
            PendingAction::New
                | PendingAction::OpenProject(_)
                | PendingAction::OpenProjectTemplate(_)
        );
        if switches_project
            && self
                .pipelines_controller
                .analysis_running
                .load(Ordering::SeqCst)
        {
            *self.switch_after_analysis.lock().unwrap() = Some(action);
            self.ask_about_running_analysis(AfterAnalysisQuestion::SwitchProject);
            return;
        }
        self.guard_unsaved(action);
    }

    /// `action` - after unsaved changes are saved or discarded.
    fn guard_unsaved(self: &Arc<Self>, action: PendingAction) {
        if !self.app_state.is_dirty() {
            self.run_pending_action(action);
            return;
        }
        *self.pending_action.lock().expect("Poisoned") = Some(action);
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::UnsavedChangesConfirm);
            }
        })
        .ok();
    }

    /// Asks what to do with the running analysis before `then` - see
    /// [`Self::after_analysis_question`] for the answer.
    fn ask_about_running_analysis(&self, then: AfterAnalysisQuestion) {
        *self.after_analysis_question.lock().unwrap() = then;
        let remote = self.app_state.backend().is_remote();
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AnalysisRunningCloseState>();
                state.set_remote(remote);
                state.set_disconnecting(then == AfterAnalysisQuestion::Disconnect);
                state.set_switching_project(then == AfterAnalysisQuestion::SwitchProject);
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::AnalysisRunningClose);
            }
        })
        .ok();
    }

    /// The running analysis has been dealt with (kept running on the
    /// server, or cancelled): go on with what the question was for.
    fn after_analysis_question(self: &Arc<Self>) {
        let then = *self.after_analysis_question.lock().unwrap();
        match then {
            AfterAnalysisQuestion::Quit => self.quit_unless_unsaved(),
            AfterAnalysisQuestion::Disconnect => self.guard_discard(PendingAction::Disconnect),
            AfterAnalysisQuestion::SwitchProject => {
                if let Some(action) = self.switch_after_analysis.lock().unwrap().take() {
                    self.guard_unsaved(action);
                }
            }
        }
    }

    /// "File > Connect to server": the dialog - after unsaved changes are
    /// dealt with, since connecting closes the project. Not while an
    /// analysis runs on this computer (it would end with the switch).
    pub(crate) fn request_connect(self: &Arc<Self>) {
        let local = !self.app_state.backend().is_remote();
        if local
            && self
                .pipelines_controller
                .analysis_running
                .load(Ordering::SeqCst)
        {
            self.show_warning(
                "An analysis is running",
                "Connecting to a server ends the analysis running on this computer. \
                 Wait for it to finish, or cancel it first.",
            );
            return;
        }
        self.guard_discard(PendingAction::OpenConnectDialog);
    }

    /// "File > Disconnect": back to this computer. An analysis running on
    /// the server is asked about first (it can keep running there).
    pub(crate) fn request_disconnect(self: &Arc<Self>) {
        if !self.app_state.backend().is_remote() {
            return;
        }
        if self
            .pipelines_controller
            .analysis_running
            .load(Ordering::SeqCst)
        {
            self.ask_about_running_analysis(AfterAnalysisQuestion::Disconnect);
        } else {
            self.guard_discard(PendingAction::Disconnect);
        }
    }

    /// Moves the window to `backend` - a server, or back to this computer:
    /// closes the open project (its paths mean the old backend's files),
    /// points the file dialogs there, takes on that user's preferences,
    /// leaves the results, and follows an analysis running on a
    /// server. The old backend's connection is closed.
    pub(crate) fn switch_backend(self: &Arc<Self>, backend: Arc<dyn Backend>) {
        info!("Working on {} from now on", backend.description());
        let old = self.app_state.app.switch_backend(Arc::clone(&backend));
        old.disconnect();
        self.app_state
            .file_browser
            .set_backend(Arc::clone(&backend));
        self.app_state.reload_app_settings();
        Arc::clone(self).create_new_project();
        self.app_state.set_window_title(false);

        let manager = Arc::clone(self);
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            // The other backend's results are closed by `create_new_project`.
            crate::apply_appearance(&ui, &manager.app_state);
        })
        .ok();
        self.pipelines_controller.follow_server_analyses();
    }

    /// Closes the window - through the unsaved-changes dialog if needed.
    fn quit_unless_unsaved(self: &Arc<Self>) {
        if self.app_state.is_dirty() {
            self.guard_discard(PendingAction::Quit);
        } else {
            self.run_pending_action(PendingAction::Quit);
        }
    }

    /// Executes a [`PendingAction`], safe to call from either the UI thread
    /// or a background thread: I/O-bound actions dispatch their own
    /// background thread, `Quit` dispatches onto the UI event loop.
    fn run_pending_action(self: &Arc<Self>, action: PendingAction) {
        match action {
            PendingAction::New => {
                let manager = self.clone();
                crate::helper::ui_thread::spawn(move || manager.create_new_project());
            }
            PendingAction::OpenProject(path) => {
                let manager = self.clone();
                crate::helper::ui_thread::spawn(move || manager.open_new_project(&path));
            }
            PendingAction::OpenProjectTemplate(path) => {
                let manager = self.clone();
                crate::helper::ui_thread::spawn(move || manager.open_project_template_file(&path));
            }
            PendingAction::OpenConnectDialog => {
                let ui_weak = self.ui.clone();
                crate::helper::ui_thread::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.global::<crate::ConnectState>().invoke_opened();
                        ui.global::<GlobalAppState>()
                            .set_active_dialog(DialogType::ConnectServer);
                    }
                })
                .ok();
            }
            PendingAction::Disconnect => {
                let local = self.app_state.local_backend();
                self.switch_backend(local);
            }
            PendingAction::Quit => {
                let ui_weak = self.ui.clone();
                crate::helper::ui_thread::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        let _ = ui.window().hide();
                    }
                })
                .ok();
            }
        }
    }

    /// Opens the project file at `path` - first asking about unsaved
    /// changes, as File › Open does.
    pub(crate) fn open_project_guarded(self: &Arc<Self>, path: PathBuf) {
        self.guard_discard(PendingAction::OpenProject(path));
    }

    /// Opens the "New from Project Template" dialog.
    ///
    /// The dialog opens immediately with an empty list; the available
    /// templates are loaded from disk in the background and populated once
    /// ready, so a slow filesystem doesn't delay opening the dialog.
    fn open_project_template_dialog(self: &Arc<Self>) {
        let manager = self.clone();
        *self.template_filter.lock().expect("Poisoned") = TemplateFilter::default();
        if let Some(ui) = self.ui.upgrade() {
            let picker = ui.global::<ProjectTemplateState>();
            picker.set_selected_id(-1);
            picker.set_has_detail(false);
            picker.set_templates(ModelRc::new(VecModel::from(
                Vec::<ProjectTemplateDef>::new(),
            )));
            picker.set_categories(ModelRc::new(VecModel::from(vec![SharedString::from(
                ALL_CATEGORIES,
            )])));
            picker.set_tag_chips(ModelRc::new(VecModel::from(Vec::<TagFilterChip>::new())));
            picker.set_filters_active(false);
            ui.global::<GlobalAppState>()
                .set_active_dialog(DialogType::ProjectTemplate);
        }
        crate::helper::ui_thread::spawn(move || {
            let templates: Vec<ProjectTemplate> =
                load_project_templates(manager.app_state.backend().as_ref())
                    .into_iter()
                    .map(|(_path, template)| template)
                    .collect();
            *manager.project_templates.lock().expect("Poisoned") = templates;

            if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
                let Some(ui) = manager.ui.upgrade() else {
                    return;
                };
                if ui.global::<GlobalAppState>().get_active_dialog() != DialogType::ProjectTemplate
                {
                    return;
                }
                manager.refresh_filtered_templates();
            }) {
                warn!("Failed to populate project template picker: {}", e);
            }
        });
    }

    /// Recomputes the category/tag facets and the filtered template list from
    /// `project_templates` + `template_filter`, and pushes them to the picker.
    ///
    /// Called whenever the dialog is (re)opened or a filter changes. `id`s in
    /// the resulting `ProjectTemplateDef`s are always indices into the full
    /// (unfiltered) `project_templates`, since that's what `on_select` /
    /// `on_confirm` look up by.
    fn refresh_filtered_templates(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let templates = self.project_templates.lock().expect("Poisoned");
        let filter = self.template_filter.lock().expect("Poisoned").clone();

        let mut categories_seen: BTreeSet<String> = BTreeSet::new();
        let mut tags_seen: BTreeSet<String> = BTreeSet::new();
        for t in templates.iter() {
            if !t.meta.category.is_empty() {
                categories_seen.insert(t.meta.category.clone());
            }
            tags_seen.extend(t.meta.tags.iter().filter(|s| !s.is_empty()).cloned());
        }

        let mut categories: Vec<SharedString> = vec![SharedString::from(ALL_CATEGORIES)];
        categories.extend(categories_seen.into_iter().map(SharedString::from));

        let tag_chips: Vec<TagFilterChip> = tags_seen
            .into_iter()
            .map(|name| {
                let active = filter.tags.contains(&name);
                TagFilterChip {
                    name: name.into(),
                    active,
                }
            })
            .collect();

        let defs: Vec<ProjectTemplateDef> = templates
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                let category_ok = filter.category.is_empty() || t.meta.category == filter.category;
                let tags_ok = filter.tags.is_empty()
                    || t.meta.tags.iter().any(|tag| filter.tags.contains(tag));
                category_ok && tags_ok
            })
            .map(|(idx, t)| project_template_to_def(idx as i32, t))
            .collect();

        let picker = ui.global::<ProjectTemplateState>();
        let still_visible = defs.iter().any(|d| d.id == picker.get_selected_id());
        if !still_visible {
            picker.set_selected_id(-1);
            picker.set_has_detail(false);
        }
        picker.set_categories(ModelRc::new(VecModel::from(categories)));
        picker.set_tag_chips(ModelRc::new(VecModel::from(tag_chips)));
        picker.set_filters_active(!filter.category.is_empty() || !filter.tags.is_empty());
        picker.set_templates(ModelRc::new(VecModel::from(defs)));
    }

    /// Replaces the current project's classification, plate and pipeline
    /// settings with the ones from the selected project template, then
    /// re-syncs the affected panels.
    fn apply_project_template(self: &Arc<Self>, id: i32) {
        let template = {
            let templates = self.project_templates.lock().expect("Poisoned");
            templates.get(id as usize).cloned()
        };
        let Some(template) = template else {
            warn!(
                "project template picker confirm: unknown template id {}",
                id
            );
            return;
        };
        self.apply_project_template_value(&template);
    }

    /// Applies a `ProjectTemplate` (already loaded, from wherever) to the
    /// current project and refreshes every affected UI panel. Must run on
    /// the UI thread - touches Slint globals directly, not just through the
    /// `sync_*_to_slint` methods.
    fn apply_project_template_value(self: &Arc<Self>, template: &ProjectTemplate) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };

        let first_pipeline_id = {
            let mut project = self.app_state.get_project_write();
            project.apply_project_template(template);
            project.pipelines.first().map(|p| p.id)
        };
        self.app_state.mark_dirty();
        // Images first, as for any project: where its images come in.
        start_page::set_active(&self.ui, false, Some(crate::WorkspaceMode::Images));

        self.project_settings_controller
            .sync_project_settings_to_slint();
        self.classification_controller
            .sync_classification_to_slint();
        self.pipelines_controller.sync_pipelines_to_slint();

        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);

        match first_pipeline_id {
            Some(pid) => {
                self.pipelines_controller
                    .sync_steps_of_selected_pipeline_to_slint(pid, true);
                let ui_weak = self.ui.clone();
                crate::helper::ui_thread::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.global::<PipelinesPanelState>()
                            .set_active_pipeline_id(pid.0 as i32);
                    }
                })
                .ok();
            }
            None => {
                let ui_weak = self.ui.clone();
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
    }
}

/// Builds the `ProjectTemplateDef` shown in the "New from Project Template"
/// dialog for a loaded `ProjectTemplate`.
fn project_template_to_def(id: i32, template: &ProjectTemplate) -> ProjectTemplateDef {
    let authors: Vec<ProjectAuthor> = template
        .meta
        .authors
        .clone()
        .into_iter()
        .map(|x| ProjectAuthor {
            full_name: x.full_name.into(),
            organization: x.organization.into(),
        })
        .collect();

    let tags: Vec<SharedString> = template
        .meta
        .tags
        .iter()
        .cloned()
        .map(SharedString::from)
        .collect();

    ProjectTemplateDef {
        id,
        name: template.meta.name.clone().into(),
        short_description: template.meta.short_description.clone().into(),
        description: template.meta.description.clone().into(),
        authors: ModelRc::new(VecModel::from(authors)),
        creation_time: template
            .meta
            .creation_time
            .format("%Y-%m-%d")
            .to_string()
            .into(),
        pipeline_count: template.pipelines.len() as i32,
        category: template.meta.category.clone().into(),
        tags: ModelRc::new(VecModel::from(tags)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use evanalyzer_app::project::ImageListExt;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
    use evanalyzer_cfg::settings::classification_settings::ClassificationSettings;
    use evanalyzer_cfg::settings::meta_data::{AuthorInformation, MetaData};
    use evanalyzer_cfg::settings::pipeline_settings::PipelineSettings;
    use evanalyzer_cfg::settings::plate_settings::PlateSettings;
    use slint::Model;
    use std::path::Path;

    fn template_with_meta(meta: MetaData, pipeline_count: usize) -> ProjectTemplate {
        ProjectTemplate {
            meta,
            classification: ClassificationSettings::default(),
            plate: PlateSettings::default(),
            pipelines: (0..pipeline_count)
                .map(|_| PipelineSettings {
                    name: "".into(),
                    steps: Vec::new(),
                    id: PipelineId(0),
                    description: None,
                    image_source: ImageAddress::Scratchpad,
                    enabled: true,
                    sections: Vec::new(),
                    runs_on: Default::default(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn project_template_to_def_carries_the_given_id_and_pipeline_count() {
        let template = template_with_meta(MetaData::default(), 3);
        let def = project_template_to_def(7, &template);

        assert_eq!(def.id, 7);
        assert_eq!(def.pipeline_count, 3);
    }

    #[test]
    fn project_template_to_def_uses_the_first_author_as_the_primary_author() {
        let meta = MetaData {
            authors: vec![AuthorInformation {
                full_name: "Ada Lovelace".into(),
                organization: "Org 01".into(),
            }],
            ..Default::default()
        };
        let def = project_template_to_def(0, &template_with_meta(meta, 0));

        assert_eq!(def.authors.row_data(0).unwrap().full_name, "Ada Lovelace");
        assert_eq!(def.authors.row_data(0).unwrap().organization, "Org 01");
    }

    #[test]
    fn project_template_to_def_joins_remaining_authors_as_co_authors() {
        let meta = MetaData {
            authors: vec![
                AuthorInformation {
                    full_name: "Ada Lovelace".into(),
                    organization: "Org 01".into(),
                },
                AuthorInformation {
                    full_name: "Alan Turing".into(),
                    organization: "Org 02".into(),
                },
                AuthorInformation {
                    full_name: "Grace Hopper".into(),
                    organization: "Org 03".into(),
                },
            ],
            ..Default::default()
        };
        let def = project_template_to_def(0, &template_with_meta(meta, 0));

        assert_eq!(def.authors.row_data(0).unwrap().full_name, "Ada Lovelace");
        assert_eq!(def.authors.row_data(0).unwrap().organization, "Org 01");

        assert_eq!(def.authors.row_data(1).unwrap().full_name, "Alan Turing");
        assert_eq!(def.authors.row_data(1).unwrap().organization, "Org 02");

        assert_eq!(def.authors.row_data(2).unwrap().full_name, "Grace Hopper");
        assert_eq!(def.authors.row_data(2).unwrap().organization, "Org 03");
    }

    #[test]
    fn project_template_to_def_leaves_author_empty_when_no_authors_are_set() {
        let def = project_template_to_def(0, &template_with_meta(MetaData::default(), 0));

        assert_eq!(def.authors.row_count(), 0);
    }

    #[test]
    fn project_template_to_def_formats_creation_time_as_year_month_day() {
        let meta = MetaData {
            creation_time: chrono::DateTime::parse_from_rfc3339("2026-03-05T12:34:56Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            ..Default::default()
        };
        let def = project_template_to_def(0, &template_with_meta(meta, 0));

        assert_eq!(def.creation_time.as_str(), "2026-03-05");
    }

    #[test]
    fn project_template_to_def_copies_tags_into_the_slint_model() {
        let meta = MetaData {
            tags: vec!["cells".to_string(), "uptake".to_string()],
            ..Default::default()
        };
        let def = project_template_to_def(0, &template_with_meta(meta, 0));

        let tags: Vec<String> = def.tags.iter().map(|t| t.to_string()).collect();
        assert_eq!(tags, vec!["cells".to_string(), "uptake".to_string()]);
    }

    // -- guard_discard / run_pending_action -----------------------------------

    use crate::editor::histogram_controller::HistogramController;
    use crate::editor::image_meta_controller::ImageMetaController;
    use crate::editor::object_list_controller::ObjectListController;
    use crate::editor::results_state_controller::ResultsStateController;
    use crate::editor::test_support::test_ui_state;
    use crate::editor::viewport_controller::ViewportController;

    fn make_controller() -> (Arc<UiState>, Arc<ProjectController>) {
        make_controller_on(slint::Weak::default(), test_ui_state())
    }

    /// All controllers wired to `ui` (a dead `Weak` for project-state-only
    /// tests, a real window for UI tests).
    pub(crate) fn make_controller_on(
        ui: slint::Weak<AppWindow>,
        ui_state: Arc<UiState>,
    ) -> (Arc<UiState>, Arc<ProjectController>) {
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
        let image_list_controller = Arc::new(ImagesListController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
            Arc::new(HistogramController::new(
                ui.clone(),
                ui_state.clone(),
                viewport_controller.clone(),
            )),
            Arc::new(ImageMetaController::new(
                ui.clone(),
                ui_state.clone(),
                viewport_controller.clone(),
            )),
            object_list_controller.clone(),
            Arc::new(
                crate::editor::classification_controller::ClassificationController::new(
                    ui.clone(),
                    ui_state.clone(),
                    object_list_controller.clone(),
                    viewport_controller.clone(),
                ),
            ),
        ));
        let project_settings_controller =
            Arc::new(ProjectSettingsController::new(ui.clone(), ui_state.clone()));
        let classification_controller = Arc::new(ClassificationController::new(
            ui.clone(),
            ui_state.clone(),
            object_list_controller.clone(),
            viewport_controller.clone(),
        ));
        let template_controller = Arc::new(TemplateController::new(ui.clone(), ui_state.clone()));
        let pipelines_controller = Arc::new(PipelinesController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
            template_controller.clone(),
            crate::editor::test_support::test_focus_controller(
                ui.clone(),
                &ui_state,
                &object_list_controller,
                &viewport_controller,
            ),
        ));
        let results_table_controller = Arc::new(ResultsStateController::new(
            ui.clone(),
            ui_state.clone(),
            image_list_controller.clone(),
        ));
        let results_list_controller = Arc::new(ResultsListController::new(
            ui.clone(),
            ui_state.clone(),
            results_table_controller,
        ));
        let controller = Arc::new(ProjectController::new(
            ui.clone(),
            ui_state.clone(),
            image_list_controller,
            project_settings_controller,
            classification_controller,
            pipelines_controller,
            results_list_controller,
            template_controller,
        ));
        (ui_state, controller)
    }

    /// A worker on a free port serving this machine, and a client of it.
    fn remote_backend() -> Arc<dyn Backend> {
        use evanalyzer_app::remote::{RemoteBackend, Worker};
        let worker = Worker::bind("127.0.0.1:0", "t".into()).unwrap();
        let url = format!("ws://{}", worker.local_addr().unwrap());
        std::thread::spawn(move || {
            worker.run(Arc::new(
                evanalyzer_app::backend::local::LocalBackend::default(),
            ))
        });
        Arc::new(RemoteBackend::connect(&url, "t").unwrap())
    }

    #[test]
    fn switching_to_a_server_closes_the_project_and_disconnecting_comes_back() {
        let (ui_state, controller) = make_controller();
        let local = ui_state.backend();
        {
            let mut project = ui_state.get_project_write();
            project.meta.name = "Local project".to_string();
        }
        ui_state.mark_dirty();

        let remote = remote_backend();
        controller.switch_backend(Arc::clone(&remote));
        assert!(ui_state.backend().is_remote());
        assert!(
            ui_state.get_project().meta.name.is_empty(),
            "project closed"
        );
        assert!(!ui_state.is_dirty());

        controller.run_pending_action(PendingAction::Disconnect);
        assert!(!ui_state.backend().is_remote());
        assert!(
            Arc::ptr_eq(&ui_state.backend(), &local),
            "this computer's backend"
        );
        for _ in 0..200 {
            if !remote.is_connected() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!remote.is_connected(), "the server connection is closed");
    }

    #[test]
    fn connecting_is_refused_while_an_analysis_runs_on_this_computer() {
        let (ui_state, controller) = make_controller();
        ui_state.mark_dirty();
        controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);

        controller.request_connect();

        assert!(
            controller.pending_action.lock().unwrap().is_none(),
            "not even asked about unsaved changes"
        );
        assert!(!ui_state.backend().is_remote());
    }

    #[test]
    fn disconnecting_locally_does_nothing() {
        let (ui_state, controller) = make_controller();
        ui_state.mark_dirty();
        controller.request_disconnect();
        assert!(controller.pending_action.lock().unwrap().is_none());
        assert!(ui_state.is_dirty());
    }

    #[test]
    fn guard_discard_stashes_the_action_when_the_project_is_dirty() {
        let (ui_state, controller) = make_controller();
        ui_state.mark_dirty();

        controller.guard_discard(PendingAction::Quit);

        assert!(
            controller.pending_action.lock().unwrap().is_some(),
            "a dirty project must stash the action instead of running it"
        );
    }

    #[test]
    fn guard_discard_runs_immediately_without_stashing_when_the_project_is_clean() {
        let (ui_state, controller) = make_controller();
        assert!(!ui_state.is_dirty());

        // `Quit` runs synchronously via `invoke_from_event_loop` (a safe
        // no-op without a live UI) rather than spawning a background thread,
        // so this is deterministic to assert on.
        controller.guard_discard(PendingAction::Quit);

        assert!(
            controller.pending_action.lock().unwrap().is_none(),
            "a clean project must run the action immediately, not stash it"
        );
    }

    // -- open_new_project -------------------------------------------------------

    fn temp_project_file(
        settings: &evanalyzer_cfg::settings::project_settings::ProjectSettings,
    ) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "evanalyzer_project_controller_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.evaproj");
        std::fs::write(&path, serde_json::to_string_pretty(settings).unwrap()).unwrap();
        path
    }

    #[test]
    fn open_new_project_on_a_nonexistent_file_shows_a_warning_and_leaves_the_project_untouched() {
        let (ui_state, controller) = make_controller();
        {
            let mut project = ui_state.get_project_write();
            project.meta.name = "should not be overwritten".to_string();
        }

        controller
            .clone()
            .open_new_project(&PathBuf::from("/nonexistent/does_not_exist.evaproj"));

        assert_eq!(
            ui_state.get_project().meta.name,
            "should not be overwritten"
        );
    }

    #[test]
    fn opening_a_project_shows_its_images_in_the_list() {
        // What `--project` does at startup, too.
        use crate::editor::test_support::{test_ui_window, ui_state_with_window};
        use crate::helper::ui_thread::drain_ui_queue;
        use slint::Model;
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, Default::default());
        let (_, controller) = make_controller_on(ui.as_weak(), ui_state.clone());
        let image = crate::editor::test_support::fixture_image_path();
        let mut settings = evanalyzer_cfg::settings::project_settings::ProjectSettings::default();
        settings.images.root = Some(image.parent().unwrap().to_path_buf());
        let name = std::path::PathBuf::from(image.file_name().unwrap());
        settings.images.list.insert(
            name.clone(),
            evanalyzer_cfg::settings::images_settings::ImageEntry {
                rel_path: name,
                ..Default::default()
            },
        );
        let path = temp_project_file(&settings);

        controller.clone().open_new_project(&path);
        drain_ui_queue();

        assert_eq!(
            ui.global::<crate::ImagesListState>()
                .get_images_list()
                .row_count(),
            1
        );
        assert_eq!(
            ui_state.get_project().tmp_settings.current_project.as_ref(),
            Some(&path)
        );
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    /// A window with results open (`x.evadb`, shown, "Back to results" on
    /// the image) - and its controller.
    fn with_results_open() -> (AppWindow, Arc<ProjectController>, tempfile::TempDir) {
        use crate::editor::test_support::{test_ui_window, ui_state_with_window};
        use crate::helper::ui_thread::drain_ui_queue;
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, Default::default());
        let (_, controller) = make_controller_on(ui.as_weak(), ui_state);
        let results = &controller.results_list_controller.results_state_controller;
        results.attach_callbacks();
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.evadb");
        crate::editor::results_state_controller::tests::seed_test_db(&db);
        results.open_database(db);
        drain_ui_queue();
        let state = ui.global::<crate::ResultsState>();
        assert_eq!(state.get_database_name(), "x.evadb");
        assert_eq!(
            ui.global::<crate::LayoutState>().get_mode(),
            crate::WorkspaceMode::Results
        );
        state.set_peek(true);
        ui.global::<crate::ResultsListState>()
            .set_selected_result_index(0);
        (ui, controller, dir)
    }

    /// Nothing of the results open before is left.
    fn assert_no_results_open(ui: &AppWindow, controller: &ProjectController) {
        let state = ui.global::<crate::ResultsState>();
        assert_eq!(state.get_database_name(), "", "no analysis open");
        assert!(!state.get_peek(), "no \"Back to results\"");
        assert_ne!(
            ui.global::<crate::LayoutState>().get_mode(),
            crate::WorkspaceMode::Results
        );
        assert_eq!(
            ui.global::<crate::ResultsListState>()
                .get_selected_result_index(),
            -1
        );
        assert!(
            !controller
                .results_list_controller
                .results_state_controller
                .has_open_database()
        );
    }

    #[test]
    fn opening_another_project_closes_the_open_results() {
        let (ui, controller, _dir) = with_results_open();
        let path = temp_project_file(&Default::default());

        controller.clone().open_new_project(&path);
        crate::helper::ui_thread::drain_ui_queue();

        assert_no_results_open(&ui, &controller);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_new_project_closes_the_open_results_and_lists_none() {
        use slint::Model;
        let (ui, controller, _dir) = with_results_open();
        ui.global::<crate::ResultsListState>()
            .set_results_list(slint::ModelRc::new(slint::VecModel::from(vec![
                crate::ResultItemData::default(),
            ])));

        controller.clone().create_new_project();
        crate::helper::ui_thread::drain_ui_queue();

        assert_no_results_open(&ui, &controller);
        assert_eq!(
            ui.global::<crate::ResultsListState>()
                .get_results_list()
                .row_count(),
            0,
            "not the last project's results"
        );
    }

    #[test]
    fn after_opening_another_project_there_is_nothing_to_undo() {
        let (ui_state, controller) = make_controller();
        ui_state.get_project_write().meta.name = "Project A".to_string();
        let mut settings = evanalyzer_cfg::settings::project_settings::ProjectSettings::default();
        settings.meta.name = "Project B".to_string();
        let path = temp_project_file(&settings);

        controller.clone().open_new_project(&path);

        assert!(!ui_state.undo(), "Project A's steps are gone");
        assert_eq!(ui_state.get_project().meta.name, "Project B");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_new_project_starts_without_undo_steps() {
        let (ui_state, controller) = make_controller();
        ui_state.get_project_write().meta.name = "Project A".to_string();

        controller.clone().create_new_project();

        assert!(!ui_state.undo());
        assert!(ui_state.get_project().meta.name.is_empty());
    }

    #[test]
    fn open_new_project_loads_the_file_and_clears_the_dirty_flag() {
        let (ui_state, controller) = make_controller();
        ui_state.mark_dirty();
        let mut settings = evanalyzer_cfg::settings::project_settings::ProjectSettings::default();
        settings.meta.name = "Loaded Project".to_string();
        let path = temp_project_file(&settings);

        controller.clone().open_new_project(&path);

        let project = ui_state.get_project();
        assert_eq!(project.meta.name, "Loaded Project");
        assert!(
            !ui_state.is_dirty(),
            "opening a project must clear the dirty flag"
        );

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn open_new_project_resets_the_current_image_selection() {
        let (ui_state, controller) = make_controller();
        {
            let mut project = ui_state.get_project_write();
            project.tmp_settings.current_image = Some(PathBuf::from("/some/old/image.tif"));
        }
        let path = temp_project_file(
            &evanalyzer_cfg::settings::project_settings::ProjectSettings::default(),
        );

        controller.clone().open_new_project(&path);

        assert!(ui_state.get_project().tmp_settings.current_image.is_none());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    // -- create_new_project ("File > New") ---------------------------------------

    #[test]
    fn create_new_project_replaces_the_project_with_a_blank_one_and_clears_dirty() {
        let (ui_state, controller) = make_controller();
        {
            let mut project = ui_state.get_project_write();
            project.meta.name = "Old Project".to_string();
            project.tmp_settings.current_image = Some(PathBuf::from("/some/old/image.tif"));
        }
        ui_state.mark_dirty();

        controller.clone().create_new_project();

        let project = ui_state.get_project();
        assert_eq!(
            project.meta.name,
            evanalyzer_cfg::settings::project_settings::ProjectSettings::default()
                .meta
                .name,
            "the old project's settings must not survive"
        );
        assert!(project.tmp_settings.current_image.is_none());
        drop(project);
        assert!(
            !ui_state.is_dirty(),
            "an untouched brand-new project has nothing unsaved yet"
        );
    }

    #[test]
    fn new_file_clicked_is_guarded_by_unsaved_changes_the_same_as_open_and_quit() {
        let (ui_state, controller) = make_controller();
        {
            let mut project = ui_state.get_project_write();
            project.meta.name = "Old Project".to_string();
        }
        ui_state.mark_dirty();

        controller.guard_discard(PendingAction::New);

        assert!(
            controller.pending_action.lock().unwrap().is_some(),
            "a dirty project must stash New instead of running it immediately"
        );
        assert_eq!(
            ui_state.get_project().meta.name,
            "Old Project",
            "the guard must not have run New yet"
        );
    }

    // -- save_project_then --------------------------------------------------------

    fn temp_dir_for(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "evanalyzer_project_controller_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_project_then_with_an_existing_path_saves_to_disk_and_reports_success() {
        let (ui_state, controller) = make_controller();
        let dir = temp_dir_for("save_existing_path");
        let path = dir.join("test.evaproj");
        {
            let mut project = ui_state.get_project_write();
            project.tmp_settings.current_project = Some(path.clone());
        }
        ui_state.mark_dirty();

        let (tx, rx) = std::sync::mpsc::channel();
        controller.save_project_then(move |ok| {
            tx.send(ok).unwrap();
        });

        let ok = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("save_project_then must call on_done");
        assert!(ok);
        assert!(
            !ui_state.is_dirty(),
            "a successful save must clear the dirty flag"
        );
        assert!(path.exists());

        std::fs::remove_dir_all(&dir).ok();
    }

    // -- toolbar and dialogs, with a window ---------------------------------

    use crate::editor::test_support::{choose_file, test_ui_window, ui_state_with_window};
    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_app::project::ProjectWithRuntime;

    struct Window {
        ui: AppWindow,
        ui_state: Arc<UiState>,
        controller: Arc<ProjectController>,
        start: Arc<crate::editor::start_page_controller::StartPageController>,
        dir: tempfile::TempDir,
    }

    fn with_window(project: ProjectWithRuntime) -> Window {
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, project);
        let (ui_state, controller) = make_controller_on(ui.as_weak(), ui_state);
        controller.attach_callbacks();
        controller.template_controller.attach_callbacks();
        let start = Arc::new(
            crate::editor::start_page_controller::StartPageController::new(
                ui.as_weak(),
                ui_state.clone(),
                controller.clone(),
            ),
        );
        start.attach_callbacks();
        Window {
            ui,
            ui_state,
            controller,
            start,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn pipeline(id: u32, name: &str) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(id),
            name: name.into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![],
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    fn project_with_pipeline(name: &str) -> ProjectWithRuntime {
        let mut project = ProjectWithRuntime::default();
        project.add_pipeline(pipeline(1, name));
        project
    }

    /// A new project shows nothing of the last one: no pipeline's steps
    /// (also when its first pipeline has the same id) and no image.
    #[test]
    fn a_new_project_shows_no_steps_and_no_image_of_the_last_one() {
        let w = with_window(project_with_pipeline("Old"));
        let panel = w.ui.global::<PipelinesPanelState>();
        panel.set_active_pipeline_id(1);
        panel.set_active_pipeline_name("Old".into());
        panel.set_active_commands(ModelRc::new(VecModel::from(vec![
            crate::PipelineCommand::default(),
        ])));
        let pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(4, 4);
        w.ui.set_display_image(slint::Image::from_rgb8(pixels));
        w.ui.global::<crate::ImageMetaData>()
            .set_image_name("old.tif".into());

        w.controller.clone().create_new_project();
        drain_ui_queue();

        assert_eq!(panel.get_active_pipeline_id(), -1);
        assert_eq!(panel.get_active_commands().row_count(), 0);
        assert_eq!(w.ui.get_display_image().size().width, 0);
        assert_eq!(
            w.ui.global::<crate::ImageMetaData>().get_image_name(),
            "No image opened"
        );
    }

    impl Window {
        fn dialog(&self) -> DialogType {
            self.ui.global::<GlobalAppState>().get_active_dialog()
        }

        fn toolbar(&self) -> ToolbarState<'_> {
            self.ui.global::<ToolbarState>()
        }

        fn pipeline_names(&self) -> Vec<String> {
            self.ui_state
                .get_project()
                .pipelines
                .iter()
                .map(|p| p.name.clone())
                .collect()
        }

        /// Writes `project` as an `.evaproj` into the temp dir.
        fn saved_project(&self, name: &str, project: &ProjectWithRuntime) -> PathBuf {
            let path = self.dir.path().join(name);
            std::fs::write(
                &path,
                serde_json::to_string_pretty(&project.settings).unwrap(),
            )
            .unwrap();
            path
        }
    }

    #[test]
    fn new_shows_the_start_page_and_opening_a_project_leaves_it_for_images() {
        let w = with_window(project_with_pipeline("Old"));
        let start = || w.ui.global::<crate::StartState>();
        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        assert!(start().get_active(), "File › New: the start page");

        // Open project…: the file, then Images (next: an image).
        let path = w.saved_project("ev.evaproj", &project_with_pipeline("From disk"));
        start().invoke_open_project();
        choose_file(&w.ui, &path);
        drain_ui_queue();
        assert!(!start().get_active());
        assert_eq!(
            w.ui.global::<crate::LayoutState>().get_mode(),
            crate::WorkspaceMode::Images
        );

        // Remembered, first; listed when the page shows again.
        let recent = w.ui_state.load_app_settings().recent_projects;
        assert_eq!(recent[0].path, path);
        assert_eq!(recent[0].pipelines, 1);
        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        let rows = start().get_recent();
        assert_eq!(
            slint::Model::row_data(&rows, 0).unwrap().path,
            path.to_string_lossy().as_ref()
        );
        assert!(!slint::Model::row_data(&rows, 0).unwrap().missing);

        // A recent one opens with a click; ✕ takes it off the list.
        start().invoke_open_recent(0);
        drain_ui_queue();
        assert_eq!(w.pipeline_names(), ["From disk"]);
        assert!(!start().get_active());
        start().invoke_forget_recent(0);
        drain_ui_queue();
        assert!(w.ui_state.load_app_settings().recent_projects.is_empty());
    }

    #[test]
    fn a_recent_project_from_the_menu_asks_about_unsaved_changes_first() {
        let w = with_window(project_with_pipeline("Mine"));
        let path = w.saved_project("ev.evaproj", &project_with_pipeline("Recent"));
        w.ui_state.update_app_settings(|s| {
            s.remember_project(evanalyzer_app::user::RecentProject {
                path: path.clone(),
                name: "Recent".into(),
                images: 0,
                pipelines: 1,
                opened_at: 0,
            })
        });
        w.ui_state.mark_dirty();
        w.ui.global::<crate::StartState>().invoke_open_recent(0);
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
        assert_eq!(
            w.pipeline_names(),
            ["Mine"],
            "not replaced before the answer"
        );
    }

    #[test]
    fn an_empty_project_leaves_the_start_page_for_images() {
        let w = with_window(ProjectWithRuntime::default());
        w.start.show_start();
        drain_ui_queue();
        let start = w.ui.global::<crate::StartState>();
        assert!(
            start.get_active(),
            "nothing to open at startup: the start page"
        );
        start.invoke_empty_project();
        drain_ui_queue();
        assert!(!start.get_active());
        assert_eq!(
            w.ui.global::<crate::LayoutState>().get_mode(),
            crate::WorkspaceMode::Images
        );
    }

    #[test]
    fn startup_opens_the_last_project_when_so_set_and_it_is_still_there() {
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        let gone = w.dir.path().join("gone.evaproj");
        let entry = |path: &PathBuf| evanalyzer_app::user::RecentProject {
            path: path.clone(),
            name: "x".into(),
            images: 0,
            pipelines: 0,
            opened_at: 0,
        };
        // Gone: the start page, the entry marked missing.
        w.ui_state.update_app_settings(|s| {
            s.open_last_project = true;
            s.remember_project(entry(&path));
            s.remember_project(entry(&gone));
        });
        w.start.show_start();
        drain_ui_queue();
        let start = w.ui.global::<crate::StartState>();
        assert!(start.get_active());
        assert!(
            slint::Model::row_data(&start.get_recent(), 0)
                .unwrap()
                .missing
        );
        assert!(start.get_open_last());

        // There: opened right away.
        w.ui_state
            .update_app_settings(|s| s.remember_project(entry(&path)));
        w.start.show_start();
        drain_ui_queue();
        assert!(!start.get_active());
        assert_eq!(w.pipeline_names(), ["Last"]);
    }

    /// The last project, asked whether it is still there at startup, with
    /// an answer the test releases - `there` once released.
    fn slow_answer(
        there: bool,
    ) -> (
        impl FnOnce(&std::path::Path) -> bool + Send + 'static,
        std::sync::mpsc::Sender<()>,
    ) {
        let (release, released) = std::sync::mpsc::channel::<()>();
        (
            move |_: &std::path::Path| {
                released.recv().ok();
                there
            },
            release,
        )
    }

    fn remember_as_last(w: &Window, path: &Path) {
        w.ui_state.update_app_settings(|s| {
            s.open_last_project = true;
            s.remember_project(evanalyzer_app::user::RecentProject {
                path: path.to_path_buf(),
                name: "x".into(),
                images: 0,
                pipelines: 0,
                opened_at: 0,
            });
        });
    }

    /// A last project that doesn't answer in time (a share that is gone):
    /// startup goes on with the start page, and the late answer still opens
    /// it - the start page untouched.
    #[test]
    fn a_last_project_answering_late_opens_once_it_answers() {
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        remember_as_last(&w, &path);
        let (exists, release) = slow_answer(true);

        let started = std::time::Instant::now();
        w.start
            .show_start_with(exists, std::time::Duration::from_millis(30));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "startup did not wait for the answer"
        );
        assert!(w.pipeline_names().is_empty(), "not opened yet");

        release.send(()).unwrap();
        drain_ui_queue();
        let start = w.ui.global::<crate::StartState>();
        assert!(!start.get_active(), "opened");
        assert_eq!(w.pipeline_names(), ["Last"]);
    }

    /// The start page used before the late answer (a project changed, a
    /// dialog open): the answer opens nothing - what the user did wins. An
    /// answer "gone" opens nothing either.
    #[test]
    fn a_late_answer_opens_nothing_once_the_start_page_was_used() {
        let wait = std::time::Duration::from_millis(30);
        // Changed meanwhile.
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        remember_as_last(&w, &path);
        let (exists, release) = slow_answer(true);
        w.start.show_start_with(exists, wait);
        w.ui_state.mark_dirty();
        release.send(()).unwrap();
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty(), "not opened over a change");

        // A dialog open meanwhile.
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        remember_as_last(&w, &path);
        let (exists, release) = slow_answer(true);
        w.start.show_start_with(exists, wait);
        w.ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::About);
        release.send(()).unwrap();
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty(), "not opened under a dialog");

        // Gone, late.
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        remember_as_last(&w, &path);
        let (exists, release) = slow_answer(false);
        w.start.show_start_with(exists, wait);
        release.send(()).unwrap();
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty());
        assert!(w.ui.global::<crate::StartState>().get_active());
    }

    /// Answered in time: opened (or the start page) before the window
    /// shows, as before.
    #[test]
    fn an_answer_in_time_opens_the_last_project_at_once() {
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("last.evaproj", &project_with_pipeline("Last"));
        remember_as_last(&w, &path);
        w.start
            .show_start_with(|_| true, std::time::Duration::from_secs(10));
        // Opened synchronously - before any UI update ran.
        assert_eq!(w.pipeline_names(), ["Last"]);
        drain_ui_queue();
        assert!(!w.ui.global::<crate::StartState>().get_active());
    }

    #[test]
    fn new_file_on_a_clean_project_starts_a_blank_one() {
        let w = with_window(project_with_pipeline("Old"));
        w.ui.global::<ImagesListState>()
            .set_act_image_root_dir("/old".into());
        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty());
        assert_eq!(
            w.ui.global::<ImagesListState>().get_act_image_root_dir(),
            ""
        );
        assert!(!w.ui_state.is_dirty());
    }

    #[test]
    fn unsaved_changes_ask_first_and_cancel_keeps_the_project() {
        let w = with_window(project_with_pipeline("Mine"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
        w.ui.global::<UnsavedChangesState>().invoke_cancel();
        drain_ui_queue();
        assert_eq!(w.pipeline_names(), ["Mine"]);
        assert!(w.controller.pending_action.lock().unwrap().is_none());
    }

    #[test]
    fn discarding_unsaved_changes_runs_the_waiting_action() {
        let w = with_window(project_with_pipeline("Mine"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_new_file_clicked();
        w.ui.global::<UnsavedChangesState>().invoke_discard();
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty());
    }

    #[test]
    fn saving_from_the_unsaved_changes_dialog_saves_then_runs_the_action() {
        let w = with_window(project_with_pipeline("Mine"));
        let path = w.dir.path().join("mine.evaproj");
        w.ui_state.get_project_write().tmp_settings.current_project = Some(path.clone());
        w.ui_state.mark_dirty();
        w.toolbar().invoke_new_file_clicked();
        w.ui.global::<UnsavedChangesState>().invoke_save();
        drain_ui_queue();
        assert!(path.exists(), "saved first");
        assert!(w.pipeline_names().is_empty(), "then the new project");
    }

    #[test]
    fn saving_without_a_path_asks_for_one() {
        let w = with_window(project_with_pipeline("Mine"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_save_file_clicked();
        let path = w.dir.path().join("picked.evaproj");
        choose_file(&w.ui, &path);
        assert!(path.exists());
        assert!(!w.ui_state.is_dirty());
        assert_eq!(
            w.ui_state.get_project().tmp_settings.current_project,
            Some(path)
        );
    }

    #[test]
    fn cancelling_the_save_dialog_keeps_the_pending_action() {
        let w = with_window(project_with_pipeline("Mine"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_new_file_clicked();
        w.ui.global::<UnsavedChangesState>().invoke_save();
        drain_ui_queue();
        w.ui.global::<crate::FileBrowserState>().invoke_cancel();
        drain_ui_queue();
        assert_eq!(w.pipeline_names(), ["Mine"]);
        assert!(w.controller.pending_action.lock().unwrap().is_some());
    }

    #[test]
    fn save_as_writes_to_the_chosen_file_and_starts_next_to_the_current_one() {
        let w = with_window(project_with_pipeline("Mine"));
        let first = w.dir.path().join("first.evaproj");
        w.ui_state.get_project_write().tmp_settings.current_project = Some(first.clone());
        w.ui_state.mark_dirty();
        w.toolbar().invoke_save_as_file_clicked();
        drain_ui_queue();
        let browser = w.ui.global::<crate::FileBrowserState>();
        assert_eq!(browser.get_file_name(), "first.evaproj", "prefilled");
        let second = w.dir.path().join("second.evaproj");
        choose_file(&w.ui, &second);
        assert!(second.exists());
        assert!(!w.ui_state.is_dirty());
    }

    #[test]
    fn opening_a_project_file_loads_it() {
        let w = with_window(ProjectWithRuntime::default());
        let path = w.saved_project("other.evaproj", &project_with_pipeline("From disk"));
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);
        assert_eq!(w.pipeline_names(), ["From disk"]);
        assert!(!w.ui_state.is_dirty());
        let pipelines = w.ui.global::<PipelinesPanelState>().get_pipelines();
        assert_eq!(
            slint::Model::row_count(&pipelines),
            1,
            "pipelines panel synced"
        );
    }

    #[test]
    fn opening_a_broken_project_file_shows_a_warning() {
        let w = with_window(project_with_pipeline("Mine"));
        let path = w.dir.path().join("broken.evaproj");
        std::fs::write(&path, "not json").unwrap();
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);
        assert_eq!(w.dialog(), DialogType::Warning);
        assert_eq!(
            w.ui.global::<WarningState>().get_title(),
            "Cannot open project"
        );
        assert_eq!(w.pipeline_names(), ["Mine"]);
    }

    fn template(
        name: &str,
        category: &str,
        tags: &[&str],
        pipelines: Vec<PipelineSettings>,
    ) -> ProjectTemplate {
        ProjectTemplate {
            schema_version: 0,
            meta: MetaData {
                name: name.into(),
                category: category.into(),
                tags: tags.iter().map(|t| t.to_string()).collect(),
                ..Default::default()
            },
            classification: Default::default(),
            grouping: Default::default(),
            plate: Default::default(),
            pipelines,
            modules: Vec::new(),
        }
    }

    #[test]
    fn opening_a_project_template_file_applies_its_pipelines() {
        let w = with_window(project_with_pipeline("Old"));
        let path = w
            .dir
            .path()
            .join(format!("t.{PROJECT_FILE_TEMPLATE_EXTENSIONS}"));
        let t = template("T", "", &[], vec![pipeline(4, "From template")]);
        std::fs::write(&path, serde_json::to_string(&t).unwrap()).unwrap();
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);
        assert_eq!(w.pipeline_names(), ["From template"]);
        assert_eq!(
            w.ui.global::<PipelinesPanelState>()
                .get_active_pipeline_id(),
            4
        );
        assert!(w.ui_state.is_dirty());
        assert_eq!(
            w.ui.global::<crate::LayoutState>().get_mode(),
            crate::WorkspaceMode::Images,
            "Images first, as for any project"
        );

        // Broken template file (project clean, so no unsaved-changes prompt).
        w.ui_state.clear_dirty();
        std::fs::write(&path, "nope").unwrap();
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);
        assert_eq!(
            w.ui.global::<WarningState>().get_title(),
            "Cannot open project template"
        );
    }

    #[test]
    fn opening_an_image_file_opens_it_in_the_viewer() {
        let w = with_window(ProjectWithRuntime::default());
        let image = crate::editor::test_support::fixture_image_path();
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &image);
        let project = w.ui_state.get_project();
        assert_eq!(project.get_current_image_path_cloned(), Some(image));
    }

    #[test]
    fn project_template_picker_filters_selects_and_applies() {
        let w = with_window(project_with_pipeline("Old"));
        w.toolbar().invoke_new_from_project_template_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::ProjectTemplate);

        *w.controller.project_templates.lock().unwrap() = vec![
            template(
                "Cells",
                "Segmentation",
                &["cells"],
                vec![pipeline(2, "Cells")],
            ),
            template("Empty", "Other", &["misc", "cells"], vec![]),
        ];
        let picker = w.ui.global::<ProjectTemplateState>();
        picker.invoke_select_category(ALL_CATEGORIES.into());
        let shown = |p: &ProjectTemplateState| slint::Model::row_count(&p.get_templates());
        assert_eq!(shown(&picker), 2);
        assert_eq!(slint::Model::row_count(&picker.get_categories()), 3);
        assert_eq!(slint::Model::row_count(&picker.get_tag_chips()), 2);
        assert!(!picker.get_filters_active());

        picker.invoke_select_category("Segmentation".into());
        assert_eq!(shown(&picker), 1);
        assert!(picker.get_filters_active());
        picker.invoke_select_category(ALL_CATEGORIES.into());
        picker.invoke_toggle_tag("misc".into());
        assert_eq!(shown(&picker), 1);
        picker.invoke_toggle_tag("misc".into());
        assert_eq!(shown(&picker), 2);

        picker.invoke_select(0);
        assert!(picker.get_has_detail());
        assert_eq!(picker.get_detail().name, "Cells");
        picker.invoke_select(9);

        picker.invoke_confirm(0);
        drain_ui_queue();
        assert_eq!(w.pipeline_names(), ["Cells"]);
        assert_eq!(w.dialog(), DialogType::None);

        // A template without pipelines clears the pipeline editor.
        picker.invoke_confirm(1);
        drain_ui_queue();
        assert!(w.pipeline_names().is_empty());
        assert_eq!(
            w.ui.global::<PipelinesPanelState>()
                .get_active_pipeline_id(),
            -1
        );

        picker.invoke_confirm(42); // unknown: ignored
        w.ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::ProjectTemplate);
        picker.invoke_cancel();
        assert_eq!(w.dialog(), DialogType::None);
    }

    #[test]
    fn save_project_as_template_opens_the_metadata_dialog_with_the_project_name() {
        let mut project = project_with_pipeline("P");
        project.meta.name = "My study".into();
        let w = with_window(project);
        w.toolbar().invoke_save_project_as_template_clicked();
        assert_eq!(w.dialog(), DialogType::TemplateMeta);
        assert_eq!(
            w.ui.global::<crate::TemplateMetaState>().get_meta().name,
            "My study"
        );
    }

    #[test]
    fn citation_export_writes_the_chosen_markdown_file() {
        let w = with_window(project_with_pipeline("P"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_cite_project_clicked();
        let path = w.dir.path().join("citation.md");
        choose_file(&w.ui, &path);
        assert!(path.exists());
        assert!(w.ui_state.is_dirty(), "the project itself isn't saved");
    }

    #[test]
    fn script_export_writes_the_chosen_python_file() {
        let w = with_window(project_with_pipeline("P"));
        w.ui_state.mark_dirty();
        w.toolbar().invoke_export_script_clicked();
        let path = w.dir.path().join("pipelines.py");
        choose_file(&w.ui, &path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("def pipeline_p():"), "{text}");
        assert!(w.ui_state.is_dirty(), "the project itself isn't saved");
    }

    #[test]
    fn closing_the_window_with_unsaved_changes_asks_first() {
        let w = with_window(project_with_pipeline("P"));
        w.ui_state.mark_dirty();
        w.ui.window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
        // Discarding then quits (hides the window).
        w.ui.global::<UnsavedChangesState>().invoke_discard();
        drain_ui_queue();
        assert!(w.controller.pending_action.lock().unwrap().is_none());

        let clean = with_window(project_with_pipeline("P"));
        clean
            .ui
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert_eq!(clean.dialog(), DialogType::None);
    }

    #[test]
    fn closing_the_window_while_an_analysis_runs_asks_about_it_first() {
        let w = with_window(project_with_pipeline("P"));
        w.controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);

        w.ui.window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        drain_ui_queue();

        assert_eq!(w.dialog(), DialogType::AnalysisRunningClose);
        let question = w.ui.global::<AnalysisRunningCloseState>();
        assert!(!question.get_remote());
        assert!(!question.get_disconnecting());
        question.invoke_back();

        // Keeping it running on a clean project quits right away.
        question.invoke_keep_running();
        drain_ui_queue();
        assert!(w.controller.pending_action.lock().unwrap().is_none());
    }

    #[test]
    fn cancelling_the_running_analysis_before_quitting_asks_about_unsaved_changes() {
        let w = with_window(project_with_pipeline("P"));
        w.controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);
        let cancel = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        *w.controller
            .pipelines_controller
            .pipeline_cancel_flag
            .lock()
            .unwrap() = Some(cancel.clone());
        w.ui_state.mark_dirty();

        w.ui.window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        drain_ui_queue();
        w.ui.global::<AnalysisRunningCloseState>()
            .invoke_cancel_analysis();
        drain_ui_queue();

        assert!(cancel.is_cancelled());
        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
        assert!(matches!(
            *w.controller.pending_action.lock().unwrap(),
            Some(PendingAction::Quit)
        ));
    }

    #[test]
    fn cancelling_the_analysis_question_without_an_analysis_handle_still_goes_on() {
        let w = with_window(project_with_pipeline("P"));
        w.ui_state.mark_dirty();
        w.ui.global::<AnalysisRunningCloseState>()
            .invoke_cancel_analysis();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
    }

    #[test]
    fn connect_on_a_clean_project_opens_the_connect_dialog_and_disconnect_locally_does_nothing() {
        let w = with_window(project_with_pipeline("P"));

        w.toolbar().invoke_disconnect_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::None);
        assert_eq!(w.pipeline_names(), ["P"]);

        w.toolbar().invoke_connect_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::ConnectServer);
    }

    #[test]
    fn connecting_while_an_analysis_runs_here_shows_a_warning() {
        let w = with_window(project_with_pipeline("P"));
        w.controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);

        w.toolbar().invoke_connect_clicked();
        drain_ui_queue();

        assert_eq!(w.dialog(), DialogType::Warning);
        assert_eq!(
            w.ui.global::<WarningState>().get_title(),
            "An analysis is running"
        );
    }

    #[test]
    fn disconnecting_from_a_server_while_its_analysis_runs_asks_first_then_comes_back() {
        let w = with_window(project_with_pipeline("P"));
        let local = w.ui_state.backend();
        w.controller.switch_backend(remote_backend());
        drain_ui_queue();
        assert!(w.ui_state.backend().is_remote());
        w.controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);

        w.toolbar().invoke_disconnect_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::AnalysisRunningClose);
        let question = w.ui.global::<AnalysisRunningCloseState>();
        assert!(question.get_remote());
        assert!(question.get_disconnecting());

        w.controller
            .pipelines_controller
            .analysis_running
            .store(false, Ordering::SeqCst);
        question.invoke_keep_running();
        drain_ui_queue();
        assert!(Arc::ptr_eq(&w.ui_state.backend(), &local));
    }

    /// A new project while an analysis runs: asked first. Back keeps the
    /// project; "Keep running" goes on, the analysis left alone.
    #[test]
    fn a_new_project_while_an_analysis_runs_asks_first() {
        let w = with_window(project_with_pipeline("P"));
        let running = &w.controller.pipelines_controller.analysis_running;
        running.store(true, Ordering::SeqCst);
        let question = w.ui.global::<AnalysisRunningCloseState>();

        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        assert_eq!(w.dialog(), DialogType::AnalysisRunningClose);
        assert!(question.get_switching_project());
        assert!(!question.get_disconnecting());

        question.invoke_back();
        drain_ui_queue();
        assert_eq!(
            w.ui_state.get_project().pipelines.len(),
            1,
            "still the project"
        );

        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        question.invoke_keep_running();
        drain_ui_queue();
        assert!(
            w.ui_state.get_project().pipelines.is_empty(),
            "a new project"
        );
        assert!(running.load(Ordering::SeqCst), "the analysis left alone");
    }

    /// "Stop analysis" cancels it, then the new project comes.
    #[test]
    fn stopping_the_analysis_for_a_new_project_cancels_it_and_goes_on() {
        let w = with_window(project_with_pipeline("P"));
        w.controller
            .pipelines_controller
            .analysis_running
            .store(true, Ordering::SeqCst);
        let cancel = evanalyzer_app::jobs::CancelHandle::with_callback(|| {});
        *w.controller
            .pipelines_controller
            .pipeline_cancel_flag
            .lock()
            .unwrap() = Some(cancel.clone());

        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        w.ui.global::<AnalysisRunningCloseState>()
            .invoke_cancel_analysis();
        drain_ui_queue();

        assert!(cancel.is_cancelled());
        assert!(w.ui_state.get_project().pipelines.is_empty());
    }

    /// Without a running analysis nothing is asked.
    #[test]
    fn a_new_project_without_a_running_analysis_asks_nothing() {
        let w = with_window(project_with_pipeline("P"));
        w.toolbar().invoke_new_file_clicked();
        drain_ui_queue();
        assert_ne!(w.dialog(), DialogType::AnalysisRunningClose);
        assert!(w.ui_state.get_project().pipelines.is_empty());
    }

    #[test]
    fn disconnecting_from_a_server_with_unsaved_changes_asks_about_them() {
        let w = with_window(project_with_pipeline("P"));
        w.controller.switch_backend(remote_backend());
        drain_ui_queue();
        w.ui_state.mark_dirty();

        w.toolbar().invoke_disconnect_clicked();
        drain_ui_queue();

        assert_eq!(w.dialog(), DialogType::UnsavedChangesConfirm);
        assert!(matches!(
            *w.controller.pending_action.lock().unwrap(),
            Some(PendingAction::Disconnect)
        ));
        assert!(w.ui_state.backend().is_remote());
    }

    /// The start page's "Open image…" asks for one image file - only image
    /// files offered; cancelled, nothing changes and the start page stays.
    #[test]
    fn open_image_on_the_start_page_asks_for_an_image_file() {
        use slint::Model;
        let w = with_window(ProjectWithRuntime::default());
        w.start.show_start();
        drain_ui_queue();
        let start = w.ui.global::<crate::StartState>();
        start.invoke_open_image();
        drain_ui_queue();
        let browser = w.ui.global::<crate::FileBrowserState>();
        assert!(browser.get_visible(), "a file dialog is open");
        assert_eq!(browser.get_title(), "Open image");
        let filters: Vec<String> = browser
            .get_filter_names()
            .iter()
            .map(|f| f.to_string())
            .collect();
        assert_eq!(filters, ["Image files"]);
        browser.invoke_cancel();
        drain_ui_queue();
        assert!(start.get_active(), "cancelled: still the start page");
    }

    #[test]
    fn opening_a_module_file_adds_the_module_to_the_project() {
        use evanalyzer_cfg::settings::modules::ModuleDefinition;
        use evanalyzer_cfg::settings::templates::ModuleTemplate;
        let w = with_window(project_with_pipeline("P"));
        let template = ModuleTemplate {
            schema_version: 1,
            module: ModuleDefinition {
                key: "SMOOTH".into(),
                meta: MetaData {
                    name: "Smooth".into(),
                    ..Default::default()
                },
                classes: vec![],
                steps: vec![],
                parameters: vec![],
                origin: None,
            },
            uses: vec![],
        };
        let path = w.dir.path().join("smooth.evamodule");
        std::fs::write(&path, serde_json::to_vec(&template).unwrap()).unwrap();

        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);

        let project = w.ui_state.get_project();
        assert_eq!(project.modules.len(), 1);
        assert_eq!(project.modules[0].meta.name, "Smooth");
        drop(project);
        assert_eq!(w.pipeline_names(), ["P"], "the project stays open");
        assert!(w.ui_state.is_dirty());
        let warning = w.ui.global::<WarningState>();
        assert_eq!(w.dialog(), DialogType::Warning);
        assert_eq!(warning.get_title(), "Module added");
        assert!(warning.get_info());
    }

    #[test]
    fn opening_a_broken_module_file_shows_a_warning_and_adds_nothing() {
        let w = with_window(project_with_pipeline("P"));
        let path = w.dir.path().join("broken.evamodule");
        std::fs::write(&path, "not json").unwrap();
        w.toolbar().invoke_open_file_clicked();
        choose_file(&w.ui, &path);
        assert!(w.ui_state.get_project().modules.is_empty());
        assert_eq!(
            w.ui.global::<WarningState>().get_title(),
            "Cannot open the module"
        );
        assert!(!w.ui.global::<WarningState>().get_info());
    }

    #[test]
    fn places_added_in_the_file_dialog_are_kept_in_the_app_settings() {
        let w = with_window(project_with_pipeline("P"));
        let browser = w.ui.global::<crate::FileBrowserState>();
        w.toolbar().invoke_open_file_clicked();
        drain_ui_queue();
        browser.invoke_navigate(w.dir.path().to_string_lossy().as_ref().into());
        drain_ui_queue();
        browser.invoke_add_place();
        assert_eq!(
            w.ui_state.load_app_settings().file_places,
            [w.dir.path().to_path_buf()]
        );
        browser.invoke_remove_place(w.dir.path().to_string_lossy().as_ref().into());
        assert!(w.ui_state.load_app_settings().file_places.is_empty());
        browser.invoke_cancel();
        drain_ui_queue();
    }

    /// Opens a file dialog with `open`, then closes it with "Cancel".
    fn cancel_file_dialog(w: &Window, open: impl FnOnce(&ToolbarState<'_>)) {
        open(&w.toolbar());
        drain_ui_queue();
        let browser = w.ui.global::<crate::FileBrowserState>();
        assert!(browser.get_visible(), "a file dialog is open");
        browser.invoke_cancel();
        drain_ui_queue();
    }

    #[test]
    fn cancelling_the_open_save_as_and_citation_dialogs_changes_nothing() {
        let w = with_window(project_with_pipeline("P"));
        w.ui_state.mark_dirty();

        cancel_file_dialog(&w, |t| t.invoke_open_file_clicked());
        cancel_file_dialog(&w, |t| t.invoke_save_as_file_clicked());
        cancel_file_dialog(&w, |t| t.invoke_cite_project_clicked());

        assert_eq!(w.pipeline_names(), ["P"]);
        assert!(w.ui_state.is_dirty());
        assert!(
            w.ui_state
                .get_project()
                .tmp_settings
                .current_project
                .is_none()
        );
    }

    #[test]
    fn save_project_then_reports_a_failed_save_and_keeps_the_project_dirty() {
        let (ui_state, controller) = make_controller();
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("a-file");
        std::fs::write(&blocker, "not a folder").unwrap();
        ui_state.get_project_write().tmp_settings.current_project =
            Some(blocker.join("project.evaproj"));
        ui_state.mark_dirty();

        let (tx, rx) = std::sync::mpsc::channel();
        controller.save_project_then(move |ok| tx.send(ok).unwrap());
        drain_ui_queue();

        assert!(!rx.recv().unwrap(), "the save failed");
        assert!(ui_state.is_dirty());
    }

    #[test]
    fn templates_loaded_after_the_picker_closed_are_not_shown() {
        let w = with_window(project_with_pipeline("P"));
        w.toolbar().invoke_new_from_project_template_clicked();
        assert_eq!(w.dialog(), DialogType::ProjectTemplate);
        w.ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);

        drain_ui_queue();

        let picker = w.ui.global::<ProjectTemplateState>();
        assert_eq!(picker.get_templates().row_count(), 0);
    }

    #[test]
    fn template_picker_updates_without_a_window_do_nothing() {
        let (ui_state, controller) = make_controller();
        *controller.project_templates.lock().unwrap() =
            vec![template("T", "", &[], vec![pipeline(3, "From template")])];

        controller.refresh_filtered_templates();
        controller.apply_project_template(0);
        controller.open_project_template_dialog();
        drain_ui_queue();

        assert!(ui_state.get_project().pipelines.is_empty());
    }
}

//! # evanalyzer_gui
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// gui/src/lib.rs

pub use evanalyzer_gui_slint::*;

use evanalyzer_app::backend::{Backend, ConnectionSecurity};
use evanalyzer_app::images::ImageMeta;
use evanalyzer_app::images::ImageSource;
use evanalyzer_app::project::{AppHandle, Frontend};
use evanalyzer_app::project::{ProjectOwner, ProjectWithRuntime};
use evanalyzer_app::user::{ColorScheme, InterfaceSize};
use evanalyzer_cfg::core_types::{InternalErrors, PipelineId, StepId};
pub use file_browser::{FileBrowser, FileMode, FileRequest};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use crate::remote::reconnector::Reconnector;

/// Edits that land within this long of the last checkpoint are coalesced into
/// the same undo step instead of each getting their own - otherwise dragging
/// an object or typing into a text field would push dozens of near-identical
/// snapshots and "Undo" would barely seem to do anything per click.
const UNDO_COALESCE_WINDOW: Duration = Duration::from_millis(600);

mod editor;
mod file_browser;
mod helper;
mod license_text;
mod remote;
mod renderer;
mod third_party_licenses;
mod undo_history;

// ----------------------------------------------------------------
// UiState - shared across all GUI controllers
// Wraps AppHandle and the Slint window handle
// ----------------------------------------------------------------

/// See [`UiState::on_analysis_finished`].
type AnalysisFinishedListener = Box<dyn Fn(&std::path::Path) + Send + Sync>;

/// A Script step's values of its script's params, by name.
type ScriptValues =
    std::collections::BTreeMap<String, evanalyzer_cfg::settings::modules::ParamValue>;

pub struct UiState {
    pub app: AppHandle, // cloneable handle - no Arc needed, AppHandle is already Arc inside
    pub ui_handle: slint::Weak<AppWindow>,
    /// The in-app open/save dialog - browses the backend's files, so remote
    /// mode shows the server's folders.
    pub file_browser: Arc<FileBrowser<AppWindow>>,
    /// Mirrors `ToolbarState.has_unsaved_changes`, but readable synchronously
    /// from any thread (the Slint property can only be read/written on the
    /// UI thread via `invoke_from_event_loop`) - lets background threads
    /// (e.g. "open a project" before doing any I/O) check for unsaved
    /// changes without a round trip through the event loop.
    dirty: AtomicBool,
    /// The results views as the project was last saved (or opened) - for
    /// "Back to how it was saved".
    saved_results_views: Mutex<evanalyzer_cfg::settings::project_settings::ResultsViews>,
    /// Snapshots of `ProjectWithRuntime::settings` taken right before a
    /// mutation, oldest first, within `undo_budget_bytes` (see
    /// `UndoHistory`; the image list is shared between snapshots until an
    /// edit changes it). Populated by `get_project_write` (see
    /// `maybe_checkpoint_undo`) so every mutation chokepoint gets undo
    /// coverage for free, rather than having to thread checkpoint calls
    /// through every one of the ~60 call sites across the editor
    /// controllers.
    undo_stack: Mutex<undo_history::UndoHistory>,
    /// Snapshots popped off `undo_stack` by `undo()`, so `redo()` can restore
    /// them. Cleared whenever a new checkpoint is pushed (a fresh edit after
    /// an undo invalidates the redone-away future).
    redo_stack: Mutex<undo_history::UndoHistory>,
    /// RAM the undo history may use (the settings' "Undo history", see
    /// `set_undo_budget_mb`).
    undo_budget_bytes: std::sync::atomic::AtomicU64,
    /// When the most recent undo checkpoint was taken - drives the
    /// `UNDO_COALESCE_WINDOW` grouping in `maybe_checkpoint_undo`.
    last_checkpoint_at: Mutex<Instant>,
    /// Set by `undo`/`redo` to force the *next* `get_project_write` call to
    /// take a checkpoint regardless of `UNDO_COALESCE_WINDOW` timing.
    /// Without this, an edit landing within the coalesce window right after
    /// an undo would be silently merged into the pre-undo checkpoint instead
    /// of starting a new one - which would skip clearing `redo_stack`, so
    /// "Redo" could later resurrect a state that no longer follows from what
    /// the user just did.
    force_next_checkpoint: AtomicBool,
    /// The steps the AI assistant's preview changed or added, marked in
    /// their rows until the proposal is applied or discarded.
    ai_marks:
        Mutex<std::collections::HashMap<(PipelineId, StepId), evanalyzer_app::llm::proposal::Mark>>,
    /// The user's remembered preferences, loaded once from the backend (the
    /// worker's user folder in remote mode) and saved back there on every
    /// change - kept here so reading one doesn't cost a round trip.
    app_settings: Mutex<evanalyzer_app::user::AppSettings>,
    /// This computer - where "Disconnect" returns to, and where the list of
    /// recent servers is kept whatever the window is connected to.
    local_backend: Arc<dyn Backend>,
    /// Told when the image states change (the images panel's plate) - see
    /// `image_states`.
    image_states_listener: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    results_views_listener: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    exports_listener: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Called with a finished analysis' folder (not a preview's).
    analysis_finished_listener: Mutex<Option<AnalysisFinishedListener>>,
    /// The values the step sets for the params of the script the code editor
    /// is open for: its check runs with them.
    edited_script_values: Mutex<ScriptValues>,
    /// The exports the run dialog left on for the run going on (`None`:
    /// those set to run after analysis).
    exports_for_run: Mutex<Option<Vec<u32>>>,
    /// Called once another image (or series) is shown - see `image_opened`.
    image_opened_listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// Called once a trained model is saved - see `model_saved`.
    model_saved_listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// Called with its id once a pipeline was added from outside the
    /// pipelines panel (the AI training panel) - see `pipeline_added`.
    pipeline_added_listeners: Mutex<Vec<Box<dyn Fn(u32) + Send + Sync>>>,
    plane_listeners: Mutex<Vec<Box<dyn Fn(Option<u32>, u32) + Send + Sync>>>,
    /// Called once the analysis would take another plane - see
    /// `analyzed_plane_changed`.
    analyzed_plane_listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

/// The undo history's RAM in effect on this computer.
fn undo_budget_bytes(settings: &evanalyzer_app::user::ViewportMemorySettings) -> u64 {
    let (cores, total_ram) = evanalyzer_app::backend::local::cpu_ram_diagnostics();
    u64::from(settings.effective_undo_history_mb(total_ram, cores)) * 1024 * 1024
}

impl UiState {
    pub fn new(app: AppHandle, handle: slint::Weak<AppWindow>) -> Self {
        let backend = app.backend();
        let app_settings = backend.load_app_settings().unwrap_or_else(|e| {
            log::warn!("Could not load the app settings, using defaults: {e}");
            Default::default()
        });
        let local_backend: Arc<dyn Backend> = if backend.is_remote() {
            Arc::new(evanalyzer_app::backend::local::LocalBackend::default())
        } else {
            Arc::clone(&backend)
        };
        Self {
            file_browser: Arc::new(FileBrowser::new(handle.clone(), Arc::clone(&backend))),
            app,
            ui_handle: handle,
            dirty: AtomicBool::new(false),
            saved_results_views: Mutex::new(Default::default()),
            undo_stack: Mutex::new(Default::default()),
            redo_stack: Mutex::new(Default::default()),
            undo_budget_bytes: std::sync::atomic::AtomicU64::new(undo_budget_bytes(
                &app_settings.viewport,
            )),
            last_checkpoint_at: Mutex::new(Instant::now()),
            force_next_checkpoint: AtomicBool::new(false),
            ai_marks: Mutex::default(),
            app_settings: Mutex::new(app_settings),
            local_backend,
            image_states_listener: Mutex::new(None),
            results_views_listener: Mutex::new(None),
            exports_listener: Mutex::new(None),
            analysis_finished_listener: Mutex::new(None),
            edited_script_values: Mutex::default(),
            exports_for_run: Mutex::new(None),
            image_opened_listeners: Mutex::new(Vec::new()),
            model_saved_listeners: Mutex::new(Vec::new()),
            pipeline_added_listeners: Mutex::new(Vec::new()),
            plane_listeners: Mutex::new(Vec::new()),
            analyzed_plane_listeners: Mutex::new(Vec::new()),
        }
    }

    /// Which images were previewed or are in the analysis last opened in
    /// Results - kept with the project (`ProjectSettings::editor`).
    pub fn image_states(&self) -> crate::editor::images_list_controller::ImageStates {
        let project = self.get_project();
        let root = project.images.root.clone().unwrap_or_default();
        crate::editor::images_list_controller::ImageStates {
            previewed: project
                .editor
                .previewed_images
                .iter()
                .map(|rel| root.join(rel))
                .collect(),
            analysed: project.editor.analysed_images.iter().cloned().collect(),
        }
    }

    /// A preview ran on the image at `path` (full path). Kept with the
    /// project, but no undo step and no unsaved change: it's what was seen,
    /// not an edit.
    pub fn mark_previewed(&self, path: PathBuf) {
        let added = {
            let mut project = self.get_project_runtime_write();
            let root = project.images.root.clone().unwrap_or_default();
            let Ok(rel) = path.strip_prefix(&root).map(PathBuf::from) else {
                return;
            };
            if project.editor.previewed_images.contains(&rel) {
                false
            } else {
                project.editor.previewed_images.push(rel);
                true
            }
        };
        if added {
            self.image_states_changed();
        }
    }

    /// The images (relative paths) of the analysis opened in Results - kept
    /// like `mark_previewed`.
    pub fn set_analysed(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut paths: Vec<PathBuf> = paths.into_iter().collect();
        paths.sort();
        paths.dedup();
        self.get_project_runtime_write().editor.analysed_images = paths;
        self.image_states_changed();
    }

    /// Calls `f` when `image_states` changes.
    pub fn on_image_states_changed(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.image_states_listener.lock().expect("Poisoned") = Some(Box::new(f));
    }

    /// Calls `f` when an undo or redo changed the project's results views.
    pub fn on_results_views_restored(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.results_views_listener.lock().expect("Poisoned") = Some(Box::new(f));
    }

    /// Calls `f` when an undo or redo changed the project's exports.
    pub fn on_exports_restored(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.exports_listener.lock().expect("Poisoned") = Some(Box::new(f));
    }

    fn exports_restored(&self) {
        if let Some(listener) = self.exports_listener.lock().expect("Poisoned").as_ref() {
            listener();
        }
    }

    /// Calls `f` with the folder of every analysis that finished (on the
    /// worker's thread).
    pub fn on_analysis_finished(&self, f: impl Fn(&std::path::Path) + Send + Sync + 'static) {
        *self.analysis_finished_listener.lock().expect("Poisoned") = Some(Box::new(f));
    }

    /// An analysis finished into `output_dir`.
    pub fn analysis_finished(&self, output_dir: &std::path::Path) {
        if let Some(listener) = self
            .analysis_finished_listener
            .lock()
            .expect("Poisoned")
            .as_ref()
        {
            listener(output_dir);
        }
    }

    /// The values of the Script step the code editor is open for.
    pub fn set_edited_script_values(&self, values: ScriptValues) {
        *self.edited_script_values.lock().expect("Poisoned") = values;
    }

    pub fn edited_script_values(&self) -> ScriptValues {
        self.edited_script_values.lock().expect("Poisoned").clone()
    }

    /// The exports to run after the run being started (the run dialog's
    /// "Afterwards").
    pub fn set_exports_for_run(&self, ids: Option<Vec<u32>>) {
        *self.exports_for_run.lock().expect("Poisoned") = ids;
    }

    /// The exports to run after the run that just finished - asked once.
    pub fn take_exports_for_run(&self) -> Option<Vec<u32>> {
        self.exports_for_run.lock().expect("Poisoned").take()
    }

    fn results_views_restored(&self) {
        if let Some(listener) = self
            .results_views_listener
            .lock()
            .expect("Poisoned")
            .as_ref()
        {
            listener();
        }
    }

    fn image_states_changed(&self) {
        if let Some(listener) = self
            .image_states_listener
            .lock()
            .expect("Poisoned")
            .as_ref()
        {
            listener();
        }
    }

    /// Calls `f` (too) when another image (or series) is shown.
    /// Calls `f` (too) when a trained model has been saved - steps applying
    /// it (a retrained one: the same file) give other results now.
    pub fn on_model_saved(&self, f: impl Fn() + Send + Sync + 'static) {
        self.model_saved_listeners
            .lock()
            .expect("Poisoned")
            .push(Box::new(f));
    }

    /// Calls `f(id)` (too) when a pipeline was added to the project from
    /// outside the pipelines panel.
    pub fn on_pipeline_added(&self, f: impl Fn(u32) + Send + Sync + 'static) {
        self.pipeline_added_listeners
            .lock()
            .expect("Poisoned")
            .push(Box::new(f));
    }

    /// Pipeline `id` was added to the project: the `on_pipeline_added`
    /// listeners run (the pipelines panel shows and selects it).
    pub fn pipeline_added(&self, id: u32) {
        for listener in self
            .pipeline_added_listeners
            .lock()
            .expect("Poisoned")
            .iter()
        {
            listener(id);
        }
    }

    /// A trained model has been saved: the `on_model_saved` listeners run.
    pub fn model_saved(&self) {
        for listener in self.model_saved_listeners.lock().expect("Poisoned").iter() {
            listener();
        }
    }

    pub fn on_image_opened(&self, f: impl Fn() + Send + Sync + 'static) {
        self.image_opened_listeners
            .lock()
            .expect("Poisoned")
            .push(Box::new(f));
    }

    /// Calls `f(z, t)` (too) when the viewer shows another plane - `z`
    /// `None` when it shows a projection of all slices, no one slice.
    pub fn on_plane_changed(&self, f: impl Fn(Option<u32>, u32) + Send + Sync + 'static) {
        self.plane_listeners
            .lock()
            .expect("Poisoned")
            .push(Box::new(f));
    }

    /// The viewer shows plane `(z, t)` of its image now (`z` `None`: a
    /// projection).
    pub fn plane_changed(&self, z: Option<u32>, t: u32) {
        for listener in self.plane_listeners.lock().expect("Poisoned").iter() {
            listener(z, t);
        }
    }

    /// Another image (or series) is shown - e.g. the auto preview runs
    /// for it.
    pub fn image_opened(&self) {
        for listener in self.image_opened_listeners.lock().expect("Poisoned").iter() {
            listener();
        }
    }

    pub fn on_analyzed_plane_changed(&self, f: impl Fn() + Send + Sync + 'static) {
        self.analyzed_plane_listeners
            .lock()
            .expect("Poisoned")
            .push(Box::new(f));
    }

    /// An analysis of the image shown now analyzes another plane: another
    /// frame, z-slice or z-projection - e.g. the auto preview runs again.
    pub fn analyzed_plane_changed(&self) {
        for listener in self
            .analyzed_plane_listeners
            .lock()
            .expect("Poisoned")
            .iter()
        {
            listener();
        }
    }

    /// Another project: its own image states are shown.
    fn clear_image_states(&self) {
        self.image_states_changed();
    }

    /// This computer's backend - see `local_backend`.
    pub fn local_backend(&self) -> Arc<dyn Backend> {
        Arc::clone(&self.local_backend)
    }

    /// The preferences of the current backend's user (they live in its
    /// user folder - the server's when connected), read again after a
    /// switch.
    pub fn reload_app_settings(&self) {
        let settings = self.app.backend().load_app_settings().unwrap_or_else(|e| {
            log::warn!("Could not load the app settings, using defaults: {e}");
            Default::default()
        });
        *self.app_settings.lock().unwrap() = settings;
    }

    /// The servers connected to before, most recent first - always this
    /// computer's list.
    pub fn recent_servers(&self) -> Vec<evanalyzer_app::user::RecentServer> {
        self.local_backend
            .load_app_settings()
            .map(|settings| settings.recent_servers)
            .unwrap_or_default()
    }

    /// Puts `server` first in this computer's list of recent servers.
    pub fn remember_server(&self, server: evanalyzer_app::user::RecentServer) {
        // As `save_viewport_memory_settings`: the cached preferences too.
        self.app_settings
            .lock()
            .unwrap()
            .remember_server(server.clone());
        let result = self
            .local_backend
            .load_app_settings()
            .and_then(|mut settings| {
                settings.remember_server(server);
                self.local_backend.save_app_settings(&settings)
            });
        if let Err(e) = result {
            log::warn!("Could not remember the server: {e}");
        }
    }

    /// The viewport's memory settings - always this computer's, since they
    /// are about this computer's RAM.
    pub fn viewport_memory_settings(&self) -> evanalyzer_app::user::ViewportMemorySettings {
        self.local_backend
            .load_app_settings()
            .map(|settings| settings.viewport)
            .unwrap_or_default()
    }

    /// Saves the viewport's memory settings on this computer.
    pub fn save_viewport_memory_settings(
        &self,
        viewport: evanalyzer_app::user::ViewportMemorySettings,
    ) {
        // Locally the cached preferences are saved to this same file by
        // `update_app_settings` - keep them current so that doesn't write
        // an older value back.
        self.app_settings.lock().unwrap().viewport = viewport.clone();
        let result = self
            .local_backend
            .load_app_settings()
            .and_then(|mut settings| {
                settings.viewport = viewport;
                self.local_backend.save_app_settings(&settings)
            });
        if let Err(e) = result {
            log::warn!("Could not save the viewport memory settings: {e}");
        }
    }

    /// How much of this computer EVAnalyzer may use (Settings ›
    /// Performance) - always this computer's.
    pub fn performance_settings(&self) -> evanalyzer_app::user::PerformanceSettings {
        self.local_backend
            .load_app_settings()
            .map(|settings| settings.performance)
            .unwrap_or_default()
    }

    /// Saves the performance settings on this computer - in effect from
    /// the next start.
    pub fn save_performance_settings(
        &self,
        performance: evanalyzer_app::user::PerformanceSettings,
    ) {
        // As `save_viewport_memory_settings`: the cached preferences too.
        self.app_settings.lock().unwrap().performance = performance;
        let result = self
            .local_backend
            .load_app_settings()
            .and_then(|mut settings| {
                settings.performance = performance;
                self.local_backend.save_app_settings(&settings)
            });
        if let Err(e) = result {
            log::warn!("Could not save the performance settings: {e}");
        }
    }

    /// How big the GUI draws buttons and text - always this computer's
    /// setting, as it is about this computer's screen.
    pub fn interface_size(&self) -> evanalyzer_app::user::InterfaceSize {
        self.local_backend
            .load_app_settings()
            .map(|settings| settings.interface_size)
            .unwrap_or_default()
    }

    /// Saves the interface size on this computer.
    pub fn save_interface_size(&self, size: evanalyzer_app::user::InterfaceSize) {
        // As `save_viewport_memory_settings`: the cached preferences too.
        self.app_settings.lock().unwrap().interface_size = size;
        let result = self
            .local_backend
            .load_app_settings()
            .and_then(|mut settings| {
                settings.interface_size = size;
                self.local_backend.save_app_settings(&settings)
            });
        if let Err(e) = result {
            log::warn!("Could not save the interface size: {e}");
        }
    }

    /// The AI assistant's settings - always this computer's: the AI is
    /// asked from here, with this computer's key, also when connected to a
    /// server.
    pub fn llm_settings(&self) -> evanalyzer_app::user::LlmSettings {
        self.local_backend
            .load_app_settings()
            .map(|settings| settings.llm)
            .unwrap_or_default()
    }

    /// Saves the AI assistant's settings on this computer.
    pub fn save_llm_settings(&self, llm: evanalyzer_app::user::LlmSettings) {
        // As `save_viewport_memory_settings`: the cached preferences too -
        // else the next other preference saved writes the old AI settings
        // back (the provider and server were lost after a Build).
        self.app_settings.lock().unwrap().llm = llm.clone();
        let result = self
            .local_backend
            .load_app_settings()
            .and_then(|mut settings| {
                settings.llm = llm;
                self.local_backend.save_app_settings(&settings)
            });
        if let Err(e) = result {
            log::warn!("Could not save the AI assistant settings: {e}");
        }
    }

    /// The file dialog's places: the folders the user added are kept in the
    /// user settings.
    pub fn attach_file_browser(self: &Arc<Self>, ui: &AppWindow) {
        self.file_browser.attach(ui);
        let store: Arc<dyn file_browser::UserPlaces> = Arc::clone(self) as _;
        self.file_browser.set_user_places(Arc::downgrade(&store));
    }

    /// The user's remembered preferences (see `app_settings`).
    pub fn load_app_settings(&self) -> evanalyzer_app::user::AppSettings {
        self.app_settings.lock().unwrap().clone()
    }

    /// Changes one preference and saves all of them through the backend.
    pub fn update_app_settings(&self, change: impl FnOnce(&mut evanalyzer_app::user::AppSettings)) {
        let settings = {
            let mut settings = self.app_settings.lock().unwrap();
            change(&mut settings);
            settings.clone()
        };
        if let Err(e) = self.app.backend().save_app_settings(&settings) {
            log::warn!("Could not save the app settings: {e}");
        }
    }

    /// Acquire a read guard for the project.
    /// Drop before calling `get_project_write` on the same thread.
    pub fn get_project(&self) -> RwLockReadGuard<'_, ProjectWithRuntime> {
        self.app.get_project()
    }

    /// Acquire a write guard for the project.
    /// Exclusive - never hold a read guard on the same thread when calling this.
    pub fn get_project_write(&self) -> RwLockWriteGuard<'_, ProjectWithRuntime> {
        self.maybe_checkpoint_undo();
        self.app.get_project_write()
    }

    /// Write access for runtime-only state (`tmp_settings`, e.g. the pipeline
    /// focus) that is not part of the undo history: takes no undo checkpoint.
    /// A checkpoint here would be an empty undo step - and right after an
    /// undo it would even clear the redo stack.
    pub fn get_project_runtime_write(&self) -> RwLockWriteGuard<'_, ProjectWithRuntime> {
        self.app.get_project_write()
    }

    /// Takes an undo snapshot of the current `settings` if enough time has
    /// passed since the last one (see `UNDO_COALESCE_WINDOW`), then calls
    /// `get_project_write` for real. Must run *before* the write guard below
    /// is acquired - it briefly takes its own read guard to clone the
    /// pre-mutation state, which would deadlock (std `RwLock` isn't
    /// reentrant) if taken while a write guard from this same call were
    /// already held.
    fn maybe_checkpoint_undo(&self) {
        let mut last = self.last_checkpoint_at.lock().expect("Poisoned");
        let now = Instant::now();
        let should_checkpoint = self.force_next_checkpoint.swap(false, Ordering::Relaxed)
            || now.duration_since(*last) >= UNDO_COALESCE_WINDOW
            || {
                let stack = self.undo_stack.lock().expect("Poisoned");
                stack.is_empty()
            };
        *last = now;
        drop(last);

        if !should_checkpoint {
            return;
        }

        let snapshot = self.app.get_project().settings.clone();
        self.undo_stack
            .lock()
            .expect("Poisoned")
            .push(snapshot, self.undo_budget());
        self.redo_stack.lock().expect("Poisoned").clear();
        self.push_undo_redo_state_to_ui();
    }

    /// The next change starts an undo step of its own, however soon it
    /// follows the last (a drawn shape, a brush stroke).
    pub fn begin_undo_step(&self) {
        self.force_next_checkpoint.store(true, Ordering::Relaxed);
    }

    /// Forgets the redo steps - a discarded AI preview can't come back.
    pub fn forget_redo(&self) {
        self.redo_stack.lock().expect("Poisoned").clear();
        self.push_undo_redo_state_to_ui();
    }

    /// Marks the steps of the AI assistant's preview (empty: none).
    pub fn set_ai_marks(
        &self,
        marks: std::collections::HashMap<(PipelineId, StepId), evanalyzer_app::llm::proposal::Mark>,
    ) {
        *self.ai_marks.lock().expect("Poisoned") = marks;
    }

    /// How the AI preview marks the steps of `pipeline`: 1 changed, 2 new.
    pub fn ai_marks_of(&self, pipeline: PipelineId) -> std::collections::HashMap<StepId, i32> {
        use evanalyzer_app::llm::proposal::Mark;
        self.ai_marks
            .lock()
            .expect("Poisoned")
            .iter()
            .filter(|((p, _), _)| *p == pipeline)
            .map(|((_, s), m)| (*s, if *m == Mark::New { 2 } else { 1 }))
            .collect()
    }

    /// Forgets every undo/redo step - when another project replaces the
    /// current one, the steps belong to the old project: undoing one would
    /// put the old project's content into the new one (and saving it, over
    /// the new project's file).
    pub fn clear_undo_history(&self) {
        self.undo_stack.lock().expect("Poisoned").clear();
        self.redo_stack.lock().expect("Poisoned").clear();
        self.push_undo_redo_state_to_ui();
    }

    /// Restores the most recent undo checkpoint, if any. Returns whether
    /// there was one to restore - the caller is responsible for refreshing
    /// every panel from the restored `settings` afterwards (there's no single
    /// "refresh everything" entry point - see `UndoRedoController`).
    pub fn undo(&self) -> bool {
        let Some(prev) = self.undo_stack.lock().expect("Poisoned").pop() else {
            return false;
        };

        let current = self.app.get_project().settings.clone();
        self.redo_stack
            .lock()
            .expect("Poisoned")
            .push(current, self.undo_budget());

        let views_changed;
        let exports_changed;
        {
            let mut project = self.app.get_project_write();
            views_changed = project.settings.results_views != prev.results_views;
            exports_changed = project.settings.exports != prev.exports;
            // Folding the images list and the class eyes are no edits:
            // they stay as they are.
            let folded = std::mem::take(&mut project.settings.images.collapsed_folders);
            let hidden = std::mem::take(&mut project.settings.editor.hidden_classes);
            let unclassified = project.settings.editor.show_unclassified_objects;
            project.settings = prev;
            project.settings.images.collapsed_folders = folded;
            project.settings.editor.hidden_classes = hidden;
            project.settings.editor.show_unclassified_objects = unclassified;
            // The restored settings may no longer contain the previously
            // selected object (or contain a different one reusing the same
            // list position) - drop the selection rather than risk it
            // pointing at the wrong object.
            project.set_selected_object(None);
        }
        self.force_next_checkpoint.store(true, Ordering::Relaxed);
        self.push_undo_redo_state_to_ui();
        self.mark_dirty();
        if views_changed {
            self.results_views_restored();
        }
        if exports_changed {
            self.exports_restored();
        }
        true
    }

    /// Re-applies the most recently undone checkpoint, if any. Same
    /// refresh-after-restore contract as `undo()`.
    pub fn redo(&self) -> bool {
        let Some(next) = self.redo_stack.lock().expect("Poisoned").pop() else {
            return false;
        };

        let current = self.app.get_project().settings.clone();
        self.undo_stack
            .lock()
            .expect("Poisoned")
            .push(current, self.undo_budget());

        let views_changed;
        let exports_changed;
        {
            let mut project = self.app.get_project_write();
            views_changed = project.settings.results_views != next.results_views;
            exports_changed = project.settings.exports != next.exports;
            // Folding the images list and the class eyes are no edits:
            // they stay as they are.
            let folded = std::mem::take(&mut project.settings.images.collapsed_folders);
            let hidden = std::mem::take(&mut project.settings.editor.hidden_classes);
            let unclassified = project.settings.editor.show_unclassified_objects;
            project.settings = next;
            project.settings.images.collapsed_folders = folded;
            project.settings.editor.hidden_classes = hidden;
            project.settings.editor.show_unclassified_objects = unclassified;
            project.set_selected_object(None);
        }
        self.force_next_checkpoint.store(true, Ordering::Relaxed);
        self.push_undo_redo_state_to_ui();
        self.mark_dirty();
        if views_changed {
            self.results_views_restored();
        }
        if exports_changed {
            self.exports_restored();
        }
        true
    }

    fn undo_budget(&self) -> u64 {
        self.undo_budget_bytes.load(Ordering::Relaxed)
    }

    /// The RAM the undo history may use from now on, as `settings` give it
    /// on this computer - older steps over it go with the next one.
    pub fn set_undo_budget(&self, settings: &evanalyzer_app::user::ViewportMemorySettings) {
        self.undo_budget_bytes
            .store(undo_budget_bytes(settings), Ordering::Relaxed);
    }

    /// Pushes `ToolbarState.can_undo`/`can_redo` to the UI thread so the
    /// toolbar buttons enable/disable themselves.
    fn push_undo_redo_state_to_ui(&self) {
        let can_undo = !self.undo_stack.lock().expect("Poisoned").is_empty();
        let can_redo = !self.redo_stack.lock().expect("Poisoned").is_empty();
        let ui = self.ui_handle.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(w) = ui.upgrade() {
                w.global::<ToolbarState>().set_can_undo(can_undo);
                w.global::<ToolbarState>().set_can_redo(can_redo);
            }
        })
        .ok();
    }

    /// Returns the metadata of the image at the given path, opening (and
    /// caching) its readers if needed.
    pub fn get_image_meta(&self, new_path: &PathBuf) -> Result<ImageMeta, InternalErrors> {
        self.app.get_image_meta(new_path)
    }

    /// The file's own metadata of one series (Image info › Format
    /// metadata), read on request through the backend.
    pub fn read_format_metadata(
        &self,
        path: &Path,
        series: i32,
    ) -> Result<Vec<(String, String)>, InternalErrors> {
        self.app.read_format_metadata(path, series)
    }

    /// Returns the cached opened image for the given path, opening it
    /// through the backend (local readers or a server) if needed.
    pub fn get_image_source(
        &self,
        new_path: &PathBuf,
    ) -> Result<Arc<dyn ImageSource>, InternalErrors> {
        self.app.get_image_source(new_path)
    }

    /// Forgets the cached opened image - see
    /// [`AppHandle::forget_image_source`](evanalyzer_app::project::AppHandle::forget_image_source).
    pub fn forget_image_source(&self) {
        self.app.forget_image_source()
    }

    /// Where analysis/preview/training runs - local or a server. Can change
    /// while the program runs ("Connect to server"), so fetch it per use.
    pub fn backend(&self) -> Arc<dyn Backend> {
        self.app.backend()
    }

    /// Loads a project from disk replacing the current project.
    pub fn load_project(&self, path: &Path) -> Result<(), InternalErrors> {
        self.app.load_project(path)?;
        self.clear_undo_history();
        self.clear_image_states();
        Ok(())
    }

    /// Replaces the current project with a fresh, blank, unsaved one -
    /// "File > New".
    pub fn new_project(&self) {
        self.app.new_project();
        self.clear_undo_history();
        self.clear_image_states();
    }

    /// Marks the project as having unsaved changes.
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
        let ui = self.ui_handle.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(w) = ui.upgrade() {
                w.global::<ToolbarState>().set_has_unsaved_changes(true);
            }
        })
        .ok();
        self.set_window_title(true);
    }

    /// Clears the unsaved-changes indicator.
    pub fn clear_dirty(&self) {
        self.dirty.store(false, Ordering::Relaxed);
        // Saved (or opened) as it is: the views to go back to.
        *self.saved_results_views.lock().expect("Poisoned") =
            self.get_project().results_views.clone();
        let ui = self.ui_handle.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(w) = ui.upgrade() {
                w.global::<ToolbarState>().set_has_unsaved_changes(false);
            }
        })
        .ok();
        self.set_window_title(false);
    }

    /// Results view `id` as the project was last saved (`None`: made since).
    pub fn saved_results_view(
        &self,
        id: u32,
    ) -> Option<evanalyzer_cfg::settings::project_settings::ResultsView> {
        self.saved_results_views
            .lock()
            .expect("Poisoned")
            .views
            .iter()
            .find(|view| view.id == id)
            .cloned()
    }

    /// Whether the project has unsaved changes. Safe to call from any
    /// thread, unlike reading `ToolbarState.has_unsaved_changes` directly.
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Relaxed)
    }

    /// Recomputes and pushes the main window's title from the project's
    /// current file path (`tmp_settings.current_project`, set on load/save)
    /// and `dirty` — the standard "<file> — AppName" pattern most desktop
    /// apps use (VS Code, Office, JetBrains IDEs, ...), with a leading "●"
    /// while there are unsaved changes. `dirty` is passed in by the caller
    /// (`mark_dirty`/`clear_dirty` already know it) rather than read back
    /// from `ToolbarState`, so this works the same whether called from the
    /// UI thread or a background one.
    pub fn set_window_title(&self, dirty: bool) {
        let filename = self
            .get_project()
            .tmp_settings
            .current_project
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned());
        let name = filename.unwrap_or_else(|| "Untitled".to_string());
        let mut title = if dirty {
            format!("*{name} - EVAnalyzer")
        } else {
            format!("{name} - EVAnalyzer")
        };
        // Visible in the taskbar and window switcher too, so a local and a
        // remote window can't be confused there either.
        if self.backend().is_remote() {
            title.push_str(" - ");
            title.push_str(&connection_label(self.backend().as_ref()));
        }

        let ui = self.ui_handle.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(w) = ui.upgrade() {
                w.set_window_title(title.into());
            }
        })
        .ok();
    }
}

// ----------------------------------------------------------------
// GuiFrontend - implements the app::Frontend trait
// Registered with ProjectOwner so app can push snapshots
// ----------------------------------------------------------------

pub struct GuiFrontend {
    /// Opened once the window is up, as with "File > Open".
    project: Option<std::path::PathBuf>,
}

impl GuiFrontend {
    /// Opens the project file at `path` at startup (`--project`).
    pub fn with_project(mut self, path: Option<std::path::PathBuf>) -> Self {
        self.project = path;
        self
    }
}

impl Frontend for GuiFrontend {
    /// Called by main - starts the Slint event loop.
    fn start(self: Box<Self>, owner: ProjectOwner) {
        if let Err(e) = run(owner, self.project) {
            log::error!("GUI exited with error: {}", e);
        }
    }
}

/// Public constructor - called by main.rs
pub fn create() -> GuiFrontend {
    GuiFrontend { project: None }
}

// ----------------------------------------------------------------
// Internal startup
// ----------------------------------------------------------------

static PROCESS_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Called first in `main`: the startup phases are logged (debug) from
/// here on.
pub fn mark_process_start() {
    PROCESS_START.get_or_init(Instant::now);
}

/// A startup phase done: logged with the time since `main` began.
fn startup_phase(phase: &str) {
    let ms = PROCESS_START
        .get()
        .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
    log::debug!("Startup: {phase} at {ms:.0} ms");
}

fn run(
    owner: ProjectOwner,
    project: Option<std::path::PathBuf>,
) -> Result<(), slint::PlatformError> {
    // The user's interface size (EVA › View › Size), not the screen's own
    // scale: set before the window exists, so Slint creates it at that
    // scale and ignores the screen's scale from then on. Later changes go
    // through `apply_interface_size`.
    let interface_size = evanalyzer_app::backend::local::LocalBackend::default()
        .load_app_settings()
        .map(|settings| settings.interface_size)
        .unwrap_or_default();
    unsafe {
        std::env::set_var("SLINT_SCALE_FACTOR", interface_size.factor().to_string());
    }

    startup_phase("GUI start");
    let renderer_request = renderer::choose();
    let ui = AppWindow::new().inspect_err(renderer::failed)?;
    renderer::log_active(&ui, renderer_request);
    crate::helper::markdown::attach(&ui);
    let ui_handle = ui.as_weak();
    startup_phase("window created");
    load_about_dialog_information(&ui);
    attach_licenses(&ui);
    startup_phase("about information");

    // Build AppHandle from owner - shares the same Arc<RwLock<ProjectSettings>>
    let app_handle = owner.handle();
    let ui_state = Arc::new(UiState::new(app_handle, ui_handle.clone()));
    // Reflects whatever project state already exists at startup — either the
    // blank default project, or one passed via a CLI `--project` argument
    // (loaded into `owner` before the GUI was created, so it's already
    // sitting in the shared `ProjectWithRuntime` `ui_state` now points at).
    ui_state.set_window_title(false);
    apply_user_settings(&ui, &ui_state);
    attach_turn_on_software(&ui, Arc::clone(&ui_state));
    attach_system_info(&ui, Arc::clone(&ui_state));
    ui_state.attach_file_browser(&ui);

    // Attach callbacks synchronously before the event loop starts.
    // Using invoke_from_event_loop here caused the initial `changed width/height`
    // layout events to fire before the Rust callbacks were registered, so the
    // viewport size was never reported to Rust until the user manually resized.
    startup_phase("settings");
    let editor = std::rc::Rc::new(editor::Editor::new(ui_handle.clone(), ui_state.clone()));
    editor.attach_callbacks();
    startup_phase("controllers ready");
    // `--project`: opened like "File > Open" - a file that can't be read
    // shows the usual warning in the window.
    match project {
        Some(path) => editor.open_project(&path),
        None => editor.show_start(),
    }
    // Kept alive until the window closes.
    let app = ui_state.app.clone();
    let _connection_watch = show_connection(&ui, move || app.backend(), editor.on_reconnected());

    ui.run().inspect_err(renderer::failed)
}

/// Status bar › Slow drawing › Turn on Draw in software: the setting saved
/// on this computer (in effect from the next start) and shown in Settings.
fn attach_turn_on_software(ui: &AppWindow, ui_state: Arc<UiState>) {
    let ui_weak = ui.as_weak();
    ui.global::<RendererState>().on_turn_on_software(move || {
        let mut settings = ui_state.viewport_memory_settings();
        settings.software_renderer = true;
        ui_state.save_viewport_memory_settings(settings);
        log::info!("Draw in software turned on - in effect from the next start");
        if let Some(ui) = ui_weak.upgrade() {
            ui.global::<ViewportMemoryState>()
                .set_software_renderer(true);
            ui.global::<RendererState>().set_software_on(true);
        }
    });
}

/// "Linux x86_64", "macOS aarch64", "Windows x86_64" - for the About.
fn platform_text(os: &str, arch: &str) -> String {
    let os = match os {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    };
    format!("{os} {arch}")
}

/// About dialog content: version comes from the crate version (which the
/// release CI patches to the git tag before building). The licenses are
/// filled when the dialog first opens ([`attach_licenses`]), the system tab
/// whenever it is shown ([`attach_system_info`]).
fn load_about_dialog_information(ui: &AppWindow) {
    let info = ui.global::<AppInfoState>();
    info.set_version(env!("CARGO_PKG_VERSION").into());
    info.set_prerelease(env!("CARGO_PKG_VERSION").contains('-'));
    info.set_platform(platform_text(std::env::consts::OS, std::env::consts::ARCH).into());
}

/// The licenses for the About dialog: parsed (~1.2 MB of text into a few
/// thousand paragraphs) the first time the dialog opens - not at every
/// start - and kept from then on.
fn attach_licenses(ui: &AppWindow) {
    let ui_weak = ui.as_weak();
    ui.global::<AppInfoState>().on_load_licenses(move || {
        if let Some(ui) = ui_weak.upgrade() {
            load_licenses(&ui);
        }
    });
}

/// Fills the About dialog's licenses, once.
fn load_licenses(ui: &AppWindow) {
    let info = ui.global::<AppInfoState>();
    if slint::Model::row_count(&info.get_license_paragraphs()) > 0 {
        return;
    }
    let paragraphs: Vec<slint::SharedString> = license_text::LICENSE_TEXT
        .split("\n\n")
        .map(|p| p.into())
        .collect();
    info.set_license_paragraphs(slint::ModelRc::new(slint::VecModel::from(paragraphs)));

    let (third_party_groups, third_party_package_count) = third_party_licenses::load();
    info.set_third_party_package_count(third_party_package_count as i32);
    let third_party_groups: Vec<ThirdPartyLicense> = third_party_groups
        .into_iter()
        .map(|g| ThirdPartyLicense {
            id: g.id.into(),
            name: g.name.into(),
            crates: g.crates.into(),
            text_paragraphs: slint::ModelRc::new(slint::VecModel::from(
                g.text_paragraphs
                    .into_iter()
                    .map(slint::SharedString::from)
                    .collect::<Vec<_>>(),
            )),
        })
        .collect();
    info.set_third_party_licenses(slint::ModelRc::new(slint::VecModel::from(
        third_party_groups,
    )));
}

/// The About dialog's system tab: whenever it opens, asks `backend` for the
/// machine the work runs on - in remote mode the worker's, not this one.
/// Fetched on a background thread: the GPU probe is slow on first use
/// (opening the adapters, commonly hundreds of ms), plus a round trip in
/// remote mode.
/// The About dialog's GPU card: the GPUs AI models run on by name (so one
/// sees whether it is e.g. the NVIDIA card), else why the CPU is used.
fn gpu_summary(gpus: &[evanalyzer_app::backend::Gpu]) -> (String, String) {
    // Identical cards once, with their count: "2 × NVIDIA GeForce RTX 4090".
    let mut used: Vec<(&str, usize)> = Vec::new();
    for gpu in gpus.iter().filter(|g| g.used) {
        match used.iter_mut().find(|(name, _)| *name == gpu.name) {
            Some((_, count)) => *count += 1,
            None => used.push((&gpu.name, 1)),
        }
    }
    if !used.is_empty() {
        let names: Vec<String> = used
            .iter()
            .map(|(name, count)| match count {
                1 => name.to_string(),
                n => format!("{n} × {name}"),
            })
            .collect();
        let note = if gpus.iter().filter(|g| g.used).count() > 1 {
            "AI runs on these GPUs"
        } else {
            "AI runs on the GPU"
        };
        return (names.join(", "), note.into());
    }
    match gpus.first() {
        None => ("None found".into(), "AI runs on the CPU".into()),
        Some(gpu) if gpu.discrete => (
            gpu.name.clone(),
            "Not in the AI devices - AI runs on the CPU".into(),
        ),
        Some(gpu) => (
            gpu.name.clone(),
            "Only discrete GPUs are used - AI runs on the CPU".into(),
        ),
    }
}

fn attach_system_info(ui: &AppWindow, ui_state: Arc<UiState>) {
    let ui_weak = ui.as_weak();
    ui.global::<AppInfoState>().on_refresh_system_info(move || {
        let Some(ui) = ui_weak.upgrade() else {
            return;
        };
        let backend = ui_state.backend();
        let info = ui.global::<AppInfoState>();
        let source = if backend.is_remote() {
            format!("worker at {}", backend.description())
        } else {
            "this computer".to_string()
        };
        info.set_system_source(source.into());
        info.set_system_error("".into());
        info.set_system_loading(true);

        let backend = Arc::clone(&backend);
        let ui_weak = ui_weak.clone();
        crate::helper::ui_thread::spawn(move || {
            let result = backend.system_info();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                let Some(ui) = ui_weak.upgrade() else {
                    return;
                };
                let info = ui.global::<AppInfoState>();
                info.set_system_loading(false);
                match result {
                    Ok(system) => {
                        info.set_system_os(system.os.into());
                        info.set_cpu_cores(system.cpu_cores as i32);
                        info.set_ram_total(format_ram(system.ram_total_bytes).into());
                        let (gpu, note) = gpu_summary(&system.gpus);
                        info.set_gpu(gpu.into());
                        info.set_gpu_note(note.into());
                    }
                    Err(e) => {
                        info.set_system_os("-".into());
                        info.set_cpu_cores(0);
                        info.set_ram_total("-".into());
                        info.set_gpu("-".into());
                        info.set_gpu_note("".into());
                        info.set_system_error(format!("Could not read the system: {e}").into());
                    }
                }
            })
            .ok();
        });
    });
}

/// `bytes` of RAM as GB with one decimal.
fn format_ram(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
}

/// "alice @ workstation:7400" for a server, "This computer" otherwise.
pub fn connection_label(backend: &dyn Backend) -> String {
    if !backend.is_remote() {
        return "This computer".into();
    }
    let url = backend.description();
    let host = url
        .trim_start_matches("ws://")
        .trim_start_matches("wss://")
        .trim_end_matches('/');
    match backend.user() {
        Some(user) => format!("{user} @ {host}"),
        None => host.to_string(),
    }
}

/// Shows where the work happens (`ConnectionState`: status bar badge,
/// lost-connection banner) and keeps it current: once a second it checks
/// the backend `current` returns - it changes on "Connect to server" and
/// "Disconnect" - and whether its connection is still up. A dropped
/// connection is reconnected in the background (see [`Reconnector`]);
/// `on_reconnected` runs once it's back. Returns the timer, which must stay
/// alive as long as the window.
fn show_connection(
    ui: &AppWindow,
    current: impl Fn() -> Arc<dyn Backend> + 'static,
    on_reconnected: impl Fn() + Send + Sync + 'static,
) -> slint::Timer {
    let on_reconnected: Arc<dyn Fn() + Send + Sync> = Arc::new(on_reconnected);
    // The reconnector of the backend shown, if it is a server.
    let reconnector: Arc<Mutex<Option<Arc<Reconnector>>>> = Arc::default();
    let now = Arc::clone(&reconnector);
    ui.global::<ConnectionState>().on_reconnect_now(move || {
        if let Some(reconnector) = now.lock().unwrap().as_ref() {
            reconnector.try_now();
        }
    });

    let mut shown: Option<Arc<dyn Backend>> = None;
    let mut update = {
        let ui = ui.as_weak();
        move || {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            let backend = current();
            let state = ui.global::<ConnectionState>();
            if !shown
                .as_ref()
                .is_some_and(|shown| Arc::ptr_eq(shown, &backend))
            {
                fill_connection_state(&state, backend.as_ref());
                let mut slot = reconnector.lock().unwrap();
                if let Some(old) = slot.take() {
                    old.stop();
                }
                if backend.is_remote() {
                    let on_reconnected = Arc::clone(&on_reconnected);
                    *slot = Some(Arc::new(Reconnector {
                        ui: ui.as_weak(),
                        backend: Arc::clone(&backend),
                        on_reconnected: Box::new(move || on_reconnected()),
                        try_now: Mutex::new(None),
                        stopped: AtomicBool::new(false),
                    }));
                }
                shown = Some(Arc::clone(&backend));
            }
            let connected = backend.is_connected();
            if state.get_connected() != connected {
                state.set_connected(connected);
            }
            if !connected && let Some(reconnector) = reconnector.lock().unwrap().as_ref() {
                reconnector.start();
            }
        }
    };
    update();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), update);
    timer
}

/// `ConnectionState` for `backend`, as long as nothing changes.
fn fill_connection_state(state: &ConnectionState<'_>, backend: &dyn Backend) {
    state.set_remote(backend.is_remote());
    state.set_label(connection_label(backend).into());
    state.set_connected(backend.is_connected());
    state.set_lost_message("".into());
    state.set_can_reconnect(true);
    let security = backend.connection_security();
    state.set_encrypted(matches!(
        security,
        ConnectionSecurity::Local
            | ConnectionSecurity::Encrypted
            | ConnectionSecurity::EncryptedUnverified
    ));
    state.set_verified(security != ConnectionSecurity::EncryptedUnverified);
}

/// Applies the remembered appearance and saves the color scheme the user
/// picks - through `ui_state`, so in remote mode it lives on the worker.
fn apply_user_settings(ui: &AppWindow, ui_state: &Arc<UiState>) {
    apply_appearance(ui, ui_state);
    apply_panels(ui, ui_state);
    {
        let ui_state = Arc::clone(ui_state);
        let ui_weak = ui.as_weak();
        ui.global::<LayoutState>().on_panels_changed(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let panels = panels_from_ui(&ui);
                ui_state.update_app_settings(|settings| settings.panels = panels);
            }
        });
    }

    {
        let ui_state = Arc::clone(ui_state);
        let ui_weak = ui.as_weak();
        ui.global::<Appearance>().on_size_changed(move |index| {
            let size = InterfaceSize::from_index(index.max(0) as usize);
            ui_state.save_interface_size(size);
            if let Some(ui) = ui_weak.upgrade() {
                apply_interface_size(ui.window(), size);
            }
        });
    }

    {
        let ui_state = Arc::clone(ui_state);
        ui.global::<Appearance>().on_panel_blur_changed(move |on| {
            ui_state.update_app_settings(|settings| settings.panel_blur = on);
        });
    }

    let ui_state = Arc::clone(ui_state);
    ui.global::<Appearance>().on_scheme_changed(move |scheme| {
        ui_state
            .update_app_settings(|settings| settings.color_scheme = color_scheme_from_ui(scheme));
    });
}

/// Draws `window` at `size` from now on: the window keeps its size on the
/// screen, its content is laid out again for the new scale.
fn apply_interface_size(window: &slint::Window, size: InterfaceSize) {
    use slint::platform::WindowEvent;
    let scale_factor = size.factor();
    let physical = window.size();
    let dispatched = window
        .dispatch_event_with_result(WindowEvent::ScaleFactorChanged { scale_factor })
        .and_then(|_| {
            window.dispatch_event_with_result(WindowEvent::Resized {
                size: physical.to_logical(scale_factor),
            })
        });
    if let Err(e) = dispatched {
        log::warn!("Could not change the interface size: {e}");
    }
}

/// The panels as the user left them: shown, folded, the image bar, the
/// pipelines list.
pub(crate) fn apply_panels(ui: &AppWindow, ui_state: &UiState) {
    let panels = ui_state.load_app_settings().panels;
    let layout = ui.global::<LayoutState>();
    layout.set_steps_open(panels.steps_open);
    layout.set_classes_open(panels.classes_open);
    layout.set_image_open(panels.image_open);
    layout.set_objects_open(panels.objects_open);
    layout.set_measurements_open(panels.measurements_open);
    layout.set_classes_folded(panels.classes_folded);
    layout.set_image_folded(panels.image_folded);
    layout.set_objects_folded(panels.objects_folded);
    layout.set_measurements_folded(panels.measurements_folded);
    layout.set_stack_bar_folded(panels.image_bar_folded);
    layout.set_stack_bar_values_folded(panels.image_bar_values_folded);
    layout.set_pipelines_list_open(panels.pipelines_list_open);
    layout.set_navigator_mode(match panels.navigator {
        evanalyzer_app::user::NavigatorMode::Auto => 0,
        evanalyzer_app::user::NavigatorMode::Always => 1,
        evanalyzer_app::user::NavigatorMode::Never => 2,
    });
    layout.set_step_values_below(panels.step_values_below);
    layout.set_step_notes(panels.step_notes);
    ui.global::<AiAssistantState>()
        .set_width_px(i32::from(panels.ai_assistant_width));
}

fn panels_from_ui(ui: &AppWindow) -> evanalyzer_app::user::PanelSettings {
    let layout = ui.global::<LayoutState>();
    evanalyzer_app::user::PanelSettings {
        steps_open: layout.get_steps_open(),
        classes_open: layout.get_classes_open(),
        image_open: layout.get_image_open(),
        objects_open: layout.get_objects_open(),
        measurements_open: layout.get_measurements_open(),
        classes_folded: layout.get_classes_folded(),
        image_folded: layout.get_image_folded(),
        objects_folded: layout.get_objects_folded(),
        measurements_folded: layout.get_measurements_folded(),
        image_bar_folded: layout.get_stack_bar_folded(),
        image_bar_values_folded: layout.get_stack_bar_values_folded(),
        pipelines_list_open: layout.get_pipelines_list_open(),
        navigator: match layout.get_navigator_mode() {
            1 => evanalyzer_app::user::NavigatorMode::Always,
            2 => evanalyzer_app::user::NavigatorMode::Never,
            _ => evanalyzer_app::user::NavigatorMode::Auto,
        },
        step_values_below: layout.get_step_values_below(),
        step_notes: layout.get_step_notes(),
        ai_assistant_width: ui
            .global::<AiAssistantState>()
            .get_width_px()
            .clamp(0, i32::from(u16::MAX)) as u16,
    }
}

/// The remembered color scheme.
pub(crate) fn apply_appearance(ui: &AppWindow, ui_state: &UiState) {
    let scheme = color_scheme_to_ui(ui_state.load_app_settings().color_scheme);
    ui.global::<Appearance>().invoke_apply(scheme);
    // The window is already at this size (`run` set it before creating
    // it) - only the menu's selection.
    ui.global::<Appearance>()
        .set_size_index(ui_state.interface_size().index() as i32);
    ui.global::<crate::Ink>()
        .set_panel_blur(ui_state.load_app_settings().panel_blur);
}

fn color_scheme_to_ui(scheme: ColorScheme) -> InkScheme {
    match scheme {
        ColorScheme::Light => InkScheme::Light,
        ColorScheme::Dark => InkScheme::Dark,
        ColorScheme::Dim => InkScheme::Dim,
    }
}

fn color_scheme_from_ui(scheme: InkScheme) -> ColorScheme {
    match scheme {
        InkScheme::Light => ColorScheme::Light,
        InkScheme::Dark => ColorScheme::Dark,
        InkScheme::Dim => ColorScheme::Dim,
    }
}

/// The folders the user added to the file dialog's places, in the user
/// settings.
impl file_browser::UserPlaces for UiState {
    fn load(&self) -> Vec<PathBuf> {
        self.load_app_settings().file_places
    }

    fn save(&self, places: Vec<PathBuf>) {
        self.update_app_settings(|s| s.file_places = places);
    }

    fn project_folders(&self) -> file_browser::ProjectFolders {
        let project = self.get_project();
        file_browser::ProjectFolders {
            project_file: project.tmp_settings.current_project.clone(),
            images: project.images.root.clone(),
        }
    }
}

#[cfg(test)]
mod ui_state_tests {
    use super::*;
    use crate::editor::test_support::test_ui_state;
    use evanalyzer_app::project::ImageListExt;
    use evanalyzer_cfg::settings::project_settings::ProjectSettings;

    // -- About dialog ---------------------------------------------------------

    /// The GPU card names the GPU AI runs on, else says why the CPU is used.
    #[test]
    fn the_gpu_card_names_the_gpu_ai_runs_on() {
        use evanalyzer_app::backend::Gpu;
        let gpu = |name: &str, discrete, used| Gpu {
            name: name.into(),
            discrete,
            used,
        };
        let nvidia = gpu("NVIDIA GeForce RTX 3060", true, true);
        let intel = gpu("Integrated GPU", false, false);
        assert_eq!(
            gpu_summary(&[nvidia.clone(), intel.clone()]),
            (
                "NVIDIA GeForce RTX 3060".into(),
                "AI runs on the GPU".into()
            )
        );
        assert_eq!(
            gpu_summary(&[nvidia.clone(), nvidia.clone(), intel.clone()]),
            (
                "2 × NVIDIA GeForce RTX 3060".into(),
                "AI runs on these GPUs".into()
            )
        );
        let not_chosen = Gpu {
            used: false,
            ..nvidia
        };
        assert_eq!(
            gpu_summary(&[not_chosen]).1,
            "Not in the AI devices - AI runs on the CPU"
        );
        assert_eq!(
            gpu_summary(&[intel]),
            (
                "Integrated GPU".into(),
                "Only discrete GPUs are used - AI runs on the CPU".into()
            )
        );
        assert_eq!(gpu_summary(&[]).0, "None found");
    }

    // -- dirty tracking -----------------------------------------------------

    #[test]
    fn is_dirty_defaults_to_false() {
        let ui_state = test_ui_state();
        assert!(!ui_state.is_dirty());
    }

    #[test]
    fn a_previewed_image_is_kept_with_the_project_but_is_no_edit() {
        let ui_state = test_ui_state();
        ui_state.get_project_runtime_write().images.root = Some(PathBuf::from("/data"));

        ui_state.mark_previewed(PathBuf::from("/data/plate1/A01.tif"));
        ui_state.mark_previewed(PathBuf::from("/data/plate1/A01.tif"));
        // Outside the image folder: not one of the project's images.
        ui_state.mark_previewed(PathBuf::from("/elsewhere/x.tif"));
        ui_state.set_analysed([PathBuf::from("plate1/B02.tif")]);

        let project = ui_state.get_project();
        assert_eq!(
            project.editor.previewed_images,
            [PathBuf::from("plate1/A01.tif")]
        );
        assert_eq!(
            project.editor.analysed_images,
            [PathBuf::from("plate1/B02.tif")]
        );
        drop(project);
        assert!(!ui_state.is_dirty());
        assert!(
            ui_state.undo_stack.lock().unwrap().is_empty(),
            "no undo step"
        );
        let states = ui_state.image_states();
        assert!(
            states
                .previewed
                .contains(&PathBuf::from("/data/plate1/A01.tif"))
        );
        assert!(states.analysed.contains(&PathBuf::from("plate1/B02.tif")));
    }

    #[test]
    fn mark_dirty_and_clear_dirty_round_trip() {
        let ui_state = test_ui_state();

        ui_state.mark_dirty();
        assert!(ui_state.is_dirty());

        ui_state.clear_dirty();
        assert!(!ui_state.is_dirty());
    }

    #[test]
    fn local_backend_is_labelled_this_computer_and_shown_as_local() {
        crate::editor::test_support::ensure_slint_test_platform();
        let backend: Arc<dyn Backend> =
            Arc::new(evanalyzer_app::backend::local::LocalBackend::default());
        assert_eq!(connection_label(backend.as_ref()), "This computer");

        let ui = AppWindow::new().unwrap();
        let shown = Arc::clone(&backend);
        let _timer = show_connection(&ui, move || Arc::clone(&shown), || {});
        let state = ui.global::<ConnectionState>();
        assert!(!state.get_remote());
        assert!(state.get_connected());
        assert!(
            state.get_encrypted() && state.get_verified(),
            "nothing to warn about"
        );
        assert_eq!(state.get_label(), "This computer");
    }

    #[test]
    fn the_connection_display_follows_a_switch_to_a_server_and_back() {
        use evanalyzer_app::remote::{RemoteBackend, Worker};
        crate::editor::test_support::ensure_slint_test_platform();
        let worker = Worker::bind("127.0.0.1:0", "t".into()).unwrap();
        let addr = worker.local_addr().unwrap();
        std::thread::spawn(move || {
            worker.run(Arc::new(
                evanalyzer_app::backend::local::LocalBackend::default(),
            ))
        });
        let local: Arc<dyn Backend> =
            Arc::new(evanalyzer_app::backend::local::LocalBackend::default());
        let remote: Arc<dyn Backend> =
            Arc::new(RemoteBackend::connect(&format!("ws://{addr}"), "t").unwrap());
        let current = Arc::new(Mutex::new(Arc::clone(&local)));

        let ui = AppWindow::new().unwrap();
        let shown = Arc::clone(&current);
        let _timer = show_connection(&ui, move || Arc::clone(&shown.lock().unwrap()), || {});
        let state = ui.global::<ConnectionState>();
        assert!(!state.get_remote());

        *current.lock().unwrap() = Arc::clone(&remote);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1100));
        assert!(state.get_remote());
        assert_eq!(state.get_label(), addr.to_string());
        assert!(!state.get_encrypted(), "ws://");

        *current.lock().unwrap() = local;
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1100));
        assert!(!state.get_remote());
        assert_eq!(state.get_label(), "This computer");
    }

    #[test]
    fn set_window_title_does_not_panic_with_or_without_a_current_project_path() {
        let ui_state = test_ui_state();
        // No `current_project` set (fresh project) - exercises the
        // `unwrap_or_else("Untitled")` branch.
        ui_state.set_window_title(true);
        ui_state.set_window_title(false);

        {
            let mut project = ui_state.get_project_write();
            project.tmp_settings.current_project = Some(PathBuf::from("/a/b/My Project.evaproj"));
        }
        ui_state.set_window_title(true);
        ui_state.set_window_title(false);
    }

    // -- undo / redo ----------------------------------------------------------

    fn set_name(ui_state: &UiState, name: &str) {
        ui_state.get_project_write().meta.name = name.to_string();
    }

    fn name(ui_state: &UiState) -> String {
        ui_state.get_project().meta.name.clone()
    }

    /// RAM and time of the undo history on a large project: 100,000
    /// images (one series, 4 named channels) and 2,000 hand-drawn objects
    /// (40×40 masks) - one snapshot, then 100 edits that each take one.
    /// `IMAGES=n` changes the image count. Run with `cargo test --release
    /// -p evanalyzer_gui --lib bench_undo_snapshots -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench_undo_snapshots() {
        use evanalyzer_cfg::settings::images_settings::{
            ChannelSettings, ImageEntry, SeriesSettings,
        };
        use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
        let mb = |key: &str| {
            std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|l| l.starts_with(key))
                        .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
                })
                .unwrap_or(0)
                / 1024
        };
        let images: usize = std::env::var("IMAGES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100_000);
        let ui_state = test_ui_state();
        {
            let mut project = ui_state.get_project_runtime_write();
            for i in 0..images {
                let rel_path = PathBuf::from(format!("plate_{:03}/well_{i:06}_s1.tif", i / 1000));
                let mut series = SeriesSettings {
                    image_width: 2048,
                    image_height: 2048,
                    ..Default::default()
                };
                for c in 0..4 {
                    series.channels.insert(
                        c,
                        ChannelSettings {
                            name: format!("Channel {c}"),
                            ..Default::default()
                        },
                    );
                }
                if i < 20 {
                    series.objects = (0..100)
                        .map(|o| ObjectMetricSettings {
                            id: evanalyzer_cfg::core_types::ObjectId((i * 1000 + o) as u128),
                            bbox: [0, 0, 39, 39],
                            area: 1600,
                            mask_data: bitvec::bitvec![u64, bitvec::order::Lsb0; 1; 1600],
                            ..Default::default()
                        })
                        .collect();
                }
                project.images.list.insert(
                    rel_path.clone(),
                    ImageEntry {
                        rel_path,
                        file_size: 1 << 23,
                        series: [(0, series)].into(),
                        ..Default::default()
                    },
                );
            }
        }
        let start_rss = mb("VmRSS:");
        let mut clones: Vec<f64> = (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                let copy = ui_state.get_project().settings.clone();
                let took = start.elapsed().as_secs_f64() * 1000.0;
                drop(copy);
                took
            })
            .collect();
        clones.sort_by(f64::total_cmp);
        let start = std::time::Instant::now();
        for i in 0..100 {
            ui_state.begin_undo_step();
            ui_state.get_project_write().meta.name = format!("edit {i}");
        }
        let edits = start.elapsed().as_secs_f64();
        println!(
            "{images} images: one snapshot {:.1} ms (median of 5); 100 edits {edits:.2} s; RSS {start_rss} -> {} MB (+{} MB), peak {} MB",
            clones[2],
            mb("VmRSS:"),
            mb("VmRSS:").saturating_sub(start_rss),
            mb("VmHWM:")
        );
        // Edits of an image's objects (as drawing): each changes one entry -
        // within the budget (`BUDGET_MB`, default 256).
        let budget_mb: u32 = std::env::var("BUDGET_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(256);
        ui_state.set_undo_budget(&evanalyzer_app::user::ViewportMemorySettings {
            undo_history_auto: false,
            undo_history_mb: budget_mb,
            ..Default::default()
        });
        let rss = mb("VmRSS:");
        let path = ui_state
            .get_project()
            .images
            .list
            .keys()
            .next()
            .unwrap()
            .clone();
        let start = std::time::Instant::now();
        for i in 0..100 {
            ui_state.begin_undo_step();
            let mut project = ui_state.get_project_write();
            let entry = project.images.list.get_mut(&path).unwrap();
            entry.series.get_mut(&0).unwrap().objects[0].area = i;
        }
        let took = start.elapsed().as_secs_f64();
        let (steps, bytes) = {
            let history = ui_state.undo_stack.lock().unwrap();
            (history.len(), history.bytes())
        };
        println!(
            "100 edits of one image's objects, budget {budget_mb} MB: {took:.2} s, {steps} steps kept (~{} MB); RSS {rss} -> {} MB (+{} MB), peak {} MB",
            bytes / (1024 * 1024),
            mb("VmRSS:"),
            mb("VmRSS:").saturating_sub(rss),
            mb("VmHWM:")
        );
    }

    #[test]
    fn undo_on_an_untouched_project_returns_false() {
        let ui_state = test_ui_state();
        assert!(!ui_state.undo());
    }

    #[test]
    fn redo_with_nothing_undone_returns_false() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "first");
        assert!(!ui_state.redo());
    }

    #[test]
    fn get_project_write_takes_a_checkpoint_that_undo_can_restore() {
        let ui_state = test_ui_state();
        assert_eq!(name(&ui_state), ""); // default project state

        set_name(&ui_state, "first edit");
        assert_eq!(name(&ui_state), "first edit");

        assert!(
            ui_state.undo(),
            "a checkpoint of the pre-edit state must exist"
        );
        assert_eq!(
            name(&ui_state),
            "",
            "undo must restore the state from before the edit"
        );
    }

    #[test]
    fn undo_marks_the_project_dirty_and_clears_the_selected_object() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "first edit");
        ui_state.clear_dirty();
        ui_state
            .get_project_write()
            .set_selected_object(Some(evanalyzer_cfg::core_types::ObjectId(1)));

        ui_state.undo();

        assert!(ui_state.is_dirty());
        assert_eq!(ui_state.get_project().get_selected_object_id(), None);
    }

    #[test]
    fn redo_reapplies_the_state_that_was_just_undone() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "first edit");
        ui_state.undo();
        assert_eq!(name(&ui_state), "");

        assert!(ui_state.redo());
        assert_eq!(name(&ui_state), "first edit");
    }

    #[test]
    fn undo_and_redo_of_a_deleted_view_tell_the_views_listener() {
        let ui_state = test_ui_state();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = calls.clone();
        ui_state.on_results_views_restored(move || {
            seen.fetch_add(1, Ordering::Relaxed);
        });
        ui_state.get_project_write().results_views.views.pop();

        ui_state.undo();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        ui_state.redo();
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn undo_of_another_change_leaves_the_views_listener_alone() {
        let ui_state = test_ui_state();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = calls.clone();
        ui_state.on_results_views_restored(move || {
            seen.fetch_add(1, Ordering::Relaxed);
        });
        set_name(&ui_state, "first edit");

        ui_state.undo();
        ui_state.redo();
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn redo_stack_is_cleared_by_a_fresh_edit_after_an_undo() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "first edit");
        ui_state.undo();
        assert!(
            ui_state.redo_stack.lock().unwrap().len() == 1,
            "sanity check: redo has something to reapply"
        );

        // A fresh edit after the undo must invalidate the redone-away future,
        // per `force_next_checkpoint`'s doc comment.
        set_name(&ui_state, "diverging edit");

        assert!(
            ui_state.redo_stack.lock().unwrap().is_empty(),
            "starting a new edit path after undo must clear the redo stack"
        );
        assert!(!ui_state.redo());
    }

    #[test]
    fn rapid_successive_writes_are_coalesced_into_one_checkpoint() {
        let ui_state = test_ui_state();
        // Both writes land well within `UNDO_COALESCE_WINDOW` of each other
        // (no sleep needed - two sequential calls take microseconds).
        set_name(&ui_state, "edit 1");
        set_name(&ui_state, "edit 2");

        assert_eq!(
            ui_state.undo_stack.lock().unwrap().len(),
            1,
            "two edits within the coalesce window must share one checkpoint"
        );
        // The single checkpoint must be the state from *before* either edit.
        ui_state.undo();
        assert_eq!(name(&ui_state), "");
    }

    // -- undo history limit ---------------------------------------------------

    #[test]
    fn a_new_checkpoint_beyond_the_limit_drops_the_oldest_one() {
        let ui_state = test_ui_state();
        {
            let mut undo_stack = ui_state.undo_stack.lock().unwrap();
            for i in 0..undo_history::MAX_STEPS {
                let mut settings = ProjectSettings::default();
                settings.meta.name = format!("step {i}");
                undo_stack.push(settings, u64::MAX);
            }
        }
        ui_state
            .force_next_checkpoint
            .store(true, Ordering::Relaxed);

        set_name(&ui_state, "newest");

        let undo_stack = ui_state.undo_stack.lock().unwrap();
        assert_eq!(undo_stack.len(), undo_history::MAX_STEPS);
        assert_eq!(undo_stack.oldest().unwrap().meta.name, "step 1");
        assert_eq!(undo_stack.newest().unwrap().meta.name, "");
    }

    #[test]
    fn undo_with_a_full_redo_history_drops_the_oldest_redo_step() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "edited");
        {
            let mut redo_stack = ui_state.redo_stack.lock().unwrap();
            for i in 0..undo_history::MAX_STEPS {
                let mut settings = ProjectSettings::default();
                settings.meta.name = format!("redo {i}");
                redo_stack.push(settings, u64::MAX);
            }
        }

        assert!(ui_state.undo());

        let redo_stack = ui_state.redo_stack.lock().unwrap();
        assert_eq!(redo_stack.len(), undo_history::MAX_STEPS);
        assert_eq!(redo_stack.oldest().unwrap().meta.name, "redo 1");
        assert_eq!(redo_stack.newest().unwrap().meta.name, "edited");
    }

    #[test]
    fn redo_with_a_full_undo_history_drops_the_oldest_undo_step() {
        let ui_state = test_ui_state();
        set_name(&ui_state, "edited");
        assert!(ui_state.undo());
        {
            let mut undo_stack = ui_state.undo_stack.lock().unwrap();
            for i in 0..undo_history::MAX_STEPS {
                let mut settings = ProjectSettings::default();
                settings.meta.name = format!("undo {i}");
                undo_stack.push(settings, u64::MAX);
            }
        }

        assert!(ui_state.redo());

        assert_eq!(name(&ui_state), "edited");
        let undo_stack = ui_state.undo_stack.lock().unwrap();
        assert_eq!(undo_stack.len(), undo_history::MAX_STEPS);
        assert_eq!(undo_stack.oldest().unwrap().meta.name, "undo 1");
        assert_eq!(undo_stack.newest().unwrap().meta.name, "");
    }

    // -- preferences ----------------------------------------------------------

    /// A `UiState` whose user folder can't be created: its home is a file.
    fn ui_state_that_cannot_save_settings() -> Arc<UiState> {
        use std::sync::atomic::AtomicUsize;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir()
            .join("evanalyzer-gui-test-homes")
            .join(format!(
                "{}-blocked-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&folder).unwrap();
        let home = folder.join("home");
        std::fs::write(&home, "not a folder").unwrap();
        let backend = evanalyzer_app::backend::local::LocalBackend::default()
            .with_home(&home)
            .expect("backend");
        let owner = ProjectOwner::with_backend(Arc::new(backend));
        Arc::new(UiState::new(owner.handle(), slint::Weak::default()))
    }

    #[test]
    fn viewport_memory_settings_are_saved_on_this_computer_and_read_back() {
        let ui_state = test_ui_state();
        let mut viewport = ui_state.viewport_memory_settings();
        viewport.tile_history_budget_mb += 123;

        ui_state.save_viewport_memory_settings(viewport.clone());

        assert_eq!(ui_state.viewport_memory_settings(), viewport);
        assert_eq!(ui_state.load_app_settings().viewport, viewport);
    }

    /// The AI settings and the recent servers are saved past the cached
    /// preferences: another preference saved later keeps them.
    #[test]
    fn saving_another_preference_keeps_ai_settings_and_servers() {
        let ui_state = test_ui_state();
        let mut llm = ui_state.llm_settings();
        llm.active = evanalyzer_app::user::LlmProvider::OpenAiCompatible;
        llm.open_ai_compatible.base_url = "https://openrouter.ai/api/v1".into();
        ui_state.save_llm_settings(llm.clone());
        let server = evanalyzer_app::user::RecentServer {
            url: "ws://lab:7400".into(),
            user: "alice".into(),
            fingerprint: None,
        };
        ui_state.remember_server(server.clone());

        ui_state.update_app_settings(|settings| settings.color_scheme = ColorScheme::Dim);

        assert_eq!(ui_state.llm_settings(), llm);
        assert_eq!(ui_state.recent_servers(), vec![server]);
    }

    #[test]
    fn preferences_that_cannot_be_saved_are_still_kept_in_memory() {
        let ui_state = ui_state_that_cannot_save_settings();

        ui_state.update_app_settings(|settings| settings.color_scheme = ColorScheme::Dim);
        assert_eq!(ui_state.load_app_settings().color_scheme, ColorScheme::Dim);

        let mut viewport = ui_state.viewport_memory_settings();
        viewport.tile_history_budget_mb += 7;
        ui_state.save_viewport_memory_settings(viewport.clone());
        assert_eq!(ui_state.load_app_settings().viewport, viewport);

        ui_state.remember_server(evanalyzer_app::user::RecentServer {
            url: "ws://localhost:7400".into(),
            user: "alice".into(),
            fingerprint: None,
        });
        assert!(ui_state.recent_servers().is_empty());
    }

    #[test]
    fn reload_app_settings_reads_what_the_backend_saved() {
        let ui_state = test_ui_state();
        ui_state.update_app_settings(|settings| settings.color_scheme = ColorScheme::Dark);
        *ui_state.app_settings.lock().unwrap() = Default::default();

        ui_state.reload_app_settings();

        assert_eq!(ui_state.load_app_settings().color_scheme, ColorScheme::Dark);
    }

    // -- startup / about dialog -----------------------------------------------

    #[test]
    fn the_about_dialog_shows_the_crate_version_and_the_licenses() {
        let ui = crate::editor::test_support::test_ui_window();

        load_about_dialog_information(&ui);
        attach_licenses(&ui);

        let info = ui.global::<AppInfoState>();
        assert_eq!(info.get_version(), env!("CARGO_PKG_VERSION"));
        // Not parsed at startup.
        assert_eq!(slint::Model::row_count(&info.get_license_paragraphs()), 0);
        assert_eq!(slint::Model::row_count(&info.get_third_party_licenses()), 0);

        // The dialog opening asks for them.
        info.invoke_load_licenses();
        let paragraphs = slint::Model::row_count(&info.get_license_paragraphs());
        let groups = slint::Model::row_count(&info.get_third_party_licenses());
        assert!(paragraphs > 0);
        assert_eq!(groups > 0, info.get_third_party_package_count() > 0);

        // Opened again: the same, not filled twice.
        info.invoke_load_licenses();
        assert_eq!(
            slint::Model::row_count(&info.get_license_paragraphs()),
            paragraphs
        );
        assert_eq!(
            slint::Model::row_count(&info.get_third_party_licenses()),
            groups
        );
    }

    /// The annotate bar's box (x, width, height) in a `width` px window
    /// with the left panel of `mode` and the right column open, `tool`
    /// picked; `details`: the selected object's details open beside the
    /// column.
    fn annotate_bar_box(
        width: f32,
        mode: WorkspaceMode,
        tool: ToolState,
        details: bool,
    ) -> (f32, f32, f32) {
        use i_slint_backend_testing::ElementHandle;
        let ui = crate::editor::test_support::test_ui_window();
        ui.window().set_size(slint::LogicalSize::new(width, 720.0));
        let layout = ui.global::<LayoutState>();
        layout.set_mode(mode);
        ui.global::<ViewportObjectState>().set_act_tool_state(tool);
        layout.set_steps_open(true);
        layout.set_image_open(true);
        layout.set_objects_open(true);
        layout.set_objects_as_table(false);
        layout.set_annotate(true);
        if details {
            let objects = ui.global::<ObjectListState>();
            let mut selected = objects.get_selected_object();
            selected.id = 1;
            objects.set_selected_object(selected);
            objects.set_details_open(true);
        }
        let bar = ElementHandle::find_by_accessible_label(&ui, "Annotate tools")
            .next()
            .expect("the annotate bar");
        let (pos, size) = (bar.absolute_position(), bar.size());
        (pos.x, size.width, size.height)
    }

    /// The bar never lies over the panels: centred in the space between
    /// them (360 px left, 300 px right, 12 px gaps), compact at the
    /// minimum window width, a column beside the object details.
    #[test]
    fn the_annotate_bar_stays_between_the_panels() {
        use {ToolState::Brush, ToolState::Move, WorkspaceMode::Images, WorkspaceMode::Pipelines};
        let (x, w, h) = annotate_bar_box(1600.0, Pipelines, Move, false);
        let (free_l, free_r) = (384.0, 1600.0 - 324.0);
        assert!(h < 60.0, "a row");
        assert!(
            (x - (free_l + (free_r - free_l - w) / 2.0)).abs() < 1.0,
            "centred between the panels: x {x}, w {w}"
        );
        let full = w;

        let (x, w, h) = annotate_bar_box(1280.0, Pipelines, Move, false);
        assert!(h < 60.0, "still a row");
        assert!(w < full, "compact: {w} < {full}");
        assert!(
            x >= 384.0 && x + w <= 1280.0 - 324.0,
            "between the panels: x {x}, w {w}"
        );
        // The tightest rows: the brush size shown, the images list 20 px wider.
        for (mode, tool, left) in [
            (Pipelines, Brush, 384.0),
            (Images, Move, 404.0),
            (Images, Brush, 404.0),
        ] {
            let (x, w, h) = annotate_bar_box(1280.0, mode, tool, false);
            assert!(h < 60.0, "{mode:?} {tool:?}: a row, not {w} x {h}");
            assert!(
                x >= left && x + w <= 1280.0 - 324.0,
                "{mode:?} {tool:?}: x {x}, w {w}"
            );
        }

        let (x, w, h) = annotate_bar_box(1280.0, Pipelines, Move, true);
        assert!(h > w, "a column: {w} x {h}");
        assert_eq!(x, 384.0, "at the left edge of the free space");
        assert!(x + w <= 1280.0 - 324.0 - 312.0, "left of the details");
    }

    #[test]
    fn opening_the_about_dialog_loads_the_licenses() {
        use i_slint_backend_testing::ElementHandle;

        let ui = crate::editor::test_support::test_ui_window();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
        attach_licenses(&ui);
        let info = ui.global::<AppInfoState>();
        assert_eq!(slint::Model::row_count(&info.get_license_paragraphs()), 0);

        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::About);
        // Looking up an element builds the dialog (its `init` runs).
        ElementHandle::find_by_accessible_label(&ui, "Licenses")
            .next()
            .expect("the Licenses tab");
        assert!(slint::Model::row_count(&info.get_license_paragraphs()) > 0);
        assert!(info.get_third_party_package_count() > 0);
    }

    #[test]
    fn opening_the_about_dialog_shows_this_computers_system() {
        use crate::helper::ui_thread::drain_ui_queue;
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        attach_system_info(&ui, Arc::clone(&ui_state));
        let info = ui.global::<AppInfoState>();

        info.invoke_refresh_system_info();
        assert_eq!(info.get_system_source(), "this computer");
        assert!(info.get_system_loading());
        drain_ui_queue();

        assert!(!info.get_system_loading());
        assert_eq!(info.get_system_os(), std::env::consts::OS);
        assert!(info.get_cpu_cores() > 0);
        assert!(info.get_ram_total().ends_with(" GB"));
        assert_eq!(info.get_system_error(), "");
    }

    /// The system (and its GPU check, which loads the graphics driver) is
    /// read when the System tab is shown - not when the dialog opens.
    #[test]
    fn the_system_is_read_when_its_tab_is_shown_not_when_the_about_dialog_opens() {
        use crate::helper::ui_thread::drain_ui_queue;
        use i_slint_backend_testing::ElementHandle;

        let ui = crate::editor::test_support::test_ui_window();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        attach_system_info(&ui, Arc::clone(&ui_state));
        attach_licenses(&ui);
        let info = ui.global::<AppInfoState>();
        let untouched = info.get_system_source();

        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::About);
        let tab = ElementHandle::find_by_accessible_label(&ui, "System")
            .next()
            .expect("the System tab");
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
        drain_ui_queue();
        assert_eq!(info.get_system_source(), untouched, "not read on opening");
        assert!(!info.get_system_loading());

        tab.invoke_accessible_default_action();
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
        assert_eq!(info.get_system_source(), "this computer");
        drain_ui_queue();
        assert!(!info.get_system_loading());
        assert!(info.get_cpu_cores() > 0);
    }

    /// Slint's Royalty-free license asks for its logo in the About screen:
    /// on the Licenses tab, whole and inside the window.
    #[test]
    fn the_about_dialog_shows_made_with_slint() {
        use i_slint_backend_testing::ElementHandle;

        let ui = crate::editor::test_support::test_ui_window();
        ui.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::About);
        let logo = || ElementHandle::find_by_accessible_label(&ui, "Made with Slint").next();
        assert!(logo().is_none(), "only on the Licenses tab");

        ElementHandle::find_by_accessible_label(&ui, "Licenses")
            .next()
            .expect("the Licenses tab")
            .invoke_accessible_default_action();
        let logo = logo().expect("Slint's logo");
        let (at, size) = (logo.absolute_position(), logo.size());
        assert!(size.width >= 40.0 && size.height >= 16.0, "{size:?}");
        assert!(
            at.x >= 0.0
                && at.x + size.width <= 1280.0
                && at.y >= 0.0
                && at.y + size.height <= 720.0,
            "{at:?} {size:?}"
        );
    }

    #[test]
    fn refreshing_the_system_info_after_the_window_closed_does_nothing() {
        use crate::helper::ui_thread::drain_ui_queue;
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state = test_ui_state();
        attach_system_info(&ui, ui_state);
        let info = ui.global::<AppInfoState>();
        info.invoke_refresh_system_info();
        drop(info);
        drop(ui);
        drain_ui_queue();
    }

    #[test]
    fn format_ram_shows_gigabytes_with_one_decimal() {
        assert_eq!(format_ram(0), "0.0 GB");
        assert_eq!(format_ram(1_073_741_824), "1.0 GB");
        assert_eq!(format_ram(3 * 536_870_912), "1.5 GB");
    }

    #[test]
    fn a_picked_color_scheme_is_remembered_and_applied_to_the_results_window() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        apply_user_settings(&ui, &ui_state);

        for (picked, saved) in [
            (InkScheme::Dark, ColorScheme::Dark),
            (InkScheme::Dim, ColorScheme::Dim),
            (InkScheme::Light, ColorScheme::Light),
        ] {
            ui.global::<Appearance>().invoke_pick(picked);
            assert_eq!(ui_state.load_app_settings().color_scheme, saved);
            assert_eq!(ui.global::<Ink>().get_scheme(), picked);
            assert_eq!(ui.global::<Ink>().get_scheme(), picked);
        }
        ui.global::<Appearance>().invoke_pick(InkScheme::Dark);
        assert_eq!(ui_state.load_app_settings().color_scheme, ColorScheme::Dark);
    }

    /// EVA › View › Size and Ctrl + / - / 0: saved on this computer, the
    /// window drawn at the new scale while it keeps its size on the screen;
    /// stepping stops at 100 % and 200 %.
    #[test]
    fn a_picked_interface_size_is_remembered_and_applied_to_the_window() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        apply_user_settings(&ui, &ui_state);
        ui.window().set_size(slint::PhysicalSize::new(1500, 900));
        let appearance = ui.global::<Appearance>();
        assert_eq!(appearance.get_size_index(), 0);

        appearance.invoke_pick_size(2);
        assert_eq!(ui_state.interface_size().percent(), 150);
        assert_eq!(ui_state.load_app_settings().interface_size.percent(), 150);
        assert_eq!(ui.window().scale_factor(), 1.5);
        assert_eq!(ui.window().size(), slint::PhysicalSize::new(1500, 900));

        appearance.invoke_bigger();
        appearance.invoke_bigger();
        appearance.invoke_bigger();
        assert_eq!(appearance.get_size_index(), 4);
        assert_eq!(ui_state.interface_size().percent(), 200);
        assert_eq!(ui.window().scale_factor(), 2.0);

        appearance.invoke_pick_size(0);
        appearance.invoke_smaller();
        assert_eq!(appearance.get_size_index(), 0);
        assert_eq!(ui_state.interface_size().percent(), 100);
        assert_eq!(ui.window().scale_factor(), 1.0);
    }

    #[test]
    fn the_remembered_interface_size_is_shown_in_the_menu_at_start() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        ui_state.save_interface_size(InterfaceSize::from_index(3));

        apply_user_settings(&ui, &ui_state);

        assert_eq!(ui.global::<Appearance>().get_size_index(), 3);
    }

    #[test]
    fn the_remembered_color_scheme_is_applied_at_start() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        ui_state.update_app_settings(|settings| settings.color_scheme = ColorScheme::Dim);

        apply_user_settings(&ui, &ui_state);

        assert_eq!(ui.global::<Ink>().get_scheme(), InkScheme::Dim);
        assert_eq!(ui.global::<Ink>().get_scheme(), InkScheme::Dim);
    }

    /// Folded panels, the folded image bar, a hidden panel: kept per user
    /// and back at the next start.
    #[test]
    fn the_panels_are_remembered_folded_and_shown_as_left() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state =
            crate::editor::test_support::ui_state_with_window(&ui, ProjectWithRuntime::default());
        apply_user_settings(&ui, &ui_state);
        let layout = ui.global::<LayoutState>();
        assert!(layout.get_classes_open() && layout.get_image_open() && layout.get_objects_open());
        assert!(!layout.get_image_folded());

        layout.set_image_folded(true);
        layout.set_stack_bar_folded(true);
        layout.set_stack_bar_values_folded(true);
        layout.set_classes_open(false);
        layout.set_navigator_mode(2);
        layout.set_step_values_below(true);
        layout.set_step_notes(false);
        layout.invoke_panels_changed();
        let saved = ui_state.load_app_settings().panels;
        assert!(saved.image_folded && saved.image_bar_folded && !saved.classes_open);
        assert!(
            saved.image_bar_values_folded,
            "the values folded in the image bar"
        );

        let next = crate::editor::test_support::test_ui_window();
        apply_panels(&next, &ui_state);
        let layout = next.global::<LayoutState>();
        assert!(layout.get_image_folded() && layout.get_stack_bar_folded());
        assert!(layout.get_stack_bar_values_folded());
        assert!(!layout.get_classes_open() && layout.get_objects_open());
        assert_eq!(layout.get_navigator_mode(), 2);
        assert!(layout.get_step_values_below());
        assert!(!layout.get_step_notes());
    }

    #[test]
    fn reconnect_now_on_this_computer_does_nothing() {
        let ui = crate::editor::test_support::test_ui_window();
        let backend: Arc<dyn Backend> =
            Arc::new(evanalyzer_app::backend::local::LocalBackend::default());
        let _timer = show_connection(&ui, move || Arc::clone(&backend), || {});

        ui.global::<ConnectionState>().invoke_reconnect_now();

        assert!(ui.global::<ConnectionState>().get_connected());
    }

    /// Without an event loop (the headless test platform has none) the GUI
    /// sets everything up, then reports the error instead of panicking.
    #[test]
    fn starting_the_frontend_without_an_event_loop_returns_instead_of_panicking() {
        use crate::helper::ui_thread::drain_ui_queue;
        crate::editor::test_support::ensure_slint_test_platform();
        crate::helper::ui_thread::fresh_test_queue();
        let owner = crate::editor::test_support::test_project_owner();
        let missing = std::env::temp_dir().join("evanalyzer-gui-no-such-project.evaproj");

        let frontend = Box::new(create().with_project(Some(missing)));
        assert!(frontend.project.is_some());
        frontend.start(owner);
        drain_ui_queue();
    }

    // -- settings dialog ----------------------------------------------------

    /// The settings list scrolls far enough to reach the last setting of the
    /// longest section - in a small window too. (Wrapped descriptions used
    /// to be measured too short, so the scroll range ended early.)
    #[test]
    fn settings_dialog_scrolls_to_its_last_setting() {
        use i_slint_backend_testing::ElementHandle;
        use slint::LogicalPosition;
        use slint::platform::{PointerEventButton, WindowEvent};

        for height in [720.0, 500.0] {
            let ui = crate::editor::test_support::test_ui_window();
            let window = ui.window();
            window.set_size(slint::LogicalSize::new(1280.0, height));
            ui.global::<GlobalAppState>()
                .set_active_dialog(DialogType::ProjectSettings);
            let rect = |label: &str| {
                let e = ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .unwrap_or_else(|| panic!("{label:?} not found (height {height})"));
                (e.absolute_position(), e.size())
            };

            // The settings list: the largest scroll area of the sheet (on
            // the right).
            let list = || {
                ElementHandle::find_by_element_type_name(&ui, "ScrollView")
                    .filter(|e| e.absolute_position().x > 1280.0 - 470.0)
                    .max_by(|a, b| a.size().height.total_cmp(&b.size().height))
                    .expect("the settings list")
            };
            let scroll_to_end = || {
                let (top, view) = (list().absolute_position(), list().size());
                let inside =
                    LogicalPosition::new(top.x + view.width / 2.0, top.y + view.height / 2.0);
                for _ in 0..20 {
                    window.dispatch_event(WindowEvent::PointerScrolled {
                        position: inside,
                        delta_x: 0.0,
                        delta_y: -300.0,
                    });
                }
            };

            // Scroll down to the Viewport section and open it.
            scroll_to_end();
            let (head, size) = rect("Viewport");
            let at = LogicalPosition::new(head.x + size.width / 2.0, head.y + size.height / 2.0);
            window.dispatch_event(WindowEvent::PointerPressed {
                position: at,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position: at,
                button: PointerEventButton::Left,
            });
            scroll_to_end();
            let (top, view) = (list().absolute_position(), list().size());

            let (button, button_size) = rect("Reset to defaults");
            assert!(
                button.y + button_size.height <= top.y + view.height,
                "window height {height}: the last setting ends at {}, the list at {}",
                button.y + button_size.height,
                top.y + view.height
            );
        }
    }

    // -- preview pill, shortcuts ---------------------------------------------

    /// What accessibility (and so a test) reads of the window: whether a
    /// text with exactly this wording is shown.
    fn shows(ui: &AppWindow, text: &str) -> bool {
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(ui, text)
            .next()
            .is_some()
    }

    /// A run waiting at a breakpoint isn't busy: the pill says so without a
    /// spinner or a count, ✕ still cancels, and after Continue the progress
    /// is back.
    #[test]
    fn the_preview_pill_says_when_the_run_is_paused() {
        use i_slint_backend_testing::ElementHandle;
        let ui = crate::editor::test_support::test_ui_window();
        ui.window().set_size(slint::LogicalSize::new(1600.0, 900.0));
        ui.global::<LayoutState>()
            .set_mode(WorkspaceMode::Pipelines);
        let run = ui.global::<PreviewRunState>();
        run.set_shown(true);
        run.set_total(4);
        run.set_processed(1);
        let cancelled = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = cancelled.clone();
        run.on_cancel(move || seen.set(seen.get() + 1));
        let debug = ui.global::<DebugState>();
        let busy = || ElementHandle::find_by_element_type_name(&ui, "InkBusy").count();
        const PAUSED: &str = "Paused at a breakpoint";
        const COUNT: &str = "1 / 4 · 25%";

        for (draft, whole_image, text) in [
            (false, false, "Generating preview…"),
            (true, false, "Previewing the draft…"),
            (false, true, "Previewing the whole image…"),
        ] {
            run.set_draft(draft);
            run.set_whole_image(whole_image);
            debug.set_paused(false);
            assert!(shows(&ui, text) && shows(&ui, COUNT), "{text}");
            assert!(!shows(&ui, PAUSED), "{text}");
            assert_eq!(busy(), 1, "{text}");

            debug.set_paused(true);
            assert!(shows(&ui, PAUSED), "{text}");
            assert!(!shows(&ui, text) && !shows(&ui, COUNT), "{text}");
            assert_eq!(busy(), 0, "{text}");
        }

        let pill = ElementHandle::find_by_accessible_label(&ui, "Preview")
            .find(|e| e.size().height == 32.0)
            .expect("the pill");
        let close = ElementHandle::find_by_accessible_label(&ui, "Close")
            .find(|e| {
                let (at, pill_at) = (e.absolute_position(), pill.absolute_position());
                at.x >= pill_at.x
                    && at.x < pill_at.x + pill.size().width
                    && at.y >= pill_at.y
                    && at.y < pill_at.y + pill.size().height
            })
            .expect("the pill's ✕");
        close.invoke_accessible_default_action();
        assert_eq!(cancelled.get(), 1);

        // An image opening or a finished preview comes before the pause.
        run.set_whole_image(false);
        run.set_done(true);
        assert!(shows(&ui, "Preview ready") && !shows(&ui, PAUSED));
        run.set_done(false);
        ui.global::<ViewportState>().set_opening(true);
        assert!(shows(&ui, "Opening image…") && !shows(&ui, PAUSED));
    }

    /// The code editor's list of keys (Ctrl+K) says what the line numbers
    /// do: click, Alt+click and right-click.
    #[test]
    fn the_code_editors_key_list_names_the_three_clicks_on_a_line_number() {
        use slint::platform::{Key, WindowEvent};
        let ui = crate::editor::test_support::test_ui_window();
        ui.window()
            .set_size(slint::LogicalSize::new(1600.0, 1000.0));
        ui.global::<LayoutState>()
            .set_mode(WorkspaceMode::Pipelines);
        ui.global::<CodeEditorState>().invoke_open(
            "Script".into(),
            "a = 1\n".into(),
            1,
            CodeEditorUse::PipelineScript,
        );
        // The editor takes the keyboard a moment after it opened.
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(100));
        for (pressed, text) in [
            (true, slint::SharedString::from(Key::Control)),
            (true, "k".into()),
            (false, "k".into()),
            (false, Key::Control.into()),
        ] {
            ui.window().dispatch_event(if pressed {
                WindowEvent::KeyPressed { text }
            } else {
                WindowEvent::KeyReleased { text }
            });
        }
        assert!(shows(&ui, "Keys of the code editor"), "the list is open");

        for (keys, does) in [
            ("Click", "Line number: stop after it, or remove its mark"),
            ("Alt+click", "Line number: show its image"),
            ("Right-click", "Line number: menu"),
        ] {
            assert!(shows(&ui, keys), "{keys}");
            assert!(shows(&ui, does), "{does}");
        }
    }

    /// The text of a `.slint` file without its comments.
    fn without_comments(source: &str) -> String {
        let mut out = String::new();
        let mut rest = source;
        while let Some(c) = rest.chars().next() {
            if c == '"' {
                // A text, up to its closing quote.
                let mut end = 1;
                while let Some(&b) = rest.as_bytes().get(end) {
                    end += if b == b'\\' { 2 } else { 1 };
                    if b == b'"' {
                        break;
                    }
                }
                let end = end.min(rest.len());
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            } else if rest.starts_with("//") {
                rest = rest.find('\n').map_or("", |i| &rest[i..]);
            } else if rest.starts_with("/*") {
                rest = rest.find("*/").map_or("", |i| &rest[i + 2..]);
            } else {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        out
    }

    /// The literal texts of `name: "…"` in a `.slint` source.
    fn literals(source: &str, name: &str) -> Vec<String> {
        let name = format!("{name}:");
        source
            .match_indices(&name)
            .filter(|(i, _)| {
                !source[..*i].ends_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_')
            })
            .filter_map(|(i, _)| {
                let text = source[i + name.len()..].trim_start().strip_prefix('"')?;
                Some(text[..text.find('"')?].to_string())
            })
            .collect()
    }

    /// Every key a menu or button shows is in the F1 help (in the code
    /// editor: in its own list of keys), so neither can go out of date
    /// alone.
    #[test]
    fn every_shortcut_shown_is_in_the_help() {
        fn slint_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    slint_files(&path, out);
                } else if path.extension().is_some_and(|e| e == "slint") {
                    out.push(path);
                }
            }
        }
        let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let read =
            |path: &std::path::Path| without_comments(&std::fs::read_to_string(path).unwrap());
        // "Ctrl O" is "Ctrl+O"; a range ("Alt+1 … Alt+6") stays one text.
        let plain = |combo: &str| combo.trim().replace(' ', "+");
        let listed = |path: &std::path::Path, name: &str| -> std::collections::HashSet<String> {
            literals(&read(path), name)
                .iter()
                .flat_map(|combos| combos.split(" / "))
                .map(plain)
                .collect()
        };
        let code_editor = ui.join("editor/code_editor_panel.slint");
        let help = listed(&ui.join("api/shortcuts.slint"), "combo");
        let editor_keys = listed(&code_editor, "keys");
        assert!(help.contains("Ctrl+O") && editor_keys.contains("Ctrl+F"));

        let mut files = Vec::new();
        slint_files(&ui, &mut files);
        let (mut found, mut missing) = (0, Vec::new());
        for file in files.iter().filter(|f| !f.ends_with("ink/gallery.slint")) {
            let known = if *file == code_editor {
                &editor_keys
            } else {
                &help
            };
            for shortcut in literals(&read(file), "shortcut") {
                // Mouse gestures are no keys.
                if shortcut.to_lowercase().ends_with("click") {
                    continue;
                }
                found += 1;
                if !known.contains(&plain(&shortcut)) {
                    let file = file.strip_prefix(&ui).unwrap().display();
                    missing.push(format!("{file}: {shortcut}"));
                }
            }
        }
        // The annotate tool bar's keys: `keys: ["W"]`.
        let tools = read(&ui.join("shell/annotate_bar.slint"));
        let mut tool_keys = 0;
        for rest in tools.split("keys: [\"").skip(1) {
            let key = &rest[..rest.find('"').unwrap()];
            tool_keys += 1;
            // "M/Escape"
            if !help.iter().any(|combo| combo.split('/').any(|k| k == key)) {
                missing.push(format!("annotate tool: {key}"));
            }
        }
        assert!(tool_keys > 5, "only {tool_keys} tool keys found");
        assert!(found > 15, "only {found} shortcuts found");
        assert!(missing.is_empty(), "not in the help: {missing:#?}");
    }
}

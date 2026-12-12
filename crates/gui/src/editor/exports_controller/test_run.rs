//! # test_run
//!
//! The test run of an export's internal script in the code editor (R14,
//! R33, R42): on the project's newest analysis, the export's entries
//! before the script run once into a temporary folder (its `--input`),
//! then the script as typed, into a temporary output. What it printed,
//! wrote and kept at the top level shows under the code. An edit that
//! passes the check reruns it after a pause in typing - only while a run
//! takes less than a second, else Ctrl+Enter. Local only: a remote
//! project's results are on the server. Closing the editor deletes the
//! temporary folder; nothing is kept between editor sessions.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{ExportsController, analysis_name, model, open_in_system};
use crate::helper::ui_thread;
use crate::{CodeTestVariable, ExportEditorState};
use evanalyzer_app::exports::internal_script::{self, Executed, Outcome};
use evanalyzer_app::exports::{naming, results_database};
use evanalyzer_cfg::settings::export_settings::ExportSettings;
use slint::{ComponentHandle, SharedString};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The pause in typing before an edit reruns the script.
const DEBOUNCE: Duration = Duration::from_millis(600);
/// A run this long or longer reruns only on Ctrl+Enter.
const SLOW: Duration = Duration::from_secs(1);

/// `ExportEditorState.test-state`.
const NOT_RUN: i32 = 0;
const RUNNING: i32 = 1;
const DONE: i32 = 2;
const FAILED: i32 = 3;
const STOPPED: i32 = 4;

/// One editor session's test runs.
#[derive(Default)]
pub(super) struct TestRun {
    /// Counted up by every run asked for: a wait or a run that is not the
    /// newest drops its result.
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
    /// The entries before the script ran into this folder, on this results
    /// database - once per session.
    input: Option<(PathBuf, PathBuf)>,
    /// Holds the input and the output; deleted when the editor closes.
    temp: Option<TempFolder>,
    out_dir: Option<PathBuf>,
    slow: bool,
}

impl TestRun {
    /// The session's temporary folder, if made yet.
    #[cfg(test)]
    pub(super) fn temp_folder(&self) -> Option<PathBuf> {
        self.temp.as_ref().map(|t| t.0.clone())
    }
}

/// How a test run ended, other than with the script run.
enum NotRun {
    Stopped,
    /// Nothing ran (no analysis yet, …): said in the status line.
    Cannot(String),
    Failed(String),
}

struct Ran {
    executed: Executed,
    took: Duration,
    analysis: String,
    files: Vec<String>,
}

impl ExportsController {
    pub(super) fn attach_test_run(self: &Arc<Self>, state: &ExportEditorState) {
        let this = self.clone();
        state.on_test_run(move |text, now| this.test_run(text.to_string(), now));
        let this = self.clone();
        state.on_test_stop(move || {
            if let Some(cancel) = &this.test.lock().expect("Poisoned").cancel {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        let this = self.clone();
        state.on_test_open_folder(move || {
            if let Some(dir) = &this.test.lock().expect("Poisoned").out_dir {
                open_in_system(dir);
            }
        });
        let this = self.clone();
        state.on_test_ended(move || this.test_ended());
    }

    /// The code changed and passes the check (`now`: Ctrl+Enter).
    fn test_run(self: &Arc<Self>, text: String, now: bool) {
        let generation = {
            let mut test = self.test.lock().expect("Poisoned");
            if !now && test.slow {
                return;
            }
            test.generation += 1;
            test.generation
        };
        if now {
            self.start_test(generation, text);
            return;
        }
        let this = self.clone();
        slint::Timer::single_shot(DEBOUNCE, move || {
            if this.test.lock().expect("Poisoned").generation == generation {
                this.start_test(generation, text);
            }
        });
    }

    fn start_test(self: &Arc<Self>, generation: u64, text: String) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ExportEditorState>();
        let cannot = |why: &str| {
            state.set_test_state(NOT_RUN);
            state.set_test_message(why.into());
        };
        if self.app_state.backend().is_remote() {
            return cannot(
                "A test run needs the results on this computer - this project's are on the server",
            );
        }
        let Some(project_dir) = self.project_dir() else {
            return cannot("Save the project first: a test run reads its newest analysis");
        };
        let (Some(id), Some(index)) = (self.selected(), self.entry()) else {
            return;
        };
        let Some(export) = self
            .app_state
            .get_project()
            .settings
            .exports
            .iter()
            .find(|e| e.id == id)
            .cloned()
        else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some(previous) = self
            .test
            .lock()
            .expect("Poisoned")
            .cancel
            .replace(cancel.clone())
        {
            previous.store(true, Ordering::Relaxed);
        }
        state.set_test_state(RUNNING);

        let this = self.clone();
        ui_thread::spawn(move || {
            let result = this.test_once(&project_dir, &export, index, &text, &cancel);
            ui_thread::invoke_from_event_loop(move || this.test_done(generation, result)).ok();
        });
    }

    /// The entries before the script (once), then the script.
    fn test_once(
        &self,
        project_dir: &Path,
        export: &ExportSettings,
        index: usize,
        code: &str,
        cancel: &AtomicBool,
    ) -> Result<Ran, NotRun> {
        let backend = self.app_state.backend();
        let database = results_database(backend.files(), project_dir, None).map_err(|_| {
            NotRun::Cannot("No analysis yet: run one, then test the script on its results".into())
        })?;
        let (temp, input) = {
            let mut test = self.test.lock().expect("Poisoned");
            if test.temp.is_none() {
                test.temp = Some(
                    TempFolder::new()
                        .map_err(|e| NotRun::Failed(format!("no temporary folder: {e}")))?,
                );
            }
            let temp = test.temp.as_ref().map(|t| t.0.clone());
            let input = test
                .input
                .as_ref()
                .filter(|(db, _)| *db == database)
                .map(|(_, dir)| dir.clone());
            (temp.unwrap_or_default(), input)
        };
        let input = match input {
            Some(input) => input,
            None => {
                let dir = temp.join("input");
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir)
                    .map_err(|e| NotRun::Failed(format!("no temporary folder: {e}")))?;
                let mut before = export.clone();
                before.entries.truncate(index);
                let input = if before.entries.is_empty() {
                    dir
                } else {
                    let report = self
                        .run_one_into(
                            project_dir,
                            &before,
                            &database,
                            Some(dir),
                            &[],
                            cancel,
                            |_, _| {},
                        )
                        .map_err(|e| NotRun::Failed(format!("the entries before it: {e}")))?;
                    if cancel.load(Ordering::Relaxed) {
                        return Err(NotRun::Stopped);
                    }
                    report.folder
                };
                self.test.lock().expect("Poisoned").input = Some((database.clone(), input.clone()));
                input
            }
        };
        let out_dir = temp.join("output");
        let _ = std::fs::remove_dir_all(&out_dir);
        self.test.lock().expect("Poisoned").out_dir = Some(out_dir.clone());
        let folder = naming::with_prefix(export, &naming::script_output_at(export, index));
        let started = Instant::now();
        let executed =
            internal_script::execute(project_dir, code, &folder, &input, &out_dir, cancel, true)
                .map_err(|e| NotRun::Failed(e.to_string()))?;
        let took = started.elapsed();
        Ok(Ran {
            executed,
            took,
            analysis: analysis_name(&database),
            files: files_below(&out_dir),
        })
    }

    fn test_done(&self, generation: u64, result: Result<Ran, NotRun>) {
        {
            let mut test = self.test.lock().expect("Poisoned");
            // A newer run is waiting or running: its result shows.
            if test.generation != generation {
                return;
            }
            if let Ok(ran) = &result {
                test.slow = ran.took >= SLOW;
            }
        }
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ExportEditorState>();
        let (code, message) = match result {
            Err(NotRun::Stopped) => (STOPPED, String::new()),
            Err(NotRun::Cannot(why)) => (NOT_RUN, why),
            Err(NotRun::Failed(why)) => (FAILED, why),
            Ok(ran) => {
                state.set_test_slow(ran.took >= SLOW);
                state.set_test_output(ran.executed.log.as_str().into());
                state.set_test_files(model(
                    ran.files.into_iter().map(SharedString::from).collect(),
                ));
                state.set_test_variables(model(
                    ran.executed
                        .variables
                        .into_iter()
                        .map(|v| CodeTestVariable {
                            name: v.name.into(),
                            type_name: v.type_name.into(),
                            value: v.value.into(),
                            detail: v.detail.into(),
                        })
                        .collect(),
                ));
                match ran.executed.outcome {
                    Outcome::Done => (
                        DONE,
                        format!("{:.1} s on “{}”", ran.took.as_secs_f64(), ran.analysis),
                    ),
                    Outcome::Cancelled => (STOPPED, String::new()),
                    Outcome::Failed(why) => (FAILED, why),
                }
            }
        };
        state.set_test_state(code);
        state.set_test_message(message.into());
    }

    /// The editor closed: the run stops, the temporary folder goes.
    fn test_ended(&self) {
        {
            let mut test = self.test.lock().expect("Poisoned");
            if let Some(cancel) = &test.cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            let generation = test.generation + 1;
            *test = TestRun {
                generation,
                ..TestRun::default()
            };
        }
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ExportEditorState>();
        state.set_test_state(NOT_RUN);
        state.set_test_message(SharedString::new());
        state.set_test_slow(false);
        state.set_test_output(SharedString::new());
        state.set_test_files(model(Vec::new()));
        state.set_test_variables(model(Vec::new()));
    }
}

/// A folder in the system's temporary folder, deleted when dropped.
struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> std::io::Result<Self> {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("evanalyzer-test-run-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every file below `dir`, relative to it with `/`, sorted.
fn files_below(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

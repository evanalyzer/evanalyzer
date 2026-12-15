//! # chart_script_save
//!
//! "Save chart…" of a Script chart: its figures as they are on screen, at
//! the size the code gives them, as PNG or SVG (several: numbered) - or
//! the code and its table as `chart.py` and `chart.csv` in a new folder,
//! with the project's files it reads, where an installed Python runs it
//! unchanged.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::chart_export::ExportRequest;
use super::chart_script::LARGE_TABLE;
use super::*;
use crate::file_browser::FileRequest;
use crate::helper::ui_thread;
use evanalyzer_app::charts::script::{
    self, CODE_FILE, ChartTable, Figure, ProjectFiles, TABLE_FILE,
};
use evanalyzer_app::files::FileSystem;
use evanalyzer_app::memory::return_freed_memory_to_os;
use evanalyzer_app::results::view_settings::ScriptView;
use std::path::Path;
use std::thread::JoinHandle;

/// A script and its data on their way into a folder.
pub(super) struct Saving {
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// The file of figure `index`: `chart.png`, `chart_2.png`, ...
fn figure_path(first: &Path, index: usize) -> PathBuf {
    if index == 0 {
        return first.to_path_buf();
    }
    let part = |part: Option<&std::ffi::OsStr>| {
        part.map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    first.with_file_name(format!(
        "{}_{}.{}",
        part(first.file_stem()),
        index + 1,
        part(first.extension())
    ))
}

/// Writes `figures`, the first to `path`; what was saved.
fn save_figures(
    files: &dyn FileSystem,
    path: &Path,
    figures: &[Figure],
    request: ExportRequest,
) -> Result<String, String> {
    let there = |path: &Path| files.stat(path).map_err(|e| e.to_string());
    // The dialog asked about the first file only: with a yes the others of
    // that chart are replaced too, else none that is there.
    if there(path)?.is_none() {
        for index in 1..figures.len() {
            let other = figure_path(path, index);
            if there(&other)?.is_some() {
                return Err(format!(
                    "{} is there already, choose another name",
                    file_name(&other)
                ));
            }
        }
    }
    for (index, figure) in figures.iter().enumerate() {
        let bytes = match request.format {
            1 => figure.svg.clone().into_bytes(),
            _ => script::figure_png(figure, request.dpi)?,
        };
        files
            .write_file(&figure_path(path, index), &bytes)
            .map_err(|e| e.to_string())?;
    }
    let first = file_name(path);
    Ok(match figures.len() {
        1 => first,
        2 => format!("{first} and {}", file_name(&figure_path(path, 1))),
        n => format!("{first} to {}", file_name(&figure_path(path, n - 1))),
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl ResultsStateController {
    /// Asks where to, then saves the Script chart shown.
    pub(super) fn save_script_chart(self: &Arc<Self>, request: ExportRequest) {
        if request.format == 2 {
            self.save_script_with_data();
            return;
        }
        let figures = self.script_figures();
        if figures.is_empty() {
            self.set_export_message("Not saved: the script has drawn no figure".into());
            return;
        }
        let (what, extension) = match request.format {
            1 => ("SVG picture", "svg"),
            _ => ("PNG picture", "png"),
        };
        let file_request = FileRequest::save_file("Save the chart")
            .filter(what, &[extension])
            .file_name(&format!("chart.{extension}"));
        let manager = self.clone();
        let browser = self._app_state.file_browser.clone();
        browser.open(file_request, move |path| {
            let Some(mut path) = path else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension(extension);
            }
            ui_thread::spawn(move || {
                let backend = manager._app_state.backend();
                let saved = save_figures(backend.files(), &path, &figures, request);
                manager.set_export_message(match saved {
                    Ok(names) => format!("Saved {names}"),
                    Err(error) => format!("Not saved: {error}"),
                });
            });
        });
    }

    /// The code and its table into a new folder: none that is there is
    /// written into.
    fn save_script_with_data(self: &Arc<Self>) {
        let view = self.script_view();
        let (own_files, all) = self.script_files(&view.code);
        let file_request = FileRequest::save_file("Save the script and its data in a new folder")
            .file_name("chart");
        let manager = self.clone();
        let browser = self._app_state.file_browser.clone();
        browser.open(file_request, move |folder| {
            let Some(folder) = folder else {
                return;
            };
            manager.set_export_message("Saving the script and its data…".into());
            let mut saving = manager.script.saving.lock().expect("Poisoned");
            let previous = saving.take();
            if let Some(previous) = &previous {
                previous.cancel.store(true, Ordering::Relaxed);
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let this = manager.clone();
            let thread = ui_thread::spawn(move || {
                // Two tables are never in memory at once.
                if let Some(previous) = previous {
                    previous.thread.join().ok();
                }
                let saved = this.write_script_folder(&folder, &view, &own_files, &stop);
                this.set_export_message(match saved {
                    Ok(()) => {
                        let what = match own_files.as_slice() {
                            [] => format!("{CODE_FILE} and {TABLE_FILE}"),
                            [one] => format!("{CODE_FILE}, {TABLE_FILE} and {one}"),
                            more => {
                                format!("{CODE_FILE}, {TABLE_FILE} and {} files", more.len())
                            }
                        };
                        let note = match all {
                            true => "",
                            // Which files it reads is known from a run.
                            false => " - without files only a finished run reads",
                        };
                        format!("Saved {what} in {}{note}", file_name(&folder))
                    }
                    Err(error) => format!("Not saved: {error}"),
                });
            });
            *saving = Some(Saving { cancel, thread });
        });
    }

    fn write_script_folder(
        &self,
        folder: &Path,
        view: &ScriptView,
        own_files: &[String],
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let results = self.result_generator.lock().expect("Poisoned").clone();
        let results = results.ok_or("no results are open")?;
        let grouping = self.current_grouping();
        let table = ChartTable::of(view);
        let csv = script::table_file(results.as_ref(), &table.data(&grouping), cancel)
            .map_err(|e| e.to_string())?;
        drop(results);
        let backend = self._app_state.backend();
        let files = backend.files();
        let written = files
            .write_file(&folder.join(TABLE_FILE), &csv)
            .map_err(|e| e.to_string());
        let large = csv.len() >= LARGE_TABLE;
        drop(csv);
        if large {
            return_freed_memory_to_os();
        }
        written?;
        let project = self.project_file();
        let own = ProjectFiles::of(backend.as_ref(), project.as_deref());
        for name in own_files {
            let bytes = own.read(name).map_err(|e| e.message)?;
            files
                .write_file(&folder.join(name), &bytes)
                .map_err(|e| e.to_string())?;
        }
        files
            .write_file(&folder.join(CODE_FILE), view.code.as_bytes())
            .map_err(|e| e.to_string())
    }

    /// The results close: reading them for a save ends first - it holds
    /// their file.
    pub(super) fn stop_script_save(&self) {
        let saving = self.script.saving.lock().expect("Poisoned").take();
        if let Some(saving) = saving {
            saving.cancel.store(true, Ordering::Relaxed);
            saving.thread.join().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::results_state_controller::tests::{Opened, opened};
    use crate::editor::test_support::choose_file;
    use crate::helper::ui_thread::drain_ui_queue;
    use crate::{ResultsChartKind2, ScriptChartState};

    const TWO_FIGURES: &str = "import matplotlib.pyplot as plt
plt.figure(figsize=(3, 2))
plt.figure(figsize=(4, 3))
plt.show()
";

    /// The Script chart with `code`, run.
    fn script_chart(code: &str) -> Opened {
        let o = opened();
        let s = o.state();
        s.invoke_view_new("charts".into());
        drain_ui_queue();
        s.invoke_chart_column_selected("area_px".into());
        let chart = o.ui.global::<ScriptChartState>();
        chart.invoke_shown_changed(true);
        s.set_chart_kind(ResultsChartKind2::Script);
        s.invoke_chart_kind_selected(ResultsChartKind2::Script);
        drain_ui_queue();
        chart.invoke_edited(code.into());
        chart.invoke_run(code.into(), true);
        drain_ui_queue();
        o
    }

    /// Saves as `name` in the test's folder; the message.
    fn save(o: &Opened, format: i32, name: &str) -> String {
        let s = o.state();
        s.set_chart_export_message("".into());
        s.set_chart_export_format(format);
        s.set_chart_export_dpi(150);
        s.invoke_chart_export_save();
        choose_file(&o.ui, &o._dir.path().join(name));
        drain_ui_queue();
        s.get_chart_export_message().into()
    }

    #[test]
    fn figures_are_saved_at_the_codes_size_and_numbered() {
        let o = script_chart(TWO_FIGURES);
        let at = |name: &str| o._dir.path().join(name);
        assert_eq!(save(&o, 0, "a"), "Saved a.png and a_2.png");
        let size = |name: &str| image_size(&std::fs::read(at(name)).unwrap());
        assert_eq!(size("a.png"), (450, 300), "3 x 2 inches at 150 dpi");
        assert_eq!(size("a_2.png"), (600, 450));

        assert_eq!(save(&o, 1, "b.svg"), "Saved b.svg and b_2.svg");
        assert!(
            std::fs::read_to_string(at("b_2.svg"))
                .unwrap()
                .starts_with("<")
        );

        // A file the dialog didn't ask about isn't replaced.
        std::fs::write(at("c_2.png"), "mine").unwrap();
        assert_eq!(
            save(&o, 0, "c.png"),
            "Not saved: c_2.png is there already, choose another name"
        );
        assert!(!at("c.png").exists());
        assert_eq!(std::fs::read(at("c_2.png")).unwrap(), b"mine");
    }

    /// Width and height in a PNG's header.
    fn image_size(png: &[u8]) -> (u32, u32) {
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (number(16), number(20))
    }

    #[test]
    fn without_a_figure_there_is_no_picture_to_save() {
        let o = script_chart("x = 1\n");
        o.state().set_chart_export_format(0);
        o.state().invoke_chart_export_save();
        drain_ui_queue();
        assert_eq!(
            o.state().get_chart_export_message(),
            "Not saved: the script has drawn no figure"
        );
    }

    /// The folder holds the code as it is and the table it reads - also of
    /// a script that draws nothing.
    #[test]
    fn the_script_is_saved_with_its_table() {
        let code = "import pandas as pd\nprint(len(pd.read_csv(\"chart.csv\")))\n";
        let o = script_chart(code);
        assert_eq!(save(&o, 2, "mine"), "Saved chart.py and chart.csv in mine");
        let folder = o._dir.path().join("mine");
        assert_eq!(
            std::fs::read_to_string(folder.join("chart.py")).unwrap(),
            code
        );
        let csv = std::fs::read_to_string(folder.join("chart.csv")).unwrap();
        assert!(csv.starts_with("image,class,area_px\n"), "{csv}");
        let rows = o.ui.global::<ScriptChartState>().get_output();
        assert_eq!((csv.lines().count() - 1).to_string(), rows.as_str());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
    }

    /// The project's files a script reads come along, in their folders.
    #[test]
    fn the_projects_files_are_saved_with_the_script() {
        let code = "import pandas as pd\nprint(pd.read_csv(\"data/layout.csv\")[\"n\"].sum())\n";
        let o = script_chart("x = 1\n");
        let dir = o._dir.path();
        std::fs::create_dir(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/layout.csv"), "n\n2\n3\n").unwrap();
        let mut project = o.controller._app_state.get_project_write();
        project.tmp_settings.current_project = Some(dir.join("p.evaproj"));
        drop(project);
        let chart = o.ui.global::<ScriptChartState>();
        chart.invoke_edited(code.into());
        // Not run yet: it isn't known what it reads.
        let message = save(&o, 2, "early");
        assert!(message.contains("only a finished run reads"), "{message}");

        chart.invoke_run(code.into(), true);
        drain_ui_queue();
        assert_eq!(chart.get_output(), "5", "{}", chart.get_message());
        assert_eq!(
            save(&o, 2, "mine"),
            "Saved chart.py, chart.csv and data/layout.csv in mine"
        );
        let copy = std::fs::read(dir.join("mine/data/layout.csv")).unwrap();
        assert_eq!(copy, b"n\n2\n3\n");
    }

    #[test]
    fn a_closed_analysis_has_no_data_to_save() {
        let o = script_chart("x = 1\n");
        o.controller.close_database();
        drain_ui_queue();
        assert_eq!(save(&o, 2, "gone"), "Not saved: no results are open");
        assert!(!o._dir.path().join("gone").exists());
    }
}

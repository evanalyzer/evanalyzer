//! # script
//!
//! A Script chart: the user's Python code draws the chosen data with pandas
//! and matplotlib, run by the app's own interpreter. The code reads its
//! table with `pd.read_csv("chart.csv")` - handed over directly, no file is
//! written - and shows its figures with `plt.show()`. Beside it, it reads
//! the files below the project folder ([`ProjectFiles`]) and reaches
//! nothing else: it writes no file, there is no network. The same code runs
//! in an installed Python beside the table saved as `chart.csv`.
//!
//! Works on any [`ResultsSource`]: from a server only the table comes, the
//! code runs here.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod project_files;

use super::export::plot_png;
use crate::exports::internal_script::{Outcome, add_to_log, modules, more_memory, options};
use crate::exports::jobs::TableExport;
use crate::exports::{
    script_chart_table, script_rows, script_table, script_table_csv, table_column_name,
};
use crate::results::view_settings::{ScriptRows, ScriptView};
use crate::results::{Column, Grouping, ResultsSource};
use evanalyzer_cfg::core_types::{InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::classification_settings::Class;
use evanalyzer_cfg::settings::export_settings::ExportSettings;
use evanalyzer_script::{
    ExcKind, FatalKind, FileKind, Host, NativeError, ScriptErrorKind, Table, compile,
};
use std::any::Any;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};

pub use evanalyzer_script::Figure;
pub use project_files::ProjectFiles;

/// The file name the code reads its table by.
pub const TABLE_FILE: &str = "chart.csv";
/// The file name the code is saved by, beside its table.
pub const CODE_FILE: &str = "chart.py";

/// The rows a [`TablePreview`] has at most.
const PREVIEW_ROWS: usize = 5;

/// The data a Script chart draws: the table an export with the same
/// settings writes.
pub struct ChartData<'a> {
    pub export: &'a ExportSettings,
    pub table: &'a TableExport,
    pub grouping: &'a Grouping,
    /// The table has the `object_id` column: different in every row, it
    /// takes the most memory.
    pub object_id: bool,
}

/// The table a Script chart's view asks for: the one an export of the view
/// writes.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartTable {
    export: ExportSettings,
    table: TableExport,
    object_id: bool,
}

impl ChartTable {
    pub fn of(view: &ScriptView) -> Self {
        Self {
            export: serde_json::from_value(serde_json::json!({ "id": 1, "name": "chart" }))
                .expect("an export with defaults"),
            table: script_chart_table(view),
            object_id: view.rows == ScriptRows::Object
                && view.columns.contains(&Column::ObjectId.as_key(&[])),
        }
    }

    pub fn data<'a>(&'a self, grouping: &'a Grouping) -> ChartData<'a> {
        ChartData {
            export: &self.export,
            table: &self.table,
            grouping,
            object_id: self.object_id,
        }
    }

    /// What loading it takes, if that is a lot ([`ASK_ABOVE`]) - asked
    /// before. Only a row per object can be.
    pub fn large(&self, results: &dyn ResultsSource) -> Result<Option<LargeTable>, InternalErrors> {
        if self.table.rows != script_rows(ScriptRows::Object) {
            return Ok(None);
        }
        let classes = self.table.classes.as_ref();
        let rows = results.count_objects(
            classes.map(|ids| ids.iter().copied().map(ObjectClass::Global).collect()),
        )?;
        Ok(self.needs(rows))
    }

    fn needs(&self, rows: u64) -> Option<LargeTable> {
        let values = self.table.columns.as_ref().map_or(0, Vec::len) as u64;
        let bytes = rows * (2 * TEXT_BYTES + values * 8 + u64::from(self.object_id) * ID_BYTES);
        let memory = bytes * MEMORY_PER_BYTE;
        (memory > ASK_ABOVE).then_some(LargeTable { rows, memory })
    }
}

/// A text of a row (image, class): its place in the column, the text once.
const TEXT_BYTES: u64 = 24;
/// An object id: a text of its own in every row.
const ID_BYTES: u64 = 80;
/// Loading a table and running an example on it, against the table itself
/// (measured with 5.5 million objects, BENCHMARK.md).
const MEMORY_PER_BYTE: u64 = 4;
/// Above this much RAM the user is asked: about 2 million objects with two
/// values, 1 to 2 s.
const ASK_ABOVE: u64 = 500 << 20;

/// A table that takes long and much memory to load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LargeTable {
    pub rows: u64,
    /// About what the run takes at most, in bytes.
    pub memory: u64,
}

/// What the value `column` is called in a table of `rows`.
pub fn column_name(column: &Column, rows: ScriptRows, classes: &[Class]) -> String {
    table_column_name(column, script_rows(rows), classes)
}

/// What a run of a Script chart gave - figures and output also of one that
/// failed later.
pub struct ChartRun {
    /// In the order shown.
    pub figures: Vec<Figure>,
    /// What it printed, and its warnings.
    pub log: String,
    pub outcome: Outcome,
    /// The line of the error, from 1.
    pub error_line: Option<u32>,
    /// What may help against the error.
    pub hint: Option<String>,
    /// The table the code read; `None`: it ended before.
    pub table: Option<TablePreview>,
    /// The files of the project folder it read, by their path below it.
    pub files: Vec<String>,
}

/// A table's first rows and its size.
#[derive(Debug, Clone, PartialEq)]
pub struct TablePreview {
    pub columns: Vec<String>,
    /// The first rows, a text per column (empty: no value).
    pub first_rows: Vec<Vec<String>>,
    pub rows: usize,
    /// About what the whole table takes in memory.
    pub bytes: usize,
}

/// Runs `code` on `data`. Takes as long as the code does: not on the
/// interface's thread; `cancel` ends it.
pub fn run(
    results: &dyn ResultsSource,
    code: &str,
    data: &ChartData,
    files: &ProjectFiles,
    cancel: &AtomicBool,
) -> ChartRun {
    let mut done = ChartRun {
        figures: Vec::new(),
        log: String::new(),
        outcome: Outcome::Done,
        error_line: None,
        hint: None,
        table: None,
        files: Vec::new(),
    };
    let modules = modules(vec![CODE_FILE.to_string()]);
    let program = match compile(code, &modules) {
        Ok(program) => program,
        Err(problems) => {
            done.error_line = problems.first().map(|problem| problem.span.line);
            let texts: Vec<String> = problems.iter().map(ToString::to_string).collect();
            done.outcome = Outcome::Failed(texts.join("\n"));
            return done;
        }
    };
    let mut host = ChartHost {
        results,
        data,
        files,
        cancel,
        run: &mut done,
        no_downcast: (),
    };
    let result = program.run(&mut host, &modules, &options());
    match result {
        Ok(()) => {}
        // `sys.exit()` ends it as in Python: fine.
        Err(e) if e.kind == ScriptErrorKind::Fatal(FatalKind::Exit(0)) => {}
        Err(_) if cancel.load(Ordering::Relaxed) => done.outcome = Outcome::Cancelled,
        Err(e) => {
            done.error_line = Some(e.line);
            if e.kind == ScriptErrorKind::Exception(ExcKind::KeyError)
                && let Some(table) = &done.table
            {
                done.hint = column_hint(&e.message, &table.columns);
            }
            if e.kind == ScriptErrorKind::Exception(ExcKind::FileNotFoundError)
                && let Some(folder) = files.folder()
            {
                done.hint = Some(format!(
                    "A file's path starts at the project folder, {}.",
                    folder.display()
                ));
            }
            done.outcome = Outcome::Failed(e.to_string());
        }
    }
    done
}

/// The table `data` asks for as the file [`TABLE_FILE`]: the code gets the
/// same from it in an installed Python.
pub fn table_file(
    results: &dyn ResultsSource,
    data: &ChartData,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, InternalErrors> {
    script_table_csv(
        results,
        data.export,
        data.table,
        data.grouping,
        data.object_id,
        cancel,
    )
}

/// `figure` as a PNG at `dpi`, as `savefig` writes it.
pub fn figure_png(figure: &Figure, dpi: f64) -> Result<Vec<u8>, String> {
    let pixels = |points: f64| (points / 72.0 * dpi).round().max(1.0) as u32;
    plot_png(
        &figure.svg,
        pixels(figure.width),
        pixels(figure.height),
        dpi,
    )
}

/// What a `KeyError` about a column the table doesn't have may be about:
/// the script was written for another kind of row (`area_px` is
/// `area_px_avg` per image), or the column isn't chosen.
fn column_hint(message: &str, columns: &[String]) -> Option<String> {
    // The names in the message: 'area_px' or ['a', 'b'] not in index.
    let wanted = message
        .split('\'')
        .skip(1)
        .step_by(2)
        .find(|name| !columns.iter().any(|column| column == name))?;
    if wanted == "object_id" {
        return Some("The table has object_id only if “Object ID” is ticked.".into());
    }
    let longer = |long: &str, short: &str| {
        !short.is_empty()
            && long
                .strip_prefix(short)
                .is_some_and(|rest| rest.starts_with(['_', '.']))
    };
    let related: Vec<&str> = columns
        .iter()
        .map(String::as_str)
        .filter(|column| longer(column, wanted) || longer(wanted, column))
        .collect();
    Some(match related.as_slice() {
        [] => format!("The table has the columns {}.", columns.join(", ")),
        [one] => format!("In this table the column is called {one}."),
        several => format!("This table has {}.", several.join(", ")),
    })
}

/// What the code may reach: its table, the project's files and the screen.
struct ChartHost<'a> {
    results: &'a dyn ResultsSource,
    data: &'a ChartData<'a>,
    files: &'a ProjectFiles<'a>,
    cancel: &'a AtomicBool,
    run: &'a mut ChartRun,
    /// What `as_any_mut` hands out (as `ExportHost`'s).
    no_downcast: (),
}

impl ChartHost<'_> {
    fn was_read(&mut self, path: &str) {
        if let Some(name) = self.files.name(path)
            && !self.run.files.contains(&name)
        {
            self.run.files.push(name);
        }
    }
}

/// Whether `path` is the chart's table.
fn is_table(path: &str) -> bool {
    path.strip_prefix("./").unwrap_or(path) == TABLE_FILE
}

fn no_saving() -> NativeError {
    NativeError::new(
        ExcKind::PermissionError,
        "a chart's script saves no files: show the figure with plt.show(), \
         “Save chart…” writes it to a file",
    )
}

impl Host for ChartHost<'_> {
    fn print(&mut self, text: &str, _line: u32) {
        add_to_log(&mut self.run.log, text);
    }

    fn warn(&mut self, text: &str, line: u32) {
        let text = format!("line {line}: UserWarning: {text}\n");
        add_to_log(&mut self.run.log, &text);
    }

    fn more_memory(&mut self, created: usize) -> Option<usize> {
        more_memory(created)
    }

    fn cancelled(&mut self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn table(&mut self, path: &str) -> Option<Result<Table, NativeError>> {
        if !is_table(path) {
            return None;
        }
        let ChartData {
            export,
            table,
            grouping,
            object_id,
        } = *self.data;
        let made = script_table(
            self.results,
            export,
            table,
            grouping,
            object_id,
            self.cancel,
        );
        Some(match made {
            Ok(table) => {
                self.run.table = Some(TablePreview {
                    columns: table.names().to_vec(),
                    first_rows: table.first_rows(PREVIEW_ROWS),
                    rows: table.rows(),
                    bytes: table.bytes(),
                });
                Ok(table)
            }
            // Cancelled: the run ends as that.
            Err(e @ InternalErrors::Cancelled) => Err(NativeError::runtime_error(e.to_string())),
            Err(e) => Err(NativeError::runtime_error(format!(
                "the chart's data could not be read: {e}"
            ))),
        })
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        if is_table(path) {
            return Err(NativeError::new(
                ExcKind::PermissionError,
                format!("read the chart's data with pd.read_csv(\"{TABLE_FILE}\")"),
            ));
        }
        let bytes = self.files.read(path)?;
        self.was_read(path);
        Ok(bytes)
    }

    fn open_file<'b>(&'b mut self, path: &str) -> Result<Box<dyn Read + 'b>, NativeError> {
        let file = self.files.open(path)?;
        self.was_read(path);
        Ok(file)
    }

    fn list_dir(&mut self, path: &str) -> Result<Vec<String>, NativeError> {
        self.files.list(path)
    }

    fn file_kind(&mut self, path: &str) -> Option<FileKind> {
        if is_table(path) {
            return Some(FileKind::File);
        }
        self.files.kind(path)
    }

    fn write_file(&mut self, _path: &str, _data: &[u8]) -> Result<(), NativeError> {
        Err(no_saving())
    }

    fn render_png(&mut self, _: &str, _: u32, _: u32, _: f64) -> Result<Vec<u8>, NativeError> {
        Err(no_saving())
    }

    fn make_dir(&mut self, _path: &str) -> Result<(), NativeError> {
        Err(no_saving())
    }

    fn shows_figures(&self) -> bool {
        true
    }

    fn show_figure(&mut self, figure: Figure) {
        self.run.figures.push(figure);
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.no_downcast
    }
}

/// A ready script to start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Example {
    Histogram,
    Scatter,
    BoxPlot,
}

impl Example {
    pub const ALL: [Example; 3] = [Example::Histogram, Example::Scatter, Example::BoxPlot];

    pub fn title(self) -> &'static str {
        match self {
            Example::Histogram => "Histogram",
            Example::Scatter => "Scatter",
            Example::BoxPlot => "Box plot",
        }
    }

    /// The code for a table with the value columns `values`, every class of
    /// it in the figure. `None`: the table has too few values for it.
    pub fn code(self, values: &[&str]) -> Option<String> {
        let first = values.first()?;
        let text = |name: &str| format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""));
        Some(match self {
            Example::Histogram => {
                include_str!("script/histogram.py").replace("\"area_px\"", &text(first))
            }
            Example::BoxPlot => {
                include_str!("script/boxplot.py").replace("\"area_px\"", &text(first))
            }
            Example::Scatter => include_str!("script/scatter.py")
                .replace("x = \"area_px\"", &format!("x = {}", text(first)))
                .replace(
                    "y = \"circularity\"",
                    &format!("y = {}", text(values.get(1)?)),
                ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::jobs::{Job, jobs_of};
    use crate::files::LocalFileSystem;
    use crate::results::local::LocalResults;
    use crate::results::local::test_support::{ObjectSpec, seed_db};
    use evanalyzer_cfg::settings::export_settings::ExportEntry;
    use std::path::Path;

    /// Runs `code` on a table with a row per `rows` ("OBJECTS", "IMAGES").
    fn run_on(code: &str, rows: &str, cancelled: bool) -> ChartRun {
        run_beside(None, code, rows, cancelled)
    }

    /// [`run_on`] in the project saved as `project`.
    fn run_beside(project: Option<&Path>, code: &str, rows: &str, cancelled: bool) -> ChartRun {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.evadb");
        seed_db(
            &path,
            &[
                ObjectSpec::new("a.tif", "Nucleus", 1, 100),
                ObjectSpec::new("a.tif", "Nucleus", 1, 150),
                ObjectSpec::new("b.tif", "Spot", 2, 7),
            ],
        );
        let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
        let export: ExportSettings = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "chart", "entries": [{ "kind": "DATA", "outputs": [rows],
                "columns": ["area_px", "circularity"] }]
        }))
        .unwrap();
        let ExportEntry::Data(data) = &export.entries[0] else {
            unreachable!()
        };
        let Some((_, Job::Table(table))) = jobs_of(data).into_iter().next() else {
            unreachable!()
        };
        let data = ChartData {
            export: &export,
            table: &table,
            grouping: &Default::default(),
            object_id: false,
        };
        let files = ProjectFiles::beside(project);
        run(&results, code, &data, &files, &AtomicBool::new(cancelled))
    }

    fn failed(run: &ChartRun) -> &str {
        match &run.outcome {
            Outcome::Failed(why) => why,
            other => panic!("{other:?}, log {}", run.log),
        }
    }

    /// Every example draws a figure - and is the script the conformance
    /// suite compares with real matplotlib.
    #[test]
    fn every_example_draws_and_is_compared_with_matplotlib() {
        let conformance = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../script/tests/conformance_matplotlib");
        for (example, file) in
            Example::ALL
                .into_iter()
                .zip(["chart_histogram", "chart_scatter", "chart_boxplot"])
        {
            let code = example.code(&["area_px", "circularity"]).unwrap();
            let compared = std::fs::read_to_string(conformance.join(format!("{file}.py"))).unwrap();
            let compared: Vec<&str> = compared
                .lines()
                .filter(|line| !line.contains("figdump"))
                .collect();
            assert_eq!(code.lines().collect::<Vec<_>>(), compared, "{file}");
            assert!(conformance.join(format!("{file}.out")).is_file());

            let done = run_on(&code, "OBJECTS", false);
            assert_eq!(done.outcome, Outcome::Done, "{file}: {}", done.log);
            assert_eq!(done.figures.len(), 1, "{file}");
            assert!(done.figures[0].svg.contains("area_px"));
            let table = done.table.unwrap();
            assert_eq!(table.columns, ["image", "class", "area_px", "circularity"]);
            assert_eq!((table.rows, table.first_rows.len()), (3, 3));
            assert_eq!(table.first_rows[0][..3], ["a.tif", "Nucleus", "100"]);

            let code = example.code(&["area_px_avg", "circularity_avg"]).unwrap();
            let done = run_on(&code, "IMAGES", false);
            assert_eq!(done.outcome, Outcome::Done, "{file}: {}", done.log);
        }
        assert_eq!(Example::Scatter.code(&["area_px"]), None);
        assert_eq!(Example::Histogram.code(&[]), None);
    }

    fn view(value: serde_json::Value) -> ScriptView {
        serde_json::from_value(value).unwrap()
    }

    /// The columns a view's table has, with the names the panel shows.
    #[test]
    fn a_views_table_has_the_columns_the_panel_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.evadb");
        seed_db(
            &path,
            &[
                ObjectSpec::new("a.tif", "Nucleus", 1, 100),
                ObjectSpec::new("b.tif", "Spot", 2, 7),
            ],
        );
        let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
        let columns = |view: &ScriptView| {
            let table = ChartTable::of(view);
            assert_eq!(table.large(&results).unwrap(), None);
            let run = run(
                &results,
                "import pandas as pd\npd.read_csv('chart.csv')\n",
                &table.data(&Grouping::default()),
                &ProjectFiles::beside(None),
                &AtomicBool::new(false),
            );
            let table = run.table.expect("the table was read");
            (table.columns, table.rows)
        };
        let named = |column, rows| column_name(&column, rows, &[]);

        let chosen = view(serde_json::json!({ "columns": ["area_nm2", "area_px"] }));
        assert_eq!(
            columns(&chosen),
            (
                vec![
                    "image".to_string(),
                    "class".into(),
                    named(Column::AreaSizePx, ScriptRows::Object),
                    named(Column::AreaSizeNm, ScriptRows::Object),
                ],
                2
            )
        );
        assert_eq!(named(Column::AreaSizeNm, ScriptRows::Object), "area_um2");

        let chosen =
            view(serde_json::json!({ "columns": ["object_id", "area_px"], "classes": [1] }));
        assert_eq!(
            columns(&chosen),
            (
                ["image", "class", "object_id", "area_px"]
                    .map(String::from)
                    .to_vec(),
                1
            )
        );

        for rows in [ScriptRows::Image, ScriptRows::Group, ScriptRows::Folder] {
            let chosen = ScriptView {
                rows,
                columns: vec!["area_px".into(), "object_id".into()],
                ..ScriptView::default()
            };
            let (names, _) = columns(&chosen);
            assert!(!names.contains(&"object_id".to_string()), "{names:?}");
            for column in [Column::Count, Column::AreaSizePx] {
                assert!(names.contains(&named(column, rows)), "{rows:?}: {names:?}");
            }
        }
        // No class ticked: an empty table, not all classes.
        assert_eq!(columns(&view(serde_json::json!({ "classes": [] }))).1, 0);
    }

    #[test]
    fn a_large_table_is_asked_about_only_with_a_row_per_object() {
        let objects = ChartTable::of(&view(serde_json::json!({ "columns": ["area_px"] })));
        let images = ChartTable::of(&view(
            serde_json::json!({ "columns": ["area_px"], "rows": "image" }),
        ));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.evadb");
        seed_db(&path, &[ObjectSpec::new("a.tif", "Nucleus", 1, 100)]);
        let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
        assert_eq!(objects.large(&results).unwrap(), None);
        assert_eq!(images.large(&results).unwrap(), None);
        assert_eq!(results.count_objects(None).unwrap(), 1);
        assert_eq!(
            results
                .count_objects(Some(vec![ObjectClass::Global(2)]))
                .unwrap(),
            0
        );
        assert_eq!(results.count_objects(Some(Vec::new())).unwrap(), 0);
        // 5.5 million objects with two values: measured 1.7 GB.
        let two = ChartTable::of(&view(
            serde_json::json!({ "columns": ["area_px", "circularity"] }),
        ));
        let large = two.needs(5_500_000).unwrap();
        assert!((1_300_000_000..1_900_000_000).contains(&large.memory));
        assert_eq!(two.needs(1_000_000), None);
    }

    #[test]
    fn an_error_keeps_what_was_shown_and_says_what_the_column_is_called() {
        let done = run_on(
            "import matplotlib.pyplot as plt\nimport pandas as pd\n\
             df = pd.read_csv(\"chart.csv\")\nprint(len(df))\n\
             plt.plot([1, 2])\nplt.show()\nprint(df[\"area_px\"])\n",
            "IMAGES",
            false,
        );
        assert_eq!(failed(&done), "line 7: KeyError: 'area_px'");
        assert_eq!(done.error_line, Some(7));
        assert_eq!(
            done.hint.as_deref(),
            Some("In this table the column is called area_px_avg.")
        );
        assert_eq!(done.figures.len(), 1);
        assert_eq!(done.log, "2\n");

        let columns = ["image", "area_px"].map(String::from);
        assert_eq!(
            column_hint("\"['area_px', 'volume'] not in index\"", &columns).as_deref(),
            Some("The table has the columns image, area_px.")
        );
        assert_eq!(
            column_hint("'area_px_avg'", &columns).as_deref(),
            Some("In this table the column is called area_px.")
        );
        assert!(
            column_hint("'object_id'", &columns)
                .unwrap()
                .contains("ticked")
        );
        // A key of something else: nothing to say.
        assert_eq!(column_hint("5", &columns), None);
    }

    #[test]
    fn a_problem_found_before_the_run_has_its_line() {
        let done = run_on("x = 1\nprnt(x)\n", "OBJECTS", false);
        assert!(failed(&done).contains("did you mean 'print'"));
        assert_eq!(done.error_line, Some(2));
        assert!(done.table.is_none());
    }

    #[test]
    fn the_script_reads_the_projects_files_beside_its_table() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("p.evaproj");
        std::fs::create_dir(dir.path().join("data")).unwrap();
        std::fs::write(
            dir.path().join("data/layout.csv"),
            "image,treatment\na.tif,control\nb.tif,drug\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("note.txt"), "hello").unwrap();
        // The project's own chart.csv is not the chart's table.
        std::fs::write(dir.path().join("chart.csv"), "x\n").unwrap();
        let done = run_beside(
            Some(&project),
            "import pandas as pd\nfrom pathlib import Path\n\
             df = pd.read_csv('chart.csv')\n\
             for path in sorted(Path('data').glob('*.csv')):\n    \
                 df = df.merge(pd.read_csv(path), on='image')\n\
             pd.read_csv('./data/layout.csv')\n\
             print(df.groupby('treatment')['area_px'].sum().to_dict())\n\
             print(Path('note.txt').read_text(), Path('no.txt').exists())\n\
             pd.read_csv('no.csv')\n",
            "OBJECTS",
            false,
        );
        assert!(
            failed(&done).contains("FileNotFoundError"),
            "{}",
            failed(&done)
        );
        assert_eq!(done.log, "{'control': 250, 'drug': 7}\nhello False\n");
        assert_eq!(done.files, ["data/layout.csv", "note.txt"]);
        let hint = done.hint.unwrap();
        assert!(hint.contains(dir.path().to_str().unwrap()), "{hint}");
    }

    #[test]
    fn the_script_reaches_nothing_else_and_writes_nothing() {
        let import = "import matplotlib.pyplot as plt\nimport pandas as pd\n";
        for (code, want) in [
            ("pd.read_csv('/etc/passwd')", "save the project first"),
            (
                "from pathlib import Path\nPath('chart.csv').read_text()",
                "pd.read_csv",
            ),
            ("plt.savefig('a.png')", "Save chart"),
            ("plt.savefig('a.svg')", "Save chart"),
            ("pd.DataFrame({'a': [1]}).to_csv('a.csv')", "Save chart"),
        ] {
            let done = run_on(&format!("{import}{code}\n"), "OBJECTS", false);
            assert!(failed(&done).contains(want), "{code}: {}", failed(&done));
        }
    }

    #[test]
    fn a_stopped_run_is_cancelled() {
        let code = "import pandas as pd\npd.read_csv('chart.csv')\n";
        assert_eq!(run_on(code, "OBJECTS", true).outcome, Outcome::Cancelled);
        let code = "while True:\n    pass\n";
        assert_eq!(run_on(code, "OBJECTS", true).outcome, Outcome::Cancelled);
    }

    /// A warning goes to the log with its line; making a folder is
    /// refused like saving; the table is a file to `os.path`.
    #[test]
    fn a_chart_script_warns_sees_its_table_and_makes_no_folders() {
        let run = run_on(
            "import warnings\nimport os\nwarnings.warn('few rows')\nprint(os.path.isfile('chart.csv'))",
            "OBJECTS",
            false,
        );
        assert_eq!(run.outcome, Outcome::Done, "{}", run.log);
        assert!(
            run.log.contains("line 3: UserWarning: few rows"),
            "{}",
            run.log
        );
        assert!(run.log.contains("True"), "{}", run.log);
        let run = run_on("import os\nos.makedirs('out')", "OBJECTS", false);
        assert!(failed(&run).contains("saves no files"), "{}", failed(&run));
    }

    /// Several columns like the one asked for: all of them named.
    #[test]
    fn a_hint_names_every_related_column() {
        let columns = vec![
            "area_px_avg".to_string(),
            "area_px_max".to_string(),
            "circularity_avg".to_string(),
        ];
        assert_eq!(
            column_hint("KeyError: 'area_px'", &columns).unwrap(),
            "This table has area_px_avg, area_px_max."
        );
        assert_eq!(
            column_hint("KeyError: 'circularity'", &columns).unwrap(),
            "In this table the column is called circularity_avg."
        );
        assert_eq!(
            column_hint("KeyError: 'perimeter'", &columns).unwrap(),
            "The table has the columns area_px_avg, area_px_max, circularity_avg."
        );
        assert_eq!(column_hint("KeyError: 'area_px_avg'", &columns), None);
    }
}

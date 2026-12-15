//! # chart_script
//!
//! Results › Charts › Script: the chart the user's Python code draws on
//! the table chosen with the checkboxes (`docs/script_chart_plan.md`). The
//! view holds the choice and the code; a run in the background reads the
//! table, draws, and frees it. Only the chart on screen runs, a newer run
//! replaces the one before, and typing starts it after a pause - unless it
//! took a second or more, then Ctrl+Enter does. A table that needs much
//! memory is asked about first. On a server's results the table comes from
//! there, as do the project's own files; the code always runs here.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::chart_script_save::Saving;
use super::coloc::{SectionUi, adapt_column, is_coloc_column, model_of};
use super::*;
use crate::editor::code_editor_controller::code_signature;
use crate::editor::column_picker::{self, ColocSettings, PickerSource};
use crate::helper::ui_thread;
use crate::{CodeTemplate, ScriptChartState, ScriptFigure, ScriptTableColumn};
use evanalyzer_app::charts::export::plot_pixels;
use evanalyzer_app::charts::script::{
    self, ChartRun, ChartTable, Example, ProjectFiles, TablePreview,
};
use evanalyzer_app::exports::internal_script::Outcome;
use evanalyzer_app::memory::{format_binary_bytes, return_freed_memory_to_os};
use evanalyzer_app::results::view_settings::{CodePlace, ScriptRows, ScriptView};
use slint::{Rgba8Pixel, SharedPixelBuffer, SharedString};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The pause in typing before the code runs.
const DEBOUNCE: Duration = Duration::from_millis(600);
/// A run this long or longer reruns only on Ctrl+Enter.
const SLOW: Duration = Duration::from_secs(1);
/// The pause while the chart area is resized before the figures are drawn
/// at their new size.
const RESIZE_PAUSE: Duration = Duration::from_millis(150);
/// A figure's points as pixels: matplotlib's 100 dpi.
const PIXELS_PER_POINT: f64 = 100.0 / 72.0;
/// A figure isn't drawn larger than this on a side.
const MAX_SIDE: f64 = 8192.0;
/// After a table of this size its memory goes back to the system.
pub(super) const LARGE_TABLE: usize = 32 << 20;

/// `ScriptChartState.run-state`.
const NOT_RUN: i32 = 0;
const RUNNING: i32 = 1;
const DONE: i32 = 2;
const FAILED: i32 = 3;
const STOPPED: i32 = 4;

/// The Script chart of the view shown.
#[derive(Default)]
pub(super) struct ScriptChart {
    /// The data chosen and the code - also what this analysis lacks.
    pub view: Arc<Mutex<ScriptView>>,
    /// The chart is on screen.
    shown: AtomicBool,
    /// Counted up by every edit: only the last one's pause runs the code.
    edits: AtomicU64,
    run: Arc<Mutex<Run>>,
    /// The script with its data being saved.
    pub saving: Mutex<Option<Saving>>,
}

/// The runs and what the last one drew.
#[derive(Default)]
struct Run {
    /// Counted up by every run and whenever its result isn't wanted
    /// anymore: an older one's is dropped.
    generation: u64,
    /// The run going on.
    cancel: Option<Arc<AtomicBool>>,
    /// The newest run; it ends the one before it first.
    thread: Option<JoinHandle<()>>,
    /// The code of the last run, without comments and spacing.
    code: String,
    slow: bool,
    /// The files of the project folder it read.
    files: Vec<String>,
    /// It ran to its end, so `files` are all it reads.
    finished: bool,
    /// The large table the user said yes to.
    allowed: Option<ChartTable>,
    figures: Arc<Vec<script::Figure>>,
    room: Room,
    /// Counted up by every drawing of the figures at a new size.
    drawn: u64,
}

/// The room for a figure (Slint's pixels) and the screen's pixels per one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Room {
    width: f64,
    height: f64,
    scale: f64,
}

/// A figure drawn for the screen: its pixels and its own size (Slint's
/// pixels), which the view makes smaller to fit.
struct Drawn {
    pixels: SharedPixelBuffer<Rgba8Pixel>,
    width: f32,
    height: f32,
}

impl Run {
    /// Ends the run going on; its result isn't shown.
    fn drop_current(&mut self) -> bool {
        self.generation += 1;
        match self.cancel.take() {
            Some(cancel) => {
                cancel.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }
}

impl Room {
    /// The pixels `figure` is drawn with, and its own size.
    fn pixels_of(&self, figure: &script::Figure) -> ((u32, u32), (f64, f64)) {
        let width = (figure.width * PIXELS_PER_POINT).max(1.0);
        let height = (figure.height * PIXELS_PER_POINT).max(1.0);
        let fit = if self.width > 0.0 && self.height > 0.0 {
            (self.width / width).min(self.height / height).min(1.0)
        } else {
            1.0
        };
        let scale = fit * if self.scale > 0.0 { self.scale } else { 1.0 };
        let side = |length: f64| (length * scale).round().clamp(1.0, MAX_SIDE) as u32;
        ((side(width), side(height)), (width, height))
    }

    fn draw(&self, figures: &[script::Figure]) -> Vec<Drawn> {
        figures
            .iter()
            .filter_map(|figure| {
                let ((w, h), (width, height)) = self.pixels_of(figure);
                let pixels = plot_pixels(&figure.svg, w, h)
                    .inspect_err(|err| warn!("The script's figure can't be drawn: {err}"))
                    .ok()?;
                Some(Drawn {
                    pixels: SharedPixelBuffer::clone_from_slice(&pixels, w, h),
                    width: width as f32,
                    height: height as f32,
                })
            })
            .collect()
    }
}

fn figures_to_slint(drawn: Vec<Drawn>) -> ModelRc<ScriptFigure> {
    model_of(
        drawn
            .into_iter()
            .map(|figure| ScriptFigure {
                picture: slint::Image::from_rgba8_premultiplied(figure.pixels),
                width: figure.width,
                height: figure.height,
            })
            .collect(),
    )
}

fn table_to_slint(table: &TablePreview) -> ModelRc<ScriptTableColumn> {
    model_of(
        table
            .columns
            .iter()
            .enumerate()
            .map(|(i, name)| ScriptTableColumn {
                name: name.as_str().into(),
                cells: model_of(
                    table
                        .first_rows
                        .iter()
                        .map(|row| row.get(i).map_or("", String::as_str).into())
                        .collect(),
                ),
            })
            .collect(),
    )
}

fn counted(n: usize, one: &str, several: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { several })
}

/// "2 values · all classes · a row per object".
fn summary(view: &ScriptView) -> String {
    let classes = match &view.classes {
        None => "all classes".to_string(),
        Some(ids) if ids.is_empty() => "no class".to_string(),
        Some(ids) => counted(ids.len(), "class", "classes"),
    };
    let rows = match view.rows {
        ScriptRows::Object => "object",
        ScriptRows::Image => "image",
        ScriptRows::Group => "group",
        ScriptRows::Folder => "folder",
    };
    format!(
        "{} · {classes} · a row per {rows}",
        counted(view.columns.len(), "value", "values")
    )
}

/// The `index`th of `all` (the first if there is no such).
fn nth<T: Copy>(all: &[T], index: i32) -> T {
    usize::try_from(index)
        .ok()
        .and_then(|i| all.get(i))
        .copied()
        .unwrap_or(all[0])
}

fn index_of<T: PartialEq>(all: &[T], value: &T) -> i32 {
    all.iter().position(|v| v == value).unwrap_or(0) as i32
}

/// Whether a Script chart offers `column` as a value of its table's `rows`:
/// what a chart can draw, and the object's id with a row per object.
fn offered(column: &Column, rows: ScriptRows) -> bool {
    is_chartable_column(column) || (rows == ScriptRows::Object && *column == Column::ObjectId)
}

/// `view`'s coloc columns as `settings` count them now; whether there were
/// any.
pub(super) fn adapt_coloc(
    view: &mut ScriptView,
    settings: &ColocSettings,
    classes: &[Class],
) -> bool {
    let mut changed = false;
    let mut columns: Vec<String> = Vec::with_capacity(view.columns.len());
    for key in std::mem::take(&mut view.columns) {
        let adapted = match Column::from_key(&key, classes) {
            Some(column) if is_coloc_column(&column) => {
                changed = true;
                adapt_column(&column, settings).map(|column| column.as_key(classes))
            }
            _ => Some(key),
        };
        columns.extend(adapted.filter(|key| !columns.contains(key)));
    }
    view.columns = columns;
    changed
}

impl ResultsStateController {
    pub(super) fn script_view(&self) -> ScriptView {
        self.script.view.lock().expect("Poisoned").clone()
    }

    /// The figures on screen.
    pub(super) fn script_figures(&self) -> Arc<Vec<script::Figure>> {
        self.script.run.lock().expect("Poisoned").figures.clone()
    }

    /// The files of the project folder `code` reads, as far as it ran, and
    /// whether that was to its end.
    pub(super) fn script_files(&self, code: &str) -> (Vec<String>, bool) {
        let run = self.script.run.lock().expect("Poisoned");
        match run.code == code_signature(code) {
            true => (run.files.clone(), run.finished),
            false => (Vec::new(), false),
        }
    }

    /// The project's file (`None`: not saved yet).
    pub(super) fn project_file(&self) -> Option<PathBuf> {
        let project = self._app_state.get_project();
        project.tmp_settings.current_project.clone()
    }

    /// The columns ticked that this analysis has.
    pub(super) fn script_columns(&self) -> Vec<Column> {
        let classes = self.classes.lock().expect("Poisoned").clone();
        self.script_view()
            .columns
            .iter()
            .filter_map(|key| self.column_for_key(key, &classes))
            .collect()
    }

    /// What the table is called in the code: the columns of the values
    /// ticked, in the order ticked.
    fn script_names(&self, view: &ScriptView) -> Vec<String> {
        let classes = self.classes.lock().expect("Poisoned").clone();
        view.columns
            .iter()
            .filter_map(|key| self.column_for_key(key, &classes))
            .filter(|column| *column != Column::ObjectId)
            .map(|column| script::column_name(&column, view.rows, &classes))
            .collect()
    }

    /// The Script chart is picked: without a script yet it starts with the
    /// histogram of the value the chart before showed.
    pub(super) fn start_script(&self) {
        let column = self.chart_filter.lock().expect("Poisoned").column.clone();
        let mut view = self.script_view();
        if !view.code.trim().is_empty() {
            return;
        }
        if view.columns.is_empty() && is_chartable_column(&column) {
            let classes = self.classes.lock().expect("Poisoned").clone();
            view.columns = vec![column.as_key(&classes)];
        }
        let names = self.script_names(&view);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        view.code = Example::Histogram.code(&names).unwrap_or_default();
        *self.script.view.lock().expect("Poisoned") = view;
        self.push_script_controls();
    }

    /// The picker's columns and those ticked.
    pub(super) fn script_picker(&self) -> (Vec<ColumnEntry>, Vec<Column>) {
        let rows = self.script_view().rows;
        let available = self
            .available_columns
            .lock()
            .expect("Poisoned")
            .iter()
            .filter(|entry| offered(&entry.key, rows))
            .cloned()
            .collect();
        (available, self.script_columns())
    }

    /// The picker's ticked values get the name they have in the table.
    pub(super) fn name_script_columns(&self, sections: &mut [SectionUi]) {
        let rows = self.script_view().rows;
        let classes = self.classes.lock().expect("Poisoned").clone();
        for section in sections {
            section.notes = section
                .items
                .iter()
                .map(|item| {
                    item.selected
                        .then(|| self.column_for_key(item.key.as_str(), &classes))
                        .flatten()
                        .map(|column| script::column_name(&column, rows, &classes))
                        .unwrap_or_default()
                })
                .collect();
        }
    }

    /// The controls as the view has them: the data chosen, the code, its
    /// place.
    pub(super) fn push_script_controls(&self) {
        let view = self.script_view();
        let chosen = |id: u32| view.classes.as_ref().is_none_or(|ids| ids.contains(&id));
        let classes: Vec<MultiSelectItem> = {
            let classes = self.classes.lock().expect("Poisoned");
            class_filter_items(&classes, false)
                .into_iter()
                .zip(classes.iter())
                .filter_map(|(mut item, class)| {
                    let id = class.global().to_u32()?;
                    item.key = id.to_string().into();
                    item.selected = chosen(id);
                    Some(item)
                })
                .collect()
        };
        let mut columns: Vec<slint::SharedString> = Vec::new();
        if view.rows == ScriptRows::Object {
            columns.extend(["image".into(), "class".into()]);
        }
        columns.extend(self.script_names(&view).iter().map(Into::into));
        let current = self.script.view.clone();
        let ui_weak = self.ui.clone();
        ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<ScriptChartState>();
            state.set_columns(model_of(columns));
            state.set_rows(index_of(&ScriptRows::ALL, &view.rows));
            state.set_place(index_of(&CodePlace::ALL, &view.place));
            state.set_classes(model_of(classes));
            state.set_summary(summary(&view).into());
            // As it is now - the user may have typed since.
            let code = current.lock().expect("Poisoned").code.clone();
            if state.get_text() != code.as_str() {
                state.set_notice("".into());
                state.set_text(code.as_str().into());
                state.invoke_reset_history(code.into());
                state.set_load_token(state.get_load_token().wrapping_add(1));
            }
            if state.get_examples().row_count() == 0 {
                state.set_examples(model_of(
                    Example::ALL
                        .into_iter()
                        .map(|example| CodeTemplate {
                            title: example.title().into(),
                            ..CodeTemplate::default()
                        })
                        .collect(),
                ));
            }
        })
        .ok();
    }

    /// Changes the data chosen: the controls, the table and the picture
    /// follow.
    fn change_script(self: &Arc<Self>, change: impl FnOnce(&mut ScriptView)) {
        change(&mut self.script.view.lock().expect("Poisoned"));
        self.push_script_controls();
        self.push_chart_picker();
        self.refresh_charts();
    }

    fn tick_script_columns(self: &Arc<Self>, columns: &[Column], on: bool) {
        let classes = self.classes.lock().expect("Poisoned").clone();
        self.change_script(|view| {
            for column in columns {
                let key = column.as_key(&classes);
                view.columns.retain(|k| *k != key);
                if on {
                    view.columns.push(key);
                }
            }
        });
    }

    /// All / None of a section of the values: what the search shows of it.
    fn tick_script_section(self: &Arc<Self>, group: &str, on: bool) {
        let (available, ticked) = self.script_picker();
        let columns = PickerSource {
            raw: &self.raw_columns.lock().expect("Poisoned").clone(),
            classes: &self.classes.lock().expect("Poisoned").clone(),
            channel_names: &Default::default(),
            settings: &self.coloc_settings.lock().expect("Poisoned").clone(),
            open: &HashMap::new(),
            filter: &self
                .chart_column_filter
                .lock()
                .expect("Poisoned")
                .to_lowercase(),
        }
        .section_columns(&available, group);
        // Those ticked already keep their place.
        let columns: Vec<Column> = columns
            .into_iter()
            .filter(|column| !on || !ticked.contains(column))
            .collect();
        self.tick_script_columns(&columns, on);
    }

    fn tick_script_intensities(self: &Arc<Self>, by_channel: bool, index: i32) {
        let (available, ticked) = self.script_picker();
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let line = column_picker::intensity_line(&available, index, by_channel);
        let missing: Vec<Column> = line
            .iter()
            .filter(|column| !ticked.contains(column))
            .cloned()
            .collect();
        match missing.is_empty() {
            true => self.tick_script_columns(&line, false),
            false => self.tick_script_columns(&missing, true),
        }
    }

    fn tick_script_class(self: &Arc<Self>, id: u32, on: bool) {
        let all: Vec<u32> = self
            .classes
            .lock()
            .expect("Poisoned")
            .iter()
            .filter_map(|class| class.global().to_u32())
            .collect();
        self.change_script(|view| {
            let mut ids = view.classes.take().unwrap_or_else(|| all.clone());
            ids.retain(|i| *i != id);
            if on {
                ids.push(id);
            }
            ids.sort_unstable();
            // Every one ticked: also those a later analysis has.
            let every = all.iter().all(|id| ids.contains(id)) && ids.len() == all.len();
            view.classes = (!every).then_some(ids);
        });
    }

    /// Another view or analysis, another kind of chart: the run ends, what
    /// it drew goes.
    pub(super) fn clear_script(&self) {
        let mut run = self.script.run.lock().expect("Poisoned");
        if run.generation == 0 && run.figures.is_empty() {
            return; // Never used: nothing to clear.
        }
        run.drop_current();
        run.figures = Arc::default();
        run.allowed = None;
        run.code = String::new();
        run.slow = false;
        run.files.clear();
        run.finished = false;
        self.script_state(|state| {
            state.set_run_state(NOT_RUN);
            state.set_figures(ModelRc::default());
            state.set_table(ModelRc::default());
            for clear in [
                ScriptChartState::set_table_size,
                ScriptChartState::set_output,
                ScriptChartState::set_message,
                ScriptChartState::set_hint,
                ScriptChartState::set_large,
            ] {
                clear(state, "".into());
            }
        });
    }

    /// The results close: the run ends first - it holds their file.
    pub(super) fn close_script(&self) {
        self.clear_script();
        *self.script.view.lock().expect("Poisoned") = ScriptView::default();
        self.push_script_controls();
        self.stop_script_save();
        let thread = self.script.run.lock().expect("Poisoned").thread.take();
        if let Some(thread) = thread {
            thread.join().ok();
        }
    }

    /// Sets `ScriptChartState`, in the order asked.
    fn script_state(&self, set: impl FnOnce(&ScriptChartState) + Send + 'static) {
        set_state(&self.ui, set);
    }

    /// Draws the chart if it is on screen, else once it is. On the
    /// database's thread (it counts the objects).
    pub(super) fn refresh_script(&self, results: &Arc<dyn ResultsSource>) {
        if !self.script.shown.load(Ordering::SeqCst) {
            self.charts_stale.store(true, Ordering::SeqCst);
            // Shown just now: it saw nothing to catch up on.
            if !self.script.shown.load(Ordering::SeqCst)
                || !self.charts_stale.swap(false, Ordering::SeqCst)
            {
                return;
            }
        }
        let view = self.script_view();
        let table = ChartTable::of(&view);
        let large = table.large(results.as_ref());
        let mut run = self.script.run.lock().expect("Poisoned");
        match large {
            Ok(Some(large)) if run.allowed.as_ref() != Some(&table) => {
                run.drop_current();
                let text = format!(
                    "{} objects, about {} of RAM",
                    large.rows,
                    format_binary_bytes(large.memory)
                );
                self.script_state(move |state| {
                    state.set_run_state(NOT_RUN);
                    state.set_large(text.into());
                });
            }
            Ok(_) => self.start_script_run(&mut run, results.clone(), table, view.code),
            Err(err) => {
                run.drop_current();
                let text = err.to_string();
                self.script_state(move |state| {
                    state.set_run_state(FAILED);
                    state.set_message(text.into());
                    state.set_hint("".into());
                });
            }
        }
    }

    fn start_script_run(
        &self,
        run: &mut Run,
        results: Arc<dyn ResultsSource>,
        table: ChartTable,
        code: String,
    ) {
        run.drop_current();
        let generation = run.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        run.cancel = Some(cancel.clone());
        run.code = code_signature(&code);
        run.files.clear();
        run.finished = false;
        self.script_state(|state| {
            state.set_large("".into());
            state.set_run_state(RUNNING);
        });
        let previous = run.thread.take();
        let shared = self.script.run.clone();
        let grouping = self.current_grouping();
        let project = self.project_file();
        let backend = self._app_state.backend();
        let ui = self.ui.clone();
        run.thread = Some(ui_thread::spawn(move || {
            // Two tables are never in memory at once.
            if let Some(previous) = previous {
                previous.join().ok();
            }
            let started = Instant::now();
            let files = ProjectFiles::of(backend.as_ref(), project.as_deref());
            let data = table.data(&grouping);
            let done = script::run(results.as_ref(), &code, &data, &files, &cancel);
            drop(results);
            let took = started.elapsed();
            if done.table.as_ref().is_some_and(|t| t.bytes >= LARGE_TABLE) {
                return_freed_memory_to_os();
            }
            show_run(&shared, &ui, generation, done, took);
        }));
    }

    /// The chart came on screen, or left it: nothing runs then.
    fn script_shown(self: &Arc<Self>, shown: bool) {
        self.script.shown.store(shown, Ordering::SeqCst);
        if shown {
            if self.charts_stale.swap(false, Ordering::SeqCst) {
                self.refresh_charts();
            }
            return;
        }
        let mut run = self.script.run.lock().expect("Poisoned");
        if run.drop_current() {
            self.charts_stale.store(true, Ordering::SeqCst);
            self.script_state(|state| state.set_run_state(NOT_RUN));
        }
    }

    /// The code passes the check: it runs after a pause in typing, at once
    /// with `now`.
    fn run_script(self: &Arc<Self>, text: &str, now: bool) {
        let edit = self.script.edits.fetch_add(1, Ordering::SeqCst) + 1;
        if now {
            self.refresh_charts();
            return;
        }
        {
            let run = self.script.run.lock().expect("Poisoned");
            if run.slow || run.code == code_signature(text) {
                return;
            }
        }
        let this = self.clone();
        slint::Timer::single_shot(DEBOUNCE, move || {
            if this.script.edits.load(Ordering::SeqCst) == edit {
                this.refresh_charts();
            }
        });
    }

    /// The room for a figure changed: drawn again at that size, so it stays
    /// sharp.
    fn script_resized(self: &Arc<Self>, width: f32, height: f32) {
        let scale = self
            .ui
            .upgrade()
            .map_or(1.0, |ui| f64::from(ui.window().scale_factor()));
        let mut run = self.script.run.lock().expect("Poisoned");
        let room = Room {
            width: f64::from(width),
            height: f64::from(height),
            scale,
        };
        if run.room == room {
            return;
        }
        let before = std::mem::replace(&mut run.room, room);
        if run
            .figures
            .iter()
            .all(|figure| before.pixels_of(figure) == room.pixels_of(figure))
        {
            return;
        }
        run.drawn += 1;
        let drawing = run.drawn;
        let this = self.clone();
        slint::Timer::single_shot(RESIZE_PAUSE, move || {
            let figures = {
                let run = this.script.run.lock().expect("Poisoned");
                if run.drawn != drawing {
                    return;
                }
                run.figures.clone()
            };
            let shared = this.script.run.clone();
            let ui = this.ui.clone();
            ui_thread::spawn(move || {
                let drawn = room.draw(&figures);
                let run = shared.lock().expect("Poisoned");
                if run.drawn == drawing {
                    set_state(&ui, move |state| state.set_figures(figures_to_slint(drawn)));
                }
            });
        });
    }

    pub(super) fn attach_script_callbacks(self: &Arc<Self>, ui: &AppWindow) {
        let state = ui.global::<ScriptChartState>();
        let this = self.clone();
        state.on_rows_picked(move |index| {
            this.change_script(|view| view.rows = nth(&ScriptRows::ALL, index));
        });
        let this = self.clone();
        state.on_class_picked(move |key, on| {
            if let Ok(id) = key.parse() {
                this.tick_script_class(id, on);
            }
        });
        let this = self.clone();
        state.on_classes_all(move |on| {
            this.change_script(|view| view.classes = (!on).then(Vec::new));
        });
        let this = self.clone();
        state.on_value_picked(move |key, on| {
            let classes = this.classes.lock().expect("Poisoned").clone();
            if let Some(column) = this.column_for_key(key.as_str(), &classes) {
                this.tick_script_columns(&[column], on);
            }
        });
        let this = self.clone();
        state.on_values_picked(move |group, on| this.tick_script_section(group.as_str(), on));
        let this = self.clone();
        state.on_intensity_line(move |by_channel, index| {
            this.tick_script_intensities(by_channel, index);
        });
        let this = self.clone();
        state.on_place_picked(move |index| {
            this.script.view.lock().expect("Poisoned").place = nth(&CodePlace::ALL, index);
            this.remember_view();
        });
        let this = self.clone();
        state.on_edited(move |text| {
            {
                let mut view = this.script.view.lock().expect("Poisoned");
                if view.code == text.as_str() {
                    return;
                }
                view.code = text.to_string();
            }
            // An edit under way outlives the pause of the one before.
            this.script.edits.fetch_add(1, Ordering::SeqCst);
            this.remember_view();
        });
        let this = self.clone();
        let ui_weak = self.ui.clone();
        state.on_example(move |index| {
            let names = this.script_names(&this.script_view());
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let example = nth(&Example::ALL, index);
            example.code(&names).map_or_else(
                || {
                    if let Some(ui) = ui_weak.upgrade() {
                        let values = if example == Example::Scatter {
                            "two values"
                        } else {
                            "a value"
                        };
                        ui.global::<ScriptChartState>()
                            .set_notice(format!("{}: tick {values} first", example.title()).into());
                    }
                    SharedString::default()
                },
                SharedString::from,
            )
        });
        let this = self.clone();
        state.on_shown_changed(move |shown| this.script_shown(shown));
        let this = self.clone();
        state.on_run(move |text, now| this.run_script(text.as_str(), now));
        let this = self.clone();
        state.on_stop(move || {
            if let Some(cancel) = &this.script.run.lock().expect("Poisoned").cancel {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        let this = self.clone();
        state.on_load_large(move || {
            this.script.run.lock().expect("Poisoned").allowed =
                Some(ChartTable::of(&this.script_view()));
            this.refresh_charts();
        });
        let this = self.clone();
        state.on_resized(move |width, height| this.script_resized(width, height));
    }
}

fn set_state(ui: &slint::Weak<AppWindow>, set: impl FnOnce(&ScriptChartState) + Send + 'static) {
    let ui = ui.clone();
    ui_thread::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade() {
            set(&ui.global::<ScriptChartState>());
        }
    })
    .ok();
}

/// What a run gave, if it is still the newest one: its figures, or why it
/// failed over the last ones.
fn show_run(
    shared: &Mutex<Run>,
    ui: &slint::Weak<AppWindow>,
    generation: u64,
    done: ChartRun,
    took: Duration,
) {
    let (state_now, message) = match done.outcome {
        Outcome::Done => (DONE, format!("{:.1} s", took.as_secs_f64())),
        Outcome::Failed(why) => (FAILED, why),
        Outcome::Cancelled => (STOPPED, String::new()),
    };
    // Without a figure of its own a failed run leaves the last one, greyed.
    let replaces = state_now == DONE || !done.figures.is_empty();
    let mut room = shared.lock().expect("Poisoned").room;
    let (mut run, drawn) = loop {
        let drawn = replaces.then(|| room.draw(&done.figures));
        let run = shared.lock().expect("Poisoned");
        if run.generation != generation {
            return;
        }
        // Resized meanwhile: again, sharp at the new size.
        if !replaces || run.room == room {
            break (run, drawn);
        }
        room = run.room;
    };
    run.cancel = None;
    let slow = took >= SLOW;
    run.slow = slow;
    run.files = done.files;
    run.finished = state_now == DONE;
    if replaces {
        run.figures = Arc::new(done.figures);
        run.drawn += 1;
    }
    let table = done.table;
    let hint = done.hint.unwrap_or_default();
    let output = done.log;
    set_state(ui, move |state| {
        if let Some(drawn) = drawn {
            state.set_figures(figures_to_slint(drawn));
        }
        state.set_outdated(state_now != DONE);
        match &table {
            Some(table) => {
                state.set_table(table_to_slint(table));
                state.set_table_size(
                    format!(
                        "{} · {}",
                        counted(table.rows, "row", "rows"),
                        format_binary_bytes(table.bytes as u64)
                    )
                    .into(),
                );
            }
            // It ended before it read the table: the last one stays.
            None if state_now != DONE => {}
            None => {
                state.set_table(ModelRc::default());
                state.set_table_size("".into());
            }
        }
        state.set_output(output.trim_end().into());
        state.set_hint(hint.into());
        state.set_message(message.into());
        state.set_slow(slow);
        state.set_run_state(state_now);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::results_state_controller::tests::{Opened, opened};
    use crate::helper::ui_thread::drain_ui_queue;

    /// The Script chart on screen, as the Charts tab picks it.
    fn script_chart() -> Opened {
        let o = opened();
        let s = o.state();
        s.invoke_view_new("charts".into());
        drain_ui_queue();
        s.invoke_chart_column_selected("area_px".into());
        chart(&o).invoke_resized(800.0, 500.0);
        chart(&o).invoke_shown_changed(true);
        pick(&o, ResultsChartKind2::Script);
        o
    }

    fn pick(o: &Opened, kind: ResultsChartKind2) {
        o.state().set_chart_kind(kind);
        o.state().invoke_chart_kind_selected(kind);
        drain_ui_queue();
    }

    fn chart(o: &Opened) -> ScriptChartState<'_> {
        o.ui.global::<ScriptChartState>()
    }

    fn write(o: &Opened, code: &str) {
        chart(o).invoke_edited(code.into());
        chart(o).invoke_run(code.into(), true);
        drain_ui_queue();
    }

    fn columns(o: &Opened) -> Vec<String> {
        chart(o).get_table().iter().map(|c| c.name.into()).collect()
    }

    fn stored(o: &Opened) -> serde_json::Value {
        let project = o.controller._app_state.get_project();
        let views = &project.results_views;
        let view = views.views.iter().find(|v| v.id == views.active).unwrap();
        view.settings["chart"].clone()
    }

    #[test]
    fn the_chart_starts_with_a_histogram_of_the_value_shown_before() {
        let o = script_chart();
        let c = chart(&o);
        assert_eq!(c.get_run_state(), DONE, "{}", c.get_message());
        assert!(c.get_text().contains("area_px"));
        assert_eq!(c.get_figures().row_count(), 1);
        let figure = c.get_figures().row_data(0).unwrap();
        assert!(figure.width > 300.0 && figure.height > 200.0);
        assert!(figure.picture.size().width > 300);
        assert_eq!(columns(&o), ["image", "class", "area_px"]);
        assert!(c.get_table_size().contains("rows · "));
        assert_eq!(c.get_summary(), "1 value · all classes · a row per object");
        assert_eq!(stored(&o)["kind"], "script");
        assert_eq!(stored(&o)["script"]["code"], c.get_text().as_str());

        // Another chart: nothing of it stays but the view's script.
        pick(&o, ResultsChartKind2::Histogram);
        assert_eq!(c.get_figures().row_count(), 0);
        assert!(o.controller.script.run.lock().unwrap().figures.is_empty());
        assert!(!c.get_text().is_empty());
    }

    #[test]
    fn the_ticks_make_the_table() {
        let o = script_chart();
        let c = chart(&o);
        write(
            &o,
            "import pandas as pd\ndf = pd.read_csv(\"chart.csv\")\nprint(len(df))\n",
        );
        let objects: usize = c.get_output().parse().unwrap();
        assert!(objects > 1);

        c.invoke_value_picked("object_id".into(), true);
        c.invoke_value_picked("area_px".into(), false);
        drain_ui_queue();
        assert_eq!(columns(&o), ["image", "class", "object_id"]);

        c.invoke_value_picked("area_px".into(), true);
        drain_ui_queue();
        let sections = o.state().get_chart_column_sections();
        let note = sections.iter().find_map(|section| {
            let at = section.items.iter().position(|i| i.key == "area_px")?;
            section.notes.row_data(at)
        });
        assert_eq!(note.unwrap(), "area_px");

        // One class: fewer rows; all again: every class, also later ones.
        let class = c.get_classes().row_data(0).unwrap();
        assert!(class.selected);
        c.invoke_class_picked(class.key.clone(), false);
        drain_ui_queue();
        assert!(c.get_output().parse::<usize>().unwrap() < objects);
        assert!(stored(&o)["script"]["classes"].is_array());
        c.invoke_class_picked(class.key, true);
        drain_ui_queue();
        assert_eq!(c.get_output(), objects.to_string().as_str());
        assert!(stored(&o)["script"]["classes"].is_null());
        c.invoke_classes_all(false);
        drain_ui_queue();
        assert_eq!(c.get_output(), "0");
        c.invoke_classes_all(true);

        c.set_rows(1);
        c.invoke_rows_picked(1);
        drain_ui_queue();
        assert!(!columns(&o).contains(&"object_id".to_string()));
        assert!(
            columns(&o).contains(&"area_px_avg".to_string()),
            "{:?}",
            columns(&o)
        );

        // A whole row of the intensities on, then off again.
        c.invoke_intensity_line(true, 0);
        drain_ui_queue();
        let with = columns(&o).len();
        c.invoke_intensity_line(true, 0);
        drain_ui_queue();
        assert!(columns(&o).len() < with);
    }

    /// Each example draws for each kind of row, and says what it needs.
    #[test]
    fn every_example_draws_with_every_kind_of_row() {
        let o = script_chart();
        let c = chart(&o);
        let scatter = index_of(&Example::ALL, &Example::Scatter);
        assert_eq!(c.invoke_example(scatter), "");
        assert!(
            c.get_notice().contains("tick two values"),
            "{}",
            c.get_notice()
        );
        c.invoke_value_picked("circularity".into(), true);
        for rows in 0..4 {
            c.invoke_rows_picked(rows);
            for example in 0..c.get_examples().row_count() as i32 {
                let code = c.invoke_example(example);
                write(&o, &code);
                assert_eq!(
                    c.get_run_state(),
                    DONE,
                    "{rows} {example}: {}",
                    c.get_message()
                );
                assert_eq!(c.get_figures().row_count(), 1);
            }
        }
    }

    #[test]
    fn a_failed_run_keeps_the_last_picture_greyed() {
        let o = script_chart();
        let c = chart(&o);
        write(
            &o,
            "import pandas as pd\ndf = pd.read_csv(\"chart.csv\")\ndf[\"area\"]\n",
        );
        assert_eq!(c.get_run_state(), FAILED);
        assert!(c.get_message().contains("line 3"), "{}", c.get_message());
        assert!(c.get_hint().contains("area_px"), "{}", c.get_hint());
        assert!(c.get_outdated());
        assert_eq!(c.get_figures().row_count(), 1);
        write(&o, "x = 1\n");
        assert_eq!(c.get_run_state(), DONE);
        assert!(!c.get_outdated());
        assert_eq!(c.get_figures().row_count(), 0);
        assert_eq!(c.get_table().row_count(), 0);
    }

    #[test]
    fn only_a_chart_on_screen_runs() {
        let o = script_chart();
        let c = chart(&o);
        c.invoke_shown_changed(false);
        write(&o, "print(\"ran\")\n");
        assert_eq!(c.get_output(), "");
        c.invoke_shown_changed(true);
        drain_ui_queue();
        assert_eq!(c.get_output(), "ran");
    }

    /// Stop ends a run; closing the results ends it too and lets go of
    /// their file.
    #[test]
    fn a_run_can_be_stopped_and_ends_with_the_results() {
        let o = script_chart();
        let c = chart(&o);
        c.invoke_edited("while True:\n    pass\n".into());
        c.invoke_run("while True:\n    pass\n".into(), true);
        while o.controller.script.run.lock().unwrap().code
            != code_signature("while True:\n    pass\n")
        {
            std::thread::yield_now();
        }
        c.invoke_stop();
        drain_ui_queue();
        assert_eq!(c.get_run_state(), STOPPED);

        c.invoke_run("while True:\n    pass\n".into(), true);
        let results = o
            .controller
            .result_generator
            .lock()
            .unwrap()
            .clone()
            .unwrap();
        let results = {
            let weak = Arc::downgrade(&results);
            drop(results);
            weak
        };
        o.controller.close_database();
        drain_ui_queue();
        assert!(results.upgrade().is_none());
        assert_eq!(c.get_text(), "");
        assert_eq!(c.get_figures().row_count(), 0);
    }

    #[test]
    fn the_script_comes_back_with_its_view() {
        let o = script_chart();
        let c = chart(&o);
        c.invoke_place_picked(1);
        write(&o, "print(\"mine\")\n");
        let mine = o.controller._app_state.get_project().results_views.active;
        let token = c.get_load_token();
        o.state().invoke_view_new("charts".into());
        drain_ui_queue();
        assert_eq!(c.get_text(), "");
        o.state().invoke_view_selected(mine as i32);
        drain_ui_queue();
        assert_eq!(o.state().get_chart_kind(), ResultsChartKind2::Script);
        assert_eq!(c.get_text(), "print(\"mine\")\n");
        assert_eq!(c.get_place(), 1);
        assert!(c.get_load_token() > token);
        assert_eq!(c.get_output(), "mine");
    }

    /// A value the analysis lacks is named, and stays in the view.
    #[test]
    fn a_missing_value_stays_in_the_view() {
        let o = script_chart();
        o.controller
            .script
            .view
            .lock()
            .unwrap()
            .columns
            .push("m:gone.x".into());
        o.controller.remember_view();
        let active = o.controller._app_state.get_project().results_views.active;
        o.state().invoke_view_selected(active as i32);
        drain_ui_queue();
        assert_eq!(chart(&o).get_run_state(), DONE);
        assert_eq!(
            stored(&o)["script"]["columns"],
            serde_json::json!(["area_px", "m:gone.x"])
        );
    }

    #[test]
    fn a_figure_is_drawn_at_the_size_it_shows_at() {
        let figure = script::Figure {
            svg: String::new(),
            width: 460.8,
            height: 345.6,
            dpi: 100.0,
        };
        let room = |width, height, scale| Room {
            width,
            height,
            scale,
        };
        assert_eq!(room(2000.0, 2000.0, 1.0).pixels_of(&figure).0, (640, 480));
        assert_eq!(room(320.0, 2000.0, 1.0).pixels_of(&figure).0, (320, 240));
        assert_eq!(room(320.0, 2000.0, 2.0).pixels_of(&figure).0, (640, 480));
        assert_eq!(Room::default().pixels_of(&figure).0, (640, 480));
    }
}

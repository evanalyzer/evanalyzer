//! # code_editor_controller
//!
//! Backs the code editor (`editor/code_editor_panel.slint`): one editor
//! for every kind of script, configured by its use (`CodeEditorUse`) - today
//! the Script step's Python. Syntax colors, the live check, indent guides,
//! find, format, the editing keys, undo and the command table all come from
//! here.
//!
//! Everything but the undo history is a pure function of the text, so those
//! Slint callbacks are `pure` and re-run whenever the text changes. Cursor
//! positions are UTF-8 byte offsets, as Slint's `TextInput` reports them.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod assist;
mod card;
mod check;
mod commands;
mod editing;
mod export;
mod find;
mod format;
mod highlight;
mod history;
mod lexer;
mod structure;
mod templates;

use crate::file_browser::FileRequest;
use crate::{
    AppWindow, CodeAction, CodeCompletion, CodeDoc, CodeEdit, CodeEditorState, CodeEditorUse,
    CodeHover, CodeRange, CodeReplaced, CodeSignature, UiState,
};
use editing::Edit;
use evanalyzer_app::modules::ScriptFunctionDoc;
use log::{info, warn};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

const INDENT: &str = "    ";
const INDENT_WIDTH: usize = INDENT.len();

/// An undo history of its own for the editor of a global.
macro_rules! own_history {
    ($state:expr) => {{
        let state = $state;
        let history = Rc::new(RefCell::new(history::History::default()));
        let h = history.clone();
        state.on_reset_history(move |text| h.borrow_mut().reset(&text));
        let h = history.clone();
        state.on_track(move |text, cursor, typing| {
            h.borrow_mut()
                .track(&text, to_offset(&text, cursor), typing);
        });
        let h = history.clone();
        state.on_undo(move || match h.borrow_mut().undo() {
            Some((text, cursor)) => changed(Edit::at(text, cursor)),
            None => CodeEdit::default(),
        });
        state.on_redo(move || match history.borrow_mut().redo() {
            Some((text, cursor)) => changed(Edit::at(text, cursor)),
            None => CodeEdit::default(),
        });
    }};
}

pub struct CodeEditorController {
    ui: slint::Weak<AppWindow>,
    app_state: Option<Arc<UiState>>,
}

impl CodeEditorController {
    /// `app_state` is for *Save as .py* (file browser, backend); without it
    /// (tests) saving does nothing.
    pub fn new(ui: slint::Weak<AppWindow>, app_state: Option<Arc<UiState>>) -> Self {
        Self { ui, app_state }
    }

    pub fn attach_callbacks(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<CodeEditorState>();
        state.on_highlight(|text| highlight::highlight(&text).into());
        state.on_card(|text, use_| card::card(&text, use_));
        let app_state = self.app_state.clone();
        state.on_check(move |text, use_| {
            check::to_slint(&check::checked(&text, use_, app_state.as_deref()))
        });
        state.on_structure(|text, cursor| {
            structure::structure(&text, to_offset(&text, cursor)).into()
        });
        state.on_format(|text| format::format_script(&text).into());
        state.on_edit(|text, anchor, cursor, action| {
            edit(
                &text,
                to_offset(&text, anchor),
                to_offset(&text, cursor),
                action,
            )
        });

        state.on_find(|text, query, case_sensitive, regex| {
            let q = query_of(&query, case_sensitive, regex);
            let found: Vec<CodeRange> = find::find_all(&text, &q)
                .iter()
                .map(CodeRange::from)
                .collect();
            ModelRc::new(VecModel::from(found))
        });
        state.on_find_error(|query, regex| {
            find::pattern_error(&query_of(&query, true, regex))
                .unwrap_or_default()
                .into()
        });
        state.on_find_step(
            |text, query, case_sensitive, regex, anchor, cursor, backwards| {
                let (anchor, cursor) = (to_offset(&text, anchor), to_offset(&text, cursor));
                let matches = find::find_all(&text, &query_of(&query, case_sensitive, regex));
                match find::step(&matches, anchor.min(cursor), anchor.max(cursor), backwards) {
                    Some(i) => select(&text, matches[i].start, matches[i].end),
                    None => unchanged(&text, anchor, cursor),
                }
            },
        );
        state.on_replace(
            |text, query, case_sensitive, regex, replacement, anchor, cursor| {
                let (anchor, cursor) = (to_offset(&text, anchor), to_offset(&text, cursor));
                let q = query_of(&query, case_sensitive, regex);
                let (from, to) = (anchor.min(cursor), anchor.max(cursor));
                match find::replace_one(&text, &q, &replacement, from, to) {
                    Some(e) => changed(e),
                    None => unchanged(&text, anchor, cursor),
                }
            },
        );
        state.on_replace_all(|text, query, case_sensitive, regex, replacement, cursor| {
            let cursor = to_offset(&text, cursor);
            let q = query_of(&query, case_sensitive, regex);
            match find::replace_all(&text, &q, &replacement, cursor) {
                Some((e, count)) => CodeReplaced {
                    edit: changed(e),
                    count: count as i32,
                },
                None => CodeReplaced {
                    edit: unchanged(&text, cursor, cursor),
                    count: 0,
                },
            }
        });
        state.on_go_to_line(|text, line| editing::go_to_line(&text, line.max(0) as usize) as i32);
        let app_state = self.app_state.clone();
        state.on_next_problem(move |text, use_, cursor| {
            let cursor = to_offset(&text, cursor);
            let problems = check::checked(&text, use_, app_state.as_deref()).problems;
            match check::next_problem(&problems, cursor) {
                Some(p) => select(&text, p.start, p.end),
                None => unchanged(&text, cursor, cursor),
            }
        });

        let history = Rc::new(RefCell::new(history::History::default()));
        let h = history.clone();
        state.on_reset_history(move |text| h.borrow_mut().reset(&text));
        let h = history.clone();
        state.on_track(move |text, cursor, typing| {
            h.borrow_mut()
                .track(&text, to_offset(&text, cursor), typing);
        });
        let h = history.clone();
        state.on_undo(move || match h.borrow_mut().undo() {
            Some((text, cursor)) => changed(Edit::at(text, cursor)),
            None => CodeEdit::default(),
        });
        state.on_redo(move || match history.borrow_mut().redo() {
            Some((text, cursor)) => changed(Edit::at(text, cursor)),
            None => CodeEdit::default(),
        });
        // The export script dialog's and the script chart's editor: each
        // its own history.
        own_history!(ui.global::<crate::ExportEditorState>());
        own_history!(ui.global::<crate::ScriptChartState>());

        // Built on first use, so an app that never opens the editor keeps
        // neither the module's functions nor the table.
        let api: Rc<RefCell<Option<Api>>> = Rc::default();
        let a = api.clone();
        let w = self.ui.clone();
        state.on_hover(move |text, line, col, cols| {
            let Some(offset) = offset_at(&text, line, col) else {
                return CodeHover::default();
            };
            let cols = usize::try_from(cols).unwrap_or(0).max(20);
            with_api(&a, current_use(&w), |api| {
                assist::hover(&text, offset, cols, &api.functions)
            })
            .map(|h| hover_card(&text, h))
            .unwrap_or_default()
        });
        state.on_put_text(|text, start, end, insert| {
            let start = to_offset(&text, start);
            let end = to_offset(&text, end.max(0)).max(start);
            let mut out = String::with_capacity(text.len() + insert.len());
            out.push_str(&text[..start]);
            out.push_str(&insert);
            out.push_str(&text[end..]);
            changed(Edit::at(out, start + insert.len()))
        });
        let a = api.clone();
        let w = self.ui.clone();
        let app_state = self.app_state.clone();
        state.on_complete(move |text, cursor, explicit| {
            let cursor = to_offset(&text, cursor);
            let use_ = current_use(&w);
            // Only a pipeline's script sets commands' settings, only a
            // chart's reads a table the app knows.
            let sources = match (&app_state, use_) {
                (Some(s), CodeEditorUse::PipelineScript) => value_sources(s),
                (_, CodeEditorUse::ChartScript) => assist::ValueSources {
                    table: w.upgrade().map(|ui| chart_table(&ui)),
                    ..assist::ValueSources::default()
                },
                _ => assist::ValueSources::default(),
            };
            let items = with_api(&a, use_, |api| {
                assist::complete(&text, cursor, explicit, &api.functions, &sources)
            });
            completions(items)
        });
        let a = api.clone();
        let w = self.ui.clone();
        state.on_signature(move |text, cursor| {
            let cursor = to_offset(&text, cursor);
            with_api(&a, current_use(&w), |api| {
                assist::signature(&text, cursor, &api.functions)
            })
            .map(|s| CodeSignature {
                head: s.head.into(),
                before: s.before.into(),
                current: s.current.into(),
                after: s.after.into(),
                doc: s.doc.into(),
            })
            .unwrap_or_default()
        });
        let a = api.clone();
        let w = self.ui.clone();
        state.on_doc_at(move |text, cursor| {
            let cursor = to_offset(&text, cursor);
            with_api(&a, current_use(&w), |api| {
                assist::doc_at(&text, cursor, &api.functions)
                    .and_then(|key| api.entries.iter().find(|e| e.id == key))
                    .map(|e| CodeDoc {
                        key: e.id.as_str().into(),
                        doc: e.doc.as_str().into(),
                    })
                    .unwrap_or_default()
            })
        });
        let app_state = self.app_state.clone();
        state.on_fixes(move |text, use_, cursor| {
            let cursor = to_offset(&text, cursor);
            let problems = check::checked(&text, use_, app_state.as_deref()).problems;
            // Only the module's functions when there is a problem to fix.
            if problems.is_empty() {
                return completions(Vec::new());
            }
            let items = with_api(&api, use_, |api| {
                assist::fixes(&text, cursor, &problems, &api.functions)
            });
            completions(items)
        });
        state.on_apply_completion(|text, item| {
            let start = to_offset(&text, item.start);
            let end = to_offset(&text, item.end.max(item.start));
            let mut out = String::with_capacity(text.len() + item.insert.len());
            out.push_str(&text[..start]);
            out.push_str(&item.insert);
            out.push_str(&text[end..]);
            let cursor = to_offset(&out, (start + item.cursor.max(0) as usize) as i32);
            changed(Edit::at(out, cursor))
        });
        state.on_error_line(|message| error_line(&message) as i32);
        state.on_templates(|use_| ModelRc::new(VecModel::from(templates::templates(use_))));

        // The code size and the editor's width are user settings.
        if let Some(app_state) = &self.app_state {
            let editor = app_state.load_app_settings().editor;
            state.set_font_size(i32::from(editor.font_size));
            state.set_width_px(i32::from(editor.width));
            let settings = app_state.clone();
            state.on_font_size_changed(move |size| {
                let size = size.clamp(0, i32::from(u16::MAX)) as u16;
                settings.update_app_settings(|settings| settings.editor.font_size = size);
            });
            let settings = app_state.clone();
            state.on_width_changed(move |width| {
                let width = width.clamp(0, i32::from(u16::MAX)) as u16;
                settings.update_app_settings(|settings| settings.editor.width = width);
            });
        }

        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        state.on_save_as(move |text, title| {
            if let Some(app_state) = &app_state {
                save_as(app_state, ui_weak.clone(), text.to_string(), &title);
            }
        });
    }
}

/// The script's code without its comments, blank lines and spacing: two
/// texts with the same signature run the same (an edit that only
/// changes those starts no preview). Each line keeps its indentation.
pub(crate) fn code_signature(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut line_start = true;
    let mut indent = 0;
    for t in lexer::tokenize(src) {
        let text = &src[t.start..t.end];
        match t.kind {
            lexer::TokenKind::Whitespace => {
                if let Some((_, last)) = text.rsplit_once('\n') {
                    line_start = true;
                    indent = last
                        .chars()
                        .map(|c| if c == '\t' { INDENT_WIDTH } else { 1 })
                        .sum();
                } else if line_start && out.is_empty() {
                    indent = text.len();
                }
            }
            lexer::TokenKind::Comment => {}
            _ => {
                if line_start {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(&indent.to_string());
                    line_start = false;
                }
                out.push('\u{1}');
                out.push_str(text);
            }
        }
    }
    out
}

/// The 1-based line a run error names ("… line 6 …"), 0 when none.
fn error_line(message: &str) -> usize {
    let lower = message.to_lowercase();
    lower
        .match_indices("line ")
        .filter(|(at, _)| !lower[..*at].ends_with(|c: char| c.is_alphanumeric()))
        .find_map(|(at, word)| {
            let digits: String = lower[at + word.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok()
        })
        .unwrap_or(0)
}

/// The `evanalyzer` module's functions and the command table made from
/// them, shared by the table and the help while typing.
/// Kept for the use the editor was last opened for.
struct Api {
    use_: CodeEditorUse,
    functions: Vec<ScriptFunctionDoc>,
    entries: Vec<commands::Entry>,
}

fn with_api<R>(
    cache: &Rc<RefCell<Option<Api>>>,
    use_: CodeEditorUse,
    f: impl FnOnce(&Api) -> R,
) -> R {
    let mut cache = cache.borrow_mut();
    if cache.as_ref().is_some_and(|api| api.use_ != use_) {
        *cache = None;
    }
    let api = cache.get_or_insert_with(|| {
        let functions = match use_ {
            CodeEditorUse::PipelineScript => evanalyzer_app::modules::script_functions(),
            CodeEditorUse::ExportScript | CodeEditorUse::ChartScript => {
                let mut all = evanalyzer_app::exports::internal_script::functions();
                all.extend(evanalyzer_app::modules::script_type_members());
                if use_ == CodeEditorUse::ChartScript {
                    // A chart is saved with *Save chart*, its code can't.
                    all.retain(|f| f.name != "savefig");
                }
                all
            }
        };
        let entries = commands::entries(&functions);
        Api {
            use_,
            functions,
            entries,
        }
    });
    f(api)
}

/// The use the editor being typed in is open for: the export script
/// dialog's while it is open (modal), else the Script step's.
fn current_use(ui: &slint::Weak<AppWindow>) -> CodeEditorUse {
    ui.upgrade().map_or(CodeEditorUse::PipelineScript, |ui| {
        if ui.global::<crate::ExportEditorState>().get_is_open() {
            CodeEditorUse::ExportScript
        } else if ui.global::<crate::LayoutState>().get_mode() == crate::WorkspaceMode::Results {
            // The only editor there is the Charts view's.
            CodeEditorUse::ChartScript
        } else {
            ui.global::<CodeEditorState>().get_use()
        }
    })
}

/// The table the chart's script reads: the columns of the last run's, and
/// those of values ticked since.
fn chart_table(ui: &AppWindow) -> assist::TableColumns {
    let state = ui.global::<crate::ScriptChartState>();
    let mut columns: Vec<String> = state.get_table().iter().map(|c| c.name.into()).collect();
    for name in state.get_columns().iter() {
        if !columns.iter().any(|c| *c == name.as_str()) {
            columns.push(name.into());
        }
    }
    assist::TableColumns {
        file: evanalyzer_app::charts::script::TABLE_FILE.to_string(),
        columns,
    }
}

fn completions(items: Vec<assist::Item>) -> ModelRc<CodeCompletion> {
    let rows: Vec<CodeCompletion> = items
        .into_iter()
        .map(|i| CodeCompletion {
            label: i.label.into(),
            detail: i.detail.into(),
            insert: i.insert.into(),
            cursor: i.cursor as i32,
            start: i.start as i32,
            end: i.end as i32,
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

/// Asks for a `.py` file (in the project's `scripts/` folder when there is
/// one) and writes the script there with its run block.
fn save_as(app_state: &Arc<UiState>, ui: slint::Weak<AppWindow>, text: String, title: &str) {
    let project_dir = app_state
        .get_project()
        .tmp_settings
        .current_project
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf);
    let mut request = FileRequest::save_file("Save the script as a Python file")
        .filter("Python files", &["py"])
        .file_name(&export::file_name(title));
    if let Some(dir) = &project_dir {
        let scripts = dir.join("scripts");
        let exists = app_state
            .backend()
            .files()
            .stat(&scripts)
            .ok()
            .flatten()
            .is_some();
        request = request.start_in(if exists { scripts } else { dir.clone() });
    }
    let backend = app_state.backend();
    app_state.file_browser.open(request, move |path| {
        let Some(path) = path else { return };
        std::thread::spawn(move || {
            let result = backend
                .files()
                .write_file(&path, export::python_file(&text).as_bytes());
            let notice = match &result {
                Ok(()) => {
                    info!("Script saved as {}", path.display());
                    format!("Saved as {}", path.display())
                }
                Err(e) => {
                    warn!("Script not saved as {}: {e}", path.display());
                    format!("Not saved: {e}")
                }
            };
            let _ = ui.upgrade_in_event_loop(move |ui| {
                ui.global::<CodeEditorState>().set_notice(notice.into());
            });
        });
    });
}

/// An editing key on the text with selection `anchor..cursor`; `changed`
/// is false when the key is left to the `TextInput`.
fn edit(text: &str, anchor: usize, cursor: usize, action: CodeAction) -> CodeEdit {
    let no_selection = anchor == cursor;
    let done = match action {
        CodeAction::Indent => Some(editing::indent(text, anchor, cursor)),
        CodeAction::Outdent => Some(editing::outdent(text, anchor, cursor)),
        CodeAction::Backspace if no_selection => editing::backspace(text, cursor),
        CodeAction::Newline if no_selection => Some(editing::newline(text, cursor)),
        CodeAction::CloseParen if no_selection => Some(editing::close_bracket(text, cursor, ')')),
        CodeAction::CloseBracket if no_selection => Some(editing::close_bracket(text, cursor, ']')),
        CodeAction::CloseBrace if no_selection => Some(editing::close_bracket(text, cursor, '}')),
        CodeAction::ToggleComment => editing::toggle_comment(text, anchor, cursor),
        CodeAction::Detab => editing::detab(text, cursor),
        CodeAction::OpenParen => editing::open_pair(text, anchor, cursor, '('),
        CodeAction::OpenBracket => editing::open_pair(text, anchor, cursor, '['),
        CodeAction::OpenBrace => editing::open_pair(text, anchor, cursor, '{'),
        CodeAction::DoubleQuote => editing::open_pair(text, anchor, cursor, '"'),
        CodeAction::SingleQuote => editing::open_pair(text, anchor, cursor, '\''),
        CodeAction::MoveUp => editing::move_lines(text, anchor, cursor, true),
        CodeAction::MoveDown => editing::move_lines(text, anchor, cursor, false),
        CodeAction::DuplicateLines => Some(editing::duplicate_lines(text, anchor, cursor)),
        CodeAction::DeleteLines => Some(editing::delete_lines(text, anchor, cursor)),
        _ => None,
    };
    match done {
        Some(e) => changed(e),
        None => unchanged(text, anchor, cursor),
    }
}

fn query_of(text: &str, case_sensitive: bool, regex: bool) -> find::Query<'_> {
    find::Query {
        text,
        case_sensitive,
        regex,
    }
}

fn changed(e: Edit) -> CodeEdit {
    CodeEdit {
        text: SharedString::from(e.text),
        anchor: e.anchor as i32,
        cursor: e.cursor as i32,
        changed: true,
    }
}

fn unchanged(text: &str, anchor: usize, cursor: usize) -> CodeEdit {
    CodeEdit {
        text: text.into(),
        anchor: anchor as i32,
        cursor: cursor as i32,
        changed: false,
    }
}

/// `text` with `start..end` selected (the cursor at its end).
fn select(text: &str, start: usize, end: usize) -> CodeEdit {
    CodeEdit {
        changed: true,
        ..unchanged(text, start, end)
    }
}

/// Clamps a cursor coming from Slint to a valid char boundary of `text`.
/// The byte offset of character `col` in 0-based `line`; `None` past the
/// line's end (the mouse right of the code).
fn offset_at(text: &str, line: i32, col: i32) -> Option<usize> {
    let (line, col) = (usize::try_from(line).ok()?, usize::try_from(col).ok()?);
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let row = &text[start..text[start..].find('\n').map_or(text.len(), |n| start + n)];
    row.char_indices().nth(col).map(|(i, _)| start + i)
}

/// What the open project offers as a setting's value (classes, the selected
/// image's channels, the memory slots its pipelines use) - read when asked,
/// nothing kept.
fn value_sources(state: &UiState) -> assist::ValueSources {
    use evanalyzer_cfg::settings::modules::ModuleInstance;
    use evanalyzer_cfg::settings::pipeline_settings::StepContent;
    use std::collections::BTreeSet;
    fn walk(value: &serde_json::Value, kind: &str, out: &mut BTreeSet<u64>) {
        match value {
            serde_json::Value::Object(map) => {
                if map.len() == 1
                    && let Some(slot) = map.get(kind).and_then(|v| v.as_u64())
                {
                    out.insert(slot);
                    return;
                }
                map.values().for_each(|v| walk(v, kind, out));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, kind, out)),
            _ => {}
        }
    }
    let project = state.get_project();
    let classes = project
        .classification
        .classes()
        .iter()
        .map(|c| (c.id.to_string(), c.name.clone()))
        .collect();
    let channels = project
        .get_selected_image_series()
        .map(|series| {
            series
                .channels
                .iter()
                .map(|(idx, c)| {
                    (
                        idx.to_string(),
                        evanalyzer_app::project::utils::channel_display_name(&c.name, *idx),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let (mut memory, mut cache) = (BTreeSet::new(), BTreeSet::new());
    for step in project.pipelines.iter().flat_map(|p| p.steps.iter()) {
        if let StepContent::Command(command) = &step.content
            && let Ok(value) = serde_json::to_value(command)
        {
            walk(&value, "pipelineContext", &mut memory);
            walk(&value, "projectCache", &mut cache);
        }
    }
    let slots = memory
        .into_iter()
        .map(|n| {
            (
                format!("\"memory:{n}\""),
                "used in the pipelines".to_string(),
            )
        })
        .chain(
            cache
                .into_iter()
                .map(|n| (format!("\"cache:{n}\""), "project cache".to_string())),
        )
        .collect();
    let modules = project
        .modules
        .iter()
        .map(|m| {
            let instance = ModuleInstance {
                key: m.key.clone(),
                values: Default::default(),
            };
            assist::ModuleChoice {
                name: m.meta.name.clone(),
                description: m.meta.description.clone(),
                settings: evanalyzer_app::modules::module_parameters(&instance, &project.modules)
                    .unwrap_or_default(),
            }
        })
        .collect();
    assist::ValueSources {
        classes,
        channels,
        slots,
        modules,
        table: None,
    }
}

/// A hover card for Slint: the token's place as line and character columns.
fn hover_card(text: &str, h: assist::Hover) -> CodeHover {
    let line_start = text[..h.start].rfind('\n').map_or(0, |n| n + 1);
    let col_start = text[line_start..h.start].chars().count();
    let col_end = col_start + text[h.start..h.end].chars().count();
    let (value_start, value_end) = h.value.map_or((-1, -1), |(a, b)| (a as i32, b as i32));
    CodeHover {
        kind: if h.value.is_some() || !h.choices.is_empty() {
            2
        } else {
            1
        },
        line: text[..line_start].matches('\n').count() as i32,
        col_start: col_start as i32,
        col_end: col_end as i32,
        head_cols: h.head.lines().map(|l| l.chars().count()).max().unwrap_or(0) as i32,
        head_hl: highlight::highlight(&h.head).into(),
        head: h.head.into(),
        title: h.title.into(),
        problem: h.problem.into(),
        suggested: h.suggested.map_or(-1, |c| c as i32),
        doc: h.doc.into(),
        choices: ModelRc::new(VecModel::from(
            h.choices
                .into_iter()
                .map(SharedString::from)
                .collect::<Vec<_>>(),
        )),
        current: h.current.map_or(-1, |c| c as i32),
        value_start,
        value_end,
    }
}

fn to_offset(text: &str, cursor: i32) -> usize {
    let mut offset = (cursor.max(0) as usize).min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CodeEditorUse, CodeHighlight};

    #[test]
    fn cursor_from_slint_is_clamped_to_a_char_boundary() {
        assert_eq!(to_offset("ä", 1), 0);
        assert_eq!(to_offset("ab", 99), 2);
        assert_eq!(to_offset("ab", -3), 0);
    }

    fn attached_state() -> AppWindow {
        let ui = crate::editor::test_support::test_ui_window();
        CodeEditorController::new(ui.as_weak(), None).attach_callbacks();
        ui
    }

    #[test]
    fn attach_callbacks_without_a_window_does_nothing() {
        CodeEditorController::new(slint::Weak::default(), None).attach_callbacks();
    }

    #[test]
    fn the_editor_callbacks_highlight_check_structure_and_format_the_text() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();

        let shown = state.invoke_highlight("x = f(1)  # c".into());
        let expected: CodeHighlight = highlight::highlight("x = f(1)  # c").into();
        assert_eq!(shown, expected);

        let use_ = CodeEditorUse::PipelineScript;
        let ok = state.invoke_check("x = 1".into(), use_);
        assert!(ok.ok && ok.problems.row_count() == 0 && ok.status.is_empty());
        let bad = state.invoke_check("x = 1\ny = unknown".into(), use_);
        assert!(!bad.ok);
        let p = bad.problems.row_data(0).unwrap();
        assert_eq!((p.line, p.col, p.len), (1, 4, 7));
        assert!(bad.status.starts_with("Line 2: "), "{}", bad.status);

        let s = state.invoke_structure("if a:\n    b\n".into(), 99);
        assert_eq!(s.cursor_line, 2);
        assert_eq!(s.guides.row_count(), 1);

        assert_eq!(
            state.invoke_format("if x:\n\ty()   ".into()),
            format::format_script("if x:\n\ty()   ")
        );
    }

    #[test]
    fn the_editing_keys_change_the_text_or_leave_the_key_to_slint() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();

        let e = state.invoke_edit("x".into(), 0, 0, CodeAction::Indent);
        assert_eq!((e.text.as_str(), e.cursor, e.changed), ("    x", 4, true));
        let e = state.invoke_edit("    x".into(), 5, 5, CodeAction::Outdent);
        assert_eq!((e.text.as_str(), e.cursor), ("x", 1));
        let e = state.invoke_edit("if x:".into(), 5, 5, CodeAction::Newline);
        assert_eq!((e.text.as_str(), e.cursor), ("if x:\n    ", 10));
        let e = state.invoke_edit("f(\n    ".into(), 7, 7, CodeAction::CloseParen);
        assert_eq!(e.text, "f(\n)");
        let e = state.invoke_edit("a\n    ".into(), 6, 6, CodeAction::CloseBracket);
        assert_eq!(e.text, "a\n]");
        let e = state.invoke_edit("{\n    ".into(), 6, 6, CodeAction::CloseBrace);
        assert_eq!(e.text, "{\n}");
        let e = state.invoke_edit("a".into(), 0, 1, CodeAction::ToggleComment);
        assert_eq!((e.text.as_str(), e.anchor, e.cursor), ("# a", 0, 3));
        let e = state.invoke_edit("\tx".into(), 2, 2, CodeAction::Detab);
        assert_eq!((e.text.as_str(), e.cursor), ("    x", 5));

        // Left to the TextInput: Backspace inside code, Enter or a bracket
        // over a selection, nothing to detab.
        for (text, anchor, cursor, action) in [
            ("ab", 2, 2, CodeAction::Backspace),
            ("ab", 0, 2, CodeAction::Newline),
            ("ab", 0, 2, CodeAction::CloseParen),
            ("ab", 2, 2, CodeAction::Detab),
        ] {
            let e = state.invoke_edit(text.into(), anchor, cursor, action);
            assert!(!e.changed, "{action:?}");
            assert_eq!(
                (e.text.as_str(), e.anchor, e.cursor),
                (text, anchor, cursor)
            );
        }
    }

    #[test]
    fn the_signature_ignores_comments_blank_lines_and_spacing() {
        let a = "x = f(1, 2)\nif x:\n    y = 1\n";
        let same = "x=f( 1,2 )  # note\n\n# only a comment\nif x :\n    y =1";
        assert_eq!(code_signature(a), code_signature(same));
        // Indentation and values count.
        assert_ne!(
            code_signature(a),
            code_signature("x = f(1, 2)\nif x:\n    y = 1\ny = 2")
        );
        assert_ne!(
            code_signature(a),
            code_signature("x = f(1, 2)\nif x:\n    y = 2\n")
        );
        assert_ne!(
            code_signature("if a:\n    b\nc"),
            code_signature("if a:\n    b\n    c")
        );
        // Inside a string spacing counts.
        assert_ne!(code_signature("s = 'a b'"), code_signature("s = 'a  b'"));
    }

    #[test]
    fn a_run_errors_line_is_found() {
        assert_eq!(error_line("NameError: name 'x' is not defined (line 6)"), 6);
        assert_eq!(error_line("Script step, Line 12: boom"), 12);
        assert_eq!(error_line("no place"), 0);
        assert_eq!(error_line("the outline 3"), 0);
    }

    #[test]
    fn find_lists_matches_and_steps_through_them() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let found = state.invoke_find("ab Ab ab".into(), "ab".into(), false, false);
        assert_eq!(found.row_count(), 3);
        assert_eq!(
            state
                .invoke_find("ab Ab ab".into(), "ab".into(), true, false)
                .row_count(),
            2
        );

        let e = state.invoke_find_step("ab Ab ab".into(), "ab".into(), true, false, 0, 2, false);
        assert_eq!((e.anchor, e.cursor, e.changed), (6, 8, true));
        let e = state.invoke_find_step("ab".into(), "zz".into(), true, false, 1, 1, false);
        assert!(!e.changed);
    }

    #[test]
    fn replace_go_to_line_and_line_keys_reach_the_editor() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let text = "a1 b2 a3";
        let r = state.invoke_replace_all(text.into(), r"a(\d)".into(), true, true, "x$1".into(), 0);
        assert_eq!((r.edit.text.as_str(), r.count), ("x1 b2 x3", 2));
        let e = state.invoke_replace(text.into(), "a1".into(), true, false, "z".into(), 0, 2);
        assert_eq!(e.text, "z b2 a3");
        assert!(!state.invoke_find_error("(a".into(), true).is_empty());
        assert!(state.invoke_find_error("(a".into(), false).is_empty());
        assert_eq!(state.invoke_go_to_line("a\n  b".into(), 2), 4);

        let e = state.invoke_edit("a\nb".into(), 2, 2, CodeAction::MoveUp);
        assert_eq!((e.text.as_str(), e.changed), ("b\na", true));
        let e = state.invoke_edit("f".into(), 1, 1, CodeAction::OpenParen);
        assert_eq!((e.text.as_str(), e.cursor), ("f()", 2));
        // Before a word the bracket is left to the TextInput.
        assert!(
            !state
                .invoke_edit("x".into(), 0, 0, CodeAction::OpenParen)
                .changed
        );
    }

    #[test]
    fn f8_selects_the_next_problem() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let src = "a = nope\nb = nada\n";
        let use_ = CodeEditorUse::PipelineScript;
        let e = state.invoke_next_problem(src.into(), use_, 5);
        assert_eq!(&src[e.anchor as usize..e.cursor as usize], "nada");
        let e = state.invoke_next_problem("a = 1".into(), use_, 0);
        assert!(!e.changed);
    }

    #[test]
    fn undo_and_redo_go_through_the_tracked_steps() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        state.invoke_reset_history("a".into());
        state.invoke_track("a".into(), 1, true);
        state.invoke_track("a\n".into(), 2, false);
        let e = state.invoke_undo();
        assert_eq!((e.text.as_str(), e.cursor, e.changed), ("a", 1, true));
        assert!(!state.invoke_undo().changed);
        let e = state.invoke_redo();
        assert_eq!((e.text.as_str(), e.cursor), ("a\n", 2));
        assert!(!state.invoke_redo().changed);
    }

    #[test]
    fn completion_signature_f1_and_quick_fixes_reach_the_editor() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let text = "import evanalyzer as eva\nimg = eva.gauss";
        let items = state.invoke_complete(text.into(), text.len() as i32, false);
        let first = items.row_data(0).unwrap();
        assert_eq!(first.label, "gaussian_blur");
        let done = state.invoke_apply_completion(text.into(), first);
        assert!(done.changed);
        assert!(done.text.ends_with("img = eva.gaussian_blur()"));
        assert_eq!(done.cursor as usize, done.text.len() - 1);

        let sig = state.invoke_signature(done.text.clone(), done.cursor);
        assert_eq!(sig.head, "eva.gaussian_blur(");
        let doc = state.invoke_doc_at(done.text.clone(), done.cursor - 3);
        assert_eq!(doc.key, "cmd:gaussian_blur");
        assert!(doc.doc.contains("kernel_size"));

        let text = "import evanalyzer as eva\nx = gaussian_blur()";
        let fixes = state.invoke_fixes(
            text.into(),
            CodeEditorUse::PipelineScript,
            text.len() as i32,
        );
        let fix = fixes
            .iter()
            .find(|f| f.label == "Use `eva.gaussian_blur`")
            .unwrap();
        let done = state.invoke_apply_completion(text.into(), fix);
        assert_eq!(
            done.text,
            "import evanalyzer as eva\nx = eva.gaussian_blur()"
        );
        assert_eq!(
            state
                .invoke_fixes("x = 1".into(), CodeEditorUse::PipelineScript, 5)
                .row_count(),
            0
        );
    }

    #[test]
    fn a_hover_card_is_placed_by_line_and_column_and_a_choice_replaces_the_value() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let text = "import evanalyzer as eva\nimg = eva.morphological_command(op=\"erode\")\n";

        // On `morphological_command` (line 1, column 12): the function.
        let card = state.invoke_hover(text.into(), 1, 12, 80);
        assert_eq!(card.kind, 1);
        assert_eq!((card.line, card.col_start, card.col_end), (1, 10, 31));
        assert!(card.head.starts_with("eva.morphological_command("));

        // On the value: the choices, the set one, the bytes it replaces.
        let card = state.invoke_hover(text.into(), 1, 37, 80);
        assert_eq!(card.kind, 2);
        let choices: Vec<_> = card.choices.iter().collect();
        assert_eq!(choices[card.current as usize], "\"erode\"");
        let pick = choices.iter().find(|c| c.as_str() == "\"dilate\"").unwrap();
        let edit =
            state.invoke_put_text(text.into(), card.value_start, card.value_end, pick.clone());
        assert!(edit.text.contains("op=\"dilate\")"));

        // Past the end of a line, a blank line: nothing.
        assert_eq!(state.invoke_hover(text.into(), 0, 40, 80).kind, 0);
        assert_eq!(state.invoke_hover(text.into(), 2, 0, 80).kind, 0);
    }

    #[test]
    fn the_templates_of_a_pipeline_script_are_offered() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let shown = state.invoke_templates(CodeEditorUse::PipelineScript);
        assert_eq!(
            shown.row_count(),
            templates::templates(CodeEditorUse::PipelineScript).len()
        );
        assert!(shown.row_count() > 1);
        // Without the app's state, saving does nothing (no window, no file).
        state.invoke_save_as("x = 1".into(), "t".into());
        assert_eq!(state.get_notice(), "");
    }

    #[test]
    fn the_export_and_chart_editors_keep_an_undo_history_of_their_own() {
        let ui = attached_state();
        let export = ui.global::<crate::ExportEditorState>();
        export.invoke_reset_history("a".into());
        export.invoke_track("ab".into(), 2, false);
        let chart = ui.global::<crate::ScriptChartState>();
        chart.invoke_reset_history("x".into());
        chart.invoke_track("xy".into(), 2, false);

        let e = export.invoke_undo();
        assert_eq!((e.text.as_str(), e.changed), ("a", true));
        assert!(!export.invoke_undo().changed);
        assert_eq!(export.invoke_redo().text, "ab");
        assert!(!export.invoke_redo().changed);

        // The chart's history is not the export editor's.
        let e = chart.invoke_undo();
        assert_eq!((e.text.as_str(), e.changed), ("x", true));
        assert!(!chart.invoke_undo().changed);
        assert_eq!(chart.invoke_redo().text, "xy");
        assert!(!chart.invoke_redo().changed);
        // The main editor's history stays empty.
        assert!(!ui.global::<CodeEditorState>().invoke_undo().changed);
    }

    #[test]
    fn replace_all_without_a_match_leaves_the_text() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let r = state.invoke_replace_all("abc".into(), "zz".into(), true, false, "y".into(), 1);
        assert_eq!(r.count, 0);
        assert!(!r.edit.changed);
        assert_eq!((r.edit.text.as_str(), r.edit.cursor), ("abc", 1));
        let e = state.invoke_replace("abc".into(), "zz".into(), true, false, "y".into(), 0, 3);
        assert!(!e.changed);
    }

    #[test]
    fn the_bracket_quote_and_line_keys_edit_the_text() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        for (action, expected) in [
            (CodeAction::OpenBracket, "a = []"),
            (CodeAction::OpenBrace, "a = {}"),
            (CodeAction::DoubleQuote, "a = \"\""),
            (CodeAction::SingleQuote, "a = ''"),
        ] {
            let e = state.invoke_edit("a = ".into(), 4, 4, action);
            assert!(e.changed, "{action:?}");
            assert_eq!(e.text, expected, "{action:?}");
            assert_eq!(e.cursor, 5, "{action:?}");
        }
        let e = state.invoke_edit("a\nb".into(), 0, 0, CodeAction::MoveDown);
        assert_eq!((e.text.as_str(), e.changed), ("b\na", true));
        let e = state.invoke_edit("a\nb".into(), 0, 0, CodeAction::DuplicateLines);
        assert_eq!((e.text.as_str(), e.changed), ("a\na\nb", true));
        let e = state.invoke_edit("a\nb".into(), 0, 0, CodeAction::DeleteLines);
        assert_eq!((e.text.as_str(), e.changed), ("b", true));
        // A key the controller has no meaning for is left to the TextInput.
        let e = state.invoke_edit("ab".into(), 0, 2, CodeAction::Backspace);
        assert!(!e.changed);
    }

    #[test]
    fn a_chart_script_completes_the_tables_columns_and_has_no_savefig() {
        let ui = attached_state();
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Results);
        let chart = ui.global::<crate::ScriptChartState>();
        let column = |name: &str| crate::ScriptTableColumn {
            name: name.into(),
            cells: ModelRc::default(),
        };
        chart.set_table(ModelRc::new(VecModel::from(vec![
            column("area_px"),
            column("class"),
        ])));
        // A value ticked since the run, and one already in the table.
        chart.set_columns(ModelRc::new(VecModel::from(vec![
            SharedString::from("circularity"),
            SharedString::from("class"),
        ])));
        let state = ui.global::<CodeEditorState>();
        let text = "import pandas as pd\ndf = pd.read_csv(\"chart.csv\")\ndf[\"";
        let items = state.invoke_complete(text.into(), text.len() as i32, true);
        let labels: Vec<String> = items.iter().map(|i| i.label.to_string()).collect();
        assert_eq!(labels, ["area_px", "class", "circularity"]);

        // The chart's functions come from the export script's API, without
        // `savefig` (a chart is saved with *Save chart*).
        let text = "import matplotlib.pyplot as plt\nplt.savef";
        let items = state.invoke_complete(text.into(), text.len() as i32, true);
        assert!(
            items.iter().all(|i| i.label != "savefig"),
            "{:?}",
            items
                .iter()
                .map(|i| i.label.to_string())
                .collect::<Vec<_>>()
        );

        // The export script's editor (modal) is open: the export API.
        ui.global::<crate::ExportEditorState>().set_is_open(true);
        let text = "import pandas as pd\ndf = pd.read_csv(\"chart.csv\")\ndf[\"";
        let items = state.invoke_complete(text.into(), text.len() as i32, true);
        assert!(items.iter().all(|i| i.label != "circularity"));
    }

    #[test]
    fn a_pipeline_script_completes_the_projects_channels() {
        let ui = crate::editor::test_support::test_ui_window();
        let app_state = crate::editor::test_support::ui_state_with_window(
            &ui,
            crate::editor::test_support::project_with_one_image(),
        );
        CodeEditorController::new(ui.as_weak(), Some(app_state)).attach_callbacks();
        let state = ui.global::<CodeEditorState>();
        let text = "import evanalyzer as eva\neva.image_math(second_image_address=";
        let items = state.invoke_complete(text.into(), text.len() as i32, false);
        let labels: Vec<String> = items.iter().map(|i| i.label.to_string()).collect();
        assert!(
            labels.contains(&"\"scratchpad\"".to_string())
                && labels.contains(&"\"channel:0\"".to_string())
                && labels.contains(&"\"channel:1\"".to_string()),
            "{labels:?}"
        );
        let ch1 = items.iter().find(|i| i.label == "\"channel:1\"").unwrap();
        assert!(ch1.detail.contains("Ch1"), "{}", ch1.detail);
    }

    #[test]
    fn the_code_size_and_the_editors_width_are_saved_as_settings() {
        let ui = crate::editor::test_support::test_ui_window();
        let app_state = crate::editor::test_support::ui_state_with_window(&ui, Default::default());
        app_state.update_app_settings(|s| {
            s.editor.font_size = 15;
            s.editor.width = 640;
        });
        CodeEditorController::new(ui.as_weak(), Some(app_state.clone())).attach_callbacks();
        let state = ui.global::<CodeEditorState>();
        assert_eq!((state.get_font_size(), state.get_width_px()), (15, 640));

        state.invoke_font_size_changed(18);
        state.invoke_width_changed(900);
        let editor = app_state.load_app_settings().editor;
        assert_eq!((editor.font_size, editor.width), (18, 900));
        // Out of range values are clamped, not wrapped.
        state.invoke_font_size_changed(-4);
        state.invoke_width_changed(1_000_000);
        let editor = app_state.load_app_settings().editor;
        assert_eq!((editor.font_size, editor.width), (0, u16::MAX));
    }

    #[test]
    fn save_as_writes_a_python_file_in_the_projects_scripts_folder() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("scripts")).unwrap();
        let mut project = evanalyzer_app::project::ProjectWithRuntime::default();
        project.tmp_settings.current_project = Some(dir.path().join("p.evaproj"));
        let ui = crate::editor::test_support::test_ui_window();
        let app_state = crate::editor::test_support::ui_state_with_window(&ui, project);
        CodeEditorController::new(ui.as_weak(), Some(app_state)).attach_callbacks();
        let state = ui.global::<CodeEditorState>();
        state.invoke_save_as("x = 1\n".into(), "My Script".into());
        crate::helper::ui_thread::drain_ui_queue();
        let browser = ui.global::<crate::FileBrowserState>();
        assert!(browser.get_visible());
        // The dialog opens in the project's scripts folder.
        assert!(
            browser.get_current_path().ends_with("scripts"),
            "{}",
            browser.get_current_path()
        );
        let target = dir.path().join("scripts").join("mine.py");
        crate::editor::test_support::choose_file(&ui, &target);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !target.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let written = std::fs::read_to_string(&target).unwrap();
        assert!(written.contains("x = 1"), "{written}");
        assert_eq!(written, export::python_file("x = 1\n"));
    }
}

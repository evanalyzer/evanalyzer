//! # code_editor_controller
//!
//! Backs the code editor (`editor/code_editor_panel.slint`, R7): one editor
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
use crate::{AppWindow, CodeAction, CodeEdit, CodeEditorState, CodeRange, UiState};
use editing::Edit;
use log::{info, warn};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

const INDENT: &str = "    ";
const INDENT_WIDTH: usize = INDENT.len();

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
        state.on_check(|text, use_| check::to_slint(&check::problems(&text, use_)));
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

        state.on_find(|text, query, case_sensitive| {
            let found: Vec<CodeRange> = find::find_all(&text, &query, case_sensitive)
                .iter()
                .map(CodeRange::from)
                .collect();
            ModelRc::new(VecModel::from(found))
        });
        state.on_find_step(|text, query, case_sensitive, anchor, cursor, backwards| {
            let (anchor, cursor) = (to_offset(&text, anchor), to_offset(&text, cursor));
            let matches = find::find_all(&text, &query, case_sensitive);
            match find::step(&matches, anchor.min(cursor), anchor.max(cursor), backwards) {
                Some(i) => select(&text, matches[i].start, matches[i].end),
                None => unchanged(&text, anchor, cursor),
            }
        });
        state.on_next_problem(|text, use_, cursor| {
            let cursor = to_offset(&text, cursor);
            let problems = check::problems(&text, use_);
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

        // Built on first use, so an app that never opens the editor keeps
        // no table.
        let table: Rc<RefCell<Option<Vec<commands::Entry>>>> = Rc::default();
        state.on_filter_commands(move |query| {
            let mut table = table.borrow_mut();
            let entries = table.get_or_insert_with(commands::entries);
            ModelRc::new(VecModel::from(commands::table(entries, &query)))
        });
        state.on_insert_command(|text, cursor, key| {
            let cursor = to_offset(&text, cursor);
            let line = &text[editing::line_start(&text, cursor)..cursor];
            match commands::snippet(&key, line) {
                Some((snippet, at)) => changed(editing::insert(&text, cursor, &snippet, at)),
                None => unchanged(&text, cursor, cursor),
            }
        });
        state.on_templates(|use_| ModelRc::new(VecModel::from(templates::templates(use_))));

        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        state.on_save_as(move |text, title| {
            if let Some(app_state) = &app_state {
                save_as(app_state, ui_weak.clone(), text.to_string(), &title);
            }
        });
    }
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
        let exists = app_state.backend().files().stat(&scripts).ok().flatten().is_some();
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
        _ => None,
    };
    match done {
        Some(e) => changed(e),
        None => unchanged(text, anchor, cursor),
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
    use slint::Model as _;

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
    fn find_lists_matches_and_steps_through_them() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let found = state.invoke_find("ab Ab ab".into(), "ab".into(), false);
        assert_eq!(found.row_count(), 3);
        assert_eq!(
            state
                .invoke_find("ab Ab ab".into(), "ab".into(), true)
                .row_count(),
            2
        );

        let e = state.invoke_find_step("ab Ab ab".into(), "ab".into(), true, 0, 2, false);
        assert_eq!((e.anchor, e.cursor, e.changed), (6, 8, true));
        let e = state.invoke_find_step("ab".into(), "zz".into(), true, 1, 1, false);
        assert!(!e.changed);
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
    fn the_command_table_is_filtered_and_inserts_a_snippet_at_the_cursor() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();

        let all = state.invoke_filter_commands("".into());
        assert_eq!(
            all.iter().filter(|r| !r.header).count(),
            commands::entries().len()
        );
        let found = state.invoke_filter_commands("gauss".into());
        let blur = found.iter().find(|d| d.key == "cmd:gaussian_blur").unwrap();
        assert!(!blur.name.is_empty() && blur.call == "eva.gaussian_blur");
        assert!(blur.doc.contains("kernel_size"));

        let edit = state.invoke_insert_command("  ".into(), 2, "cmd:gaussian_blur".into());
        let (snippet, at) = commands::snippet("cmd:gaussian_blur", "  ").unwrap();
        assert_eq!(edit.text, format!("  {snippet}").as_str());
        assert_eq!(edit.cursor as usize, 2 + at);

        let edit = state.invoke_insert_command("abc".into(), 1, "cmd:no_such_command".into());
        assert_eq!((edit.text.as_str(), edit.cursor, edit.changed), ("abc", 1, false));
    }

    #[test]
    fn the_templates_of_a_pipeline_script_are_offered() {
        let ui = attached_state();
        let state = ui.global::<CodeEditorState>();
        let shown = state.invoke_templates(CodeEditorUse::PipelineScript);
        assert_eq!(shown.row_count(), templates::templates(CodeEditorUse::PipelineScript).len());
        assert!(shown.row_count() > 1);
        // Without the app's state, saving does nothing (no window, no file).
        state.invoke_save_as("x = 1".into(), "t".into());
        assert_eq!(state.get_notice(), "");
    }
}

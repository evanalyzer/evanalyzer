//! # check
//!
//! The code editor's live check: every problem the use's check finds,
//! placed for drawing - a bar at the line's left edge, a line under the
//! token, its message after the line, a mark on the scrollbar - and the
//! status line naming the first one. A pipeline script is recorded for it,
//! as for a run: that also says which commands it runs, and when.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{CodeCheck, CodeEditorUse, CodeLine, CodeProblem, UiState};
use evanalyzer_app::modules::script_outline::{self, ScriptLine};
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use slint::{ModelRc, VecModel};

/// One problem, placed: byte range, 0-based line, column and length in
/// characters (at least one, on one line).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Problem {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
    pub len: usize,
    pub message: String,
    /// Valid Python the app doesn't run (a warning colour, not an error's).
    pub unsupported: bool,
    /// The name meant, for a quick fix.
    pub suggestion: Option<String>,
    /// The line's length in characters (without trailing blanks): its
    /// message is drawn after it.
    pub line_len: usize,
}

impl From<&Problem> for CodeProblem {
    fn from(p: &Problem) -> Self {
        Self {
            start: p.start as i32,
            end: p.end as i32,
            line: p.line as i32,
            col: p.col as i32,
            len: p.len as i32,
            message: p.message.as_str().into(),
            unsupported: p.unsupported,
            line_len: p.line_len as i32,
            first_on_line: true,
        }
    }
}

/// What the check finds.
#[derive(Debug, Default)]
pub(super) struct Checked {
    /// In source order.
    pub problems: Vec<Problem>,
    /// What a pipeline script records; nothing with problems.
    pub commands: usize,
    pub lines: Vec<ScriptLine>,
}

/// Checks `src` for `use_` - a pipeline script with the open project's
/// modules and the edited step's values, as it would run.
pub(super) fn checked(src: &str, use_: CodeEditorUse, project: Option<&UiState>) -> Checked {
    let (found, commands, lines) = match (use_, project) {
        (CodeEditorUse::ExportScript | CodeEditorUse::ChartScript, _) => (
            evanalyzer_app::exports::internal_script::editor_problems(src),
            0,
            Vec::new(),
        ),
        (CodeEditorUse::PipelineScript, None) => {
            (evanalyzer_app::modules::script_problems(src), 0, Vec::new())
        }
        (CodeEditorUse::PipelineScript, Some(state)) => {
            let settings = ScriptSettings {
                source: src.to_string(),
                values: state.edited_script_values(),
            };
            let outline = script_outline::outline(&settings, &state.get_project().modules);
            (outline.problems, outline.commands, outline.lines)
        }
    };
    Checked {
        problems: placed(src, found),
        commands,
        lines,
    }
}

/// The problems of `src` for `use_`, in source order - where the project
/// isn't known (a Script step's card).
pub(super) fn problems(src: &str, use_: CodeEditorUse) -> Vec<Problem> {
    checked(src, use_, None).problems
}

fn placed(src: &str, found: Vec<evanalyzer_app::modules::ScriptProblem>) -> Vec<Problem> {
    let mut out: Vec<Problem> = found
        .into_iter()
        .map(|p| Problem {
            suggestion: p.suggestion,
            ..place(src, p.start, p.end, p.message, p.unsupported)
        })
        .collect();
    out.sort_by_key(|p| p.start);
    out
}

/// Places a problem at bytes `start..end` (clamped into `src`).
fn place(src: &str, start: usize, end: usize, message: String, unsupported: bool) -> Problem {
    let mut start = start.min(src.len());
    while !src.is_char_boundary(start) {
        start -= 1;
    }
    let line_start = src[..start].rfind('\n').map_or(0, |n| n + 1);
    let line_end = src[start..].find('\n').map_or(src.len(), |n| start + n);
    let end = end.clamp(start, line_end);
    let len = src.get(start..end).map_or(0, |s| s.chars().count());
    Problem {
        start,
        end,
        line: src[..start].matches('\n').count(),
        col: src[line_start..start].chars().count(),
        len: len.max(1),
        message,
        unsupported,
        suggestion: None,
        line_len: src[line_start..line_end].trim_end().chars().count(),
    }
}

/// The status line: the first problem with its line, and how many more.
pub(super) fn status(problems: &[Problem]) -> String {
    let Some(first) = problems.first() else {
        return String::new();
    };
    let more = match problems.len() - 1 {
        0 => String::new(),
        1 => " (1 more problem, F8)".to_string(),
        n => format!(" ({n} more problems, F8)"),
    };
    format!("Line {}: {}{more}", first.line + 1, first.message)
}

/// The problem after the cursor (F8), wrapping around to the first.
pub(super) fn next_problem(problems: &[Problem], cursor: usize) -> Option<&Problem> {
    problems
        .iter()
        .find(|p| p.start > cursor)
        .or(problems.first())
}

/// The editor's head: what a run of the script is.
fn summary(commands: usize) -> String {
    match commands {
        0 => String::new(),
        1 => "Records 1 command".to_string(),
        n => format!("Records {n} commands"),
    }
}

pub(super) fn to_slint(found: &Checked) -> CodeCheck {
    use evanalyzer_app::modules::CommandPhase;
    let problems = &found.problems;
    let lines: Vec<CodeLine> = found
        .lines
        .iter()
        .map(|l| CodeLine {
            line: l.line as i32,
            phase: match l.phase {
                CommandPhase::Tile => 0,
                CommandPhase::WholeImage => 1,
                CommandPhase::Dataset => 2,
            },
            utility: l.utility,
            runs_before: l.runs_before.unwrap_or(0) as i32,
        })
        .collect();
    let shown: Vec<CodeProblem> = problems
        .iter()
        .enumerate()
        .map(|(i, p)| CodeProblem {
            first_on_line: i == 0 || problems[i - 1].line != p.line,
            ..CodeProblem::from(p)
        })
        .collect();
    CodeCheck {
        ok: problems.is_empty(),
        status: status(problems).into(),
        problems: ModelRc::new(VecModel::from(shown)),
        summary: summary(found.commands).into(),
        lines: ModelRc::new(VecModel::from(lines)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USE: CodeEditorUse = CodeEditorUse::PipelineScript;

    #[test]
    fn a_valid_script_has_no_problems() {
        assert!(problems("a = 1\nprint(a)", USE).is_empty());
        assert_eq!(status(&[]), "");
    }

    #[test]
    fn every_problem_is_placed_on_its_token() {
        let src = "import evanalyzer as eva\nä = undefined_name\nb = also_unknown\n";
        let found = problems(src, USE);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].line, found[0].col, found[0].len), (1, 4, 14));
        assert_eq!(&src[found[0].start..found[0].end], "undefined_name");
        assert_eq!((found[1].line, found[1].col), (2, 4));
        assert!(!found[0].unsupported);
        assert!(
            status(&found).starts_with("Line 2: ")
                && status(&found).ends_with("(1 more problem, F8)"),
            "{}",
            status(&found)
        );
    }

    #[test]
    fn a_checked_script_says_what_it_records() {
        use evanalyzer_app::modules::CommandPhase;
        use slint::Model as _;
        let line = |line, phase, runs_before| ScriptLine {
            line,
            phase,
            utility: false,
            runs_before,
        };
        let shown = to_slint(&Checked {
            problems: Vec::new(),
            commands: 2,
            lines: vec![
                line(2, CommandPhase::WholeImage, None),
                line(3, CommandPhase::Tile, Some(2)),
            ],
        });
        assert_eq!(shown.summary, "Records 2 commands");
        let lines: Vec<(i32, i32, i32)> = shown
            .lines
            .iter()
            .map(|l| (l.line, l.phase, l.runs_before))
            .collect();
        assert_eq!(lines, [(2, 1, 0), (3, 0, 2)]);
        assert_eq!(summary(1), "Records 1 command");
        assert_eq!(summary(0), "");
    }

    #[test]
    fn params_and_commands_are_checked_too() {
        let src = "import evanalyzer as eva\nstart = eva.param(100)\nn = eva.param(1 + 1)";
        let found = problems(src, USE);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);
        assert!(
            found[0].message.contains("plain value"),
            "{}",
            found[0].message
        );
    }

    #[test]
    fn a_construct_the_app_does_not_run_is_marked_unsupported() {
        let found = problems("@decorator\ndef f():\n    pass\n", USE);
        assert!(found.iter().any(|p| p.unsupported), "{found:?}");
    }

    #[test]
    fn a_syntax_error_at_the_end_still_gets_a_mark() {
        let found = problems("x = ", USE);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 0);
        assert!(found[0].len >= 1);
    }

    #[test]
    fn f8_goes_to_the_next_problem_and_wraps() {
        let p = |start| place("aaaa\nbbbb", start, start + 1, String::new(), false);
        let all = [p(1), p(6)];
        assert_eq!(next_problem(&all, 0).map(|p| p.start), Some(1));
        assert_eq!(next_problem(&all, 1).map(|p| p.start), Some(6));
        assert_eq!(next_problem(&all, 7).map(|p| p.start), Some(1));
        assert_eq!(next_problem(&[], 0), None);
    }

    #[test]
    fn a_problem_spanning_lines_is_cut_at_its_line_end() {
        let p = place("ab\ncd", 1, 5, String::new(), false);
        assert_eq!((p.line, p.col, p.len, p.end), (0, 1, 1, 2));
    }
}

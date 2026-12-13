//! # card
//!
//! What a Script step's card shows of its script: the comment it starts
//! with as a sentence, its first lines as the editor draws them, and the
//! check's result (the same check as the editor's).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{check, highlight};
use crate::{CodeCard, CodeEditorUse, CodeProblem};
use slint::{ModelRc, VecModel};

/// Code lines a card shows at most.
const MAX_LINES: usize = 12;

#[derive(Debug, PartialEq)]
struct Parts<'a> {
    /// The text of the comment the script starts with, on one line.
    description: String,
    /// The lines shown, and the 0-based line the first one is.
    shown: Vec<&'a str>,
    first: usize,
    /// All lines, without blank ones at the end.
    total: usize,
}

fn parts(source: &str) -> Parts<'_> {
    let lines: Vec<&str> = source.trim_end().lines().collect();
    // "#!..." and "# --- Section ---" are no description.
    let is_text = |line: &&&str| {
        line.strip_prefix('#')
            .is_some_and(|text| !text.starts_with(['!', '#']) && !text.contains("---"))
    };
    let comments = lines.iter().take_while(is_text).count();
    let description = lines[..comments]
        .iter()
        .map(|l| l[1..].trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let first = lines[comments..]
        .iter()
        .position(|l| !l.trim().is_empty())
        .map_or(lines.len(), |blank| comments + blank);
    Parts {
        description,
        shown: lines[first..].iter().copied().take(MAX_LINES).collect(),
        first,
        total: lines.len(),
    }
}

pub(super) fn card(source: &str) -> CodeCard {
    let parts = parts(source);
    let code = parts.shown.join("\n");
    let last = parts.first + parts.shown.len();
    let problems = check::problems(source, CodeEditorUse::PipelineScript);
    let marks: Vec<CodeProblem> = problems
        .iter()
        .filter(|p| (parts.first..last).contains(&p.line))
        .map(|p| {
            let mut mark = CodeProblem::from(p);
            mark.line -= parts.first as i32;
            mark
        })
        .collect();
    let numbers: Vec<String> = (parts.first + 1..=last).map(|n| n.to_string()).collect();
    let mut highlight = highlight::highlight(&code);
    highlight.line_numbers = numbers.join("\n");
    let more = parts.total - last;
    CodeCard {
        description: parts.description.into(),
        highlight: highlight.into(),
        code: code.into(),
        first_line: parts.first as i32 + 1,
        lines: parts.shown.len() as i32,
        ok: problems.is_empty(),
        problem_line: problems.first().map_or(0, |p| p.line as i32 + 1),
        status: match problems.first() {
            Some(p) => format!("Line {}: {}", p.line + 1, p.message),
            None if parts.total == 0 => "Empty script".into(),
            None if parts.total == 1 => "1 line".into(),
            None if more > 0 => format!("{} lines, {more} more not shown", parts.total),
            None => format!("{} lines", parts.total),
        }
        .into(),
        problems: ModelRc::new(VecModel::from(marks)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn the_first_comment_is_the_description_and_the_numbers_stay() {
        let c =
            card("# Smooths the image,\n# twice.\n\nimport evanalyzer as eva\neva.fill_holes()\n");
        assert_eq!(c.description, "Smooths the image, twice.");
        assert_eq!(c.code, "import evanalyzer as eva\neva.fill_holes()");
        assert_eq!(c.highlight.line_numbers, "4\n5");
        assert_eq!((c.first_line, c.lines), (4, 2));
        assert_eq!(c.status, "5 lines");
        assert!(c.ok);
    }

    #[test]
    fn a_long_script_is_cut_and_says_so() {
        let source = format!(
            "import evanalyzer as eva\n{}",
            "eva.fill_holes()\n".repeat(19)
        );
        let c = card(&source);
        assert_eq!(c.lines, 12);
        assert_eq!(c.status, "20 lines, 8 more not shown");
    }

    #[test]
    fn a_problem_is_on_its_line_also_below_a_description() {
        let c = card("# Blur.\nimport evanalyzer as eva\neva.blur(img=\"None\", kernel_size=3)\n");
        assert!(!c.ok);
        assert_eq!(c.problem_line, 3);
        assert!(c.status.starts_with("Line 3: "), "{}", c.status);
        assert_eq!(c.problems.row_data(0).unwrap().line, 1);
    }

    #[test]
    fn nothing_and_only_comments_are_fine() {
        assert_eq!(card("").status, "Empty script");
        let c = card("# Only a note\n");
        assert_eq!((c.description.as_str(), c.lines), ("Only a note", 0));
        assert_eq!(card("# --- Section ---\n").description, "");
    }
}

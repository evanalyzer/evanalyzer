//! # format
//!
//! *Format* (Ctrl+Shift+F) in the code editor: tidies whitespace without
//! changing what the script means - Python's indentation is its structure,
//! so nothing is reflowed.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::INDENT_WIDTH;
use super::lexer::{string_continuation_lines, tokenize};

/// Leading tabs become four spaces each, trailing whitespace goes, runs of
/// more than two blank lines become two, and the text ends with a single
/// newline. Lines inside triple-quoted strings are kept exactly as they are.
pub(super) fn format_script(src: &str) -> String {
    let tokens = tokenize(src);
    let inside = string_continuation_lines(src, &tokens);
    let mut out: Vec<String> = Vec::new();
    let mut blank_run = usize::MAX; // drops leading blank lines

    for (n, line) in src.split('\n').enumerate() {
        let ends_inside_string = inside.get(n + 1).copied().unwrap_or(false);
        if inside[n] {
            out.push(line.to_string());
            blank_run = 0;
            continue;
        }
        let line = if ends_inside_string {
            line
        } else {
            line.trim_end()
        };
        if line.is_empty() {
            if blank_run < 2 {
                out.push(String::new());
            }
            blank_run = blank_run.saturating_add(1);
            continue;
        }
        let body = line.trim_start_matches([' ', '\t']);
        let indent: usize = line[..line.len() - body.len()]
            .chars()
            .map(|c| if c == '\t' { INDENT_WIDTH } else { 1 })
            .sum();
        out.push(format!("{}{body}", " ".repeat(indent)));
        blank_run = 0;
    }

    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    if out.is_empty() {
        return String::new();
    }
    let mut formatted = out.join("\n");
    formatted.push('\n');
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_keeps_indentation_and_tidies_whitespace() {
        let src = "\n\nif a:   \n\tb = [\n        1,\n    ]\n\n\n\n\nprint(b)";
        assert_eq!(
            format_script(src),
            "if a:\n    b = [\n        1,\n    ]\n\n\nprint(b)\n"
        );
    }

    #[test]
    fn format_keeps_multi_line_strings_verbatim() {
        let src = "s = \"\"\"a  \n\tb  \n\n\n\nc\"\"\"\n# x  \n";
        assert_eq!(
            format_script(src),
            "s = \"\"\"a  \n\tb  \n\n\n\nc\"\"\"\n# x\n"
        );
    }

    #[test]
    fn format_is_idempotent() {
        let once = format_script("def f(x):\n\tif x:\n\t\treturn [1,\n2]\n\n\n\n");
        assert_eq!(format_script(&once), once);
    }
}

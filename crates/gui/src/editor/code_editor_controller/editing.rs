//! # editing
//!
//! The code editor's editing keys for Python (R8): Tab / Shift+Tab on a line
//! or a selected block, Backspace at an indent, Enter keeping and extending
//! the indentation, closing brackets, Ctrl+/ comments and tabs that came in
//! by pasting. Each takes the text with its selection (`anchor`..`cursor`,
//! UTF-8 byte offsets as Slint's `TextInput` reports them) and gives the new
//! text with its new selection; `None` leaves the key to the `TextInput`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::lexer::{TokenKind, tokenize};
use super::{INDENT, INDENT_WIDTH};

#[derive(Debug, PartialEq)]
pub(super) struct Edit {
    pub text: String,
    pub anchor: usize,
    pub cursor: usize,
}

impl Edit {
    /// `text` with the cursor at `cursor`, nothing selected.
    pub fn at(text: String, cursor: usize) -> Self {
        Edit {
            text,
            anchor: cursor,
            cursor,
        }
    }
}

/// Simple statements after which the next line goes one level back.
const BLOCK_ENDERS: &[&str] = &["return", "pass", "break", "continue", "raise"];

pub(super) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |n| n + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |n| at + n)
}

/// Number of blanks at the start of `line`.
fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

pub(super) fn insert(
    text: &str,
    cursor: usize,
    insertion: &str,
    cursor_in_insertion: usize,
) -> Edit {
    let mut out = String::with_capacity(text.len() + insertion.len());
    out.push_str(&text[..cursor]);
    out.push_str(insertion);
    out.push_str(&text[cursor..]);
    Edit::at(out, cursor + cursor_in_insertion)
}

/// The lines a selection touches, as the byte range from its first line's
/// start to its last line's end; a selection ending at a line start does
/// not take that line.
fn selected_lines(text: &str, anchor: usize, cursor: usize) -> (usize, usize) {
    let (lo, hi) = (anchor.min(cursor), anchor.max(cursor));
    let hi = if hi > lo && line_start(text, hi) == hi {
        hi - 1
    } else {
        hi
    };
    (line_start(text, lo), line_end(text, hi))
}

/// Rewrites each line of the selection with `f`. With a selection the
/// whole lines are selected afterwards (in the selection's direction);
/// without, the cursor stays on its character via `shift`, which maps the
/// cursor's byte column in the old line to the new one.
fn map_lines(
    text: &str,
    anchor: usize,
    cursor: usize,
    f: impl Fn(&str) -> String,
    shift: impl Fn(&str, usize) -> usize,
) -> Edit {
    let (start, end) = selected_lines(text, anchor, cursor);
    let block: Vec<String> = text[start..end].split('\n').map(&f).collect();
    let block = block.join("\n");
    let mut out = String::with_capacity(text.len() + block.len());
    out.push_str(&text[..start]);
    out.push_str(&block);
    out.push_str(&text[end..]);
    if anchor != cursor {
        let new_end = start + block.len();
        let (anchor, cursor) = if cursor >= anchor {
            (start, new_end)
        } else {
            (new_end, start)
        };
        return Edit {
            text: out,
            anchor,
            cursor,
        };
    }
    let cursor = start + shift(&text[start..end], cursor - start);
    Edit::at(out, cursor)
}

/// Tab: without a selection spaces up to the next multiple of four columns;
/// with one every non-blank selected line goes one level deeper.
pub(super) fn indent(text: &str, anchor: usize, cursor: usize) -> Edit {
    if anchor == cursor {
        let column = text[line_start(text, cursor)..cursor].chars().count();
        let spaces = " ".repeat(INDENT_WIDTH - column % INDENT_WIDTH);
        return insert(text, cursor, &spaces, spaces.len());
    }
    map_lines(
        text,
        anchor,
        cursor,
        |l| {
            if l.trim().is_empty() {
                l.to_string()
            } else {
                format!("{INDENT}{l}")
            }
        },
        |_, col| col,
    )
}

/// Shift+Tab: the cursor's line, or every selected line, one level back.
pub(super) fn outdent(text: &str, anchor: usize, cursor: usize) -> Edit {
    let removed = |l: &str| leading_spaces(l).min(INDENT_WIDTH);
    map_lines(
        text,
        anchor,
        cursor,
        |l| l[removed(l)..].to_string(),
        |l, col| col - col.min(removed(l)),
    )
}

/// Backspace with only blanks before the cursor: back to the previous
/// multiple of four columns. `None` anywhere else.
pub(super) fn backspace(text: &str, cursor: usize) -> Option<Edit> {
    let start = line_start(text, cursor);
    let before = &text[start..cursor];
    if before.is_empty() || !before.bytes().all(|b| b == b' ') {
        return None;
    }
    let remove = (before.len() - 1) % INDENT_WIDTH + 1;
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..cursor - remove]);
    out.push_str(&text[cursor..]);
    Some(Edit::at(out, cursor - remove))
}

/// Enter: keeps the current line's indentation, one level deeper after a
/// `:` (a block) or an opening bracket, one level back after `return`,
/// `pass`, `break`, `continue` and `raise`. Between a pair like `(|)` the
/// closer moves to its own line, back at the outer indentation.
pub(super) fn newline(text: &str, cursor: usize) -> Edit {
    let start = line_start(text, cursor);
    let before = &text[start..cursor];
    let mut base: String = before
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let first_word = before
        .trim_start()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    if BLOCK_ENDERS.contains(&first_word) {
        base.truncate(base.len().saturating_sub(INDENT_WIDTH));
        return insert(text, cursor, &format!("\n{base}"), 1 + base.len());
    }
    let opener = before.trim_end().chars().last();
    let opens = matches!(opener, Some('{' | '(' | '[' | ':'));
    if !opens {
        return insert(text, cursor, &format!("\n{base}"), 1 + base.len());
    }
    let inner = format!("\n{base}{INDENT}");
    let closes_pair = matches!(
        (opener, text[cursor..].chars().next()),
        (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']'))
    );
    if closes_pair {
        insert(text, cursor, &format!("{inner}\n{base}"), inner.len())
    } else {
        insert(text, cursor, &inner, inner.len())
    }
}

/// A closing bracket typed on a line with only blanks before the cursor
/// first removes one indentation level.
pub(super) fn close_bracket(text: &str, cursor: usize, bracket: char) -> Edit {
    let start = line_start(text, cursor);
    let before = &text[start..cursor];
    if before.is_empty() || !before.chars().all(|c| c == ' ') {
        let s = bracket.to_string();
        return insert(text, cursor, &s, s.len());
    }
    let remove = before.len().min(INDENT_WIDTH);
    let mut out = String::with_capacity(text.len() + 1);
    out.push_str(&text[..cursor - remove]);
    out.push(bracket);
    out.push_str(&text[cursor..]);
    Edit::at(out, cursor - remove + bracket.len_utf8())
}

/// Ctrl+/: comments the selected lines (or the cursor's line) out with `# `
/// at their smallest indentation - or, when every non-blank one already is
/// a comment, takes the `#` (and one blank after it) away. `None` when all
/// the lines are blank.
pub(super) fn toggle_comment(text: &str, anchor: usize, cursor: usize) -> Option<Edit> {
    let (start, end) = selected_lines(text, anchor, cursor);
    let code: Vec<&str> = text[start..end]
        .split('\n')
        .filter(|l| !l.trim().is_empty())
        .collect();
    let at = code.iter().map(|l| leading_spaces(l)).min()?;
    if code.iter().all(|l| l.trim_start().starts_with('#')) {
        // Where the `#` is and how many bytes go: `#` plus one blank.
        let marker = |l: &str| {
            let hash = leading_spaces(l);
            let gone = if l[hash + 1..].starts_with(' ') { 2 } else { 1 };
            (hash, gone)
        };
        return Some(map_lines(
            text,
            anchor,
            cursor,
            |l| {
                if l.trim().is_empty() {
                    return l.to_string();
                }
                let (hash, gone) = marker(l);
                format!("{}{}", &l[..hash], &l[hash + gone..])
            },
            |l, col| {
                if l.trim().is_empty() {
                    return col;
                }
                let (hash, gone) = marker(l);
                if col <= hash {
                    col
                } else {
                    (col.saturating_sub(gone)).max(hash)
                }
            },
        ));
    }
    Some(map_lines(
        text,
        anchor,
        cursor,
        |l| {
            if l.trim().is_empty() {
                l.to_string()
            } else {
                format!("{}# {}", &l[..at], &l[at..])
            }
        },
        |l, col| {
            if l.trim().is_empty() || col < at {
                col
            } else {
                col + 2
            }
        },
    ))
}

/// Tabs that came in by pasting become blanks: at a line's start four per
/// tab (as *Format* does), elsewhere up to the next multiple of four
/// columns. Tabs inside strings are part of the value and stay. `None`
/// when there is no tab to change.
pub(super) fn detab(text: &str, cursor: usize) -> Option<Edit> {
    if !text.contains('\t') {
        return None;
    }
    let tokens = tokenize(text);
    let in_string = |at: usize| {
        tokens
            .iter()
            .any(|t| t.kind == TokenKind::String && t.start <= at && at < t.end)
    };
    let mut out = String::with_capacity(text.len() + 16);
    let mut new_cursor = cursor;
    let mut column = 0;
    let mut changed = false;
    for (at, c) in text.char_indices() {
        if c == '\t' && !in_string(at) {
            let spaces = INDENT_WIDTH - column % INDENT_WIDTH;
            out.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
            if at < cursor {
                new_cursor += spaces - 1;
            }
            changed = true;
            continue;
        }
        out.push(c);
        column = if c == '\n' { 0 } else { column + 1 };
    }
    changed.then(|| Edit::at(out, new_cursor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(text: &str, anchor: usize, cursor: usize) -> Edit {
        Edit {
            text: text.into(),
            anchor,
            cursor,
        }
    }

    #[test]
    fn indent_goes_to_next_tab_stop() {
        assert_eq!(indent("ab", 2, 2), Edit::at("ab  ".into(), 4));
        assert_eq!(indent("x\n", 2, 2), Edit::at("x\n    ".into(), 6));
    }

    #[test]
    fn indent_with_a_selection_moves_the_block_and_selects_its_lines() {
        // From inside "a" to inside "c": three lines, the blank one stays.
        assert_eq!(indent("a\n\nc\nd", 0, 4), sel("    a\n\n    c\nd", 0, 12));
        // Selected backwards, ending at the start of "d": "d" is not taken.
        assert_eq!(indent("a\nb\nd", 4, 1), sel("    a\n    b\nd", 11, 0));
    }

    #[test]
    fn outdent_takes_at_most_one_level_back() {
        assert_eq!(outdent("      x", 7, 7), Edit::at("  x".into(), 3));
        assert_eq!(outdent("  x", 1, 1), Edit::at("x".into(), 0));
        assert_eq!(outdent("x", 1, 1), Edit::at("x".into(), 1));
        assert_eq!(outdent("    a\n  b\nc", 0, 9), sel("a\nb\nc", 0, 3));
    }

    #[test]
    fn backspace_at_an_indent_goes_back_one_level() {
        assert_eq!(backspace("        ", 8), Some(Edit::at("    ".into(), 4)));
        assert_eq!(
            backspace("x\n      ", 8),
            Some(Edit::at("x\n    ".into(), 6))
        );
        assert_eq!(backspace("    x", 5), None);
        assert_eq!(backspace("x", 0), None);
    }

    #[test]
    fn newline_keeps_and_extends_indentation() {
        assert_eq!(newline("    a", 5), Edit::at("    a\n    ".into(), 10));
        assert_eq!(newline("if a:", 5), Edit::at("if a:\n    ".into(), 10));
    }

    #[test]
    fn newline_after_return_goes_one_level_back() {
        assert_eq!(
            newline("def f():\n    return 1", 21),
            Edit::at("def f():\n    return 1\n".into(), 22)
        );
        assert_eq!(
            newline("        pass", 12),
            Edit::at("        pass\n    ".into(), 17)
        );
        // `returned` is a name, not the statement.
        assert_eq!(
            newline("    returned = 1", 16),
            Edit::at("    returned = 1\n    ".into(), 21)
        );
    }

    #[test]
    fn newline_between_brackets_moves_closer_down() {
        let edit = newline("  f([])", 5);
        assert_eq!(edit.text, "  f([\n      \n  ])");
        assert_eq!(edit.cursor, 12);
    }

    #[test]
    fn close_bracket_dedents_blank_line() {
        assert_eq!(
            close_bracket("f(\n        ", 11, ')'),
            Edit::at("f(\n    )".into(), 8)
        );
        assert_eq!(close_bracket("f(a", 3, ')'), Edit::at("f(a)".into(), 4));
    }

    #[test]
    fn toggle_comment_comments_lines_at_their_smallest_indent() {
        assert_eq!(
            toggle_comment("    a = 1", 6, 6),
            Some(Edit::at("    # a = 1".into(), 8))
        );
        assert_eq!(
            toggle_comment("if x:\n    y\n\nz", 0, 12),
            Some(sel("# if x:\n#     y\n\nz", 0, 15))
        );
    }

    #[test]
    fn toggle_comment_uncomments_when_every_line_is_a_comment() {
        assert_eq!(
            toggle_comment("    # a = 1", 10, 10),
            Some(Edit::at("    a = 1".into(), 8))
        );
        assert_eq!(toggle_comment("#a\n# b", 0, 5), Some(sel("a\nb", 0, 3)));
        // A mix of code and comments gets commented.
        assert_eq!(toggle_comment("# a\nb", 0, 5).unwrap().text, "# # a\n# b");
        assert_eq!(toggle_comment("   \n", 0, 0), None);
    }

    #[test]
    fn detab_turns_pasted_tabs_into_blanks_but_not_in_strings() {
        assert_eq!(
            detab("if x:\n\ty = '\t'\n", 8),
            Some(Edit::at("if x:\n    y = '\t'\n".into(), 11))
        );
        assert_eq!(detab("ab\tc", 4), Some(Edit::at("ab  c".into(), 5)));
        assert_eq!(detab("'\t'", 0), None);
        assert_eq!(detab("x", 0), None);
    }
}

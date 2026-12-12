//! # structure
//!
//! What the code editor draws to show a script's blocks (R9): one indent
//! guide per level, the guide of the cursor's block highlighted, and a faint
//! end-of-block marker (`╰ for lane in lanes`) after each block: on the
//! blank line after it at the header's indentation, or - with no blank line
//! there - behind the block's last line. And the bracket at the cursor with
//! its partner (R32). Only drawn, never part of the text.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::INDENT_WIDTH;
use super::lexer::{TokenKind, string_continuation_lines, tokenize};
use crate::{CodeGuide, CodeMarker, CodeRange, CodeStructure};
use slint::{ModelRc, VecModel};

/// A marker behind a block's last line needs a block of at least this
/// many lines (behind a one-liner it is clutter); on a blank line after
/// the block every block gets one.
const INLINE_MIN_LINES: usize = 3;
/// Longest header text in a marker, in characters.
const MARKER_MAX_CHARS: usize = 40;

/// A vertical guide: lines `first..=last` (0-based) at column `col`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Guide {
    pub first: usize,
    pub last: usize,
    pub col: usize,
    pub active: bool,
}

/// End-of-block marker drawn on `line` from column `col`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Marker {
    pub line: usize,
    pub col: usize,
    pub text: String,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Structure {
    pub guides: Vec<Guide>,
    pub markers: Vec<Marker>,
    /// 0-based line of the cursor.
    pub cursor_line: usize,
    /// 0-based column of the cursor (characters into its line).
    pub cursor_col: usize,
    /// Number of lines of the text.
    pub lines: usize,
    /// Only blanks: the editor offers the templates.
    pub empty: bool,
    /// The bracket at the cursor and its partner: (line, column), 0-based.
    pub brackets: Vec<(usize, usize)>,
}

impl From<Structure> for CodeStructure {
    fn from(s: Structure) -> Self {
        let guides: Vec<CodeGuide> = s
            .guides
            .into_iter()
            .map(|g| CodeGuide {
                line: g.first as i32,
                lines: (g.last + 1 - g.first) as i32,
                col: g.col as i32,
                active: g.active,
            })
            .collect();
        let markers: Vec<CodeMarker> = s
            .markers
            .into_iter()
            .map(|m| CodeMarker {
                line: m.line as i32,
                col: m.col as i32,
                text: m.text.into(),
            })
            .collect();
        Self {
            guides: ModelRc::new(VecModel::from(guides)),
            markers: ModelRc::new(VecModel::from(markers)),
            cursor_line: s.cursor_line as i32,
            cursor_col: s.cursor_col as i32,
            lines: s.lines as i32,
            empty: s.empty,
            brackets: ModelRc::new(VecModel::from(
                s.brackets
                    .into_iter()
                    .map(|(line, col)| CodeRange {
                        start: 0,
                        end: 0,
                        line: line as i32,
                        col: col as i32,
                        len: 1,
                    })
                    .collect::<Vec<_>>(),
            )),
        }
    }
}

/// Per line: the code of it (without a trailing comment and blanks) when it
/// is code, `None` for blank lines, comment-only lines and lines inside a
/// multi-line string.
fn code_lines(src: &str) -> Vec<Option<&str>> {
    let tokens = tokenize(src);
    let inside = string_continuation_lines(src, &tokens);
    let mut comments = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Comment)
        .peekable();
    let mut out = Vec::new();
    let mut start = 0;
    for (n, line) in src.split('\n').enumerate() {
        let end = start + line.len();
        let mut code = line;
        while let Some(c) = comments.next_if(|c| c.start < end) {
            if c.start >= start {
                code = &src[start..c.start];
            }
        }
        let code = code.trim_end();
        out.push((!inside[n] && !code.trim().is_empty()).then_some(code));
        start = end + 1;
    }
    out
}

/// The guides, markers and cursor line of `src` with the cursor at byte
/// `cursor`.
pub(super) fn structure(src: &str, cursor: usize) -> Structure {
    let lines = code_lines(src);
    let indent = |code: &str| -> usize {
        code.chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { INDENT_WIDTH } else { 1 })
            .sum::<usize>()
            / INDENT_WIDTH
    };
    // Levels of the code lines; a line that isn't code takes the smaller of
    // its neighbours', so guides run through blank lines inside a block but
    // not past its end.
    let code_level: Vec<Option<usize>> = lines.iter().map(|l| l.map(indent)).collect();
    let mut level = vec![0; lines.len()];
    let mut next = 0;
    for n in (0..lines.len()).rev() {
        if let Some(l) = code_level[n] {
            next = l;
        }
        level[n] = code_level[n].unwrap_or(next);
    }
    let mut prev = 0;
    for n in 0..lines.len() {
        match code_level[n] {
            Some(l) => prev = l,
            None => level[n] = level[n].min(prev),
        }
    }

    // Open guides: the first line of each level's current run.
    let mut open: Vec<usize> = Vec::new();
    let mut guides = Vec::new();
    let close = |open: &mut Vec<usize>, to: usize, last: usize, guides: &mut Vec<Guide>| {
        while open.len() > to {
            let first = open.pop().unwrap_or(0);
            guides.push(Guide {
                first,
                last,
                col: open.len() * INDENT_WIDTH,
                active: false,
            });
        }
    };
    for (n, &l) in level.iter().enumerate() {
        close(&mut open, l, n.saturating_sub(1), &mut guides);
        while open.len() < l {
            open.push(n);
        }
    }
    close(&mut open, 0, lines.len().saturating_sub(1), &mut guides);

    let cursor_line = src[..cursor.min(src.len())].matches('\n').count();
    let before = &src[..cursor.min(src.len())];
    let cursor_col = before[before.rfind('\n').map_or(0, |n| n + 1)..]
        .chars()
        .count();
    // The cursor's block: on a header (`for ...:`) the block it opens.
    let cursor_level = level.get(cursor_line).copied().unwrap_or(0);
    let header = lines
        .get(cursor_line)
        .copied()
        .flatten()
        .is_some_and(|c| c.ends_with(':'));
    let (want_col, want_line) = if header {
        (cursor_level * INDENT_WIDTH, cursor_line + 1)
    } else {
        (cursor_level.saturating_sub(1) * INDENT_WIDTH, cursor_line)
    };
    if header || cursor_level > 0 {
        for g in &mut guides {
            if g.col == want_col && g.first <= want_line && want_line <= g.last {
                g.active = true;
            }
        }
    }

    let text_lines: Vec<&str> = src.split('\n').collect();
    let mut markers: Vec<Marker> = Vec::new();
    // Inner guides come first, so an outer block ending on the same line
    // replaces the inner one's marker.
    for g in &guides {
        let Some(head) = g.first.checked_sub(1).and_then(|h| lines[h]) else {
            continue;
        };
        let Some(last) = lines[..=g.last].iter().rposition(Option::is_some) else {
            continue;
        };
        if !head.ends_with(':') {
            continue;
        }
        let head_col = head.chars().take_while(|c| *c == ' ').count();
        let head = head.trim().trim_end_matches(':').trim_end();
        let mut text: String = head.chars().take(MARKER_MAX_CHARS).collect();
        if head.chars().count() > MARKER_MAX_CHARS {
            text.push('…');
        }
        let blank_after = text_lines
            .get(last + 1)
            .is_some_and(|l| l.trim().is_empty() && last + 2 < text_lines.len());
        let (line, col) = if blank_after {
            (last + 1, head_col)
        } else if last + 1 - g.first >= INLINE_MIN_LINES {
            (last, text_lines[last].chars().count() + 2)
        } else {
            continue;
        };
        markers.retain(|m| m.line != line);
        markers.push(Marker {
            line,
            col,
            text: format!("╰ {text}"),
        });
    }

    Structure {
        guides,
        markers,
        cursor_line,
        cursor_col,
        lines: text_lines.len(),
        empty: src.trim().is_empty(),
        brackets: matching_brackets(src, cursor)
            .into_iter()
            .map(|at| {
                let start = src[..at].rfind('\n').map_or(0, |n| n + 1);
                (
                    src[..at].matches('\n').count(),
                    src[start..at].chars().count(),
                )
            })
            .collect(),
    }
}

/// The bracket right before the cursor (else the one right after it) and
/// its partner, as byte offsets; none when the cursor is at no bracket or
/// it has no partner. Brackets in strings and comments don't count.
fn matching_brackets(src: &str, cursor: usize) -> Vec<usize> {
    let brackets: Vec<(usize, u8)> = tokenize(src)
        .into_iter()
        .filter(|t| t.kind == TokenKind::Punct && t.end == t.start + 1)
        .map(|t| (t.start, src.as_bytes()[t.start]))
        .filter(|(_, b)| b"()[]{}".contains(b))
        .collect();
    let Some(i) = brackets
        .iter()
        .position(|(at, _)| at + 1 == cursor)
        .or_else(|| brackets.iter().position(|(at, _)| *at == cursor))
    else {
        return Vec::new();
    };
    let partner = |b: u8| match b {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        b')' => b'(',
        b']' => b'[',
        _ => b'{',
    };
    let (at, b) = brackets[i];
    let mut depth = 0usize;
    let others: Vec<&(usize, u8)> = if b"([{".contains(&b) {
        brackets[i + 1..].iter().collect()
    } else {
        brackets[..i].iter().rev().collect()
    };
    for &(other, c) in others {
        if c == b {
            depth += 1;
        } else if c == partner(b) {
            if depth == 0 {
                return vec![at, other];
            }
            depth -= 1;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(first: usize, last: usize, col: usize, active: bool) -> Guide {
        Guide {
            first,
            last,
            col,
            active,
        }
    }

    const SRC: &str = "\
for a in b:
    x = 1  # c

    if x:
        y = 2
        z = 3
    w = 4
done = 1
";

    #[test]
    fn guides_follow_the_blocks_and_run_through_blank_lines() {
        let s = structure(SRC, 0);
        assert_eq!(
            s.guides,
            [guide(4, 5, 4, false), guide(1, 6, 0, true)],
            "{:?}",
            s.guides
        );
    }

    #[test]
    fn the_cursors_block_is_highlighted() {
        // In `y = 2`: the inner block.
        let y = SRC.find("y = 2").unwrap();
        let s = structure(SRC, y);
        assert_eq!(s.cursor_line, 4);
        assert!(s.guides[0].active && !s.guides[1].active);
        // On the `if x:` header: the block it opens.
        let s = structure(SRC, SRC.find("if x").unwrap());
        assert!(s.guides[0].active && !s.guides[1].active);
        // At the top level: none.
        let s = structure(SRC, SRC.find("done").unwrap());
        assert!(s.guides.iter().all(|g| !g.active));
    }

    fn marker(line: usize, col: usize, text: &str) -> Marker {
        Marker {
            line,
            col,
            text: text.into(),
        }
    }

    #[test]
    fn a_block_gets_an_end_marker_behind_its_last_line() {
        let s = structure(SRC, 0);
        assert_eq!(s.markers, [marker(6, 11, "╰ for a in b")]);
    }

    #[test]
    fn the_end_marker_takes_a_blank_line_after_the_block() {
        let src = "x = 1\n    \nfor a in b:\n    if a:\n        c\n\nd\n";
        let s = structure(src, 0);
        assert_eq!(s.markers, [marker(5, 0, "╰ for a in b")]);
        // The blank line at the end of the text is no room for it, and
        // behind a short block's last line it would be clutter.
        let s = structure("if a:\n    b\n", 0);
        assert!(s.markers.is_empty());
        let s = structure("if a:\n    b\n    c\n    d\n", 0);
        assert_eq!(s.markers, [marker(3, 7, "╰ if a")]);
    }

    #[test]
    fn comments_and_strings_make_no_guides() {
        let src = "if a:\n    b\n# c\ns = '''\n    x\n'''\n";
        let s = structure(src, src.len());
        assert_eq!(s.guides, [guide(1, 1, 0, false)]);
    }

    #[test]
    fn the_outer_marker_wins_when_blocks_end_together() {
        let src = "for a in b:\n    if c:\n        d\n        e\n        f\nh\n";
        let s = structure(src, 0);
        assert_eq!(s.markers, [marker(4, 11, "╰ for a in b")]);
    }

    #[test]
    fn the_bracket_at_the_cursor_and_its_partner_are_found() {
        let src = "f(a[1], (b))\nx = ')'";
        // Right after `(` of `f(`: its partner at the end.
        assert_eq!(structure(src, 2).brackets, [(0, 1), (0, 11)]);
        // Right before `[` (nothing before the cursor is a bracket).
        assert_eq!(structure(src, 3).brackets, [(0, 3), (0, 5)]);
        // After a closer: back to its opener, skipping the pair inside.
        assert_eq!(structure(src, 12).brackets, [(0, 11), (0, 1)]);
        // In a string, or no bracket: nothing.
        assert!(structure(src, src.len() - 1).brackets.is_empty());
        assert!(structure("a + b", 2).brackets.is_empty());
        assert!(structure("f(a", 2).brackets.is_empty());
    }

    #[test]
    fn a_long_header_is_shortened() {
        let head = format!("if {}:", "x".repeat(60));
        let src = format!("{head}\n    a\n\nb\n");
        let s = structure(&src, 0);
        assert!(s.markers[0].text.ends_with('…'), "{}", s.markers[0].text);
        assert_eq!(s.markers[0].text.chars().count(), 2 + MARKER_MAX_CHARS + 1);
    }
}

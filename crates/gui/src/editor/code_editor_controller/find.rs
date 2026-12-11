//! # find
//!
//! *Find* in the code editor (Ctrl+F, R13): every match of the search text,
//! drawn as boxes, and the next / previous one from the cursor (wrapping
//! around), which the editor selects.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::CodeRange;

/// At most this many matches are found (and drawn).
const MAX_MATCHES: usize = 2000;

/// One match: byte range plus where it is drawn (0-based line, column and
/// length in characters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Match {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

impl From<&Match> for CodeRange {
    fn from(m: &Match) -> Self {
        Self {
            start: m.start as i32,
            end: m.end as i32,
            line: m.line as i32,
            col: m.col as i32,
            len: m.len as i32,
        }
    }
}

/// Every match of `query` in `text`, without overlaps; letters compared
/// without case unless `case_sensitive` (ASCII letters only - enough for
/// code).
pub(super) fn find_all(text: &str, query: &str, case_sensitive: bool) -> Vec<Match> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let (mut line, mut line_start, mut counted) = (0, 0, 0);
    let mut at = 0;
    while at + query.len() <= text.len() && out.len() < MAX_MATCHES {
        let hit = text.is_char_boundary(at)
            && text.is_char_boundary(at + query.len())
            && if case_sensitive {
                text[at..].starts_with(query)
            } else {
                text[at..at + query.len()].eq_ignore_ascii_case(query)
            };
        if !hit {
            at += 1;
            continue;
        }
        // Advance the line count to `at`.
        for (i, b) in text[counted..at].bytes().enumerate() {
            if b == b'\n' {
                line += 1;
                line_start = counted + i + 1;
            }
        }
        counted = at;
        let end = at + query.len();
        out.push(Match {
            start: at,
            end,
            line,
            col: text[line_start..at].chars().count(),
            len: text[at..end].chars().count(),
        });
        at = end;
    }
    out
}

/// The match to go to from a selection `from..to`: forward the first one
/// starting at or after `to`, backward the last one ending at or before
/// `from` - wrapping around at the ends. With its index in `matches`.
pub(super) fn step(matches: &[Match], from: usize, to: usize, backwards: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    let found = if backwards {
        matches
            .iter()
            .rposition(|m| m.end <= from && m.start < from)
    } else {
        matches.iter().position(|m| m.start >= to && m.end > to)
    };
    Some(found.unwrap_or(if backwards { matches.len() - 1 } else { 0 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_match_with_its_place() {
        let m = find_all("aXa\nä xa", "xa", false);
        assert_eq!(
            m,
            [
                Match {
                    start: 1,
                    end: 3,
                    line: 0,
                    col: 1,
                    len: 2
                },
                Match {
                    start: 7,
                    end: 9,
                    line: 1,
                    col: 2,
                    len: 2
                }
            ]
        );
        assert_eq!(find_all("aXa\nä xa", "xa", true).len(), 1);
        assert!(find_all("abc", "", false).is_empty());
        // No overlapping matches.
        assert_eq!(find_all("aaaa", "aa", true).len(), 2);
    }

    #[test]
    fn steps_forward_and_back_and_wraps_around() {
        let m = find_all("x x x", "x", true);
        // The second one is selected: next is the third, previous the first.
        assert_eq!(step(&m, 2, 3, false), Some(2));
        assert_eq!(step(&m, 2, 3, true), Some(0));
        // At the ends it wraps.
        assert_eq!(step(&m, 4, 5, false), Some(0));
        assert_eq!(step(&m, 0, 1, true), Some(2));
        assert_eq!(step(&[], 0, 0, false), None);
    }
}

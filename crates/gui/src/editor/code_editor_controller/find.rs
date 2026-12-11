//! # find
//!
//! *Find* and *Replace* in the code editor (Ctrl+F, Ctrl+H; R13, R32):
//! every match of the search text or pattern, drawn as boxes; the next /
//! previous one from the cursor (wrapping around), which the editor
//! selects; replacing the selected match or all of them. Patterns are
//! regular expressions (the `regex` crate's syntax, `$1` in the
//! replacement) when the regex switch is on.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::editing::Edit;
use crate::CodeRange;
use regex::{Regex, RegexBuilder};

/// At most this many matches are found (and drawn).
const MAX_MATCHES: usize = 2000;
/// Largest compiled pattern: a typo can't take the editor's memory.
const MAX_REGEX_BYTES: usize = 1 << 20;

/// What to look for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Query<'a> {
    pub text: &'a str,
    pub case_sensitive: bool,
    pub regex: bool,
}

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

fn compile(q: &Query) -> Result<Regex, String> {
    RegexBuilder::new(q.text)
        .case_insensitive(!q.case_sensitive)
        .multi_line(true)
        .size_limit(MAX_REGEX_BYTES)
        .build()
        .map_err(|e| match e {
            regex::Error::Syntax(s) => s.lines().last().unwrap_or("").trim().to_string(),
            other => other.to_string(),
        })
}

/// Why the pattern is not valid; `None` when it is (or is no pattern).
pub(super) fn pattern_error(q: &Query) -> Option<String> {
    (q.regex && !q.text.is_empty())
        .then(|| compile(q).err())
        .flatten()
}

/// The byte ranges of the first `limit` matches, without overlaps and
/// without empty ones; letters compared without case unless
/// `case_sensitive` (plain text: ASCII letters only - enough for code).
fn ranges(text: &str, q: &Query, limit: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if q.text.is_empty() {
        return out;
    }
    if q.regex {
        if let Ok(re) = compile(q) {
            out.extend(
                re.find_iter(text)
                    .filter(|m| !m.is_empty())
                    .take(limit)
                    .map(|m| (m.start(), m.end())),
            );
        }
        return out;
    }
    let n = q.text.len();
    let mut at = 0;
    while at + n <= text.len() && out.len() < limit {
        let hit = text.is_char_boundary(at)
            && text.is_char_boundary(at + n)
            && if q.case_sensitive {
                text[at..].starts_with(q.text)
            } else {
                text[at..at + n].eq_ignore_ascii_case(q.text)
            };
        if hit {
            out.push((at, at + n));
            at += n;
        } else {
            at += 1;
        }
    }
    out
}

/// Every match (at most [`MAX_MATCHES`]) with its place; none for an
/// invalid pattern.
pub(super) fn find_all(text: &str, q: &Query) -> Vec<Match> {
    let (mut line, mut line_start, mut counted) = (0, 0, 0);
    ranges(text, q, MAX_MATCHES)
        .into_iter()
        .map(|(start, end)| {
            // Advance the line count to `start`.
            for (i, b) in text[counted..start].bytes().enumerate() {
                if b == b'\n' {
                    line += 1;
                    line_start = counted + i + 1;
                }
            }
            counted = start;
            Match {
                start,
                end,
                line,
                col: text[line_start..start].chars().count(),
                len: text[start..end].chars().count(),
            }
        })
        .collect()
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

/// A replacement as the `regex` crate reads it: `$1` is always group 1,
/// also before a letter (`$1y`, which the crate would take as a group
/// named `1y`); `$$` stays a `$`.
fn template(replacement: &str) -> String {
    let mut out = String::with_capacity(replacement.len() + 4);
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                out.push_str("$$");
                chars.next();
            }
            Some(d) if d.is_ascii_digit() => {
                out.push_str("${");
                while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                    out.push(d);
                    chars.next();
                }
                out.push('}');
            }
            _ => out.push('$'),
        }
    }
    out
}

/// What replaces the match `start..end`: the replacement as typed, or for
/// a pattern with its `$1` / `$name` groups filled in.
fn replacement_for(text: &str, q: &Query, replacement: &str, start: usize, end: usize) -> String {
    if !q.regex {
        return replacement.to_string();
    }
    let Ok(re) = compile(q) else {
        return replacement.to_string();
    };
    match re.captures_at(text, start) {
        Some(caps)
            if caps
                .get(0)
                .is_some_and(|m| m.start() == start && m.end() == end) =>
        {
            let mut out = String::new();
            caps.expand(&template(replacement), &mut out);
            out
        }
        _ => replacement.to_string(),
    }
}

/// *Replace*: when the selection `from..to` is a match it is replaced and
/// the next match selected; otherwise the next match is only selected (as
/// VS Code does). `None` without matches.
pub(super) fn replace_one(
    text: &str,
    q: &Query,
    replacement: &str,
    from: usize,
    to: usize,
) -> Option<Edit> {
    let matches = find_all(text, q);
    let Some(m) = matches.iter().find(|m| m.start == from && m.end == to) else {
        let i = step(&matches, from, to, false)?;
        return Some(Edit {
            text: text.to_string(),
            anchor: matches[i].start,
            cursor: matches[i].end,
        });
    };
    let new = replacement_for(text, q, replacement, m.start, m.end);
    let mut out = String::with_capacity(text.len() + new.len());
    out.push_str(&text[..m.start]);
    out.push_str(&new);
    out.push_str(&text[m.end..]);
    let after = m.start + new.len();
    let next = find_all(&out, q);
    Some(match step(&next, after, after, false) {
        Some(i) => Edit {
            anchor: next[i].start,
            cursor: next[i].end,
            text: out,
        },
        None => Edit::at(out, after),
    })
}

/// *Replace all*: every match (no limit), with how many there were. The
/// cursor stays where it was (clamped). `None` without matches.
pub(super) fn replace_all(
    text: &str,
    q: &Query,
    replacement: &str,
    cursor: usize,
) -> Option<(Edit, usize)> {
    let all = ranges(text, q, usize::MAX);
    if all.is_empty() {
        return None;
    }
    let out = if q.regex {
        let re = compile(q).ok()?;
        let replacement = template(replacement);
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for caps in re.captures_iter(text) {
            let m = caps.get(0)?;
            if m.is_empty() {
                continue;
            }
            out.push_str(&text[last..m.start()]);
            caps.expand(&replacement, &mut out);
            last = m.end();
        }
        out.push_str(&text[last..]);
        out
    } else {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (start, end) in &all {
            out.push_str(&text[last..*start]);
            out.push_str(replacement);
            last = *end;
        }
        out.push_str(&text[last..]);
        out
    };
    let mut at = cursor.min(out.len());
    while !out.is_char_boundary(at) {
        at -= 1;
    }
    Some((Edit::at(out, at), all.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str, case_sensitive: bool) -> Query<'_> {
        Query {
            text,
            case_sensitive,
            regex: false,
        }
    }

    fn pattern(text: &str) -> Query<'_> {
        Query {
            text,
            case_sensitive: true,
            regex: true,
        }
    }

    #[test]
    fn finds_every_match_with_its_place() {
        let m = find_all("aXa\nä xa", &plain("xa", false));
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
        assert_eq!(find_all("aXa\nä xa", &plain("xa", true)).len(), 1);
        assert!(find_all("abc", &plain("", false)).is_empty());
        // No overlapping matches.
        assert_eq!(find_all("aaaa", &plain("aa", true)).len(), 2);
    }

    #[test]
    fn patterns_find_with_regex_and_report_errors() {
        let m = find_all("x1 = 2\ny22 = 3", &pattern(r"[a-z]\d+"));
        assert_eq!(
            m.iter().map(|m| (m.line, m.col, m.len)).collect::<Vec<_>>(),
            [(0, 0, 2), (1, 0, 3)]
        );
        // `^` is every line's start; empty matches are skipped.
        assert_eq!(find_all("a\nb", &pattern("^")).len(), 0);
        assert_eq!(find_all("a\nb", &pattern("^b")).len(), 1);
        assert!(pattern_error(&pattern("(ab")).is_some());
        assert!(find_all("ab", &pattern("(ab")).is_empty());
        assert!(pattern_error(&pattern("a+")).is_none());
        assert!(pattern_error(&plain("(ab", true)).is_none());
    }

    #[test]
    fn steps_forward_and_back_and_wraps_around() {
        let m = find_all("x x x", &plain("x", true));
        // The second one is selected: next is the third, previous the first.
        assert_eq!(step(&m, 2, 3, false), Some(2));
        assert_eq!(step(&m, 2, 3, true), Some(0));
        // At the ends it wraps.
        assert_eq!(step(&m, 4, 5, false), Some(0));
        assert_eq!(step(&m, 0, 1, true), Some(2));
        assert_eq!(step(&[], 0, 0, false), None);
    }

    #[test]
    fn replace_takes_the_selected_match_and_selects_the_next() {
        let q = plain("a", true);
        // Not on a match: only selects the next.
        let e = replace_one("a b a", &q, "xyz", 1, 1).unwrap();
        assert_eq!((e.text.as_str(), e.anchor, e.cursor), ("a b a", 4, 5));
        let e = replace_one("a b a", &q, "xyz", 4, 5).unwrap();
        assert_eq!((e.text.as_str(), e.anchor, e.cursor), ("a b xyz", 0, 1));
        // The last one: the cursor after the replacement.
        let e = replace_one("b a", &q, "c", 2, 3).unwrap();
        assert_eq!((e.text.as_str(), e.anchor, e.cursor), ("b c", 3, 3));
        assert!(replace_one("b", &q, "c", 0, 0).is_none());
        // Groups of a pattern.
        let e = replace_one("x = f(1)", &pattern(r"f\((\d)\)"), "g($1, 0)", 4, 8).unwrap();
        assert_eq!(e.text, "x = g(1, 0)");
    }

    #[test]
    fn replace_all_takes_every_match() {
        let (e, n) = replace_all("A a A", &plain("a", false), "bb", 5).unwrap();
        assert_eq!((e.text.as_str(), n, e.cursor), ("bb bb bb", 3, 5));
        let (e, n) = replace_all("k1 k22", &pattern(r"k(\d+)"), "n${1}0", 0).unwrap();
        assert_eq!((e.text.as_str(), n), ("n10 n220", 2));
        // `$1` before a letter is still group 1; `$$` a dollar.
        let (e, _) = replace_all("max", &pattern("m(a)x"), "n$1y $$", 0).unwrap();
        assert_eq!(e.text, "nay $");
        assert!(replace_all("abc", &plain("z", true), "y", 0).is_none());
        // Beyond the drawn limit too.
        let many = "a".repeat(MAX_MATCHES + 5);
        let (e, n) = replace_all(&many, &plain("a", true), "b", 0).unwrap();
        assert_eq!(
            (n, e.text.matches('b').count()),
            (MAX_MATCHES + 5, MAX_MATCHES + 5)
        );
    }
}

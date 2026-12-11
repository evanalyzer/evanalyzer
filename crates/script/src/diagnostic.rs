//! # diagnostic
//!
//! Problems found before a script runs (syntax, refused constructs, unknown
//! names, wrong calls) - each with its place in the source and, where one
//! fits, a "did you mean" suggestion.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::span::Span;
use std::fmt;

/// What kind of problem a [`Diagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticKind {
    /// Not valid Python (CPython refuses it too).
    Syntax,
    /// Valid Python, but not part of the internal subset.
    Unsupported,
    /// A name, module or attribute that does not exist.
    Name,
    /// A call that does not fit the function's parameters.
    Call,
}

/// One problem found by the static check.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub span: Span,
    pub message: String,
    /// The name meant, for "did you mean ...?".
    pub suggestion: Option<String>,
}

impl Diagnostic {
    pub fn new(kind: DiagnosticKind, span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            kind,
            span,
            message: message.into(),
            suggestion: None,
        }
    }

    pub fn syntax(span: Span, message: impl Into<String>) -> Self {
        Self::new(DiagnosticKind::Syntax, span, message)
    }

    pub fn unsupported(span: Span, what: &str) -> Self {
        Self::new(
            DiagnosticKind::Unsupported,
            span,
            format!("{what} is not supported internally"),
        )
    }

    pub fn with_suggestion(mut self, suggestion: Option<String>) -> Self {
        self.suggestion = suggestion;
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.span.line, self.span.col, self.message
        )?;
        if let Some(s) = &self.suggestion {
            write!(f, " - did you mean '{s}'?")?;
        }
        Ok(())
    }
}

/// The candidate closest to `name` (edit distance at most a third of the
/// name's length, at least 1), for "did you mean".
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let limit = (name.chars().count() / 3).max(1);
    let lower = name.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        if c == name {
            continue;
        }
        let d = edit_distance(&lower, &c.to_lowercase());
        if d <= limit && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c.to_string())
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_finds_a_typo_and_ignores_far_names() {
        let names = ["gaussian_blur", "threshold", "median_filter"];
        assert_eq!(
            closest("gausian_blur", names).as_deref(),
            Some("gaussian_blur")
        );
        assert_eq!(closest("xyz", names), None);
        assert_eq!(closest("Threshold", names).as_deref(), Some("threshold"));
    }

    #[test]
    fn display_names_line_column_and_suggestion() {
        let d = Diagnostic::new(
            DiagnosticKind::Name,
            Span::new(0, 1, 3, 5),
            "name 'lenn' is not defined",
        )
        .with_suggestion(Some("len".into()));
        assert_eq!(
            d.to_string(),
            "line 3, column 5: name 'lenn' is not defined - did you mean 'len'?"
        );
    }
}

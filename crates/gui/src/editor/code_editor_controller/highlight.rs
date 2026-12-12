//! # highlight
//!
//! The code editor's syntax colors. Slint's `TextInput` draws its text in
//! one color, so the Slint side lays one `Text` per token kind over it; each
//! holds the whole script with every character not of its kind blanked to a
//! space (newlines and tabs kept), so with a monospace font every layer
//! lines up with the text underneath.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::lexer::{TokenKind, tokenize};
use crate::CodeHighlight;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Highlight {
    pub keywords: String,
    pub functions: String,
    pub strings: String,
    pub numbers: String,
    pub comments: String,
    pub line_numbers: String,
    pub line_count: usize,
}

impl From<Highlight> for CodeHighlight {
    fn from(h: Highlight) -> Self {
        Self {
            keywords: h.keywords.into(),
            functions: h.functions.into(),
            strings: h.strings.into(),
            numbers: h.numbers.into(),
            comments: h.comments.into(),
            line_numbers: h.line_numbers.into(),
            line_count: h.line_count as i32,
        }
    }
}

/// One text layer per colored token kind, plus the line numbers.
pub(super) fn highlight(src: &str) -> Highlight {
    let mut layers: [String; 5] = Default::default();
    for token in tokenize(src) {
        let layer = match token.kind {
            TokenKind::Keyword => Some(0),
            TokenKind::Function => Some(1),
            TokenKind::String => Some(2),
            TokenKind::Number => Some(3),
            TokenKind::Comment => Some(4),
            _ => None,
        };
        let text = &src[token.start..token.end];
        for (i, out) in layers.iter_mut().enumerate() {
            if layer == Some(i) {
                out.push_str(text);
            } else {
                out.extend(text.chars().map(|c| match c {
                    '\n' | '\t' => c,
                    _ => ' ',
                }));
            }
        }
    }
    let line_count = src.split('\n').count();
    let line_numbers = (1..=line_count)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let [keywords, functions, strings, numbers, comments] = layers;
    Highlight {
        keywords,
        functions,
        strings,
        numbers,
        comments,
        line_numbers,
        line_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_layers_keep_the_layout() {
        let src = "for a in \"ä\":\n\tprint(a)  # hi";
        let h = highlight(src);
        for layer in [
            &h.keywords,
            &h.functions,
            &h.strings,
            &h.numbers,
            &h.comments,
        ] {
            assert_eq!(layer.chars().count(), src.chars().count());
            assert_eq!(layer.matches('\n').count(), 1);
            assert_eq!(layer.matches('\t').count(), 1);
        }
        assert_eq!(
            h.keywords.split_whitespace().collect::<Vec<_>>(),
            ["for", "in"]
        );
        assert_eq!(h.strings.trim(), "\"ä\"");
        assert_eq!(h.functions.trim(), "print");
        assert_eq!(h.comments.trim(), "# hi");
        assert_eq!(h.line_numbers, "1\n2");
    }
}

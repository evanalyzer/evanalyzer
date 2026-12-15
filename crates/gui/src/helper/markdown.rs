//! # markdown
//!
//! The help texts' markdown (see `ui/ink/markdown.slint`): the window's
//! `InkMarkdown` converts them here, as Slint's `@markdown` only reads
//! string literals.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-22
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{AppWindow, InkMarkdown};
use slint::{ComponentHandle, StyledText};

/// Lets the window draw markdown.
pub(crate) fn attach(ui: &AppWindow) {
    let markdown = ui.global::<InkMarkdown>();
    markdown.on_render(|text| render(&text));
    markdown.on_render_answer(|text| render_answer(&text));
    markdown.on_plain(|text| plain(&text).into());
    markdown.on_is_web_link(|url| is_web_link(&url));
}

/// Whether a link may be opened: `http://` or `https://` with something
/// after it. Anything else - `file://`, a UNC path (Windows sends the
/// user's login hash to the share), `mailto:`, an app's own scheme - is
/// not opened.
pub(crate) fn is_web_link(url: &str) -> bool {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    ["https://", "http://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme) && url.len() > scheme.len())
}

/// `text` styled; as plain text if it isn't markdown Slint can draw.
pub(crate) fn render(text: &str) -> StyledText {
    let text = &reflow(text);
    StyledText::from_markdown(text).unwrap_or_else(|err| {
        log::debug!("Help text drawn as plain text ({err:?}): {text}");
        StyledText::from_plain_text(text)
    })
}

/// An AI assistant's answer styled. Its line breaks stay (code, short
/// lines); what `StyledText` can't draw is turned into what it can - see
/// [`answer_markdown`].
pub(crate) fn render_answer(text: &str) -> StyledText {
    let text = &answer_markdown(text);
    StyledText::from_markdown(text).unwrap_or_else(|err| {
        log::debug!("Answer drawn as plain text ({err:?})");
        StyledText::from_plain_text(text)
    })
}

/// A model's markdown in the part `StyledText` draws (it refuses the whole
/// text for one heading): a heading becomes a bold line, a table a bold
/// header and a list row per row, a code block a code line per line; rules
/// and quote marks go.
pub(crate) fn answer_markdown(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut fence: Option<&str> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        i += 1;
        if let Some(mark) = fence {
            if trimmed.starts_with(mark) {
                fence = None;
                out.push(String::new());
            } else {
                out.push(code_line(line));
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = Some(&trimmed[..3]);
            out.push(String::new());
            continue;
        }
        if is_rule(trimmed) {
            out.push(String::new());
            continue;
        }
        if let Some(title) = heading(trimmed) {
            out.push(String::new());
            out.push(format!("**{}**", title.replace("**", "")));
            continue;
        }
        if trimmed.starts_with('|') {
            // The table's rows, up to its first line that isn't one.
            let mut rows = vec![trimmed];
            while i < lines.len() && lines[i].trim().starts_with('|') {
                rows.push(lines[i].trim());
                i += 1;
            }
            out.push(String::new());
            let has_head = rows.get(1).is_some_and(|r| is_table_rule(r));
            for (n, row) in rows.iter().enumerate() {
                if is_table_rule(row) {
                    continue;
                }
                let cells = table_cells(row).join(" · ");
                if has_head && n == 0 {
                    out.push(format!("**{}**", cells.replace("**", "")));
                } else {
                    out.push(format!("- {cells}"));
                }
            }
            out.push(String::new());
            continue;
        }
        let quoted = trimmed.strip_prefix('>').map(str::trim_start);
        out.push(
            quoted
                .map(str::to_string)
                .unwrap_or_else(|| line.to_string()),
        );
    }
    // Paragraphs at most one blank line apart, none at the ends.
    let mut joined = String::with_capacity(text.len());
    let mut blank = true;
    for line in out {
        if line.trim().is_empty() {
            if !blank {
                joined.push('\n');
            }
            blank = true;
        } else {
            joined.push_str(&line);
            joined.push('\n');
            blank = false;
        }
    }
    joined.trim_end().to_string()
}

/// `# Title` -> "Title" (`#` to `######`).
fn heading(line: &str) -> Option<&str> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &line[hashes..];
    if !rest.starts_with(' ') && !rest.is_empty() {
        return None;
    }
    Some(rest.trim().trim_end_matches('#').trim())
}

/// `---`, `***`, `___` (also a setext heading's `===` / `---` underline).
fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && ['-', '*', '_', '=']
            .iter()
            .any(|&m| compact.chars().all(|c| c == m))
}

/// A table's `|---|:--:|` line under its header.
fn is_table_rule(row: &str) -> bool {
    row.contains('-') && row.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn table_cells(row: &str) -> Vec<&str> {
    let inner = row.trim().trim_start_matches('|').trim_end_matches('|');
    inner
        .split('|')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .collect()
}

/// A line of a code block as inline code; its indent kept (no-break
/// spaces, which markdown doesn't strip).
fn code_line(line: &str) -> String {
    if line.trim().is_empty() {
        return "\u{a0}".into();
    }
    let indent = line.len() - line.trim_start().len();
    let code = line.trim_start().replace('\t', "    ");
    let ticks = if code.contains('`') { "`` " } else { "`" };
    let close = if code.contains('`') { " ``" } else { "`" };
    format!("{}{ticks}{code}{close}", "\u{a0}".repeat(indent))
}

/// A paragraph's lines joined into one, as markdown means them (Slint's
/// `StyledText` breaks the line at each); a list item keeps its own line.
fn reflow(text: &str) -> String {
    let starts_item = |line: &str| {
        let line = line.trim_start();
        line.starts_with("- ")
            || line.starts_with("* ")
            || line
                .split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
    let mut out = String::with_capacity(text.len());
    let mut previous_blank = true;
    for line in text.lines() {
        let blank = line.trim().is_empty();
        if !out.is_empty() {
            out.push(if previous_blank || blank || starts_item(line) {
                '\n'
            } else {
                ' '
            });
        }
        out.push_str(if blank { "" } else { line.trim() });
        previous_blank = blank;
    }
    out
}

/// `text` without its marks, on one line: `**a**` / `*a*` / `` `a` `` -> a,
/// `[a](url)` -> a.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        match after.find("](").and_then(|close| {
            after[close + 2..]
                .find(')')
                .map(|end| (close, close + 2 + end))
        }) {
            Some((close, end)) => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..close]);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    let out = out.replace('`', "");
    // A `*` touching a word is emphasis; one standing alone (`a * b`) is not.
    let chars: Vec<char> = out.chars().collect();
    let kept: String = chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| {
            c != '*'
                || (i.checked_sub(1).is_none_or(|p| chars[p].is_whitespace())
                    && chars.get(i + 1).is_none_or(|n| n.is_whitespace()))
        })
        .map(|(_, &c)| c)
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::parameter_def::ParameterDef;
    use evanalyzer_cfg::settings::pipeline_command::{all_command_meta, default_command};

    /// A model's answer with headings, a table, code, a rule and a quote:
    /// `StyledText` would refuse it whole - converted it draws.
    #[test]
    fn an_answer_with_what_styled_text_refuses_is_drawn() {
        let answer = "# Removing noise\n\nUse **Median**.\n\n---\n\n## Alternatives\n\n| Problem | Command |\n|---|---|\n| Grain | **GaussianBlur** |\n| Background | Rolling Ball |\n\n> Note: small radius.\n\n```python\nimport evanalyzer as eva\nif x:\n    eva.blur()\n```";
        assert!(slint::StyledText::from_markdown(answer).is_err());
        let md = answer_markdown(answer);
        assert!(slint::StyledText::from_markdown(&md).is_ok(), "{md}");
        assert_eq!(
            md,
            "**Removing noise**\n\nUse **Median**.\n\n**Alternatives**\n\n**Problem · Command**\n- Grain · **GaussianBlur**\n- Background · Rolling Ball\n\nNote: small radius.\n\n`import evanalyzer as eva`\n`if x:`\n\u{a0}\u{a0}\u{a0}\u{a0}`eva.blur()`"
        );
    }

    /// Web addresses open; a shared module's link to a file, a network
    /// share (Windows would log in there with the user's hash) or an
    /// app's own scheme does not.
    #[test]
    fn only_web_links_are_opened() {
        for url in [
            "https://evanalyzer.org",
            "http://example.org/paper.pdf",
            "HTTPS://Example.org",
            "  https://example.org  ",
        ] {
            assert!(is_web_link(url), "{url}");
        }
        for url in [
            "file:///etc/passwd",
            "file://\\\\attacker\\share\\x",
            "\\\\attacker\\share\\x",
            "//attacker/share",
            "smb://attacker/share",
            "mailto:a@b.c",
            "javascript:alert(1)",
            "ms-settings:",
            "C:\\Windows\\System32\\calc.exe",
            "https://",
            "",
        ] {
            assert!(!is_web_link(url), "{url}");
        }
    }

    /// The window asks Rust before it opens a link.
    #[test]
    fn the_window_opens_web_links_only() {
        let ui = crate::editor::test_support::test_ui_window();
        let markdown = ui.global::<InkMarkdown>();
        assert!(markdown.invoke_is_web_link("https://evanalyzer.org".into()));
        assert!(!markdown.invoke_is_web_link("file://\\\\attacker\\share\\x".into()));
    }

    #[test]
    fn a_paragraphs_lines_are_one_line_a_list_items_its_own() {
        assert_eq!(
            reflow("A long\nsentence.\n\n- one\n  more\n- two\n1. three"),
            "A long sentence.\n\n- one more\n- two\n1. three"
        );
    }

    #[test]
    fn plain_drops_the_marks() {
        assert_eq!(
            plain("Runs a [Python](https://python.org) script on **every** `tile`,\n*fast*."),
            "Runs a Python script on every tile, fast."
        );
        assert_eq!(
            plain("output = input * contrast"),
            "output = input * contrast"
        );
        assert_eq!(plain("[1, 2] stays"), "[1, 2] stays");
    }

    fn all_parameters(params: Vec<ParameterDef>, out: &mut Vec<ParameterDef>) {
        for p in params {
            for group in &p.groups {
                all_parameters(group.clone(), out);
            }
            out.push(p);
        }
    }

    /// Every step's and setting's help is markdown the window can draw -
    /// no rustdoc left (`[`Type`]` links, code blocks, headings).
    #[test]
    fn every_help_text_is_drawable_markdown() {
        let mut texts = Vec::new();
        for meta in all_command_meta() {
            texts.push((meta.name.to_string(), meta.summary.to_string()));
            texts.push((meta.name.to_string(), meta.description.to_string()));
            let mut params = Vec::new();
            all_parameters(
                default_command(meta.id).unwrap().to_parameters(),
                &mut params,
            );
            for p in params {
                texts.push((format!("{} › {}", meta.name, p.name), p.description));
            }
        }
        assert!(texts.len() > 100);
        for (owner, text) in texts {
            for rustdoc in ["[`", "```", "\n#"] {
                assert!(!text.contains(rustdoc), "{owner}: {rustdoc:?} in {text:?}");
            }
            assert!(!text.starts_with('#'), "{owner}: a heading in {text:?}");
            assert!(
                StyledText::from_markdown(&reflow(&text)).is_ok(),
                "{owner}: not drawable markdown: {text:?}"
            );
        }
    }
}

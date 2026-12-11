//! # script_editor_controller
//!
//! Backs the script editor dialog (`editor/script_editor_panel.slint`):
//! syntax highlighting, formatting, syntax check and the Tab/Enter/closing
//! bracket editing helpers for the Script step's Python.
//!
//! Everything here is a pure function of the text, so the Slint callbacks are
//! `pure` and re-run whenever the editor text changes. Cursor positions are
//! UTF-8 byte offsets, as Slint's `TextInput` reports them.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    AppWindow, ScriptCommandDoc, ScriptDiagnostic, ScriptEdit, ScriptEditorState, ScriptHighlight,
};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::{
    CommandCategory, PipelineCommand, all_command_meta,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

const INDENT: &str = "    ";
const INDENT_WIDTH: usize = INDENT.len();

/// Python keywords shown in the keyword color.
const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

/// Literal constants shown in the number color.
const CONSTANTS: &[&str] = &["True", "False", "None"];

/// Letters that may open a string (`f"..."`, `rb'...'`).
fn is_string_prefix(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "f" | "r" | "b" | "u" | "rb" | "br" | "fr" | "rf"
    )
}

pub struct ScriptEditorController {
    ui: slint::Weak<AppWindow>,
}

impl ScriptEditorController {
    pub fn new(ui: slint::Weak<AppWindow>) -> Self {
        Self { ui }
    }

    pub fn attach_callbacks(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ScriptEditorState>();
        state.on_highlight(|text| highlight(&text).into());
        state.on_check(|text| check_syntax(&text).into());
        state.on_format(|text| format_script(&text).into());
        state.on_indent(|text, cursor| indent(&text, to_offset(&text, cursor)).into());
        state.on_newline(|text, cursor| newline(&text, to_offset(&text, cursor)).into());
        state.on_close_bracket(|text, cursor, bracket| {
            let bracket = bracket.chars().next().unwrap_or('}');
            close_bracket(&text, to_offset(&text, cursor), bracket).into()
        });

        let docs = Rc::new(command_docs());
        state.on_filter_commands(move |query| {
            let shown: Vec<ScriptCommandDoc> = docs
                .iter()
                .filter(|d| d.matches(&query))
                .map(ScriptCommandDoc::from)
                .collect();
            ModelRc::new(VecModel::from(shown))
        });
        state.on_insert_command(|text, cursor, key| {
            let cursor = to_offset(&text, cursor);
            match run_snippet(&key, &text[line_start(&text, cursor)..cursor]) {
                Some(snippet) => insert(&text, cursor, &snippet, snippet.len()).into(),
                None => Edit {
                    text: text.to_string(),
                    cursor,
                }
                .into(),
            }
        });
    }
}

/// Clamps a cursor coming from Slint to a valid char boundary of `text`.
fn to_offset(text: &str, cursor: i32) -> usize {
    let mut offset = (cursor.max(0) as usize).min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

// ----------------------------------------------------------------------------
// Lexer

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Comment,
    String,
    Number,
    Keyword,
    Function,
    Ident,
    /// Any other single character (operators, brackets, `;`, `#`, ...).
    Punct,
    Whitespace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    /// Byte range in the source.
    start: usize,
    end: usize,
}

/// Splits a script into tokens covering every byte of it. Never fails:
/// unterminated strings and comments simply run to the end of the text, so
/// half-typed code still highlights sensibly.
fn tokenize(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let c = src[i..].chars().next().unwrap_or(' ');
        let start = i;
        let kind = if c.is_whitespace() {
            i += c.len_utf8();
            while let Some(n) = src[i..].chars().next().filter(|n| n.is_whitespace()) {
                i += n.len_utf8();
            }
            TokenKind::Whitespace
        } else if c == '#' {
            i = src[i..].find('\n').map_or(src.len(), |n| i + n);
            TokenKind::Comment
        } else if c == '"' || c == '\'' {
            i = quoted_end(src, i);
            TokenKind::String
        } else if c.is_ascii_digit() {
            i = number_end(src, i);
            TokenKind::Number
        } else if c.is_alphabetic() || c == '_' {
            while let Some(n) = src[i..]
                .chars()
                .next()
                .filter(|n| n.is_alphanumeric() || *n == '_')
            {
                i += n.len_utf8();
            }
            let word = &src[start..i];
            if is_string_prefix(word) && matches!(bytes.get(i), Some(b'"' | b'\'')) {
                i = quoted_end(src, i);
                TokenKind::String
            } else if KEYWORDS.contains(&word) {
                TokenKind::Keyword
            } else if CONSTANTS.contains(&word) {
                TokenKind::Number
            } else if is_call(bytes, i) {
                TokenKind::Function
            } else {
                TokenKind::Ident
            }
        } else {
            i += c.len_utf8();
            TokenKind::Punct
        };
        tokens.push(Token {
            kind,
            start,
            end: i,
        });
    }
    tokens
}

/// End of a string opened at `start` by `'`, `"` or a triple quote. Only
/// a triple-quoted string spans lines.
fn quoted_end(src: &str, start: usize) -> usize {
    let rest = &src[start..];
    let quote = &rest[..1];
    let triple = rest.starts_with("\"\"\"") || rest.starts_with("'''");
    let opener = if triple { 3 } else { 1 };
    let close = quote.repeat(opener);
    let mut chars = rest.char_indices().skip(opener);
    while let Some((offset, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' if !triple => return start + offset,
            _ if rest[offset..].starts_with(&close) => return start + offset + close.len(),
            _ => {}
        }
    }
    src.len()
}

/// End of a number literal: decimal/hex/binary/octal digits, `_`
/// separators, a fraction and an exponent.
fn number_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let is_radix = bytes.get(start) == Some(&b'0')
        && matches!(
            bytes.get(start + 1),
            Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
        );
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        let next_is_digit = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        let part_of_number = b.is_ascii_alphanumeric()
            || b == b'_'
            // A decimal point.
            || (b == b'.' && !is_radix && next_is_digit)
            // An exponent's sign.
            || ((b == b'+' || b == b'-') && !is_radix && matches!(bytes[i - 1], b'e' | b'E'));
        if !part_of_number {
            break;
        }
        i += 1;
    }
    i
}

/// A word followed by `(` is a function call or definition.
fn is_call(bytes: &[u8], word_end: usize) -> bool {
    bytes.get(word_end) == Some(&b'(')
}

// ----------------------------------------------------------------------------
// Highlighting

#[derive(Debug, Default, PartialEq)]
struct Highlight {
    keywords: String,
    functions: String,
    strings: String,
    numbers: String,
    comments: String,
    line_numbers: String,
}

impl From<Highlight> for ScriptHighlight {
    fn from(h: Highlight) -> Self {
        Self {
            keywords: h.keywords.into(),
            functions: h.functions.into(),
            strings: h.strings.into(),
            numbers: h.numbers.into(),
            comments: h.comments.into(),
            line_numbers: h.line_numbers.into(),
        }
    }
}

/// One text layer per colored token kind (see the Slint file for why): the
/// whole script with every character not of that kind blanked to a space.
/// Newlines and tabs are kept everywhere so the layers stay aligned.
fn highlight(src: &str) -> Highlight {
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
    }
}

// ----------------------------------------------------------------------------
// Syntax check

#[derive(Debug, PartialEq)]
struct Diagnostic {
    ok: bool,
    line: i32,
    message: String,
}

impl From<Diagnostic> for ScriptDiagnostic {
    fn from(d: Diagnostic) -> Self {
        Self {
            ok: d.ok,
            line: d.line,
            message: d.message.into(),
        }
    }
}

/// Checks the script without running it, as the step does before it runs:
/// syntax, names, calls of `evanalyzer` functions and the params.
fn check_syntax(src: &str) -> Diagnostic {
    match evanalyzer_app::modules::script_syntax_error(src) {
        None => Diagnostic {
            ok: true,
            line: 0,
            message: String::new(),
        },
        Some((line, message)) => Diagnostic {
            ok: false,
            line: line.unwrap_or(0) as i32,
            message,
        },
    }
}

// ----------------------------------------------------------------------------
// Formatting

/// Tidies the script without changing what it means (Python's indentation
/// is its structure): leading tabs become four spaces each, trailing
/// whitespace goes, runs of more than two blank lines become two, and the
/// text ends with a single newline. Lines inside triple-quoted strings are
/// kept exactly as they are.
fn format_script(src: &str) -> String {
    let tokens = tokenize(src);
    let mut out: Vec<String> = Vec::new();
    let mut token_idx = 0;
    let mut line_start = 0;
    let mut blank_run = usize::MAX; // drops leading blank lines

    for line in src.split('\n') {
        // Is the start of this line inside a string that began earlier?
        while token_idx < tokens.len() && tokens[token_idx].end <= line_start {
            token_idx += 1;
        }
        let inside_string = tokens
            .get(token_idx)
            .is_some_and(|t| t.start < line_start && t.kind == TokenKind::String);
        let ends_inside_string = tokens.get(token_idx..).is_some_and(|rest| {
            rest.iter()
                .take_while(|t| t.start < line_start + line.len())
                .any(|t| t.kind == TokenKind::String && t.end > line_start + line.len())
        });
        line_start += line.len() + 1;

        if inside_string {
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

// ----------------------------------------------------------------------------
// Command reference

/// One command a script can run, for the editor's command list.
#[derive(Debug, Clone, PartialEq)]
struct CommandDoc {
    key: &'static str,
    name: String,
    /// Summary plus one line per parameter.
    doc: String,
}

impl CommandDoc {
    /// Case-insensitive match on display name or key.
    fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.name.to_lowercase().contains(&query)
            || self.key.contains(&query.replace(' ', "_"))
    }
}

impl From<&CommandDoc> for ScriptCommandDoc {
    fn from(d: &CommandDoc) -> Self {
        Self {
            key: d.key.into(),
            name: d.name.as_str().into(),
            doc: d.doc.as_str().into(),
        }
    }
}

/// Every command a script step can run: all but the script itself, the
/// Object category, whose commands work on the whole image's objects (core
/// tests that this category is exactly those commands), and dataset steps,
/// which run once after all images.
fn command_docs() -> Vec<CommandDoc> {
    let meta = all_command_meta();
    let mut docs: Vec<CommandDoc> = PipelineCommand::KEYS
        .iter()
        .filter(|key| **key != "script")
        .filter_map(|key| {
            let cmd = PipelineCommand::default_for_key(key)?;
            if matches!(
                cmd.category(),
                CommandCategory::Object | CommandCategory::Measure | CommandCategory::Dataset
            ) {
                return None;
            }
            let summary = meta
                .iter()
                .find(|m| m.name == cmd.name())
                .map_or("", |m| m.summary);
            let mut doc = String::new();
            if !summary.is_empty() {
                doc.push_str(summary);
                doc.push_str("\n\n");
            }
            for (name, def) in snippet_params(&cmd) {
                doc.push_str(&format!("{name}: {}", param_type_doc(&def)));
                if !def.description.is_empty() {
                    let first = def.description.lines().next().unwrap_or("");
                    doc.push_str(&format!("\n    {first}"));
                }
                doc.push('\n');
            }
            Some(CommandDoc {
                key,
                name: cmd.name().to_string(),
                doc: doc.trim_end().to_string(),
            })
        })
        .collect();
    docs.sort_by_key(|a| a.name.to_lowercase());
    docs
}

/// The settable parameters of `cmd` by full name, as a script writes them.
/// An empty list parameter gets one default entry so its fields show up.
fn snippet_params(cmd: &PipelineCommand) -> Vec<(String, ParameterDef)> {
    let mut cmd = cmd.clone();
    for p in cmd.to_parameters() {
        if p.param_type == ParamType::Group && p.groups.is_empty() {
            cmd.add_group_item(&p.name);
        }
    }
    fn walk(params: &[ParameterDef], prefix: &str, out: &mut Vec<(String, ParameterDef)>) {
        for p in params {
            let name = format!("{prefix}{}", p.name);
            match p.param_type {
                ParamType::Group => {
                    for (i, item) in p.groups.iter().enumerate() {
                        walk(item, &format!("{name}.{i}."), out);
                    }
                }
                ParamType::Label | ParamType::Script => {}
                _ => out.push((name, p.clone())),
            }
        }
    }
    let mut out = Vec::new();
    walk(&cmd.to_parameters(), "", &mut out);
    out
}

fn param_type_doc(def: &ParameterDef) -> String {
    let default = &def.default_value;
    match def.param_type {
        ParamType::Number | ParamType::Spinner | ParamType::Slider if def.max > def.min => {
            format!("number {}..={} (default {default})", def.min, def.max)
        }
        ParamType::Number | ParamType::Spinner | ParamType::Slider => {
            format!("number (default {default})")
        }
        ParamType::Toggle => format!("True/False (default {default})"),
        ParamType::Dropdown | ParamType::PixelUnits | ParamType::SizeUnits => {
            format!("one of {} (default {default})", def.options.join(", "))
        }
        ParamType::ObjClass => "object class id, -1 = none".into(),
        ParamType::SegClass => "segmentation class id".into(),
        ParamType::MultiObjClass | ParamType::MultiSegClass => {
            "list of class ids, e.g. [1, 2]".into()
        }
        ParamType::ImageChannel => "channel index".into(),
        ParamType::ImageAddress => "\"channel:N\", \"memory:N\" or \"scratchpad\"".into(),
        ParamType::Text | ParamType::FilePath => "text".into(),
        ParamType::Measurement => "a measurement's key, e.g. \"quality_01/focus_score\"".into(),
        ParamType::Group | ParamType::Label | ParamType::Script => String::new(),
    }
}

/// `eva.key(...)` with every setting at its current value, one per line,
/// indented for a cursor after `line_prefix`; a list setting gets one
/// entry. `None` for an unknown key.
fn run_snippet(key: &str, line_prefix: &str) -> Option<String> {
    let mut cmd = PipelineCommand::default_for_key(key)?;
    for p in cmd.to_parameters() {
        if p.param_type == ParamType::Group && p.groups.is_empty() {
            cmd.add_group_item(&p.name);
        }
    }
    let base: String = line_prefix
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let mut args = Vec::new();
    for p in cmd.to_parameters() {
        match p.param_type {
            ParamType::Label | ParamType::Script => {}
            ParamType::Group => {
                let entries: Vec<String> = p
                    .groups
                    .iter()
                    .map(|item| {
                        let fields: Vec<String> = item
                            .iter()
                            .filter(|f| {
                                !matches!(
                                    f.param_type,
                                    ParamType::Label | ParamType::Script | ParamType::Group
                                )
                            })
                            .map(|f| format!("{}: {}", python_text(&f.name), script_literal(f)))
                            .collect();
                        format!("{{{}}}", fields.join(", "))
                    })
                    .collect();
                args.push(format!(
                    "{}=[{}]",
                    evanalyzer_app::modules::script_keyword_name(&p.name),
                    entries.join(", ")
                ));
            }
            _ => args.push(format!(
                "{}={}",
                evanalyzer_app::modules::script_keyword_name(&p.name),
                script_literal(&p)
            )),
        }
    }
    let function = format!("eva.{key}");
    if args.is_empty() {
        return Some(format!("{function}()"));
    }
    let mut out = format!("{function}(\n");
    for arg in &args {
        out.push_str(&format!("{base}{INDENT}{arg},\n"));
    }
    out.push_str(&format!("{base})"));
    Some(out)
}

/// `text` as a Python string literal.
fn python_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A setting's current value as a Python literal.
fn script_literal(def: &ParameterDef) -> String {
    let value = def.value.as_str();
    match def.param_type {
        ParamType::Number
        | ParamType::Spinner
        | ParamType::Slider
        | ParamType::ObjClass
        | ParamType::SegClass
        | ParamType::ImageChannel => {
            if value.parse::<f64>().is_ok() {
                value.to_string()
            } else {
                "0".to_string()
            }
        }
        ParamType::Toggle => if value == "true" { "True" } else { "False" }.to_string(),
        ParamType::MultiObjClass | ParamType::MultiSegClass => {
            let ids: Vec<&str> = value
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .collect();
            format!("[{}]", ids.join(", "))
        }
        _ => python_text(value),
    }
}

// ----------------------------------------------------------------------------
// Editing helpers

#[derive(Debug, PartialEq)]
struct Edit {
    text: String,
    cursor: usize,
}

impl From<Edit> for ScriptEdit {
    fn from(e: Edit) -> Self {
        Self {
            text: SharedString::from(e.text),
            cursor: e.cursor as i32,
        }
    }
}

fn line_start(text: &str, cursor: usize) -> usize {
    text[..cursor].rfind('\n').map_or(0, |n| n + 1)
}

fn insert(text: &str, cursor: usize, insertion: &str, cursor_in_insertion: usize) -> Edit {
    let mut out = String::with_capacity(text.len() + insertion.len());
    out.push_str(&text[..cursor]);
    out.push_str(insertion);
    out.push_str(&text[cursor..]);
    Edit {
        text: out,
        cursor: cursor + cursor_in_insertion,
    }
}

/// Tab: spaces up to the next multiple of four columns.
fn indent(text: &str, cursor: usize) -> Edit {
    let column = text[line_start(text, cursor)..cursor].chars().count();
    let spaces = " ".repeat(INDENT_WIDTH - column % INDENT_WIDTH);
    insert(text, cursor, &spaces, spaces.len())
}

/// Enter: keeps the current line's indentation, one level deeper after a
/// `:` (a block) or an opening bracket. Between a pair like `(|)` the
/// closer moves to its own line, back at the outer indentation.
fn newline(text: &str, cursor: usize) -> Edit {
    let start = line_start(text, cursor);
    let before = &text[start..cursor];
    let base: String = before
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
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

/// A closing bracket typed on a line with only whitespace before the
/// cursor first removes one indentation level.
fn close_bracket(text: &str, cursor: usize, bracket: char) -> Edit {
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
    Edit {
        text: out,
        cursor: cursor - remove + bracket.len_utf8(),
    }
}

// --- Test ------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(TokenKind, &str)> {
        tokenize(src)
            .into_iter()
            .filter(|t| t.kind != TokenKind::Whitespace)
            .map(|t| (t.kind, &src[t.start..t.end]))
            .collect()
    }

    #[test]
    fn tokens_cover_the_whole_source() {
        let src = "x = foo(1.5e-3, \"a\\\"b\", '''x\n{y}''')  # done\nä = f\"{x}\"";
        let tokens = tokenize(src);
        let mut expected_start = 0;
        for t in &tokens {
            assert_eq!(t.start, expected_start);
            expected_start = t.end;
        }
        assert_eq!(expected_start, src.len());
    }

    #[test]
    fn tokenizer_classifies_python_constructs() {
        use TokenKind::*;
        assert_eq!(
            kinds(r#"if n := len("ab") + 0x1F:  # c"#),
            vec![
                (Keyword, "if"),
                (Ident, "n"),
                (Punct, ":"),
                (Punct, "="),
                (Function, "len"),
                (Punct, "("),
                (String, "\"ab\""),
                (Punct, ")"),
                (Punct, "+"),
                (Number, "0x1F"),
                (Punct, ":"),
                (Comment, "# c"),
            ]
        );
    }

    #[test]
    fn string_prefixes_belong_to_the_string() {
        use TokenKind::*;
        assert_eq!(
            kinds("f\"{a}\" rb'x' fr"),
            vec![(String, "f\"{a}\""), (String, "rb'x'"), (Ident, "fr")]
        );
    }

    #[test]
    fn a_triple_quoted_string_spans_lines() {
        assert_eq!(
            kinds("\"\"\"a\n\"b\"\n\"\"\" x"),
            vec![
                (TokenKind::String, "\"\"\"a\n\"b\"\n\"\"\""),
                (TokenKind::Ident, "x")
            ]
        );
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        assert_eq!(
            kinds("\"abc\nif"),
            vec![(TokenKind::String, "\"abc"), (TokenKind::Keyword, "if")]
        );
    }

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

    #[test]
    fn check_accepts_valid_and_reports_line_of_invalid_scripts() {
        assert!(check_syntax("a = 1\nprint(a)").ok);
        let d = check_syntax("a = 1\nb = = 2");
        assert!(!d.ok);
        assert_eq!(d.line, 2);
        assert!(!d.message.is_empty());
    }

    #[test]
    fn check_knows_params() {
        assert!(
            check_syntax(
                "import evanalyzer as eva\nstart = eva.param(100)\nend = eva.param(1000)\na = start"
            )
            .ok
        );
        let d =
            check_syntax("import evanalyzer as eva\nstart = eva.param(100)\nn = eva.param(1 + 1)");
        assert!(!d.ok);
        assert_eq!(d.line, 3);
        assert!(d.message.contains("plain value"), "{}", d.message);
    }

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

    #[test]
    fn indent_goes_to_next_tab_stop() {
        assert_eq!(
            indent("ab", 2),
            Edit {
                text: "ab  ".into(),
                cursor: 4
            }
        );
        assert_eq!(
            indent("x\n", 2),
            Edit {
                text: "x\n    ".into(),
                cursor: 6
            }
        );
    }

    #[test]
    fn newline_keeps_and_extends_indentation() {
        assert_eq!(
            newline("    a", 5),
            Edit {
                text: "    a\n    ".into(),
                cursor: 10
            }
        );
        assert_eq!(
            newline("if a:", 5),
            Edit {
                text: "if a:\n    ".into(),
                cursor: 10
            }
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
            Edit {
                text: "f(\n    )".into(),
                cursor: 8
            }
        );
        assert_eq!(
            close_bracket("f(a", 3, ')'),
            Edit {
                text: "f(a)".into(),
                cursor: 4
            }
        );
    }

    #[test]
    fn command_docs_offer_tile_commands_only() {
        let docs = command_docs();
        let keys: Vec<&str> = docs.iter().map(|d| d.key).collect();
        assert!(keys.contains(&"gaussian_blur"));
        assert!(keys.contains(&"threshold"));
        assert!(!keys.contains(&"voronoi"), "whole-image command offered");
        assert!(!keys.contains(&"script"));
        let blur = docs.iter().find(|d| d.key == "gaussian_blur").unwrap();
        assert!(blur.doc.contains("kernel_size: number"), "{}", blur.doc);
    }

    #[test]
    fn command_search_matches_name_and_key() {
        let docs = command_docs();
        let blur = docs.iter().find(|d| d.key == "gaussian_blur").unwrap();
        assert!(blur.matches("gauss"));
        assert!(blur.matches("GAUSSIAN BLUR"));
        assert!(blur.matches(""));
        assert!(!blur.matches("watershed"));
    }

    /// Every snippet passes the check the step makes before it runs: the
    /// names and every value it writes.
    #[test]
    fn every_snippet_is_a_valid_call() {
        for doc in command_docs() {
            let snippet = run_snippet(doc.key, "    ").unwrap();
            let src = format!("import evanalyzer as eva\nif True:\n    {snippet}\n");
            let d = check_syntax(&src);
            assert!(d.ok, "{}: {}\n{src}", doc.key, d.message);
        }
    }

    #[test]
    fn snippet_lists_defaults_and_list_entries() {
        let blur = run_snippet("gaussian_blur", "").unwrap();
        assert!(
            blur.starts_with("eva.gaussian_blur(\n    kernel_size=3,\n"),
            "{blur}"
        );
        assert!(blur.ends_with("\n)"), "{blur}");
        let threshold = run_snippet("threshold", "").unwrap();
        assert!(
            threshold.contains("thresholds=[{\"method\": \"Manual\""),
            "{threshold}"
        );
        assert!(run_snippet("no_such_command", "").is_none());
    }

    #[test]
    fn cursor_from_slint_is_clamped_to_a_char_boundary() {
        assert_eq!(to_offset("ä", 1), 0);
        assert_eq!(to_offset("ab", 99), 2);
        assert_eq!(to_offset("ab", -3), 0);
    }

    #[test]
    fn tokenizer_handles_constants_and_unterminated_literals() {
        use TokenKind::*;
        assert_eq!(
            kinds("True False None"),
            vec![(Number, "True"), (Number, "False"), (Number, "None")]
        );
        assert_eq!(
            kinds("print(0b101)"),
            vec![
                (Function, "print"),
                (Punct, "("),
                (Number, "0b101"),
                (Punct, ")")
            ]
        );
        assert_eq!(
            kinds("'''never\nclosed"),
            vec![(String, "'''never\nclosed")]
        );
    }

    /// The first numeric settable parameter of `key`'s snippet.
    fn numeric_param(key: &str) -> ParameterDef {
        let cmd = PipelineCommand::default_for_key(key).unwrap();
        snippet_params(&cmd)
            .into_iter()
            .map(|(_, def)| def)
            .find(|def| {
                matches!(
                    def.param_type,
                    ParamType::Number | ParamType::Spinner | ParamType::Slider
                )
            })
            .expect("a number parameter")
    }

    #[test]
    fn a_number_parameter_that_is_not_a_number_becomes_zero() {
        let mut def = numeric_param("gaussian_blur");
        def.value = "not a number".into();
        assert_eq!(script_literal(&def), "0");
        def.value = "2.5".into();
        assert_eq!(script_literal(&def), "2.5");
    }

    // -- the Slint callbacks ----------------------------------------------

    use slint::Model as _;

    fn attached_state() -> AppWindow {
        let ui = crate::editor::test_support::test_ui_window();
        ScriptEditorController::new(ui.as_weak()).attach_callbacks();
        ui
    }

    #[test]
    fn attach_callbacks_without_a_window_does_nothing() {
        ScriptEditorController::new(slint::Weak::default()).attach_callbacks();
    }

    #[test]
    fn the_editor_callbacks_highlight_check_and_format_the_text() {
        let ui = attached_state();
        let state = ui.global::<ScriptEditorState>();

        let shown = state.invoke_highlight("x = f(1)  # c".into());
        let expected: ScriptHighlight = highlight("x = f(1)  # c").into();
        assert_eq!(shown.keywords, expected.keywords);
        assert_eq!(shown.functions, expected.functions);
        assert_eq!(shown.numbers, expected.numbers);
        assert_eq!(shown.comments, expected.comments);
        assert_eq!(shown.line_numbers, expected.line_numbers);

        let ok = state.invoke_check("x = 1".into());
        assert!(ok.ok);
        let bad = state.invoke_check("x = ".into());
        assert!(!bad.ok);
        assert_eq!(bad.line, 1);
        assert!(!bad.message.is_empty());

        assert_eq!(
            state.invoke_format("if x:\n\ty()   ".into()),
            format_script("if x:\n\ty()   ")
        );
    }

    #[test]
    fn the_editor_callbacks_indent_break_lines_and_close_brackets() {
        let ui = attached_state();
        let state = ui.global::<ScriptEditorState>();

        let edit = state.invoke_indent("x".into(), 0);
        assert_eq!(edit.text, "    x");
        assert_eq!(edit.cursor, 4);

        let edit = state.invoke_newline("if x {}".into(), 6);
        assert_eq!((edit.text.to_string(), edit.cursor as usize), {
            let e = newline("if x {}", 6);
            (e.text, e.cursor)
        });

        let edit = state.invoke_close_bracket("{\n    ".into(), 6, "}".into());
        let expected = close_bracket("{\n    ", 6, '}');
        assert_eq!(edit.text, expected.text.as_str());
        assert_eq!(edit.cursor as usize, expected.cursor);

        // No bracket given: a closing brace.
        let edit = state.invoke_close_bracket("{\n    ".into(), 6, "".into());
        assert_eq!(edit.text, expected.text.as_str());
    }

    #[test]
    fn the_command_list_is_filtered_and_inserts_a_snippet_at_the_cursor() {
        let ui = attached_state();
        let state = ui.global::<ScriptEditorState>();

        let all = state.invoke_filter_commands("".into());
        assert_eq!(all.row_count(), command_docs().len());
        let found = state.invoke_filter_commands("gauss".into());
        let keys: Vec<String> = found.iter().map(|d| d.key.to_string()).collect();
        assert!(keys.contains(&"gaussian_blur".to_string()), "{keys:?}");
        let blur = found.iter().find(|d| d.key == "gaussian_blur").unwrap();
        assert!(!blur.name.is_empty());
        assert!(blur.doc.contains("kernel_size"));

        let edit = state.invoke_insert_command("  ".into(), 2, "gaussian_blur".into());
        let snippet = run_snippet("gaussian_blur", "  ").unwrap();
        assert_eq!(edit.text, format!("  {snippet}").as_str());
        assert_eq!(edit.cursor as usize, 2 + snippet.len());

        let edit = state.invoke_insert_command("abc".into(), 1, "no_such_command".into());
        assert_eq!(edit.text, "abc");
        assert_eq!(edit.cursor, 1);
    }
}

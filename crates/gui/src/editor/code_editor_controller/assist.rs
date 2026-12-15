//! # assist
//!
//! The code editor's help while typing, all from reading the text - nothing
//! runs: completion, the signature of the call the cursor is in,
//! the documentation of the name at the cursor (F1) and quick
//! fixes for the check's problems (Ctrl+.). Built on the forgiving
//! lexer, so half-typed code gets help too.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

#[cfg(test)]
mod type_tests;
mod types;

use super::check::Problem;
use super::editing::string_closed;
use super::lexer::{Token, TokenKind, tokenize};
use evanalyzer_app::modules::{BUILTIN_DOCS, CommandPhase, ScriptFunctionDoc, command_phase};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

/// The module scripts import.
const MODULE: &str = "evanalyzer";
/// Its function that runs one of the project's modules.
const USE_MODULE: &str = "use_module";
/// At most this many completions are offered.
const MAX_ITEMS: usize = 50;
/// Parameters shown before / after the current one in the signature.
const SIG_BEFORE: usize = 2;
const SIG_AFTER: usize = 3;

/// Python's keywords, offered as completions.
const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "break", "continue", "def", "del", "elif", "else", "except", "finally",
    "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass",
    "raise", "return", "try", "while", "with", "False", "None", "True",
];

/// One completion or quick fix: replaces `start..end` with `insert` and puts
/// the cursor `cursor` bytes into it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Item {
    pub label: String,
    pub detail: String,
    pub insert: String,
    pub cursor: usize,
    pub start: usize,
    pub end: usize,
}

/// The signature of the call the cursor is in, split around the current
/// argument (shown bold).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct SignatureHelp {
    /// `eva.gaussian_blur(`
    pub head: String,
    pub before: String,
    pub current: String,
    pub after: String,
    /// The current argument's documentation (first line).
    pub doc: String,
}

/// How the script names the module and what it imported from it.
#[derive(Debug, Default)]
struct Imports {
    /// Names bound to a module: (local name, module) - `eva` for
    /// evanalyzer, `math` for math.
    aliases: Vec<(String, String)>,
    /// Modules imported with `from m import *`.
    star: Vec<String>,
    /// `from evanalyzer import image as im`: (local name, module, function).
    names: Vec<(String, String, String)>,
}

impl Imports {
    /// The module `alias` names.
    fn module_of(&self, alias: &str) -> Option<&str> {
        self.aliases
            .iter()
            .find(|(a, _)| a == alias)
            .map(|(_, m)| m.as_str())
    }

    fn has_alias(&self, alias: &str) -> bool {
        self.module_of(alias).is_some()
    }
}

fn imports(src: &str) -> Imports {
    let mut out = Imports::default();
    for line in src.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("import ") {
            for part in rest.split(',').map(str::trim) {
                let mut words = part.split_whitespace();
                let Some(module) = words.next() else {
                    continue;
                };
                match (words.next(), words.next()) {
                    (Some("as"), Some(alias)) => {
                        out.aliases.push((alias.to_string(), module.to_string()))
                    }
                    (None, _) => out.aliases.push((module.to_string(), module.to_string())),
                    _ => {}
                }
            }
        } else if let Some((module, rest)) = line
            .strip_prefix("from ")
            .and_then(|r| r.split_once(" import "))
        {
            let module = module.trim().to_string();
            let rest = rest.trim_matches(|c| c == '(' || c == ')' || c == ' ');
            for part in rest.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                let words: Vec<&str> = part.split_whitespace().collect();
                match words.as_slice() {
                    ["*"] => out.star.push(module.clone()),
                    [name] => out
                        .names
                        .push((name.to_string(), module.clone(), name.to_string())),
                    [name, "as", local] => {
                        out.names
                            .push((local.to_string(), module.clone(), name.to_string()))
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// The function `module.name`.
fn find_function<'f>(
    functions: &'f [ScriptFunctionDoc],
    module: &str,
    name: &str,
) -> Option<&'f ScriptFunctionDoc> {
    functions
        .iter()
        .find(|f| f.module == module && f.name == name)
}

/// The function a bare `name` calls: imported by name or with `*`.
fn imported_function<'f>(
    imports: &Imports,
    functions: &'f [ScriptFunctionDoc],
    name: &str,
) -> Option<&'f ScriptFunctionDoc> {
    if let Some((_, m, f)) = imports.names.iter().find(|(local, ..)| local == name) {
        return find_function(functions, m, f);
    }
    imports
        .star
        .iter()
        .find_map(|m| find_function(functions, m, name))
}

/// The text's tokens without blanks and comments, and the text of each.
struct Code<'a> {
    src: &'a str,
    tokens: Vec<Token>,
}

impl<'a> Code<'a> {
    fn new(src: &'a str) -> Self {
        let tokens = tokenize(src)
            .into_iter()
            .filter(|t| !matches!(t.kind, TokenKind::Whitespace | TokenKind::Comment))
            .collect();
        Code { src, tokens }
    }

    fn text(&self, i: usize) -> &'a str {
        let t = &self.tokens[i];
        &self.src[t.start..t.end]
    }

    fn is(&self, i: usize, text: &str) -> bool {
        i < self.tokens.len() && self.text(i) == text
    }

    fn is_name(&self, i: usize) -> bool {
        i < self.tokens.len()
            && matches!(self.tokens[i].kind, TokenKind::Ident | TokenKind::Function)
    }

    /// Token `i` is a plain `=` (not part of `==`, `<=`, `+=`, ...).
    fn is_assign(&self, i: usize) -> bool {
        if !self.is(i, "=") {
            return false;
        }
        let t = self.tokens[i];
        let glued_before = i > 0
            && self.tokens[i - 1].end == t.start
            && self.tokens[i - 1].kind == TokenKind::Punct
            && "=!<>+-*/%&|^@:".contains(self.text(i - 1));
        let glued_after = self.is(i + 1, "=") && self.tokens[i + 1].start == t.end;
        !glued_before && !glued_after
    }

    /// A line break between tokens `i - 1` and `i`.
    fn new_line_before(&self, i: usize) -> bool {
        i == 0 || self.src[self.tokens[i - 1].end..self.tokens[i].start].contains('\n')
    }
}

/// The names the script defines (assignment targets, loop variables,
/// functions and their parameters, `as` names), and which of them hold an
/// image: assigned from a command that makes one, `use_module()` or
/// `image()`, or from an expression on an image.
#[derive(Debug, Default)]
struct Names {
    all: Vec<String>,
    images: Vec<String>,
}

fn names(code: &Code, imports: &Imports, functions: &[ScriptFunctionDoc]) -> Names {
    let mut out = Names::default();
    let add = |list: &mut Vec<String>, name: &str| {
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    };
    let returns_image = |d: &ScriptFunctionDoc| {
        d.module == MODULE
            && match d.command_key {
                // Whole-image and dataset commands make none.
                Some(key) => PipelineCommand::default_for_key(key)
                    .is_some_and(|c| command_phase(&c) == Ok(CommandPhase::Tile)),
                None => d.name == "image" || d.name == USE_MODULE,
            }
    };
    let n = code.tokens.len();
    let mut depth = 0usize;
    for i in 0..n {
        let text = code.text(i);
        match text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && code.is_assign(i) {
            // Targets: the names of this statement before the `=`.
            let mut targets = Vec::new();
            let mut j = i;
            while j > 0 && !code.new_line_before(j) {
                j -= 1;
                if code.is_name(j) && (j == 0 || !code.is(j - 1, ".")) {
                    targets.push(code.text(j).to_string());
                }
                if code.is(j, "=") {
                    break;
                }
            }
            // The value: up to the end of the line (outside brackets).
            let mut k = i + 1;
            let mut inner = 0usize;
            let mut image = false;
            while k < n && (inner > 0 || !code.new_line_before(k)) {
                match code.text(k) {
                    "(" | "[" | "{" => inner += 1,
                    ")" | "]" | "}" => inner = inner.saturating_sub(1),
                    _ => {}
                }
                let called = |k: usize| code.is(k + 1, "(");
                if code.is_name(k)
                    && code.is(k + 1, ".")
                    && let Some(module) = imports.module_of(code.text(k))
                {
                    if k + 2 < n
                        && called(k + 2)
                        && find_function(functions, module, code.text(k + 2))
                            .is_some_and(returns_image)
                    {
                        image = true;
                    }
                } else if code.is_name(k) && !code.is(k.wrapping_sub(1), ".") {
                    let name = code.text(k);
                    let imported = imported_function(imports, functions, name);
                    if called(k) && imported.is_some_and(returns_image) {
                        image = true;
                    }
                    // An image in an expression.
                    if !code.is(k + 1, ".") && out.images.iter().any(|n| n == name) {
                        image = true;
                    }
                }
                k += 1;
            }
            for t in &targets {
                add(&mut out.all, t);
                if image {
                    add(&mut out.images, t);
                } else {
                    out.images.retain(|n| n != t);
                }
            }
        }
        match text {
            "for" if code.tokens[i].kind == TokenKind::Keyword => {
                let mut j = i + 1;
                while j < n && !code.is(j, "in") {
                    if code.is_name(j) {
                        add(&mut out.all, code.text(j));
                    }
                    j += 1;
                }
            }
            "def" if code.is_name(i + 1) => {
                add(&mut out.all, code.text(i + 1));
                let mut j = i + 3;
                while j < n && !code.is(j, ")") {
                    if code.is_name(j)
                        && (code.is(j - 1, "(") || code.is(j - 1, ",") || code.is(j - 1, "*"))
                    {
                        add(&mut out.all, code.text(j));
                    }
                    j += 1;
                }
            }
            "as" if code.is_name(i + 1) => add(&mut out.all, code.text(i + 1)),
            _ => {}
        }
    }
    out
}

/// A parameter as a signature shows it.
#[derive(Debug, Clone, PartialEq)]
struct Param {
    shown: String,
    name: String,
    keyword_only: bool,
    star: bool,
}

/// The parameters of `name(a, b=1, *, c=2)`.
fn parse_signature(signature: &str) -> Vec<Param> {
    let Some(open) = signature.find('(') else {
        return Vec::new();
    };
    let inner = signature[open + 1..]
        .strip_suffix(')')
        .unwrap_or(&signature[open + 1..]);
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut start) = (0i32, None, 0);
    for (i, c) in inner.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    let mut keyword_only = false;
    let mut out = Vec::new();
    for p in parts.into_iter().filter(|p| !p.is_empty()) {
        if p == "*" {
            keyword_only = true;
            continue;
        }
        let star = p.starts_with('*');
        let name = p
            .trim_start_matches('*')
            .split('=')
            .next()
            .unwrap_or("")
            .trim();
        out.push(Param {
            shown: p.to_string(),
            name: name.to_string(),
            keyword_only,
            star,
        });
        keyword_only |= star;
    }
    out
}

/// A function the cursor's call goes to.
#[derive(Debug, Clone)]
struct Callable {
    /// As called: `eva.gaussian_blur`, `len`.
    label: String,
    params: Vec<Param>,
    /// Docs per parameter name.
    docs: Vec<(String, String)>,
    /// The module function it calls (a command's settings); `None` for a
    /// built-in.
    function: Option<ScriptFunctionDoc>,
    /// The first argument of the call, when it's a text.
    first_text: Option<String>,
}

/// `object.name(` as the signature shows it: a longer object by its type,
/// `DataFrame.dropna(`.
fn member_label(code: &Code, dot: usize, name: &str, f: &ScriptFunctionDoc) -> String {
    let alone = dot >= 1 && code.is_name(dot - 1) && (dot < 2 || !code.is(dot - 2, "."));
    let object = if alone { code.text(dot - 1) } else { &f.title };
    format!("{object}.{name}")
}

/// Everything known about the script: imports, names, the module.
struct Scope<'a> {
    code: Code<'a>,
    imports: Imports,
    names: Names,
    functions: &'a [ScriptFunctionDoc],
}

impl<'a> Scope<'a> {
    fn new(src: &'a str, functions: &'a [ScriptFunctionDoc]) -> Self {
        let code = Code::new(src);
        let imports = imports(src);
        let names = names(&code, &imports, functions);
        Scope {
            code,
            imports,
            names,
            functions,
        }
    }

    fn function(&self, module: &str, name: &str) -> Option<&'a ScriptFunctionDoc> {
        find_function(self.functions, module, name)
    }

    fn imported(&self, name: &str) -> Option<&'a ScriptFunctionDoc> {
        imported_function(&self.imports, self.functions, name)
    }

    fn module_callable(&self, label: String, f: &ScriptFunctionDoc) -> Callable {
        Callable {
            label,
            params: parse_signature(&f.signature),
            docs: f
                .params
                .iter()
                .map(|(shown, doc)| {
                    let name = shown
                        .trim_start_matches('*')
                        .split('=')
                        .next()
                        .unwrap_or("");
                    (name.to_string(), doc.clone())
                })
                .collect(),
            function: Some(f.clone()),
            first_text: None,
        }
    }

    /// What `object.name` or `name` calls.
    fn callable(&self, object: Option<&str>, name: &str) -> Option<Callable> {
        match object {
            Some(obj) if self.imports.has_alias(obj) => self
                .imports
                .module_of(obj)
                .and_then(|m| self.function(m, name))
                .map(|f| self.module_callable(format!("{obj}.{name}"), f)),
            Some(_) => None,
            None => {
                if let Some(f) = self.imported(name) {
                    return Some(self.module_callable(name.to_string(), f));
                }
                BUILTIN_DOCS
                    .iter()
                    .find(|d| d.name == name)
                    .map(|d| Callable {
                        label: name.to_string(),
                        params: parse_signature(d.signature),
                        docs: Vec::new(),
                        function: None,
                        first_text: None,
                    })
            }
        }
    }

    /// The method or attribute that token `i` names, from the type of what
    /// stands before its `.`.
    fn member(&self, i: usize) -> Option<&'a ScriptFunctionDoc> {
        if i < 2 || !self.code.is(i - 1, ".") {
            return None;
        }
        let reader = types::Reader::new(&self.code, &self.imports, self.functions, None)?;
        let of = reader.before_dot(i - 1)?.members()?;
        reader.member(of, self.code.text(i))
    }

    /// The call the cursor is in: the callable, the index of the current
    /// positional argument, the keyword being written (`kernel_size=`) and
    /// the keywords already given.
    fn call_at(&self, cursor: usize) -> Option<(Callable, usize, Option<String>, Vec<String>)> {
        struct Frame {
            open: usize,
            commas: usize,
            keyword: Option<String>,
            given: Vec<String>,
        }
        let code = &self.code;
        let mut stack: Vec<Frame> = Vec::new();
        for i in 0..code.tokens.len() {
            if code.tokens[i].start >= cursor {
                break;
            }
            match code.text(i) {
                "(" | "[" | "{" => stack.push(Frame {
                    open: i,
                    commas: 0,
                    keyword: None,
                    given: Vec::new(),
                }),
                ")" | "]" | "}" => {
                    stack.pop();
                }
                "," => {
                    if let Some(f) = stack.last_mut() {
                        f.commas += 1;
                        f.keyword = None;
                    }
                }
                _ if code.is_name(i)
                    && code.is_assign(i + 1)
                    && code.tokens[i + 1].end <= cursor =>
                {
                    if let Some(f) = stack.last_mut() {
                        f.keyword = Some(code.text(i).to_string());
                        f.given.push(code.text(i).to_string());
                    }
                }
                _ => {}
            }
        }
        let frame = stack.pop()?;
        if !code.is(frame.open, "(") || frame.open == 0 || !code.is_name(frame.open - 1) {
            return None;
        }
        let name = code.text(frame.open - 1);
        let object =
            (frame.open >= 3 && code.is(frame.open - 2, ".") && code.is_name(frame.open - 3))
                .then(|| code.text(frame.open - 3));
        // `ax.plot(`, `df["a"].dropna(`
        let called = self
            .member(frame.open - 1)
            .filter(|f| f.signature.contains('('));
        let mut callable = match called {
            Some(f) => self.module_callable(member_label(code, frame.open - 2, name, f), f),
            // A call or an index before the `.`: no module.
            None if object.is_none() && frame.open >= 2 && code.is(frame.open - 2, ".") => {
                return None;
            }
            None => self.callable(object, name)?,
        };
        let first = frame.open + 1;
        callable.first_text = (first < code.tokens.len()
            && code.tokens[first].kind == TokenKind::String)
            .then(|| {
                code.text(first)
                    .trim_matches(|c| c == '"' || c == '\'')
                    .to_string()
            });
        Some((callable, frame.commas, frame.keyword, frame.given))
    }
}

/// Inside a string or a comment at `cursor`: no completion there.
fn in_literal(src: &str, cursor: usize) -> bool {
    tokenize(src).iter().any(|t| match t.kind {
        TokenKind::String => {
            t.start < cursor && (cursor < t.end || !string_closed(&src[t.start..t.end]))
        }
        TokenKind::Comment => t.start < cursor && cursor <= t.end,
        _ => false,
    })
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// First sentence of `text`, at most 70 characters.
fn short(text: &str) -> String {
    let first = text.lines().next().unwrap_or("");
    let first = first
        .split(". ")
        .next()
        .unwrap_or(first)
        .trim_end_matches('.');
    if first.chars().count() > 70 {
        let cut: String = first.chars().take(69).collect();
        format!("{cut}…")
    } else {
        first.to_string()
    }
}

/// What the project offers as a setting's value: its classes, the selected
/// image's channels and the memory slots its pipelines use - each as
/// (value as the script writes it, what it is).
#[derive(Debug, Clone, Default)]
pub(super) struct ValueSources {
    pub classes: Vec<(String, String)>,
    pub channels: Vec<(String, String)>,
    pub slots: Vec<(String, String)>,
    /// The project's modules, for `eva.use_module`.
    pub modules: Vec<ModuleChoice>,
    /// The table a chart's script reads.
    pub table: Option<TableColumns>,
}

/// A table the app hands to the script.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TableColumns {
    /// The file name the script reads it by.
    pub file: String,
    pub columns: Vec<String>,
}

/// A module a script can use.
#[derive(Debug, Clone, Default)]
pub(super) struct ModuleChoice {
    pub name: String,
    pub description: String,
    pub settings: Vec<ParameterDef>,
}

impl ValueSources {
    /// The settings of the module `call` uses.
    fn module_settings(&self, call: &Callable) -> &[ParameterDef] {
        let is_use = call
            .function
            .as_ref()
            .is_some_and(|f| f.module == MODULE && f.name == USE_MODULE);
        self.modules
            .iter()
            .find(|m| is_use && call.first_text.as_deref() == Some(&m.name))
            .map_or(&[], |m| &m.settings)
    }
}

/// `ImageMath` as people read it: `Image Math` (`AIObject` → `AI Object`).
fn spaced(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() && chars[i - 1] != ' ' {
            let prev_lower = chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit();
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev_lower || (chars[i - 1].is_uppercase() && next_lower) {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// The default of a module's setting as the script writes it.
fn default_literal(def: &ParameterDef) -> String {
    let mut def = def.clone();
    def.value = def.default_value.clone();
    evanalyzer_app::project::script_steps::literal(&def)
}

/// The project's modules at the first argument of `eva.use_module(` -
/// right after the bracket or in the text there. `None`: the cursor is
/// elsewhere.
fn complete_module(
    src: &str,
    cursor: usize,
    functions: &[ScriptFunctionDoc],
    sources: &ValueSources,
) -> Option<Vec<Item>> {
    let scope = Scope::new(src, functions);
    let (call, index, keyword, _) = scope.call_at(cursor)?;
    let is_use = call
        .function
        .as_ref()
        .is_some_and(|f| f.module == MODULE && f.name == USE_MODULE);
    if !is_use || index > 0 || keyword.is_some_and(|k| k != "module") {
        return None;
    }
    let code = &scope.code;
    let last = code.tokens.iter().rposition(|t| t.start < cursor)?;
    let t = code.tokens[last];
    let (start, end, typed) = if t.kind == TokenKind::String {
        let closed = string_closed(&src[t.start..t.end]);
        if closed && cursor >= t.end {
            return None;
        }
        (t.start, t.end, &src[t.start + 1..cursor])
    } else if code.is(last, "(") || code.is_assign(last) {
        (cursor, cursor, "")
    } else {
        return None;
    };
    let typed = typed.to_lowercase();
    let items = sources
        .modules
        .iter()
        .filter(|m| m.name.to_lowercase().contains(&typed))
        .take(MAX_ITEMS)
        .map(|m| {
            let insert = format!("{:?}", m.name);
            Item {
                label: insert.clone(),
                detail: short(&m.description),
                cursor: insert.len(),
                insert,
                start,
                end,
            }
        })
        .collect();
    Some(items)
}

/// The values setting `name` of `call` takes: (literal, what it is), in
/// the setting's order. Empty for free values (numbers, text).
fn value_choices(call: &Callable, name: &str, sources: &ValueSources) -> Vec<(String, String)> {
    let of_module = sources
        .module_settings(call)
        .iter()
        .find(|def| def.name == name);
    let Some(def) = of_module.cloned().or_else(|| {
        call.function
            .as_ref()
            .and_then(|f| f.command_key)
            .and_then(|key| evanalyzer_app::modules::script_setting(key, name))
    }) else {
        return Vec::new();
    };
    let of_module = of_module.map(default_literal);
    let default = of_module.as_deref().unwrap_or_else(|| {
        call.params
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.shown.split_once('='))
            .map_or("", |(_, d)| d.trim())
    });
    let mark = |literal: &str, detail: String| {
        if literal == default {
            if detail.is_empty() {
                "default".to_string()
            } else {
                format!("{detail} · default")
            }
        } else {
            detail
        }
    };
    let squash = |s: &str| s.to_lowercase().replace([' ', '_', '-'], "");
    match def.param_type {
        ParamType::Dropdown | ParamType::PixelUnits | ParamType::SizeUnits => def
            .options
            .iter()
            .map(|label| {
                let literal = format!("{:?}", def.script_choice(label));
                let detail = if squash(label) == squash(def.script_choice(label)) {
                    String::new()
                } else {
                    label.clone()
                };
                let detail = mark(&literal, detail);
                (literal, detail)
            })
            .collect(),
        ParamType::Toggle => ["True", "False"]
            .iter()
            .map(|v| (v.to_string(), mark(v, String::new())))
            .collect(),
        ParamType::ObjClass | ParamType::SegClass => sources
            .classes
            .iter()
            .map(|(v, d)| (v.clone(), mark(v, d.clone())))
            .collect(),
        ParamType::ImageChannel => sources
            .channels
            .iter()
            .map(|(v, d)| (v.clone(), mark(v, d.clone())))
            .collect(),
        ParamType::ImageAddress => {
            let mut out = vec![(
                "\"scratchpad\"".to_string(),
                "the image being worked on".into(),
            )];
            out.extend(
                sources
                    .channels
                    .iter()
                    .map(|(v, d)| (format!("\"channel:{v}\""), d.clone())),
            );
            out.extend(sources.slots.iter().cloned());
            out.into_iter()
                .map(|(v, d)| {
                    let d = mark(&v, d);
                    (v, d)
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Completions for a setting's value: right after `name=`, in the string
/// after it, or on a word after it. The item replaces the whole value.
/// `None`: the cursor is on no setting's value (or it takes free values).
fn complete_value(
    src: &str,
    cursor: usize,
    explicit: bool,
    functions: &[ScriptFunctionDoc],
    sources: &ValueSources,
) -> Option<Vec<Item>> {
    let code = Code::new(src);
    let at = code
        .tokens
        .iter()
        .position(|t| t.start < cursor && cursor <= t.end);
    // (index of `=`, value start, value end, typed prefix)
    let (eq, start, end, prefix) = match at {
        Some(i) if code.is_assign(i) && code.tokens[i].end == cursor => (i, cursor, cursor, ""),
        Some(i) if i >= 1 && code.is_assign(i - 1) => {
            let t = code.tokens[i];
            match t.kind {
                TokenKind::String => {
                    let body = &src[t.start..t.end];
                    let quote = body.find(['"', '\''])?;
                    let closed = string_closed(body);
                    // Right after the closing quote: the value is written.
                    if closed && cursor == t.end {
                        return None;
                    }
                    let inner = (t.start + quote + 1).min(cursor);
                    (i - 1, t.start, t.end, &src[inner..cursor])
                }
                TokenKind::Ident | TokenKind::Keyword | TokenKind::Number if cursor == t.end => {
                    (i - 1, t.start, t.end, &src[t.start..cursor])
                }
                _ => return None,
            }
        }
        Some(_) => return None,
        None => {
            // After `= ` (blanks only).
            let i = code.tokens.iter().rposition(|t| t.end <= cursor)?;
            let t = code.tokens[i];
            if !code.is_assign(i) || !src[t.end..cursor].chars().all(|c| c == ' ' || c == '\t') {
                return None;
            }
            (i, cursor, cursor, "")
        }
    };
    if eq == 0 || !code.is_name(eq - 1) {
        return None;
    }
    let name = code.text(eq - 1);
    let scope = Scope::new(src, functions);
    let (call, _, keyword, _) = scope.call_at(cursor)?;
    if keyword.as_deref() != Some(name) {
        return None;
    }
    let choices = value_choices(&call, name, sources);
    if choices.is_empty() {
        return None;
    }
    let squash = |s: &str| {
        s.trim_matches(|c| c == '"' || c == '\'')
            .to_lowercase()
            .replace([' ', '_', '-'], "")
    };
    let typed = squash(prefix);
    let mut scored: Vec<(u8, usize, Item)> = Vec::new();
    for (i, (literal, detail)) in choices.into_iter().enumerate() {
        let value = squash(&literal);
        let score = if value.starts_with(&typed) {
            0
        } else if value.contains(&typed) || squash(&detail).contains(&typed) {
            1
        } else {
            continue;
        };
        // The value is already written.
        if !explicit && literal == src[start..end] {
            return Some(Vec::new());
        }
        scored.push((
            score,
            i,
            Item {
                label: literal.clone(),
                detail,
                cursor: literal.len(),
                insert: literal,
                start,
                end,
            },
        ));
    }
    scored.sort_by_key(|(s, i, _)| (*s, *i));
    Some(
        scored
            .into_iter()
            .take(MAX_ITEMS)
            .map(|(.., item)| item)
            .collect(),
    )
}

/// A table's columns in the string at the cursor: `df["..."]`,
/// `df.groupby("...")`. The item replaces the whole string. `None`: no
/// column's name stands there.
fn complete_column(
    src: &str,
    cursor: usize,
    explicit: bool,
    functions: &[ScriptFunctionDoc],
    sources: &ValueSources,
) -> Option<Vec<Item>> {
    let code = Code::new(src);
    let at = code
        .tokens
        .iter()
        .position(|t| t.start < cursor && cursor <= t.end)?;
    let t = code.tokens[at];
    let text = &src[t.start..t.end];
    if at == 0 || t.kind != TokenKind::String || !text.starts_with(['"', '\'']) {
        return None;
    }
    let closed = string_closed(text);
    if closed && cursor == t.end {
        return None;
    }
    let imports = imports(src);
    let reader = types::Reader::new(&code, &imports, functions, sources.table.as_ref())?;
    let place = reader.column_place(at)?;
    let columns = place.columns.as_deref().map_or(&[][..], Vec::as_slice);
    let typed = &src[t.start + 1..cursor];
    let lower = typed.to_lowercase();
    // The name is already written.
    if !explicit && closed && cursor + 1 == t.end && columns.iter().any(|c| c == typed) {
        return Some(Vec::new());
    }
    let quote = &text[..1];
    let item = |name: &String| {
        let insert = if name.contains(['"', '\'', '\\']) {
            format!("{name:?}")
        } else {
            format!("{quote}{name}{quote}")
        };
        Item {
            label: name.clone(),
            detail: "column".into(),
            cursor: insert.len(),
            insert,
            start: t.start,
            end: if closed { t.end } else { cursor },
        }
    };
    let starts = |c: &&String| c.to_lowercase().starts_with(&lower);
    let within = |c: &&String| !starts(c) && c.to_lowercase().contains(&lower);
    Some(
        columns
            .iter()
            .filter(starts)
            .chain(columns.iter().filter(within))
            .take(MAX_ITEMS)
            .map(item)
            .collect(),
    )
}

/// Completions at `cursor`. Typing (`explicit` false) offers them only
/// after a letter or `.`, and a setting's values right after its `=`;
/// Ctrl+Space (`explicit`) also on an empty word.
pub(super) fn complete(
    src: &str,
    cursor: usize,
    explicit: bool,
    functions: &[ScriptFunctionDoc],
    sources: &ValueSources,
) -> Vec<Item> {
    if !sources.modules.is_empty()
        && let Some(items) = complete_module(src, cursor, functions, sources)
    {
        return items;
    }
    if let Some(items) = complete_value(src, cursor, explicit, functions, sources) {
        return items;
    }
    if let Some(items) = complete_column(src, cursor, explicit, functions, sources) {
        return items;
    }
    if in_literal(src, cursor) {
        return Vec::new();
    }
    let before = &src[..cursor];
    let start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word_char(*c))
        .last()
        .map_or(cursor, |(i, _)| i);
    let prefix = &src[start..cursor];
    if prefix.starts_with(|c: char| c.is_ascii_digit()) {
        return Vec::new();
    }
    let member = before[..start].ends_with('.');
    if !explicit && prefix.is_empty() && !member {
        return Vec::new();
    }
    let scope = Scope::new(src, functions);
    let call_follows = src[cursor..].starts_with('(');
    // (label, detail, insert, cursor in insert, rank)
    let mut found: Vec<(String, String, String, usize, u8)> = Vec::new();
    let callable = |label: &str, detail: String, rank: u8| {
        if call_follows {
            (
                label.to_string(),
                detail,
                label.to_string(),
                label.len(),
                rank,
            )
        } else {
            (
                label.to_string(),
                detail,
                format!("{label}()"),
                label.len() + 1,
                rank,
            )
        }
    };
    if member {
        let object: String = before[..start - 1]
            .chars()
            .rev()
            .take_while(|c| is_word_char(*c))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if let Some(module) = scope.imports.module_of(&object) {
            for f in functions.iter().filter(|f| f.module == module) {
                let detail = if f.command_key.is_some() {
                    format!("{} · {}", spaced(&f.title), f.group)
                } else {
                    short(&f.summary)
                };
                found.push(callable(&f.name, detail, 0));
            }
        } else {
            let of = scope
                .code
                .tokens
                .iter()
                .position(|t| t.end == start)
                .and_then(|dot| {
                    types::Reader::new(&scope.code, &scope.imports, functions, None)?
                        .before_dot(dot)
                })
                .and_then(|t| t.members());
            // Not clear what it is: nothing rather than something wrong.
            let Some(of) = of else {
                return Vec::new();
            };
            for f in functions.iter().filter(|f| f.of == Some(of)) {
                let detail = short(&f.summary);
                if f.signature.contains('(') {
                    found.push(callable(&f.name, detail, 0));
                } else {
                    found.push((f.name.clone(), detail, f.name.clone(), f.name.len(), 0));
                }
            }
        }
    } else {
        if let Some((call, _, keyword, given)) = scope.call_at(cursor)
            && keyword.is_none()
        {
            for def in sources.module_settings(&call) {
                if given.contains(&def.name) {
                    continue;
                }
                let label = format!("{}=", def.name);
                let detail = format!("= {} · {}", default_literal(def), short(&def.display_name));
                let len = label.len();
                found.push((label.clone(), detail, label, len, 0));
            }
            for p in call
                .params
                .iter()
                .filter(|p| !p.star && p.shown.contains('='))
            {
                if given.contains(&p.name) {
                    continue;
                }
                let doc = call
                    .docs
                    .iter()
                    .find(|(n, _)| *n == p.name)
                    .map_or(String::new(), |(_, d)| short(d));
                let default = p.shown.split_once('=').map_or("", |(_, d)| d);
                let detail = if doc.is_empty() {
                    format!("= {default}")
                } else {
                    format!("= {default} · {doc}")
                };
                let label = format!("{}=", p.name);
                let len = label.len();
                found.push((label.clone(), detail, label, len, 0));
            }
        }
        for name in &scope.names.all {
            let kind = if scope.names.images.contains(name) {
                "image"
            } else {
                "variable"
            };
            found.push((name.clone(), kind.to_string(), name.clone(), name.len(), 1));
        }
        for (alias, module) in &scope.imports.aliases {
            found.push((
                alias.clone(),
                format!("module {module}"),
                alias.clone(),
                alias.len(),
                1,
            ));
        }
        for (local, module, f) in &scope.imports.names {
            if let Some(doc) = scope.function(module, f) {
                found.push(callable(local, short(&doc.summary), 1));
            }
        }
        for module in &scope.imports.star {
            for f in functions.iter().filter(|f| &f.module == module) {
                found.push(callable(&f.name, short(&f.summary), 1));
            }
        }
        for d in BUILTIN_DOCS {
            found.push(callable(d.name, short(d.summary), 2));
        }
        for k in KEYWORDS {
            found.push((k.to_string(), "keyword".into(), k.to_string(), k.len(), 3));
        }
    }

    let lower = prefix.to_lowercase();
    let mut scored: Vec<(u8, u8, String, Item)> = Vec::new();
    for (label, detail, insert, at, rank) in found {
        let name = label.trim_end_matches('=').to_lowercase();
        let score = if name.starts_with(&lower) {
            0
        } else if !lower.is_empty() && name.contains(&lower) {
            1
        } else {
            continue;
        };
        // The word is already complete.
        if label == prefix {
            continue;
        }
        if scored.iter().any(|(_, _, l, _)| *l == label) {
            continue;
        }
        scored.push((
            score,
            rank,
            label.clone(),
            Item {
                label,
                detail,
                insert,
                cursor: at,
                start,
                end: cursor,
            },
        ));
    }
    scored.sort_by_key(|a| (a.0, a.1, a.2.to_lowercase()));
    scored
        .into_iter()
        .take(MAX_ITEMS)
        .map(|(.., item)| item)
        .collect()
}

/// The signature of the call the cursor is in, a few parameters around
/// the current one.
pub(super) fn signature(
    src: &str,
    cursor: usize,
    functions: &[ScriptFunctionDoc],
) -> Option<SignatureHelp> {
    if in_literal(src, cursor) {
        return None;
    }
    let scope = Scope::new(src, functions);
    let (call, commas, keyword, _) = scope.call_at(cursor)?;
    // A keyword being typed (`si` before `sigma=`).
    let word_start = src[..cursor]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word_char(*c))
        .last()
        .map_or(cursor, |(i, _)| i);
    let word = &src[word_start..cursor];
    let typed = (!word.is_empty() && src[..word_start].trim_end().ends_with([',', '(']))
        .then(|| {
            call.params
                .iter()
                .position(|p| !p.star && p.name.starts_with(word))
        })
        .flatten();
    let current = match &keyword {
        Some(k) => call.params.iter().position(|p| p.name == *k),
        None if typed.is_some() => typed,
        None => {
            let positional: Vec<usize> = (0..call.params.len())
                .filter(|i| !call.params[*i].keyword_only || call.params[*i].star)
                .collect();
            positional
                .get(commas)
                .copied()
                .or_else(|| positional.iter().copied().find(|i| call.params[*i].star))
        }
    };
    let shown: Vec<&str> = call.params.iter().map(|p| p.shown.as_str()).collect();
    let (before, cur, after) = match current {
        Some(c) => {
            let from = c.saturating_sub(SIG_BEFORE);
            let to = (c + 1 + SIG_AFTER).min(shown.len());
            let mut before = if from > 0 {
                "…, ".to_string()
            } else {
                String::new()
            };
            for p in &shown[from..c] {
                before.push_str(p);
                before.push_str(", ");
            }
            let mut after = String::new();
            for p in &shown[c + 1..to] {
                after.push_str(", ");
                after.push_str(p);
            }
            if to < shown.len() {
                after.push_str(", …");
            }
            (before, shown[c].to_string(), after)
        }
        None => {
            let mut all = shown[..shown.len().min(SIG_AFTER + 2)].join(", ");
            if shown.len() > SIG_AFTER + 2 {
                all.push_str(", …");
            }
            (all, String::new(), String::new())
        }
    };
    let doc = current
        .and_then(|c| call.docs.iter().find(|(n, _)| *n == call.params[c].name))
        .map_or(String::new(), |(_, d)| short(d));
    Some(SignatureHelp {
        head: format!("{}(", call.label),
        before,
        current: cur,
        after: format!("{after})"),
        doc,
    })
}

/// The command table entry (`cmd:`, `fn:`, `py:`) of the name at the
/// cursor (or right before it), for F1.
pub(super) fn doc_at(src: &str, cursor: usize, functions: &[ScriptFunctionDoc]) -> Option<String> {
    let start = src[..cursor]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word_char(*c))
        .last()
        .map_or(cursor, |(i, _)| i);
    let end = cursor
        + src[cursor..]
            .chars()
            .take_while(|c| is_word_char(*c))
            .map(char::len_utf8)
            .sum::<usize>();
    let name = &src[start..end];
    if name.is_empty() {
        return None;
    }
    let scope = Scope::new(src, functions);
    let object: Option<String> = src[..start].strip_suffix('.').map(|b| {
        let rev: String = b.chars().rev().take_while(|c| is_word_char(*c)).collect();
        rev.chars().rev().collect()
    });
    let entry = |f: &ScriptFunctionDoc| super::commands::entry_id(f);
    let member = scope
        .code
        .tokens
        .iter()
        .position(|t| t.start == start)
        .and_then(|i| scope.member(i));
    if let Some(f) = member {
        return Some(entry(f));
    }
    match object.as_deref() {
        Some(obj) if scope.imports.has_alias(obj) => scope
            .imports
            .module_of(obj)
            .and_then(|m| scope.function(m, name))
            .map(entry),
        Some(_) => None,
        None => {
            if let Some(f) = scope.imported(name) {
                return Some(entry(f));
            }
            BUILTIN_DOCS
                .iter()
                .find(|d| d.name == name)
                .map(|d| format!("py:{}", d.name))
        }
    }
}

/// What the hover card shows for the word under the mouse (canvas C).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Hover {
    /// The hovered token's bytes: the card stays while the mouse is on it.
    pub start: usize,
    pub end: usize,
    /// A function: its whole signature, `eva.blur(img=None, *, kernel_size=3)`
    /// on one line when it fits in the card, else one parameter per line;
    /// a setting: its parameter with the default, `op="erode"  # default`.
    pub head: String,
    /// A command's name and category ("Image Math · Preprocess"); "" else.
    pub title: String,
    pub doc: String,
    /// A value the setting doesn't take: what is wrong and the choice
    /// meant (shown first); "" else.
    pub problem: String,
    /// A setting's choices as Python literals (`"white_top_hat"`, `True`).
    pub choices: Vec<String>,
    /// The choice the code sets.
    pub current: Option<usize>,
    /// The choice `problem` suggests (the first).
    pub suggested: Option<usize>,
    /// The bytes of the setting's value in the code - a picked choice
    /// replaces them.
    pub value: Option<(usize, usize)>,
}

/// The hover card for the token at byte `offset`: a function's signature
/// and summary, or a setting's meaning and choices (on its name or its
/// value). A signature longer than `cols` characters gets one parameter per
/// line. `None` on anything else (blanks, comments, other names).
pub(super) fn hover(
    src: &str,
    offset: usize,
    cols: usize,
    functions: &[ScriptFunctionDoc],
) -> Option<Hover> {
    let token = tokenize(src)
        .into_iter()
        .find(|t| t.start <= offset && offset < t.end)?;
    if !matches!(
        token.kind,
        TokenKind::Ident | TokenKind::Function | TokenKind::String | TokenKind::Keyword
    ) {
        return None;
    }
    let code = Code::new(src);
    let i = code.tokens.iter().position(|t| t.start == token.start)?;
    // A setting: its name before `=`, or its value after `name=`.
    let keyword = if code.is_name(i) && code.is_assign(i + 1) {
        Some(i)
    } else if i >= 2 && code.is_assign(i - 1) && code.is_name(i - 2) {
        Some(i - 2)
    } else {
        None
    };
    let scope = Scope::new(src, functions);
    // `name = value` outside a call is an assignment: the name itself.
    let setting = keyword.and_then(|k| setting_hover(&scope, &code, k));
    let mut out = match setting {
        Some(h) => h,
        None if code.is_name(i) => function_hover(&scope, &code, i, cols)?,
        None => return None,
    };
    out.start = token.start;
    out.end = token.end;
    Some(out)
}

/// The choice `wrong` most likely meant: one it starts or is contained in,
/// else the nearest by edits (at most a third of its letters wrong).
fn meant(wrong: &str, choices: &[String]) -> Option<usize> {
    let squash = |s: &str| {
        s.trim_matches(|c| c == '"' || c == '\'')
            .to_lowercase()
            .replace([' ', '_', '-'], "")
    };
    let wrong = squash(wrong);
    if wrong.is_empty() {
        return None;
    }
    let all: Vec<String> = choices.iter().map(|c| squash(c)).collect();
    if let Some(i) = all.iter().position(|c| c.starts_with(&wrong)) {
        return Some(i);
    }
    if let Some(i) = all.iter().position(|c| c.contains(&wrong)) {
        return Some(i);
    }
    let edits = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.chars().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for j in 0..b.len() {
                let cur = row[j + 1];
                row[j + 1] = (prev + usize::from(ca != b[j]))
                    .min(row[j] + 1)
                    .min(cur + 1);
                prev = cur;
            }
        }
        row[b.len()]
    };
    let limit = (wrong.chars().count() / 3).max(1);
    all.iter()
        .enumerate()
        .map(|(i, c)| (edits(&wrong, c), i))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, i)| i)
}

/// The card of keyword argument `code.tokens[k]` (`op` in `op="erode"`).
fn setting_hover(scope: &Scope, code: &Code, k: usize) -> Option<Hover> {
    let (call, ..) = scope.call_at(code.tokens[k].start)?;
    let name = code.text(k);
    let param = call.params.iter().find(|p| p.name == name && !p.star)?;
    let doc = call
        .docs
        .iter()
        .find(|(n, _)| n == name)
        .map_or(String::new(), |(_, d)| d.clone());
    let def = call
        .function
        .as_ref()
        .and_then(|f| f.command_key)
        .and_then(|key| evanalyzer_app::modules::script_setting(key, name));
    let mut choices: Vec<String> = match &def {
        Some(d)
            if matches!(
                d.param_type,
                ParamType::Dropdown | ParamType::PixelUnits | ParamType::SizeUnits
            ) =>
        {
            d.script_choices()
                .iter()
                .map(|c| format!("{c:?}"))
                .collect()
        }
        Some(d) if d.param_type == ParamType::Toggle => vec!["True".into(), "False".into()],
        _ => Vec::new(),
    };
    // The value right after `=`: a literal a choice can replace.
    let v = k + 2;
    let value = (v < code.tokens.len()
        && matches!(
            code.tokens[v].kind,
            TokenKind::String | TokenKind::Number | TokenKind::Keyword | TokenKind::Ident
        ))
    .then(|| (code.tokens[v].start, code.tokens[v].end));
    let squash = |s: &str| {
        s.trim_matches(|c| c == '"' || c == '\'')
            .to_lowercase()
            .replace([' ', '_', '-'], "")
    };
    let current = value.and_then(|(a, b)| {
        let set = squash(&code.src[a..b]);
        choices.iter().position(|c| squash(c) == set)
    });
    // A string none of the choices: what is wrong, the meant one first.
    let mut problem = String::new();
    let mut suggested = None;
    if let Some((a, b)) = value
        && current.is_none()
        && !choices.is_empty()
        && code.src[a..b].starts_with(['"', '\''])
    {
        let wrong = &code.src[a..b];
        problem = format!("{wrong} is no choice of {name}.");
        if let Some(i) = meant(wrong, &choices) {
            let c = choices.remove(i);
            problem.push_str(&format!(" Did you mean {c}?"));
            choices.insert(0, c);
            suggested = Some(0);
        }
    }
    let head = if param.shown.contains('=') {
        format!("{}  # default", param.shown)
    } else {
        param.shown.clone()
    };
    Some(Hover {
        head,
        doc,
        problem,
        choices,
        current,
        suggested,
        value,
        ..Hover::default()
    })
}

/// `label(params)` on one line when it has at most `cols` characters,
/// else one parameter per line, indented, each with a comma (as code
/// formatters write it).
fn format_call(label: &str, params: &[Param], cols: usize) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(params.len() + 1);
    let mut star = false;
    for p in params {
        if p.keyword_only && !p.star && !star {
            parts.push("*");
        }
        star |= p.keyword_only || p.star;
        parts.push(&p.shown);
    }
    let one = format!("{label}({})", parts.join(", "));
    if one.chars().count() <= cols || parts.is_empty() {
        return one;
    }
    let mut out = format!("{label}(\n");
    for p in parts {
        out.push_str("    ");
        out.push_str(p);
        out.push_str(",\n");
    }
    out.push(')');
    out
}

/// A signature `name(a, b=1)` formatted for the card, called as `label`.
fn format_signature(label: &str, signature: &str, cols: usize) -> String {
    if !signature.trim_end().ends_with(')') {
        return signature.replacen(signature.split('(').next().unwrap_or(""), label, 1);
    }
    format_call(label, &parse_signature(signature), cols)
}

/// The card of the function name `code.tokens[i]` (`blur` in `eva.blur(`,
/// `len`).
fn function_hover(scope: &Scope, code: &Code, i: usize, cols: usize) -> Option<Hover> {
    let name = code.text(i);
    let object = (i >= 2 && code.is(i - 1, ".") && code.is_name(i - 2)).then(|| code.text(i - 2));
    let of_function = |label: String, f: &ScriptFunctionDoc| {
        let title = if f.command_key.is_some() {
            spaced(&f.title)
        } else {
            f.title.clone()
        };
        Hover {
            head: format_signature(&label, &f.signature, cols),
            title: if f.group.is_empty() {
                title
            } else {
                format!("{title} · {}", f.group)
            },
            doc: f.summary.clone(),
            ..Hover::default()
        }
    };
    if let Some(f) = scope.member(i) {
        return Some(of_function(member_label(code, i - 1, name, f), f));
    }
    // A member of something unknown, `rows().len`: no function.
    if object.is_none() && i >= 1 && code.is(i - 1, ".") {
        return None;
    }
    match object {
        Some(obj) if scope.imports.has_alias(obj) => scope
            .imports
            .module_of(obj)
            .and_then(|m| scope.function(m, name))
            .map(|f| of_function(format!("{obj}.{name}"), f)),
        Some(_) => None,
        None => {
            if let Some(f) = scope.imported(name) {
                return Some(of_function(name.to_string(), f));
            }
            BUILTIN_DOCS.iter().find(|d| d.name == name).map(|d| Hover {
                head: format_signature(d.name, d.signature, cols),
                doc: d.summary.to_string(),
                ..Hover::default()
            })
        }
    }
}

/// Quick fixes for the problems on the cursor's line (Ctrl+.).
pub(super) fn fixes(
    src: &str,
    cursor: usize,
    problems: &[Problem],
    functions: &[ScriptFunctionDoc],
) -> Vec<Item> {
    let line = src[..cursor].matches('\n').count();
    let line_start = src[..cursor].rfind('\n').map_or(0, |n| n + 1);
    let line_end = src[cursor..].find('\n').map_or(src.len(), |n| cursor + n);
    let scope = Scope::new(src, functions);
    let mut out: Vec<Item> = Vec::new();
    for p in problems.iter().filter(|p| p.line == line) {
        let text = &src[p.start..p.end];
        // The last name in the marked text is the wrong one.
        let name_end = text
            .char_indices()
            .rev()
            .find(|(_, c)| is_word_char(*c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let name_start = text[..name_end]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word_char(*c))
            .last()
            .map_or(name_end, |(i, _)| i);
        let (ns, ne) = (p.start + name_start, p.start + name_end);
        let wrong = &src[ns..ne];
        if let Some(s) = &p.suggestion {
            out.push(Item {
                label: format!("Change to `{s}`"),
                detail: p.message.clone(),
                insert: s.clone(),
                cursor: s.len(),
                start: ns,
                end: ne,
            });
        }
        let undefined = p.message.contains("is not defined");
        if undefined && !wrong.is_empty() {
            if let Some((alias, module)) = scope
                .imports
                .aliases
                .iter()
                .find(|(_, m)| scope.function(m, wrong).is_some())
            {
                let insert = format!("{alias}.{wrong}");
                out.push(Item {
                    label: format!("Use `{insert}`"),
                    detail: format!("a function of {module}"),
                    cursor: insert.len(),
                    insert,
                    start: ns,
                    end: ne,
                });
            }
            let module_imported = |m: &str| scope.imports.aliases.iter().any(|(_, x)| x == m);
            if wrong != MODULE
                && !module_imported(wrong)
                && scope.functions.iter().any(|f| f.module == wrong)
            {
                let insert = format!("import {wrong}\n");
                out.push(Item {
                    label: format!("Add `import {wrong}`"),
                    detail: "at the start of the script".into(),
                    cursor: 0,
                    insert,
                    start: 0,
                    end: 0,
                });
            }
            let alias_of = super::commands::ALIASES.iter().find(|(alias, module)| {
                (wrong == *alias || (wrong == *module && *module == MODULE))
                    && (*module == MODULE || scope.functions.iter().any(|f| f.module == *module))
            });
            if let Some(&(alias, module)) = alias_of
                && !module_imported(module)
            {
                let insert = match module.rsplit_once('.') {
                    _ if wrong == module => format!("import {module}\n"),
                    // `from scipy import stats`
                    Some((parent, last)) if last == alias => {
                        format!("from {parent} import {alias}\n")
                    }
                    _ => format!("import {module} as {alias}\n"),
                };
                out.push(Item {
                    label: format!("Add `{}`", insert.trim_end()),
                    detail: "at the start of the script".into(),
                    cursor: 0,
                    insert,
                    start: 0,
                    end: 0,
                });
            }
        }
        if p.unsupported || p.message.contains("No module named") {
            let mut end = line_end;
            if end < src.len() {
                end += 1;
            }
            out.push(Item {
                label: "Remove this line".into(),
                detail: p.message.clone(),
                insert: String::new(),
                cursor: 0,
                start: line_start,
                end,
            });
        }
    }
    out.dedup_by(|a, b| a.label == b.label);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodeEditorUse;
    use crate::editor::code_editor_controller::check::problems;
    use evanalyzer_app::modules::script_functions;

    fn labels(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    /// The text with `|` marking the cursor, without it.
    fn at(text: &str) -> (String, usize) {
        let cursor = text.find('|').unwrap();
        (text.replacen('|', "", 1), cursor)
    }

    fn hover_at(text: &str) -> Option<Hover> {
        let (src, cursor) = at(text);
        hover(&src, cursor, 1000, &script_functions())
    }

    #[test]
    fn hover_on_a_command_shows_its_signature_title_and_summary() {
        let h = hover_at("import evanalyzer as eva\neva.mor|phological_command(op=\"close\")\n")
            .expect("a card");
        assert!(
            h.head
                .starts_with("eva.morphological_command(img=None, *, op="),
            "{}",
            h.head
        );
        // Never cut: every parameter, on one line while it fits.
        assert!(
            !h.head.contains('…') && !h.head.contains('\n'),
            "{}",
            h.head
        );
        assert!(h.head.ends_with(')'), "{}", h.head);
        assert!(h.title.starts_with("Morphological"), "{}", h.title);
        assert!(!h.doc.is_empty());
        assert!(h.choices.is_empty());
        // The card stays on the whole name.
        assert_eq!(h.start, 29);
        assert_eq!(h.end, 29 + "morphological_command".len());
    }

    #[test]
    fn hover_on_a_setting_or_its_value_shows_the_choices_and_the_one_set() {
        let src =
            "import evanalyzer as eva\neva.morphological_command(\n    o|p=\"white_top_hat\",\n)\n";
        let h = hover_at(src).expect("a card");
        assert!(h.head.starts_with("op="), "{}", h.head);
        assert!(
            h.choices.contains(&"\"erode\"".to_string()),
            "{:?}",
            h.choices
        );
        let set = h.current.expect("the value is a choice");
        assert_eq!(h.choices[set], "\"white_top_hat\"");
        let (plain, _) = at(src);
        let (a, b) = h.value.unwrap();
        assert_eq!(&plain[a..b], "\"white_top_hat\"");
        // On the value: the same card.
        let on_value = hover_at(&src.replace("o|p=\"white", "op=\"wh|ite")).unwrap();
        assert_eq!(on_value.choices, h.choices);
        // A label written the old way is still recognised.
        let old = hover_at(&src.replace("white_top_hat", "White Top Hat")).unwrap();
        assert_eq!(old.current, Some(set));
    }

    #[test]
    fn hover_knows_dependent_settings_and_toggles() {
        // `size_radius` only exists once `size="radius"`.
        let h = hover_at(
            "import evanalyzer as eva\neva.morphological_command(size=\"radius\", size_rad|ius=4)\n",
        )
        .expect("a card");
        assert!(h.head.starts_with("size_radius="), "{}", h.head);
        assert!(h.choices.is_empty());
        let t =
            hover_at("import evanalyzer as eva\neva.image_math(swap_op|erands=True)\n").unwrap();
        assert_eq!(t.choices, vec!["True", "False"]);
        assert_eq!(t.current, Some(0));
    }

    #[test]
    fn hover_shows_nothing_on_blanks_comments_and_plain_names() {
        assert!(hover_at("import evanalyzer as eva\n# eva.bl|ur\n").is_none());
        assert!(hover_at("x = 1\ny = |x\n").is_none());
        assert!(hover_at("x = 1 |  \n").is_none());
        let len = hover_at("n = le|n([1])\n").expect("a built-in");
        assert!(len.head.starts_with("len("), "{}", len.head);
    }

    fn complete_at(text: &str, explicit: bool) -> Vec<Item> {
        complete_with(text, explicit, &ValueSources::default())
    }

    fn complete_with(text: &str, explicit: bool, sources: &ValueSources) -> Vec<Item> {
        let (src, cursor) = at(text);
        complete(&src, cursor, explicit, &script_functions(), sources)
    }

    #[test]
    fn a_long_signature_gets_one_parameter_per_line() {
        let (src, cursor) = at("import evanalyzer as eva
eva.image_ma|th(operand=\"invert\")
");
        let h = hover(&src, cursor, 40, &script_functions()).expect("a card");
        let lines: Vec<&str> = h.head.lines().collect();
        assert_eq!(lines[0], "eva.image_math(");
        assert_eq!(*lines.last().unwrap(), ")");
        assert!(
            lines[1..lines.len() - 1]
                .iter()
                .all(|l| l.starts_with("    ") && l.ends_with(',')),
            "{}",
            h.head
        );
        assert!(
            lines.iter().any(|l| l.trim_start().starts_with("operand=")),
            "{}",
            h.head
        );
        // The title as people read it, not the command's key.
        assert!(h.title.starts_with("Image Math"), "{}", h.title);
    }

    #[test]
    fn camel_case_names_are_spaced() {
        assert_eq!(spaced("ImageMath"), "Image Math");
        assert_eq!(spaced("AIObjectClassifier"), "AI Object Classifier");
        assert_eq!(spaced("Image Math"), "Image Math");
        assert_eq!(spaced("Blur"), "Blur");
    }

    #[test]
    fn a_wrong_value_names_the_problem_and_the_choice_meant_first() {
        let h = hover_at(
            "import evanalyzer as eva
eva.image_math(operand=\"in|v\")
",
        )
        .expect("a card");
        assert_eq!(h.suggested, Some(0));
        assert_eq!(h.choices[0], "\"invert\"");
        assert_eq!(
            h.problem,
            "\"inv\" is no choice of operand. Did you mean \"invert\"?"
        );
        assert_eq!(h.current, None);
        // A right value: no problem.
        let ok = hover_at(
            "import evanalyzer as eva
eva.image_math(operand=\"inv|ert\")
",
        )
        .unwrap();
        assert!(ok.problem.is_empty() && ok.suggested.is_none());
        // Nothing near: the problem without a guess.
        let far = hover_at(
            "import evanalyzer as eva
eva.image_math(operand=\"qq|qqqqqq\")
",
        )
        .unwrap();
        assert_eq!(far.problem, "\"qqqqqqqq\" is no choice of operand.");
        assert_eq!(far.suggested, None);
    }

    #[test]
    fn a_setting_value_completes_right_after_its_equals_sign() {
        let items = complete_at(
            "import evanalyzer as eva
eva.image_math(operand=|)",
            false,
        );
        assert!(
            labels(&items).contains(&"\"invert\""),
            "{:?}",
            labels(&items)
        );
        let none = items.iter().find(|i| i.label == "\"none\"").unwrap();
        assert!(none.detail.contains("default"), "{}", none.detail);
        let start = "import evanalyzer as eva
eva.image_math(operand="
            .len();
        assert_eq!((none.start, none.end), (start, start));
        // Also after a blank, and with Ctrl+Space.
        assert!(
            !complete_at(
                "import evanalyzer as eva
eva.image_math(operand= |)",
                false
            )
            .is_empty()
        );
        assert!(
            !complete_at(
                "import evanalyzer as eva
eva.image_math(operand=|)",
                true
            )
            .is_empty()
        );
        // A number takes no list: the usual names instead (none while typing).
        assert!(
            complete_at(
                "import evanalyzer as eva
eva.gaussian_blur(sigma=|)",
                false
            )
            .is_empty()
        );
    }

    #[test]
    fn typing_in_the_quotes_filters_and_replaces_the_whole_string() {
        let src = "import evanalyzer as eva
eva.image_math(operand=\"inv|\")";
        let items = complete_at(src, false);
        assert_eq!(labels(&items)[0], "\"invert\"");
        let start = "import evanalyzer as eva
eva.image_math(operand="
            .len();
        assert_eq!(
            (items[0].start, items[0].end),
            (start, start + "\"inv\"".len())
        );
        assert_eq!(items[0].cursor, "\"invert\"".len());
        // Done: the value written, the cursor after it - no list.
        assert!(
            complete_at(
                "import evanalyzer as eva
eva.image_math(operand=\"invert\"|)",
                false
            )
            .is_empty()
        );
        // Toggles: True / False.
        let t = complete_at(
            "import evanalyzer as eva
eva.image_math(swap_operands=Fa|)",
            false,
        );
        assert_eq!(labels(&t), ["False"]);
    }

    #[test]
    fn project_values_complete_classes_channels_and_slots() {
        let sources = ValueSources {
            classes: vec![("1".into(), "Nuclei".into()), ("2".into(), "Spots".into())],
            channels: vec![("0".into(), "DAPI".into())],
            slots: vec![("\"memory:1\"".into(), "used in the pipelines".into())],
            modules: Vec::new(),
            table: None,
        };
        let a = complete_with(
            "import evanalyzer as eva
eva.image_math(second_image_address=|)",
            false,
            &sources,
        );
        let l = labels(&a);
        assert!(
            l.contains(&"\"scratchpad\"")
                && l.contains(&"\"channel:0\"")
                && l.contains(&"\"memory:1\""),
            "{l:?}"
        );
        // Filtered by the name too ("DAPI").
        let d = complete_with(
            "import evanalyzer as eva
eva.image_math(second_image_address=\"dap|\")",
            false,
            &sources,
        );
        assert_eq!(labels(&d), ["\"channel:0\""]);
    }

    #[test]
    fn the_module_alias_lists_its_functions() {
        let items = complete_at("import evanalyzer as eva\nimg = eva.gauss|", false);
        assert_eq!(labels(&items)[0], "gaussian_blur");
        assert_eq!(items[0].insert, "gaussian_blur()");
        assert_eq!(items[0].cursor, "gaussian_blur(".len());
        assert_eq!(items[0].start, "import evanalyzer as eva\nimg = eva.".len());
        assert!(items[0].detail.contains("Gaussian"), "{}", items[0].detail);
        // Just after the dot every function.
        assert!(complete_at("import evanalyzer as eva\neva.|", false).len() > 20);
        // With a bracket already there only the name goes in.
        let items = complete_at("import evanalyzer as eva\neva.gauss|(img)", false);
        assert_eq!(items[0].insert, "gaussian_blur");
    }

    #[test]
    fn a_calls_keywords_come_first_without_those_given() {
        let items = complete_at(
            "import evanalyzer as eva\neva.gaussian_blur(kernel_size=5, s|",
            false,
        );
        assert_eq!(labels(&items)[0], "sigma=");
        assert!(!labels(&items).contains(&"kernel_size="));
        assert!(items[0].detail.starts_with("= "), "{}", items[0].detail);
        // Builtins have keywords too.
        let items = complete_at("x = sorted([2, 1], rev|", false);
        assert_eq!(labels(&items)[0], "reverse=");
    }

    #[test]
    fn names_of_the_script_builtins_and_keywords_are_offered() {
        let items = complete_at("rounds = 3\nfor round_no in range(4):\n    r|", false);
        let l = labels(&items);
        assert!(
            l.contains(&"rounds")
                && l.contains(&"round_no")
                && l.contains(&"round")
                && l.contains(&"range")
                && l.contains(&"return"),
            "{l:?}"
        );
        // Names of the script before builtins before keywords.
        assert!(l.iter().position(|x| *x == "rounds") < l.iter().position(|x| *x == "range"));
        assert!(l.iter().position(|x| *x == "range") < l.iter().position(|x| *x == "return"));
        assert_eq!(
            items.iter().find(|i| i.label == "range").unwrap().insert,
            "range()"
        );
    }

    #[test]
    fn no_completion_in_strings_comments_numbers_or_without_a_word() {
        assert!(complete_at("x = 'ab|'", false).is_empty());
        assert!(complete_at("x = 1  # ab|", false).is_empty());
        assert!(complete_at("x = 12|", false).is_empty());
        assert!(complete_at("x = |", false).is_empty());
        // Ctrl+Space also on an empty word.
        assert!(!complete_at("x = |", true).is_empty());
        // A complete word alone offers nothing more for it.
        assert!(!labels(&complete_at("print|", false)).contains(&"print"));
    }

    /// Images have no members: their pixels aren't known while the script
    /// runs.
    #[test]
    fn images_are_named_and_have_no_members() {
        let src = "import evanalyzer as eva\nmask = eva.gaussian_blur(kernel_size=3)\nmas|";
        assert_eq!(complete_at(src, false)[0].detail, "image");
        assert!(complete_at(&src.replace("mas|", "mask.|"), false).is_empty());
        // A whole-image command makes none.
        let src = "import evanalyzer as eva\nmask = eva.voronoi()\nmas|";
        assert_eq!(complete_at(src, false)[0].detail, "variable");
    }

    #[test]
    fn a_module_use_completes_the_projects_modules_and_their_settings() {
        let mut blur = PipelineCommand::default_for_key("gaussian_blur")
            .unwrap()
            .to_parameters()
            .remove(0);
        blur.name = "blur".into();
        blur.display_name = "Blur size".into();
        blur.default_value = "5".into();
        let sources = ValueSources {
            modules: vec![ModuleChoice {
                name: "Nuclei".into(),
                description: "Finds nuclei".into(),
                settings: vec![blur],
            }],
            ..ValueSources::default()
        };
        let src = "import evanalyzer as eva\neva.use_module(|)";
        let items = complete_with(src, false, &sources);
        assert_eq!(labels(&items), ["\"Nuclei\""]);
        assert_eq!(items[0].detail, "Finds nuclei");
        let items = complete_with(&src.replace("(|)", "(\"nu|\")"), false, &sources);
        assert_eq!(items[0].insert, "\"Nuclei\"");
        let (a, b) = (items[0].start, items[0].end);
        assert_eq!(&src.replace("(|)", "(\"nu\")")[a..b], "\"nu\"");
        let items = complete_with(&src.replace("(|)", "(\"Nuclei\", b|)"), false, &sources);
        assert_eq!(labels(&items)[0], "blur=");
        assert_eq!(items[0].detail, "= 5 · Blur size");
    }

    #[test]
    fn star_and_named_imports_are_known() {
        let items = complete_at("from evanalyzer import *\nimg = gaussian_b|", false);
        assert_eq!(labels(&items)[0], "gaussian_blur");
        let items = complete_at("from evanalyzer import image as im\nx = i|", false);
        assert!(labels(&items).contains(&"im"));
    }

    #[test]
    fn the_signature_marks_the_current_argument() {
        let f = script_functions();
        let (src, cursor) = at("x = round(2.5, |)");
        let s = signature(&src, cursor, &f).unwrap();
        assert_eq!(
            (
                s.head.as_str(),
                s.before.as_str(),
                s.current.as_str(),
                s.after.as_str()
            ),
            ("round(", "number, ", "ndigits=None", ")")
        );
        let (src, cursor) = at("import evanalyzer as eva\neva.gaussian_blur(img, sigma=|)");
        let s = signature(&src, cursor, &f).unwrap();
        assert_eq!(s.head, "eva.gaussian_blur(");
        assert!(s.current.starts_with("sigma="), "{s:?}");
        assert!(s.before.starts_with("img=None, kernel_size="), "{s:?}");
        // A keyword being typed is the current one.
        let (src, cursor) = at("import evanalyzer as eva\neva.gaussian_blur(img, si|)");
        assert!(
            signature(&src, cursor, &f)
                .unwrap()
                .current
                .starts_with("sigma=")
        );
        // A nested call: the inner one.
        let (src, cursor) = at("print(len(|))");
        assert_eq!(signature(&src, cursor, &f).unwrap().head, "len(");
        // Outside calls and in strings: none.
        let (src, cursor) = at("x = 1|");
        assert!(signature(&src, cursor, &f).is_none());
        let (src, cursor) = at("print('a, |')");
        assert!(signature(&src, cursor, &f).is_none());
    }

    #[test]
    fn a_long_signature_shows_the_parameters_around_the_current_one() {
        let params: Vec<String> = (0..10).map(|i| format!("p{i}=0")).collect();
        let f = vec![ScriptFunctionDoc {
            module: MODULE.into(),
            name: "many".into(),
            command_key: None,
            title: "many".into(),
            category: "Images".into(),
            group: String::new(),
            signature: format!("many({})", params.join(", ")),
            summary: String::new(),
            params: params
                .iter()
                .map(|p| (p.clone(), format!("doc of {p}")))
                .collect(),
            of: None,
            gives: None,
        }];
        let (src, cursor) = at("import evanalyzer as e\ne.many(p5=|)");
        let s = signature(&src, cursor, &f).unwrap();
        assert_eq!(s.before, "…, p3=0, p4=0, ");
        assert_eq!(s.current, "p5=0");
        assert_eq!(s.after, ", p6=0, p7=0, p8=0, …)");
        assert_eq!(s.doc, "doc of p5=0");
    }

    #[test]
    fn f1_finds_the_entry_of_the_name_at_the_cursor() {
        let f = script_functions();
        let find = |text: &str| {
            let (src, cursor) = at(text);
            doc_at(&src, cursor, &f).unwrap_or_default()
        };
        assert_eq!(
            find("import evanalyzer as eva\neva.gaus|sian_blur()"),
            "cmd:gaussian_blur"
        );
        assert_eq!(find("import evanalyzer as eva\neva.image|()"), "fn:image");
        assert_eq!(find("x = le|n([])"), "py:len");
        assert_eq!(find("x = 1|"), "");
    }

    /// An export script's usual short names are imported as people write
    /// them: `import pandas as pd`, `from scipy import stats`.
    #[test]
    fn quick_fixes_import_the_usual_short_names() {
        let f = evanalyzer_app::exports::internal_script::functions();
        let fix = |text: &str| {
            let (src, cursor) = at(text);
            let p = problems(&src, CodeEditorUse::ExportScript);
            fixes(&src, cursor, &p, &f)
                .into_iter()
                .map(|i| i.label)
                .collect::<Vec<_>>()
        };
        let found = fix("t = stats.ttest_ind|([1, 2], [3, 4])");
        assert!(
            found.contains(&"Add `from scipy import stats`".to_string()),
            "{found:?}"
        );
        let found = fix("x = pd.read_csv|('a.csv')");
        assert!(
            found.contains(&"Add `import pandas as pd`".to_string()),
            "{found:?}"
        );
        let found = fix("plt.plot|([1])");
        assert!(
            found.contains(&"Add `import matplotlib.pyplot as plt`".to_string()),
            "{found:?}"
        );
    }

    #[test]
    fn quick_fixes_offer_the_name_meant_and_the_module() {
        let f = script_functions();
        let fix = |text: &str| {
            let (src, cursor) = at(text);
            let p = problems(&src, CodeEditorUse::PipelineScript);
            let items = fixes(&src, cursor, &p, &f);
            items
                .into_iter()
                .map(|i| {
                    (
                        i.label.clone(),
                        format!("{}{}{}", &src[..i.start], i.insert, &src[i.end..]),
                    )
                })
                .collect::<Vec<_>>()
        };
        let found = fix("import evanalyzer as eva\nimg = eva.image()\nx = imgg|");
        assert!(
            found
                .iter()
                .any(|(l, t)| l == "Change to `img`" && t.ends_with("x = img")),
            "{found:?}"
        );
        let found = fix("import evanalyzer as eva\nx = gaussian_blur|()");
        assert!(
            found
                .iter()
                .any(|(l, t)| l == "Use `eva.gaussian_blur`"
                    && t.ends_with("x = eva.gaussian_blur()")),
            "{found:?}"
        );
        let found = fix("x = eva.image|()");
        assert!(
            found
                .iter()
                .any(|(_, t)| t.starts_with("import evanalyzer as eva\nx = ")),
            "{found:?}"
        );
        let found = fix("import os|\nx = 1");
        assert!(
            found
                .iter()
                .any(|(l, t)| l == "Remove this line" && t == "x = 1"),
            "{found:?}"
        );
        assert!(fix("x = 1|").is_empty());
    }

    #[test]
    fn signatures_are_split_into_parameters() {
        let p = parse_signature("print(*values, sep=' ', end='\\n')");
        assert_eq!(
            p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["values", "sep", "end"]
        );
        assert!(p[0].star && p[1].keyword_only);
        let p = parse_signature("f(a, b=(1, 2), *, c=3)");
        assert_eq!(
            p.iter().map(|p| p.shown.as_str()).collect::<Vec<_>>(),
            ["a", "b=(1, 2)", "c=3"]
        );
        assert!(!p[1].keyword_only && p[2].keyword_only);
    }

    #[test]
    fn math_and_statistics_complete_sign_and_offer_their_import() {
        let f = script_functions();
        let items = complete_at("import math\nr = math.sq|", false);
        assert!(
            items.iter().any(|i| i.label == "sqrt"),
            "{:?}",
            items.iter().map(|i| &i.label).collect::<Vec<_>>()
        );
        // Only math's functions after `math.`, none of evanalyzer's.
        assert!(!items.iter().any(|i| i.label == "gaussian_blur"));
        let items = complete_at("import statistics as st\nm = st.med|", false);
        assert!(items.iter().any(|i| i.label == "median"));
        let items = complete_at("from math import *\nx = hyp|", false);
        assert!(items.iter().any(|i| i.label == "hypot"));

        let (src, cursor) = at("import math\nx = math.log(2, |)");
        let s = signature(&src, cursor, &f).unwrap();
        assert!(s.head.starts_with("math.log("), "{}", s.head);

        let (src, cursor) = at("import math as m\nm.sq|rt(2)");
        assert_eq!(doc_at(&src, cursor, &f).as_deref(), Some("fn:math.sqrt"));

        let (src, cursor) = at("x = math|.sqrt(2)");
        let p = problems(&src, CodeEditorUse::PipelineScript);
        let fixed: Vec<String> = fixes(&src, cursor, &p, &f)
            .into_iter()
            .map(|i| format!("{}{}{}", &src[..i.start], i.insert, &src[i.end..]))
            .collect();
        assert!(
            fixed.iter().any(|t| t == "import math\nx = math.sqrt(2)"),
            "{fixed:?}"
        );
    }
}

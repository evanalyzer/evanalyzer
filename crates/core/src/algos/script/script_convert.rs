//! # script_convert
//!
//! Steps ↔ script (R20): pipeline steps written as the Python of a Script
//! step, and a Script step turned into the steps it runs.
//!
//! Steps → Python always works. Every setting is written out (not only the
//! changed ones), so the code shows what the step does:
//!
//! ```python
//! import evanalyzer as eva
//!
//! # --- Find nuclei ---
//! # Tuned on image 2
//! eva.threshold(
//!     id="",
//!     thresholds=[{"method": "Manual", ...}],
//! )
//!
//! # off: eva.fill_holes(
//! # off: )
//! ```
//!
//! A section is a `# --- Title ---` line (its note the comments under it,
//! `# ---` ends it), a step's note the comments right above its call, a
//! step that is off its call with `# off: ` before every line. A Script
//! step's code is copied in with its params at their set values, a module
//! use is an `eva.use_module("Nuclei", channel=0)`.
//!
//! Python → steps: a straight-line script (imports, calls of commands with
//! plain values, comments) comes back as it was, with its sections, notes
//! and the steps that are off. Of every other script the steps are the
//! commands it records: loops unrolled, params and variables as their
//! values, images used again later kept with Image Cache steps.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_bridge::{
    PYTHON_KEYWORDS, command_from_settings, command_key, command_settings, entry_paths,
    function_name,
};
use crate::algos::script::script_executor::{check_script, literal_settings, record_script};
use crate::algos::script::script_module::{KnownModules, MODULE, USE_MODULE};
use crate::algos::script::script_params::{self, PARAM_FUNCTIONS, to_value};
use crate::algos::script::script_recorder::Work;
use crate::job::modules::module_parameters;
use evanalyzer_cfg::core_types::MemoryId;
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ModuleInstance};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_script::{Span, TopLevel};

/// The indent of a call's settings.
const INDENT: &str = "    ";
/// The import every converted script starts with.
pub const IMPORT: &str = "import evanalyzer as eva";
/// Before every line of a step that is off.
const OFF: &str = "# off: ";
/// Ends a section.
const SECTION_END: &str = "# ---";

/// One piece of a pipeline, in order, as it becomes Python.
#[derive(Debug, Clone)]
pub enum PyBlock {
    /// The following steps are a section (until the next one or
    /// [`PyBlock::SectionEnd`]).
    Section {
        title: String,
        note: String,
    },
    SectionEnd,
    /// A line of its own, e.g. `Module "Clean objects"`.
    Comment(String),
    /// A step: a command, or a Script step's code.
    Step {
        command: PipelineCommand,
        enabled: bool,
        note: String,
    },
    /// A module step.
    Module {
        instance: ModuleInstance,
        enabled: bool,
        note: String,
    },
}

/// Steps as Python, with what a reader must know about it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PythonText {
    pub text: String,
    /// E.g. a module the project doesn't have.
    pub warnings: Vec<String>,
}

/// `blocks` as one script, starting with [`IMPORT`]. `modules`: the
/// project's.
pub fn blocks_to_python(blocks: &[PyBlock], modules: &[ModuleDefinition]) -> PythonText {
    let mut out = PythonText::default();
    let mut paragraphs: Vec<String> = Vec::new();
    // A Comment goes right above what follows it.
    let mut pending = String::new();
    for block in blocks {
        match block {
            PyBlock::Section { title, note } => {
                let mut p = format!("# --- {} ---", one_line(title));
                for line in note.lines() {
                    p.push('\n');
                    p.push_str(&comment(line));
                }
                paragraphs.push(std::mem::take(&mut pending) + &p);
            }
            PyBlock::SectionEnd => paragraphs.push(std::mem::take(&mut pending) + SECTION_END),
            PyBlock::Comment(text) => {
                for line in text.lines() {
                    pending.push_str(&comment(line));
                    pending.push('\n');
                }
            }
            PyBlock::Step {
                command,
                enabled,
                note,
            } => {
                let code = match command {
                    PipelineCommand::Script(s) => {
                        let (code, problem) = script_code(&s.source, &s.values);
                        out.warnings.extend(problem);
                        code
                    }
                    other => command_call(other, ""),
                };
                paragraphs.push(std::mem::take(&mut pending) + &step_text(&code, *enabled, note));
            }
            PyBlock::Module {
                instance,
                enabled,
                note,
            } => {
                let code = module_call(instance, modules).unwrap_or_else(|e| {
                    out.warnings
                        .push(format!("module \"{}\": {e}", instance.key));
                    format!("eva.{USE_MODULE}({})", python_text(&instance.key))
                });
                paragraphs.push(std::mem::take(&mut pending) + &step_text(&code, *enabled, note));
            }
        }
    }
    if !pending.is_empty() {
        paragraphs.push(pending.trim_end().to_string());
    }
    out.text = format!("{IMPORT}\n");
    for p in paragraphs {
        out.text.push('\n');
        out.text.push_str(&p);
        out.text.push('\n');
    }
    out
}

/// A step's `code` under its note; off: as comments.
fn step_text(code: &str, enabled: bool, note: &str) -> String {
    let mut text = String::new();
    for line in note.lines() {
        text.push_str(&comment(line));
        text.push('\n');
    }
    if enabled {
        text.push_str(code);
    } else {
        let off: Vec<String> = code.lines().map(|l| format!("{OFF}{l}")).collect();
        text.push_str(&off.join("\n"));
    }
    text
}

/// `# text`, or a bare `#` for an empty line.
fn comment(line: &str) -> String {
    let line = line.trim_end();
    if line.is_empty() {
        "#".into()
    } else {
        format!("# {line}")
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `eva.key(...)` with every setting `command` shows at its value, one per
/// line, indented by `base` (the call itself is not). A list setting has
/// one dict per entry.
pub fn command_call(command: &PipelineCommand, base: &str) -> String {
    let mut args = Vec::new();
    for p in command.to_parameters() {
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
                            .map(|f| format!("{}: {}", python_text(&f.name), literal(f)))
                            .collect();
                        format!("{{{}}}", fields.join(", "))
                    })
                    .collect();
                args.push(format!(
                    "{}=[{}]",
                    crate::algos::script::script_bridge::keyword_name(&p.name),
                    entries.join(", ")
                ));
            }
            _ => args.push(format!(
                "{}={}",
                crate::algos::script::script_bridge::keyword_name(&p.name),
                literal(&p)
            )),
        }
    }
    call_text(function_name(command.key()), &args, base)
}

/// `eva.use_module("Nuclei", ...)` with every setting of `instance`.
///
/// # Errors
/// The module isn't in `modules`, or is broken.
pub fn module_call(
    instance: &ModuleInstance,
    modules: &[ModuleDefinition],
) -> Result<String, String> {
    let parameters = module_parameters(instance, modules).map_err(|e| e.to_string())?;
    // By the name people know; by its key where that is another module's.
    let named = |text: &str| {
        modules
            .iter()
            .filter(|m| m.key == text || m.meta.name == text)
            .count()
    };
    let name = modules
        .iter()
        .find(|m| m.key == instance.key)
        .map(|m| m.meta.name.as_str())
        .filter(|name| !name.is_empty() && named(name) == 1)
        .unwrap_or(&instance.key);
    let mut args = vec![python_text(name)];
    let mut others = Vec::new();
    for p in &parameters {
        if matches!(
            p.param_type,
            ParamType::Label | ParamType::Script | ParamType::Group
        ) {
            continue;
        }
        if is_keyword_name(&p.name) {
            args.push(format!("{}={}", p.name, literal(p)));
        } else {
            others.push(format!("{}: {}", python_text(&p.name), literal(p)));
        }
    }
    if !others.is_empty() {
        args.push(format!("**{{{}}}", others.join(", ")));
    }
    Ok(call_text(USE_MODULE, &args, ""))
}

/// Whether `name` can be written as a keyword argument of `use_module`.
fn is_keyword_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !PYTHON_KEYWORDS.contains(&name)
        && !matches!(name, "module" | "img")
}

/// `eva.function(args)`, an argument per line.
fn call_text(function: &str, args: &[String], base: &str) -> String {
    let function = format!("eva.{function}");
    if args.is_empty() {
        return format!("{function}()");
    }
    let mut out = format!("{function}(\n");
    for arg in args {
        out.push_str(&format!("{base}{INDENT}{arg},\n"));
    }
    out.push_str(&format!("{base})"));
    out
}

/// `text` as a Python string literal.
pub fn python_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A setting's current value as a Python literal.
pub fn literal(def: &ParameterDef) -> String {
    let value = def.value.as_str();
    let number_or_text = |v: &str| {
        if v.parse::<f64>().is_ok() {
            v.to_string()
        } else {
            python_text(v)
        }
    };
    match def.param_type {
        ParamType::Number | ParamType::Spinner | ParamType::Slider | ParamType::ImageChannel => {
            if value.parse::<f64>().is_ok() {
                value.to_string()
            } else {
                "0".to_string()
            }
        }
        // A module's own class is a text ("L1").
        ParamType::ObjClass | ParamType::SegClass => number_or_text(value),
        ParamType::Toggle => if value == "true" { "True" } else { "False" }.to_string(),
        ParamType::MultiObjClass | ParamType::MultiSegClass => {
            let ids: Vec<String> = value
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(number_or_text)
                .collect();
            format!("[{}]", ids.join(", "))
        }
        ParamType::Dropdown => python_text(def.script_choice(value)),
        _ => python_text(value),
    }
}

/// A Script step's code for pasting into another script: the params at
/// the step's values (`rounds = eva.param(10)` -> `rounds = 12`), the
/// [`IMPORT`] line left out (the script has it). With what kept it from
/// doing so (the code then is as written).
fn script_code(
    source: &str,
    values: &std::collections::BTreeMap<String, evanalyzer_cfg::settings::modules::ParamValue>,
) -> (String, Option<String>) {
    let source = source.trim_end();
    let compiled = match check_script(source) {
        Ok(c) => c,
        Err(problems) => {
            let first = problems
                .first()
                .map(|p| format!(": line {}: {}", p.line, p.message))
                .unwrap_or_default();
            return (
                without_import(source),
                Some(format!(
                    "a Script step has problems, its code is copied as written{first}"
                )),
            );
        }
    };
    let mut replaced: Vec<(Span, String)> = Vec::new();
    for r in compiled.program.references() {
        if &*r.module != MODULE || !PARAM_FUNCTIONS.contains(&&*r.member) {
            continue;
        }
        let (Some(call), Some(decl)) = (&r.call, compiled.params.get(&r.span.start)) else {
            continue;
        };
        let value = script_params::current(decl, values);
        replaced.push((call.span, evanalyzer_script::repr(&to_value(&value))));
    }
    let mut out = source.to_string();
    replaced.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
    for (span, text) in replaced {
        out.replace_range(span.start as usize..span.end as usize, &text);
    }
    (without_import(&out), None)
}

fn without_import(source: &str) -> String {
    let lines: Vec<&str> = source.lines().filter(|l| l.trim() != IMPORT).collect();
    let start = lines
        .iter()
        .position(|l| !l.trim().is_empty())
        .unwrap_or(lines.len());
    lines[start..].join("\n")
}

/// Why a script can't become steps: where and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertProblem {
    /// 1-based.
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ConvertProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// The steps of a script, see [`script_to_blocks`].
#[derive(Debug, Clone)]
pub struct ScriptSteps {
    pub blocks: Vec<PyBlock>,
    /// The steps are what the script records: its loops, variables and
    /// comments are gone.
    pub recorded: bool,
}

/// The steps the script of a Script step is: as written if it is a straight
/// line of commands, else what it records (see the module docs). `slot`
/// hands out memory slots for the images it keeps.
///
/// # Errors
/// The script has problems, or it runs no command.
pub fn script_to_blocks(
    settings: &ScriptSettings,
    modules: &[ModuleDefinition],
    slot: impl FnMut() -> MemoryId,
) -> Result<ScriptSteps, ConvertProblem> {
    let is_step = |b: &PyBlock| matches!(b, PyBlock::Step { .. } | PyBlock::Module { .. });
    if let Ok(blocks) = python_to_blocks(&settings.source)
        && blocks.iter().any(is_step)
    {
        return Ok(ScriptSteps {
            blocks,
            recorded: false,
        });
    }
    let recording = record_script(settings, KnownModules::of(settings, modules), false).map_err(
        |problems| {
            let first = problems.into_iter().next();
            ConvertProblem {
                line: first.as_ref().map_or(1, |p| p.line),
                message: first.map_or_else(|| "the script has problems".into(), |p| p.message),
            }
        },
    )?;
    let recorded = recording.recorder.finish(false, slot);
    let blocks: Vec<PyBlock> = recorded
        .into_iter()
        .map(|c| match c.work {
            Work::Command(command) => PyBlock::Step {
                command,
                enabled: true,
                note: String::new(),
            },
            Work::Module(instance) => PyBlock::Module {
                instance,
                enabled: true,
                note: String::new(),
            },
        })
        .collect();
    if blocks.is_empty() {
        return Err(ConvertProblem {
            line: 1,
            message: "the script runs no command".into(),
        });
    }
    Ok(ScriptSteps {
        blocks,
        recorded: true,
    })
}

/// The steps a straight-line script is, with its sections and notes
/// (the comments, see the module docs); the reason it isn't one.
pub fn python_to_blocks(source: &str) -> Result<Vec<PyBlock>, ConvertProblem> {
    let calls = straight_calls(source)?;
    let lines: Vec<&str> = source.lines().collect();
    // Which line starts which call, and the lines calls cover.
    let mut covered = vec![false; lines.len() + 1];
    for (span, _, end_line) in &calls {
        for l in span.line as usize..=*end_line {
            if let Some(c) = covered.get_mut(l - 1) {
                *c = true;
            }
        }
    }
    let mut calls = calls.into_iter().peekable();
    let mut blocks = Vec::new();
    let mut note: Vec<String> = Vec::new();
    let mut section_note: Option<usize> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some((span, _, end)) = calls.peek()
            && span.line as usize == i + 1
        {
            let end = *end;
            let (_, command, _) = calls.next().expect("peeked");
            blocks.push(PyBlock::Step {
                command,
                enabled: true,
                note: take_note(&mut note),
            });
            section_note = None;
            i = end;
            continue;
        }
        if covered[i] {
            i += 1;
            continue;
        }
        if line.starts_with(OFF.trim_end()) {
            // A step that is off: its lines, parsed as a script of their own.
            let first = i;
            let mut code = String::new();
            while i < lines.len() && lines[i].trim().starts_with(OFF.trim_end()) {
                let text = lines[i].trim_start();
                let text = text.strip_prefix(OFF).unwrap_or(&text[OFF.len() - 1..]);
                code.push_str(text);
                code.push('\n');
                i += 1;
            }
            let off =
                python_to_blocks(&format!("{IMPORT}\n{code}")).map_err(|p| ConvertProblem {
                    line: first + p.line.saturating_sub(1).max(1),
                    message: format!("the step that is off: {}", p.message),
                })?;
            let mut first_step = true;
            for block in off {
                if let PyBlock::Step { command, .. } = block {
                    let note = if first_step {
                        take_note(&mut note)
                    } else {
                        String::new()
                    };
                    first_step = false;
                    blocks.push(PyBlock::Step {
                        command,
                        enabled: false,
                        note,
                    });
                }
            }
            section_note = None;
            continue;
        }
        if let Some(title) = section_title(line) {
            note.clear();
            blocks.push(PyBlock::Section {
                title,
                note: String::new(),
            });
            section_note = Some(blocks.len() - 1);
        } else if line == SECTION_END {
            note.clear();
            blocks.push(PyBlock::SectionEnd);
            section_note = None;
        } else if let Some(text) = line.strip_prefix('#') {
            let text = text
                .strip_prefix(' ')
                .unwrap_or(text)
                .trim_end()
                .to_string();
            match section_note {
                Some(at) => {
                    if let Some(PyBlock::Section { note, .. }) = blocks.get_mut(at) {
                        if !note.is_empty() {
                            note.push('\n');
                        }
                        note.push_str(&text);
                    }
                }
                None => note.push(text),
            }
        } else if line.is_empty() {
            // The section's note ends at the first blank line.
            section_note = None;
        }
        i += 1;
    }
    Ok(blocks)
}

fn take_note(note: &mut Vec<String>) -> String {
    let text = note.join("\n").trim().to_string();
    note.clear();
    text
}

/// `Title` of a `# --- Title ---` line.
fn section_title(line: &str) -> Option<String> {
    let inner = line.strip_prefix("# ---")?.strip_suffix("---")?.trim();
    (!inner.is_empty()).then(|| inner.to_string())
}

/// The command calls of a straight-line script, in order: where each is,
/// the command and its last line.
fn straight_calls(source: &str) -> Result<Vec<(Span, PipelineCommand, usize)>, ConvertProblem> {
    let compiled = check_script(source).map_err(|problems| {
        let p = problems.into_iter().next();
        ConvertProblem {
            line: p.as_ref().map_or(1, |p| p.line),
            message: p.map_or_else(|| "the script has problems".into(), |p| p.message),
        }
    })?;
    let refuse = |span: Span, message: &str| ConvertProblem {
        line: span.line as usize,
        message: message.to_string(),
    };
    let mut out = Vec::new();
    for item in compiled.program.top_level() {
        let span = match item {
            TopLevel::Import => continue,
            TopLevel::Other(span) => {
                return Err(refuse(
                    span,
                    "only command calls can become steps - this line is code \
                     (a variable, a loop, a branch, a function)",
                ));
            }
            TopLevel::Call(span) => span,
        };
        let Some(r) = compiled
            .program
            .references()
            .iter()
            .find(|r| r.call.as_ref().is_some_and(|c| c.span == span))
        else {
            return Err(refuse(
                span,
                "only calls of commands (`eva.<command>(...)`) can become steps",
            ));
        };
        let key = (&*r.module == MODULE)
            .then(|| command_key(&r.member))
            .flatten()
            .ok_or_else(|| {
                refuse(
                    span,
                    &format!(
                        "`{}` is no command - only command calls can become steps",
                        r.member
                    ),
                )
            })?;
        let call = r.call.as_deref().expect("found by its call");
        if call.has_splat {
            return Err(refuse(span, "a step takes plain settings, no `*` or `**`"));
        }
        if !call.args.is_empty() {
            return Err(refuse(
                span,
                "a step works on the current image - a command given another image needs a Script step",
            ));
        }
        let settings = literal_settings(call).ok_or_else(|| {
            refuse(
                span,
                "a setting is computed - a step's settings must be plain values",
            )
        })?;
        let defaults =
            PipelineCommand::default_for_key(key).ok_or_else(|| refuse(span, "unknown command"))?;
        let known = command_settings(&defaults);
        let mut paths = Vec::new();
        for (keyword, value, at) in settings {
            let value = value.map_err(|e| refuse(at, &format!("setting `{keyword}`: {e}")))?;
            let Some(s) = known.iter().find(|s| *s.keyword == *keyword) else {
                continue;
            };
            entry_paths(&s.path, value, &mut paths);
        }
        let command = command_from_settings(key, paths).map_err(|e| refuse(span, &e))?;
        let end_line = span.line as usize
            + source[span.start as usize..span.end as usize]
                .matches('\n')
                .count();
        out.push((span, command, end_line));
    }
    Ok(out)
}

//! # commands
//!
//! The code editor's command table for a pipeline script (R11), generated
//! from what the `evanalyzer` module registers plus Python's built-ins, and
//! the snippet *Insert* puts at the cursor (`eva.<key>(...)` with every
//! setting at its default for a command).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::INDENT;
use crate::CodeCommandDoc;
use evanalyzer_app::modules::ScriptFunctionDoc;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

/// The order of the table's sections; others follow in the order found.
const CATEGORY_ORDER: &[&str] = &[
    "Commands",
    "Images",
    "Objects",
    "Step settings",
    "Read & write",
    "Tables",
    "Plots",
    "Math",
    "Statistics",
    "Text",
    "Python",
];

/// The usual short names of modules: `import pandas as pd`.
pub(super) const ALIASES: &[(&str, &str)] = &[
    ("eva", "evanalyzer"),
    ("pd", "pandas"),
    ("plt", "matplotlib.pyplot"),
    ("stats", "scipy.stats"),
];

/// How a script names `f`'s module: its usual alias (`eva`, `pd`, `plt`),
/// else the module.
pub(super) fn module_prefix(f: &ScriptFunctionDoc) -> &str {
    ALIASES
        .iter()
        .find(|(_, module)| *module == f.module)
        .map_or(&f.module, |(alias, _)| alias)
}

/// The table's id of `f`: `cmd:<key>`, `fn:<name>` for evanalyzer,
/// `fn:<module>.<name>` for the others.
pub(super) fn entry_id(f: &ScriptFunctionDoc) -> String {
    match f.command_key {
        Some(key) => format!("cmd:{key}"),
        None if f.module == "evanalyzer" => format!("fn:{}", f.name),
        None => format!("fn:{}.{}", f.module, f.name),
    }
}

/// One row of the command table.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    /// What *Insert* inserts: `cmd:<key>`, `fn:<name>` (an `evanalyzer`
    /// function) or `py:<name>` (a built-in).
    pub id: String,
    pub title: String,
    /// As the code writes it: `eva.gaussian_blur`, `len`.
    pub call: String,
    pub category: String,
    /// A command's own category ("Preprocess"); empty otherwise.
    pub tag: String,
    /// Signature, summary and the parameters.
    pub doc: String,
}

impl Entry {
    /// Case-insensitive match on title or call.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.title.to_lowercase().contains(&query)
            || self.call.to_lowercase().contains(&query.replace(' ', "_"))
    }
}

/// The command table of a pipeline script: the `evanalyzer` functions by
/// category (the commands sorted by name), then Python's built-ins.
pub(super) fn entries(functions: &[ScriptFunctionDoc]) -> Vec<Entry> {
    let mut out: Vec<Entry> = functions
        .iter()
        .cloned()
        .map(|f| {
            let mut doc = String::new();
            let command = f.command_key.and_then(PipelineCommand::default_for_key);
            if command.is_none() {
                doc.push_str(&format!("{}.{}\n\n", module_prefix(&f), f.signature));
            }
            if !f.summary.is_empty() {
                doc.push_str(&f.summary);
                doc.push_str("\n\n");
            }
            match &command {
                // The settings with their type and range.
                Some(cmd) => {
                    for (name, def) in snippet_params(cmd) {
                        doc.push_str(&format!("{name}: {}", param_type_doc(&def)));
                        if !def.description.is_empty() {
                            let first = def.description.lines().next().unwrap_or("");
                            doc.push_str(&format!("\n    {first}"));
                        }
                        doc.push('\n');
                    }
                }
                None => {
                    for (param, about) in &f.params {
                        doc.push_str(param);
                        if !about.is_empty() {
                            doc.push_str(&format!(": {about}"));
                        }
                        doc.push('\n');
                    }
                }
            }
            Entry {
                id: entry_id(&f),
                call: format!("{}.{}", module_prefix(&f), f.name),
                title: f.title,
                category: f.category,
                tag: f.group,
                doc: doc.trim_end().to_string(),
            }
        })
        .collect();
    out.extend(evanalyzer_app::modules::BUILTIN_DOCS.iter().map(|d| Entry {
        id: format!("py:{}", d.name),
        title: d.name.to_string(),
        call: d.name.to_string(),
        category: "Python".to_string(),
        tag: String::new(),
        doc: format!("{}\n\n{}", d.signature, d.summary),
    }));
    let rank = |c: &str| {
        CATEGORY_ORDER
            .iter()
            .position(|o| *o == c)
            .unwrap_or(usize::MAX)
    };
    // Stable: within a section the module's order, commands by name.
    out.sort_by(|a, b| {
        rank(&a.category).cmp(&rank(&b.category)).then_with(|| {
            if a.category == "Commands" && b.category == "Commands" {
                a.title.to_lowercase().cmp(&b.title.to_lowercase())
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });
    out
}

/// The rows matching `query`, each section after a header row.
pub(super) fn table(entries: &[Entry], query: &str) -> Vec<CodeCommandDoc> {
    let mut out = Vec::new();
    let mut section = "";
    for e in entries.iter().filter(|e| e.matches(query)) {
        if e.category != section {
            section = &e.category;
            out.push(CodeCommandDoc {
                header: true,
                name: section.into(),
                ..Default::default()
            });
        }
        out.push(CodeCommandDoc {
            key: e.id.as_str().into(),
            name: e.title.as_str().into(),
            call: e.call.as_str().into(),
            tag: e.tag.as_str().into(),
            doc: e.doc.as_str().into(),
            header: false,
        });
    }
    out
}

/// What *Insert* puts at the cursor for entry `id`, indented for a cursor
/// after `line_prefix`, and where the cursor goes in it. `None` for an
/// unknown entry.
pub(super) fn snippet(id: &str, line_prefix: &str) -> Option<(String, usize)> {
    if let Some(key) = id.strip_prefix("cmd:") {
        let s = run_snippet(key, line_prefix)?;
        let len = s.len();
        return Some((s, len));
    }
    if id.starts_with("fn:") {
        // Either use's functions: an id names its module.
        let f = evanalyzer_app::modules::script_functions()
            .into_iter()
            .chain(evanalyzer_app::exports::internal_script::functions())
            .find(|f| f.command_key.is_none() && entry_id(f) == id)?;
        // With arguments to give the cursor goes between the brackets
        // (names as placeholders would be undefined names).
        let needs_args = f
            .params
            .iter()
            .any(|(p, _)| !p.contains('=') && !p.starts_with('*'));
        let s = format!("{}.{}()", module_prefix(&f), f.name);
        let cursor = if needs_args { s.len() - 1 } else { s.len() };
        return Some((s, cursor));
    }
    let name = id.strip_prefix("py:")?;
    evanalyzer_app::modules::BUILTIN_DOCS
        .iter()
        .find(|d| d.name == name)?;
    Some((format!("{name}()"), name.len() + 1))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodeEditorUse;
    use crate::editor::code_editor_controller::check::problems;

    #[test]
    fn the_table_has_the_module_by_category_then_python() {
        let all = entries(&evanalyzer_app::modules::script_functions());
        let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
        assert!(ids.contains(&"cmd:gaussian_blur") && ids.contains(&"cmd:threshold"));
        assert!(!ids.contains(&"cmd:voronoi"), "whole-image command offered");
        assert!(!ids.contains(&"cmd:script"));
        assert!(ids.contains(&"fn:image") && ids.contains(&"py:len"));
        let mut sections: Vec<&str> = all.iter().map(|e| e.category.as_str()).collect();
        sections.dedup();
        assert_eq!(
            sections,
            [
                "Commands",
                "Images",
                "Objects",
                "Step settings",
                "Math",
                "Statistics",
                "Python"
            ]
        );
        let blur = all.iter().find(|e| e.id == "cmd:gaussian_blur").unwrap();
        assert_eq!(blur.call, "eva.gaussian_blur");
        assert!(!blur.tag.is_empty());
        assert!(blur.doc.contains("kernel_size: number"), "{}", blur.doc);
        let image = all.iter().find(|e| e.id == "fn:image").unwrap();
        assert!(image.doc.starts_with("eva.image("), "{}", image.doc);
        let len = all.iter().find(|e| e.id == "py:len").unwrap();
        assert!(len.doc.starts_with("len(obj)\n\n"), "{}", len.doc);
    }

    #[test]
    fn the_search_matches_title_and_call_and_keeps_headers() {
        let all = entries(&evanalyzer_app::modules::script_functions());
        let blur = all.iter().find(|e| e.id == "cmd:gaussian_blur").unwrap();
        assert!(blur.matches("gauss") && blur.matches("GAUSSIAN BLUR") && blur.matches(""));
        assert!(blur.matches("eva.gaussian"));
        assert!(!blur.matches("watershed"));
        let rows = table(&all, "len");
        assert!(rows[0].header, "{:?}", rows[0]);
        assert!(rows.iter().any(|r| r.key == "py:len"));
        // A header only for sections with a match.
        assert!(rows.iter().filter(|r| r.header).all(|h| {
            rows.iter()
                .skip_while(|r| r.name != h.name || !r.header)
                .nth(1)
                .is_some_and(|r| !r.header)
        }));
        assert!(table(&all, "no such thing at all").is_empty());
    }

    /// Every snippet passes the check the step makes before it runs: the
    /// names and every value it writes.
    #[test]
    fn every_snippet_is_a_valid_call() {
        for e in entries(&evanalyzer_app::modules::script_functions()) {
            let (snippet, cursor) = snippet(&e.id, "    ").unwrap();
            assert!(cursor <= snippet.len());
            if e.id.starts_with("cmd:") {
                let src = format!("import evanalyzer as eva\nif True:\n    {snippet}\n");
                let found = problems(&src, CodeEditorUse::PipelineScript);
                assert!(found.is_empty(), "{}: {found:?}\n{src}", e.id);
            }
        }
        assert_eq!(
            snippet("fn:channel", ""),
            Some(("eva.channel()".into(), 12))
        );
        assert_eq!(snippet("fn:image", ""), Some(("eva.image()".into(), 11)));
        assert_eq!(snippet("py:len", ""), Some(("len()".into(), 4)));
        assert_eq!(snippet("py:nope", ""), None);
        assert_eq!(snippet("cmd:nope", ""), None);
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

    #[test]
    fn the_table_lists_math_and_statistics_before_python() {
        let all = entries(&evanalyzer_app::modules::script_functions());
        let pos = |c: &str| all.iter().position(|e| e.category == c).unwrap();
        assert!(
            pos("Step settings") < pos("Math")
                && pos("Math") < pos("Statistics")
                && pos("Statistics") < pos("Python")
        );
        let sqrt = all.iter().find(|e| e.id == "fn:math.sqrt").unwrap();
        assert_eq!(sqrt.call, "math.sqrt");
        assert!(sqrt.doc.starts_with("math.sqrt("), "{}", sqrt.doc);
        assert!(sqrt.matches("math.sq"));
        assert_eq!(
            snippet("fn:math.sqrt", ""),
            Some(("math.sqrt()".into(), 10))
        );
        assert_eq!(
            snippet("fn:statistics.median", ""),
            Some(("statistics.median()".into(), 18))
        );
        // evanalyzer's own ids stay as they were.
        assert_eq!(snippet("fn:image", ""), Some(("eva.image()".into(), 11)));
    }
}

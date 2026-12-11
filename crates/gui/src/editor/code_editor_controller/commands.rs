//! # commands
//!
//! The code editor's command table for a pipeline script: every command a
//! Script step can run with its settings, and the `eva.<key>(...)` snippet
//! *Insert* puts at the cursor.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::INDENT;
use crate::CodeCommandDoc;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::{
    CommandCategory, PipelineCommand, all_command_meta,
};

/// One command a script can run, for the editor's command list.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CommandDoc {
    pub key: &'static str,
    pub name: String,
    /// Summary plus one line per parameter.
    pub doc: String,
}

impl CommandDoc {
    /// Case-insensitive match on display name or key.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.name.to_lowercase().contains(&query)
            || self.key.contains(&query.replace(' ', "_"))
    }
}

impl From<&CommandDoc> for CodeCommandDoc {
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
pub(super) fn command_docs() -> Vec<CommandDoc> {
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
pub(super) fn run_snippet(key: &str, line_prefix: &str) -> Option<String> {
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
            let found = problems(&src, CodeEditorUse::PipelineScript);
            assert!(found.is_empty(), "{}: {found:?}\n{src}", doc.key);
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
}

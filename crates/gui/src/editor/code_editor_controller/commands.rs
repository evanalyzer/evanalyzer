//! # commands
//!
//! The code editor's function reference for a pipeline script, generated
//! from what the `evanalyzer` module registers plus Python's built-ins: the
//! documentation F1 shows.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_app::modules::ScriptFunctionDoc;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

/// The order of the table's sections; others follow in the order found.
const CATEGORY_ORDER: &[&str] = &[
    "Commands",
    "Modules",
    "Images",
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
/// A method's is its type: `DataFrame`.
pub(super) fn module_prefix(f: &ScriptFunctionDoc) -> &str {
    if let Some(of) = f.of {
        return of.label();
    }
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
        None if f.of.is_some() => format!("fn:{}.{}", module_prefix(f), f.name),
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
            format!(
                "one of {} (default {default})",
                def.script_choices().join(", ")
            )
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodeEditorUse;
    use crate::editor::code_editor_controller::check::problems;

    /// `eva.key(...)` with every setting at its default, one per line,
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
        Some(evanalyzer_app::project::script_steps::command_call(
            &cmd, &base,
        ))
    }

    #[test]
    fn the_table_has_the_module_by_category_then_python() {
        let all = entries(&evanalyzer_app::modules::script_functions());
        let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
        assert!(ids.contains(&"cmd:gaussian_blur") && ids.contains(&"cmd:threshold"));
        // Whole-image and dataset commands too.
        assert!(ids.contains(&"cmd:voronoi") && ids.contains(&"cmd:track_nearest_neighbor"));
        assert!(ids.contains(&"fn:use_module"));
        assert!(!ids.contains(&"fn:count"), "a refused function offered");
        assert!(!ids.contains(&"cmd:script"));
        assert!(ids.contains(&"fn:image") && ids.contains(&"py:len"));
        let mut sections: Vec<&str> = all.iter().map(|e| e.category.as_str()).collect();
        sections.dedup();
        assert_eq!(
            sections,
            [
                "Commands",
                "Modules",
                "Images",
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

    /// Every command's call with its defaults (as steps → script writes
    /// it) passes the check the step makes before it runs: the names and
    /// every value it writes.
    #[test]
    fn every_command_call_is_valid() {
        for e in entries(&evanalyzer_app::modules::script_functions()) {
            let Some(key) = e.id.strip_prefix("cmd:") else {
                continue;
            };
            let call = run_snippet(key, "    ").unwrap();
            let src = format!("import evanalyzer as eva\nif True:\n    {call}\n");
            let found = problems(&src, CodeEditorUse::PipelineScript);
            assert!(found.is_empty(), "{}: {found:?}\n{src}", e.id);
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
            threshold.contains("thresholds=[{\"method\": \"manual\""),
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
        assert_eq!(evanalyzer_app::project::script_steps::literal(&def), "0");
        def.value = "2.5".into();
        assert_eq!(evanalyzer_app::project::script_steps::literal(&def), "2.5");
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
    }
}

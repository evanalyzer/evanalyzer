// # script_names
//
// The names a pipeline script uses: the Python function of each command,
// the keyword arguments of its settings and their defaults. Used by the
// interpreter (`evanalyzer_core`) and by the build script, which writes them
// to `docs/reference/script_reference.md` - so the two can't disagree.
//
// **Scripts of users depend on what that file says.** A name, default, range
// or choice in it that changes or disappears can break them, so such a
// change needs a migration step. New lines are harmless.
//
// This file is also `include!`d by `build.rs`: only `crate::settings::…` and
// `crate::core_types::…` paths.
//
// **Author:** Joachim Danmayr
// **Date:** 2026-12-13
//
// ## License
// Copyright 2026 Joachim Danmayr.
// Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::settings::parameter_def::{ParamType, ParameterDef};
use crate::settings::pipeline_command::PipelineCommand;

/// Command keys that are a Python keyword or built-in, with the function
/// name they get instead (R17a) - none so far; a test checks every key.
const RENAMED_KEYS: &[(&str, &str)] = &[];

/// The Python function of command `key`.
pub fn function_name(key: &'static str) -> &'static str {
    RENAMED_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(key, |(_, name)| name)
}

/// The command a Python function runs (`None`: no command function).
pub fn command_key(function: &str) -> Option<&'static str> {
    PipelineCommand::KEYS
        .iter()
        .copied()
        .filter(|k| *k != "script")
        .find(|k| function_name(k) == function)
}

/// Python's keywords: no setting's keyword argument may be one.
pub const PYTHON_KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// The keyword argument of setting `path`: dots become `_`, `class` is
/// `object_class` (R18), another Python keyword gets a `_` appended.
pub fn keyword_name(path: &str) -> String {
    let name = path.replace('.', "_");
    match name.as_str() {
        "class" => "object_class".into(),
        n if PYTHON_KEYWORDS.contains(&n) => format!("{n}_"),
        _ => name,
    }
}

/// One keyword argument of a command function.
#[derive(Debug, Clone)]
pub struct Setting {
    pub keyword: String,
    /// The setting's name as the GUI sends it.
    pub path: String,
    pub def: ParameterDef,
    /// The choices that make the setting appear - every one of them must be
    /// made. Empty: it is always there. Of nested choices only the innermost
    /// (`function_placement`, itself only there with `function="split"`).
    pub shown_with: Vec<ShownWith>,
}

/// A choice that makes a setting appear: `size="box"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownWith {
    /// The keyword argument of the choice (`size`).
    pub keyword: String,
    /// Every option the setting is there with, as a script writes it
    /// (`"box"` with its quotes, `True`).
    pub options: Vec<String>,
}

/// Every setting a script may pass to `command`: its top-level settings and
/// those that appear once a choice among them is made (`size.width` after
/// `size="Box"`), at any depth (`function.placement.channel` after
/// `function="Split"` and `function_placement="Fit To Channel"`), in the
/// GUI's order.
pub fn command_settings(command: &PipelineCommand) -> Vec<Setting> {
    settings_of(command, "", &PipelineCommand::to_parameters, &keyword_name)
}

/// The settings of one entry of list setting `list` (`thresholds`), as
/// [`command_settings`] has those of a command. The keys of an entry's dict
/// are the settings' names as they are, dots included.
pub fn entry_settings(command: &PipelineCommand, list: &str) -> Vec<Setting> {
    let mut command = command.clone();
    let entries = |c: &PipelineCommand| {
        c.to_parameters()
            .into_iter()
            .find(|p| p.name == list)
            .map(|p| p.groups)
            .unwrap_or_default()
    };
    if entries(&command).is_empty() {
        command.add_group_item(list);
    }
    let first = |c: &PipelineCommand| entries(c).into_iter().next().unwrap_or_default();
    settings_of(&command, &format!("{list}.0."), &first, &str::to_string)
}

/// The settings `read` finds in `command` and in its variants. `prefix` is
/// what stands before their names where a value is set.
fn settings_of(
    command: &PipelineCommand,
    prefix: &str,
    read: &dyn Fn(&PipelineCommand) -> Vec<ParameterDef>,
    keyword: &dyn Fn(&str) -> String,
) -> Vec<Setting> {
    let mut out: Vec<Setting> = Vec::new();
    let add = |out: &mut Vec<Setting>, def: &ParameterDef| -> bool {
        if matches!(def.param_type, ParamType::Label | ParamType::Script)
            || out.iter().any(|s| s.path == def.name)
        {
            return false;
        }
        out.push(Setting {
            keyword: keyword(&def.name),
            path: def.name.clone(),
            def: def.clone(),
            shown_with: Vec::new(),
        });
        true
    };
    // Each choice's options; a variant's choices are expanded only where
    // they are new to it (one more level down), so each choice once.
    let mut new_choices = Vec::new();
    for def in read(command) {
        if add(&mut out, &def) {
            new_choices.push(def);
        }
    }
    let mut variants = std::collections::VecDeque::from([(command.clone(), new_choices)]);
    while let Some((base, choices)) = variants.pop_front() {
        for def in choices {
            let options: Vec<String> = match def.param_type {
                ParamType::Dropdown => def.options.clone(),
                ParamType::Toggle => vec!["true".into(), "false".into()],
                _ => continue,
            };
            // What is there with each option.
            let mut there: Vec<(String, Vec<ParameterDef>)> = Vec::with_capacity(options.len());
            for option in options {
                let mut variant = base.clone();
                variant.apply_param_change(&format!("{prefix}{}", def.name), &option);
                let parameters = read(&variant);
                let mut new = Vec::new();
                for dependent in &parameters {
                    if add(&mut out, dependent) {
                        new.push(dependent.clone());
                    }
                }
                if !new.is_empty() {
                    variants.push_back((variant, new));
                }
                there.push((python_value(&def, &option), parameters));
            }
            add_choice(&mut out, &def.name, &there);
        }
    }
    out
}

/// Notes choice `choice` at the settings that are there with some of its
/// options only (`there`: the settings per option).
fn add_choice(out: &mut [Setting], choice: &str, there: &[(String, Vec<ParameterDef>)]) {
    let Some(parent) = out.iter().find(|s| s.path == choice) else {
        return;
    };
    let keyword = parent.keyword.clone();
    // The choices `choice` itself needs: they go without saying.
    let outer: Vec<String> = parent
        .shown_with
        .iter()
        .map(|s| s.keyword.clone())
        .collect();
    for setting in out {
        let options: Vec<String> = there
            .iter()
            .filter(|(_, parameters)| parameters.iter().any(|p| p.name == setting.path))
            .map(|(option, _)| option.clone())
            .collect();
        if options.is_empty() || options.len() == there.len() {
            continue;
        }
        setting.shown_with.retain(|s| !outer.contains(&s.keyword));
        setting.shown_with.push(ShownWith {
            keyword: keyword.clone(),
            options,
        });
    }
}

/// A setting's current value as Python source, for the signature.
pub fn python_default(def: &ParameterDef) -> String {
    python_value(def, &def.value)
}

/// `value` of setting `def` (as the GUI has it) as Python source.
fn python_value(def: &ParameterDef, value: &str) -> String {
    match def.param_type {
        ParamType::Toggle => if value == "true" { "True" } else { "False" }.into(),
        ParamType::Number
        | ParamType::Spinner
        | ParamType::Slider
        | ParamType::SegClass
        | ParamType::ImageChannel
            if value.parse::<f64>().is_ok() =>
        {
            value.into()
        }
        ParamType::ObjClass if value.parse::<i64>().is_ok() => value.into(),
        ParamType::Group => "[]".into(),
        ParamType::Dropdown => format!("{:?}", def.script_choice(value)),
        _ => format!("{value:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_of(key: &str) -> PipelineCommand {
        PipelineCommand::default_for_key(key).unwrap()
    }

    fn shown_with<'a>(settings: &'a [Setting], keyword: &str) -> &'a [ShownWith] {
        &settings
            .iter()
            .find(|s| s.keyword == keyword)
            .unwrap_or_else(|| panic!("no setting {keyword}"))
            .shown_with
    }

    fn choice(keyword: &str, options: &[&str]) -> ShownWith {
        ShownWith {
            keyword: keyword.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
        }
    }

    #[test]
    fn keyword_names() {
        assert_eq!(keyword_name("class"), "object_class");
        assert_eq!(keyword_name("size.width"), "size_width");
        assert_eq!(keyword_name("from"), "from_");
    }

    #[test]
    fn the_script_command_has_no_function() {
        assert_eq!(command_key("script"), None);
        assert_eq!(command_key("gaussian_blur"), Some("gaussian_blur"));
    }

    #[test]
    fn a_dependent_setting_names_every_option_it_is_there_with() {
        let settings = command_settings(&default_of("transform_objects"));
        assert!(shown_with(&settings, "function").is_empty());
        // The default option's setting too.
        assert_eq!(
            shown_with(&settings, "function_factor"),
            [choice("function", &["\"scale\""])]
        );
        // Several options.
        let [direction] = shown_with(&settings, "function_direction") else {
            panic!("one choice")
        };
        assert_eq!(direction, &choice("function", &["\"split\"", "\"span\""]));
        // Nested: the inner choice only.
        assert_eq!(
            shown_with(&settings, "function_placement_channel"),
            [choice("function_placement", &["\"fit_to_channel\""])]
        );
    }

    #[test]
    fn a_list_setting_has_its_entries_settings() {
        let settings = entry_settings(&default_of("threshold"), "thresholds");
        let keys: Vec<&str> = settings.iter().map(|s| s.keyword.as_str()).collect();
        assert!(
            keys.contains(&"method") && keys.contains(&"segmentation_class"),
            "{keys:?}"
        );
        assert!(entry_settings(&default_of("gaussian_blur"), "kernel_size").is_empty());
    }

    /// Whatever is chosen: a setting is there exactly when the choices it
    /// names are made.
    #[test]
    fn settings_are_there_exactly_with_the_choices_they_name() {
        // A fixed sequence of "random" numbers (xorshift).
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
            let mut command = default_of(key);
            let settings = command_settings(&command);
            if settings.iter().all(|s| s.shown_with.is_empty()) {
                continue;
            }
            for _ in 0..200 {
                let now = command.to_parameters();
                let made = |choice: &ShownWith| {
                    now.iter().any(|p| {
                        keyword_name(&p.name) == choice.keyword
                            && choice.options.contains(&python_default(p))
                    })
                };
                for s in &settings {
                    assert_eq!(
                        now.iter().any(|p| p.name == s.path),
                        s.shown_with.iter().all(made),
                        "{key}: {} {:?}",
                        s.keyword,
                        s.shown_with
                    );
                }
                let choices: Vec<&ParameterDef> = now
                    .iter()
                    .filter(|p| matches!(p.param_type, ParamType::Dropdown | ParamType::Toggle))
                    .collect();
                let p = choices[random(choices.len())];
                let value = match p.param_type {
                    ParamType::Toggle => ["true", "false"][random(2)].to_string(),
                    _ => p.options[random(p.options.len())].clone(),
                };
                command.apply_param_change(&p.name, &value);
            }
        }
    }
}

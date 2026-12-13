//! # Script step: command bridge: tests
//!
//! Tests of the command bridge: settings from a script, their checks,
//! names, tile scopes and citations.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::ExecutionScope;
use crate::algos::script::script_bridge::*;
use crate::job::algos_from_config::into_algorithm;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_script::{Lit, Value};
use std::cmp::Ordering;

fn set(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}

fn param(cmd: &PipelineCommand, name: &str) -> String {
    flatten(&cmd.to_parameters())
        .get(name)
        .unwrap_or_else(|| panic!("no parameter {name}"))
        .value
        .clone()
}

#[test]
fn named_settings_are_applied_on_top_of_the_defaults() {
    let cmd = command_from_settings("gaussian_blur", set(&[("kernel_size", "7")])).unwrap();
    assert_eq!(param(&cmd, "kernel_size"), "7");
    let default = PipelineCommand::default_for_key("gaussian_blur").unwrap();
    assert_eq!(param(&cmd, "sigma"), param(&default, "sigma"));
}

#[test]
fn unknown_command_lists_the_available_ones() {
    let err = command_from_settings("gausian_blur", vec![]).unwrap_err();
    assert!(err.contains("unknown command `gausian_blur`"), "{err}");
    assert!(err.contains("gaussian_blur"), "{err}");
    assert!(!err.contains("script,"), "{err}");
}

#[test]
fn unknown_parameter_lists_the_available_ones() {
    let err = command_from_settings("gaussian_blur", set(&[("kernel_sise", "5")])).unwrap_err();
    assert!(err.contains("unknown parameter `kernel_sise`"), "{err}");
    assert!(err.contains("kernel_size"), "{err}");
}

#[test]
fn values_are_type_and_range_checked() {
    let err = command_from_settings("gaussian_blur", set(&[("kernel_size", "big")])).unwrap_err();
    assert!(err.contains("expected a number"), "{err}");
    let err = command_from_settings("gaussian_blur", set(&[("kernel_size", "99")])).unwrap_err();
    assert!(err.contains("outside the allowed range"), "{err}");
}

#[test]
fn dropdown_keys_and_labels_match_loosely_and_keys_are_listed_on_error() {
    let cmd =
        command_from_settings("threshold", set(&[("thresholds.0.method", "iso_data")])).unwrap();
    assert_eq!(param(&cmd, "thresholds.0.method"), "Iso Data");
    let cmd =
        command_from_settings("threshold", set(&[("thresholds.0.method", "Iso Data")])).unwrap();
    assert_eq!(param(&cmd, "thresholds.0.method"), "Iso Data");
    let err =
        command_from_settings("threshold", set(&[("thresholds.0.method", "magic")])).unwrap_err();
    assert!(err.contains("otsu, percentile"), "{err}");
}

#[test]
fn a_choice_is_written_with_its_enum_key_where_the_label_differs() {
    // E.g. "Brighter than" is `above`, "Stain 1 (Hematoxylin)" is `stain1`.
    let squash = |s: &str| s.to_lowercase().replace([' ', '_'], "");
    let mut checked = 0;
    for key in PipelineCommand::KEYS {
        let Some(cmd) = PipelineCommand::default_for_key(key) else {
            continue;
        };
        for def in cmd.to_parameters() {
            if def.param_type != ParamType::Dropdown || def.option_keys.is_empty() {
                continue;
            }
            assert_eq!(
                def.option_keys.len(),
                def.options.len(),
                "{key} {}",
                def.name
            );
            for label in &def.options {
                let written = def.script_choice(label);
                if squash(written) == squash(label) {
                    continue;
                }
                let back = command_from_settings(key, set(&[(&def.name, written)]))
                    .unwrap_or_else(|e| panic!("{key} {}={written}: {e}", def.name));
                assert_eq!(&param(&back, &def.name), label, "{key} {}", def.name);
                checked += 1;
            }
        }
    }
    assert!(checked >= 10, "{checked}");
}

#[test]
fn dependent_parameters_become_settable_after_their_parent() {
    // "method.classes" only exists once the method is Otsu; the sort
    // applies the parent first even though both come together.
    let cmd = command_from_settings(
        "threshold",
        set(&[
            ("thresholds.0.method.classes", "Three"),
            ("thresholds.0.method", "Otsu"),
        ]),
    )
    .unwrap();
    assert_eq!(param(&cmd, "thresholds.0.method.classes"), "Three");
}

#[test]
fn writing_one_past_the_end_adds_a_list_entry() {
    // The default threshold has no entries; 0 and then 1 add them.
    let cmd = command_from_settings(
        "threshold",
        set(&[
            ("thresholds.0.min_threshold", "10"),
            ("thresholds.1.min_threshold", "100"),
        ]),
    )
    .unwrap();
    assert_eq!(param(&cmd, "thresholds.0.min_threshold"), "10");
    assert_eq!(param(&cmd, "thresholds.1.min_threshold"), "100");
    let err = command_from_settings("threshold", set(&[("thresholds.5.min_threshold", "1")]))
        .unwrap_err();
    assert!(err.contains("index 0..=0"), "{err}");
}

#[test]
fn list_settings_take_a_list_of_dicts() {
    let value = setting_value(&Value::list(vec![
        Value::dict({
            let mut d = evanalyzer_script::Dict::default();
            d.insert(
                evanalyzer_script::Key::Str("method".into()),
                Value::str("method"),
                Value::str("otsu"),
            );
            d.insert(
                evanalyzer_script::Key::Str("method.classes".into()),
                Value::str("method.classes"),
                Value::str("Three"),
            );
            d
        }),
        Value::dict(evanalyzer_script::Dict::default()),
    ]))
    .unwrap();
    let mut paths = Vec::new();
    entry_paths("thresholds", value, &mut paths);
    assert_eq!(
        paths,
        set(&[
            ("thresholds.0.method", "otsu"),
            ("thresholds.0.method.classes", "Three")
        ])
    );
    let cmd = command_from_settings("threshold", paths).unwrap();
    assert_eq!(param(&cmd, "thresholds.0.method.classes"), "Three");
}

#[test]
fn script_values_convert_to_setting_texts() {
    let text = |v: Value| setting_value(&v).unwrap();
    assert_eq!(text(Value::Bool(true)), SettingValue::Text("true".into()));
    assert_eq!(text(Value::Float(1.5)), SettingValue::Text("1.5".into()));
    assert_eq!(
        text(Value::list(vec![Value::Int(1), Value::Int(3)])),
        SettingValue::Text("1,3".into())
    );
    // A module's own class from a class param ("L1").
    assert_eq!(
        text(Value::tuple(vec![Value::Int(2), Value::str("L1")])),
        SettingValue::Text("2,L1".into())
    );
    assert!(setting_value(&Value::None).is_err());
    assert!(setting_value(&Value::Float(f64::NAN)).is_err());
    let err = setting_value(&Value::list(vec![Value::Int(1), Value::Float(0.5)])).unwrap_err();
    assert!(
        err.starts_with("list entries must be integers or dicts"),
        "{err}"
    );
}

#[test]
fn literals_convert_like_values_or_are_unknown() {
    assert_eq!(
        literal_setting(&Lit::Int(-3)),
        Some(Ok(SettingValue::Text("-3".into())))
    );
    assert_eq!(literal_setting(&Lit::Name("k".into())), None);
    assert_eq!(
        literal_setting(&Lit::List(vec![Lit::Int(1), Lit::Other])),
        None
    );
    assert_eq!(
        literal_setting(&Lit::List(vec![Lit::Int(1), Lit::Str("L2".into())])),
        Some(Ok(SettingValue::Text("1,L2".into())))
    );
    assert!(matches!(literal_setting(&Lit::None), Some(Err(_))));
}

#[test]
fn a_list_setting_has_just_the_entries_given() {
    let of = |entries: usize| {
        let paths = (0..entries)
            .map(|i| (format!("thresholds.{i}.min_threshold"), "1".to_string()))
            .collect();
        let command = command_from_settings("threshold", paths).unwrap();
        let PipelineCommand::Threshold(t) = command else {
            panic!()
        };
        t.thresholds.len()
    };
    assert_eq!(of(3), 3);
    assert_eq!(of(1), 1);
}

#[test]
fn citations_of_a_command() {
    let direct = into_algorithm(PipelineCommand::default_for_key("edge_detection_sobel").unwrap())
        .unwrap()
        .cite();
    let cites = citations(PipelineCommand::default_for_key("edge_detection_sobel").unwrap());
    assert_eq!(cites.len(), direct.len());
    assert_eq!(cites[0].cite_key, direct[0].cite_key);
}

/// The script editor (which can't see execution scopes) offers every
/// command outside the Object category; that must be exactly the
/// commands a script can run.
#[test]
fn object_and_measure_categories_are_exactly_the_whole_image_commands() {
    use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
    for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
        let cmd = PipelineCommand::default_for_key(key).unwrap();
        let is_object = matches!(
            cmd.category(),
            CommandCategory::Object | CommandCategory::Measure
        );
        let Ok(algo) = into_algorithm(cmd) else {
            continue; // feature-gated command not in this build
        };
        let whole_image = !matches!(algo.execution_scope(), ExecutionScope::Tile);
        assert_eq!(is_object, whole_image, "`{key}`");
    }
}

/// The editor inserts every setting at its current value; those values
/// must pass the script checks, or an untouched snippet fails.
#[test]
fn every_default_value_passes_the_checks() {
    for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
        let mut cmd = PipelineCommand::default_for_key(key).unwrap();
        for p in cmd.to_parameters() {
            if p.param_type == ParamType::Group && p.groups.is_empty() {
                cmd.add_group_item(&p.name);
            }
        }
        for (name, def) in flatten(&cmd.to_parameters()) {
            if !is_settable(&def) {
                continue;
            }
            assert!(
                checked_value(&def, &def.value).is_ok(),
                "`{key}.{name}` default `{}` is rejected: {:?}",
                def.value,
                checked_value(&def, &def.value)
            );
        }
    }
}

/// Every command function and every keyword argument is a valid Python
/// name, not a keyword, and unique within its command (R17a, R18); a
/// command key that is a Python built-in would need a rename.
#[test]
fn command_functions_and_settings_are_valid_python_names() {
    let is_identifier = |s: &str| {
        s.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let builtins = evanalyzer_script::builtin_names();
    for key in PipelineCommand::KEYS
        .iter()
        .copied()
        .filter(|k| *k != "script")
    {
        let name = function_name(key);
        assert!(
            is_identifier(name) && !PYTHON_KEYWORDS.contains(&name),
            "`{name}`"
        );
        assert!(
            !builtins.contains(&name),
            "`{key}` is a Python built-in: add it to RENAMED_KEYS"
        );
        assert_eq!(command_key(name), Some(key));
        let settings = command_settings(&PipelineCommand::default_for_key(key).unwrap());
        for (i, s) in settings.iter().enumerate() {
            assert!(is_identifier(&s.keyword), "`{key}`: `{}`", s.keyword);
            assert!(
                !PYTHON_KEYWORDS.contains(&s.keyword.as_str()),
                "`{key}`: `{}`",
                s.keyword
            );
            assert_ne!(s.keyword, "img", "`{key}`");
            assert!(
                settings[..i].iter().all(|o| o.keyword != s.keyword),
                "`{key}`: `{}` twice",
                s.keyword
            );
        }
    }
    assert_eq!(keyword_name("class"), "object_class");
    assert_eq!(keyword_name("size.width"), "size_width");
    assert_eq!(keyword_name("from"), "from_");
}

/// Settings that appear once a choice is made are keyword arguments too.
#[test]
fn dependent_settings_are_keyword_arguments() {
    let settings = command_settings(&PipelineCommand::default_for_key("threshold").unwrap());
    assert!(settings.iter().any(|s| s.keyword == "thresholds"));
    let all: Vec<String> = PipelineCommand::KEYS
        .iter()
        .filter(|k| **k != "script")
        .flat_map(|k| command_settings(&PipelineCommand::default_for_key(k).unwrap()))
        .map(|s| s.path)
        .collect();
    assert!(
        all.iter().any(|p| p.contains('.')),
        "some dependent setting is found"
    );
}

#[test]
fn scripts_cannot_nest() {
    assert!(command_from_settings("script", vec![]).is_err());
    assert_eq!(command_key("script"), None);
}

#[test]
fn param_names_sort_parents_first_and_indexes_numerically() {
    let mut names = vec!["a.10.x", "a.2.x", "m.c", "m"];
    names.sort_by(|a, b| compare_param_names(a, b));
    assert_eq!(names, vec!["a.2.x", "a.10.x", "m", "m.c"]);
    assert_eq!(compare_param_names("a.1.x", "a.01.x"), Ordering::Equal);
}

/// A dotted name only grows a list when its first part is a list and its
/// second an index; otherwise it is an unknown parameter.
#[test]
fn a_dotted_name_that_is_no_list_entry_is_an_unknown_parameter() {
    for (key, name) in [
        ("threshold", "thresholds.first.min_threshold"), // index no number
        ("threshold", "nothing.0.min_threshold"),        // no such list
        ("gaussian_blur", "kernel_size.0.x"),            // no list at all
    ] {
        let err = command_from_settings(key, set(&[(name, "1")])).unwrap_err();
        assert!(
            err.contains(&format!("unknown parameter `{name}`")),
            "{name}: {err}"
        );
    }
}

/// A parameter of `param_type` with no range or options.
fn def(param_type: ParamType) -> ParameterDef {
    ParameterDef {
        name: "p".into(),
        display_name: "p".into(),
        description: String::new(),
        value: String::new(),
        param_type,
        options: vec![],
        min: 0.0,
        max: 0.0,
        step: 1.0,
        groups: vec![],
        default_value: String::new(),
        advanced: false,
        option_advanced: vec![],
        option_keys: &[],
        section: String::new(),
    }
}

/// Each parameter type takes only values of its kind; lists, labels and
/// script sources can't be set at all.
#[test]
fn values_are_checked_against_every_parameter_type() {
    let check = |t: ParamType, v: &str| checked_value(&def(t), v);
    assert_eq!(check(ParamType::Toggle, "true").unwrap(), "true");
    assert_eq!(
        check(ParamType::Toggle, "yes").unwrap_err(),
        "expected true or false, got `yes`"
    );
    assert_eq!(check(ParamType::MultiSegClass, "1, 2,").unwrap(), "1, 2,");
    assert_eq!(
        check(ParamType::MultiSegClass, "1,L1").unwrap_err(),
        "expected a list of class ids, got `1,L1`"
    );
    assert_eq!(
        check(ParamType::ImageAddress, "scratchpad").unwrap(),
        "scratchpad"
    );
    assert!(
        check(ParamType::ImageAddress, "disk:1")
            .unwrap_err()
            .starts_with("expected an image like")
    );
    assert_eq!(
        check(ParamType::Group, "1").unwrap_err(),
        "is a list; pass its entries as a list of dicts"
    );
    assert_eq!(check(ParamType::Label, "1").unwrap_err(), "is read-only");
    assert_eq!(
        check(ParamType::Script, "1").unwrap_err(),
        "can't be set from a script"
    );
}

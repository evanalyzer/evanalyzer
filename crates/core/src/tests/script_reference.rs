//! # The script reference and the interpreter say the same
//!
//! `docs/reference/script_reference.md` is written by the build script of
//! `evanalyzer_cfg`, with the naming code the interpreter uses too. These
//! tests compare it with the functions a script really has. After a change of
//! a command the file is up to date with the second build.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{script_functions, script_problems};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::script_names::command_settings;

fn reference() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/reference/script_reference.md"
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_command_function_takes_the_settings_of_the_command() {
    for f in script_functions() {
        let Some(key) = f.command_key else { continue };
        let settings = command_settings(&PipelineCommand::default_for_key(key).unwrap());
        let keywords: Vec<&str> = settings.iter().map(|s| s.keyword.as_str()).collect();
        let params: Vec<&str> = f
            .params
            .iter()
            .map(|(shown, _)| shown.split('=').next().unwrap())
            .filter(|name| *name != "img")
            .collect();
        assert_eq!(params, keywords, "{key}");
    }
}

/// Names, order and defaults of every command, and the hand-written part:
/// every other function is mentioned.
#[test]
fn the_reference_has_every_function() {
    let reference = reference();
    for f in script_functions() {
        let expected = match (f.command_key, f.module.as_str()) {
            (Some(_), _) => format!("\n### {}\n", f.name),
            (None, "evanalyzer") => format!("| `eva.{}` |", f.signature),
            (None, _) => format!("`{}`", f.name),
        };
        assert!(reference.contains(&expected), "{expected}");
        if f.command_key.is_some() {
            let call = format!("```python\neva.{}\n```", f.signature);
            assert!(reference.contains(&call), "{call}");
        }
    }
}

#[test]
fn the_example_of_the_introduction_works() {
    let reference = reference();
    let example = reference
        .split("```python\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    assert!(example.contains("eva.set_image"), "{example}");
    assert_eq!(script_problems(example), []);
}

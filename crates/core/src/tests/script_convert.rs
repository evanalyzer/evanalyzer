//! # Steps ↔ script: tests
//!
//! Steps written as Python and read back (R20): every setting, sections,
//! notes, steps that are off, Script steps copied in, and what is refused.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_convert::*;
use crate::algos::script::script_executor::script_problems;
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_cfg::settings::modules::ParamValue;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;

fn command(key: &str, settings: &[(&str, &str)]) -> PipelineCommand {
    let mut c = PipelineCommand::default_for_key(key).unwrap();
    for (name, value) in settings {
        c.apply_param_change(name, value);
    }
    c
}

fn step(command: PipelineCommand) -> PyBlock {
    PyBlock::Step {
        command,
        enabled: true,
        note: String::new(),
    }
}

fn json(c: &PipelineCommand) -> serde_json::Value {
    serde_json::to_value(c).unwrap()
}

/// The steps of `blocks`: command, on, note.
fn steps(blocks: &[PyBlock]) -> Vec<(PipelineCommand, bool, String)> {
    blocks
        .iter()
        .filter_map(|b| match b {
            PyBlock::Step {
                command,
                enabled,
                note,
            } => Some((command.clone(), *enabled, note.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn every_command_comes_back_with_the_same_settings() {
    let mut checked = 0;
    for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
        let original = PipelineCommand::default_for_key(key).unwrap();
        let text = blocks_to_python(&[step(original.clone())]).text;
        if let Some(why) = not_in_script(&original) {
            let p = python_to_blocks(&text).unwrap_err();
            assert!(!p.message.is_empty() && !why.is_empty(), "{key}: {p}");
            continue;
        }
        assert!(
            script_problems(&text).is_empty(),
            "{key}:\n{text}\n{:?}",
            script_problems(&text)
        );
        let back = python_to_blocks(&text).unwrap_or_else(|p| panic!("{key}: {p}\n{text}"));
        let back = steps(&back);
        assert_eq!(back.len(), 1, "{key}");
        assert_eq!(json(&back[0].0), json(&original), "{key}:\n{text}");
        checked += 1;
    }
    assert!(checked >= 40, "{checked}");
}

#[test]
fn changed_settings_and_list_entries_come_back() {
    let blur = command("gaussian_blur", &[("kernel_size", "7"), ("sigma", "1.5")]);
    let mut threshold = command("threshold", &[("thresholds.0.method", "Otsu")]);
    threshold.add_group_item("thresholds");
    threshold.apply_param_change("thresholds.1.segmentation_class", "2");
    let text = blocks_to_python(&[step(blur.clone()), step(threshold.clone())]).text;
    assert!(
        text.starts_with("import evanalyzer as eva\n\neva.gaussian_blur(\n"),
        "{text}"
    );
    assert!(text.contains("    kernel_size=7,\n"), "{text}");
    let back = steps(&python_to_blocks(&text).unwrap());
    assert_eq!(json(&back[0].0), json(&blur));
    assert_eq!(json(&back[1].0), json(&threshold));

    // Fewer entries than the default: none.
    let mut none = command("threshold", &[]);
    none.remove_group_item("thresholds", 0);
    let text = blocks_to_python(&[step(none.clone())]).text;
    assert!(text.contains("thresholds=[],"), "{text}");
    assert_eq!(
        json(&steps(&python_to_blocks(&text).unwrap())[0].0),
        json(&none)
    );
}

#[test]
fn sections_notes_and_steps_that_are_off_come_back() {
    let blocks = vec![
        step(command("rolling_ball", &[])),
        PyBlock::Section {
            title: "Find nuclei".into(),
            note: "DAPI only".into(),
        },
        PyBlock::Step {
            command: command("gaussian_blur", &[]),
            enabled: true,
            note: "Tuned on image 2\nsecond line".into(),
        },
        PyBlock::Step {
            command: command("fill_holes", &[]),
            enabled: false,
            note: "not needed".into(),
        },
        PyBlock::SectionEnd,
        step(command("connected_components", &[])),
    ];
    let text = blocks_to_python(&blocks).text;
    assert!(text.contains("\n# --- Find nuclei ---\n# DAPI only\n\n# Tuned on image 2\n# second line\neva.gaussian_blur("), "{text}");
    assert!(
        text.contains("# not needed\n# off: eva.fill_holes("),
        "{text}"
    );
    assert!(text.contains("\n# ---\n"), "{text}");
    // Steps that are off are comments: the script runs without them.
    assert!(script_problems(&text).is_empty(), "{text}");

    let back = python_to_blocks(&text).unwrap();
    let kinds: Vec<String> = back
        .iter()
        .map(|b| match b {
            PyBlock::Section { title, note } => format!("section {title} / {note}"),
            PyBlock::SectionEnd => "end".into(),
            PyBlock::Comment(c) => format!("comment {c}"),
            PyBlock::Step {
                command,
                enabled,
                note,
            } => format!("{} {enabled} {note:?}", command.key()),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "rolling_ball true \"\"",
            "section Find nuclei / DAPI only",
            "gaussian_blur true \"Tuned on image 2\\nsecond line\"",
            "fill_holes false \"not needed\"",
            "end",
            "connected_components true \"\"",
        ]
    );
}

#[test]
fn a_comment_above_a_step_becomes_its_note() {
    let text = "import evanalyzer as eva\n\n# Module \"Clean\"\neva.fill_holes()\n";
    let back = steps(&python_to_blocks(text).unwrap());
    assert_eq!(back[0].2, "Module \"Clean\"");
    // Written as a line of its own above the next step.
    let text = blocks_to_python(&[
        PyBlock::Comment("Module \"Clean\"".into()),
        step(command("fill_holes", &[])),
    ])
    .text;
    assert!(
        text.contains("# Module \"Clean\"\neva.fill_holes("),
        "{text}"
    );
}

#[test]
fn a_whole_image_command_is_copied_with_a_warning() {
    let out = blocks_to_python(&[step(command("voronoi", &[]))]);
    assert!(
        out.text.contains("# can't run in a Script step: it works on the whole image, a Script step runs per tile\neva.voronoi("),
        "{}",
        out.text
    );
    assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
    assert!(not_in_script(&command("gaussian_blur", &[])).is_none());
    let dataset = not_in_script(&command("measure_track_motion", &[])).unwrap();
    assert!(dataset.contains("dataset step"), "{dataset}");
    // The reason line isn't a note when read back.
    let text = "import evanalyzer as eva\n# can't run in a Script step: x\neva.fill_holes()\n";
    assert_eq!(steps(&python_to_blocks(text).unwrap())[0].2, "");
}

#[test]
fn a_script_step_is_copied_in_with_its_params_at_their_values() {
    let mut values = std::collections::BTreeMap::new();
    values.insert("rounds".to_string(), ParamValue::Int(12));
    let script = PipelineCommand::Script(ScriptSettings {
        classes: vec![],
        source: "import evanalyzer as eva\nrounds = eva.param(10)\nfor _ in range(rounds):\n    eva.gaussian_blur()\n".into(),
        values,
    });
    let out = blocks_to_python(&[step(command("rolling_ball", &[])), step(script)]);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert!(
        out.text
            .contains("\nrounds = 12\nfor _ in range(rounds):\n    eva.gaussian_blur()\n"),
        "{}",
        out.text
    );
    assert_eq!(
        out.text.matches("import evanalyzer as eva").count(),
        1,
        "{}",
        out.text
    );
    assert!(script_problems(&out.text).is_empty(), "{}", out.text);
    // Code with logic doesn't become steps again.
    let p = python_to_blocks(&out.text).unwrap_err();
    assert_eq!(p.line, 9, "{p}\n{}", out.text);
}

#[test]
fn what_is_not_a_straight_line_of_commands_is_refused_with_its_line() {
    let refused = |source: &str| python_to_blocks(source).unwrap_err();
    let p = refused("import evanalyzer as eva\nx = eva.gaussian_blur()\n");
    assert_eq!(p.line, 2);
    assert!(p.message.contains("only command calls"), "{p}");
    let p =
        refused("import evanalyzer as eva\nif eva.instance_count() > 2:\n    eva.fill_holes()\n");
    assert_eq!(p.line, 2);
    let p = refused("import evanalyzer as eva\neva.gaussian_blur(eva.channel(0))\n");
    assert!(p.message.contains("another image"), "{p}");
    let p = refused("import evanalyzer as eva\nk = 3\neva.gaussian_blur(kernel_size=k)\n");
    assert_eq!(p.line, 2, "{p}");
    let p = refused("import evanalyzer as eva\nprint(1)\n");
    assert!(
        p.message.contains("no command") || p.message.contains("only calls"),
        "{p}"
    );
    let p = refused("import evanalyzer as eva\neva.gaussian_blur(kernel_size=\"x\")\n");
    assert_eq!(p.line, 2, "{p}");
    let p = refused(
        "import evanalyzer as eva\n# off: eva.gaussian_blur(\n# off:     sigma=k,\n# off: )\n",
    );
    assert_eq!(p.line, 3, "{p}");
    assert!(p.message.starts_with("the step that is off"), "{p}");
    // Nothing but imports and comments: no steps, no problem.
    assert!(steps(&python_to_blocks("import evanalyzer as eva\n# hello\n").unwrap()).is_empty());
}

#[test]
fn the_classes_of_the_commands_are_collected_once() {
    let mut a = command("extract_objects", &[]);
    a.add_group_item("class_mapping");
    a.apply_param_change("class_mapping.0.object_class", "3");
    let b = command("fill_holes", &[]);
    let c = a.clone();
    let classes = used_classes([&a, &b, &c]);
    assert_eq!(
        classes
            .iter()
            .filter(|c| **c == ObjectClass::Global(3))
            .count(),
        1,
        "{classes:?}"
    );
}

#[test]
fn texts_are_python_literals() {
    assert_eq!(python_text("a \"b\"\\\nc"), "\"a \\\"b\\\"\\\\\\nc\"");
}

#[test]
fn a_setting_behind_two_choices_is_a_known_keyword() {
    // `function.placement.channel` appears only after `function="Split"`
    // and then `placement="Fit To Channel"`.
    let split = command(
        "transform_objects",
        &[
            ("function", "Split"),
            ("function.placement", "Fit To Channel"),
            ("function.placement.channel", "1"),
        ],
    );
    let text = blocks_to_python(&[step(split)]).text;
    assert!(
        text.contains("    function_placement_channel=1,\n"),
        "{text}"
    );
    let problems = script_problems(&text);
    assert!(
        problems.iter().all(|p| !p.message.contains("keyword")),
        "{problems:?}"
    );
}

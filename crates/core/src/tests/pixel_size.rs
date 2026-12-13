//! # Sizes in nm on images without a pixel size
//!
//! The check of `job/pixel_size.rs` for every command that has a size unit,
//! and in a job. A new command is covered without a change here.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::script_job::{build, command, project, run, script, steps};
use crate::image::PixelSizes;
use crate::job::pixel_size::NeedsPixelSize;
use evanalyzer_cfg::core_types::{PipelineId, StepId};
use evanalyzer_cfg::settings::parameter_def::ParamType;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

fn needs(command: &PipelineCommand) -> bool {
    NeedsPixelSize::of(command, PipelineId(1), StepId(1), 0).is_some()
}

/// `key` with its defaults and with each option of each of its choices.
fn variants(key: &str) -> Vec<PipelineCommand> {
    let default = command(key, &[]);
    let mut out = vec![default.clone()];
    for p in default.to_parameters() {
        if p.param_type == ParamType::Dropdown {
            for option in &p.options {
                out.push(command(key, &[(&p.name, option)]));
            }
        }
    }
    out
}

#[test]
fn every_size_in_nm_needs_the_pixel_size() {
    let mut checked = 0;
    for key in PipelineCommand::KEYS.iter() {
        for variant in variants(key) {
            let parameters = variant.to_parameters();
            for unit in parameters
                .iter()
                .filter(|p| p.param_type == ParamType::SizeUnits)
            {
                assert!(!unit.unit_of.is_empty(), "{key}: {}", unit.name);
                let beside = unit
                    .name
                    .strip_suffix(unit.name.rsplit('.').next().unwrap());
                let sizes: Vec<String> = unit
                    .unit_of
                    .iter()
                    .map(|name| format!("{}{name}", beside.unwrap()))
                    .collect();
                // Every size 0: none is used.
                let mut none = variant.clone();
                none.apply_param_change(&unit.name, "nm");
                for size in &sizes {
                    none.apply_param_change(size, "0");
                }
                assert!(!needs(&none), "{key}: {sizes:?}");
                for size in &sizes {
                    let mut one = none.clone();
                    one.apply_param_change(size, "100");
                    assert!(needs(&one), "{key}: {size}");
                    one.apply_param_change(&unit.name, "px");
                    assert!(!needs(&one), "{key}: {size} in px");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 30, "{checked}");
}

/// A step as it is added works without a pixel size. Classify Objects also
/// after switching it to nm: its largest size means "no limit".
#[test]
fn the_defaults_of_classify_and_transform_need_none() {
    for key in ["classify_objects", "transform_objects"] {
        for variant in variants(key) {
            assert!(!needs(&variant), "{key}");
        }
    }
    assert!(!needs(&command("classify_objects", &[("size_unit", "nm")])));
}

#[test]
fn an_image_without_a_pixel_size_fails_before_its_first_step() {
    let size = |nm: f32| {
        Some(PixelSizes {
            px_size_x: nm,
            px_size_y: nm,
            px_size_z: 0.0,
        })
    };
    let run = |steps, sizes| {
        let mut built = build(project(steps), &[]).unwrap();
        built.job.override_pixel_sizes = sizes;
        run(&mut built).map(|_| ())
    };
    let as_steps = || {
        steps(vec![
            command("blur", &[]),
            command(
                "classify_objects",
                &[("size_unit", "nm"), ("min_size", "100")],
            ),
        ])
    };
    let error = run(as_steps(), size(0.0)).unwrap_err();
    assert_eq!(error.step(), Some((PipelineId(1), StepId(2))));
    assert_eq!(
        error.message(),
        "ClassifyObjects: \"Min Size\" is in nm, but the image has no pixel size - give it in \
         pixels, or enter the pixel size in the image info"
    );
    run(as_steps(), size(100.0)).unwrap();

    // A script says the line.
    let as_script = script("eva.blur()\neva.classify_objects(size_unit=\"nm\", min_size=100)");
    let error = run(as_script, size(0.0)).unwrap_err();
    assert!(error.message().starts_with("line 3: "), "{error}");
}

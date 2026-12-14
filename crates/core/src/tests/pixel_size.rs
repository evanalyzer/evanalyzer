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
use crate::image::ImageSize;
use crate::image::PixelSizes;
use crate::job::algos_from_config::into_algorithm;
use crate::job::pixel_size::NeedsPixelSize;
use crate::object::{Object, ObjectInit};
use crate::pipeline::pipeline::PipelineImageMeta;
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::pipeline::pipeline_context::PipelineContext;
use bitvec::prelude::*;
use evanalyzer_cfg::core_types::{ObjectClass, ObjectId, PipelineId, StepId};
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
                    one.apply_param_change(&unit.name, "µm");
                    assert!(needs(&one), "{key}: {size} in µm");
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

/// The ranges fit the unit (`utils/size_units.rs`): a script takes a small
/// size in µm and a large one in nm, wherever the unit stands, and a step
/// runs with the value given - not one cut to the range in pixels.
#[test]
fn sizes_in_um_and_nm_are_not_cut_to_the_range_in_pixels() {
    use crate::algos::script::script_bridge::command_from_settings;
    use evanalyzer_cfg::settings::pipeline_command_settings::VesselnessSettings;
    let widths = |min: &str, max: &str, unit: &str| {
        let settings = [("min_width", min), ("max_width", max), ("width_unit", unit)];
        let settings = settings.map(|(k, v)| (k.to_string(), v.to_string()));
        let PipelineCommand::Vesselness(settings) =
            command_from_settings("vesselness", settings.to_vec())?
        else {
            unreachable!()
        };
        let settings: VesselnessSettings = settings;
        let step = crate::algos::Vesselness::from(settings);
        Ok::<_, String>((step.min_width, step.max_width))
    };
    assert_eq!(widths("0.3", "2", "um"), Ok((0.3, 2.0)));
    assert_eq!(widths("0.001", "2", "µm"), Ok((0.001, 2.0)));
    assert_eq!(widths("300", "2000", "nm"), Ok((300.0, 2000.0)));
    assert!(widths("0.3", "2", "px").is_err());
}

#[test]
fn every_size_unit_takes_um_and_its_name_sorts_first() {
    for key in PipelineCommand::KEYS.iter() {
        for variant in variants(key) {
            for unit in variant.to_parameters() {
                if unit.param_type != ParamType::SizeUnits {
                    continue;
                }
                // `compare_param_names` puts units first by this.
                assert!(unit.name.ends_with("unit"), "{key}: {}", unit.name);
                let mut command = variant.clone();
                command.apply_param_change(&unit.name, "µm");
                let now = command.to_parameters();
                let now = now.iter().find(|p| p.name == unit.name).unwrap();
                assert_eq!(now.value, "µm", "{key}");
            }
        }
    }
}

/// The objects (box, pixels, first class kept) after `command` ran on three
/// squares of 4, 10 and 20 px side, with pixels of 100 x 100 nm.
fn objects_after(command: PipelineCommand) -> Vec<([u32; 4], usize, bool)> {
    let mut cache = GlobalPipelineCache::default();
    for (i, side) in [4u32, 10, 20].into_iter().enumerate() {
        let start = 40 * i as u32 + 10;
        let object = Object::new(ObjectInit {
            id: ObjectId(i as u128 + 1),
            bbox: [start, 10, start + side - 1, 9 + side],
            mask_data: bitvec![u64, Lsb0; 1; (side * side) as usize],
            area: (side * side) as usize,
            object_class: [ObjectClass::Global(1)].into(),
            ..Default::default()
        });
        cache.object_cache.insert(object.id.clone(), object);
    }
    let meta = PipelineImageMeta {
        full_image_width: ImageSize {
            width: 150,
            height: 60,
        },
        pixel_sizes: PixelSizes {
            px_size_x: 100.0,
            px_size_y: 100.0,
            px_size_z: 0.0,
        },
        ..Default::default()
    };
    let mut ctx = PipelineContext::without_image(Default::default(), meta).unwrap();
    into_algorithm(command)
        .unwrap()
        .execute(&mut ctx, &mut cache)
        .unwrap();
    let mut objects: Vec<_> = cache
        .object_cache
        .values()
        .map(|o| {
            let kept = o.is_of(&ObjectClass::Global(1), ctx.scope);
            (o.bbox, o.area, kept)
        })
        .collect();
    objects.sort();
    objects
}

/// 0.3 µm, 300 nm and 3 px are the same length, 0.5 µm², 500000 nm² and
/// 50 px the same area.
#[test]
fn um_nm_and_px_give_the_same_objects() {
    let mut functions = 0;
    for variant in variants("transform_objects") {
        let parameters = variant.to_parameters();
        let Some(unit) = parameters.iter().find(|p| !p.unit_of.is_empty()) else {
            continue;
        };
        let beside = unit.name.strip_suffix("unit").unwrap();
        let run = |value: &str, name: &str| {
            let mut command = variant.clone();
            command.apply_param_change("input_class", "1");
            command.apply_param_change(&unit.name, name);
            for size in unit.unit_of {
                command.apply_param_change(&format!("{beside}{size}"), value);
            }
            objects_after(command)
        };
        let in_px = run("3", "px");
        assert_eq!(run("300", "nm"), in_px, "{:?}", parameters[0]);
        assert_eq!(run("0.3", "µm"), in_px, "{:?}", parameters[0]);
        functions += 1;
    }
    assert!(functions >= 7, "{functions}");

    let classify = |unit: &str, setting: &str, value: &str| {
        let objects = objects_after(command(
            "classify_objects",
            &[
                ("input_classes", "1"),
                ("match_handling", "remove_all_classes_if_not_match"),
                ("size_unit", unit),
                (setting, value),
            ],
        ));
        objects.iter().filter(|(_, _, kept)| *kept).count()
    };
    for (px, nm, um, setting, kept) in [
        ("50", "500000", "0.5", "min_size", 2),
        ("50", "500000", "0.5", "max_size", 1),
        ("8", "800", "0.8", "min_feret", 2),
        ("20", "2000", "2", "max_feret", 2),
    ] {
        assert_eq!(classify("px", setting, px), kept, "{setting}");
        assert_eq!(classify("nm", setting, nm), kept, "{setting} in nm");
        assert_eq!(classify("um", setting, um), kept, "{setting} in um");
    }
}

/// Commands convert sizes with `utils/size_units.rs`, never by looking at
/// the unit: else a new unit could run as pixels in one of them.
#[test]
fn no_command_looks_at_a_size_unit_itself() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src.join("algos"), &mut files);
    sources(&src.join("dataset"), &mut files);
    assert!(files.len() > 50);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap();
        for line in code.lines().filter(|l| !l.contains("cmdsmeta")) {
            for unit in ["::NanoMeter", "::MicroMeter"] {
                assert!(!line.contains(unit), "{}: {line}", file.display());
            }
        }
    }
}

//! # Script step: the `evanalyzer` module: tests
//!
//! Tests of the `evanalyzer` module: commands on images, the step's
//! images and objects, image maths and statistics, and moving an image
//! into a command on its last use.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ImageDimensionality;
use crate::algos::script::script_module::*;
use crate::algos::{GaussianBlur, ImageAlgorithm};
use crate::image::{Image, ImageContainer, ImageSize, ManagedImage};
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::pipeline::pipeline_context::PipelineContext;
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_script::NativeObject;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

fn context() -> PipelineContext {
    let mut data = [0.0f32; 49];
    data[24] = 1.0;
    let image = Image::<f32, 1>::new(
        ImageSize {
            width: 7,
            height: 7,
        },
        data.to_vec(),
    )
    .unwrap();
    PipelineContext::new_from_image_test(image).unwrap()
}

fn host() -> StepHost {
    StepHost {
        ctx: context(),
        cache: GlobalPipelineCache::default(),
        classes: vec![],
        values: BTreeMap::new(),
        params: Rc::new(HashMap::new()),
    }
}

fn pixels(image: &ImageContainer) -> Vec<f32> {
    match image {
        ImageContainer::F32Gray(img) => img.data.as_slice().to_vec(),
        _ => unreachable!(),
    }
}

/// Runs `source` on `host` and returns the host.
fn run_on(mut host: StepHost, source: &str) -> Result<StepHost, String> {
    let modules = modules();
    let program = evanalyzer_script::compile(source, &modules).map_err(|d| {
        d.iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    program
        .run(
            &mut host,
            &modules,
            &evanalyzer_script::RunOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    Ok(host)
}

fn run(source: &str) -> Result<StepHost, String> {
    run_on(host(), &format!("import evanalyzer as eva\n{source}"))
}

#[test]
fn running_a_command_matches_the_step_run_directly() {
    let scripted = run("eva.gaussian_blur(kernel_size=5, sigma=1.0)").unwrap();
    let mut direct = host();
    GaussianBlur {
        kernel_size: 5,
        sigma: 1.0,
    }
    .run(&mut direct.ctx, &mut direct.cache)
    .unwrap();
    assert_eq!(pixels(&scripted.ctx.image), pixels(&direct.ctx.image));
    assert_ne!(
        pixels(&scripted.ctx.image),
        pixels(&host().ctx.image),
        "the blur ran"
    );
}

#[test]
fn a_command_on_an_earlier_image_keeps_that_image_unchanged() {
    let h = run("raw = eva.image()
before = raw.max()
blurred = eva.gaussian_blur(raw)
if raw.max() != before:
    raise ValueError('raw changed')
again = eva.gaussian_blur(raw)
if again.max() != blurred.max() or again.mean() != blurred.mean():
    raise ValueError('not the same result')")
    .unwrap();
    assert!(
        pixels(&h.ctx.image)[24] < 1.0,
        "the current image is the blurred one"
    );
}

/// `img = eva.cmd(img)` hands the command the only reference, so it may
/// write in place (R19); an image still held by a variable is shared.
#[test]
fn an_image_on_its_last_use_moves_into_the_command() {
    let refs = |source: &str| {
        run(source).unwrap();
        IMAGE_REFS.get()
    };
    assert_eq!(refs("img = eva.image()\nimg = eva.gaussian_blur(img)"), 1);
    assert_eq!(
        refs("img = eva.gaussian_blur()\nimg = eva.gaussian_blur(img)"),
        1
    );
    assert_eq!(
        refs("def f():\n    img = eva.image()\n    img = eva.gaussian_blur(img)\nf()"),
        1
    );
    // Kept in `raw`: the command gets a shared image (and copies on write).
    assert_eq!(refs("raw = eva.image()\nout = eva.gaussian_blur(raw)"), 2);
}

/// The editor's list of an image's members is what an image has.
#[test]
fn the_image_members_the_editor_lists_exist() {
    let image = ScriptImage(Arc::new(ImageContainer::new_f32_gray_from_image_test(
        Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap(),
    )));
    let mut names = Vec::new();
    for (name, signature, summary) in IMAGE_MEMBERS {
        assert!(summary.ends_with('.'), "{name}");
        if signature.is_empty() {
            assert!(image.get_attr(name).is_some(), "{name} is no attribute");
        } else {
            assert!(signature.starts_with(&format!("{name}(")), "{signature}");
        }
        names.push(*name);
    }
    // Every method listed is called once.
    run("img = eva.image()\nimg.mean()\nimg.min()\nimg.max()\nimg.dot(img)").unwrap();
    assert_eq!(names, ["width", "height", "mean", "min", "max", "dot"]);
}

#[test]
fn image_statistics_and_size() {
    run("img = eva.image()
if (img.width, img.height) != (7, 7):
    raise ValueError('size')
if img.max() != 1.0 or img.min() != 0.0:
    raise ValueError('range')
if abs(img.mean() - 1 / 49) > 1e-9:
    raise ValueError('mean')")
    .unwrap();
}

/// Width, height, mean, min and max of a colour image run over every
/// colour value, of a label image over its labels.
#[test]
fn image_statistics_of_colour_and_label_images() {
    // 2x1 RGB: values 1..=6 -> mean 21 / 6 = 3.5.
    let rgb = ScriptImage(Arc::new(ImageContainer::F32Rgb(ManagedImage {
        data: Image::new(
            ImageSize {
                width: 2,
                height: 1,
            },
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        )
        .unwrap(),
        tile_offset: Default::default(),
        plane: None,
        dimensionality: ImageDimensionality::Planar,
    })));
    assert_eq!((rgb.mean(), rgb.min(), rgb.max()), (3.5, 1.0, 6.0));
    // 1x4 labels 0, 5, 5, 2 -> mean 12 / 4 = 3.
    let labels = ScriptImage(Arc::new(ImageContainer::U32(ManagedImage {
        data: Image::new(
            ImageSize {
                width: 1,
                height: 4,
            },
            vec![0, 5, 5, 2],
        )
        .unwrap(),
        tile_offset: Default::default(),
        plane: None,
        dimensionality: ImageDimensionality::Planar,
    })));
    assert_eq!(labels.get_attr("height").and_then(|v| v.as_int()), Some(4));
    assert_eq!((labels.mean(), labels.min(), labels.max()), (3.0, 0.0, 5.0));
}

#[test]
fn image_maths_and_comparisons() {
    let h = run("img = eva.image()
doubled = img * 2 + 1
if doubled.max() != 3.0 or doubled.min() != 1.0:
    raise ValueError('maths')
if (1 - img).min() != 0.0:
    raise ValueError('reflected')
mask = img > 0.5
if mask.mean() != 1 / 49:
    raise ValueError('mask')
eva.set_image(mask)")
    .unwrap();
    assert_eq!(pixels(&h.ctx.image).iter().sum::<f32>(), 1.0);
    let err = run("eva.image() + 'a'").err().expect("the script fails");
    assert!(err.contains("TypeError"), "{err}");
}

#[test]
fn dot_as_a_function_and_as_a_method() {
    run("img = eva.image()
if eva.dot(img, img) != img.dot(img) or img.dot(img) != 1 / 49:
    raise ValueError('dot')
if img.dot(img, mask=img > 0.5) != 1.0:
    raise ValueError('mask')")
    .unwrap();
    let err = run("img = eva.image()\nimg.dot(img, margn=4)")
        .err()
        .expect("the script fails");
    assert!(err.contains("margn"), "{err}");
    let err = run("img = eva.image()\nimg.dot(img, margin=4)")
        .err()
        .expect("the script fails");
    assert!(err.contains("leaves no pixels"), "{err}");
}

#[test]
fn instance_count_counts_distinct_labels() {
    let mut h = host();
    let data = h
        .ctx
        .instance_map
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .as_slice_mut();
    data[0] = 3;
    data[1] = 3;
    data[5] = 8;
    assert_eq!(h.instance_count(), 2);
    run_on(
        h,
        "import evanalyzer as eva\nif eva.instance_count() != 2:\n    raise ValueError()",
    )
    .unwrap();
}

#[test]
fn missing_channel_is_an_error() {
    let err = run("eva.channel(2)").err().expect("the script fails");
    assert!(err.contains("channel 2"), "{err}");
}

#[test]
fn set_image_rejects_a_different_size() {
    let mut h = host();
    let other = Arc::new(ImageContainer::F32Gray(ManagedImage {
        data: Image::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap(),
        tile_offset: Default::default(),
        plane: None,
        dimensionality: ImageDimensionality::Planar,
    }));
    assert!(
        h.set_image(other)
            .expect_err("another size")
            .contains("2x2")
    );
}

#[test]
fn commands_may_only_use_the_declared_classes() {
    let source = "eva.threshold(thresholds=[{'segmentation_class': 4}])";
    let err = run(source).err().expect("the script fails");
    assert!(err.contains("class 4"), "{err}");
    let mut declared = host();
    declared.classes = vec![ObjectClass::Global(4)];
    run_on(declared, &format!("import evanalyzer as eva\n{source}")).unwrap();
}

#[test]
fn command_errors_name_the_command_and_the_line() {
    let err = run("k = 99\neva.gaussian_blur(kernel_size=k)")
        .err()
        .expect("the script fails");
    assert!(
        err.starts_with("line 3:") && err.contains("gaussian_blur"),
        "{err}"
    );
    let err = run("eva.gaussian_blur(img=5)")
        .err()
        .expect("the script fails");
    assert!(err.contains("must be an image"), "{err}");
}

#[test]
fn show_takes_an_image_and_does_nothing_in_an_analysis() {
    run("eva.show(eva.image(), 'raw')").unwrap();
    assert!(
        run("eva.show(1)")
            .err()
            .expect("the script fails")
            .contains("must be an image")
    );
}

#[test]
fn a_step_script_can_use_math_and_statistics() {
    run(r#"
import math
import statistics as st
from math import pi
img = eva.image()
r = math.sqrt(img.max() * 4)
assert r == 2.0
assert math.isclose(pi * r ** 2, 4 * math.pi)
assert st.median([3, 1, 2]) == 2
assert st.mean([1.5, 2.5]) == 2.0
"#)
    .unwrap();
    // The check knows them too (no "No module named"), and files stay out.
    let problems = crate::algos::script::script_executor::script_problems(
        "import evanalyzer as eva\nimport math\nimport statistics\nx = math.log(statistics.stdev([1, 2, 3]))\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    let problems = crate::algos::script::script_executor::script_problems("import json\n");
    assert!(
        problems.iter().any(|p| p.message.contains("json")),
        "{problems:?}"
    );
}

#[test]
fn the_function_list_has_math_and_statistics_after_the_module() {
    let f = crate::algos::script::script_executor::script_functions();
    let sqrt = f
        .iter()
        .find(|f| f.module == "math" && f.name == "sqrt")
        .unwrap();
    assert_eq!(sqrt.category, "Math");
    assert!(sqrt.signature.starts_with("sqrt(x"), "{}", sqrt.signature);
    assert!(!sqrt.summary.is_empty());
    let median = f
        .iter()
        .find(|f| f.module == "statistics" && f.name == "median")
        .unwrap();
    assert_eq!(median.category, "Statistics");
    assert!(median.command_key.is_none());
    let first_other = f.iter().position(|f| f.module != "evanalyzer").unwrap();
    assert!(f[first_other..].iter().all(|f| f.module != "evanalyzer"));
}

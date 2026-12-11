//! # Script step: `show()`: tests
//!
//! What a script's `show(img, "label")` hands to the preview (R40): kept
//! only while the preview looks at the step, one image per call site.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::ImageAlgorithm;
use crate::algos::script::script_executor::Script;
use crate::image::{Image, ImageSize};
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::pipeline::pipeline_context::PipelineContext;
use evanalyzer_cfg::core_types::InternalErrors;

fn run(source: &str, collect: bool) -> (PipelineContext, Result<(), InternalErrors>) {
    run_at(source, collect, vec![])
}

fn run_at(
    source: &str,
    collect: bool,
    lines: Vec<u32>,
) -> (PipelineContext, Result<(), InternalErrors>) {
    let image = Image::<f32, 1>::new(
        ImageSize {
            width: 4,
            height: 3,
        },
        vec![1.0; 12],
    )
    .unwrap();
    let mut ctx = PipelineContext::new_from_image_test(image).unwrap();
    if collect {
        ctx.shown = Some(Vec::new());
    }
    ctx.script_lines = lines;
    let mut cache = GlobalPipelineCache::default();
    let result = Script {
        classes: vec![],
        source: source.into(),
        values: Default::default(),
    }
    .execute(&mut ctx, &mut cache);
    (ctx, result)
}

const SOURCE: &str = "import evanalyzer as eva
img = eva.image()
for i in range(3):
    eva.show(img + i, \"loop\")
eva.show(img)
";

#[test]
fn shown_images_are_kept_per_call_site_with_line_and_label() {
    let (ctx, result) = run(SOURCE, true);
    result.unwrap();
    let shown = ctx.shown.expect("still collecting");
    let sites: Vec<(u32, &str)> = shown.iter().map(|s| (s.line, s.label.as_str())).collect();
    assert_eq!(sites, [(4, "loop"), (5, "")]);
    // The loop's last round replaced the earlier ones: 1 + 2.
    let crate::image::ImageContainer::F32Gray(m) = shown[0].image.as_ref() else {
        panic!("a gray image");
    };
    assert_eq!(m.data.as_slice()[0], 3.0);
}

#[test]
fn show_keeps_nothing_when_no_preview_looks_at_the_step() {
    let (ctx, result) = run(SOURCE, false);
    result.unwrap();
    assert!(ctx.shown.is_none());
}

#[test]
fn show_wants_an_image_and_a_text_label() {
    let (_, result) = run("import evanalyzer as eva\neva.show(eva.image(), 3)\n", true);
    let e = result.unwrap_err().to_string();
    assert!(e.contains("label") && e.contains("text"), "{e}");
    let (_, result) = run("import evanalyzer as eva\neva.show(5)\n", true);
    let e = result.unwrap_err().to_string();
    assert!(e.contains("must be an image"), "{e}");
}

#[test]
fn a_line_breakpoint_snapshots_the_image_variables_there() {
    let source = "import evanalyzer as eva
img = eva.image()
n = 3
bright = img + 1
total = 0
";
    let (ctx, result) = run_at(source, true, vec![4, 5]);
    result.unwrap();
    let sites: Vec<(u32, &str)> = ctx
        .shown
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| (s.line, s.label.as_str()))
        .collect();
    // Before line 4 only `img` is an image; before line 5 `bright` too
    // (`n` is no image).
    assert!(sites.contains(&(4, "img")), "{sites:?}");
    assert!(!sites.contains(&(4, "bright")), "{sites:?}");
    assert!(
        sites.contains(&(5, "img")) && sites.contains(&(5, "bright")),
        "{sites:?}"
    );
    assert!(sites.iter().all(|(_, name)| *name != "n"));
}

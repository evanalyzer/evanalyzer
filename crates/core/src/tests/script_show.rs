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

/// Runs `source` with a debugger stopping at `stop`; `answer` decides on
/// each pause. The pauses: line and the names of the image variables.
fn debug_run(
    source: &str,
    stop: Vec<u32>,
    answer: impl Fn(usize) -> crate::DebugStep + Send + Sync + 'static,
) -> (Vec<(u32, Vec<String>)>, Result<(), InternalErrors>) {
    debug_run_to(source, stop, 0, move |_, n| answer(n))
}

/// [`debug_run`] that starts running to `first` (R47; 0 none); `answer`
/// may set where to run to next.
fn debug_run_to(
    source: &str,
    stop: Vec<u32>,
    first: u32,
    answer: impl Fn(&crate::DebugSession, usize) -> crate::DebugStep + Send + Sync + 'static,
) -> (Vec<(u32, Vec<String>)>, Result<(), InternalErrors>) {
    use std::sync::{Arc, Mutex};
    let seen = Arc::new(Mutex::new(Vec::new()));
    let session = Arc::new_cyclic(|me: &std::sync::Weak<crate::DebugSession>| {
        let me = me.clone();
        let seen = seen.clone();
        crate::DebugSession::new(stop.clone(), move |p: crate::ScriptPaused| {
            let mut seen = seen.lock().unwrap();
            let names = p.images.iter().map(|i| i.label.clone()).collect();
            seen.push((p.line, names));
            // Answered at once: the wait finds it.
            let me = me.upgrade().unwrap();
            me.answer(answer(&me, seen.len()));
        })
    });
    let mut lines = stop;
    if first != 0 {
        session.run_to(first);
        lines.push(first);
    }
    let image = Image::<f32, 1>::new(
        ImageSize {
            width: 4,
            height: 3,
        },
        vec![1.0; 12],
    )
    .unwrap();
    let mut ctx = PipelineContext::new_from_image_test(image).unwrap();
    ctx.shown = Some(Vec::new());
    ctx.script_lines = lines;
    let mut cache = GlobalPipelineCache {
        script_debugger: Some(session),
        ..Default::default()
    };
    let result = Script {
        classes: vec![],
        source: source.into(),
        values: Default::default(),
    }
    .execute(&mut ctx, &mut cache);
    let seen = seen.lock().unwrap().clone();
    (seen, result)
}

const DEBUGGED: &str = "import evanalyzer as eva
img = eva.image()
bright = img + 1
n = 2
";

#[test]
fn a_stop_line_pauses_and_steps_go_line_by_line() {
    let (seen, result) = debug_run(DEBUGGED, vec![3], |n| {
        if n == 1 {
            crate::DebugStep::StepOver
        } else {
            crate::DebugStep::Continue
        }
    });
    result.unwrap();
    assert_eq!(
        seen,
        [
            (3, vec!["img".to_string()]),
            (4, vec!["img".to_string(), "bright".to_string()]),
        ]
    );
}

#[test]
fn stop_in_the_debugger_ends_the_run_like_a_cancel() {
    let (seen, result) = debug_run(DEBUGGED, vec![3], |_| crate::DebugStep::Stop);
    assert_eq!(seen.len(), 1);
    assert!(matches!(result, Err(InternalErrors::Cancelled)));
}

#[test]
fn run_to_cursor_pauses_there_and_steps_on_from_a_pause() {
    // Before the run: the first pause is at the cursor's line.
    let (seen, result) = debug_run_to(DEBUGGED, vec![], 3, |_, _| crate::DebugStep::Continue);
    result.unwrap();
    assert_eq!(seen, [(3, vec!["img".to_string()])]);

    // From a pause: on by itself to the line, past the lines between.
    let (seen, result) = debug_run_to(DEBUGGED, vec![2], 0, |session, n| {
        if n == 1 {
            session.run_to(4);
            crate::DebugStep::StepInto
        } else {
            crate::DebugStep::Continue
        }
    });
    result.unwrap();
    assert_eq!(
        seen.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
        [2, 4]
    );
}

#[test]
fn run_to_cursor_halts_at_a_stop_line_on_the_way() {
    let (seen, result) = debug_run_to(DEBUGGED, vec![2, 3], 0, |session, n| {
        if n == 1 {
            session.run_to(4);
            crate::DebugStep::StepInto
        } else {
            crate::DebugStep::Continue
        }
    });
    result.unwrap();
    // At 3 the run to 4 is given up: Continue runs to the end.
    assert_eq!(
        seen.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
        [2, 3]
    );
}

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
use crate::pipeline::pipeline_context::ScriptDebug;
use evanalyzer_cfg::core_types::{BreakPlace, InternalErrors, PipelineId, StepId};

/// The Script step's place in the tests: pipeline 1, step 5.
fn at_line(line: u32) -> BreakPlace {
    BreakPlace::line(PipelineId(1), vec![StepId(5)], line)
}

fn script_debug(lines: Vec<u32>, show_line: Option<u32>) -> Option<Box<ScriptDebug>> {
    Some(Box::new(ScriptDebug {
        pipeline_id: PipelineId(1),
        path: vec![StepId(5)],
        lines,
        show_line,
        step_first: false,
    }))
}

fn run(source: &str, collect: bool) -> (PipelineContext, Result<(), InternalErrors>) {
    run_at(source, collect, None)
}

fn run_at(
    source: &str,
    collect: bool,
    show_line: Option<u32>,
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
    if let Some(line) = show_line {
        ctx.script_debug = script_debug(vec![line], Some(line));
    }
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
    let sites = |show_line| {
        let (ctx, result) = run_at(source, true, Some(show_line));
        result.unwrap();
        ctx.shown
            .unwrap()
            .iter()
            .map(|s| (s.line, s.label.clone()))
            .collect::<Vec<_>>()
    };
    // Before line 4 only `img` is an image; before line 5 `bright` too
    // (`n` is no image).
    assert_eq!(sites(4), [(4, "img".to_string())]);
    assert_eq!(
        sites(5),
        [(5, "img".to_string()), (5, "bright".to_string())]
    );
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
        let stops = stop.iter().map(|l| at_line(*l)).collect();
        crate::DebugSession::new(stops, move |p: crate::Paused| {
            let mut seen = seen.lock().unwrap();
            let names = p.images.iter().map(|i| i.label.clone()).collect();
            seen.push((p.place.line.unwrap(), names));
            // Answered at once: the wait finds it.
            let me = me.upgrade().unwrap();
            me.answer(answer(&me, seen.len()));
        })
    });
    let mut lines = stop;
    if first != 0 {
        session.run_to(at_line(first));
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
    ctx.script_debug = script_debug(lines, None);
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

/// Stepping into a Script step (from a pause after the step before):
/// it pauses before its first line.
#[test]
fn stepping_into_a_script_pauses_before_its_first_line() {
    use std::sync::{Arc, Mutex};
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let session = Arc::new_cyclic(|me: &std::sync::Weak<crate::DebugSession>| {
        let me = me.clone();
        crate::DebugSession::new(vec![], move |p: crate::Paused| {
            record.lock().unwrap().push(p.place.line.unwrap());
            me.upgrade().unwrap().answer(crate::DebugStep::Continue);
        })
    });
    let image = Image::<f32, 1>::new(
        ImageSize {
            width: 4,
            height: 3,
        },
        vec![1.0; 12],
    )
    .unwrap();
    let mut ctx = PipelineContext::new_from_image_test(image).unwrap();
    let mut debug = script_debug(vec![], None).unwrap();
    debug.step_first = true;
    ctx.script_debug = Some(debug);
    let mut cache = GlobalPipelineCache {
        script_debugger: Some(session),
        ..Default::default()
    };
    Script {
        classes: vec![],
        source: DEBUGGED.into(),
        values: Default::default(),
    }
    .execute(&mut ctx, &mut cache)
    .unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [1],
        "line 1, then Continue to the end"
    );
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
            session.run_to(at_line(4));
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
            session.run_to(at_line(4));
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

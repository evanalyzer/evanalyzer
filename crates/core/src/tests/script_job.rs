//! # Script steps in a job: tests
//!
//! A Script step is the commands its script records: the job of a
//! script is the job of the same steps, for every command, with the same
//! results; what it shows and its lines as places a preview stops at.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_convert::command_call;
use crate::job::job_executor::{JobExecutor, ProgressEvent};
use crate::job::job_generator::{PreviewOutput, generate_preview_job_with_breakpoints};
use crate::job::modules::{ScopeCounter, expand_step};
use crate::{DebugSession, DebugStep, Paused};
use evanalyzer_cfg::core_types::{
    BreakKind, BreakPlace, Breakpoint, ImageAddress, InternalErrors, MemoryId, PipelineId, StepId,
};
use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings};
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ModuleInstance};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Weak};

const IMPORT: &str = "import evanalyzer as eva\n";

fn step(id: u32, content: StepContent) -> PipelineStepSettings {
    PipelineStepSettings {
        id: StepId(id),
        enabled: true,
        content,
        note: String::new(),
    }
}

pub(super) fn command(key: &str, settings: &[(&str, &str)]) -> PipelineCommand {
    let mut command = PipelineCommand::default_for_key(key).unwrap();
    for (name, value) in settings {
        command.apply_param_change(name, value);
    }
    command
}

pub(super) fn steps(commands: Vec<PipelineCommand>) -> Vec<PipelineStepSettings> {
    (1..)
        .zip(commands)
        .map(|(id, c)| step(id, StepContent::Command(c)))
        .collect()
}

/// One Script step (id 1) with `source` after the import line.
pub(super) fn script(source: &str) -> Vec<PipelineStepSettings> {
    steps(vec![PipelineCommand::Script(ScriptSettings {
        source: format!("{IMPORT}{source}"),
        values: Default::default(),
    })])
}

/// A project with one small image and one pipeline of `steps`.
pub(super) fn project(steps: Vec<PipelineStepSettings>) -> ProjectSettings {
    let mut project = ProjectSettings::default();
    project.images.root = Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")));
    let path = PathBuf::from("slice_Z0_C0_T0.tif");
    Arc::make_mut(&mut project.images.list.0).insert(
        path.clone(),
        Arc::new(ImageEntry {
            rel_path: path,
            series: [(0, SeriesSettings::default())].into(),
            ..Default::default()
        }),
    );
    project.pipelines.push(PipelineSettings {
        id: PipelineId(1),
        name: "P".into(),
        description: None,
        image_source: ImageAddress::Channel(0),
        enabled: true,
        steps,
        sections: Vec::new(),
        runs_on: Default::default(),
    });
    project
}

pub(super) struct Built {
    pub(super) job: JobExecutor,
    output: PreviewOutput,
    /// Where the job writes; deleted with it.
    _dir: tempfile::TempDir,
}

pub(super) fn build(
    project: ProjectSettings,
    breakpoints: &[Breakpoint],
) -> Result<Built, InternalErrors> {
    let dir = tempfile::tempdir().unwrap();
    let (job, output) =
        generate_preview_job_with_breakpoints(project, dir.path().into(), breakpoints)?;
    Ok(Built {
        job,
        output,
        _dir: dir,
    })
}

/// What a job does: per phase its commands with the role each runs in and
/// the RAM it plans for them.
fn plan(steps: Vec<PipelineStepSettings>) -> Result<Vec<String>, InternalErrors> {
    let built = build(project(steps), &[])?;
    let phases = [
        &built.job.pipelines_pre_process,
        &built.job.pipelines_post_process,
    ];
    Ok(phases
        .iter()
        .flat_map(|p| p[&PipelineId(1)].commands.iter())
        .map(|(_, place, c)| {
            format!(
                "{} {:?} {:?} {:?}",
                c.name(),
                place.role,
                place.kept,
                c.ram_per_tile_pixel()
            )
        })
        .collect())
}

fn settings_of(steps: &[PipelineStepSettings]) -> Vec<serde_json::Value> {
    let mut scopes = ScopeCounter::default();
    steps
        .iter()
        .flat_map(|s| expand_step(s, &[], &mut scopes).unwrap())
        .map(|c| serde_json::to_value(c.command).unwrap())
        .collect()
}

/// Every command - on a tile, on the whole image, on all images - is in a
/// script what it is as a step.
#[test]
fn the_job_of_a_script_is_the_job_of_the_same_steps() {
    let mut checked = 0;
    for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
        let mut commands = vec![command("threshold", &[]), command(key, &[])];
        // As adding a step does.
        for (command, id) in commands.iter_mut().zip(["first", "second"]) {
            if let Some(own) = command.measurement_id_mut() {
                *own = id.into();
            }
        }
        let source: String = commands
            .iter()
            .map(|c| format!("{}\n", command_call(c, "")))
            .collect();
        let (as_steps, as_script) = (steps(commands), script(&source));
        assert_eq!(settings_of(&as_script), settings_of(&as_steps), "{key}");
        match (plan(as_script), plan(as_steps)) {
            (Ok(script), Ok(steps)) => assert_eq!(script, steps, "{key}"),
            // E.g. without its model.
            (Err(_), Err(_)) => continue,
            (a, b) => panic!("{key}: {:?} / {:?}", a.err(), b.err()),
        }
        checked += 1;
    }
    assert!(checked > 40, "{checked}");
}

/// Runs `project`'s job and returns its objects without what differs from
/// run to run (their ids), sorted.
fn objects(steps: Vec<PipelineStepSettings>) -> Vec<String> {
    let mut built = build(project(steps), &[]).unwrap();
    run(&mut built).unwrap();
    let objects = built.output.objects.lock().unwrap();
    let mut out: Vec<String> = objects
        .iter()
        .map(|o| {
            let mut value = serde_json::to_value(o).unwrap();
            value
                .as_object_mut()
                .unwrap()
                .retain(|key, _| !key.to_lowercase().contains("id"));
            value.to_string()
        })
        .collect();
    out.sort();
    out
}

pub(super) fn run(built: &mut Built) -> Result<Vec<ProgressEvent>, InternalErrors> {
    let (tx, rx) = std::sync::mpsc::channel();
    built.job.run(1, tx, Arc::new(AtomicBool::new(false)))?;
    let events: Vec<ProgressEvent> = rx.into_iter().collect();
    for event in &events {
        assert!(!matches!(event, ProgressEvent::ImageFailed { .. }));
    }
    Ok(events)
}

#[test]
fn a_script_gives_the_results_of_the_same_steps() {
    let slot = ImageAddress::Memory(MemoryId::PipelineContext(1)).to_param_value();
    let mut threshold = command("threshold", &[]);
    threshold.add_group_item("thresholds");
    threshold.apply_param_change("thresholds.0.segmentation_class", "1");
    threshold.apply_param_change("thresholds.0.min_threshold", "2");
    let as_steps = steps(vec![
        command("image_cache", &[("mode", "Store"), ("address", &slot)]),
        command("gaussian_blur", &[("kernel_size", "15"), ("sigma", "4")]),
        command(
            "image_math",
            &[
                ("operand", "Subtract"),
                ("second_image_address", &slot),
                ("swap_operands", "true"),
            ],
        ),
        threshold.clone(),
        command("connected_components", &[]),
        command("extract_objects", &[]),
        command("voronoi", &[]),
    ]);
    let source = format!(
        "raw = eva.image()
background = eva.gaussian_blur(kernel_size=5 * 3, sigma=4)
raw - background
{}
eva.connected_components()
eva.extract_objects()
eva.voronoi()
",
        command_call(&threshold, "")
    );
    let expected = objects(as_steps);
    assert!(expected.len() > 5, "{} objects", expected.len());
    assert_eq!(objects(script(&source)), expected);
}

#[test]
fn the_images_a_script_keeps_are_freed_after_their_last_use() {
    let built = build(
        project(script(
            "raw = eva.image()\nsmooth = eva.gaussian_blur()\nraw - smooth\neva.rolling_ball()",
        )),
        &[],
    )
    .unwrap();
    let names: Vec<&str> = built.job.pipelines_pre_process[&PipelineId(1)]
        .commands
        .iter()
        .map(|(_, _, c)| c.name())
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
    assert_eq!(names[3], "Free Image", "{names:?}");
}

/// Input image None: the script loads its image itself.
#[test]
fn a_script_may_load_the_first_image() {
    let without_source = |source: &str| {
        let mut project = project(script(source));
        project.pipelines[0].image_source = ImageAddress::None;
        build(project, &[]).map(|_| ())
    };
    without_source("eva.load_channel(channel=0)\neva.gaussian_blur()").unwrap();
    let error = without_source("eva.gaussian_blur()").unwrap_err();
    assert!(error.to_string().contains("no image source"), "{error}");
}

#[test]
fn what_fails_says_the_step_and_the_line() {
    let error = build(project(script("x = 1\nif eva.image():\n    pass")), &[])
        .err()
        .expect("the script is refused");
    assert_eq!(error.step(), Some((PipelineId(1), StepId(1))));
    assert!(error.to_string().contains("line 3: "), "{error}");
    // While running: Extract Objects without a segmentation.
    let mut built = build(project(script("\nextra = 1\neva.extract_objects()")), &[]).unwrap();
    if let Err(error) = run(&mut built) {
        assert!(error.to_string().contains("line 4: "), "{error}");
    }
}

#[test]
fn a_script_in_a_module_and_a_module_in_a_script() {
    let key = |step: &PipelineStepSettings, modules: &[ModuleDefinition]| -> Vec<String> {
        expand_step(step, modules, &mut ScopeCounter::default())
            .unwrap()
            .iter()
            .map(|c| format!("{} {:?}", c.command.key(), c.path))
            .collect()
    };
    let module = |key: &str, steps| ModuleDefinition {
        key: key.into(),
        meta: Default::default(),
        classes: Vec::new(),
        steps,
        parameters: Vec::new(),
        origin: None,
    };
    let modules = vec![
        module("BLUR", steps(vec![command("gaussian_blur", &[])])),
        module(
            "OUTER",
            script("eva.use_module('BLUR')\neva.rolling_ball()"),
        ),
        module("SELF", script("eva.use_module('SELF')")),
    ];
    let use_of = |key: &str| {
        step(
            7,
            StepContent::Module(ModuleInstance {
                key: key.into(),
                values: Default::default(),
            }),
        )
    };
    // All at the place of the script's step.
    assert_eq!(
        key(&use_of("OUTER"), &modules),
        ["gaussian_blur [StepId(1)]", "rolling_ball [StepId(1)]"]
    );
    assert_eq!(
        key(
            &script("eva.use_module('OUTER')\neva.threshold()")[0],
            &modules
        ),
        ["gaussian_blur []", "rolling_ball []", "threshold []"]
    );
    let error = expand_step(&use_of("SELF"), &modules, &mut ScopeCounter::default()).unwrap_err();
    assert!(error.to_string().contains("contains itself"), "{error}");
}

// ---- shows and the debugger ----

fn at_line(line: u32) -> BreakPlace {
    BreakPlace::line(PipelineId(1), vec![StepId(1)], line)
}

/// What a Show at `place` hands over: line and label of each image.
fn shown(source: &str, place: BreakPlace) -> Vec<(u32, String)> {
    let show = Breakpoint {
        place,
        kind: BreakKind::Show,
    };
    let mut built = build(project(script(source)), &[show]).unwrap();
    run(&mut built)
        .unwrap()
        .into_iter()
        .find_map(|e| match e {
            ProgressEvent::BreakpointReached { shown, .. } => {
                Some(shown.iter().map(|s| (s.line, s.label.clone())).collect())
            }
            _ => None,
        })
        .expect("the Show is reached")
}

#[test]
fn a_show_at_the_step_has_the_images_the_script_shows() {
    let source = "raw = eva.image()
for size in (3, 5):
    eva.show(eva.gaussian_blur(raw, kernel_size=size), 'loop')
eva.show(raw)
eva.threshold()
eva.voronoi()
eva.show(raw, 'last')";
    let step = BreakPlace::step(PipelineId(1), vec![StepId(1)]);
    assert_eq!(
        shown(source, step),
        [
            (4, "loop".to_string()),
            (5, String::new()),
            (8, "last".to_string())
        ],
        "in a loop the last one"
    );
}

#[test]
fn a_show_at_a_line_has_the_images_of_the_variables_there() {
    let source = "raw = eva.image()
n = 3
smooth = eva.gaussian_blur()
eva.rolling_ball()
raw - smooth";
    let labels = |line| {
        shown(source, at_line(line))
            .into_iter()
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(4), ["raw", "smooth"]);
    // Line 3 calls no command: the same place.
    assert_eq!(labels(3), ["raw", "smooth"]);
}

/// The pauses of a preview of `source` with Stops at `stops`: the line (0:
/// after the step), the function and the variables that are no function or
/// module. `answer` is asked with the number of the pause.
fn pauses(
    source: &str,
    stops: &[u32],
    answer: impl Fn(&DebugSession, usize) -> DebugStep + Send + Sync + 'static,
) -> (Vec<(u32, String, Vec<String>)>, Result<(), InternalErrors>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let session = Arc::new_cyclic(|me: &Weak<DebugSession>| {
        let me = me.clone();
        let stops = stops.iter().map(|l| at_line(*l)).collect();
        DebugSession::new(stops, move |p: Paused| {
            let mut seen = record.lock().unwrap();
            let variables = p
                .variables
                .iter()
                .filter(|v| v.type_name != "module" && v.type_name != "function")
                .map(|v| format!("{}={}", v.name, v.value))
                .collect();
            seen.push((p.place.line.unwrap_or(0), p.function.clone(), variables));
            let me = me.upgrade().unwrap();
            me.answer(answer(&me, seen.len()));
        })
    });
    let breakpoints: Vec<Breakpoint> = stops
        .iter()
        .map(|line| Breakpoint {
            place: at_line(*line),
            kind: BreakKind::Stop,
        })
        .collect();
    let mut built = build(project(script(source)), &breakpoints).unwrap();
    built.job.script_debugger = Some(session);
    let result = run(&mut built).map(|_| ());
    let seen = seen.lock().unwrap().clone();
    (seen, result)
}

fn lines(pauses: &[(u32, String, Vec<String>)]) -> Vec<u32> {
    pauses.iter().map(|p| p.0).collect()
}

const DEBUGGED: &str = "def smooth(size):
    eva.gaussian_blur(kernel_size=size)
    eva.rolling_ball()
for n in (3, 5):
    smooth(n)
eva.threshold()";

#[test]
fn a_stop_pauses_after_each_call_of_its_line_with_the_variables() {
    let (seen, result) = pauses(DEBUGGED, &[3], |_, _| DebugStep::Continue);
    result.unwrap();
    assert_eq!(
        seen,
        [
            (3, "smooth".to_string(), vec!["size=3".to_string()]),
            (3, "smooth".to_string(), vec!["size=5".to_string()]),
        ]
    );
    let (seen, _) = pauses(DEBUGGED, &[6], |_, _| DebugStep::Continue);
    assert_eq!(
        seen,
        [
            (6, "<script>".to_string(), vec!["n=3".to_string()]),
            (6, "<script>".to_string(), vec!["n=5".to_string()]),
        ],
        "a line that calls a function: after the whole call"
    );
}

#[test]
fn steps_go_over_into_and_out_of_functions() {
    let with = |first: DebugStep| {
        let (seen, result) = pauses(DEBUGGED, &[3], move |session, n| {
            session.set_stops(Vec::new());
            if n == 1 { first } else { DebugStep::Continue }
        });
        result.unwrap();
        lines(&seen)
    };
    assert_eq!(with(DebugStep::StepOver), [3, 4]);
    assert_eq!(with(DebugStep::StepOut), [3, 6]);
    let (seen, _) = pauses(DEBUGGED, &[6], |session, _| {
        session.set_stops(Vec::new());
        DebugStep::StepInto
    });
    // The rest, line by line; then the step itself.
    assert_eq!(lines(&seen), [6, 3, 4, 6, 7, 0]);
    let (seen, _) = pauses(DEBUGGED, &[6], |session, _| {
        session.set_stops(Vec::new());
        DebugStep::StepOver
    });
    assert_eq!(lines(&seen), [6, 6, 7, 0]);
}

#[test]
fn run_to_cursor_pauses_there_or_at_a_stop_on_the_way() {
    let run_to_7 = |stops: &[u32]| {
        let (seen, result) = pauses(DEBUGGED, stops, |session, n| {
            if n == 1 {
                session.run_to(at_line(7));
                DebugStep::StepInto
            } else {
                DebugStep::Continue
            }
        });
        result.unwrap();
        lines(&seen)
    };
    assert_eq!(run_to_7(&[4]), [4, 4], "the Stop is on the way");
    // Only a pause at the first line.
    let (seen, _) = pauses(DEBUGGED, &[3], |session, n| {
        if n == 1 {
            session.set_stops(Vec::new());
            session.run_to(at_line(7));
            DebugStep::StepInto
        } else {
            DebugStep::Continue
        }
    });
    assert_eq!(lines(&seen), [3, 7]);
}

#[test]
fn stop_in_the_debugger_ends_the_run_like_a_cancel() {
    let (seen, result) = pauses(DEBUGGED, &[3], |_, _| DebugStep::Stop);
    assert_eq!(seen.len(), 1);
    assert!(matches!(result, Err(InternalErrors::Cancelled)));
}

/// Whole-image commands pause too, once every tile is done - so after the
/// tile commands written below them.
#[test]
fn whole_image_lines_pause_after_the_tiles() {
    let source = "eva.gaussian_blur()\neva.voronoi()\neva.threshold()\nx = 1";
    let at = |stops: &[u32]| {
        let (seen, result) = pauses(source, stops, |_, _| DebugStep::Continue);
        result.unwrap();
        lines(&seen)
    };
    assert_eq!(at(&[3]), [3]);
    assert_eq!(at(&[2, 3, 4]), [2, 4, 3]);
    assert_eq!(at(&[5]), [4], "a line after the last command acts there");
    let (seen, _) = pauses(source, &[2], |session, _| {
        session.set_stops(Vec::new());
        DebugStep::StepOver
    });
    assert_eq!(lines(&seen), [2, 4, 3, 0], "then the step");
}

const CLASSIFIED: &str = "eva.threshold(id=\"t\", thresholds=[{\"method\": \"otsu\", \"segmentation_class\": 1}])
eva.connected_components()
eva.extract_objects(class_mapping=[{\"segmentation_class\": 1, \"object_class\": 1}])
eva.classify_objects(input_classes=[1], output_class=2, match_handling=\"add_output_class_if_match\", min_size=0)
eva.gaussian_blur()";

/// A pause after a whole-image command has the objects as they are then,
/// over the image of the tile - as a script's line and as a step.
#[test]
fn a_pause_after_a_whole_image_command_has_the_objects() {
    let as_script = script(CLASSIFIED);
    let as_steps = steps(
        expand_step(&as_script[0], &[], &mut ScopeCounter::default())
            .unwrap()
            .into_iter()
            .map(|c| c.command)
            .collect(),
    );
    for (steps, place) in [
        (as_script, at_line(5)),
        (as_steps, BreakPlace::step(PipelineId(1), vec![StepId(4)])),
    ] {
        let seen: Arc<Mutex<Vec<Paused>>> = Arc::default();
        let record = seen.clone();
        let stops = vec![place.clone()];
        let session = Arc::new_cyclic(|me: &Weak<DebugSession>| {
            let me = me.clone();
            DebugSession::new(stops, move |p: Paused| {
                record.lock().unwrap().push(p);
                me.upgrade().unwrap().answer(DebugStep::Continue);
            })
        });
        let stop = |kind| Breakpoint {
            place: place.clone(),
            kind,
        };
        let mut built = build(project(steps.clone()), &[stop(BreakKind::Stop)]).unwrap();
        built.job.script_debugger = Some(session);
        run(&mut built).unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        let paused = &seen[0];
        assert_eq!(paused.place, place);
        assert!(paused.at_breakpoint && paused.images.is_empty());
        let objects = paused.objects.as_ref().unwrap();
        assert!(!objects.is_empty());
        assert!(
            objects.iter().all(|o| o.object_class.len() == 2),
            "classified"
        );
        assert_eq!((paused.tile_width, paused.tile_height), (439, 167));
        assert_eq!(paused.image.size().width, 439);
        assert!(paused.segmentation.is_some());

        // A Show has that image too, and the run goes on.
        let mut built = build(project(steps), &[stop(BreakKind::Show)]).unwrap();
        let reached = run(&mut built)
            .unwrap()
            .into_iter()
            .filter(|e| matches!(e, ProgressEvent::BreakpointReached { .. }))
            .count();
        assert_eq!(reached, 1);
    }
}

/// While the tiles run a pause has no objects; without any object the
/// whole-image commands still pause.
#[test]
fn a_whole_image_command_pauses_without_objects() {
    let (seen, result) = pauses("eva.gaussian_blur()\neva.voronoi()", &[3], |_, _| {
        DebugStep::Stop
    });
    assert_eq!(lines(&seen), [3]);
    assert!(matches!(result, Err(InternalErrors::Cancelled)));
}

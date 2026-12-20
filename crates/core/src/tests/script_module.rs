//! # Script step: the `evanalyzer` module: tests
//!
//! What a script records: its commands with the images they work on,
//! module uses, where each call was, and everything that needs an image's
//! pixels or a command's result refused with its line.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_executor::{Recording, record_script, script_problems};
use crate::algos::script::script_module::*;
use crate::algos::script::script_recorder::{After, RecordedCommand, Work};
use evanalyzer_cfg::core_types::{ImageAddress, MemoryId, StepId};
use evanalyzer_cfg::settings::modules::{
    ModuleDefinition, ModuleParameterDef, ParamBinding, ParamValue,
};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::{
    MathImageCacheImageCacheModeSettings as CacheMode, ScriptSettings,
};
use evanalyzer_cfg::settings::pipeline_settings::{PipelineStepSettings, StepContent};

fn record_with(
    source: &str,
    modules: &[ModuleDefinition],
    watch: bool,
) -> Result<Recording, String> {
    let settings = ScriptSettings {
        source: format!("import evanalyzer as eva\n{source}"),
        values: Default::default(),
    };
    record_script(&settings, KnownModules::of(&settings, modules), watch)
        .map_err(|p| format!("line {}: {}", p[0].line, p[0].message))
}

fn commands_of(recording: Recording, shows: bool) -> Vec<RecordedCommand> {
    let mut slot = 0;
    recording.recorder.finish(shows, || {
        slot += 1;
        MemoryId::PipelineContext(slot)
    })
}

/// What `source` records, in short: command keys, `store 1`/`load 1`, the
/// operand and slot of an Image Math, and `free 1` after the last use.
fn recorded(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for command in commands_of(record_with(source, &[], false).unwrap(), false) {
        out.push(match &command.work {
            Work::Command(PipelineCommand::ImageCache(c)) => {
                let mode = match c.mode {
                    CacheMode::Store => "store",
                    CacheMode::Load => "load",
                };
                format!("{mode} {}", slot_of(c.address))
            }
            Work::Command(PipelineCommand::ImageMath(m)) => format!(
                "{:?}{} {}",
                m.operand,
                if m.swap_operands { " swapped" } else { "" },
                slot_of(m.second_image_address)
            ),
            Work::Command(c) => c.key().to_string(),
            Work::Module(m) => format!("module {}", m.key),
        });
        for after in &command.after {
            if let After::Free(MemoryId::PipelineContext(n)) = after {
                out.push(format!("free {n}"));
            }
        }
    }
    out
}

fn slot_of(address: ImageAddress) -> u32 {
    match address {
        ImageAddress::Memory(MemoryId::PipelineContext(n)) => n,
        other => panic!("{other:?}"),
    }
}

fn refused(source: &str) -> String {
    match record_with(source, &[], false) {
        Ok(_) => panic!("`{source}` must be refused"),
        Err(e) => e,
    }
}

#[test]
fn loops_branches_and_functions_are_written_out() {
    assert_eq!(
        recorded(
            "def smooth(n):
    for _ in range(n):
        eva.gaussian_blur()
smooth(2)
if 1 > 2:
    eva.rolling_ball()
else:
    eva.threshold()
eva.voronoi()"
        ),
        ["gaussian_blur", "gaussian_blur", "threshold", "voronoi"]
    );
}

#[test]
fn an_image_used_right_away_is_not_kept() {
    assert_eq!(
        recorded("img = eva.gaussian_blur()\nimg = eva.rolling_ball(img)\neva.threshold(img)"),
        ["gaussian_blur", "rolling_ball", "threshold"]
    );
}

#[test]
fn an_image_used_later_is_stored_loaded_and_freed() {
    assert_eq!(
        recorded(
            "raw = eva.image()
eva.gaussian_blur(raw)
eva.rolling_ball(raw)
eva.threshold(raw)"
        ),
        [
            "store 1",
            "gaussian_blur",
            "load 1",
            "rolling_ball",
            "load 1",
            "free 1",
            "threshold"
        ]
    );
    // The same for `set_image`.
    assert_eq!(
        recorded("raw = eva.load_channel(channel=1)\neva.gaussian_blur()\neva.set_image(raw)"),
        [
            "load_channel",
            "store 1",
            "gaussian_blur",
            "load 1",
            "free 1"
        ]
    );
}

#[test]
fn two_images_are_combined_by_image_math() {
    let prepare = "raw = eva.image()\nsmooth = eva.gaussian_blur()\n";
    // The current image is the second one: no load, the operands swapped.
    assert_eq!(
        recorded(&format!("{prepare}raw - smooth")),
        ["store 1", "gaussian_blur", "Subtract swapped 1", "free 1"]
    );
    assert_eq!(
        recorded(&format!("{prepare}smooth / raw")),
        ["store 1", "gaussian_blur", "Divide 1", "free 1"]
    );
    assert_eq!(
        recorded("a = eva.image()\na + a"),
        ["store 1", "Add 1", "free 1"]
    );
    assert!(refused("eva.image() ** eva.image()").starts_with("line 2:"));
}

/// Grow Regions, a whole-image command, reads the image it is given.
#[test]
fn a_whole_image_command_keeps_the_image_it_reads() {
    let source = "raw = eva.image()
eva.gaussian_blur()
eva.grow_regions(img=raw)
eva.threshold()";
    assert_eq!(
        recorded(source),
        [
            "store 1",
            "gaussian_blur",
            "grow_regions",
            "free 1",
            "threshold"
        ]
    );
    let commands = commands_of(record_with(source, &[], false).unwrap(), false);
    let text = format!("{:?}", commands[2].work);
    assert!(text.contains("Memory(PipelineContext(1))"), "{text}");
    assert!(refused("eva.voronoi(eva.image())").contains("leave out `img=`"));
    assert!(refused("eva.measure_track_motion(eva.image())").contains("once after all images"));
}

/// One test per use that needs the image: never silently true or false
/// (the three rules that leave room for measured values).
#[test]
fn what_needs_the_image_is_refused_with_its_line() {
    for (use_, says) in [
        ("if img:\n    pass", "a condition on an image"),
        ("while img:\n    pass", "a condition on an image"),
        ("x = not img", "a condition on an image"),
        ("x = img and 1", "a condition on an image"),
        ("x = 1 if img else 2", "a condition on an image"),
        ("x = bool(img)", "a condition on an image"),
        ("x = any([img])", "a condition on an image"),
        ("x = img == img", "comparing"),
        ("x = img != 3", "comparing"),
        ("x = img > 10", "comparing"),
        ("x = img in [1, 2]", "comparing"),
        ("x = img.mean()", "`img.mean`"),
        ("x = img.width", "`img.width`"),
        ("x = img.dot(img)", "`img.dot`"),
        ("x = eva.instance_count()", "eva.instance_count"),
        ("x = eva.dot(img, img)", "eva.dot"),
        ("x = img * 2", "only be combined with another image"),
        ("x = 1 - img", "only be combined with another image"),
        ("x = -img", "has no sign"),
        ("x = eva.channel(0)", "eva.load_channel"),
        ("x = eva.threshold(thresholds=img)", "unsupported value"),
    ] {
        let error = refused(&format!("img = eva.image()\n{use_}"));
        assert!(error.starts_with("line 3: "), "{use_}: {error}");
        assert!(error.contains(says), "{use_}: {error}");
    }
}

/// "use a command (e.g. eva.<name>)": the command exists.
#[test]
fn the_commands_an_error_suggests_exist() {
    let mut suggested = 0;
    for use_ in [
        "x = img * 2",
        "x = img * 0.5",
        "x = 1 - img",
        "x = -img",
        "x = +img",
        "x = img > 10",
        "x = img.mean()",
        "x = eva.dot(img, img)",
        "x = eva.instance_count()",
        "if img:\n    pass",
        "x = eva.voronoi() + 1",
    ] {
        let error = refused(&format!("img = eva.image()\n{use_}"));
        let names: Vec<&str> = error
            .split("e.g. eva.")
            .skip(1)
            .map(|rest| {
                rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or_default()
            })
            .collect();
        if ["x = img * 2", "x = -img"].contains(&use_) {
            assert!(!names.is_empty(), "{use_}: {error}");
        }
        for name in names {
            assert!(PipelineCommand::KEYS.contains(&name), "{use_}: {error}");
            suggested += 1;
        }
    }
    assert!(suggested >= 2);
}

#[test]
fn a_command_without_an_image_gives_nothing_to_work_with() {
    // Kept in a variable is fine.
    assert_eq!(recorded("cells = eva.voronoi()"), ["voronoi"]);
    for use_ in [
        "if r:\n    pass",
        "x = r == None",
        "x = r + 1",
        "x = r.count",
        "x = not r",
        "eva.gaussian_blur(r)",
    ] {
        let error = refused(&format!("r = eva.voronoi()\n{use_}"));
        assert!(
            error.starts_with("line 3: ") && error.contains("eva.voronoi gives no result"),
            "{use_}: {error}"
        );
    }
}

#[test]
fn the_names_for_measured_values_are_reserved() {
    for name in MEASURED_VALUES {
        assert!(
            !PipelineCommand::KEYS.contains(&name),
            "{name} is a command: it would change what a script means"
        );
        let error = refused(&format!("if eva.{name}('nuclei') > 3:\n    pass"));
        assert!(
            error.starts_with("line 2: ") && error.contains("aren't supported yet"),
            "{error}"
        );
    }
    // None of them is offered.
    let functions = crate::algos::script::script_executor::script_functions();
    assert!(
        functions
            .iter()
            .filter(|f| f.module == MODULE)
            .all(|f| !MEASURED_VALUES.contains(&f.name.as_str()) && f.name != "dot")
    );
}

#[test]
fn a_loop_without_end_is_stopped() {
    let error = refused("while True:\n    eva.gaussian_blur()");
    assert!(
        error.starts_with("line 3: ") && error.contains("more than 10000 commands"),
        "{error}"
    );
    let error = refused("while True:\n    pass");
    assert!(error.contains("runs too long"), "{error}");
}

#[test]
fn each_call_knows_its_line_and_the_functions_around_it() {
    let commands = commands_of(
        record_with(
            "def inner():
    eva.gaussian_blur()
def outer():
    inner()
    eva.rolling_ball()
outer()",
            &[],
            false,
        )
        .unwrap(),
        false,
    );
    let places: Vec<(u32, Vec<(u32, String)>)> = commands
        .iter()
        .map(|c| {
            let frames = &c.place.frames;
            (
                c.place.line,
                frames
                    .iter()
                    .map(|f| (f.line, f.function.to_string()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            (3, vec![(7, "outer".into()), (5, "inner".into())]),
            (6, vec![(7, "outer".into())]),
        ]
    );
    // Both calls are in the same call of `outer`.
    assert_eq!(
        commands[0].place.frames[0].call,
        commands[1].place.frames[0].call
    );
}

/// With a debugger: the variables after the line, what it assigned too -
/// per function level.
#[test]
fn a_debugger_gets_the_variables_after_each_line() {
    let commands = commands_of(
        record_with(
            "def smooth(size):
    out = eva.gaussian_blur(kernel_size=size)
    return out
done = smooth(5)",
            &[],
            true,
        )
        .unwrap(),
        false,
    );
    let shown = |level: usize| -> Vec<(String, String)> {
        commands[0].variables[level]
            .iter()
            .filter(|v| v.type_name != "module" && v.type_name != "function")
            .map(|v| (v.name.clone(), v.value.clone()))
            .collect()
    };
    let image = "<image of line 3>".to_string();
    assert_eq!(shown(0), [("done".to_string(), image.clone())]);
    assert_eq!(
        shown(1),
        [
            ("size".to_string(), "5".to_string()),
            ("out".to_string(), image)
        ]
    );
}

fn nuclei_module() -> ModuleDefinition {
    let mut definition = ModuleDefinition {
        key: "NUCLEI".into(),
        meta: Default::default(),
        classes: Vec::new(),
        steps: vec![PipelineStepSettings {
            id: StepId(1),
            enabled: true,
            content: StepContent::Command(
                PipelineCommand::default_for_key("gaussian_blur").unwrap(),
            ),
            note: String::new(),
        }],
        parameters: vec![ModuleParameterDef {
            key: "size".into(),
            label: "Size".into(),
            description: String::new(),
            section: String::new(),
            default: ParamValue::Int(3),
            bindings: vec![ParamBinding {
                step: StepId(1),
                param: "kernel_size".into(),
            }],
        }],
        origin: None,
    };
    definition.meta.name = "Nuclei".into();
    definition
}

#[test]
fn a_module_is_used_by_its_name_with_its_settings() {
    let modules = [nuclei_module()];
    let uses = |source: &str| record_with(source, &modules, false);
    let commands = commands_of(
        uses("eva.use_module('Nuclei', size=7)\neva.use_module('NUCLEI')").unwrap(),
        false,
    );
    let [Work::Module(first), Work::Module(second)] = [&commands[0].work, &commands[1].work] else {
        panic!("{commands:?}");
    };
    assert_eq!(first.key, "NUCLEI");
    assert_eq!(
        first.values.values().collect::<Vec<_>>(),
        [&ParamValue::Int(7)]
    );
    assert!(second.values.is_empty());

    let error = |source: &str| uses(source).err().expect("refused");
    assert!(error("eva.use_module('Cells')").contains("it has: Nuclei"));
    assert!(error("eva.use_module('Nuclei', sise=7)").contains("it has: size"));
    assert!(error("eva.use_module('Nuclei', size=99)").contains("outside the allowed range"));
    assert!(error("eva.use_module(3)").contains("must be a text"));
    assert!(
        record_with("eva.use_module('Nuclei')", &[], false)
            .err()
            .unwrap()
            .contains("the project has no modules")
    );
    // Where the modules aren't known a use is no problem.
    let source = "import evanalyzer as eva\neva.use_module('Anything', a=1)\n";
    assert!(script_problems(source).is_empty());
}

#[test]
fn command_errors_name_the_command_and_the_line() {
    let error = refused("k = 99\neva.gaussian_blur(kernel_size=k)");
    assert!(
        error.starts_with("line 3:") && error.contains("gaussian_blur"),
        "{error}"
    );
    assert!(refused("eva.gaussian_blur(img=5)").contains("must be an image"));
    assert!(refused("eva.show(1)").contains("must be an image"));
    assert!(refused("eva.show(eva.image(), 3)").contains("must be a text"));
}

#[test]
fn show_is_recorded_for_a_preview_only() {
    let source = "eva.gaussian_blur()\neva.show(eva.image(), 'smooth')";
    let recording = || record_with(source, &[], false).unwrap();
    assert!(commands_of(recording(), false)[0].after.is_empty());
    let shown = commands_of(recording(), true);
    assert!(
        matches!(&shown[0].after[..], [After::Show { line: 3, label, .. }] if label == "smooth"),
        "{shown:?}"
    );
    // An image only shown is kept for it.
    let source = "raw = eva.image()\neva.gaussian_blur()\neva.show(raw)";
    let shown = commands_of(record_with(source, &[], false).unwrap(), true);
    assert_eq!(shown.len(), 2);
    assert!(matches!(
        &shown[1].after[..],
        [After::Show { image, .. }, After::Free(slot)] if image.slot == Some(*slot)
    ));
}

#[test]
fn a_step_script_can_use_math_and_statistics() {
    record_with(
        r#"
import math
import statistics as st
from math import pi
r = math.sqrt(4)
assert r == 2.0
assert math.isclose(pi * r ** 2, 4 * math.pi)
assert st.median([3, 1, 2]) == 2
assert st.mean([1.5, 2.5]) == 2.0
"#,
        &[],
        false,
    )
    .unwrap();
    // Files stay out, and what differs from run to run.
    for module in ["json", "random", "time", "datetime"] {
        let problems = script_problems(&format!("import {module}\n"));
        assert!(
            problems.iter().any(|p| p.message.contains(module)),
            "{module}: {problems:?}"
        );
    }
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

/// `*` multiplies two images by Image Math.
#[test]
fn two_images_are_multiplied_by_image_math() {
    assert_eq!(
        recorded("a = eva.image()\na * a"),
        ["store 1", "Multiply 1", "free 1"]
    );
}

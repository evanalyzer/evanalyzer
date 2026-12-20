//! # Script step: running it: tests
//!
//! Tests of the Script step: params, running, limits, checks before the
//! run, citations and the compiled-script cache.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_executor::*;
use crate::algos::script::script_module::KnownModules;
use crate::algos::{ImageAlgorithm, ParamDecl, ParamKind, ScriptValue};
use evanalyzer_cfg::core_types::{ImageChannelIdx, InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::modules::ParamValue;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use std::collections::BTreeMap;
use std::rc::Rc;

fn script(source: &str) -> Script {
    Script {
        source: source.into(),
        values: Default::default(),
    }
}

fn run(source: &str) -> Result<(), InternalErrors> {
    run_with(source, vec![])
}

fn param(name: &str, value: ParamValue) -> (String, ParamValue) {
    (name.to_string(), value)
}

/// Runs a step's script as a job does (nothing is computed).
fn run_with(source: &str, values: Vec<(String, ParamValue)>) -> Result<(), InternalErrors> {
    let settings = ScriptSettings {
        source: source.into(),
        values: values.into_iter().collect(),
    };
    record_script(&settings, KnownModules::of(&settings, &[]), false)
        .map(|_| ())
        .map_err(|problems| script_error(&problems))
}

#[test]
fn params_are_read_with_their_types_and_defaults() {
    let decls = declared_script_params(
        r#"
import evanalyzer as eva
from evanalyzer import param
# in_a_comment = eva.param(1)
rounds = eva.param(10)
start = eva.param(800.0)
offset = eva.param(-3.0)
verbose = eva.param(False)
label = param("Nuclei")
nuclei = eva.param_class(4)
input = eva.param_channel(2)
method = eva.param_choice("Otsu", ["Otsu", "Li"])
named = eva.param(1, name="other_name")
plain = 5
text = "eva.param(1)"
"#,
    )
    .unwrap();
    let decl = |name: &str, kind, default| ParamDecl {
        name: name.into(),
        kind,
        default,
        options: vec![],
    };
    assert_eq!(
        decls,
        [
            decl("rounds", ParamKind::Number, ScriptValue::Number(10)),
            decl("start", ParamKind::Decimal, ScriptValue::Decimal(800.0)),
            decl("offset", ParamKind::Decimal, ScriptValue::Decimal(-3.0)),
            decl("verbose", ParamKind::Bool, ScriptValue::Bool(false)),
            decl("label", ParamKind::Text, ScriptValue::Text("Nuclei".into())),
            decl(
                "nuclei",
                ParamKind::Class,
                ScriptValue::Class(ObjectClass::Global(4))
            ),
            decl(
                "input",
                ParamKind::Channel,
                ScriptValue::Channel(ImageChannelIdx(2))
            ),
            ParamDecl {
                name: "method".into(),
                kind: ParamKind::Choice,
                default: ScriptValue::Text("Otsu".into()),
                options: vec!["Otsu".into(), "Li".into()],
            },
            decl("other_name", ParamKind::Number, ScriptValue::Number(1)),
        ]
    );
}

#[test]
fn wrong_params_are_reported_with_their_line() {
    let error = |source: &str| {
        declared_script_params(&format!("import evanalyzer as eva\n{source}")).unwrap_err()
    };
    let e = error("a = 1\nn = eva.param(a * 2)");
    assert!(e.contains("plain value") && e.contains("line 3"), "{e}");
    let e = error("eva.param(1)");
    assert!(e.contains("needs a name"), "{e}");
    let e = error("def f():\n    n = eva.param(1)");
    assert!(e.contains("top level"), "{e}");
    let e = error("n = eva.param_channel(-1)");
    assert!(e.contains("negative"), "{e}");
    let e = error("n = eva.param_choice('x', ['a', 'b'])");
    assert!(e.contains("not one of the options"), "{e}");
    let e = error("n = eva.param(1)\nn = eva.param(2)");
    assert!(e.contains("declared twice"), "{e}");
}

#[test]
fn a_param_has_its_default_or_the_steps_value() {
    let source = |expected: i64| {
        format!(
            "import evanalyzer as eva\nrounds = eva.param(3)\ncount = 0\nfor i in range(rounds):\n    count += 1\nif count != {expected}:\n    raise ValueError(f'ran {{count}} rounds')\n"
        )
    };
    run_with(&source(3), vec![]).expect("the default");
    run_with(&source(5), vec![param("rounds", ParamValue::Int(5))]).expect("the step's value");
}

/// The editor's settings come from the script; only changed values are
/// stored, by name.
#[test]
fn only_values_that_differ_from_the_default_are_stored() {
    use crate::algos::script::script_params::{script_parameters, set_script_value};
    let decls = declared_script_params(
        "import evanalyzer as eva\nrounds = eva.param(10)\ncell = eva.param_class(2)",
    )
    .unwrap();
    let mut values = BTreeMap::new();
    let shown = script_parameters(&decls, &values);
    let names: Vec<&str> = shown.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["values.rounds", "values.cell"]);
    assert_eq!(shown[0].value, "10");

    set_script_value(&decls, &mut values, "rounds", "25").unwrap();
    set_script_value(&decls, &mut values, "cell", "L1").unwrap();
    assert_eq!(values["rounds"], ParamValue::Int(25));
    assert_eq!(values["cell"], ParamValue::Text("L1".into()));
    assert_eq!(script_parameters(&decls, &values)[0].value, "25");

    set_script_value(&decls, &mut values, "rounds", "10").unwrap();
    assert!(
        !values.contains_key("rounds"),
        "back at the default: not stored"
    );
    assert!(set_script_value(&decls, &mut values, "rounds", "many").is_err());
    assert!(set_script_value(&decls, &mut values, "nothing", "1").is_err());
}

#[test]
fn a_choice_param_is_a_dropdown_of_its_options() {
    use crate::algos::script::script_params::{script_parameters, set_script_value};
    use evanalyzer_cfg::settings::parameter_def::ParamType;
    let decls = declared_script_params(
        "import evanalyzer as eva\nm = eva.param_choice('Otsu', ['Otsu', 'Li'])",
    )
    .unwrap();
    let shown = script_parameters(&decls, &BTreeMap::new());
    assert_eq!(shown[0].param_type, ParamType::Dropdown);
    assert_eq!(shown[0].options, ["Otsu", "Li"]);
    let mut values = BTreeMap::new();
    set_script_value(&decls, &mut values, "m", "Li").unwrap();
    assert_eq!(values["m"], ParamValue::Text("Li".into()));
    assert!(set_script_value(&decls, &mut values, "m", "Huang").is_err());
    let check = "import evanalyzer as eva\nm = eva.param_choice('Otsu', ['Otsu', 'Li'])\nif m != 'Li':\n    raise ValueError(m)\n";
    run_with(check, vec![param("m", ParamValue::Text("Li".into()))]).unwrap();
    let err = run_with(check, vec![param("m", ParamValue::Text("Huang".into()))])
        .unwrap_err()
        .to_string();
    assert!(err.contains("not one of"), "{err}");
}

#[test]
fn a_class_param_is_a_number_or_a_modules_class_and_may_be_used_by_commands() {
    let check = |expected: &str| {
        format!(
            "import evanalyzer as eva\ncell = eva.param_class(4)\nif cell != {expected}:\n    raise ValueError(f'got {{cell}}')\n"
        )
    };
    run_with(&check("4"), vec![]).unwrap();
    run_with(
        &check("'L1'"),
        vec![param("cell", ParamValue::Text("L1".into()))],
    )
    .unwrap();
    run("import evanalyzer as eva\nseg = eva.param_class(4)\neva.threshold(thresholds=[{'segmentation_class': seg}])\n")
        .expect("a class param counts as declared");
}

#[test]
fn a_modules_own_class_from_a_param_reaches_a_command() {
    run_with(
        "import evanalyzer as eva\ncell = eva.param_class(1)\neva.extract_objects(class_mapping=[{'object_class': cell}])\n",
        vec![param("cell", ParamValue::Text("L1".into()))],
    )
    .expect("\"L1\" is a class a command takes");
}

#[test]
fn a_value_of_another_type_than_the_script_says_is_refused() {
    let err = run_with(
        "import evanalyzer as eva\nn = eva.param(1)",
        vec![param("n", ParamValue::Text("x".into()))],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("is no number"), "{err}");
}

#[test]
fn hello_world_runs() {
    run("print('Hello world')").expect("hello world must run");
    run(&script("").source.clone()).expect("an empty script");
    let default =
        evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings::default().source;
    assert!(default.contains("import evanalyzer"), "{default}");
    run(&default).expect("the default script runs");
    assert_eq!(
        script_works(&ScriptSettings::default(), &[]).len(),
        1,
        "and does something"
    );
}

#[test]
fn syntax_error_reports_the_line() {
    let err = run("a = 1\nb = = 2\n").unwrap_err().to_string();
    assert!(err.contains("line 2"), "{err}");
    let found = script_problems("a = 1\nb = = 2\n");
    assert_eq!(found[0].line, 2);
    assert!(!found[0].message.is_empty());
    assert!(script_problems("a = 1\n").is_empty());
}

#[test]
fn the_editor_gets_every_problem_with_its_place() {
    assert!(script_problems("import evanalyzer as eva\nimg = eva.image()\n").is_empty());
    // Names first: the params and commands are checked once they resolve.
    let src = "a = nope\nb = nada\n";
    let found = script_problems(src);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        (found[0].line, &src[found[0].start..found[0].end]),
        (1, "nope")
    );
    assert_eq!(
        (found[1].line, &src[found[1].start..found[1].end]),
        (2, "nada")
    );
    let src = "import evanalyzer as eva\nn = eva.param(1 + 1)\nimg = eva.gaussian_blur(kernel_size='big')\n";
    let found = script_problems(src);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].line, 2);
    assert!(
        found[0].message.contains("plain value"),
        "{}",
        found[0].message
    );
    assert_eq!(found[1].line, 3);
    assert!(
        found[1].message.contains("kernel_size"),
        "{}",
        found[1].message
    );
    assert!(&src[found[1].start..found[1].end].contains("kernel_size"));
    assert!(found.iter().all(|p| !p.unsupported));
    let found = script_problems("async def f():\n    pass\n");
    assert!(found.iter().any(|p| p.unsupported), "{found:?}");
}

#[test]
fn the_editor_lists_the_module_functions_by_category() {
    let all = script_functions();
    let blur = all.iter().find(|f| f.name == "gaussian_blur").unwrap();
    assert_eq!(blur.command_key, Some("gaussian_blur"));
    assert_eq!(blur.category, "Commands");
    assert!(!blur.group.is_empty() && !blur.summary.is_empty());
    assert!(
        blur.signature
            .starts_with("gaussian_blur(img=None, *, kernel_size="),
        "{}",
        blur.signature
    );
    assert!(
        blur.params
            .iter()
            .any(|(p, _)| p.starts_with("kernel_size="))
    );
    // Every command, those on the whole image and all images too.
    for key in PipelineCommand::KEYS.iter().filter(|k| **k != "script") {
        assert!(
            all.iter().any(|f| f.command_key == Some(*key)),
            "{key} is missing"
        );
    }
    let image = all.iter().find(|f| f.name == "image").unwrap();
    assert_eq!(
        (image.category.as_str(), image.command_key),
        ("Images", None)
    );
    assert!(!image.summary.is_empty());
    for category in ["Images", "Modules", "Step settings"] {
        assert!(all.iter().any(|f| f.category == category), "{category}");
    }
}

#[test]
fn runtime_error_fails_the_step() {
    let err = run("raise ValueError('boom')").unwrap_err().to_string();
    assert!(err.contains("boom") && err.contains("line 1"), "{err}");
}

/// A script can't read files: only the `evanalyzer` module (and the
/// built-in subset) can be imported (a shared pipeline's script stays
/// inside its own text).
#[test]
fn import_reads_no_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("other.py"), "raise ValueError('read')").unwrap();
    let err = run("import other").expect_err("import refused").to_string();
    assert!(!err.contains("read"), "the file was loaded: {err}");
    assert!(err.contains("other"), "{err}");
}

#[test]
fn endless_loop_is_stopped_by_the_operation_limit() {
    let err = run("while True:\n    pass\n").unwrap_err();
    assert!(!matches!(err, InternalErrors::Cancelled), "{err:?}");
}

#[test]
fn command_errors_report_the_script_line() {
    let err = run("import evanalyzer as eva\na = 1\neva.gaussian_blur(kernel_sise=3)")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("kernel_sise") && err.contains("kernel_size"),
        "{err}"
    );
    assert!(err.contains("line 3"), "{err}");
    // A value only known at run time: checked when the command runs.
    let err = run("import evanalyzer as eva\nk = 99\n\neva.gaussian_blur(kernel_size=k)")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("outside the allowed range") && err.contains("line 4"),
        "{err}"
    );
}

/// What is written wrong is found without running the script: also behind a
/// condition, and all of it at once.
#[test]
fn the_check_finds_bad_commands_the_run_would_not_get_to() {
    let problems = script_problems(
        "import evanalyzer as eva\nif 1 > 2:\n    eva.gaussian_blur(kernel_size=99)\neva.rolling_ball(nothing=3)\n",
    );
    assert!(problems.iter().any(|p| p.line == 4), "{problems:?}");
    let problems = script_problems(
        "import evanalyzer as eva\nif 1 > 2:\n    eva.gaussian_blur(kernel_size=99)\neva.gaussian_blur(sigma='x')\n",
    );
    let lines: Vec<usize> = problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [3, 4], "{problems:?}");
}

#[test]
fn cites_itself_and_the_commands_it_runs() {
    let keys: Vec<&str> = script("import evanalyzer as eva\neva.edge_detection_sobel()")
        .cite()
        .iter()
        .map(|c| c.cite_key)
        .collect();
    assert!(keys.contains(&"danmayr2026"), "{keys:?}");
    assert!(keys.contains(&"sobel1968isotropic"), "{keys:?}");
    // A command called twice is cited once.
    let twice =
        script("import evanalyzer as eva\neva.edge_detection_sobel()\neva.edge_detection_sobel()")
            .cite();
    assert_eq!(twice.len(), keys.len());
}

#[test]
fn compiled_scripts_are_reused() {
    let source = "reused_marker = 1";
    run(source).unwrap();
    let first = COMPILED.with_borrow(|c| c.get(source).cloned()).unwrap();
    run(source).unwrap();
    let second = COMPILED.with_borrow(|c| c.get(source).cloned()).unwrap();
    assert!(Rc::ptr_eq(&first, &second));
}

/// `print` writes a log entry, never to stdout; a script runs as
/// `__script__`, so an exported file's run block is skipped.
#[test]
fn print_goes_to_the_log_and_the_run_block_is_skipped() {
    run("print('to the log')\nif __name__ == '__main__':\n    raise ValueError('ran the run block')\n").unwrap();
}

fn settings(source: &str) -> evanalyzer_cfg::settings::pipeline_command::PipelineCommand {
    evanalyzer_cfg::settings::pipeline_command::PipelineCommand::Script(
        evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings {
            source: format!("import evanalyzer as eva\n{source}"),
            values: Default::default(),
        },
    )
}

fn classes(source: &str) -> Vec<u32> {
    let mut ids: Vec<u32> = crate::command_classes(&settings(source))
        .iter()
        .filter_map(|c| c.to_u32())
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn the_classes_are_read_from_the_code() {
    assert!(classes("eva.gaussian_blur(kernel_size=3)").is_empty());
    let map = |class: &str| {
        format!(
            "eva.extract_objects(class_mapping=[{{'segmentation_class': 0, 'object_class': {class}}}])\n"
        )
    };
    assert_eq!(classes(&map("3")), [3]);
    assert_eq!(classes(&format!("NUCLEI = 5\n{}", map("NUCLEI"))), [5]);
    assert_eq!(
        classes(&format!("cells = eva.param_class(7)\n{}", map("cells"))),
        [7]
    );
    // Two calls, each class once.
    assert_eq!(classes(&format!("{0}{0}{1}", map("3"), map("4"))), [3, 4]);
    // Another computed setting hides no class.
    assert_eq!(
        classes(
            "for k in (3, 5):\n    eva.gaussian_blur(kernel_size=k)\neva.threshold(thresholds=[{'segmentation_class': 4}])"
        ),
        [4]
    );
}

#[test]
fn a_class_params_value_in_the_step_counts_not_its_default() {
    let mut command = settings(
        "cells = eva.param_class(7)\neva.extract_objects(class_mapping=[{'object_class': cells}])",
    );
    crate::apply_command_param(&mut command, "values.cells", "2");
    assert_eq!(crate::command_classes(&command), [ObjectClass::Global(2)]);
    crate::apply_command_param(&mut command, "values.cells", "L1");
    assert!(crate::command_classes(&command).is_empty());
    assert_eq!(
        crate::command_local_classes(&command),
        [ObjectClass::from_text("L1").unwrap()]
    );
}

#[test]
fn a_computed_class_counts_like_a_written_one() {
    assert_eq!(
        classes("for c in (1, 2):\n    eva.threshold(thresholds=[{'segmentation_class': c + 1}])"),
        [2, 3]
    );
    assert_eq!(
        classes("more = {'thresholds': [{'segmentation_class': 4}]}\neva.threshold(**more)"),
        [4]
    );
}

#[test]
fn a_text_given_as_the_image_is_marked() {
    let source = "import evanalyzer as eva\neva.blur(img=\"None\", kernel_size=3)\n";
    let problems = crate::script_problems(source);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].message.contains("not a text"), "{problems:?}");
    assert!(crate::script_problems("import evanalyzer as eva\neva.blur(img=None)\n").is_empty());
    assert_eq!(
        crate::script_problems("import evanalyzer as eva\neva.blur(5)\n").len(),
        1
    );
}

/// A job replaces a Script step by the commands it records: run on an
/// image itself, it reports that it wasn't replaced.
#[test]
fn a_script_step_left_in_a_pipeline_refuses_to_run() {
    use crate::image::{Image, ImageSize};
    use crate::pipeline::pipeline_cache::GlobalPipelineCache;
    use crate::pipeline::pipeline_context::PipelineContext;
    let mut ctx = PipelineContext::new_from_image_test(
        Image::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap(),
    )
    .unwrap();
    let err = script("print('hi')")
        .execute(&mut ctx, &mut GlobalPipelineCache::default())
        .unwrap_err();
    match err {
        InternalErrors::Internal(m) => assert!(m.contains("not replaced"), "{m}"),
        other => panic!("expected an internal error, got {other}"),
    }
    assert_eq!(script("").name(), "Script");
}

#[test]
fn more_wrong_param_declarations_are_explained() {
    let error = |source: &str| {
        declared_script_params(&format!("import evanalyzer as eva\n{source}")).unwrap_err()
    };
    let e = error("a = [1]\nn = eva.param(*a)");
    assert!(e.contains("no `*` or `**`"), "{e}");
    let e = error("n = eva.param()");
    assert!(e.contains("line 2") && e.contains("default"), "{e}");
    let e = error("n = eva.param(1, name=3)");
    assert!(e.contains("`name` must be a text"), "{e}");
    let e = error("n = eva.param_choice('a', 'a')");
    assert!(e.contains("options must be a list of texts"), "{e}");
    let e = error("n = eva.param_choice('a', ['a', 1])");
    assert!(e.contains("options must be a list of texts"), "{e}");
    let e = error("n = eva.param_choice(1, ['a'])");
    assert!(e.contains("needs a text default"), "{e}");
    let e = error("n = eva.param_class('x')");
    assert!(e.contains("whole-number default (-1: none)"), "{e}");
    let e = error("n = eva.param_channel(1.5)");
    assert!(
        e.contains("channel param needs a whole-number default"),
        "{e}"
    );
}

/// A stored value of another type than the param's is refused, naming the
/// param's type; fitting ones convert (a whole number is a decimal too).
#[test]
fn stored_values_convert_only_to_their_params_type() {
    use crate::algos::script::script_params::from_param_value;
    assert_eq!(
        from_param_value(ParamKind::Decimal, &ParamValue::Int(2)),
        Ok(ScriptValue::Decimal(2.0))
    );
    assert_eq!(
        from_param_value(ParamKind::Class, &ParamValue::Int(-1)),
        Ok(ScriptValue::Class(ObjectClass::Unset))
    );
    assert_eq!(
        from_param_value(ParamKind::Channel, &ParamValue::Int(3)),
        Ok(ScriptValue::Channel(ImageChannelIdx(3)))
    );
    for (kind, value, name) in [
        (ParamKind::Text, ParamValue::Int(1), "text"),
        (ParamKind::Choice, ParamValue::Bool(true), "choice"),
        (ParamKind::Bool, ParamValue::Int(1), "bool"),
        (ParamKind::Decimal, ParamValue::Text("x".into()), "decimal"),
        (ParamKind::Channel, ParamValue::Int(-2), "channel"),
        (
            ParamKind::Class,
            ParamValue::Text("no class".into()),
            "class",
        ),
        (ParamKind::Number, ParamValue::Float(1.5), "number"),
    ] {
        let err = from_param_value(kind, &value).unwrap_err();
        assert!(err.ends_with(&format!("is no {name}")), "{err}");
    }
}

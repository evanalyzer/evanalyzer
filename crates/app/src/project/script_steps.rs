//! # script_steps
//!
//! Steps ↔ script on a pipeline (R20, canvas B): "Copy as Python" of a
//! whole pipeline, "Convert to Script step" of a run of steps and
//! "Convert to steps" of a Script step - each one change of the project
//! (one undo step). The text rules are `evanalyzer_core::script_convert`'s.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::ops::RangeInclusive;

use evanalyzer_cfg::core_types::{PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSection, PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::script_convert::{
    PyBlock, PythonText, blocks_to_python, not_in_script, python_to_blocks, used_classes,
};

use crate::project::sections;

/// One command as the code of a script (`eva.key(...)`, every setting), and
/// a setting's value as a Python literal - for the script editor's Insert.
pub use evanalyzer_core::script_convert::{command_call, literal};

/// How deep modules inside modules are written out.
const MAX_MODULE_DEPTH: usize = 8;

/// Pipeline `pipeline_id` as Python, every step written out: sections,
/// notes, steps that are off, modules as their steps. `None`: no such
/// pipeline.
pub fn pipeline_python(project: &ProjectSettings, pipeline_id: PipelineId) -> Option<PythonText> {
    let pipeline = project.pipelines.iter().find(|p| p.id == pipeline_id)?;
    let places = sections::step_sections(pipeline);
    let mut blocks = Vec::new();
    let mut warnings = Vec::new();
    let mut in_section = false;
    for (step, place) in pipeline.steps.iter().zip(&places) {
        match place {
            Some(place) if place.first => {
                let section = &pipeline.sections[place.section];
                blocks.push(PyBlock::Section {
                    title: section.title.clone(),
                    note: section.note.clone(),
                });
                in_section = true;
            }
            Some(_) => {}
            None if in_section => {
                blocks.push(PyBlock::SectionEnd);
                in_section = false;
            }
            None => {}
        }
        step_blocks(project, step, step.enabled, 0, &mut blocks, &mut warnings);
    }
    let mut out = blocks_to_python(&blocks);
    out.warnings.splice(0..0, warnings);
    Some(out)
}

/// `step` as blocks: a command, or a module's steps under its name.
fn step_blocks(
    project: &ProjectSettings,
    step: &PipelineStepSettings,
    enabled: bool,
    depth: usize,
    blocks: &mut Vec<PyBlock>,
    warnings: &mut Vec<String>,
) {
    match &step.content {
        StepContent::Command(command) => blocks.push(PyBlock::Step {
            command: command.clone(),
            enabled,
            note: step.note.clone(),
        }),
        StepContent::Module(instance) => {
            let name = project
                .modules
                .iter()
                .find(|m| m.key == instance.key)
                .map_or(instance.key.as_str(), |m| m.meta.name.as_str());
            let inner = if depth < MAX_MODULE_DEPTH {
                evanalyzer_core::module_steps_with_values(instance, &project.modules)
            } else {
                Err(evanalyzer_cfg::core_types::InternalErrors::InvalidArgument(
                    "modules nested too deep".into(),
                ))
            };
            let mut header = format!("Module \"{name}\"");
            if !step.note.is_empty() {
                header.push('\n');
                header.push_str(&step.note);
            }
            match inner {
                Ok(steps) => {
                    blocks.push(PyBlock::Comment(header));
                    for inner in &steps {
                        step_blocks(
                            project,
                            inner,
                            enabled && inner.enabled,
                            depth + 1,
                            blocks,
                            warnings,
                        );
                    }
                }
                Err(e) => {
                    blocks.push(PyBlock::Comment(format!("{header}\n(its steps: {e})")));
                    warnings.push(format!("module \"{name}\": {e}"));
                }
            }
        }
    }
}

/// The steps "Convert to Script step" takes from the step at `index`: to
/// the end of its section, or - outside sections - to the next section or
/// the pipeline's end.
pub fn convert_range(pipeline: &PipelineSettings, index: usize) -> Option<RangeInclusive<usize>> {
    if index >= pipeline.steps.len() {
        return None;
    }
    let own = sections::section_at(pipeline, index);
    let mut end = index;
    while end + 1 < pipeline.steps.len() && sections::section_at(pipeline, end + 1) == own {
        end += 1;
    }
    Some(index..=end)
}

/// Why steps `range` of `pipeline` can't become one Script step; `None`:
/// they can.
pub fn script_step_problem(
    pipeline: &PipelineSettings,
    range: &RangeInclusive<usize>,
) -> Option<String> {
    let steps = pipeline.steps.get(range.clone())?;
    for (i, step) in steps.iter().enumerate() {
        let at = range.start() + i + 1;
        match &step.content {
            StepContent::Module(_) => {
                return Some(format!(
                    "step {at} is a module - expand it first (its ⋯ › Expand)"
                ));
            }
            StepContent::Command(command) => {
                if let Some(why) = not_in_script(command) {
                    return Some(format!("step {at} ({}): {why}", command.key()));
                }
            }
        }
    }
    None
}

/// Turns steps `range` of pipeline `pipeline_id` into one Script step in
/// their place (in their section): the code every setting written out,
/// the step's classes those its commands use. Returns the new step's
/// index.
///
/// # Errors
/// No such pipeline or steps, or [`script_step_problem`].
pub fn convert_to_script_step(
    project: &mut ProjectSettings,
    pipeline_id: PipelineId,
    range: RangeInclusive<usize>,
) -> Result<usize, String> {
    let pipeline = project
        .pipelines
        .iter()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    if pipeline
        .steps
        .get(range.clone())
        .is_none_or(<[_]>::is_empty)
    {
        return Err("no such steps".into());
    }
    if let Some(problem) = script_step_problem(pipeline, &range) {
        return Err(problem);
    }
    let taken = &pipeline.steps[range.clone()];
    let blocks: Vec<PyBlock> = taken
        .iter()
        .filter_map(|s| match &s.content {
            StepContent::Command(c) => Some(PyBlock::Step {
                command: c.clone(),
                enabled: s.enabled,
                note: s.note.clone(),
            }),
            StepContent::Module(_) => None,
        })
        .collect();
    let code = blocks_to_python(&blocks);
    let mut classes = used_classes(taken.iter().filter_map(PipelineStepSettings::command));
    for step in taken {
        if let Some(PipelineCommand::Script(s)) = step.command() {
            for class in &s.classes {
                if !classes.contains(class) {
                    classes.push(*class);
                }
            }
        }
    }
    let section = sections::section_at(pipeline, *range.start());
    let new_step = PipelineStepSettings {
        id: StepId::UNASSIGNED,
        enabled: true,
        content: StepContent::Command(PipelineCommand::Script(ScriptSettings {
            classes,
            source: code.text,
            values: Default::default(),
        })),
        note: String::new(),
    };
    let pipeline = project
        .pipelines
        .iter_mut()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    let at = *range.start();
    pipeline.steps.splice(range, [new_step]);
    crate::project::utils::assign_step_ids(&mut pipeline.steps);
    if let Some(n) = section {
        let id = pipeline.steps[at].id;
        pipeline.sections[n].steps.push(id);
    }
    sections::tidy(pipeline);
    Ok(at)
}

/// Why the Script step `command` can't become steps (shown under the
/// greyed menu item); `None`: it can, or it is no Script step.
pub fn script_to_steps_problem(command: &PipelineCommand) -> Option<String> {
    let PipelineCommand::Script(settings) = command else {
        return None;
    };
    match python_to_blocks(&settings.source) {
        Err(problem) => Some(problem.to_string()),
        Ok(blocks) if !blocks.iter().any(|b| matches!(b, PyBlock::Step { .. })) => {
            Some("the script runs no command".into())
        }
        Ok(_) => None,
    }
}

/// Replaces the Script step at `index` of pipeline `pipeline_id` by the
/// steps its code calls - with their notes and, outside a section, the
/// sections its comments mark; inside one, they stay in it. Returns how
/// many steps it became.
///
/// # Errors
/// No such pipeline or Script step, or [`script_to_steps_problem`].
pub fn convert_script_to_steps(
    project: &mut ProjectSettings,
    pipeline_id: PipelineId,
    index: usize,
) -> Result<usize, String> {
    let pipeline = project
        .pipelines
        .iter_mut()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    let script = pipeline.steps.get(index).ok_or("no such step")?.clone();
    let Some(PipelineCommand::Script(settings)) = script.command() else {
        return Err("the step is no Script step".into());
    };
    let blocks = python_to_blocks(&settings.source).map_err(|p| p.to_string())?;
    let own_section = sections::section_at(pipeline, index);

    let mut steps = Vec::new();
    // Sections the code marks: title, note and their steps' positions.
    let mut marked: Vec<(String, String, Vec<usize>)> = Vec::new();
    let mut open = false;
    for block in blocks {
        match block {
            PyBlock::Section { title, note } => {
                marked.push((title, note, Vec::new()));
                open = true;
            }
            PyBlock::SectionEnd => open = false,
            PyBlock::Comment(_) => {}
            PyBlock::Step {
                command,
                enabled,
                note,
            } => {
                if open && let Some(last) = marked.last_mut() {
                    last.2.push(steps.len());
                }
                steps.push(PipelineStepSettings {
                    id: StepId::UNASSIGNED,
                    enabled: enabled && script.enabled,
                    content: StepContent::Command(command),
                    note,
                });
            }
        }
    }
    if steps.is_empty() {
        return Err("the script runs no command".into());
    }
    // The Script step's own note goes to the first step.
    if !script.note.is_empty() {
        let first = &mut steps[0].note;
        *first = if first.is_empty() {
            script.note.clone()
        } else {
            format!("{}\n{first}", script.note)
        };
    }
    let count = steps.len();
    pipeline.steps.splice(index..=index, steps);
    crate::project::utils::assign_step_ids(&mut pipeline.steps);
    let ids: Vec<StepId> = pipeline.steps[index..index + count]
        .iter()
        .map(|s| s.id)
        .collect();
    match own_section {
        Some(n) => pipeline.sections[n].steps.extend(ids.iter().copied()),
        None => {
            for (title, note, at) in marked {
                if at.is_empty() {
                    continue;
                }
                pipeline.sections.push(PipelineSection {
                    title,
                    note,
                    steps: at.iter().map(|i| ids[*i]).collect(),
                });
            }
        }
    }
    sections::tidy(pipeline);
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::core_types::{ImageAddress, ObjectClass};
    use evanalyzer_cfg::settings::modules::ModuleInstance;

    fn command(key: &str, settings: &[(&str, &str)]) -> PipelineCommand {
        let mut c = PipelineCommand::default_for_key(key).unwrap();
        for (name, value) in settings {
            c.apply_param_change(name, value);
        }
        c
    }

    fn step(id: u32, command: PipelineCommand) -> PipelineStepSettings {
        PipelineStepSettings {
            id: StepId(id),
            enabled: true,
            content: StepContent::Command(command),
            note: String::new(),
        }
    }

    /// Rolling ball, [Find nuclei: blur (noted), fill holes (off)], connected components.
    fn project() -> ProjectSettings {
        let mut blur = step(2, command("gaussian_blur", &[("kernel_size", "7")]));
        blur.note = "Tuned on image 2".into();
        let mut fill = step(3, command("fill_holes", &[]));
        fill.enabled = false;
        let mut project = ProjectSettings::default();
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "Nuclei".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![
                step(1, command("rolling_ball", &[])),
                blur,
                fill,
                step(4, command("connected_components", &[])),
            ],
            sections: vec![PipelineSection {
                title: "Find nuclei".into(),
                note: String::new(),
                steps: vec![StepId(2), StepId(3)],
            }],
        });
        project
    }

    fn pipeline(project: &ProjectSettings) -> &PipelineSettings {
        &project.pipelines[0]
    }

    fn json(c: Option<&PipelineCommand>) -> serde_json::Value {
        serde_json::to_value(c.unwrap()).unwrap()
    }

    #[test]
    fn a_pipeline_is_copied_with_sections_notes_and_steps_that_are_off() {
        let out = pipeline_python(&project(), PipelineId(1)).unwrap();
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        let t = &out.text;
        let order = [
            "import evanalyzer as eva\n",
            "\neva.rolling_ball(\n",
            "\n# --- Find nuclei ---\n",
            "\n# Tuned on image 2\neva.gaussian_blur(\n    kernel_size=7,\n",
            "\n# off: eva.fill_holes(",
            "\n# ---\n",
            "\neva.connected_components(",
        ];
        let mut from = 0;
        for part in order {
            let at = t[from..]
                .find(part)
                .unwrap_or_else(|| panic!("{part:?} after {from}:\n{t}"));
            from += at + part.len();
        }
        assert!(pipeline_python(&project(), PipelineId(9)).is_none());
    }

    #[test]
    fn a_module_is_written_as_its_steps_or_a_comment_why_not() {
        let mut p = project();
        p.pipelines[0].steps.push(PipelineStepSettings {
            id: StepId(5),
            enabled: true,
            content: StepContent::Module(ModuleInstance {
                key: "missing".into(),
                values: Default::default(),
            }),
            note: String::new(),
        });
        let out = pipeline_python(&p, PipelineId(1)).unwrap();
        assert!(
            out.text.contains("# Module \"missing\"\n# (its steps: "),
            "{}",
            out.text
        );
        assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
        // Not into a Script step.
        let range = convert_range(pipeline(&p), 4).unwrap();
        assert!(
            script_step_problem(pipeline(&p), &range)
                .unwrap()
                .contains("expand it first")
        );
    }

    #[test]
    fn the_range_ends_with_the_section_or_before_the_next() {
        let p = project();
        assert_eq!(convert_range(pipeline(&p), 1), Some(1..=2));
        assert_eq!(convert_range(pipeline(&p), 2), Some(2..=2));
        assert_eq!(convert_range(pipeline(&p), 0), Some(0..=0));
        assert_eq!(convert_range(pipeline(&p), 3), Some(3..=3));
        assert_eq!(convert_range(pipeline(&p), 4), None);
    }

    #[test]
    fn a_section_becomes_one_script_step_and_comes_back() {
        let mut p = project();
        let before = pipeline(&p).clone();
        let at = convert_to_script_step(&mut p, PipelineId(1), 1..=2).unwrap();
        assert_eq!(at, 1);
        let pl = pipeline(&p);
        assert_eq!(pl.steps.len(), 3);
        let Some(PipelineCommand::Script(s)) = pl.steps[1].command() else {
            panic!("{:?}", pl.steps[1]);
        };
        assert!(s.source.contains("# off: eva.fill_holes("), "{}", s.source);
        assert!(
            evanalyzer_core::script_problems(&s.source).is_empty(),
            "{}",
            s.source
        );
        // Still the section's.
        assert_eq!(pl.sections.len(), 1);
        assert_eq!(pl.sections[0].steps, vec![pl.steps[1].id]);
        assert!(script_to_steps_problem(pl.steps[1].command().unwrap()).is_none());

        let count = convert_script_to_steps(&mut p, PipelineId(1), 1).unwrap();
        assert_eq!(count, 2);
        let pl = pipeline(&p);
        assert_eq!(pl.steps.len(), 4);
        for (a, b) in pl.steps.iter().zip(&before.steps) {
            assert_eq!(json(a.command()), json(b.command()));
            assert_eq!((a.enabled, &a.note), (b.enabled, &b.note));
        }
        assert_eq!(pl.sections.len(), 1);
        assert_eq!(pl.sections[0].steps, vec![pl.steps[1].id, pl.steps[2].id]);
    }

    #[test]
    fn sections_in_the_code_become_sections_outside_one() {
        let mut p = project();
        let source = pipeline_python(&p, PipelineId(1)).unwrap().text;
        let pl = &mut p.pipelines[0];
        pl.sections.clear();
        pl.steps = vec![step(
            1,
            PipelineCommand::Script(ScriptSettings {
                classes: vec![],
                source,
                values: Default::default(),
            }),
        )];
        pl.steps[0].note = "From the old project".into();
        assert_eq!(convert_script_to_steps(&mut p, PipelineId(1), 0), Ok(4));
        let pl = pipeline(&p);
        assert_eq!(pl.steps[0].note, "From the old project");
        assert_eq!(pl.sections.len(), 1);
        assert_eq!(pl.sections[0].title, "Find nuclei");
        assert_eq!(pl.sections[0].steps, vec![pl.steps[1].id, pl.steps[2].id]);
        let ids: Vec<u32> = pl.steps.iter().map(|s| s.id.0).collect();
        let mut unique = ids.clone();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "{ids:?}");
    }

    #[test]
    fn what_cannot_be_converted_says_why() {
        let mut p = project();
        p.pipelines[0]
            .steps
            .push(step(5, command("voronoi", &[("output_class", "3")])));
        let range = convert_range(pipeline(&p), 4).unwrap();
        let why = convert_to_script_step(&mut p, PipelineId(1), range).unwrap_err();
        assert!(why.starts_with("step 5 (voronoi): "), "{why}");
        assert_eq!(pipeline(&p).steps.len(), 5, "nothing changed");

        let logic = PipelineCommand::Script(ScriptSettings {
            classes: vec![],
            source: "import evanalyzer as eva\nfor _ in range(2):\n    eva.fill_holes()\n".into(),
            values: Default::default(),
        });
        let why = script_to_steps_problem(&logic).unwrap();
        assert!(why.starts_with("line 2: "), "{why}");
        let empty = PipelineCommand::Script(ScriptSettings {
            classes: vec![],
            source: "import evanalyzer as eva\n".into(),
            values: Default::default(),
        });
        assert_eq!(
            script_to_steps_problem(&empty).as_deref(),
            Some("the script runs no command")
        );
        assert!(script_to_steps_problem(&command("fill_holes", &[])).is_none());
    }

    #[test]
    fn the_script_step_gets_the_classes_its_commands_use() {
        let mut p = project();
        let mut extract = command("extract_objects", &[]);
        extract.add_group_item("class_mapping");
        extract.apply_param_change("class_mapping.0.object_class", "3");
        p.pipelines[0].steps.push(step(5, extract));
        let at = convert_to_script_step(&mut p, PipelineId(1), 3..=4).unwrap();
        let Some(PipelineCommand::Script(s)) = pipeline(&p).steps[at].command() else {
            panic!()
        };
        assert_eq!(s.classes, vec![ObjectClass::Global(3)]);
        assert!(
            s.source
                .contains("class_mapping=[{\"segmentation_class\": 0, \"object_class\": 3}]"),
            "{}",
            s.source
        );
    }
}

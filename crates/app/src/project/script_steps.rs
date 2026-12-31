//! # script_steps
//!
//! Steps ↔ script on a pipeline: "Copy as Python" of a
//! whole pipeline, "Convert pipeline to script", "Convert to Script step" of a section and
//! "Convert to steps" of a Script step - each one change of the project
//! (one undo step). The text rules are `evanalyzer_core::script_convert`'s.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use evanalyzer_cfg::core_types::{MemoryId, PipelineId, StepId};
use evanalyzer_cfg::settings::modules::ModuleDefinition;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSection, PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::script_convert::{
    PyBlock, PythonText, ScriptSteps, blocks_to_python, module_call, script_to_blocks,
};
use evanalyzer_core::{ScopeCounter, expand_step, pipeline_memory_slots};

use crate::project::sections;

/// One command as the code of a script (`eva.key(...)`, every setting), and
/// a setting's value as a Python literal - for the script editor's Insert.
pub use evanalyzer_core::script_convert::{command_call, literal};

/// Pipeline `pipeline_id` as Python, every step written out: sections,
/// notes, steps that are off, modules as `eva.use_module(...)`. `None`: no
/// such pipeline.
pub fn pipeline_python(project: &ProjectSettings, pipeline_id: PipelineId) -> Option<PythonText> {
    let pipeline = project.pipelines.iter().find(|p| p.id == pipeline_id)?;
    let places = sections::step_sections(pipeline);
    let mut blocks = Vec::new();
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
        blocks.push(step_block(step));
    }
    Some(blocks_to_python(&blocks, &project.modules))
}

/// `steps` as Python, without sections - e.g. a module's.
pub(crate) fn steps_python(
    steps: &[PipelineStepSettings],
    modules: &[ModuleDefinition],
) -> PythonText {
    let blocks: Vec<PyBlock> = steps.iter().map(step_block).collect();
    blocks_to_python(&blocks, modules)
}

/// `step` as a piece of a script.
fn step_block(step: &PipelineStepSettings) -> PyBlock {
    match &step.content {
        StepContent::Command(command) => PyBlock::Step {
            command: command.clone(),
            enabled: step.enabled,
            note: step.note.clone(),
        },
        StepContent::Module(instance) => PyBlock::Module {
            instance: instance.clone(),
            enabled: step.enabled,
            note: step.note.clone(),
        },
    }
}

/// Turns all of pipeline `pipeline_id` into one Script step - the code of
/// [`pipeline_python`], its sections as comments ("Convert to steps" makes
/// them sections again).
///
/// # Errors
/// No such pipeline, one without steps or that is a script already, or a
/// module or script in it that can't be used.
pub fn convert_pipeline_to_script(
    project: &mut ProjectSettings,
    pipeline_id: PipelineId,
) -> Result<(), String> {
    let pipeline = project
        .pipelines
        .iter()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    if !can_convert_pipeline(pipeline) {
        return Err("the pipeline has no steps, or is a script already".into());
    }
    let code = pipeline_python(project, pipeline_id).ok_or("no such pipeline")?;
    if let Some(problem) = code.warnings.first() {
        return Err(problem.clone());
    }
    let pipeline = project
        .pipelines
        .iter_mut()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    pipeline.sections.clear();
    pipeline.steps = vec![script_step(code.text)];
    crate::project::utils::assign_step_ids(&mut pipeline.steps);
    Ok(())
}

/// Whether "Convert pipeline to script" has something to do: steps that
/// aren't just one Script step.
pub fn can_convert_pipeline(pipeline: &PipelineSettings) -> bool {
    match pipeline.steps.as_slice() {
        [] => false,
        [only] => !matches!(only.command(), Some(PipelineCommand::Script(_))),
        _ => true,
    }
}

/// A new Script step with `source`.
fn script_step(source: String) -> PipelineStepSettings {
    PipelineStepSettings {
        id: StepId::UNASSIGNED,
        enabled: true,
        content: StepContent::Command(PipelineCommand::Script(ScriptSettings {
            source,
            values: Default::default(),
        })),
        note: String::new(),
    }
}

/// Turns steps `range` of pipeline `pipeline_id` into one Script step in
/// their place (in their section): the code every setting written out.
/// Returns the new step's index.
///
/// # Errors
/// No such pipeline or steps, or a module that can't be used.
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
    let taken = &pipeline.steps[range.clone()];
    for (i, step) in taken.iter().enumerate() {
        if let StepContent::Module(instance) = &step.content {
            module_call(instance, &project.modules)
                .map_err(|e| format!("step {}: {e}", range.start() + i + 1))?;
        }
    }
    let blocks: Vec<PyBlock> = taken.iter().map(step_block).collect();
    let code = blocks_to_python(&blocks, &project.modules);
    let section = sections::section_at(pipeline, *range.start());
    let new_step = script_step(code.text);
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

/// What "Convert to steps" makes of a Script step - for the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptConversion {
    /// The steps as they are written, with sections and notes.
    AsWritten,
    /// The steps the script runs: its loops, params and comments are gone.
    Recorded,
}

/// How the Script step `command` becomes steps; `None`: it is no Script
/// step. `modules`: the project's.
///
/// # Errors
/// Why it can't (shown under the greyed menu item): the script has a
/// problem or runs no command.
pub fn script_conversion(
    command: &PipelineCommand,
    modules: &[ModuleDefinition],
) -> Option<Result<ScriptConversion, String>> {
    let PipelineCommand::Script(settings) = command else {
        return None;
    };
    let steps = script_to_blocks(settings, modules, || MemoryId::PipelineContext(0));
    Some(match steps {
        Err(problem) => Err(problem.to_string()),
        Ok(ScriptSteps { recorded: true, .. }) => Ok(ScriptConversion::Recorded),
        Ok(_) => Ok(ScriptConversion::AsWritten),
    })
}

/// Hands out the memory slots no step of `pipeline` uses.
fn free_slots(
    pipeline: &PipelineSettings,
    modules: &[ModuleDefinition],
) -> impl FnMut() -> MemoryId + use<> {
    let mut used: BTreeSet<u64> = BTreeSet::new();
    for step in &pipeline.steps {
        let commands = expand_step(step, modules, &mut ScopeCounter::default());
        for command in commands.unwrap_or_default() {
            used.extend(pipeline_memory_slots(&command.command));
        }
    }
    let mut next = 0;
    move || {
        next += 1;
        while used.contains(&u64::from(next)) {
            next += 1;
        }
        MemoryId::PipelineContext(next)
    }
}

/// Replaces the Script step at `index` of pipeline `pipeline_id` by the
/// steps it is (see [`ScriptConversion`]) - written as they are, with their
/// notes and, outside a section, the sections its comments mark; inside one,
/// they stay in it. Returns how many steps it became.
///
/// # Errors
/// No such pipeline or Script step, or what [`script_conversion`] says.
pub fn convert_script_to_steps(
    project: &mut ProjectSettings,
    pipeline_id: PipelineId,
    index: usize,
) -> Result<usize, String> {
    let modules = &project.modules;
    let pipeline = project
        .pipelines
        .iter_mut()
        .find(|p| p.id == pipeline_id)
        .ok_or("no such pipeline")?;
    let script = pipeline.steps.get(index).ok_or("no such step")?.clone();
    let Some(PipelineCommand::Script(settings)) = script.command() else {
        return Err("the step is no Script step".into());
    };
    let blocks = script_to_blocks(settings, modules, free_slots(pipeline, modules))
        .map_err(|p| p.to_string())?
        .blocks;
    let own_section = sections::section_at(pipeline, index);

    let mut steps = Vec::new();
    // Sections the code marks: title, note and their steps' positions.
    let mut marked: Vec<(String, String, Vec<usize>)> = Vec::new();
    let mut open = false;
    for block in blocks {
        let (content, enabled, note) = match block {
            PyBlock::Section { title, note } => {
                marked.push((title, note, Vec::new()));
                open = true;
                continue;
            }
            PyBlock::SectionEnd => {
                open = false;
                continue;
            }
            PyBlock::Comment(_) => continue,
            PyBlock::Step {
                command,
                enabled,
                note,
            } => (StepContent::Command(command), enabled, note),
            PyBlock::Module {
                instance,
                enabled,
                note,
            } => (StepContent::Module(instance), enabled, note),
        };
        if open && let Some(last) = marked.last_mut() {
            last.2.push(steps.len());
        }
        steps.push(PipelineStepSettings {
            id: StepId::UNASSIGNED,
            enabled: enabled && script.enabled,
            content,
            note,
        });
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
            runs_on: Default::default(),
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
    fn a_module_the_project_lacks_is_copied_with_a_warning_and_not_converted() {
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
            out.text.contains("eva.use_module(\"missing\")"),
            "{}",
            out.text
        );
        assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
        let why = convert_pipeline_to_script(&mut p, PipelineId(1)).unwrap_err();
        assert!(why.contains("missing"), "{why}");
        let why = convert_to_script_step(&mut p, PipelineId(1), 4..=4).unwrap_err();
        assert!(why.starts_with("step 5: "), "{why}");
        assert_eq!(pipeline(&p).steps.len(), 5, "nothing changed");
    }

    #[test]
    fn a_whole_pipeline_becomes_a_script_and_comes_back() {
        let mut p = project();
        let before = pipeline(&p).clone();
        convert_pipeline_to_script(&mut p, PipelineId(1)).unwrap();
        let pl = pipeline(&p);
        assert_eq!((pl.steps.len(), pl.sections.len()), (1, 0));
        assert_ne!(pl.steps[0].id, StepId::UNASSIGNED);
        assert!(!can_convert_pipeline(pl), "a script already");
        assert!(convert_pipeline_to_script(&mut p, PipelineId(1)).is_err());

        assert_eq!(
            convert_script_to_steps(&mut p, PipelineId(1), 0),
            Ok(before.steps.len())
        );
        let after = pipeline(&p);
        assert_eq!(after.sections.len(), before.sections.len());
        assert_eq!(after.sections[0].title, before.sections[0].title);
        for (a, b) in after.steps.iter().zip(&before.steps) {
            assert_eq!((a.enabled, &a.note), (b.enabled, &b.note));
            assert_eq!(
                serde_json::to_value(a.command().unwrap()).unwrap(),
                serde_json::to_value(b.command().unwrap()).unwrap()
            );
        }
        p.pipelines[0].steps.clear();
        assert!(!can_convert_pipeline(pipeline(&p)));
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
        assert_eq!(
            script_conversion(pl.steps[1].command().unwrap(), &[]),
            Some(Ok(ScriptConversion::AsWritten))
        );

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

    fn script(source: &str) -> PipelineCommand {
        PipelineCommand::Script(ScriptSettings {
            source: format!("import evanalyzer as eva\n{source}"),
            values: Default::default(),
        })
    }

    #[test]
    fn what_cannot_be_converted_says_why() {
        let why = |c: &PipelineCommand| script_conversion(c, &[]).unwrap().unwrap_err();
        let pixels = why(&script("if eva.image():\n    eva.fill_holes()\n"));
        assert!(pixels.starts_with("line 2: "), "{pixels}");
        assert!(why(&script("")).contains("runs no command"));
        assert!(script_conversion(&command("fill_holes", &[]), &[]).is_none());
    }

    /// A script with logic becomes what it records; the images it keeps get
    /// memory slots no other step uses.
    #[test]
    fn a_script_with_logic_becomes_the_steps_it_runs() {
        let mut p = project();
        let slot = ImageAddress::Memory(MemoryId::PipelineContext(1)).to_param_value();
        let source = "raw = eva.image()
for size in (3, 5):
    eva.gaussian_blur(raw, kernel_size=size)
eva.voronoi()
";
        let pl = &mut p.pipelines[0];
        pl.sections.clear();
        pl.steps = vec![
            step(1, command("image_cache", &[("address", &slot)])),
            step(2, script(source)),
        ];
        assert_eq!(
            script_conversion(pl.steps[1].command().unwrap(), &[]),
            Some(Ok(ScriptConversion::Recorded))
        );
        assert_eq!(convert_script_to_steps(&mut p, PipelineId(1), 1), Ok(5));
        let commands: Vec<_> = pipeline(&p)
            .steps
            .iter()
            .map(|s| s.command().unwrap())
            .collect();
        let keys: Vec<&str> = commands.iter().map(|c| c.key()).collect();
        assert_eq!(
            keys,
            [
                "image_cache",
                "image_cache",
                "gaussian_blur",
                "image_cache",
                "gaussian_blur",
                "voronoi"
            ]
        );
        assert_eq!(pipeline_memory_slots(commands[1]), [2]);
        assert_eq!(pipeline_memory_slots(commands[3]), [2]);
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
        assert_eq!(
            evanalyzer_core::command_classes(pipeline(&p).steps[at].command().unwrap()),
            [ObjectClass::Global(3)]
        );
        assert!(
            s.source
                .contains("class_mapping=[{\"segmentation_class\": 0, \"object_class\": 3}]"),
            "{}",
            s.source
        );
    }
}

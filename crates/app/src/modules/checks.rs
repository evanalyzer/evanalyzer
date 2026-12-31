//! # module_checks
//!
//! Checking a project's modules - on load and in the editor, so
//! mistakes show where they are instead of only when a run starts.
//!
//! Most checks are the expansion itself (`evanalyzer_core::expand_step`):
//! what a run would refuse, reported per module and per step using it. The
//! rest are things expansion can't see: duplicate keys, parameters binding
//! settings of different kinds, and warnings for what works but probably
//! isn't meant. [`check_project`] adds what only the whole project shows: a
//! step's commands with its values against the images' channels, the
//! classification and the other steps.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::images::image_list::ImageListExt;
use crate::modules::editing::{remove_binding, same_kind, setting_at};
use crate::modules::insights::{
    ResolvedCommand, assigned_classes, channels_read, classes_in, created_classes, creates_objects,
    image_channels_among, own_commands, parameters_setting, read_classes, resolved_commands,
};
use crate::project::classes::ClassificationExt;
use evanalyzer_cfg::{
    core_types::{
        ImageAddress, ModuleParamKey, ObjectClass, PipelineId, StepId, is_valid_measurement_id,
    },
    settings::{
        classification_settings::{Class, ClassResults},
        images_settings::{ZStackHandling, ZStackSettings},
        modules::{ModuleDefinition, ModuleInstance},
        pipeline_command::{CommandCategory, PipelineCommand},
        pipeline_command_settings::MathLoadChannelChannelZProjectionSettings,
        pipeline_settings::{PipelineStepSettings, StepContent},
        project_settings::ProjectSettings,
    },
};
use evanalyzer_core::image_groups::{ImageGroups, restricted_pipelines, runs_on_problem};
use evanalyzer_core::{DATASET_STEP_RESTRICTED, ScopeCounter, expand_step};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// A run refuses it.
    Error,
    /// Works, but probably isn't meant.
    Warning,
}

/// One problem found by [`check_modules`].
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleProblem {
    pub severity: Severity,
    /// The module it's about, if any.
    pub module: Option<String>,
    /// The pipeline step it's about, if any: (pipeline, step id) - the step
    /// id [`StepId::UNASSIGNED`] for the pipeline itself (its image source).
    pub step: Option<(PipelineId, StepId)>,
    pub message: String,
    /// The module parameters it's about: of the step's module for a
    /// problem at a step, else of `module`.
    pub parameters: Vec<ModuleParamKey>,
    /// What fixes it with one click, if anything does.
    pub fix: Option<ProblemFix>,
    /// Where inside the step's module it is ("LoadChannel (its step
    /// 9)"), for those who look into modules (debug mode); empty if
    /// the message says it all.
    pub detail: String,
}

/// A fix [`apply_fix`] makes.
#[derive(Debug, Clone, PartialEq)]
pub enum ProblemFix {
    /// Adds project class `id` to the classification.
    AddClass(u32),
    /// Project class `id` is stored in the results again
    /// (`ClassResults::Objects`).
    StoreClass(u32),
    /// Parameter `parameter` of module `module` stops setting `path`
    /// of step `step` (labelled `label`).
    RemoveBinding {
        module: String,
        parameter: ModuleParamKey,
        step: StepId,
        path: String,
        label: String,
    },
}

impl ProblemFix {
    /// What the fix's button says.
    pub fn label(&self) -> String {
        match self {
            ProblemFix::AddClass(id) => format!("Add class {id}"),
            ProblemFix::StoreClass(id) => format!("Store class {id}"),
            ProblemFix::RemoveBinding { label, .. } => format!("Stop setting {label}"),
        }
    }
}

/// Makes `fix` in `project`. Returns whether something changed.
pub fn apply_fix(project: &mut ProjectSettings, fix: &ProblemFix) -> bool {
    match fix {
        ProblemFix::AddClass(id) => project
            .classification
            .add_class_with_id(Class {
                id: *id,
                color: class_color(*id),
                name: format!("Class {id}"),
                notes: String::new(),
                results: Default::default(),
            })
            .is_ok(),
        ProblemFix::StoreClass(id) => project
            .classification
            .classes_mut()
            .iter_mut()
            .find(|c| c.id == *id && c.results != ClassResults::Objects)
            .map(|c| c.results = ClassResults::Objects)
            .is_some(),
        ProblemFix::RemoveBinding {
            module,
            parameter,
            step,
            path,
            ..
        } => project
            .modules
            .iter_mut()
            .find(|d| &d.key == module)
            .is_some_and(|d| remove_binding(d, parameter, *step, path)),
    }
}

/// A color for a class added by a fix - one of a few distinct ones.
fn class_color(id: u32) -> u32 {
    const COLORS: [u32; 8] = [
        0xe6194b, 0x3cb44b, 0xffe119, 0x4363d8, 0xf58231, 0x911eb4, 0x46f0f0, 0xf032e6,
    ];
    COLORS[id as usize % COLORS.len()]
}

impl ModuleProblem {
    fn error(module: Option<&str>, step: Option<(PipelineId, StepId)>, message: String) -> Self {
        Self {
            severity: Severity::Error,
            module: module.map(str::to_string),
            step,
            message,
            parameters: Vec::new(),
            fix: None,
            detail: String::new(),
        }
    }

    fn inside(mut self, detail: String) -> Self {
        self.detail = detail;
        self
    }

    fn about(mut self, parameters: Vec<ModuleParamKey>) -> Self {
        self.parameters = parameters;
        self
    }

    fn fixed_by(mut self, fix: ProblemFix) -> Self {
        self.fix = Some(fix);
        self
    }

    fn warning(module: Option<&str>, step: Option<(PipelineId, StepId)>, message: String) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(module, step, message)
        }
    }
}

/// Every problem of the project's modules and the steps using them.
pub fn check_modules(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let mut problems = Vec::new();

    let mut seen: Vec<&str> = Vec::new();
    for definition in &project.modules {
        if seen.contains(&definition.key.as_str()) {
            problems.push(ModuleProblem::error(
                Some(&definition.key),
                None,
                format!(
                    "Two modules have the key {} - steps can't tell which they use",
                    definition.key
                ),
            ));
        }
        seen.push(&definition.key);
    }

    let mut broken: Vec<&str> = Vec::new();
    for definition in &project.modules {
        let found = check_definition(project, definition);
        if found.iter().any(|p| p.severity == Severity::Error) {
            broken.push(&definition.key);
        }
        problems.extend(found);
    }

    for pipeline in &project.pipelines {
        for step in &pipeline.steps {
            let at = Some((pipeline.id, step.id));
            match &step.content {
                StepContent::Module(instance) => {
                    if !project.modules.iter().any(|d| d.key == instance.key) {
                        problems.push(ModuleProblem::error(
                            Some(&instance.key),
                            at,
                            format!("Module {} isn't defined in this project", instance.key),
                        ));
                    } else if !broken.contains(&instance.key.as_str()) {
                        // The module itself is fine: what's wrong are this
                        // step's values.
                        if let Err(e) =
                            expand_step(step, &project.modules, &mut ScopeCounter::default())
                        {
                            problems.push(ModuleProblem::error(
                                Some(&instance.key),
                                at,
                                e.to_string(),
                            ));
                        }
                    }
                }
                StepContent::Command(_) => {
                    if let Err(e) =
                        expand_step(step, &project.modules, &mut ScopeCounter::default())
                    {
                        problems.push(ModuleProblem::error(None, at, e.to_string()));
                    }
                    for command in own_commands(step, &project.modules) {
                        problems.extend(
                            missing_created_classes(project, &command).into_iter().map(
                                |(message, id, _)| {
                                    ModuleProblem::warning(None, at, message)
                                        .fixed_by(ProblemFix::AddClass(id))
                                },
                            ),
                        );
                    }
                }
            }
        }
    }
    problems
}

/// The problems of module `key` alone (the module, not the steps using it).
pub fn check_module(project: &ProjectSettings, key: &str) -> Vec<ModuleProblem> {
    project
        .modules
        .iter()
        .find(|d| d.key == key)
        .map(|definition| check_definition(project, definition))
        .unwrap_or_default()
}

/// What's wrong with pipeline step `step` - a module step whose module or
/// values don't work, a command a run would refuse - or `None`.
pub fn step_problem(project: &ProjectSettings, step: &PipelineStepSettings) -> Option<String> {
    if let StepContent::Module(instance) = &step.content
        && let Some(problem) = check_module(project, &instance.key)
            .into_iter()
            .find(|p| p.severity == Severity::Error)
    {
        return Some(problem.message);
    }
    expand_step(step, &project.modules, &mut ScopeCounter::default())
        .err()
        .map(|e| e.to_string())
}

/// Every problem of the project: [`check_modules`]'s, and what the
/// steps of the enabled pipelines do with their values - the classes they create (of the
/// classification, twice, by two parameters of one module step), the
/// channels they read (of the images), an overlap with the class itself.
pub fn check_project(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let mut problems = check_modules(project);
    problems.extend(check_steps(project));
    problems.extend(check_measurement_ids(project));
    problems.extend(check_dataset_classes(project));
    problems.extend(check_runs_on(project));
    problems
}

/// The enabled pipelines that run on some of the images only: set to groups
/// or folders the project doesn't have, or with a dataset step - which works
/// on the results of all images.
fn check_runs_on(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let restricted: Vec<_> = project
        .pipelines
        .iter()
        .filter(|p| p.enabled && !p.runs_on.is_every_image())
        .collect();
    if restricted.is_empty() {
        return Vec::new();
    }
    let groups = ImageGroups::of_project(project);
    let mut problems = Vec::new();
    for pipeline in restricted {
        if let Some(message) = runs_on_problem(pipeline, &groups) {
            let at = Some((pipeline.id, StepId::UNASSIGNED));
            problems.push(ModuleProblem::error(None, at, message));
        }
        for step in pipeline.steps.iter().filter(|s| s.enabled) {
            let dataset = resolved_commands(step, &project.modules)
                .into_iter()
                .find(|c| matches!(c.command.category(), CommandCategory::Dataset));
            if let Some(dataset) = dataset {
                problems.push(ModuleProblem::error(
                    None,
                    Some((pipeline.id, step.id)),
                    format!("{} {DATASET_STEP_RESTRICTED}", dataset.command.name()),
                ));
            }
        }
    }
    problems
}

/// The dataset steps of the enabled pipelines working on an intermediate
/// class (`ClassResults::Intermediate`): they read the results, which have
/// no object of it - so there's nothing to work on.
fn check_dataset_classes(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let intermediate: Vec<u32> = project
        .classification
        .classes()
        .iter()
        .filter(|c| c.results == ClassResults::Intermediate)
        .map(|c| c.id)
        .collect();
    if intermediate.is_empty() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for pipeline in project.pipelines.iter().filter(|p| p.enabled) {
        for step in pipeline.steps.iter().filter(|s| s.enabled) {
            let at = Some((pipeline.id, step.id));
            for command in resolved_commands(step, &project.modules) {
                if !matches!(command.command.category(), CommandCategory::Dataset) {
                    continue;
                }
                for class in evanalyzer_core::command_classes(&command.command) {
                    let ObjectClass::Global(n) = class else {
                        continue;
                    };
                    if !intermediate.contains(&n)
                        || problems.iter().any(|p: &ModuleProblem| {
                            p.step == at && p.fix == Some(ProblemFix::StoreClass(n))
                        })
                    {
                        continue;
                    }
                    problems.push(
                        ModuleProblem::warning(
                            None,
                            at,
                            format!(
                                "{} works on class {}, which isn't stored in the results \
                                 (Intermediate) - a dataset step reads the results, so it finds \
                                 no objects of it",
                                command.command.name(),
                                class_label(project, class)
                            ),
                        )
                        .fixed_by(ProblemFix::StoreClass(n)),
                    );
                }
            }
        }
    }
    problems
}

/// The measurement steps' IDs: each valid, none twice where it's written -
/// among the pipelines' own steps, or in one module definition (a name
/// starts its measurements' keys). A module's measurements are named per
/// use in a run (`measurement_names`) - those names mustn't be a pipeline
/// step's ID either.
fn check_measurement_ids(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let mut problems = Vec::new();
    let invalid = |name: &str| {
        format!(
            "The measurement ID “{name}” may only have letters, digits and _ - it names the \
             measurements' columns"
        )
    };
    // The pipelines' own steps and the names of the module uses' measurements
    // in a run: (name, its step, where it is as a message says it).
    let mut names: Vec<(String, (PipelineId, StepId), String)> = Vec::new();
    for pipeline in project.pipelines.iter().filter(|p| p.enabled) {
        for (position, step) in pipeline.steps.iter().enumerate().filter(|(_, s)| s.enabled) {
            for command in own_commands(step, &project.modules) {
                let Some(name) = command.measurement_id().filter(|n| measures(&command, n)) else {
                    continue;
                };
                let at = (pipeline.id, step.id);
                if !is_valid_measurement_id(name) {
                    problems.push(ModuleProblem::error(None, Some(at), invalid(name)));
                }
                let place = format!("step {} of “{}”", position + 1, pipeline.name);
                names.push((name.to_string(), at, place));
            }
        }
    }
    for named in evanalyzer_core::measurement_names(project) {
        let Some(pipeline) = project.pipelines.iter().find(|p| p.id == named.pipeline) else {
            continue;
        };
        let Some(&step) = named.path.first() else {
            continue;
        };
        let position = pipeline
            .steps
            .iter()
            .position(|s| s.id == step)
            .unwrap_or(0);
        let place = format!("the module in step {} of “{}”", position + 1, pipeline.name);
        names.push((named.name, (named.pipeline, step), place));
    }
    for group in same_names(&names, |(name, ..)| name.as_str()) {
        for &i in &group {
            let (name, at, _) = &names[i];
            let others: Vec<&str> = group
                .iter()
                .filter(|&&j| j != i)
                .map(|&j| names[j].2.as_str())
                .collect();
            problems.push(ModuleProblem::error(
                None,
                Some(*at),
                format!(
                    "The measurement ID “{name}” is also used by {} - each measurement step \
                     needs its own",
                    others.join(", ")
                ),
            ));
        }
    }
    // Each module definition: its own steps' IDs.
    for definition in &project.modules {
        let mut own: Vec<(String, StepId)> = Vec::new();
        for step in &definition.steps {
            for command in own_commands(step, &project.modules) {
                let Some(name) = command.measurement_id().filter(|n| measures(&command, n)) else {
                    continue;
                };
                if !is_valid_measurement_id(name) {
                    problems.push(ModuleProblem::error(
                        Some(&definition.key),
                        None,
                        invalid(name),
                    ));
                }
                own.push((name.to_string(), step.id));
            }
        }
        for group in same_names(&own, |(name, _)| name.as_str()) {
            let steps: Vec<String> = group.iter().map(|&i| own[i].1.to_string()).collect();
            problems.push(ModuleProblem::error(
                Some(&definition.key),
                None,
                format!(
                    "The module “{}” has the measurement ID “{}” more than once (its steps {}) - \
                     each measurement step needs its own",
                    definition.key,
                    own[group[0]].0,
                    steps.join(", ")
                ),
            ));
        }
    }
    problems
}

/// Whether `command`, with measurement ID `name`, measures: a Threshold
/// without an ID measures nothing.
fn measures(command: &PipelineCommand, name: &str) -> bool {
    !(name.is_empty() && matches!(command, PipelineCommand::Threshold(_)))
}

/// The groups (indexes into `items`) whose names are the same, case aside -
/// only names used more than once.
fn same_names<T>(items: &[T], name: impl Fn(&T) -> &str) -> Vec<Vec<usize>> {
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (i, item) in items.iter().enumerate() {
        groups.entry(name(item).to_lowercase()).or_default().push(i);
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// The problems at pipeline step `step_id` of pipeline `pipeline` among
/// `problems` (as [`check_project`] finds them).
pub fn problems_at(
    problems: &[ModuleProblem],
    pipeline: PipelineId,
    step_id: StepId,
) -> Vec<&ModuleProblem> {
    problems
        .iter()
        .filter(|p| p.step == Some((pipeline, step_id)))
        .collect()
}

/// A class as a message names it: `3 “Nuclei”`, or `3` if the project
/// doesn't have it.
fn class_label(project: &ProjectSettings, class: ObjectClass) -> String {
    match class {
        ObjectClass::Global(n) => project
            .classification
            .classes()
            .iter()
            .find(|c| c.id == n)
            .filter(|c| !c.name.is_empty())
            .map_or_else(|| n.to_string(), |c| format!("{n} “{}”", c.name)),
        other => other.to_text(),
    }
}

/// A module parameter as a message names it: “Output class” (Tetraspeck).
fn parameter_label(definition: &ModuleDefinition, key: &ModuleParamKey) -> String {
    definition
        .parameters
        .iter()
        .find(|p| &p.key == key)
        .map_or_else(
            || key.to_string(),
            |p| match p.section.as_str() {
                "" => format!("“{}”", p.label),
                section => format!("“{}” ({section})", p.label),
            },
        )
}

/// Whether a run analyzes several z-planes one by one (the project's or an
/// image's z-stack setting), not one projection or one plane.
fn analyzes_planes_one_by_one(project: &ProjectSettings) -> bool {
    let one_by_one = |z: &ZStackSettings| match z.z_projection {
        ZStackHandling::AllStacks => true,
        ZStackHandling::SingleStack => z.z_range.as_ref().is_some_and(|r| r.end() > r.start()),
        _ => false,
    };
    project
        .images
        .settings
        .z_stack
        .as_ref()
        .is_some_and(one_by_one)
        || project
            .images
            .list
            .values()
            .flat_map(|entry| entry.series.values())
            .any(|series| series.z_stack.as_ref().is_some_and(one_by_one))
}

/// Whether a run analyzes z-stacks as volumes (3D) - the project's or an
/// image's z-stack setting.
fn analyzes_volumes(project: &ProjectSettings) -> bool {
    let volume = |z: &ZStackSettings| z.z_projection == ZStackHandling::Volume3d;
    project.images.settings.z_stack.as_ref().is_some_and(volume)
        || project
            .images
            .list
            .values()
            .flat_map(|entry| entry.series.values())
            .any(|series| series.z_stack.as_ref().is_some_and(volume))
}

/// Names joined for a message: "A", "A and B", "A, B and C".
fn joined(names: Vec<String>) -> String {
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Who a message about a command of a pipeline step says does something:
/// the parameters of the step's module setting it (“Channel” (Bead)),
/// else the command (a command step) or the module ("“Spots” … inside").
struct Subject {
    /// The parameters, named - empty if none sets it.
    parameters: String,
    /// The command's or module's name.
    name: String,
    /// The command is inside a module.
    inside: bool,
}

impl Subject {
    /// "{the parameters} is {value}" - or "{name} {verb}[ inside]".
    fn says(&self, is: &str, verb: &str) -> String {
        if !self.parameters.is_empty() {
            let be = if self.parameters.contains(" and ") {
                "are"
            } else {
                "is"
            };
            format!("{} {be} {is}", self.parameters)
        } else if self.inside {
            format!("“{}” {verb} inside", self.name)
        } else {
            format!("{} {verb}", self.name)
        }
    }
}

/// What [`check_project`] adds to [`check_modules`] - for the enabled
/// pipelines, the ones a run runs.
fn check_steps(project: &ProjectSettings) -> Vec<ModuleProblem> {
    let mut problems = Vec::new();
    let restricted = restricted_pipelines(project);
    let all_channels = image_channels_among(project, None);
    let planes_one_by_one = analyzes_planes_one_by_one(project);
    let volumes = analyzes_volumes(project);
    // Each project class created: by which step (pipeline, step), a label
    // for it, and the step's parameters giving it.
    let mut creators: Vec<(u32, (PipelineId, StepId), String, String)> = Vec::new();
    // The project classes some step of an enabled pipeline gives objects -
    // `None` if one may give any (annotations loaded with their classes).
    let mut assigned: Option<Vec<u32>> = Some(Vec::new());
    for pipeline in project.pipelines.iter().filter(|p| p.enabled) {
        for step in &pipeline.steps {
            for command in resolved_commands(step, &project.modules) {
                let (classes, any) = assigned_classes(&command.command);
                if any {
                    assigned = None;
                }
                if let Some(assigned) = &mut assigned {
                    assigned.extend(classes.into_iter().filter_map(|c| match c {
                        ObjectClass::Global(n) => Some(n),
                        _ => None,
                    }));
                }
            }
        }
    }

    // A disabled pipeline doesn't run: nothing it does can go wrong.
    for pipeline in project.pipelines.iter().filter(|p| p.enabled) {
        // Of the images it runs on.
        let channels = match restricted.get(&pipeline.id) {
            Some(takes) => image_channels_among(project, Some(takes)),
            None => all_channels.clone(),
        };
        if let (Some(channels), ImageAddress::Channel(channel)) = (&channels, pipeline.image_source)
            && channel as usize >= channels.fewest
        {
            problems.push(ModuleProblem::error(
                None,
                Some((pipeline.id, StepId::UNASSIGNED)),
                format!(
                    "The pipeline “{}” itself starts from channel {channel} (its image source - \
                     ✎ edits it), but {}",
                    pipeline.name,
                    channels.describe()
                ),
            ));
        }

        // This pipeline's classes worked on that no step gives any object.
        struct Unmade {
            class: u32,
            /// The steps working on it, in order - the warning is at the first.
            steps: Vec<Option<(PipelineId, StepId)>>,
            /// "ClassifyObjects works on class 15" - as the first step says it.
            says: String,
            keys: Vec<ModuleParamKey>,
            detail: String,
        }
        let mut unmade: Vec<Unmade> = Vec::new();

        for step in &pipeline.steps {
            let at = Some((pipeline.id, step.id));
            let instance = match &step.content {
                StepContent::Module(instance) => Some(instance),
                StepContent::Command(_) => None,
            };
            let definition = instance.and_then(|i| project.modules.iter().find(|d| d.key == i.key));
            let resolved = resolved_commands(step, &project.modules);
            // The step's parameters setting `path` of `command`.
            let setting = |command: &ResolvedCommand, path: &str| match definition {
                Some(definition) => {
                    parameters_setting(definition, &project.modules, &command.steps, path)
                }
                None => Vec::new(),
            };
            let subject = |command: &ResolvedCommand, keys: &[ModuleParamKey]| Subject {
                parameters: match definition {
                    Some(d) => joined(keys.iter().map(|k| parameter_label(d, k)).collect()),
                    None => String::new(),
                },
                name: definition.map_or_else(
                    || command.command.name().to_string(),
                    |d| d.meta.name.clone(),
                ),
                inside: definition.is_some(),
            };
            // Where inside the module: "ClassifyObjects (its step 14)",
            // "(its step 8 › 7)" nested. Empty for a command step.
            let detail = |command: &ResolvedCommand| match command.steps.as_slice() {
                [] => String::new(),
                steps => format!(
                    "{} (its step {})",
                    command.command.name(),
                    steps
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                        .join(" › ")
                ),
            };
            // "the pipeline “Coloc” at #8 (ColocalizeObjects)" - the step's id
            // as its card shows it, so it isn't read as a step inside a
            // module.
            let this_step = format!(
                "the pipeline “{}” at #{} ({})",
                pipeline.name.trim(),
                step.id,
                match definition {
                    Some(d) => format!("“{}”", d.meta.name),
                    None => step.command().map_or("", |c| c.name()).to_string(),
                }
            );

            for command in &resolved {
                if let Some(channels) = &channels {
                    for (path, channel) in channels_read(&command.command) {
                        if channel as usize >= channels.fewest {
                            let keys = setting(command, &path);
                            let who = subject(command, &keys);
                            problems.push(
                                ModuleProblem::error(
                                    None,
                                    at,
                                    format!(
                                        "{}, but {}",
                                        who.says(
                                            &format!("channel {channel}"),
                                            &format!("reads channel {channel}")
                                        ),
                                        channels.describe()
                                    ),
                                )
                                .about(keys)
                                .inside(detail(command)),
                            );
                        }
                    }
                }

                // Volumes (3D) only go through commands that run on them.
                if volumes && !command.command.supports_volumes() {
                    let who = subject(command, &[]);
                    let who = match who.inside {
                        true => format!("“{}” has a step that works", who.name),
                        false => format!("{} works", who.name),
                    };
                    problems.push(
                        ModuleProblem::error(
                            None,
                            at,
                            format!(
                                "{who} on planes (2D) only, but the project analyzes the \
                                 z-stacks as volumes (3D) - choose another z-stack setting"
                            ),
                        )
                        .inside(detail(command)),
                    );
                }

                // Its own projection while each z-plane is analyzed: the
                // pipeline runs per plane on the same image - repeated objects.
                if planes_one_by_one
                    && let PipelineCommand::LoadChannel(load) = &command.command
                    && load.projection != MathLoadChannelChannelZProjectionSettings::Auto
                {
                    let keys = setting(command, "projection");
                    let who = subject(command, &keys);
                    problems.push(
                        ModuleProblem::warning(
                            None,
                            at,
                            format!(
                                "{}, but the project analyzes the z-planes one by one: the \
                                 pipeline then runs once per plane on the same image, so its \
                                 objects repeat for every plane - use either one-by-one \
                                 z-planes or a projection, not both",
                                who.says(
                                    "set to a z-projection of its own",
                                    "loads its channel with a z-projection of its own"
                                )
                            ),
                        )
                        .about(keys)
                        .inside(detail(command)),
                    );
                }

                if let PipelineCommand::ClassifyObjects(classify) = &command.command
                    && classify.overlapping_with != ObjectClass::Unset
                    && classify.input_classes.contains(&classify.overlapping_with)
                {
                    let mut keys = setting(command, "overlapping_with");
                    keys.extend(setting(command, "input_classes"));
                    keys.dedup();
                    let class = class_label(project, classify.overlapping_with);
                    let who = subject(command, &keys);
                    let message = if who.parameters.is_empty() {
                        format!(
                            "{} for class {class} objects overlapping other class {class} \
                             objects - “Overlapping with” is usually another class",
                            who.says("", "looks")
                        )
                    } else {
                        format!(
                            "{} - a step then looks for class {class} objects overlapping \
                             other class {class} objects; usually another class is meant",
                            who.says(&format!("class {class}"), "")
                        )
                    };
                    problems.push(
                        ModuleProblem::warning(None, at, message)
                            .about(keys)
                            .inside(detail(command)),
                    );
                }

                // Neither input classes nor a segmentation class: the run
                // skips the step (`ClassifyObjects::execute`,
                // `AiObjectClassifier::execute`). The AI classifier's
                // segmentation class is hidden - only the input classes are
                // offered there.
                let selects_nothing = match &command.command {
                    PipelineCommand::ClassifyObjects(classify)
                        if classify.input_classes.is_empty()
                            && classify.origin_segmentation.is_empty() =>
                    {
                        Some((
                            "has no input classes and no segmentation class",
                            "choose the input classes (or a segmentation class) it works on",
                        ))
                    }
                    PipelineCommand::AiObjectClassifier(classify)
                        if classify.input_classes.is_empty()
                            && classify.origin_segmentation.is_empty() =>
                    {
                        Some((
                            "has no input classes",
                            "choose the input classes it works on",
                        ))
                    }
                    _ => None,
                };
                if let Some((has_none, choose)) = selects_nothing {
                    let mut keys = setting(command, "input_classes");
                    keys.extend(setting(command, "origin_segmentation"));
                    keys.dedup();
                    let who = subject(command, &keys);
                    problems.push(
                        ModuleProblem::warning(
                            None,
                            at,
                            format!(
                                "{} - the step classifies nothing; {choose}",
                                who.says("empty", has_none)
                            ),
                        )
                        .about(keys)
                        .inside(detail(command)),
                    );
                }

                // Classes worked on that no step gives any object - one
                // warning per class and pipeline, at the first step.
                if let Some(assigned) = &assigned {
                    for (path, class) in read_classes(&command.command) {
                        let ObjectClass::Global(n) = class else {
                            continue;
                        };
                        if assigned.contains(&n) {
                            continue;
                        }
                        match unmade.iter_mut().find(|u| u.class == n) {
                            Some(first) => {
                                if !first.steps.contains(&at) {
                                    first.steps.push(at);
                                }
                            }
                            None => {
                                let keys = setting(command, &path);
                                unmade.push(Unmade {
                                    class: n,
                                    steps: vec![at],
                                    says: subject(command, &keys).says(
                                        &format!(
                                            "class {}",
                                            class_label(project, ObjectClass::Global(n))
                                        ),
                                        &format!(
                                            "works on class {}",
                                            class_label(project, ObjectClass::Global(n))
                                        ),
                                    ),
                                    keys,
                                    detail: detail(command),
                                })
                            }
                        }
                    }
                }

                for (path, class) in created_classes(&command.command) {
                    let ObjectClass::Global(n) = class else {
                        continue;
                    };
                    let keys = setting(command, &path);
                    let who = subject(command, &keys);
                    match creators
                        .iter_mut()
                        .find(|(c, s, _, _)| *c == n && *s == (pipeline.id, step.id))
                    {
                        Some((_, _, _, named)) => {
                            if named.is_empty() {
                                named.clone_from(&who.parameters);
                            }
                        }
                        None => creators.push((
                            n,
                            (pipeline.id, step.id),
                            match path.as_str() {
                                "class_for_overlapping_areas" => {
                                    format!(
                                        "{}, for its overlap areas)",
                                        this_step.strip_suffix(')').unwrap_or(&this_step)
                                    )
                                }
                                _ => this_step.clone(),
                            },
                            who.parameters.clone(),
                        )),
                    }
                    // A command step's are reported by `check_modules`.
                    if definition.is_some()
                        && !project.classification.classes().iter().any(|c| c.id == n)
                        && !problems.iter().any(|p: &ModuleProblem| {
                            p.step == at && p.fix == Some(ProblemFix::AddClass(n))
                        })
                    {
                        problems.push(
                            ModuleProblem::warning(
                                None,
                                at,
                                format!(
                                    "{}, which the project doesn't have",
                                    who.says(
                                        &format!("class {n}"),
                                        &format!("creates objects of class {n}")
                                    )
                                ),
                            )
                            .about(keys)
                            .inside(detail(command))
                            .fixed_by(ProblemFix::AddClass(n)),
                        );
                    }
                }
            }

            // Two parameters of one module step creating the same class.
            if let (Some(instance), Some(definition)) = (instance, definition) {
                problems.extend(colliding_parameters(project, definition, instance, at));
            }
        }

        for u in unmade {
            let also = match u.steps.len() - 1 {
                0 => String::new(),
                1 => " - 1 more step of this pipeline works on it too".to_string(),
                n => format!(" - {n} more steps of this pipeline work on it too"),
            };
            problems.push(
                ModuleProblem::warning(
                    None,
                    u.steps[0],
                    format!(
                        "{}, but no step gives any object that class - there's nothing to \
                         work on{also}",
                        u.says
                    ),
                )
                .about(u.keys)
                .inside(u.detail),
            );
        }
    }

    // Two pipelines that share no image (one for the control images, one
    // for the others) never give objects of one image the same class.
    let share_an_image =
        |a: PipelineId, b: PipelineId| match (restricted.get(&a), restricted.get(&b)) {
            (Some(a), Some(b)) => a.iter().zip(b).any(|(a, b)| *a && *b),
            _ => true,
        };
    // The same class created by different steps.
    for (n, at, _, named) in &creators {
        let others: Vec<String> = creators
            .iter()
            .filter(|(m, other, _, _)| m == n && other != at && share_an_image(at.0, other.0))
            .map(|(_, _, label, _)| label.clone())
            .collect();
        if others.is_empty() {
            continue;
        }
        let class = class_label(project, ObjectClass::Global(*n));
        let message = if named.is_empty() {
            format!(
                "Class {class} is also given to new objects by {} - objects of both end up in \
                 one class and can't be told apart",
                joined(others)
            )
        } else {
            format!(
                "{named} is class {class} - but {} gives new objects that class too; objects \
                 of both end up in one class and can't be told apart",
                joined(others)
            )
        };
        problems.push(ModuleProblem::warning(None, Some(*at), message));
    }
    problems
}

/// Warnings for the parameters of `instance` (a step at `at`) that create
/// objects of the same class - their objects can't be told apart after.
fn colliding_parameters(
    project: &ProjectSettings,
    definition: &ModuleDefinition,
    instance: &ModuleInstance,
    at: Option<(PipelineId, StepId)>,
) -> Vec<ModuleProblem> {
    // Class → the parameters creating it, in parameter order.
    let mut by_class: Vec<(ObjectClass, Vec<ModuleParamKey>)> = Vec::new();
    for parameter in &definition.parameters {
        if !creates_objects(definition, &project.modules, parameter) {
            continue;
        }
        let value = instance
            .values
            .get(&parameter.key)
            .unwrap_or(&parameter.default);
        for class in classes_in(value) {
            match by_class.iter_mut().find(|(c, _)| *c == class) {
                Some((_, keys)) => keys.push(parameter.key.clone()),
                None => by_class.push((class, vec![parameter.key.clone()])),
            }
        }
    }
    by_class
        .into_iter()
        .filter(|(_, keys)| keys.len() > 1)
        .map(|(class, keys)| {
            let names: Vec<String> = keys
                .iter()
                .map(|k| parameter_label(definition, k))
                .collect();
            let names = joined(names);
            ModuleProblem::warning(
                Some(&definition.key),
                at,
                format!(
                    "{names} both create objects of class {} - their objects can't be told \
                     apart after; give each its own class",
                    class_label(project, class)
                ),
            )
            .about(keys)
        })
        .collect()
}

fn check_definition(
    project: &ProjectSettings,
    definition: &ModuleDefinition,
) -> Vec<ModuleProblem> {
    let key = Some(definition.key.as_str());
    let mut problems = Vec::new();
    let error = |message: String| ModuleProblem::error(key, None, message);
    let named = |message: String| format!("Module {}: {message}", definition.key);

    let mut ids: Vec<StepId> = Vec::new();
    for step in &definition.steps {
        if ids.contains(&step.id) {
            problems.push(error(named(format!(
                "two steps have the id {} - its parameters can't tell which they set",
                step.id
            ))));
        }
        ids.push(step.id);
    }

    for parameter in &definition.parameters {
        if parameter.bindings.is_empty() {
            problems.push(
                ModuleProblem::warning(
                    key,
                    None,
                    named(format!("parameter \"{}\" sets nothing", parameter.label)),
                )
                .about(vec![parameter.key.clone()]),
            );
            continue;
        }
        // What kind of setting each binding sets - all the same, or the
        // parameter's one value can't fit them all.
        let mut kinds = Vec::new();
        for binding in &parameter.bindings {
            let Some(step) = definition.steps.iter().find(|s| s.id == binding.step) else {
                // Expansion reports a missing step.
                continue;
            };
            if let Some(command) = step.command() {
                match setting_at(command, &binding.param) {
                    Some((setting, label)) => kinds.push((setting, label, binding)),
                    None => problems.push(error(named(format!(
                        "parameter \"{}\" is bound to {} of step {}, which {} doesn't have",
                        parameter.label,
                        binding.param,
                        binding.step,
                        command.name()
                    )))),
                }
            }
        }
        if let Some((first_setting, first, _)) = kinds.first()
            && let Some((_, other, binding)) = kinds
                .iter()
                .find(|(setting, _, _)| !same_kind(first_setting, setting))
        {
            problems.push(
                error(named(format!(
                    "parameter \"{}\" sets {first} and {other}, which are different kinds of \
                     setting",
                    parameter.label
                )))
                .about(vec![parameter.key.clone()])
                .fixed_by(ProblemFix::RemoveBinding {
                    module: definition.key.clone(),
                    parameter: parameter.key.clone(),
                    step: binding.step,
                    path: binding.param.clone(),
                    label: format!("{other} (step {})", binding.step),
                }),
            );
        }
    }

    // The module at its defaults: what a run would refuse.
    let at_defaults = PipelineStepSettings {
        id: StepId::UNASSIGNED,
        enabled: true,
        content: StepContent::Module(ModuleInstance {
            key: definition.key.clone(),
            values: Default::default(),
        }),
        note: String::new(),
    };
    if let Err(e) = expand_step(&at_defaults, &project.modules, &mut ScopeCounter::default()) {
        problems.push(error(e.to_string()));
    }

    // A script counts as the commands it calls.
    let own = definition.steps.iter().flat_map(|step| {
        own_commands(step, &project.modules)
            .into_iter()
            .map(move |command| (step, command))
    });
    for (step, command) in own {
        if let PipelineCommand::ColocalizeObjects(coloc) = &command
            && let Some(local) = coloc
                .classes_to_coloc
                .iter()
                .find(|c| matches!(c, ObjectClass::Local(_)))
        {
            problems.push(ModuleProblem::warning(
                key,
                None,
                named(format!(
                    "step {} colocalizes with the module class {} - its links are dropped when \
                     the module is done, so the results have no colocalization counts for it",
                    step.id,
                    local.to_text()
                )),
            ));
        }
        if let PipelineCommand::RelateObjects(relate) = &command
            && let Some(local) = relate
                .parent_classes
                .iter()
                .find(|c| matches!(c, ObjectClass::Local(_)))
        {
            problems.push(ModuleProblem::warning(
                key,
                None,
                named(format!(
                    "step {} links to parents of the module class {} - those links are dropped \
                     when the module is done, so the results have no children per parent for it",
                    step.id,
                    local.to_text()
                )),
            ));
        }
        problems.extend(missing_created_classes(project, &command).into_iter().map(
            |(message, id, path)| {
                ModuleProblem::warning(key, None, named(message))
                    .about(parameters_setting(
                        definition,
                        &project.modules,
                        &[step.id],
                        &path,
                    ))
                    .fixed_by(ProblemFix::AddClass(id))
            },
        ));
    }
    problems
}

/// The project classes `command` creates objects of that the project
/// doesn't have: a message, the class, and the setting giving it.
fn missing_created_classes(
    project: &ProjectSettings,
    command: &PipelineCommand,
) -> Vec<(String, u32, String)> {
    let mut missing: Vec<(String, u32, String)> = Vec::new();
    for (path, class) in created_classes(command) {
        let ObjectClass::Global(n) = class else {
            continue;
        };
        if project.classification.classes().iter().any(|c| c.id == n)
            || missing.iter().any(|(_, m, _)| *m == n)
        {
            continue;
        }
        let message = match (command, path.split('.').nth(1)) {
            (PipelineCommand::ExtractObjects(extract), Some(index)) => {
                let segmentation = index
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| extract.class_mapping.get(i))
                    .map_or(0, |m| m.segmentation_class.0);
                format!(
                    "Extract Objects maps segmentation class {segmentation} to class {n}, which \
                     the project doesn't have"
                )
            }
            _ => format!(
                "{} creates objects of class {n}, which the project doesn't have",
                command.name()
            ),
        };
        missing.push((message, n, path));
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_used_more_than_once_are_grouped_whatever_their_case() {
        let names = [
            "pearson_01",
            "texture_01",
            "Pearson_01",
            "x",
            "PEARSON_01",
            "X",
        ];
        assert_eq!(
            same_names(&names, |n| n),
            [vec![0, 2, 4], vec![3, 5]],
            "texture_01 is used once"
        );
    }
    use crate::modules::editing::{ClassRole, create_module, plan_module};
    use evanalyzer_cfg::core_types::{ModuleParamKey, SegmentationClass};
    use evanalyzer_cfg::settings::classification_settings::Class;
    use evanalyzer_cfg::settings::modules::{ModuleParameterDef, ParamBinding, ParamValue};
    use evanalyzer_cfg::settings::pipeline_command_settings::{
        BlurSettings, ColocalizeObjectsSettings, ExtractClassMappingSettings,
        ExtractObjectsSettings, RelateObjectsSettings, VoronoiSettings,
    };
    use evanalyzer_cfg::settings::pipeline_settings::PipelineSettings;

    #[test]
    fn a_pipeline_for_some_images_needs_its_groups_and_no_dataset_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::TrackLapSettings;
        use evanalyzer_cfg::settings::pipeline_settings::RunsOn;
        let mut project = ProjectSettings::default();
        project.images.list = evanalyzer_cfg::settings::images_settings::ImageList(
            std::sync::Arc::new([("control_01.tif".into(), Default::default())].into()),
        );
        let track = PipelineCommand::TrackLap(TrackLapSettings::default());
        project.pipelines = vec![nuclei(vec![step(1, track)])];
        assert!(super::check_runs_on(&project).is_empty());

        let on = |name: &str| RunsOn::Groups([name.to_string()].into());
        project.pipelines[0].runs_on = on("control");
        let problems = super::check_runs_on(&project);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].step, Some((PipelineId(1), StepId(1))));

        project.pipelines[0].runs_on = on("sample");
        let problems = super::check_runs_on(&project);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(problems[0].step, Some((PipelineId(1), StepId::UNASSIGNED)));
        assert!(problems.iter().all(|p| p.severity == Severity::Error));
    }

    /// One pipeline for the control images, one for the samples, both into
    /// one class: no image gets objects of both, so nothing to warn about.
    #[test]
    fn pipelines_that_share_no_image_may_create_the_same_class() {
        use evanalyzer_cfg::settings::pipeline_settings::RunsOn;
        let mut project = ProjectSettings::default();
        project.images.list =
            evanalyzer_cfg::settings::images_settings::ImageList(std::sync::Arc::new(
                ["control_01.tif", "sample_01.tif"]
                    .map(|n| (n.into(), Default::default()))
                    .into(),
            ));
        let extract = PipelineCommand::ExtractObjects(ExtractObjectsSettings {
            class_mapping: vec![ExtractClassMappingSettings {
                segmentation_class: SegmentationClass(1),
                object_class: ObjectClass::Global(1),
            }],
            ..Default::default()
        });
        let mut second = nuclei(vec![step(1, extract.clone())]);
        second.id = PipelineId(2);
        project.pipelines = vec![nuclei(vec![step(1, extract)]), second];
        let warned = |project: &ProjectSettings| {
            check_project(project)
                .iter()
                .filter(|p| p.message.contains("can't be told apart"))
                .count()
        };
        assert_eq!(warned(&project), 2);
        let on = |name: &str| RunsOn::Groups([name.to_string()].into());
        project.pipelines[0].runs_on = on("control");
        assert_eq!(warned(&project), 2, "the other runs on every image");
        project.pipelines[1].runs_on = on("sample");
        assert_eq!(warned(&project), 0);
    }

    /// A dataset step (here tracking) on an intermediate class: a warning
    /// at the step - it reads the results, which have none of its objects -
    /// that "Store class" fixes. Not for a stored class or a disabled step.
    #[test]
    fn a_dataset_step_on_an_intermediate_class_is_warned_and_fixed_by_storing_it() {
        use evanalyzer_cfg::settings::classification_settings::ClassResults;
        use evanalyzer_cfg::settings::pipeline_command_settings::TrackLapSettings;
        let track = |class: u32| {
            PipelineCommand::TrackLap(TrackLapSettings {
                object_class: ObjectClass::Global(class),
                ..Default::default()
            })
        };
        let mut project = ProjectSettings::default();
        for (id, results) in [(1, ClassResults::Objects), (2, ClassResults::Intermediate)] {
            project.classification.classes_mut().push(Class {
                id,
                color: 0,
                name: format!("c{id}"),
                notes: String::new(),
                results,
            });
        }
        let mut disabled = step(3, track(2));
        disabled.enabled = false;
        project.pipelines = vec![nuclei(vec![step(1, track(1)), step(2, track(2)), disabled])];

        let warned: Vec<ModuleProblem> = check_project(&project)
            .into_iter()
            .filter(|p| matches!(p.fix, Some(ProblemFix::StoreClass(_))))
            .collect();
        assert_eq!(warned.len(), 1, "{warned:?}");
        let problem = &warned[0];
        assert_eq!(problem.severity, Severity::Warning);
        assert_eq!(problem.step, Some((PipelineId(1), StepId(2))));
        assert!(
            problem.message.contains("class 2 “c2”"),
            "{}",
            problem.message
        );
        assert_eq!(ProblemFix::StoreClass(2).label(), "Store class 2");

        assert!(apply_fix(&mut project, &ProblemFix::StoreClass(2)));
        assert_eq!(
            project.classification.classes()[2].results,
            ClassResults::Objects
        );
        assert!(
            !apply_fix(&mut project, &ProblemFix::StoreClass(2)),
            "already stored"
        );
        assert!(
            !check_project(&project)
                .iter()
                .any(|p| matches!(p.fix, Some(ProblemFix::StoreClass(_))))
        );
    }

    fn step(id: u32, command: PipelineCommand) -> PipelineStepSettings {
        PipelineStepSettings {
            id: StepId(id),
            enabled: true,
            content: StepContent::Command(command),
            note: String::new(),
        }
    }

    fn uses(id: u32, key: &str, values: &[(u32, ParamValue)]) -> PipelineStepSettings {
        PipelineStepSettings {
            id: StepId(id),
            enabled: true,
            content: StepContent::Module(ModuleInstance {
                key: key.into(),
                values: values
                    .iter()
                    .map(|(k, v)| (ModuleParamKey(k.to_string()), v.clone()))
                    .collect(),
            }),
            note: String::new(),
        }
    }

    fn blur() -> PipelineCommand {
        PipelineCommand::Blur(BlurSettings::default())
    }

    fn pearson(name: &str) -> PipelineCommand {
        let mut command = PipelineCommand::default_for_key("measure_image_colocalization").unwrap();
        *command.measurement_id_mut().unwrap() = name.into();
        command
    }

    fn nuclei(steps: Vec<PipelineStepSettings>) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(1),
            name: "Nuclei".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps,
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    fn messages_at(problems: &[ModuleProblem], step: u32) -> Vec<&str> {
        problems
            .iter()
            .filter(|p| p.step == Some((PipelineId(1), StepId(step))))
            .map(|p| p.message.as_str())
            .collect()
    }

    /// Each measurement step needs an ID of its own (case aside) made of
    /// letters, digits and _.
    #[test]
    fn a_measurement_id_used_twice_or_not_valid_is_reported_at_its_steps() {
        let mut project = ProjectSettings::default();
        project.pipelines.push(nuclei(vec![
            step(1, pearson("coloc")),
            step(2, pearson("COLOC")),
            step(3, pearson("bad name")),
        ]));
        let problems = check_project(&project);
        assert_eq!(
            messages_at(&problems, 1),
            [
                "The measurement ID “coloc” is also used by step 2 of “Nuclei” - each \
              measurement step needs its own"
            ]
        );
        assert!(messages_at(&problems, 2)[0].contains("also used by step 1 of “Nuclei”"));
        assert!(messages_at(&problems, 3)[0].contains("may only have letters, digits and _"));
    }

    /// A module used twice measures under one ID in its definition - each
    /// use names it itself in a run, so that's fine.
    #[test]
    fn a_module_measuring_used_twice_is_no_problem() {
        let mut project = ProjectSettings::default();
        project.modules.push(ModuleDefinition {
            key: "COLOC".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![step(1, pearson("coloc"))],
            parameters: vec![],
            origin: None,
        });
        project
            .pipelines
            .push(nuclei(vec![uses(4, "COLOC", &[]), uses(9, "COLOC", &[])]));
        let problems = check_project(&project);
        for at in [4, 9] {
            assert!(messages_at(&problems, at).is_empty(), "{problems:?}");
        }
    }

    /// In one module definition each measurement step needs its own ID.
    #[test]
    fn a_module_with_one_measurement_id_twice_is_told() {
        let mut project = ProjectSettings::default();
        project.modules.push(ModuleDefinition {
            key: "COLOC".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![step(1, pearson("coloc")), step(2, pearson("COLOC"))],
            parameters: vec![],
            origin: None,
        });
        let problems = check_project(&project);
        let messages: Vec<&str> = problems
            .iter()
            .filter(|p| p.module.as_deref() == Some("COLOC"))
            .map(|p| p.message.as_str())
            .collect();
        assert_eq!(messages.len(), 1, "{problems:?}");
        assert!(
            messages[0].contains("more than once (its steps 1, 2)"),
            "{}",
            messages[0]
        );
    }

    /// Module SMOOTH (a blur, its kernel size parameter 1) used by pipeline 1.
    fn project() -> ProjectSettings {
        let mut project = ProjectSettings::default();
        project.modules.push(ModuleDefinition {
            key: "SMOOTH".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![step(1, blur())],
            parameters: vec![ModuleParameterDef {
                key: ModuleParamKey::from("1"),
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
        });
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "p".into(),
            description: None,
            image_source: Default::default(),
            enabled: true,
            steps: vec![uses(1, "SMOOTH", &[])],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        project
    }

    fn messages(problems: &[ModuleProblem]) -> Vec<String> {
        problems.iter().map(|p| p.message.clone()).collect()
    }

    #[test]
    fn a_working_project_has_no_problems() {
        assert_eq!(check_modules(&project()), []);
    }

    #[test]
    fn a_missing_module_and_a_value_that_doesnt_fit_are_reported_at_the_step() {
        let mut project = project();
        project.pipelines[0].steps.push(uses(2, "MISSING", &[]));
        project.pipelines[0]
            .steps
            .push(uses(3, "SMOOTH", &[(1, ParamValue::Text("big".into()))]));
        let problems = check_modules(&project);
        assert_eq!(problems.len(), 2, "{:?}", messages(&problems));
        assert_eq!(problems[0].step, Some((PipelineId(1), StepId(2))));
        assert!(problems[0].message.contains("isn't defined"));
        assert_eq!(problems[1].step, Some((PipelineId(1), StepId(3))));
        assert!(
            problems[1].message.contains("doesn't accept \"big\""),
            "{}",
            problems[1].message
        );
        assert!(step_problem(&project, &project.pipelines[0].steps[2]).is_some());
        assert!(step_problem(&project, &project.pipelines[0].steps[0]).is_none());
    }

    #[test]
    fn a_broken_module_is_reported_once_not_at_every_step_using_it() {
        let mut project = project();
        project.modules[0].parameters[0].bindings[0].param = "no_such".into();
        project.pipelines[0].steps.push(uses(2, "SMOOTH", &[]));
        let problems = check_modules(&project);
        assert!(
            problems.iter().all(|p| p.step.is_none()),
            "{:?}",
            messages(&problems)
        );
        assert!(problems.iter().any(|p| p.message.contains("no_such")));
    }

    #[test]
    fn duplicate_keys_and_steps_and_a_parameter_of_two_kinds_are_errors() {
        let mut project = project();
        let mut copy = project.modules[0].clone();
        copy.steps.push(step(
            1,
            PipelineCommand::Voronoi(VoronoiSettings::default()),
        ));
        copy.parameters[0].bindings.push(ParamBinding {
            step: StepId(1),
            param: "output_class".into(),
        });
        project.modules.push(copy);
        let text = messages(&check_modules(&project)).join("\n");
        assert!(text.contains("Two modules have the key SMOOTH"), "{text}");
        assert!(text.contains("two steps have the id 1"), "{text}");
    }

    #[test]
    fn a_parameter_binding_a_number_and_a_class_is_an_error() {
        let mut project = project();
        let definition = &mut project.modules[0];
        definition.steps.push(step(
            2,
            PipelineCommand::Voronoi(VoronoiSettings::default()),
        ));
        definition.parameters[0].bindings.push(ParamBinding {
            step: StepId(2),
            param: "output_class".into(),
        });
        let text = messages(&check_module(&project, "SMOOTH")).join("\n");
        assert!(text.contains("different kinds of setting"), "{text}");
    }

    #[test]
    fn warnings_for_local_colocalization_unbound_parameters_and_missing_mapped_classes() {
        let mut project = project();
        project.classification.classes_mut().push(Class {
            id: 1,
            ..Default::default()
        });
        let definition = &mut project.modules[0];
        definition.classes.push(Class {
            id: 1,
            ..Default::default()
        });
        definition.steps.push(step(
            2,
            PipelineCommand::ColocalizeObjects(ColocalizeObjectsSettings {
                classes_to_coloc: vec![ObjectClass::Global(1), ObjectClass::Local(1)],
                ..Default::default()
            }),
        ));
        definition.steps.push(step(
            3,
            PipelineCommand::RelateObjects(RelateObjectsSettings {
                child_classes: vec![ObjectClass::Global(1)],
                parent_classes: vec![ObjectClass::Local(1)],
                ..Default::default()
            }),
        ));
        definition.parameters.push(ModuleParameterDef {
            key: ModuleParamKey::from("2"),
            label: "Nothing".into(),
            description: String::new(),
            section: String::new(),
            default: ParamValue::Int(1),
            bindings: vec![],
        });
        project.pipelines[0].steps.push(step(
            2,
            PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                class_mapping: vec![ExtractClassMappingSettings {
                    segmentation_class: SegmentationClass(1),
                    object_class: ObjectClass::Global(9),
                }],
                ..Default::default()
            }),
        ));
        let problems = check_modules(&project);
        assert!(
            problems.iter().all(|p| p.severity == Severity::Warning),
            "{:?}",
            messages(&problems)
        );
        let text = messages(&problems).join("\n");
        assert!(
            text.contains("colocalizes with the module class L1"),
            "{text}"
        );
        assert!(
            text.contains("links to parents of the module class L1"),
            "{text}"
        );
        assert!(text.contains("\"Nothing\" sets nothing"), "{text}");
        assert!(
            text.contains("to class 9, which the project doesn't have"),
            "{text}"
        );
    }

    #[test]
    fn a_module_made_by_create_module_passes_the_checks() {
        let mut project = ProjectSettings::default();
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "p".into(),
            description: None,
            image_source: Default::default(),
            enabled: true,
            steps: vec![step(1, blur()), step(2, blur())],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        let plan = plan_module(&project, PipelineId(1), 0..=1).unwrap();
        let roles: Vec<(ObjectClass, ClassRole)> = plan
            .classes
            .iter()
            .map(|c| (c.class, c.suggested))
            .collect();
        create_module(&mut project, PipelineId(1), 0..=1, "Twice", &roles).unwrap();
        assert_eq!(check_modules(&project), []);
    }

    /// One parameter setting the input classes of a classify step and the
    /// classes of a colocalization: both class lists, whatever they hold.
    #[test]
    fn class_lists_holding_different_classes_are_one_kind() {
        use evanalyzer_cfg::settings::pipeline_command_settings::ClassifyObjectsSettings;
        let mut project = project();
        let definition = &mut project.modules[0];
        definition.steps = vec![
            step(
                1,
                PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                    input_classes: vec![ObjectClass::Global(1)],
                    ..Default::default()
                }),
            ),
            step(
                2,
                PipelineCommand::ColocalizeObjects(ColocalizeObjectsSettings {
                    classes_to_coloc: vec![
                        ObjectClass::Global(1),
                        ObjectClass::Global(2),
                        ObjectClass::Global(3),
                    ],
                    ..Default::default()
                }),
            ),
        ];
        definition.parameters[0].default = ParamValue::Int(1);
        definition.parameters[0].bindings = vec![
            ParamBinding {
                step: StepId(1),
                param: "input_classes".into(),
            },
            ParamBinding {
                step: StepId(2),
                param: "classes_to_coloc".into(),
            },
        ];
        let text = messages(&check_module(&project, "SMOOTH")).join("\n");
        assert!(!text.contains("different kinds"), "{text}");
    }

    #[test]
    fn a_parameter_of_two_kinds_can_stop_setting_the_other() {
        let mut project = project();
        let definition = &mut project.modules[0];
        definition.steps.push(step(
            2,
            PipelineCommand::Voronoi(VoronoiSettings::default()),
        ));
        definition.parameters[0].bindings.push(ParamBinding {
            step: StepId(2),
            param: "output_class".into(),
        });
        let problems = check_module(&project, "SMOOTH");
        let fix = problems
            .iter()
            .find_map(|p| p.fix.clone())
            .expect("a fix for the second binding");
        assert!(fix.label().starts_with("Stop setting"), "{}", fix.label());
        assert!(apply_fix(&mut project, &fix));
        assert_eq!(project.modules[0].parameters[0].bindings.len(), 1);
        assert_eq!(check_module(&project, "SMOOTH"), []);
    }

    /// The project's mistakes in small: SPOTS detects spots (its "Spot"
    /// parameters) and beads ("Bead"), and removes spots on beads.
    fn spots_project() -> ProjectSettings {
        use evanalyzer_cfg::core_types::ImageChannelIdx;
        use evanalyzer_cfg::settings::images_settings::{
            ChannelSettings, ImageEntry, SeriesSettings,
        };
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ClassifyObjectsSettings, LoadChannelSettings,
        };
        let extract = |class: u32| {
            PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                class_mapping: vec![ExtractClassMappingSettings {
                    segmentation_class: SegmentationClass(1),
                    object_class: ObjectClass::Global(class),
                }],
                ..Default::default()
            })
        };
        let parameter =
            |key: &str, section: &str, label: &str, default: i64, bindings: &[(u32, &str)]| {
                ModuleParameterDef {
                    key: ModuleParamKey::from(key),
                    label: label.into(),
                    description: String::new(),
                    section: section.into(),
                    default: ParamValue::Int(default),
                    bindings: bindings
                        .iter()
                        .map(|(step, param)| ParamBinding {
                            step: StepId(*step),
                            param: param.to_string(),
                        })
                        .collect(),
                }
            };
        let mut project = ProjectSettings::default();
        for (id, name) in [(1, "Spot"), (2, "Bead")] {
            project.classification.classes_mut().push(Class {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        let mut series = SeriesSettings::default();
        for (channel, name) in ["CY5", "FITC"].iter().enumerate() {
            series.channels.insert(
                channel as i32,
                ChannelSettings {
                    name: name.to_string(),
                    ..Default::default()
                },
            );
        }
        project.images.list.insert(
            "a.vsi".into(),
            ImageEntry {
                series: [(0, series)].into(),
                ..Default::default()
            },
        );
        let mut definition = ModuleDefinition {
            key: "SPOTS".into(),
            meta: Default::default(),
            classes: vec![],
            steps: vec![
                step(
                    1,
                    PipelineCommand::LoadChannel(LoadChannelSettings {
                        channel: ImageChannelIdx(0),
                        projection: evanalyzer_cfg::settings::pipeline_command_settings::MathLoadChannelChannelZProjectionSettings::Auto,
                        z_index: 0,
                    }),
                ),
                step(2, extract(1)),
                step(
                    3,
                    PipelineCommand::LoadChannel(LoadChannelSettings {
                        channel: ImageChannelIdx(1),
                        projection: evanalyzer_cfg::settings::pipeline_command_settings::MathLoadChannelChannelZProjectionSettings::Auto,
                        z_index: 0,
                    }),
                ),
                step(4, extract(2)),
                step(
                    5,
                    PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                        input_classes: vec![ObjectClass::Global(1)],
                        overlapping_with: ObjectClass::Global(2),
                        ..Default::default()
                    }),
                ),
            ],
            parameters: vec![
                parameter("spot_channel", "Spot", "Channel", 0, &[(1, "channel")]),
                parameter(
                    "spot_class",
                    "Spot",
                    "Output class",
                    1,
                    &[(2, "class_mapping.0.object_class"), (5, "input_classes")],
                ),
                parameter("bead_channel", "Bead", "Channel", 1, &[(3, "channel")]),
                parameter(
                    "bead_class",
                    "Bead",
                    "Output class",
                    2,
                    &[(4, "class_mapping.0.object_class"), (5, "overlapping_with")],
                ),
            ],
            origin: None,
        };
        definition.meta.name = "Spots".into();
        project.modules.push(definition);
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "Spots".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![uses(1, "SPOTS", &[])],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        project
    }

    fn set(project: &mut ProjectSettings, step: usize, key: &str, value: i64) {
        let StepContent::Module(instance) = &mut project.pipelines[0].steps[step].content else {
            panic!("a module step");
        };
        instance
            .values
            .insert(ModuleParamKey::from(key), ParamValue::Int(value));
    }

    /// Z-stacks as volumes (3D): every command that works on planes only is
    /// an error at its step - for now all of them.
    #[test]
    fn volumes_are_refused_by_commands_working_on_planes_only() {
        use evanalyzer_cfg::settings::images_settings::{ZStackHandling, ZStackSettings};
        let mut project = spots_project();
        let volume_errors = |project: &ProjectSettings| -> Vec<ModuleProblem> {
            check_project(project)
                .into_iter()
                .filter(|p| p.severity == Severity::Error && p.message.contains("volumes (3D)"))
                .collect()
        };
        assert_eq!(volume_errors(&project), [], "planes: no error");

        project.images.settings.z_stack = Some(ZStackSettings {
            z_projection: ZStackHandling::Volume3d,
            z_range: None,
        });
        let errors = volume_errors(&project);
        assert!(!errors.is_empty());
        assert!(
            errors.iter().all(|e| e.step.is_some()),
            "{:?}",
            messages(&errors)
        );
        assert!(
            errors[0].message.contains("on planes (2D) only"),
            "{}",
            errors[0].message
        );
    }

    /// A Classify Objects or AI Object Classifier step with neither input
    /// classes nor a segmentation class classifies nothing (the run skips
    /// it): a warning at the step, gone once either is chosen.
    #[test]
    fn a_classifier_selecting_no_objects_warns() {
        use evanalyzer_cfg::core_types::SegmentationClass;
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            AiObjectClassifierSettings, ClassifyObjectsSettings,
        };
        let warnings = |command: PipelineCommand| -> Vec<ModuleProblem> {
            let mut project = ProjectSettings::default();
            project.pipelines.push(nuclei(vec![step(5, command)]));
            check_project(&project)
                .into_iter()
                .filter(|p| p.message.contains("classifies nothing"))
                .collect()
        };
        let classify = |input_classes: Vec<ObjectClass>,
                        origin_segmentation: Vec<SegmentationClass>| {
            PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                input_classes,
                origin_segmentation,
                ..Default::default()
            })
        };
        let ai = |input_classes: Vec<ObjectClass>, origin_segmentation: Vec<SegmentationClass>| {
            PipelineCommand::AiObjectClassifier(AiObjectClassifierSettings {
                input_classes,
                origin_segmentation,
                ..Default::default()
            })
        };

        let makers: [fn(Vec<ObjectClass>, Vec<SegmentationClass>) -> PipelineCommand; 2] =
            [classify, ai];
        for make in makers {
            let found = warnings(make(vec![], vec![]));
            assert_eq!(found.len(), 1, "{:?}", messages(&found));
            assert_eq!(found[0].severity, Severity::Warning);
            assert_eq!(found[0].step, Some((PipelineId(1), StepId(5))));

            let with_classes = make(vec![ObjectClass::Global(1)], vec![]);
            assert_eq!(warnings(with_classes), [], "input classes chosen");
            let with_segmentation = make(vec![], vec![SegmentationClass(1)]);
            assert_eq!(
                warnings(with_segmentation),
                [],
                "a segmentation class chosen"
            );
        }
    }

    /// A Load Image Channel step with its own projection while the project
    /// analyzes each z-plane: a warning at the step, for a command step and
    /// inside a module; none with the default (one plane) or a projection.
    #[test]
    fn a_projection_of_its_own_while_planes_are_analyzed_one_by_one_warns() {
        use evanalyzer_cfg::core_types::ImageChannelIdx;
        use evanalyzer_cfg::settings::images_settings::{ZStackHandling, ZStackSettings};
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            LoadChannelSettings, MathLoadChannelChannelZProjectionSettings as Projection,
        };
        let mut project = spots_project();
        project.pipelines.push(PipelineSettings {
            id: PipelineId(2),
            name: "Nuclei".into(),
            description: None,
            image_source: ImageAddress::None,
            enabled: true,
            steps: vec![step(
                7,
                PipelineCommand::LoadChannel(LoadChannelSettings {
                    channel: ImageChannelIdx(0),
                    projection: Projection::MaxIntensity,
                    z_index: 0,
                }),
            )],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        let warnings = |project: &ProjectSettings| -> Vec<ModuleProblem> {
            check_project(project)
                .into_iter()
                .filter(|p| p.severity == Severity::Warning && p.message.contains("one by one"))
                .collect()
        };
        let z_stack = |z_projection, z_range| {
            Some(ZStackSettings {
                z_projection,
                z_range,
            })
        };

        assert_eq!(warnings(&project), [], "the default: one plane");
        project.images.settings.z_stack = z_stack(ZStackHandling::MaxIntensity, None);
        assert_eq!(warnings(&project), [], "the project projects too");
        project.images.settings.z_stack = z_stack(ZStackHandling::SingleStack, Some(2..=2));
        assert_eq!(warnings(&project), [], "one plane");

        for one_by_one in [
            z_stack(ZStackHandling::AllStacks, None),
            z_stack(ZStackHandling::SingleStack, Some(0..=3)),
        ] {
            project.images.settings.z_stack = one_by_one;
            let found = warnings(&project);
            assert_eq!(found.len(), 1, "{:?}", messages(&found));
            assert_eq!(found[0].step, Some((PipelineId(2), StepId(7))));
            assert!(
                found[0]
                    .message
                    .starts_with("LoadChannel loads its channel with a z-projection"),
                "{}",
                found[0].message
            );
        }

        // Inside a module: at the step using it.
        let PipelineCommand::LoadChannel(load) = (match &mut project.modules[0].steps[0].content {
            StepContent::Command(command) => command,
            _ => panic!("a command"),
        }) else {
            panic!("LoadChannel");
        };
        load.projection = Projection::None;
        load.z_index = 1;
        let found = warnings(&project);
        assert_eq!(found.len(), 2, "{:?}", messages(&found));
        let inside = found
            .iter()
            .find(|p| p.step == Some((PipelineId(1), StepId(1))))
            .unwrap();
        assert!(
            inside.message.starts_with("“Spots” loads"),
            "{}",
            inside.message
        );
        assert_eq!(inside.detail, "LoadChannel (its step 1)");
    }

    #[test]
    fn the_spots_project_at_its_defaults_has_no_problems() {
        assert_eq!(
            messages(&check_project(&spots_project())),
            Vec::<String>::new()
        );
    }

    /// Beads given the spots' class: the spots on beads are then compared
    /// with spots, and beads count as spots.
    #[test]
    fn two_parameters_creating_one_class_are_named_at_the_step() {
        let mut project = spots_project();
        set(&mut project, 0, "bead_class", 1);
        let problems = check_project(&project);
        let collision = problems
            .iter()
            .find(|p| p.message.contains("both create objects of class 1 “Spot”"))
            .unwrap_or_else(|| panic!("{:?}", messages(&problems)));
        assert_eq!(collision.step, Some((PipelineId(1), StepId(1))));
        assert!(
            collision
                .message
                .starts_with("“Output class” (Spot) and “Output class” (Bead)"),
            "{}",
            collision.message
        );
        assert_eq!(
            collision.parameters,
            [
                ModuleParamKey::from("spot_class"),
                ModuleParamKey::from("bead_class")
            ]
        );
        let overlap = problems
            .iter()
            .find(|p| {
                p.message
                    .contains("overlapping other class 1 “Spot” objects")
            })
            .unwrap_or_else(|| panic!("{:?}", messages(&problems)));
        assert!(
            overlap
                .message
                .starts_with("“Output class” (Bead) and “Output class” (Spot) are class 1"),
            "{}",
            overlap.message
        );
        assert_eq!(overlap.detail, "ClassifyObjects (its step 5)");
        assert_eq!(
            overlap.parameters,
            [
                ModuleParamKey::from("bead_class"),
                ModuleParamKey::from("spot_class")
            ]
        );
    }

    #[test]
    fn a_channel_the_images_dont_have_is_an_error_at_the_parameter_setting_it() {
        let mut project = spots_project();
        set(&mut project, 0, "bead_channel", 3);
        project.pipelines[0].image_source = ImageAddress::Channel(2);
        let problems = check_project(&project);
        let errors: Vec<&ModuleProblem> = problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 2, "{:?}", messages(&problems));
        assert_eq!(
            errors[0].message,
            "The pipeline “Spots” itself starts from channel 2 (its image source - ✎ edits \
             it), but the images have only channels 0–1 (CY5, FITC)"
        );
        assert_eq!(errors[0].step, Some((PipelineId(1), StepId::UNASSIGNED)));
        assert_eq!(
            errors[1].message,
            "“Channel” (Bead) is channel 3, but the images have only channels 0–1 (CY5, FITC)",
            "named as the step's card shows it"
        );
        assert_eq!(
            errors[1].detail, "LoadChannel (its step 3)",
            "for debug mode"
        );
        assert_eq!(errors[1].parameters, [ModuleParamKey::from("bead_channel")]);
    }

    #[test]
    fn a_class_created_by_two_steps_is_reported_at_both() {
        let mut project = spots_project();
        project.pipelines[0].steps.push(step(
            2,
            PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                class_mapping: vec![ExtractClassMappingSettings {
                    segmentation_class: SegmentationClass(1),
                    object_class: ObjectClass::Global(2),
                }],
                ..Default::default()
            }),
        ));
        let problems = check_project(&project);
        let at: Vec<Option<(PipelineId, StepId)>> = problems
            .iter()
            .filter(|p| p.message.contains("“Bead”") && p.message.contains("one class"))
            .map(|p| p.step)
            .collect();
        assert_eq!(
            at,
            [
                Some((PipelineId(1), StepId(1))),
                Some((PipelineId(1), StepId(2)))
            ],
            "{:?}",
            messages(&problems)
        );
        assert!(
            problems.iter().any(|p| p.message
                == "“Output class” (Bead) is class 2 “Bead” - but the pipeline “Spots” at #2 \
                    (ExtractObjects) gives new objects that class too; objects of both end up \
                    in one class and can't be told apart"),
            "the module step names its parameter: {:?}",
            messages(&problems)
        );
        assert!(
            problems.iter().any(|p| p.message
                == "Class 2 “Bead” is also given to new objects by the pipeline “Spots” at #1 \
                    (“Spots”) - objects of both end up in one class and can't be told apart"),
            "{:?}",
            messages(&problems)
        );
    }

    #[test]
    fn a_class_a_step_creates_and_the_project_lacks_can_be_added() {
        let mut project = spots_project();
        set(&mut project, 0, "bead_class", 7);
        let problems = check_project(&project);
        let missing = problems
            .iter()
            .find(|p| p.fix == Some(ProblemFix::AddClass(7)))
            .unwrap_or_else(|| panic!("{:?}", messages(&problems)));
        assert_eq!(missing.parameters, [ModuleParamKey::from("bead_class")]);
        assert_eq!(missing.fix.as_ref().unwrap().label(), "Add class 7");
        assert!(apply_fix(&mut project, missing.fix.as_ref().unwrap()));
        assert!(project.classification.classes().iter().any(|c| c.id == 7));
        assert!(
            !check_project(&project)
                .iter()
                .any(|p| p.fix == Some(ProblemFix::AddClass(7)))
        );
        assert!(
            !apply_fix(&mut project, &ProblemFix::AddClass(7)),
            "added already"
        );
    }

    #[test]
    fn a_class_worked_on_that_no_step_gives_objects_is_reported() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ClassifyObjectsSettings, LoadAnnotatedObjectsSettings,
        };
        let classify = |input: u32, output: ObjectClass| {
            PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                input_classes: vec![ObjectClass::Global(input)],
                output_class: output,
                ..Default::default()
            })
        };
        let mut project = spots_project();
        project.classification.classes_mut().push(Class {
            id: 9,
            name: "Dim".into(),
            ..Default::default()
        });
        project.pipelines[0]
            .steps
            .push(step(2, classify(9, ObjectClass::Unset)));
        let unmade = |project: &ProjectSettings| -> Vec<String> {
            check_project(project)
                .into_iter()
                .filter(|p| p.message.contains("nothing to work on"))
                .map(|p| p.message)
                .collect()
        };
        assert_eq!(
            unmade(&project),
            [
                "ClassifyObjects works on class 9 “Dim”, but no step gives any object that \
              class - there's nothing to work on"
            ]
        );

        // A second step working on it: still one warning, at the first.
        project.pipelines[0]
            .steps
            .push(step(3, classify(9, ObjectClass::Unset)));
        let grouped = unmade(&project);
        assert_eq!(grouped.len(), 1, "{grouped:?}");
        assert!(
            grouped[0].ends_with("- 1 more step of this pipeline works on it too"),
            "{}",
            grouped[0]
        );
        project.pipelines[0].steps.pop();

        // Given by a step of a disabled pipeline: still nothing when run.
        project.pipelines.push(PipelineSettings {
            id: PipelineId(2),
            name: "Off".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: false,
            steps: vec![step(1, classify(1, ObjectClass::Global(9)))],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        assert_eq!(unmade(&project).len(), 1);
        // Enabled: spots are classified as class 9.
        project.pipelines[1].enabled = true;
        assert_eq!(unmade(&project), Vec::<String>::new());

        // Annotations loaded with their classes may bring any class.
        project.pipelines[1].steps = vec![step(
            1,
            PipelineCommand::LoadAnnotatedObjects(LoadAnnotatedObjectsSettings {
                keep_annotated_classes: true,
                ..Default::default()
            }),
        )];
        assert_eq!(unmade(&project), Vec::<String>::new());
    }

    /// Propagation gives its regions their class: Relate Objects working on
    /// them has something to work on (it was reported as nothing).
    #[test]
    fn the_regions_propagation_grows_are_objects_to_work_on() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            PropagationSettings, RelateObjectsSettings,
        };
        let mut project = spots_project();
        project.classification.classes_mut().push(Class {
            id: 5,
            name: "Cells".into(),
            ..Default::default()
        });
        let relate = step(
            3,
            PipelineCommand::RelateObjects(RelateObjectsSettings {
                child_classes: vec![ObjectClass::Global(1)],
                parent_classes: vec![ObjectClass::Global(5)],
                ..Default::default()
            }),
        );
        let unmade = |project: &ProjectSettings| -> Vec<String> {
            check_project(project)
                .into_iter()
                .filter(|p| p.message.contains("nothing to work on"))
                .map(|p| p.message)
                .collect()
        };
        project.pipelines[0].steps.push(relate);
        assert_eq!(unmade(&project).len(), 1, "no step gives class 5 yet");
        project.pipelines[0].steps.insert(
            1,
            step(
                2,
                PipelineCommand::Propagation(PropagationSettings {
                    seeds: ObjectClass::Global(1),
                    output_class: ObjectClass::Global(5),
                    ..Default::default()
                }),
            ),
        );
        assert_eq!(unmade(&project), Vec::<String>::new());
    }

    /// Without a class mapping, Extract Objects gives each segmentation
    /// class's objects the project class with the same number - nothing to
    /// warn about, and the classes it may make are not "never made".
    #[test]
    fn an_extract_objects_without_a_class_mapping_is_fine() {
        use evanalyzer_cfg::settings::pipeline_command_settings::ClassifyObjectsSettings;
        let mut project = spots_project();
        project.classification.classes_mut().push(Class {
            id: 9,
            name: "Nuclei".into(),
            ..Default::default()
        });
        project.pipelines[0].steps.push(step(
            2,
            PipelineCommand::ExtractObjects(ExtractObjectsSettings {
                class_mapping: vec![],
                ..Default::default()
            }),
        ));
        // Class 9 is made only by the unmapped segmentation class 9.
        project.pipelines[0].steps.push(step(
            3,
            PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                input_classes: vec![ObjectClass::Global(9)],
                output_class: ObjectClass::Unset,
                ..Default::default()
            }),
        ));
        let problems = check_project(&project);
        assert!(
            !problems
                .iter()
                .any(|p| p.message.contains("creates no objects")),
            "{:?}",
            messages(&problems)
        );
        assert!(
            !problems
                .iter()
                .any(|p| p.message.contains("nothing to work on")),
            "{:?}",
            messages(&problems)
        );
    }

    /// A disabled pipeline doesn't run: its channel that doesn't exist, the
    /// classes it creates are no problem.
    #[test]
    fn a_disabled_pipeline_has_no_problems_of_a_run() {
        let mut project = spots_project();
        project.pipelines[0].image_source = ImageAddress::Channel(5);
        project.pipelines.push(project.pipelines[0].clone());
        project.pipelines[1].id = PipelineId(2);
        project.pipelines[0].enabled = false;
        let problems = check_project(&project);
        assert_eq!(problems.len(), 1, "{:?}", messages(&problems));
        assert_eq!(problems[0].step, Some((PipelineId(2), StepId::UNASSIGNED)));
        project.pipelines[1].enabled = false;
        assert_eq!(messages(&check_project(&project)), Vec::<String>::new());
    }

    /// "Remove objects matching criteria" with "Intersecting With" Unset
    /// removes nothing - on purpose, not warned: it's how a module's
    /// optional removal is switched off (Spot Count: no tetraspecks in the
    /// images, so none to remove the spots on).
    #[test]
    fn removing_matching_objects_without_a_criterion_is_no_problem() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            ClassifyObjectsSettings, ObjectClassifyObjectsClassifyMatchHandlingSettings,
        };
        let problems = |overlapping_with| {
            let mut project = spots_project();
            project.pipelines[0].steps.push(step(
                2,
                PipelineCommand::ClassifyObjects(ClassifyObjectsSettings {
                    input_classes: vec![ObjectClass::Global(1)],
                    overlapping_with,
                    match_handling:
                        ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch,
                    ..Default::default()
                }),
            ));
            messages(&check_project(&project))
        };
        assert_eq!(
            problems(ObjectClass::Unset),
            problems(ObjectClass::Global(2))
        );
    }

    // ---- Less common shapes ----

    fn classify(input: Vec<ObjectClass>, overlapping_with: ObjectClass) -> PipelineCommand {
        PipelineCommand::ClassifyObjects(
            evanalyzer_cfg::settings::pipeline_command_settings::ClassifyObjectsSettings {
                input_classes: input,
                overlapping_with,
                ..Default::default()
            },
        )
    }

    fn voronoi(output: u32) -> PipelineCommand {
        PipelineCommand::Voronoi(VoronoiSettings {
            output_class: ObjectClass::Global(output),
            ..Default::default()
        })
    }

    fn module(key: &str, steps: Vec<PipelineStepSettings>) -> ModuleDefinition {
        ModuleDefinition {
            key: key.into(),
            meta: Default::default(),
            classes: vec![],
            steps,
            parameters: vec![],
            origin: None,
        }
    }

    /// Only the problems at the given pipeline step are picked.
    #[test]
    fn the_problems_at_a_step_are_picked_by_pipeline_and_step() {
        let at = |pipeline: u32, step: u32, message: &str| {
            ModuleProblem::error(
                None,
                Some((PipelineId(pipeline), StepId(step))),
                message.into(),
            )
        };
        let problems = [
            at(1, 2, "a"),
            at(2, 2, "other pipeline"),
            at(1, 3, "other step"),
            ModuleProblem::error(None, None, "no step".into()),
            at(1, 2, "b"),
        ];

        let picked: Vec<&str> = problems_at(&problems, PipelineId(1), StepId(2))
            .iter()
            .map(|p| p.message.as_str())
            .collect();

        assert_eq!(picked, ["a", "b"]);
    }

    /// A pipeline's command step using a module class: a run refuses it -
    /// an error at the step, and its step problem.
    #[test]
    fn a_command_step_using_a_module_class_is_an_error_at_the_step() {
        let mut project = ProjectSettings::default();
        project.pipelines.push(nuclei(vec![step(
            1,
            PipelineCommand::Voronoi(VoronoiSettings {
                centers: ObjectClass::Local(1),
                ..Default::default()
            }),
        )]));
        // The error as a run reports it (`InternalErrors::InvalidArgument`).
        let expected =
            "Invalid argument: uses the module class L1, which only exists inside a module";

        let problems = check_modules(&project);

        assert_eq!(messages_at(&problems, 1), [expected]);
        assert_eq!(problems[0].severity, Severity::Error);
        assert_eq!(
            step_problem(&project, &project.pipelines[0].steps[0]).as_deref(),
            Some(expected)
        );
    }

    /// A step using a broken module: its problem is the module's error.
    #[test]
    fn a_step_using_a_broken_module_has_the_modules_error_as_its_problem() {
        let mut project = project();
        project.modules[0].parameters[0].bindings[0].param = "no_such".into();

        let problem = step_problem(&project, &project.pipelines[0].steps[0]).unwrap();

        assert!(problem.contains("no_such"), "{problem}");
    }

    /// A parameter bound to a step the module doesn't have: the expansion
    /// reports it - it isn't taken for a setting of another kind.
    #[test]
    fn a_parameter_bound_to_a_missing_step_is_reported_once() {
        let mut project = project();
        project.modules[0].parameters[0]
            .bindings
            .push(ParamBinding {
                step: StepId(99),
                param: "output_class".into(),
            });

        let problems = check_module(&project, "SMOOTH");

        let text = messages(&problems);
        assert_eq!(problems.len(), 1, "{text:?}");
        assert_eq!(problems[0].severity, Severity::Error);
        assert!(
            text[0].contains("bound to step 99, which the module doesn't have"),
            "{text:?}"
        );
    }

    /// Volumes (3D) and a pipeline's own command working on planes only:
    /// the error names the command.
    #[test]
    fn volumes_and_a_command_step_working_on_planes_name_the_command() {
        use evanalyzer_cfg::settings::images_settings::{ZStackHandling, ZStackSettings};
        let mut project = ProjectSettings::default();
        project.pipelines.push(nuclei(vec![step(1, blur())]));
        project.images.settings.z_stack = Some(ZStackSettings {
            z_projection: ZStackHandling::Volume3d,
            z_range: None,
        });

        let problems = check_project(&project);

        assert_eq!(
            messages_at(&problems, 1),
            [format!(
                "{} works on planes (2D) only, but the project analyzes the z-stacks as \
                 volumes (3D) - choose another z-stack setting",
                blur().name()
            )]
        );
    }

    /// A command step looking for class 1 objects overlapping class 1: a
    /// warning naming the command and the class.
    #[test]
    fn a_command_step_overlapping_a_class_with_itself_warns() {
        let mut project = spots_project();
        project.pipelines[0].steps.push(step(
            2,
            classify(vec![ObjectClass::Global(1)], ObjectClass::Global(1)),
        ));

        let problems = check_project(&project);

        let expected = format!(
            "{} looks for class 1 “Spot” objects overlapping other class 1 “Spot” objects - \
             “Overlapping with” is usually another class",
            classify(vec![], ObjectClass::Unset).name()
        );
        assert!(
            messages_at(&problems, 2).contains(&expected.as_str()),
            "{:?}",
            messages_at(&problems, 2)
        );
    }

    /// Inside a module, without a parameter setting it: the module "looks
    /// inside", and its own class is named as the module has it (L1).
    #[test]
    fn a_module_overlapping_its_own_class_with_itself_warns() {
        let mut project = ProjectSettings::default();
        let mut definition = module(
            "OVERLAP",
            vec![step(
                1,
                classify(vec![ObjectClass::Local(1)], ObjectClass::Local(1)),
            )],
        );
        definition.meta.name = "Overlap".into();
        definition.classes.push(Class {
            id: 1,
            name: "Seeds".into(),
            ..Default::default()
        });
        project.modules.push(definition);
        project
            .pipelines
            .push(nuclei(vec![uses(1, "OVERLAP", &[])]));

        let problems = check_project(&project);

        let warning = problems
            .iter()
            .find(|p| p.message.contains("Overlapping with"))
            .unwrap_or_else(|| panic!("{:?}", messages(&problems)));
        assert_eq!(
            warning.message,
            "“Overlap” looks inside for class L1 objects overlapping other class L1 objects - \
             “Overlapping with” is usually another class"
        );
        assert_eq!(warning.step, Some((PipelineId(1), StepId(1))));
    }

    /// Three steps working on class 9 that nothing gives objects: one
    /// warning at the first, counting the 2 others.
    #[test]
    fn a_class_three_steps_work_on_without_objects_counts_the_others() {
        let mut project = spots_project();
        for id in 2..=4 {
            project.pipelines[0].steps.push(step(
                id,
                classify(vec![ObjectClass::Global(9)], ObjectClass::Unset),
            ));
        }

        let unmade: Vec<ModuleProblem> = check_project(&project)
            .into_iter()
            .filter(|p| p.message.contains("nothing to work on"))
            .collect();

        assert_eq!(unmade.len(), 1, "{:?}", messages(&unmade));
        assert_eq!(unmade[0].step, Some((PipelineId(1), StepId(2))));
        assert!(
            unmade[0]
                .message
                .ends_with("- 2 more steps of this pipeline work on it too"),
            "{}",
            unmade[0].message
        );
    }

    /// Colocalization's overlap regions and a Voronoi both create class 3:
    /// the Voronoi's warning says the colocalization creates it for its
    /// overlap areas.
    #[test]
    fn a_class_also_created_for_overlap_areas_says_so() {
        let mut project = ProjectSettings::default();
        project.classification.classes_mut().push(Class {
            id: 3,
            name: "Overlap".into(),
            ..Default::default()
        });
        let coloc = PipelineCommand::ColocalizeObjects(ColocalizeObjectsSettings {
            classes_to_coloc: vec![ObjectClass::Global(1), ObjectClass::Global(2)],
            class_for_overlapping_areas: ObjectClass::Global(3),
            ..Default::default()
        });
        let name = coloc.name().to_string();
        project
            .pipelines
            .push(nuclei(vec![step(1, coloc), step(2, voronoi(3))]));

        let problems = check_project(&project);

        let expected = format!(
            "Class 3 “Overlap” is also given to new objects by the pipeline “Nuclei” at #1 \
             ({name}, for its overlap areas) - objects of both end up in one class and can't \
             be told apart"
        );
        assert!(
            messages_at(&problems, 2).contains(&expected.as_str()),
            "{:?}",
            messages_at(&problems, 2)
        );
    }

    /// A command step creating class 9, which the project doesn't have: a
    /// warning naming the command, fixed by adding the class.
    #[test]
    fn a_command_step_creating_a_missing_class_can_add_it() {
        let mut project = ProjectSettings::default();
        project.pipelines.push(nuclei(vec![step(1, voronoi(9))]));

        let problems = check_modules(&project);

        let missing = problems
            .iter()
            .find(|p| p.fix == Some(ProblemFix::AddClass(9)))
            .unwrap_or_else(|| panic!("{:?}", messages(&problems)));
        assert_eq!(
            missing.message,
            format!(
                "{} creates objects of class 9, which the project doesn't have",
                voronoi(9).name()
            )
        );
        assert_eq!(missing.severity, Severity::Warning);
        assert_eq!(missing.step, Some((PipelineId(1), StepId(1))));
    }

    /// A module creating classes 8 and 9, which the project doesn't have: a
    /// warning each for the module, and each once at the step using it.
    #[test]
    fn a_module_creating_missing_classes_is_warned_in_it_and_at_its_step() {
        let mut project = ProjectSettings::default();
        project.modules.push(module(
            "SHAPES",
            vec![step(1, voronoi(8)), step(2, voronoi(9))],
        ));
        project.pipelines.push(nuclei(vec![uses(1, "SHAPES", &[])]));

        let in_module: Vec<ModuleProblem> = check_module(&project, "SHAPES")
            .into_iter()
            .filter(|p| p.fix.is_some())
            .collect();
        let name = voronoi(8).name().to_string();
        assert_eq!(
            messages(&in_module),
            [
                format!(
                    "Module SHAPES: {name} creates objects of class 8, which the project doesn't have"
                ),
                format!(
                    "Module SHAPES: {name} creates objects of class 9, which the project doesn't have"
                ),
            ]
        );
        assert_eq!(
            in_module.iter().map(|p| p.fix.clone()).collect::<Vec<_>>(),
            [Some(ProblemFix::AddClass(8)), Some(ProblemFix::AddClass(9))]
        );
        assert!(in_module.iter().all(|p| p.parameters.is_empty()));

        let at_step: Vec<Option<ProblemFix>> = check_project(&project)
            .into_iter()
            .filter(|p| p.step == Some((PipelineId(1), StepId(1))) && p.fix.is_some())
            .map(|p| p.fix)
            .collect();
        assert_eq!(
            at_step,
            [Some(ProblemFix::AddClass(8)), Some(ProblemFix::AddClass(9))]
        );
    }
}

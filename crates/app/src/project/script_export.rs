//! # script_export
//!
//! All pipelines of a project as one Python file, to read and to archive:
//! a header with the project's details, its classes, modules and citations,
//! then a function per pipeline and per module it uses, with every setting
//! written out (the text rules are `evanalyzer_core::script_convert`'s). It is documentation - a
//! function can't say which image its pipeline starts on, so the file isn't
//! run or read back.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::collections::BTreeMap;
use std::path::Path;

use evanalyzer_cfg::core_types::{
    CitationMetadata, ImageAddress, InternalErrors, MemoryId, ObjectClass,
};
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ModuleInstance};
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::module_steps_with_values;
use evanalyzer_core::script_convert::{IMPORT, PythonText};
use evanalyzer_script::lines_inside_strings;

use crate::project::cite::{citation_line, step_methods};
use crate::project::script_steps::{pipeline_python, steps_python};

/// Writes [`project_python`] to `output_file` through `files` (the
/// backend's). Returns what the file doesn't show in full.
///
/// # Errors
/// The file can't be written.
pub fn export_project_script(
    files: &dyn crate::files::FileSystem,
    project: &ProjectSettings,
    output_file: &Path,
) -> Result<Vec<String>, InternalErrors> {
    let (text, warnings) = project_python(project);
    files.write_file(output_file, text.as_bytes())?;
    Ok(warnings)
}

/// The project as one Python file, and what it doesn't show in full (a
/// missing module, a Script step with problems).
fn project_python(project: &ProjectSettings) -> (String, Vec<String>) {
    let modules = used_modules(project);
    let names = function_names(
        "pipeline",
        project.pipelines.iter().map(|p| p.name.as_str()),
    );
    let module_names = function_names("module", modules.iter().map(|m| module_name(m)));
    let mut warnings = Vec::new();
    let mut functions = Functions::default();
    for (pipeline, name) in project.pipelines.iter().zip(&names) {
        if let Some(code) = pipeline_python(project, pipeline.id) {
            let place = format!("pipeline \"{}\"", pipeline.name);
            warnings.extend(code.warnings.iter().map(|w| format!("{place}: {w}")));
            functions.push(name, &pipeline_doc(pipeline), &code);
        }
    }
    for (module, name) in modules.iter().zip(&module_names) {
        let place = format!("module \"{}\"", module_name(module));
        let steps = module_steps(module, &project.modules).unwrap_or_else(|e| {
            warnings.push(format!("{place}: {e}"));
            module.steps.clone()
        });
        let code = steps_python(&steps, &project.modules);
        warnings.extend(code.warnings.iter().map(|w| format!("{place}: {w}")));
        functions.push(name, &module_doc(module), &code);
    }

    let mut out = header(project, &names, &modules, &module_names, &mut warnings);
    out.push_str(&format!("\n{IMPORT}\n"));
    for import in &functions.star_imports {
        out.push_str(&format!("{import}\n"));
    }
    out.push_str(&functions.text);
    (out, warnings)
}

/// The steps of `module` with its parameters at their defaults; the note of
/// a step says which of its settings a parameter sets.
///
/// # Errors
/// A parameter that isn't bound to a setting of the module.
fn module_steps(
    module: &ModuleDefinition,
    modules: &[ModuleDefinition],
) -> Result<Vec<PipelineStepSettings>, InternalErrors> {
    let defaults = ModuleInstance {
        key: module.key.clone(),
        values: Default::default(),
    };
    let mut steps = module_steps_with_values(&defaults, modules)?;
    for step in &mut steps {
        for parameter in &module.parameters {
            for binding in parameter.bindings.iter().filter(|b| b.step == step.id) {
                if !step.note.is_empty() {
                    step.note.push('\n');
                }
                step.note.push_str(&format!(
                    "{}: set by the module's \"{}\"",
                    binding.param, parameter.key
                ));
            }
        }
    }
    Ok(steps)
}

/// The functions of the file.
#[derive(Default)]
struct Functions {
    text: String,
    /// `import *` is only allowed outside a function.
    star_imports: Vec<String>,
}

impl Functions {
    fn push(&mut self, name: &str, doc: &[String], code: &PythonText) {
        self.text
            .push_str(&format!("\n\ndef {name}():\n    {}\n", docstring(doc)));
        let steps = code.text.strip_prefix(IMPORT).unwrap_or(&code.text).trim();
        if !steps.is_empty() {
            self.text.push('\n');
            self.text.push_str(&indented(steps, &mut self.star_imports));
        }
    }
}

/// `code` as the body of a function. Its `import *` lines are moved to
/// `star_imports`; lines inside a string stay as they are.
fn indented(code: &str, star_imports: &mut Vec<String>) -> String {
    let in_string = lines_inside_strings(code);
    let mut out = String::new();
    for (i, line) in code.lines().enumerate() {
        if in_string.contains(&(i + 1)) {
            out.push_str(line);
        } else if line.starts_with("from ") && line.trim_end().ends_with("import *") {
            let line = line.trim_end().to_string();
            if !star_imports.contains(&line) {
                star_imports.push(line);
            }
            continue;
        } else if !line.trim().is_empty() {
            out.push_str("    ");
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// A pipeline's name, what it starts on, whether it is off and its
/// description.
fn pipeline_doc(pipeline: &PipelineSettings) -> Vec<String> {
    let mut lines = vec![pipeline.name.clone(), String::new()];
    lines.push(format!("Start image: {}", start_image(pipeline)));
    let runs_on = crate::project::runs_on_labels(&pipeline.runs_on);
    if !runs_on.is_empty() {
        lines.push(format!(
            "Runs only on the images of: {}",
            runs_on.join(", ")
        ));
    }
    if !pipeline.enabled {
        lines.push("Disabled: not run by an analysis.".into());
    }
    push_description(&mut lines, pipeline.description.as_deref().unwrap_or(""));
    lines
}

/// A module's name, what its values are, its own classes and description.
fn module_doc(module: &ModuleDefinition) -> Vec<String> {
    let mut lines = vec![format!("Module {}", module_name(module)), String::new()];
    lines.push(
        "The module's default values; a pipeline's eva.use_module(...) replaces those".into(),
    );
    lines.push("marked \"set by the module's ...\".".into());
    if !module.classes.is_empty() {
        lines.push(String::new());
        lines.push("The module's own classes:".into());
        for class in &module.classes {
            lines.push(format!(
                "  {}: {}",
                ObjectClass::Local(class.id).to_text(),
                class.name
            ));
        }
    }
    push_description(&mut lines, &module.meta.short_description);
    push_description(&mut lines, &module.meta.description);
    lines
}

fn push_description(lines: &mut Vec<String>, text: &str) {
    if !text.trim().is_empty() {
        lines.push(String::new());
        lines.extend(text_lines(text.trim()).map(str::to_string));
    }
}

/// `lines` as a function's docstring.
fn docstring(lines: &[String]) -> String {
    let text: Vec<String> = lines
        .iter()
        .map(|l| l.trim_end().replace('\\', "\\\\").replace('"', "\\\""))
        .collect();
    let mut out = format!("\"\"\"{}", text[0]);
    for line in &text[1..] {
        out.push('\n');
        if !line.is_empty() {
            out.push_str("    ");
            out.push_str(line);
        }
    }
    out.push_str("\n    \"\"\"");
    out
}

fn start_image(pipeline: &PipelineSettings) -> String {
    match pipeline.image_source {
        ImageAddress::Channel(channel) => format!("channel {channel}"),
        ImageAddress::Scratchpad => "none (works on objects)".into(),
        ImageAddress::None => "none (the first step loads one)".into(),
        ImageAddress::Memory(MemoryId::ProjectCache(slot)) => format!("project cache {slot}"),
        ImageAddress::Memory(MemoryId::PipelineContext(slot) | MemoryId::ModuleContext(slot)) => {
            format!("memory slot {slot}")
        }
    }
}

/// The comment lines at the top of the file.
fn header(
    project: &ProjectSettings,
    names: &[String],
    modules: &[&ModuleDefinition],
    module_names: &[String],
    warnings: &mut Vec<String>,
) -> String {
    let meta = &project.meta;
    let mut h = Header::default();
    h.line(if meta.name.trim().is_empty() {
        "EVAnalyzer project"
    } else {
        &meta.name
    });
    for text in [&meta.short_description, &meta.description] {
        if !text.trim().is_empty() {
            h.line("");
            h.text(text.trim());
        }
    }
    h.line("");
    for author in &meta.authors {
        let organization = author.organization.trim();
        if organization.is_empty() {
            h.line(&format!("Author: {}", author.full_name));
        } else {
            h.line(&format!("Author: {} ({organization})", author.full_name));
        }
    }
    // Projects without a date have 1970.
    if meta.creation_time.timestamp() > 0 {
        h.line(&format!(
            "Created: {}",
            meta.creation_time.format("%Y-%m-%d")
        ));
    }
    if let Some(version) = meta.version {
        h.line(&format!("Version: {version}"));
    }
    if !meta.category.trim().is_empty() {
        h.line(&format!("Category: {}", meta.category));
    }
    if !meta.tags.is_empty() {
        h.line(&format!("Tags: {}", meta.tags.join(", ")));
    }
    h.line(&format!(
        "Written by: EVAnalyzer {}",
        env!("CARGO_PKG_VERSION")
    ));
    h.line("");
    h.line("Documents the project's pipelines and their modules, a function each.");
    h.line("Steps that are off are marked \"# off:\". Not meant to be run or imported.");

    if !project.pipelines.is_empty() {
        h.title("Pipelines");
        for (pipeline, name) in project.pipelines.iter().zip(names) {
            let off = if pipeline.enabled { "" } else { ", disabled" };
            h.line(&format!(
                "  {name}(): {}, start image: {}{off}",
                pipeline.name,
                start_image(pipeline)
            ));
        }
    }

    h.title("Classes (the numbers in the code)");
    for class in project.classification.classes() {
        let notes = class.notes.trim();
        let gap = if notes.is_empty() { "" } else { " - " };
        h.line(&format!("  {}: {}{gap}{notes}", class.id, class.name));
    }

    if !modules.is_empty() {
        h.title("Modules");
        for (module, name) in modules.iter().zip(module_names) {
            let version = module
                .meta
                .version
                .map(|v| format!(" (version {v})"))
                .unwrap_or_default();
            h.line(&format!("  {name}(): {}{version}", module_name(module)));
        }
    }

    h.title("Citations (of the enabled pipelines)");
    for cite in citations(project, warnings).values() {
        let mut line = format!("  [{}] {}", cite.cite_key, citation_line(cite));
        if let (None, Some(url)) = (cite.doi, cite.url) {
            line.push_str(&format!(" {url}"));
        }
        h.line(&line);
    }
    h.0
}

/// Comment lines.
#[derive(Default)]
struct Header(String);

impl Header {
    /// `text` on one line, whatever breaks it has.
    fn line(&mut self, text: &str) {
        let text = text_lines(text).collect::<Vec<_>>().join(" ");
        self.0.push_str(format!("# {text}").trim_end());
        self.0.push('\n');
    }

    fn text(&mut self, text: &str) {
        for line in text_lines(text) {
            self.line(line);
        }
    }

    fn title(&mut self, title: &str) {
        self.line("");
        self.line(&format!("{title}:"));
    }
}

/// The lines of `text`; a lone `\r` ends one too, as in Python.
fn text_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|l| l.split('\r'))
}

/// The publications of the enabled steps of the enabled pipelines and of
/// EVAnalyzer, by key - as the citation export lists them.
fn citations(
    project: &ProjectSettings,
    warnings: &mut Vec<String>,
) -> BTreeMap<&'static str, &'static CitationMetadata> {
    let own = &CitationMetadata::DANMAYR;
    let mut all = BTreeMap::from([(own.cite_key, own)]);
    for pipeline in project.pipelines.iter().filter(|p| p.enabled) {
        for (i, step) in pipeline.steps.iter().enumerate().filter(|(_, s)| s.enabled) {
            match step_methods(step, &project.modules) {
                Ok((_, cites)) => all.extend(cites.into_iter().map(|c| (c.cite_key, c))),
                Err(e) => warnings.push(format!(
                    "pipeline \"{}\", step {}: its citations are missing: {e}",
                    pipeline.name,
                    i + 1
                )),
            }
        }
    }
    all
}

/// The modules the pipelines use, also inside other modules, in the
/// project's order.
fn used_modules(project: &ProjectSettings) -> Vec<&ModuleDefinition> {
    let mut used: Vec<&str> = Vec::new();
    let mut open: Vec<&PipelineStepSettings> =
        project.pipelines.iter().flat_map(|p| &p.steps).collect();
    while let Some(step) = open.pop() {
        if let StepContent::Module(instance) = &step.content
            && !used.contains(&instance.key.as_str())
        {
            used.push(&instance.key);
            let module = project.modules.iter().find(|m| m.key == instance.key);
            open.extend(module.iter().flat_map(|m| &m.steps));
        }
    }
    project
        .modules
        .iter()
        .filter(|m| used.contains(&m.key.as_str()))
        .collect()
}

fn module_name(module: &ModuleDefinition) -> &str {
    if module.meta.name.is_empty() {
        &module.key
    } else {
        &module.meta.name
    }
}

/// A function name for each of `names`, each once: `prefix` and the name's
/// words. The prefix keeps it from hiding a name the code uses (`range`).
fn function_names<'a>(prefix: &str, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let words: Vec<String> = name
            .split(|c: char| !(c.is_alphabetic() || c.is_ascii_digit()))
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let name = match words.first() {
            Some(first) if first == prefix && words.len() > 1 => words.join("_"),
            Some(_) => format!("{prefix}_{}", words.join("_")),
            None => format!("{prefix}_unnamed"),
        };
        let mut unique = name.clone();
        let mut n = 2;
        while out.contains(&unique) {
            unique = format!("{name}_{n}");
            n += 1;
        }
        out.push(unique);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::LocalFileSystem;
    use evanalyzer_cfg::core_types::{PipelineId, StepId};
    use evanalyzer_cfg::settings::meta_data::{AuthorInformation, MetaData};
    use evanalyzer_cfg::settings::modules::{ModuleParameterDef, ParamBinding, ParamValue};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;

    fn command(key: &str) -> StepContent {
        StepContent::Command(PipelineCommand::default_for_key(key).unwrap())
    }

    fn script(source: &str) -> StepContent {
        StepContent::Command(PipelineCommand::Script(ScriptSettings {
            source: source.into(),
            values: Default::default(),
        }))
    }

    fn module(key: &str) -> StepContent {
        StepContent::Module(ModuleInstance {
            key: key.into(),
            values: Default::default(),
        })
    }

    fn pipeline(id: u32, name: &str, steps: Vec<StepContent>) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(id),
            name: name.into(),
            description: None,
            image_source: ImageAddress::Channel(1),
            enabled: true,
            steps: steps
                .into_iter()
                .zip(1..)
                .map(|(content, id)| PipelineStepSettings {
                    id: StepId(id),
                    enabled: true,
                    content,
                    note: String::new(),
                })
                .collect(),
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    fn project(pipelines: Vec<PipelineSettings>) -> ProjectSettings {
        ProjectSettings {
            pipelines,
            ..Default::default()
        }
    }

    /// The text has no problem as a script, whatever the project's texts are.
    fn assert_python(text: &str) {
        let problems = evanalyzer_core::script_problems(text);
        assert!(problems.is_empty(), "{problems:?}\n{text}");
    }

    #[test]
    fn every_pipeline_is_a_function_under_a_header_with_details_and_citations() {
        let mut off = pipeline(2, "Spots", vec![command("gaussian_blur")]);
        off.enabled = false;
        off.description = Some("Say \"\"\"hi\"\"\"\nC:\\new\"".into());
        let mut p = project(vec![
            pipeline(
                1,
                "Nuclei",
                vec![command("rolling_ball"), command("fill_holes")],
            ),
            off,
            pipeline(3, "Empty", vec![]),
        ]);
        p.pipelines[0].steps[1].enabled = false;
        p.meta.name = "My\rstudy".into();
        p.meta.description = "First line\nimport os".into();
        p.meta.authors.push(AuthorInformation {
            full_name: "Ada".into(),
            organization: "Lab".into(),
        });

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pipelines.py");
        let warnings = export_project_script(&LocalFileSystem::default(), &p, &file).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_python(&text);
        for part in [
            "# My study\n#\n# First line\n# import os\n",
            "# Author: Ada (Lab)\n",
            "#   pipeline_nuclei(): Nuclei, start image: channel 1\n",
            "#   pipeline_spots(): Spots, start image: channel 1, disabled\n",
            "#   0: Background\n",
            "#   [danmayr2026] Joachim Danmayr (2026).",
            "https://github.com/evanalyzer/evanalyzer\n",
            "#   [sternberg1983biomedical] ",
            "\n\ndef pipeline_nuclei():\n    \"\"\"Nuclei\n\n    Start image: channel 1\n    \"\"\"\n\n    eva.rolling_ball(\n        ",
            "\n    # off: eva.fill_holes(",
            "    Disabled: not run by an analysis.\n",
            "\n\ndef pipeline_empty():\n",
        ] {
            assert!(text.contains(part), "{part:?} is missing:\n{text}");
        }
        assert_eq!(text.matches("import evanalyzer").count(), 1);
        assert!(!text.contains("Created:"), "no date is set: {text}");
        p.meta.creation_time = "2026-12-28T10:00:00Z".parse().unwrap();
        assert!(project_python(&p).0.contains("# Created: 2026-12-28\n"));
    }

    #[test]
    fn a_script_step_keeps_its_strings_and_star_imports_stay_valid() {
        let source = "from evanalyzer import *\nfor size in (3, 5):\n    gaussian_blur(kernel_size=size)\nprint(\"\"\"a\n  b\nc\"\"\")\n";
        let (text, warnings) = project_python(&project(vec![
            pipeline(1, "A", vec![script(source)]),
            pipeline(2, "B", vec![script(source)]),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_python(&text);
        assert!(text.contains("import evanalyzer as eva\nfrom evanalyzer import *\n\n"));
        assert_eq!(text.matches("import *").count(), 1, "{text}");
        assert!(
            text.contains("    print(\"\"\"a\n  b\nc\"\"\")\n"),
            "{text}"
        );
        assert!(
            text.contains("    for size in (3, 5):\n        gaussian_blur("),
            "{text}"
        );
    }

    #[test]
    fn used_modules_are_listed_and_a_missing_one_is_a_warning() {
        let mut p = project(vec![pipeline(1, "A", vec![module("SEG"), module("GONE")])]);
        let definition = |key: &str, name: &str, content| ModuleDefinition {
            key: key.into(),
            meta: MetaData {
                name: name.into(),
                ..Default::default()
            },
            classes: vec![],
            steps: pipeline(0, "", vec![content]).steps,
            parameters: vec![],
            origin: None,
        };
        p.modules = vec![
            definition("SEG", "Segment", module("BG")),
            definition("BG", "Background", command("gaussian_blur")),
            definition("NO", "Unused", command("fill_holes")),
        ];
        p.modules[1].parameters.push(ModuleParameterDef {
            key: "size".into(),
            label: "Size".into(),
            description: String::new(),
            section: String::new(),
            default: ParamValue::Int(9),
            bindings: vec![ParamBinding {
                step: StepId(1),
                param: "kernel_size".into(),
            }],
        });
        let (text, warnings) = project_python(&p);
        assert_python_but_for_modules(&text);
        for part in [
            "#   module_segment(): Segment\n#   module_background(): Background\n",
            "\n\ndef module_segment():\n    \"\"\"Module Segment\n",
            "    # kernel_size: set by the module's \"size\"\n    eva.gaussian_blur(\n        kernel_size=9,\n",
            "    eva.use_module(\"GONE\")\n",
        ] {
            assert!(text.contains(part), "{part:?} is missing:\n{text}");
        }
        assert!(!text.contains("Unused"), "{text}");
        assert!(warnings[0].contains("GONE"), "{warnings:?}");
        assert!(warnings[1].contains("step 2"), "{warnings:?}");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    /// `eva.use_module` of a module is only known with the project's.
    fn assert_python_but_for_modules(text: &str) {
        let problems = evanalyzer_core::script_problems(text);
        assert!(
            problems.iter().all(|p| p.message.contains("module")),
            "{problems:?}\n{text}"
        );
    }

    #[test]
    fn function_names_are_valid_and_each_is_used_once() {
        let names = ["Pipeline 1", "range", "2 µm²", "", "RANGE!", "Zellgröße"];
        assert_eq!(
            function_names("pipeline", names.into_iter()),
            [
                "pipeline_1",
                "pipeline_range",
                "pipeline_2_µm",
                "pipeline_unnamed",
                "pipeline_range_2",
                "pipeline_zellgröße"
            ]
        );
    }
}

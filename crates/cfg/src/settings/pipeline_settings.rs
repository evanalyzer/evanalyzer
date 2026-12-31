// # pipeline_settings
//
// **Author:** Joachim Danmayr
// **Date:** 2026-06-05
//
// ## License
// Copyright 2026 Joachim Danmayr.
// Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    core_types::ImageAddress, settings::modules::ModuleInstance,
    settings::pipeline_command::PipelineCommand, types::ids::PipelineId, types::ids::StepId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStepSettings {
    #[serde(default)]
    pub id: StepId,

    /// If enabled, the command is executed, if not enabled, this command is skiped during pipeline execution
    pub enabled: bool,

    /// What the step runs: one command, or a module.
    #[serde(flatten)]
    pub content: StepContent,

    /// Why the step is there, for readers ("Tuned on the faint blots of
    /// image 2"). A run doesn't see it. Not written when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl PipelineStepSettings {
    /// The step's command - `None` for a module.
    pub fn command(&self) -> Option<&PipelineCommand> {
        match &self.content {
            StepContent::Command(command) => Some(command),
            StepContent::Module(_) => None,
        }
    }

    /// The step's command, to change - `None` for a module.
    pub fn command_mut(&mut self) -> Option<&mut PipelineCommand> {
        match &mut self.content {
            StepContent::Command(command) => Some(command),
            StepContent::Module(_) => None,
        }
    }
}

/// What a pipeline step runs. In JSON the variant name is the key, next to
/// `id` and `enabled`: `"command": {...}` (as in files written before
/// modules existed) or `"module": {...}`.
#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StepContent {
    Command(PipelineCommand),
    Module(ModuleInstance),
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSettings {
    /// Unique pipeline ID
    pub id: PipelineId,

    /// Display name of the pipeline
    pub name: String,

    /// Description on the pipeline
    pub description: Option<String>,

    /// This is the image which is used as initial image for this pipeline.
    /// Use Scratchpad if this is just a object manipulation pipeline
    pub image_source: ImageAddress,

    /// Pipelines which are enabled are executed, pipelines, which are disabled are skipt during analysis.
    pub enabled: bool,

    /// The steps which are execute in the given order when the pipeline runs
    pub steps: Vec<PipelineStepSettings>,

    /// Titled runs of the steps, for reading the pipeline: "Ladder image"
    /// over steps 5-10. A run doesn't see them. Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<PipelineSection>,

    /// The images the pipeline runs on. Not written for every image.
    #[serde(default, skip_serializing_if = "RunsOn::is_every_image")]
    pub runs_on: RunsOn,
}

/// The images a pipeline runs on - all, or those of some groups or folders
/// of the images list. An image none of them takes is skipped by the
/// pipeline, the others still run on it.
#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RunsOn {
    #[default]
    EveryImage,
    /// The images of these groups of the project's grouping
    /// (`ProjectSettings::grouping`), by name ("control", "C3"); an empty
    /// name: the images in no group.
    Groups(BTreeSet<String>),
    /// The images right in these folders, relative to the image folder; an
    /// empty path: the image folder itself.
    Folders(BTreeSet<PathBuf>),
}

impl RunsOn {
    pub fn is_every_image(&self) -> bool {
        *self == RunsOn::EveryImage
    }
}

/// A titled run of a pipeline's steps (see `PipelineSettings::sections`).
/// Its steps follow each other in the pipeline; a step is in one section
/// at most.
#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSection {
    /// What the steps make, e.g. "Ladder image".
    pub title: String,
    /// What a reader should know about them; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Its steps, by id.
    pub steps: Vec<StepId>,
}

#[cfg(test)]
mod step_content_tests {
    use super::*;

    #[test]
    fn a_step_written_before_modules_existed_still_loads_as_a_command() {
        let json = r#"{"id":3,"enabled":true,"command":{"type":"BLUR","kernelSize":3}}"#;
        // Projects load through `serde_json::Value`.
        let raw: serde_json::Value = serde_json::from_str(json).unwrap();
        let step: PipelineStepSettings = serde_json::from_value(raw).unwrap();
        assert!(matches!(step.command(), Some(PipelineCommand::Blur(_))));
        assert_eq!(step.id, StepId(3));
        let written = serde_json::to_value(&step).unwrap();
        assert!(
            written.get("command").is_some(),
            "still written as `command`"
        );
        assert!(written.get("content").is_none());
    }

    #[test]
    fn a_step_note_round_trips_and_is_not_written_when_empty() {
        let json = r#"{"id":3,"enabled":true,"command":{"type":"BLUR","kernelSize":3}}"#;
        let raw: serde_json::Value = serde_json::from_str(json).unwrap();
        let mut step: PipelineStepSettings = serde_json::from_value(raw).unwrap();
        assert_eq!(step.note, "");
        assert!(serde_json::to_value(&step).unwrap().get("note").is_none());

        step.note = "Removes the camera noise".into();
        let written = serde_json::to_value(&step).unwrap();
        assert_eq!(written["note"], "Removes the camera noise");
        let back: PipelineStepSettings = serde_json::from_value(written).unwrap();
        assert_eq!(back.note, "Removes the camera noise");
    }

    #[test]
    fn a_module_step_loads_and_is_written_as_module() {
        let json =
            r#"{"enabled":true,"module":{"key":"CELL_RECONSTRUCTION","values":{"cell_class":3}}}"#;
        let raw: serde_json::Value = serde_json::from_str(json).unwrap();
        let step: PipelineStepSettings = serde_json::from_value(raw).unwrap();
        let StepContent::Module(module) = &step.content else {
            panic!("expected a module step");
        };
        assert_eq!(module.key, "CELL_RECONSTRUCTION");
        assert!(step.command().is_none());
        assert_eq!(
            step.id,
            StepId::UNASSIGNED,
            "no id written: assigned on load"
        );
        let written = serde_json::to_value(&step).unwrap();
        assert_eq!(written["module"]["key"], "CELL_RECONSTRUCTION");
    }
}

//! # train
//!
//! `evanalyzer train classifier` and `evanalyzer train network`: what both
//! share - the project, its folder, the model's name, the settings file and
//! the z-stack handling.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub mod classifier;
pub mod network;

use crate::args::{TrainCommonArgs, ZStackHandlingArg};
use evanalyzer_app::training::{ModelDestination, TrainingImages};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::images_settings::ZStackHandling;
use std::path::{Path, PathBuf};

/// The folder the project file lies in - where `models/` goes.
fn project_dir(project: &Path) -> PathBuf {
    project
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `--model-name`, else the settings' own name - or why there is none.
fn model_name(given: Option<&str>, from_settings: &str) -> Result<String, InternalErrors> {
    let name = given.unwrap_or(from_settings).trim();
    if name.is_empty() {
        return Err(InternalErrors::InvalidArgument(
            "No model name given - pass --model-name or set the metadata's name in --settings"
                .into(),
        ));
    }
    Ok(name.to_string())
}

/// Where the model goes: `<project dir>/models/<name>`.
fn destination(common: &TrainCommonArgs, name: &str) -> ModelDestination {
    ModelDestination {
        project_dir: project_dir(&common.project),
        model_name: name.to_string(),
    }
}

/// `--image`, else the images marked in the project.
fn images(common: &TrainCommonArgs) -> TrainingImages {
    common
        .image
        .clone()
        .map_or(TrainingImages::Marked, TrainingImages::Only)
}

/// The settings file's JSON; `kind` names its type in the errors.
fn read_settings(path: &Path, kind: &str) -> Result<serde_json::Value, InternalErrors> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        InternalErrors::Io(format!(
            "Could not read settings file '{}': {e}",
            path.display()
        ))
    })?;
    serde_json::from_str(&text).map_err(|e| {
        InternalErrors::InvalidArgument(format!(
            "Could not parse '{}' as {kind}: {e}",
            path.display()
        ))
    })
}

fn z_stack_handling(arg: ZStackHandlingArg) -> ZStackHandling {
    match arg {
        ZStackHandlingArg::SingleStack => ZStackHandling::SingleStack,
        ZStackHandlingArg::AllStacks => ZStackHandling::AllStacks,
        ZStackHandlingArg::MaxIntensity => ZStackHandling::MaxIntensity,
        ZStackHandlingArg::MinIntensity => ZStackHandling::MinIntensity,
        ZStackHandlingArg::AvgIntensity => ZStackHandling::AvgIntensity,
        ZStackHandlingArg::SumIntensity => ZStackHandling::SumIntensity,
        ZStackHandlingArg::TakeTheMiddle => ZStackHandling::TakeTheMiddle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_stack_handling_maps_every_variant() {
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::SingleStack),
            ZStackHandling::SingleStack
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::AllStacks),
            ZStackHandling::AllStacks
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::MaxIntensity),
            ZStackHandling::MaxIntensity
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::MinIntensity),
            ZStackHandling::MinIntensity
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::AvgIntensity),
            ZStackHandling::AvgIntensity
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::SumIntensity),
            ZStackHandling::SumIntensity
        ));
        assert!(matches!(
            z_stack_handling(ZStackHandlingArg::TakeTheMiddle),
            ZStackHandling::TakeTheMiddle
        ));
    }

    #[test]
    fn the_models_go_next_to_the_project_file() {
        assert_eq!(
            project_dir(Path::new("/a/b/p.evaproj")),
            PathBuf::from("/a/b")
        );
        assert_eq!(project_dir(Path::new("p.evaproj")), PathBuf::from("."));
    }

    #[test]
    fn the_model_name_is_given_or_the_settings_own() {
        assert_eq!(model_name(Some("x"), "y").unwrap(), "x");
        assert_eq!(model_name(None, " y ").unwrap(), "y");
        assert!(model_name(None, "  ").is_err());
    }
}

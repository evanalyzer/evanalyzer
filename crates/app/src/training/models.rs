//! # models
//!
//! Where trained models go in a project (`models/`) and writing them there
//! - what a training run ends with, here so the training needs nothing of
//! the project features (`ai::learning` re-exports it).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{TrainedClassifier, TrainedNetworkModel};
use evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS;
use evanalyzer_cfg::core_types::InternalErrors;
use std::path::{Path, PathBuf};

pub fn model_output_path(project_dir: &Path, model_name: &str) -> PathBuf {
    project_dir
        .join("models")
        .join(format!("{model_name}.{EVANALYZER_TRAINED_AI_MODELS}"))
}

/// Persists a trained classifier under `<project_dir>/models/<model_name>`,
/// creating the `models` directory if needed. Returns the path written to.
///
/// Written through `files` (the backend's), next to the project.
pub fn save_trained_model(
    files: &dyn crate::files::FileSystem,
    classifier: &TrainedClassifier,
    project_dir: &Path,
    model_name: &str,
) -> Result<PathBuf, InternalErrors> {
    let path = model_output_path(project_dir, model_name);
    files.write_file(&path, &classifier.to_bytes()?)?;
    Ok(path)
}

/// Where a trained deep-learning network goes:
/// `<project_dir>/models/<model_name>.safetensors`.
pub fn network_output_path(project_dir: &Path, model_name: &str) -> PathBuf {
    project_dir
        .join("models")
        .join(format!("{model_name}.safetensors"))
}

/// Persists a trained network under [`network_output_path`], creating the
/// `models` directory if needed. Returns the path written to. Written
/// through `files` (the backend's), next to the project.
pub fn save_trained_network(
    files: &dyn crate::files::FileSystem,
    network: &TrainedNetworkModel,
    project_dir: &Path,
    model_name: &str,
) -> Result<PathBuf, InternalErrors> {
    let path = network_output_path(project_dir, model_name);
    files.write_file(&path, &network.0)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_output_path_uses_the_models_subfolder_and_evamodel_extension() {
        let path = model_output_path(Path::new("/proj"), "my-model");
        assert_eq!(path, PathBuf::from("/proj/models/my-model.evamodel"));
    }

    #[test]
    fn network_output_path_uses_the_models_subfolder_and_safetensors_extension() {
        let path = network_output_path(Path::new("/proj"), "spots");
        assert_eq!(path, PathBuf::from("/proj/models/spots.safetensors"));
    }
}
